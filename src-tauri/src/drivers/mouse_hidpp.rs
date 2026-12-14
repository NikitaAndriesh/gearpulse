//! Native Logitech HID++ 2.0 mouse configurator.
//!
//! Reads and writes the mouse-only HID++ 2.0 features of Logitech mice (MX Master 3S, MX
//! Anywhere, Lift, M720, ERGO, trackballs, ...) over a Unifying / Bolt / LIGHTSPEED receiver, a
//! USB cable or a Bluetooth link, without Logi Options+:
//!
//! - `0x0005` DEVICE_NAME_AND_TYPE: name chunks and the device type used to filter mice and
//!   trackballs out of a receiver's slot table,
//! - `0x2201` ADJUSTABLE_DPI: function 1 DPI list, function 2 current DPI, function 3 set DPI,
//! - `0x2111` SMART_SHIFT_ENHANCED (MX Master 3S) and `0x2110` SMART_SHIFT: function 1 / 0
//!   `getRatchetControlMode`, function 2 / 1 `setRatchetControlMode`,
//! - `0x2121` HI_RES_SCROLLING: function 1 `getWheelMode`, function 2 `setWheelMode`,
//! - `0x2150` THUMB_WHEEL: function 1 `getThumbwheelStatus`, function 2
//!   `setThumbwheelReporting` (reporting flag + inversion flag),
//! - `0x1814` CHANGE_HOST: function 0 `getHostInfo`, function 1 `setCurrentHost`.
//!
//! Message layout: `[report][device index][feature index][function << 4 | sw id][params...]`,
//! where report `0x10` is the short (7 byte) and `0x11` the long (20 byte) report. Error replies
//! are `[.., 0xFF, feature, function | sw, code]`. Every feature index is resolved through IRoot
//! (`0x0000`) function 0, so no per-model table is needed. Receiver-paired devices answer on
//! slots `1..=6`; direct links (USB cable, Bluetooth, single-device dongles) answer on `0xFF`.
//!
//! Public keys have the shape `hidpp:{product_id:04X}:{slot:02X}` (for example
//! `hidpp:046D:01` for a mouse on the first slot of a 046D receiver and `hidpp:046D:FF` for a
//! mouse on a cable or Bluetooth link).
//!
//! The 0x2111 functions follow Logitech's SmartShift Enhanced feature: function 1 reads and
//! function 2 writes the ratchet control mode, while function 0 is `getCapabilities` (bit 0 =
//! tunable torque). The legacy 0x2110 feature reads on function 0 and writes on function 1.

use std::collections::HashSet;
use std::time::{Duration, Instant};

#[cfg(windows)]
mod windows;
#[cfg(windows)]
pub(crate) use windows::prepare;
#[cfg(windows)]
use windows::{inventory, open_info, DeviceInfo, HidApi, HidDevice};
#[cfg(not(windows))]
use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};

#[cfg(not(windows))]
use crate::drivers::open_info;

#[cfg(not(windows))]
fn inventory() -> Result<(std::sync::Arc<HidApi>, Vec<DeviceInfo>), String> {
    let api = crate::drivers::hid_context::current()?;
    let infos = api.device_list().cloned().collect();
    Ok((api, infos))
}

const LOGITECH_VID: u16 = 0x046D;

/// Our HID++ software id; replies addressed to other apps (G HUB, Options+) carry theirs.
/// Differs from the battery poller's 0x0D so neither module can take the other's reply.
const SW_ID: u8 = 0x0E;

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;

/// Ping payload for IRoot (0x0000) function 1 (`getProtocolVersion`); the reply's first parameter
/// is the HID++ major version.
const PING_PARAMS: &[u8] = &[0x00, 0x00, 0x5A];

const FEATURE_ROOT: u16 = 0x0000;
const FEATURE_DEVICE_NAME: u16 = 0x0005;
const FEATURE_CHANGE_HOST: u16 = 0x1814;
const FEATURE_SMART_SHIFT: u16 = 0x2110;
const FEATURE_SMART_SHIFT_ENHANCED: u16 = 0x2111;
const FEATURE_HI_RES_WHEEL: u16 = 0x2121;
const FEATURE_THUMB_WHEEL: u16 = 0x2150;
const FEATURE_ADJUSTABLE_DPI: u16 = 0x2201;

/// `0x2121` wheel mode flags.
const WHEEL_HI_RES: u8 = 0x02;
const WHEEL_INVERTED: u8 = 0x04;

/// `0x2111` / `0x2110` ratchet control wheel modes.
const RATCHET_FREESPIN: u8 = 0x01;
const RATCHET_RATCHET: u8 = 0x02;

/// Highest auto-disengage threshold the firmware documents; 0 means "manual / off".
const MAX_AUTO_DISENGAGE: u8 = 50;

/// Upper bound on expanded DPI list entries, so a corrupt step marker cannot allocate forever.
const MAX_DPI_VALUES: usize = 4096;

/// LIGHTSPEED dongles that speak only HID++ 2.0 and relay a single paired device: the dongle itself
/// answers the ping on index 0xFF (it has no mouse features) and the mouse is on index 1.
/// 046D:C54F = PRO X3 SUPERSTRIKE dongle (Solaar, "PASSTHROUGH_DONGLE_IDS").
fn is_passthrough_dongle(pid: u16) -> bool {
    pid == 0xC54F
}

// ---------------------------------------------------------------------------------------------
// Public models
// ---------------------------------------------------------------------------------------------

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidppMouseInfo {
    pub buttons: Vec<buttons::Button>,
    /// `hidpp:{product_id:04X}:{slot:02X}`.
    pub key: HidppMouseTarget,
    pub name: String,
    pub product_id: u16,
    pub slot: u8,
    pub dpi: Option<u16>,
    pub dpi_min: Option<u16>,
    pub dpi_max: Option<u16>,
    pub dpi_step: Option<u16>,
    pub smartshift_supported: bool,
    /// `"ratchet"` or `"freespin"`.
    pub smartshift_wheel_mode: Option<String>,
    /// Auto-disengage threshold 0..=50; 0 = off / manual.
    pub smartshift_auto_disengage: Option<u8>,
    pub hires_supported: bool,
    pub hires_enabled: Option<bool>,
    pub hires_inverted: Option<bool>,
    pub thumb_wheel_supported: bool,
    pub thumb_wheel_inverted: Option<bool>,
    /// Number of Easy-Switch hosts, e.g. 3.
    pub easy_switch_hosts: Option<u8>,
    /// 0-based index of the active host.
    pub easy_switch_current: Option<u8>,
}

/// The existing Tauri command accepts either an ordinary device key or the
/// explicit target sent by the Easy-Switch confirmation handler.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged, rename_all_fields = "camelCase")]
pub enum HidppMouseTarget {
    Device(String),
    ConfirmedHostSwitch { device_key: String, host_index: u8 },
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidppMousePatch {
    pub assignment: Option<[u16; 2]>,
    pub key: HidppMouseTarget,
    pub dpi: Option<u16>,
    /// `"ratchet"` or `"freespin"`.
    pub smartshift_wheel_mode: Option<String>,
    /// 0..=50; 0 = off / manual.
    pub smartshift_auto_disengage: Option<u8>,
    pub hires_enabled: Option<bool>,
    pub hires_inverted: Option<bool>,
    pub thumb_wheel_inverted: Option<bool>,
    /// Kept to reject the legacy shortcut and old wire requests before opening HID.
    pub switch_to_host: Option<u8>,
}

// ---------------------------------------------------------------------------------------------
// HID++ transport
// ---------------------------------------------------------------------------------------------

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
    // A receiver can reject a HID++ 2.0 ping using the older 0x8F error
    // envelope. Waiting for another reply costs a full timeout per empty slot.
    if matches!(raw[2], 0xFF | 0x8F) && raw[3] == b2 && raw[4] == b3 {
        return Some(Reply::Error(raw[5]));
    }
    None
}

/// A device's HID++ short and long collections, opened for requests.
struct HidppLink {
    short: Option<HidDevice>,
    long: Option<HidDevice>,
}

impl HidppLink {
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

        for interface in [self.short.as_ref(), self.long.as_ref()]
            .into_iter()
            .flatten()
        {
            let mut stale = [0u8; 64];
            for _ in 0..32 {
                if !matches!(interface.read_timeout(&mut stale, 0), Ok(n) if n > 0) {
                    break;
                }
            }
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
            for interface in [self.long.as_ref(), self.short.as_ref()]
                .into_iter()
                .flatten()
            {
                loop {
                    if Instant::now() >= deadline {
                        return Reply::Timeout;
                    }
                    let left = deadline.saturating_duration_since(Instant::now());
                    let wait = i32::try_from(left.as_millis())
                        .unwrap_or(i32::MAX)
                        .clamp(1, 15);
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
        match self.request(idx, feature, (function << 4) | SW_ID, params, false, 500) {
            Reply::Answered(payload) => Some(payload),
            _ => None,
        }
    }

    /// Resolve a feature id to its per-device feature index (0 = absent).
    fn feature_index(&self, idx: u8, feature_id: u16) -> u8 {
        let params = [(feature_id >> 8) as u8, feature_id as u8];
        self.call(idx, FEATURE_ROOT as u8, 0, &params)
            .and_then(|payload| payload.first().copied())
            .unwrap_or(0)
    }
}

/// HID++ 2.0 ping: the reply's first parameter is the protocol major version.
fn ping(link: &HidppLink, idx: u8, timeout_ms: i32) -> bool {
    match link.request(
        idx,
        FEATURE_ROOT as u8,
        0x10 | SW_ID,
        PING_PARAMS,
        false,
        timeout_ms,
    ) {
        Reply::Answered(payload) => payload.len() >= 3 && payload[0] >= 2,
        _ => false,
    }
}

/// True when something answers the HID++ 2.0 ping at index 0xFF, i.e. this is a direct link
/// (USB cable, Bluetooth or a receiver-less headset) rather than a receiver with paired devices.
fn answers_direct_ping(link: &HidppLink) -> bool {
    ping(link, 0xFF, 400)
}

// ---------------------------------------------------------------------------------------------
// Pure feature parsers (unit tested)
// ---------------------------------------------------------------------------------------------

/// DPI range decoded from `0x2201` function 1.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct DpiSpec {
    min: u16,
    max: u16,
    step: Option<u16>,
}

/// Parse a `0x2201` function 1 DPI list.
///
/// The payload is a run of big-endian 16-bit values terminated by `0x0000`. A value whose top
/// three bits are `111` (`0xE000 | step`) is a step marker: it extends the list from the previous
/// value up to the following value with that step, which is how Logitech encodes the usual
/// `step 50, min 200, max 8000` range of MX mice.
fn parse_dpi_list(bytes: &[u8]) -> Option<DpiSpec> {
    let mut values: Vec<u16> = Vec::new();
    let mut step = None;
    let mut cursor = 0;

    while cursor + 1 < bytes.len() {
        let value = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
        cursor += 2;
        if value == 0 {
            break;
        }
        if value >> 13 == 0b111 {
            let marker_step = value & 0x1FFF;
            if marker_step == 0 || cursor + 1 >= bytes.len() {
                return None;
            }
            let last = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]);
            cursor += 2;
            step = Some(marker_step);
            if last == 0 {
                break;
            }
            let mut next = values
                .last()
                .copied()
                .unwrap_or(0)
                .saturating_add(marker_step);
            while next <= last && values.len() < MAX_DPI_VALUES {
                values.push(next);
                next = match next.checked_add(marker_step) {
                    Some(next) => next,
                    None => break,
                };
            }
            // Non-divisible firmware ranges still must report their real upper bound.
            if values.last().copied() != Some(last) && values.len() < MAX_DPI_VALUES {
                values.push(last);
            }
        } else {
            values.push(value);
        }
        if values.len() >= MAX_DPI_VALUES {
            break;
        }
    }

    let &min = values.first()?;
    let &max = values.last()?;
    if min == 0 || max < min {
        return None;
    }
    let step = step.or_else(|| {
        values
            .windows(2)
            .map(|pair| pair[1] - pair[0])
            .filter(|delta| *delta > 0)
            .min()
    });
    Some(DpiSpec { min, max, step })
}

/// `0x2201` function 2 reply: `[sensor][dpi hi][dpi lo][default hi][default lo]`, where a zero
/// current DPI means "use the default value" (Solaar's `validate_read`).
fn parse_sensor_dpi(payload: &[u8]) -> Option<u16> {
    let at = |offset: usize| u16::from_be_bytes([payload[offset], payload[offset + 1]]);
    if payload.len() >= 5 {
        let current = at(1);
        if current != 0 {
            return Some(current);
        }
        let default = at(3);
        return (default != 0).then_some(default);
    }
    match payload.len() {
        3 => {
            let current = at(1);
            (current != 0).then_some(current)
        }
        2 => {
            let current = at(0);
            (current != 0).then_some(current)
        }
        _ => None,
    }
}

/// Parameters of `0x2201` function 3 `setSensorDpi`: sensor 0, then the 16-bit DPI.
fn dpi_params(dpi: u16) -> [u8; 3] {
    [0x00, (dpi >> 8) as u8, dpi as u8]
}

/// `0x2111` / `0x2110` function 0 / 1 `getRatchetControlMode` reply:
/// `[wheelMode][autoDisengage][autoDisengageDefault]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RatchetState {
    mode: u8,
    auto_disengage: u8,
    default_auto: u8,
}

fn parse_ratchet_control(payload: &[u8]) -> Option<RatchetState> {
    let mode = *payload.first()?;
    let auto_disengage = normalize_auto(payload.get(1).copied().unwrap_or(0));
    let default_auto = normalize_auto(payload.get(2).copied().unwrap_or(auto_disengage));
    Some(RatchetState {
        mode,
        auto_disengage,
        default_auto,
    })
}

/// The firmware uses 0xFF for "always ratcheted"; expose the documented 0..=50 scale.
fn normalize_auto(value: u8) -> u8 {
    value.min(MAX_AUTO_DISENGAGE)
}

fn ratchet_mode_name(mode: u8) -> Option<&'static str> {
    match mode {
        RATCHET_FREESPIN => Some("freespin"),
        RATCHET_RATCHET => Some("ratchet"),
        _ => None,
    }
}

fn ratchet_mode_value(name: &str) -> Option<u8> {
    match name.to_ascii_lowercase().as_str() {
        "freespin" | "free-spin" | "free" => Some(RATCHET_FREESPIN),
        "ratchet" | "ratcheted" => Some(RATCHET_RATCHET),
        _ => None,
    }
}

/// `0x2111` writes only `[wheelMode][autoDisengage]` (torque is the untouched third byte), while
/// `0x2110` carries the explicit `autoDisengageDefault` as its third parameter.
fn ratchet_write_params(enhanced: bool, mode: u8, auto_disengage: u8, default_auto: u8) -> Vec<u8> {
    if enhanced {
        vec![mode, auto_disengage]
    } else {
        vec![mode, auto_disengage, default_auto]
    }
}

/// `0x2121` function 1 `getWheelMode`: a single flag byte.
fn parse_wheel_mode(payload: &[u8]) -> Option<u8> {
    payload.first().copied()
}

fn wheel_mode_hires(mode: u8) -> bool {
    mode & WHEEL_HI_RES != 0
}

fn wheel_mode_inverted(mode: u8) -> bool {
    mode & WHEEL_INVERTED != 0
}

/// Changes only the requested `0x2121` flags; the diversion flag and reserved bits stay as read.
fn compose_wheel_mode(current: u8, hires: Option<bool>, inverted: Option<bool>) -> u8 {
    let mut mode = current;
    if let Some(hires) = hires {
        mode = if hires {
            mode | WHEEL_HI_RES
        } else {
            mode & !WHEEL_HI_RES
        };
    }
    if let Some(inverted) = inverted {
        mode = if inverted {
            mode | WHEEL_INVERTED
        } else {
            mode & !WHEEL_INVERTED
        };
    }
    mode
}

/// `0x2150` function 1 `getThumbwheelStatus`: byte 0 bit 0 = reporting, byte 1 bit 0 = inverted
/// (older firmware packs the invert flag into byte 0 bit 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ThumbStatus {
    reporting: bool,
    inverted: bool,
}

fn parse_thumb_status(payload: &[u8]) -> Option<ThumbStatus> {
    let first = *payload.first()?;
    let reporting = first & 0x01 != 0;
    let inverted = if payload.len() >= 2 {
        payload[1] & 0x01 != 0
    } else {
        first & 0x02 != 0
    };
    Some(ThumbStatus {
        reporting,
        inverted,
    })
}

/// `0x2150` function 2 `setThumbwheelReporting(reporting, invert)`: keep the reporting flag the
/// device currently has, change only the inversion bit.
fn compose_thumb_status(current: ThumbStatus, inverted: bool) -> [u8; 2] {
    [u8::from(current.reporting), u8::from(inverted)]
}

/// `0x1814` function 0 `getHostInfo`: `[hostCount][currentHost]`.
fn parse_host_info(payload: &[u8]) -> Option<(u8, u8)> {
    if payload.len() < 2 {
        return None;
    }
    let hosts = payload[0];
    let current = payload[1];
    if hosts == 0 || current >= hosts {
        return None;
    }
    Some((hosts, current))
}

/// Pointer device types from `0x0005` function 2 (mouse, touchpad, trackball).
fn is_pointer_kind(kind: Option<u8>) -> bool {
    matches!(kind, Some(0x03..=0x05))
}

/// Keeps mice and trackballs, drops keyboards, numpads and remote controls unless they still
/// expose a pointer-only feature (a receiver slot with no device type is decided by features).
fn should_include_device(
    kind: Option<u8>,
    has_dpi: bool,
    has_thumb_wheel: bool,
    has_smartshift: bool,
) -> bool {
    if is_pointer_kind(kind) {
        return true;
    }
    if matches!(kind, Some(0x00..=0x02)) {
        return false;
    }
    has_dpi || has_thumb_wheel || has_smartshift
}

fn mouse_key(product_id: u16, slot: u8) -> String {
    format!("hidpp:{product_id:04X}:{slot:02X}")
}

fn parse_mouse_key(key: &str) -> Option<(u16, u8)> {
    let mut parts = key.split(':');
    if !parts.next()?.eq_ignore_ascii_case("hidpp") {
        return None;
    }
    let product_id = u16::from_str_radix(parts.next()?, 16).ok()?;
    let slot = u8::from_str_radix(parts.next()?, 16).ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some((product_id, slot))
}

// ---------------------------------------------------------------------------------------------
// Device enumeration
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

fn path_of(info: &DeviceInfo) -> String {
    info.path().to_string_lossy().into_owned()
}

fn product_of(info: &DeviceInfo) -> String {
    info.product_string().unwrap_or("").trim_end().to_string()
}

fn is_bluetooth_path(path: &str) -> bool {
    let lowered = path.to_ascii_lowercase();
    lowered.contains("{00001812-") || lowered.contains("{00001124-")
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

/// One physical Logitech device (receiver, cable or Bluetooth link) with its HID++ collections.
struct HidppGroup<'a> {
    product_id: u16,
    shorts: Vec<&'a DeviceInfo>,
    longs: Vec<&'a DeviceInfo>,
}

/// Groups the HID++ collections of every Logitech product under its physical device.
fn hidpp_groups(infos: &[DeviceInfo]) -> Vec<HidppGroup<'_>> {
    let mut products: Vec<u16> = infos
        .iter()
        .filter(|info| info.vendor_id() == LOGITECH_VID)
        .map(|info| info.product_id())
        .collect();
    products.sort_unstable();
    products.dedup();

    let mut groups = Vec::new();
    for pid in products {
        let passthrough = is_passthrough_dongle(pid);
        let shorts: Vec<&DeviceInfo> = infos
            .iter()
            .filter(|info| {
                info.vendor_id() == LOGITECH_VID
                    && info.product_id() == pid
                    && is_short_collection(info, passthrough)
            })
            .collect();
        let longs: Vec<&DeviceInfo> = infos
            .iter()
            .filter(|info| {
                info.vendor_id() == LOGITECH_VID
                    && info.product_id() == pid
                    && is_long_collection(info, passthrough)
            })
            .collect();

        let mut keys: Vec<String> = Vec::new();
        for info in shorts.iter().chain(longs.iter()) {
            let key = physical_key(&path_of(info));
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
        for key in keys {
            let group_shorts: Vec<&DeviceInfo> = shorts
                .iter()
                .copied()
                .filter(|info| physical_key(&path_of(info)) == key)
                .collect();
            let group_longs: Vec<&DeviceInfo> = longs
                .iter()
                .copied()
                .filter(|info| physical_key(&path_of(info)) == key)
                .collect();
            groups.push(HidppGroup {
                product_id: pid,
                shorts: group_shorts,
                longs: group_longs,
            });
        }
    }
    groups
}

/// Receiver slots (`1..=6`) or the direct link index (`0xFF`) for one physical device.
fn probe_indices(link: &HidppLink, group: &HidppGroup<'_>) -> Vec<u8> {
    if is_passthrough_dongle(group.product_id) {
        return vec![1];
    }
    let primary = group.longs.first().or_else(|| group.shorts.first());
    let product = primary.map(|info| product_of(info)).unwrap_or_default();
    let is_receiver = product.to_ascii_lowercase().contains("receiver");
    // A Bluetooth HID path (HOGP service 1812, classic HID 1124) is always a direct link. A sleepy
    // Bluetooth mouse can miss the ping; probing it as a receiver would list it six times.
    let bluetooth = primary.is_some_and(|info| is_bluetooth_path(&path_of(info)));
    if bluetooth || (!is_receiver && answers_direct_ping(link)) {
        vec![0xFF]
    } else {
        vec![1, 2, 3, 4, 5, 6]
    }
}

/// Reads DEVICE_NAME_AND_TYPE (0x0005): the name (functions 0 and 1) and the device type (2).
fn read_name_and_type(link: &HidppLink, idx: u8, feature: u8) -> (Option<String>, Option<u8>) {
    let mut name = None;
    if let Some(first) = link.call(idx, feature, 0, &[]) {
        if let Some(&length) = first.first() {
            let length = usize::from(length);
            let mut assembled = String::new();
            // The name is fetched in chunks: function 1 takes the byte offset of the next chunk.
            while assembled.len() < length {
                let offset = assembled.len() as u8;
                let Some(chunk) = link.call(idx, feature, 1, &[offset]) else {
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
                name = Some(assembled);
            }
        }
    }

    let kind = link
        .call(idx, feature, 2, &[])
        .and_then(|payload| payload.first().copied());

    (name, kind)
}

// ---------------------------------------------------------------------------------------------
// Feature reads
// ---------------------------------------------------------------------------------------------

/// `0x2201` function 1: the DPI list, fetched in chunks until the list terminator arrives.
fn read_dpi_spec(link: &HidppLink, idx: u8, feature: u8) -> Option<DpiSpec> {
    let mut bytes = Vec::new();
    for chunk in 0..=7u8 {
        let Some(payload) = link.call(idx, feature, 1, &[0x00, 0x00, chunk]) else {
            break;
        };
        // The first reply byte is a header/echo byte on Logitech firmware; the list follows it.
        if payload.len() < 2 {
            break;
        }
        bytes.extend_from_slice(&payload[1..]);
        if bytes.ends_with(&[0x00, 0x00]) {
            break;
        }
    }
    parse_dpi_list(&bytes)
}

/// `0x2201` function 2: the current sensor DPI.
fn read_sensor_dpi(link: &HidppLink, idx: u8, feature: u8) -> Option<u16> {
    let payload = link.call(idx, feature, 2, &[])?;
    parse_sensor_dpi(&payload)
}

/// `0x2111` function 1 or `0x2110` function 0, whichever feature the device has.
fn read_smartshift(
    link: &HidppLink,
    idx: u8,
    enhanced: u8,
    legacy: u8,
) -> Option<(RatchetState, bool)> {
    if enhanced != 0 {
        if let Some(state) = link
            .call(idx, enhanced, 1, &[])
            .as_deref()
            .and_then(parse_ratchet_control)
        {
            return Some((state, true));
        }
    }
    if legacy != 0 {
        if let Some(state) = link
            .call(idx, legacy, 0, &[])
            .as_deref()
            .and_then(parse_ratchet_control)
        {
            return Some((state, false));
        }
    }
    None
}

/// `0x2121` function 1: the wheel mode flag byte.
fn read_wheel_mode(link: &HidppLink, idx: u8, feature: u8) -> Option<u8> {
    link.call(idx, feature, 1, &[])
        .as_deref()
        .and_then(parse_wheel_mode)
}

/// `0x2150` function 1: reporting and inversion flags.
fn read_thumb_status(link: &HidppLink, idx: u8, feature: u8) -> Option<ThumbStatus> {
    link.call(idx, feature, 1, &[])
        .as_deref()
        .and_then(parse_thumb_status)
}

/// `0x1814` function 0: host count and the 0-based active host.
fn read_host_info(link: &HidppLink, idx: u8, feature: u8) -> Option<(u8, u8)> {
    link.call(idx, feature, 0, &[])
        .as_deref()
        .and_then(parse_host_info)
}

/// Reads every supported mouse feature of one device; `None` when the device is not a pointer.
fn read_mouse_info(link: &HidppLink, idx: u8, product_id: u16) -> Option<HidppMouseInfo> {
    let ping_timeout = if idx == 0xFF { 400 } else { 1000 };
    if !ping(link, idx, ping_timeout) {
        return None;
    }

    let name_feature = link.feature_index(idx, FEATURE_DEVICE_NAME);
    let (name, kind) = if name_feature != 0 {
        read_name_and_type(link, idx, name_feature)
    } else {
        (None, None)
    };

    let dpi_feature = link.feature_index(idx, FEATURE_ADJUSTABLE_DPI);
    let smartshift_enhanced = link.feature_index(idx, FEATURE_SMART_SHIFT_ENHANCED);
    let smartshift_legacy = link.feature_index(idx, FEATURE_SMART_SHIFT);
    let hires_feature = link.feature_index(idx, FEATURE_HI_RES_WHEEL);
    let thumb_feature = link.feature_index(idx, FEATURE_THUMB_WHEEL);
    let host_feature = link.feature_index(idx, FEATURE_CHANGE_HOST);

    let has_dpi = dpi_feature != 0;
    let has_thumb_wheel = thumb_feature != 0;
    let has_smartshift = smartshift_enhanced != 0 || smartshift_legacy != 0;
    if !should_include_device(kind, has_dpi, has_thumb_wheel, has_smartshift) {
        return None;
    }

    let dpi = if has_dpi {
        read_sensor_dpi(link, idx, dpi_feature)
    } else {
        None
    };
    let spec = if has_dpi {
        read_dpi_spec(link, idx, dpi_feature)
    } else {
        None
    };
    let (dpi_min, dpi_max, dpi_step) = match spec {
        Some(spec) => (Some(spec.min), Some(spec.max), spec.step),
        None => (None, None, None),
    };

    let ratchet = read_smartshift(link, idx, smartshift_enhanced, smartshift_legacy);
    let (smartshift_wheel_mode, smartshift_auto_disengage) = match ratchet {
        Some((state, _)) => (
            ratchet_mode_name(state.mode).map(str::to_string),
            Some(state.auto_disengage),
        ),
        None => (None, None),
    };

    let wheel_mode = if hires_feature != 0 {
        read_wheel_mode(link, idx, hires_feature)
    } else {
        None
    };
    let thumb_status = if has_thumb_wheel {
        read_thumb_status(link, idx, thumb_feature)
    } else {
        None
    };
    let hosts = if host_feature != 0 {
        read_host_info(link, idx, host_feature)
    } else {
        None
    };

    Some(HidppMouseInfo {
        buttons: buttons::read(link, idx),
        key: HidppMouseTarget::Device(mouse_key(product_id, idx)),
        name: name.unwrap_or_else(|| "Logitech mouse".to_string()),
        product_id,
        slot: idx,
        dpi,
        dpi_min,
        dpi_max,
        dpi_step,
        smartshift_supported: has_smartshift,
        smartshift_wheel_mode,
        smartshift_auto_disengage,
        hires_supported: hires_feature != 0,
        hires_enabled: wheel_mode.map(wheel_mode_hires),
        hires_inverted: wheel_mode.map(wheel_mode_inverted),
        thumb_wheel_supported: has_thumb_wheel,
        thumb_wheel_inverted: thumb_status.map(|status| status.inverted),
        easy_switch_hosts: hosts.map(|(hosts, _)| hosts),
        easy_switch_current: hosts.map(|(_, current)| current),
    })
}

// ---------------------------------------------------------------------------------------------
// Feature writes
// ---------------------------------------------------------------------------------------------

/// `0x2201` function 3: set the sensor DPI. Returns whether the device acknowledged.
fn write_dpi(link: &HidppLink, idx: u8, feature: u8, dpi: u16) -> bool {
    link.call(idx, feature, 3, &dpi_params(dpi)).is_some()
}

/// `0x2111` function 2 or `0x2110` function 1: set wheel mode and auto-disengage threshold.
fn write_smartshift(
    link: &HidppLink,
    idx: u8,
    feature: u8,
    enhanced: bool,
    state: RatchetState,
    mode: u8,
    auto_disengage: u8,
) -> bool {
    let params = ratchet_write_params(enhanced, mode, auto_disengage, state.default_auto);
    link.call(idx, feature, if enhanced { 2 } else { 1 }, &params)
        .is_some()
}

/// `0x2121` function 2: write the wheel mode flags.
fn write_wheel_mode(link: &HidppLink, idx: u8, feature: u8, mode: u8) -> bool {
    link.call(idx, feature, 2, &[mode]).is_some()
}

/// `0x2150` function 2: write the reporting and inversion flags.
fn write_thumb_status(link: &HidppLink, idx: u8, feature: u8, params: [u8; 2]) -> bool {
    link.call(idx, feature, 2, &params).is_some()
}

mod buttons;
mod configuration;
pub use configuration::{apply_hidpp_mouse_patch, scan_hidpp_mice};
