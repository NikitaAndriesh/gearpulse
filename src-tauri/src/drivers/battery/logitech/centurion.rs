//! Centurion headsets: G PRO X 2 LIGHTSPEED, G522 LIGHTSPEED and ASTRO A20 X.

use std::collections::HashSet;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::LOGITECH_VID;
use crate::drivers::{hid_drain, open_info};
use crate::models::BatteryDevice;

/// Not HID++ on FF43: Logitech's "Centurion" transport on the vendor collection FFA0:0001, 64-byte
/// output / input report 51 (G522 and A20 X: prefix `50 23`). Protocol as documented by
/// HeadsetControl, Solaar and HaloBattery:
///
/// ```text
///   frame   <prefix> LL 00 <payload>                 LL = payload length + 1
///   direct  payload <feature index> <function | 01> <params>; the reply echoes the index
///   bridge  payload <bridge> 11 <size hi> <size lo> 00 <headset feature index> <function | 01> <params>
///           the receiver acknowledges (<bridge> 11), the headset answers
///           <bridge> 10 .. .. 00 <index> <function> <data>   (<index> FF = rejected)
///   event   <bridge> 00 00 00                        headset disconnected
/// ```
///
/// Root (index 0) function 0 with feature 0003 gives the receiver's bridge index; through the
/// bridge, Root function 0 with 0104 gives the headset's battery feature index; its function 0
/// answers `[level %] [..] [state]`, state 1 / 2 = charging, 3 = charged.
const CENTURION_TIMEOUT_MS: i32 = 1500;

struct CenturionModel {
    pid: u16,
    prefix: &'static [u8],
    name: &'static str,
    /// The PRO X 2's fixed battery request as a fallback for firmware without the 0104 feature.
    legacy: bool,
}

const CENTURION_MODELS: &[CenturionModel] = &[
    CenturionModel {
        pid: 0x0AF7,
        prefix: &[0x51],
        name: "Logitech G PRO X 2 LIGHTSPEED",
        legacy: true,
    },
    CenturionModel {
        pid: 0x0B18,
        prefix: &[0x50, 0x23],
        name: "Logitech G522 LIGHTSPEED",
        legacy: false,
    },
    CenturionModel {
        pid: 0x0B35,
        prefix: &[0x50, 0x23],
        name: "Logitech ASTRO A20 X",
        legacy: false,
    },
];

/// The PRO X 2's fixed battery request (HeadsetControl) for firmware without the 0104 feature.
const CENTURION_LEGACY_REQUEST: [u8; 10] =
    [0x51, 0x08, 0x00, 0x03, 0x1A, 0x00, 0x03, 0x00, 0x04, 0x0A];

/// A Centurion frame: the prefix, the payload length, a zero byte, then the payload.
fn centurion_frame(prefix: &[u8], payload: &[u8]) -> Option<Vec<u8>> {
    let header = prefix.len();
    if header > 62 {
        return None;
    }
    let mut frame = vec![0u8; 64];
    frame[..header].copy_from_slice(prefix);
    frame[header] = (payload.len() + 1) as u8;
    let length = payload.len().min(62 - header);
    frame[header + 2..header + 2 + length].copy_from_slice(&payload[..length]);
    Some(frame)
}

/// The payload of a received frame, or `None` when the report does not match the prefix.
fn centurion_payload(prefix: &[u8], report: &[u8]) -> Option<Vec<u8>> {
    let header = prefix.len();
    if report.len() < header + 3 || report.get(..header)? != prefix {
        return None;
    }
    let length = usize::from(report[header]);
    if length <= 1 || length + header >= report.len() {
        return None;
    }
    Some(report[header + 2..header + 1 + length].to_vec())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AskStatus {
    /// The receiver is present but the headset is off or out of range.
    Offline,
    Failed,
}

/// Reply of a direct (not bridged) Centurion request: the payload after the echoed index.
fn decode_direct(prefix: &[u8], index: u8, report: &[u8]) -> Option<Vec<u8>> {
    let payload = centurion_payload(prefix, report)?;
    if payload.len() < 2 || payload[0] != index {
        return None;
    }
    Some(payload[2..].to_vec())
}

#[derive(Debug, PartialEq, Eq)]
enum BridgedReply {
    Ack,
    Offline,
    Data(Vec<u8>),
}

/// Decodes one bridged reply frame; `None` means the frame is not part of this exchange.
fn decode_bridged(prefix: &[u8], bridge: u8, index: u8, report: &[u8]) -> Option<BridgedReply> {
    let payload = centurion_payload(prefix, report)?;
    if payload.len() >= 4 && payload[0] == 0xFF && payload[1] == bridge && payload[2] == 0x11 {
        return Some(BridgedReply::Offline);
    }
    if payload.len() < 2 || payload[0] != bridge {
        return None;
    }
    if payload[1] == 0x00 {
        if payload.len() >= 4 && payload[3] == 0x00 {
            return Some(BridgedReply::Offline);
        }
        return None;
    }
    if (payload[1] >> 4) != 0x1 {
        return None;
    }
    if (payload[1] & 0x0F) == 0x01 {
        return Some(BridgedReply::Ack);
    }
    if (payload[1] & 0x0F) != 0x00 || payload.len() < 7 || payload[4] != 0x00 {
        return None;
    }
    if payload[5] == index {
        return Some(BridgedReply::Data(payload[7..].to_vec()));
    }
    if payload[5] == 0xFF && payload[6] == index {
        return Some(BridgedReply::Offline);
    }
    None
}

/// One input report of the legacy PRO X 2 exchange.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum LegacyStep {
    /// A status frame; four of them mean the headset is not answering.
    Skip,
    Offline,
    Battery { level: i32, charging: bool },
}

/// The legacy battery reply: `51 0B .. .. .. .. .. .. 04 .. <level> .. <state>`; state 2 = charging.
fn decode_legacy(report: &[u8]) -> Option<LegacyStep> {
    if report.len() < 2 || report[0] != 0x51 {
        return None;
    }
    if report[1] == 0x05 && report.len() >= 7 && report[6] == 0x00 {
        return Some(LegacyStep::Offline);
    }
    if report[1] == 0x03 || report[1] == 0x05 {
        return Some(LegacyStep::Skip);
    }
    if report[1] == 0x0B && report.len() >= 13 && report[8] == 0x04 && report[10] <= 100 {
        return Some(LegacyStep::Battery {
            level: i32::from(report[10]),
            charging: report[12] == 0x02,
        });
    }
    None
}

/// The Centurion battery answer `[level %] [..] [state]`.
fn parse_centurion_battery(data: &[u8]) -> Option<(i32, bool)> {
    let level = *data.first()?;
    if level > 100 {
        return None;
    }
    let state = data.get(2).copied().unwrap_or(0);
    Some((i32::from(level), state == 1 || state == 2))
}

/// Writes one request and hands every input report to `accept` until it returns true or the
/// deadline passes.
fn ask_hid(
    device: &HidDevice,
    request: &[u8],
    timeout_ms: i32,
    accept: &mut dyn FnMut(&[u8]) -> bool,
) -> bool {
    hid_drain(device, 16);
    if device.write(request).is_err() {
        return false;
    }
    let timeout = Duration::from_millis(u64::try_from(timeout_ms.max(1)).unwrap_or(1));
    let deadline = Instant::now() + timeout;
    let mut buffer = [0u8; 271];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return false;
        }
        let wait = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        match device.read_timeout(&mut buffer, wait) {
            Ok(0) | Err(_) => return false,
            Ok(n) => {
                if accept(&buffer[..n]) {
                    return true;
                }
            }
        }
    }
}

fn ask_direct(
    device: &HidDevice,
    prefix: &[u8],
    index: u8,
    params: &[u8],
) -> Result<Vec<u8>, AskStatus> {
    let mut payload = vec![index, 0x01];
    payload.extend_from_slice(params);
    let frame = centurion_frame(prefix, &payload).ok_or(AskStatus::Failed)?;
    let mut data = None;
    ask_hid(device, &frame, CENTURION_TIMEOUT_MS, &mut |report| {
        if let Some(decoded) = decode_direct(prefix, index, report) {
            data = Some(decoded);
            return true;
        }
        false
    });
    data.ok_or(AskStatus::Failed)
}

fn ask_bridged(
    device: &HidDevice,
    prefix: &[u8],
    bridge: u8,
    index: u8,
    params: &[u8],
) -> Result<Vec<u8>, AskStatus> {
    let size = 3 + params.len();
    let mut payload = vec![
        bridge,
        0x11,
        ((size >> 8) & 0x0F) as u8,
        size as u8,
        0x00,
        index,
        0x01,
    ];
    payload.extend_from_slice(params);
    let frame = centurion_frame(prefix, &payload).ok_or(AskStatus::Failed)?;

    let mut acknowledged = false;
    let mut outcome: Option<Result<Vec<u8>, AskStatus>> = None;
    ask_hid(device, &frame, CENTURION_TIMEOUT_MS, &mut |report| {
        match decode_bridged(prefix, bridge, index, report) {
            Some(BridgedReply::Ack) => {
                acknowledged = true;
                false
            }
            Some(BridgedReply::Offline) => {
                outcome = Some(Err(AskStatus::Offline));
                true
            }
            Some(BridgedReply::Data(data)) => {
                outcome = Some(Ok(data));
                true
            }
            None => false,
        }
    });

    match outcome {
        Some(result) => result,
        // Acknowledged by the receiver but never answered by the headset: off or out of range.
        None if acknowledged => Err(AskStatus::Offline),
        None => Err(AskStatus::Failed),
    }
}

fn ask_legacy(device: &HidDevice) -> Option<(i32, bool)> {
    let mut request = vec![0u8; 64];
    request[..CENTURION_LEGACY_REQUEST.len()].copy_from_slice(&CENTURION_LEGACY_REQUEST);

    let mut skips = 0;
    let mut result = None;
    ask_hid(device, &request, CENTURION_TIMEOUT_MS, &mut |report| {
        match decode_legacy(report) {
            Some(LegacyStep::Skip) => {
                skips += 1;
                skips >= 4
            }
            Some(LegacyStep::Offline) => true,
            Some(LegacyStep::Battery { level, charging }) => {
                result = Some((level, charging));
                true
            }
            None => false,
        }
    });
    result
}

/// Reads one Centurion headset through `device`; returns true when a battery was read.
fn read_centurion(device: &HidDevice, model: &CenturionModel, state: &mut BatteryDevice) -> bool {
    let Ok(bridge_data) = ask_direct(device, model.prefix, 0x00, &[0x00, 0x03]) else {
        return false;
    };
    let Some(&bridge) = bridge_data.first().filter(|&&index| index != 0) else {
        return false;
    };

    let battery_data = match ask_bridged(device, model.prefix, bridge, 0x00, &[0x01, 0x04]) {
        Ok(data) => data,
        Err(_) => return false,
    };
    let Some(&battery_index) = battery_data.first().filter(|&&index| index != 0) else {
        // No Centurion battery feature: firmware without 0104, PRO X 2 only.
        if model.legacy {
            match ask_legacy(device) {
                Some((level, charging)) => {
                    state.percent = level;
                    state.charging = charging;
                    return true;
                }
                None => return false,
            }
        }
        return false;
    };

    let Ok(data) = ask_bridged(device, model.prefix, bridge, battery_index, &[]) else {
        return false;
    };
    let Some((percent, charging)) = parse_centurion_battery(&data) else {
        return false;
    };
    state.percent = percent;
    state.charging = charging;
    true
}

pub(super) fn probe_centurion(
    api: &HidApi,
    infos: &[DeviceInfo],
    claimed: &mut HashSet<(u16, u16)>,
    out: &mut Vec<BatteryDevice>,
) {
    for model in CENTURION_MODELS {
        if claimed.contains(&(LOGITECH_VID, model.pid)) {
            continue;
        }
        let collections: Vec<&DeviceInfo> = infos
            .iter()
            .filter(|info| {
                info.vendor_id() == LOGITECH_VID
                    && info.product_id() == model.pid
                    && info.usage_page() == 0xFFA0
                    && info.usage() == 0x0001
            })
            .collect();
        if collections.is_empty() {
            continue;
        }

        let mut state = BatteryDevice {
            key: format!("logi-centurion:{:04X}", model.pid),
            name: model.name.to_string(),
            via: "2.4 GHz receiver".to_string(),
            kind: "headset".to_string(),
            percent: -1,
            level: String::new(),
            detail: String::new(),
            charging: false,
            asleep: false,
            connected: true,
            millivolts: 0,
            grace_sec: 60,
        };

        let mut read = false;
        for info in collections {
            if let Ok(device) = open_info(api, info) {
                if read_centurion(&device, model, &mut state) {
                    read = true;
                    break;
                }
            }
        }
        if !read {
            state.connected = false;
            state.percent = -1;
        }
        out.push(state);
        claimed.insert((LOGITECH_VID, model.pid));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn centurion_frame_and_payload_round_trip() {
        let frame = centurion_frame(&[0x51], &[0x00, 0x03]).unwrap();
        assert_eq!(frame.len(), 64);
        assert_eq!(&frame[..5], &[0x51, 0x03, 0x00, 0x00, 0x03]);
        assert_eq!(centurion_payload(&[0x51], &frame), Some(vec![0x00, 0x03]));

        // A report of another prefix, a zero length and a length past the report are rejected.
        assert_eq!(centurion_payload(&[0x51], &[0x52, 0x03, 0x00, 0x00, 0x03]), None);
        assert_eq!(centurion_payload(&[0x51], &[0x51, 0x00, 0x00]), None);
        assert_eq!(centurion_payload(&[0x51], &[0x51, 0x40, 0x00]), None);
        assert_eq!(centurion_payload(&[0x51], &[0x51, 0x03]), None);
    }

    #[test]
    fn centurion_direct_reply_echoes_the_feature_index() {
        let frame = centurion_frame(&[0x51], &[0x00, 0x01, 0x04]).unwrap();
        assert_eq!(decode_direct(&[0x51], 0x00, &frame), Some(vec![0x04]));
        assert_eq!(decode_direct(&[0x51], 0x01, &frame), None);
    }

    #[test]
    fn centurion_bridged_replies_decode_ack_data_and_offline() {
        let prefix: &[u8] = &[0x51];
        let bridge = 0x03u8;
        let index = 0x04u8;

        let ack = centurion_frame(prefix, &[bridge, 0x11]).unwrap();
        assert_eq!(
            decode_bridged(prefix, bridge, index, &ack),
            Some(BridgedReply::Ack)
        );

        let data = centurion_frame(
            prefix,
            &[bridge, 0x10, 0x00, 0x04, 0x00, index, 0x01, 55, 0, 3],
        )
        .unwrap();
        assert_eq!(
            decode_bridged(prefix, bridge, index, &data),
            Some(BridgedReply::Data(vec![55, 0, 3]))
        );

        // The headset disconnected: `<bridge> 00 00 00`.
        let offline = centurion_frame(prefix, &[bridge, 0x00, 0x00, 0x00, 0x00]).unwrap();
        assert_eq!(
            decode_bridged(prefix, bridge, index, &offline),
            Some(BridgedReply::Offline)
        );

        // The receiver rejected the feature: index 0xFF carries the requested one.
        let rejected =
            centurion_frame(prefix, &[bridge, 0x10, 0x00, 0x00, 0x00, 0xFF, index]).unwrap();
        assert_eq!(
            decode_bridged(prefix, bridge, index, &rejected),
            Some(BridgedReply::Offline)
        );

        // An acknowledge for another request is not part of this exchange.
        let foreign = centurion_frame(prefix, &[bridge, 0x11]).unwrap();
        assert_eq!(
            decode_bridged(prefix, 0x05, index, &foreign),
            None
        );
    }

    #[test]
    fn centurion_battery_payload_reads_level_and_charge_state() {
        assert_eq!(parse_centurion_battery(&[55, 0, 1]), Some((55, true)));
        assert_eq!(parse_centurion_battery(&[42, 0, 3]), Some((42, false)));
        assert_eq!(parse_centurion_battery(&[7]), Some((7, false)));
        assert_eq!(parse_centurion_battery(&[101, 0, 1]), None);
        assert_eq!(parse_centurion_battery(&[]), None);
    }

    #[test]
    fn legacy_pro_x_reply_reads_level_and_charge_state() {
        let mut report = vec![0u8; 13];
        report[0] = 0x51;
        report[1] = 0x0B;
        report[8] = 0x04;
        report[10] = 72;
        report[12] = 0x02;
        assert_eq!(
            decode_legacy(&report),
            Some(LegacyStep::Battery {
                level: 72,
                charging: true
            })
        );

        let mut offline = vec![0u8; 7];
        offline[0] = 0x51;
        offline[1] = 0x05;
        assert_eq!(decode_legacy(&offline), Some(LegacyStep::Offline));

        let mut status = vec![0u8; 7];
        status[0] = 0x51;
        status[1] = 0x03;
        assert_eq!(decode_legacy(&status), Some(LegacyStep::Skip));

        assert_eq!(decode_legacy(&[0x50, 0x0B]), None);
    }
}
