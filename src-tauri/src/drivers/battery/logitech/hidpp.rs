//! HID++ 1.0 / 2.0 transport and enumeration for Logitech devices on receivers, cables and
//! Bluetooth links.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    guess_kind, kind_from_type, parse_adc_measurement, parse_battery_status,
    parse_battery_voltage, parse_hidpp10_level, parse_hidpp10_percent, parse_unified_battery,
    Kind, Reading, LOGITECH_VID, PING_PARAMS, REPORT_LONG, REPORT_SHORT, SW_ID,
};
use crate::drivers::{hid_drain, open_info};
use crate::models::BatteryDevice;

/// LIGHTSPEED dongles that speak only HID++ 2.0 and relay a single paired device: the dongle itself
/// answers the ping on index 0xFF (it has no battery feature) and the mouse is on index 1.
/// 046D:C54F = PRO X3 SUPERSTRIKE dongle (Solaar, "PASSTHROUGH_DONGLE_IDS").
fn is_passthrough_dongle(pid: u16) -> bool {
    pid == 0xC54F
}

/// Outcome of a HID++ request.
#[derive(Debug, PartialEq, Eq)]
enum Reply {
    /// The device answered; the payload follows the four header bytes.
    Answered(Vec<u8>),
    /// A HID++ error reply; the code is the last report byte.
    Error(u8),
    /// Nothing arrived before the reply window closed.
    Timeout,
    /// The request could not be written.
    SendFailed,
}

/// Decode one HID++ input report for a request addressed to `idx` with header bytes `b2` / `b3`.
/// `None` means the report belongs to another device, feature or app, so the caller keeps reading.
fn decode_reply(idx: u8, b2: u8, b3: u8, raw: &[u8]) -> Option<Reply> {
    if raw.len() < 7 || (raw[0] != REPORT_SHORT && raw[0] != REPORT_LONG) || raw[1] != idx {
        return None;
    }
    if raw[2] == b2 && raw[3] == b3 {
        return Some(Reply::Answered(raw[4..].to_vec()));
    }
    // HID++ 2.0 error: [.., 0xFF, feature, fn | sw, code]. HID++ 1.0 error: [.., 0x8F, sub, addr, code].
    if (raw[2] == 0xFF || raw[2] == 0x8F) && raw[3] == b2 && raw[4] == b3 {
        return Some(Reply::Error(raw[5]));
    }
    None
}

/// A device's HID++ short and long collections, opened for requests.
struct Hidpp {
    short: Option<HidDevice>,
    long: Option<HidDevice>,
}

impl Hidpp {
    fn open(api: &HidApi, short: Option<&DeviceInfo>, long: Option<&DeviceInfo>) -> Option<Self> {
        let short = short.and_then(|info| open_info(api, info).ok());
        let long = long.and_then(|info| open_info(api, info).ok());
        if short.is_none() && long.is_none() {
            return None;
        }
        Some(Self { short, long })
    }

    /// Send a request and wait for its reply. The long report is preferred unless `force_short`.
    fn request(
        &self,
        idx: u8,
        b2: u8,
        b3: u8,
        params: &[u8],
        force_short: bool,
        timeout_ms: i32,
    ) -> Reply {
        let _io = crate::drivers::hidpp_io::lock();
        let use_long = self.long.is_some() && !force_short;
        let device = if use_long {
            self.long.as_ref()
        } else {
            self.short.as_ref()
        };
        let Some(device) = device else {
            return Reply::SendFailed;
        };

        let size = if use_long { 20 } else { 7 };
        let mut message = vec![0u8; size];
        message[0] = if use_long { REPORT_LONG } else { REPORT_SHORT };
        message[1] = idx;
        message[2] = b2;
        message[3] = b3;
        for (slot, value) in message[4..].iter_mut().zip(params) {
            *slot = *value;
        }

        for interface in [self.short.as_ref(), self.long.as_ref()].into_iter().flatten() {
            hid_drain(interface, 32);
        }
        if device.write(&message).is_err() {
            return Reply::SendFailed;
        }

        let timeout = Duration::from_millis(u64::try_from(timeout_ms.max(1)).unwrap_or(1));
        let deadline = Instant::now() + timeout;
        let mut buffer = [0u8; 64];
        loop {
            if Instant::now() >= deadline {
                return Reply::Timeout;
            }
            for interface in [self.long.as_ref(), self.short.as_ref()].into_iter().flatten() {
                loop {
                    if Instant::now() >= deadline {
                        return Reply::Timeout;
                    }
                    let left = deadline.saturating_duration_since(Instant::now());
                    let wait = i32::try_from(left.as_millis()).unwrap_or(i32::MAX).clamp(1, 15);
                    match interface.read_timeout(&mut buffer, wait) {
                        Ok(n) if n >= 7 => {
                            let report = &buffer[..n];
                            if report[1] != idx {
                                continue;
                            }
                            if let Some(reply) = decode_reply(idx, b2, b3, report) {
                                return reply;
                            }
                        }
                        _ => break,
                    }
                }
            }
        }
    }

    /// A HID++ 2.0 call: feature index + function number, answered with parameters or `None`.
    fn call(&self, idx: u8, feature: u8, function: u8, params: &[u8]) -> Option<Vec<u8>> {
        match self.request(
            idx,
            feature,
            (function << 4) | SW_ID,
            params,
            false,
            500,
        ) {
            Reply::Answered(payload) => Some(payload),
            _ => None,
        }
    }

    /// Resolve a feature id to its per-device feature index (0 = absent).
    fn feature_index(&self, idx: u8, feature_id: u16) -> u8 {
        let params = [(feature_id >> 8) as u8, feature_id as u8];
        self.call(idx, 0x00, 0, &params)
            .and_then(|payload| payload.first().copied())
            .unwrap_or(0)
    }
}

/// Fills battery fields from whichever battery feature the device has. Returns false if none.
fn read_battery_20(hidpp: &Hidpp, idx: u8, pid: u16) -> Option<Reading> {
    let feature = hidpp.feature_index(idx, 0x1004);
    if feature != 0 {
        if let Some(reading) = hidpp
            .call(idx, feature, 1, &[])
            .as_deref()
            .and_then(parse_unified_battery)
        {
            return Some(reading);
        }
    }
    let feature = hidpp.feature_index(idx, 0x1000);
    if feature != 0 {
        if let Some(reading) = hidpp
            .call(idx, feature, 0, &[])
            .as_deref()
            .and_then(parse_battery_status)
        {
            return Some(reading);
        }
    }
    let feature = hidpp.feature_index(idx, 0x1001);
    if feature != 0 {
        if let Some(reading) = hidpp
            .call(idx, feature, 0, &[])
            .as_deref()
            .and_then(parse_battery_voltage)
        {
            return Some(reading);
        }
    }
    let feature = hidpp.feature_index(idx, 0x1F20);
    if feature != 0 {
        if let Some(payload) = hidpp.call(idx, feature, 0, &[]) {
            if let Some(reading) = parse_adc_measurement(&payload, pid) {
                return Some(reading);
            }
        }
    }
    None
}

/// HID++ 1.0 devices: register 0x0D (percentage) or 0x07 (level 1..7).
fn read_battery_10(hidpp: &Hidpp, idx: u8) -> Option<Reading> {
    if let Reply::Answered(payload) = hidpp.request(idx, 0x81, 0x0D, &[], true, 500) {
        if let Some(reading) = parse_hidpp10_percent(&payload) {
            return Some(reading);
        }
    }
    if let Reply::Answered(payload) = hidpp.request(idx, 0x81, 0x07, &[], true, 500) {
        if let Some(reading) = parse_hidpp10_level(&payload) {
            return Some(reading);
        }
    }
    None
}

/// Reads DEVICE_NAME (0x0005): the name (functions 0 and 1) and the device type (function 2).
fn read_name_and_type(hidpp: &Hidpp, idx: u8) -> (Option<String>, Option<Kind>) {
    let feature = hidpp.feature_index(idx, 0x0005);
    if feature == 0 {
        return (None, None);
    }

    let mut name = None;
    if let Some(first) = hidpp.call(idx, feature, 0, &[]) {
        if let Some(&length) = first.first() {
            let length = usize::from(length);
            let mut assembled = String::new();
            // The name is fetched in chunks: function 1 takes the byte offset of the next chunk.
            while assembled.len() < length {
                let offset = assembled.len() as u8;
                let Some(chunk) = hidpp.call(idx, feature, 1, &[offset]) else {
                    break;
                };
                if chunk.is_empty() {
                    break;
                }
                let before = assembled.len();
                for &byte in &chunk {
                    if assembled.len() >= length || byte == 0 {
                        break;
                    }
                    assembled.push(char::from(byte));
                }
                if assembled.len() == before {
                    break;
                }
            }
            if !assembled.is_empty() {
                name = Some(prefixed_product_name(&assembled));
            }
        }
    }

    let kind = hidpp
        .call(idx, feature, 2, &[])
        .and_then(|payload| payload.first().copied())
        .map(kind_from_type);

    (name, kind)
}

/// Logitech names read as plain model names; anything else is prefixed for the device list.
fn prefixed_product_name(name: &str) -> String {
    if name.starts_with("Logitech") || name.starts_with("G ") || name.starts_with("MX") {
        name.to_string()
    } else {
        format!("Logitech {name}")
    }
}

/// DEVICE_INFORMATION (0x0003) `getDeviceInfo`: `[entity count][unit id x4][transport x2][model id x6]`.
///
/// The unit id identifies the physical device, so a mouse keeps one entry whether it is reached
/// through its receiver or directly over its charging cable (where it shows up under another
/// product id and device index).
fn read_unit_id(hidpp: &Hidpp, idx: u8) -> Option<String> {
    let feature = hidpp.feature_index(idx, 0x0003);
    if feature == 0 {
        return None;
    }
    let payload = hidpp.call(idx, feature, 0, &[])?;
    if payload.len() < 5 || payload[1..5].iter().all(|&byte| byte == 0) {
        return None;
    }
    Some(format!(
        "{:04X}{:04X}",
        u16::from_be_bytes([payload[1], payload[2]]),
        u16::from_be_bytes([payload[3], payload[4]])
    ))
}

// ---------------------------------------------------------------------------------------------
// HID++ enumeration
// ---------------------------------------------------------------------------------------------

/// HID++ short collection of a Logitech device (7 byte reports).
fn is_short_collection(info: &DeviceInfo, passthrough: bool) -> bool {
    match (info.usage_page(), info.usage()) {
        (0xFF00, 0x0001) => true,
        // The SUPERSTRIKE receiver exposes HID++ on FF43:0301 (short) and FF43:0302 (long).
        (0xFF43, 0x0301) => passthrough,
        _ => false,
    }
}

/// HID++ long collection of a Logitech device (20 byte reports).
fn is_long_collection(info: &DeviceInfo, passthrough: bool) -> bool {
    match (info.usage_page(), info.usage()) {
        (0xFF00, 0x0002) | (0xFF43, 0x0202) => true,
        (0xFF43, 0x0302) => passthrough,
        _ => false,
    }
}

/// Identifies the physical device a HID collection belongs to, so two receivers with the same
/// product id (e.g. two LIGHTSPEED C547 dongles) are polled separately. A collection path looks
/// like `\\?\hid#vid_046d&pid_c547&mi_02&col01#8&2a2b3c4d&0&0000#{guid}` and the collections of one
/// interface differ only in `&colNN` and the last `&NNNN` of the instance part. An empty string
/// means the path has another shape (all such paths then share one group).
fn physical_key(path: &str) -> String {
    let lowered = path.to_ascii_lowercase();
    let Some(first) = lowered.find('#') else {
        return String::new();
    };
    let Some(second) = lowered[first + 1..].find('#').map(|at| first + 1 + at) else {
        return String::new();
    };
    let Some(third) = lowered[second + 1..].find('#').map(|at| second + 1 + at) else {
        return String::new();
    };
    let mut hardware = lowered[first + 1..second].to_string();
    let mut instance = lowered[second + 1..third].to_string();
    if let Some(collection) = hardware.find("&col") {
        hardware.truncate(collection);
    }
    if let Some(last) = instance.rfind('&') {
        instance.truncate(last);
    }
    format!("{hardware}#{instance}")
}

fn path_of(info: &DeviceInfo) -> String {
    info.path().to_string_lossy().into_owned()
}

fn is_bluetooth_path(path: &str) -> bool {
    let lowered = path.to_ascii_lowercase();
    lowered.contains("{00001812-") || lowered.contains("{00001124-")
}

fn product_of(info: &DeviceInfo) -> String {
    info.product_string().unwrap_or("").trim_end().to_string()
}

/// One physical Logitech device as seen during a poll.
struct DeviceState {
    key: String,
    name: String,
    via: String,
    kind: Kind,
    percent: i32,
    level: String,
    charging: bool,
    millivolts: i32,
    grace_sec: i32,
}

impl DeviceState {
    fn new(key: String, name: &str, via: &str, kind: Kind, grace_sec: i32) -> Self {
        Self {
            key,
            name: name.to_string(),
            via: via.to_string(),
            kind,
            percent: -1,
            level: String::new(),
            charging: false,
            millivolts: 0,
            grace_sec,
        }
    }

    fn apply(&mut self, reading: Option<Reading>) -> bool {
        let Some(reading) = reading else {
            return false;
        };
        self.percent = reading.percent;
        self.charging = reading.charging;
        self.millivolts = reading.millivolts;
        if !reading.level.is_empty() {
            self.level = reading.level.to_string();
        }
        true
    }

    fn into_device(self) -> BatteryDevice {
        BatteryDevice {
            key: self.key,
            name: self.name,
            via: self.via,
            kind: self.kind.as_str().to_string(),
            percent: self.percent,
            level: self.level,
            detail: String::new(),
            charging: self.charging,
            asleep: false,
            connected: true,
            millivolts: self.millivolts,
            grace_sec: self.grace_sec,
        }
    }
}

/// True when something answers the HID++ 2.0 ping at index 0xFF, i.e. this is a direct link
/// (USB cable, Bluetooth or a receiver-less headset) rather than a receiver with paired devices.
fn answers_direct_ping(hidpp: &Hidpp) -> bool {
    match hidpp.request(0xFF, 0x00, 0x10 | SW_ID, PING_PARAMS, false, 400) {
        Reply::Answered(payload) => payload.len() >= 3 && payload[0] >= 2,
        _ => false,
    }
}

/// Polls one physical device (receiver, cable or Bluetooth link) given its HID++ collections.
/// `suffix` keeps the fallback keys of identical receivers apart.
fn poll_logitech_device(
    api: &HidApi,
    pid: u16,
    shorts: &[&DeviceInfo],
    longs: &[&DeviceInfo],
    suffix: &str,
) -> Vec<BatteryDevice> {
    if shorts.is_empty() && longs.is_empty() {
        return Vec::new();
    }
    let Some(hidpp) = Hidpp::open(api, shorts.first().copied(), longs.first().copied()) else {
        return Vec::new();
    };

    let primary = longs.first().or_else(|| shorts.first());
    let product = primary.map(|info| product_of(info)).unwrap_or_default();
    let is_receiver = product.contains("Receiver");

    // A Bluetooth HID path (HOGP service 1812, classic HID 1124) is always a direct link. A sleepy
    // Bluetooth mouse can miss the ping; probing it as a receiver would list it six times.
    let bluetooth = primary.is_some_and(|info| is_bluetooth_path(&path_of(info)));
    let passthrough = is_passthrough_dongle(pid);

    let indices: Vec<u8> = if passthrough {
        vec![1]
    } else if bluetooth || (!is_receiver && answers_direct_ping(&hidpp)) {
        vec![0xFF]
    } else {
        vec![1, 2, 3, 4, 5, 6]
    };

    // C534 keyboards can take over a second to wake; allow one extra ping per physical receiver.
    let mut wake_retry_available = pid == 0xC534;
    let mut devices = Vec::new();

    for idx in indices {
        let default_name = if idx == 0xFF && !product.is_empty() {
            product.as_str()
        } else {
            "Logitech wireless device"
        };
        let initial_kind = if passthrough {
            Kind::Mouse
        } else {
            guess_kind(default_name)
        };
        let mut state = DeviceState::new(
            format!("logi:{pid:04X}{suffix}:{idx}"),
            default_name,
            if idx == 0xFF {
                "USB / Bluetooth"
            } else {
                "Logitech receiver"
            },
            initial_kind,
            if idx == 0xFF { 0 } else { 1800 },
        );

        // Logi Bolt (BLE-based) devices can take ~600-800 ms to wake from BLE latency on the initial
        // ping, whereas empty or offline receiver slots return a 0x8F error in ~20 ms.
        let ping_timeout = if idx == 0xFF { 400 } else { 1000 };
        let mut reply = hidpp.request(idx, 0x00, 0x10 | SW_ID, PING_PARAMS, false, ping_timeout);
        if idx != 0xFF && wake_retry_available && matches!(reply, Reply::Timeout) {
            wake_retry_available = false;
            // A second ping to an already waking keyboard usually answers within 200 ms. Keep the
            // reply window; never retry explicit receiver errors.
            reply = hidpp.request(idx, 0x00, 0x10 | SW_ID, PING_PARAMS, false, ping_timeout);
        }

        let mut found = false;
        match reply {
            Reply::Answered(payload) if payload.len() >= 3 && payload[0] >= 2 => {
                let (name, kind) = read_name_and_type(&hidpp, idx);
                if let Some(name) = name {
                    state.name = name;
                }
                if let Some(kind) = kind {
                    state.kind = kind;
                }
                found = state.apply(read_battery_20(&hidpp, idx, pid));
                if found {
                    if let Some(unit) = read_unit_id(&hidpp, idx) {
                        state.key = format!("logi:unit:{unit}");
                        // Unplugging the cable hands a receiver device back to its receiver; keep
                        // the entry for a minute so it does not blink out while the link comes
                        // back. Over Bluetooth a sleeping device misses reads for minutes.
                        if idx == 0xFF {
                            state.grace_sec = if bluetooth { 1800 } else { 60 };
                        }
                    }
                }
                if found
                    && state.kind == Kind::Other
                    && longs.first().is_some_and(|info| info.usage_page() == 0xFF43)
                {
                    state.kind = Kind::Headset;
                }
            }
            // Error 0x01 "invalid sub id": a HID++ 1.0 device.
            Reply::Error(0x01) => {
                found = state.apply(read_battery_10(&hidpp, idx));
            }
            _ => {}
        }

        if found {
            if state.kind == Kind::Other {
                state.kind = guess_kind(&state.name);
            }
            devices.push(state.into_device());
        }
    }

    devices
}

/// The classic HID++ pass: every unclaimed Logitech product, grouped per physical device.
pub(super) fn probe_hidpp(
    api: &HidApi,
    infos: &[DeviceInfo],
    claimed: &mut HashSet<(u16, u16)>,
    out: &mut Vec<BatteryDevice>,
) {
    let mut products: Vec<(u16, u16)> = infos
        .iter()
        .filter(|info| info.vendor_id() == LOGITECH_VID)
        .map(|info| (info.vendor_id(), info.product_id()))
        .collect();
    products.sort_unstable();
    products.dedup();

    for (vid, pid) in products {
        if claimed.contains(&(vid, pid)) {
            continue;
        }
        let passthrough = is_passthrough_dongle(pid);
        let shorts: Vec<&DeviceInfo> = infos
            .iter()
            .filter(|info| {
                info.vendor_id() == vid
                    && info.product_id() == pid
                    && is_short_collection(info, passthrough)
            })
            .collect();
        let longs: Vec<&DeviceInfo> = infos
            .iter()
            .filter(|info| {
                info.vendor_id() == vid
                    && info.product_id() == pid
                    && is_long_collection(info, passthrough)
            })
            .collect();

        // One group per physical device: its short and long HID++ collections.
        let mut groups: Vec<String> = Vec::new();
        for info in shorts.iter().chain(longs.iter()) {
            let key = physical_key(&path_of(info));
            if !groups.contains(&key) {
                groups.push(key);
            }
        }

        let mut any = false;
        for (index, group) in groups.iter().enumerate() {
            let group_shorts: Vec<&DeviceInfo> = shorts
                .iter()
                .copied()
                .filter(|info| physical_key(&path_of(info)) == *group)
                .collect();
            let group_longs: Vec<&DeviceInfo> = longs
                .iter()
                .copied()
                .filter(|info| physical_key(&path_of(info)) == *group)
                .collect();
            // Keys of the first device stay as they were; a second identical receiver gets "#2".
            let suffix = if index == 0 {
                String::new()
            } else {
                format!("#{}", index + 1)
            };
            let devices = poll_logitech_device(api, pid, &group_shorts, &group_longs, &suffix);
            if !devices.is_empty() {
                any = true;
                out.extend(devices);
            }
        }

        if any {
            claimed.insert((vid, pid));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hidpp_reply_matching_ignores_foreign_reports_and_reads_errors() {
        let reply = decode_reply(0x02, 0x04, 0x11, &[0x11, 0x02, 0x04, 0x11, 87, 0, 1]);
        assert_eq!(reply, Some(Reply::Answered(vec![87, 0, 1])));

        let error = decode_reply(
            0x02,
            0x04,
            0x11,
            &[0x10, 0x02, 0xFF, 0x04, 0x11, 0x09, 0x00],
        );
        assert_eq!(error, Some(Reply::Error(0x09)));

        // Another device index, another feature or another app's software id is not ours.
        assert_eq!(decode_reply(0x02, 0x04, 0x11, &[0x11, 0x03, 0x04, 0x11, 87]), None);
        assert_eq!(decode_reply(0x02, 0x04, 0x11, &[0x11, 0x02, 0x07, 0x11, 87]), None);
        assert_eq!(decode_reply(0x02, 0x04, 0x11, &[0x11, 0x02, 0x04, 0x1D, 87]), None);
        assert_eq!(decode_reply(0x02, 0x04, 0x11, &[0x00, 0x02, 0x04, 0x11]), None);
    }

    #[test]
    fn product_names_get_the_logitech_prefix_only_when_missing() {
        assert_eq!(prefixed_product_name("MX Master 3S"), "MX Master 3S");
        assert_eq!(prefixed_product_name("Logitech Pebble"), "Logitech Pebble");
        assert_eq!(prefixed_product_name("G915"), "Logitech G915");
        assert_eq!(prefixed_product_name("M720 Triathlon"), "Logitech M720 Triathlon");
    }

    #[test]
    fn physical_key_groups_the_collections_of_one_interface() {
        let short = r"\\?\hid#vid_046d&pid_c547&mi_02&col01#8&2a2b3c4d&0&0000#{guid}";
        let long = r"\\?\hid#vid_046d&pid_c547&mi_02&col02#8&2a2b3c4d&0&0001#{guid}";
        let second = r"\\?\hid#vid_046d&pid_c547&mi_02&col01#8&9f8e7d6c&0&0000#{guid}";
        assert_eq!(physical_key(short), physical_key(long));
        assert_ne!(physical_key(short), physical_key(second));
        assert_eq!(physical_key(r"\?\hid#vid_046d&pid_c547"), "");
    }
}
