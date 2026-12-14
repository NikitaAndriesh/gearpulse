//! G735 over its LIGHTSPEED dongle (Centurion-style HID++ in report F2).

use std::collections::HashSet;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::LOGITECH_VID;
use crate::drivers::{hid_drain, open_info};
use crate::models::BatteryDevice;

/// The G735 dongle has no classic HID++ collections (no 7/20-byte FF00/FF43 reports); the headset
/// is reached through the vendor collection FF03:0001, report F2 (271 bytes in and out), which
/// wraps Centurion-style HID++ 2.0 messages:
///
/// ```text
///   request  F2 01 05 1E FA 82 40 CE 00 00 00 20 00 00 00 00 | idx  fn<<4|sw  params...
///   reply    F2 00 00 0C 1E 82 40 00 00 F2 00 len 00 00 00 00 | idx  fn<<4|sw  data...
///   error    ...                                              | FF   idx       fn<<4|sw  code
/// ```
///
/// Root (index 0) getFeature(0x0104 CenturionBatterySoc) gives the battery feature index; its
/// function 0 returns `[level %][next level %][charging state]` (state 1 or 2 = charging).
/// Our software id is 0xB so replies stay apart from G HUB (0xD) and other apps (0xF).
const G735_PID: u16 = 0x0AD8;
const G735_REPORT: u8 = 0xF2;
const G735_SW_ID: u8 = 0x0B;
const G735_PAYLOAD: usize = 16;
const G735_REPORT_LEN: usize = 271;
const G735_DEADLINE_MS: u64 = 1000;
const G735_HEADER: [u8; G735_PAYLOAD] = [
    0xF2, 0x01, 0x05, 0x1E, 0xFA, 0x82, 0x40, 0xCE, 0x00, 0x00, 0x00, 0x20, 0x00, 0x00, 0x00, 0x00,
];

#[derive(Debug, PartialEq, Eq)]
enum G735Reply {
    Answered(Vec<u8>),
    Error,
    NoAnswer,
}

/// One G735 request / reply exchange inside the F2 report.
fn g735_call(device: &HidDevice, deadline: Instant, idx: u8, function: u8, params: &[u8]) -> G735Reply {
    let function_and_sw = (function << 4) | G735_SW_ID;
    let mut request = vec![0u8; G735_REPORT_LEN];
    request[..G735_PAYLOAD].copy_from_slice(&G735_HEADER);
    request[G735_PAYLOAD] = idx;
    request[G735_PAYLOAD + 1] = function_and_sw;
    for (slot, value) in request[G735_PAYLOAD + 2..].iter_mut().zip(params) {
        *slot = *value;
    }

    hid_drain(device, 16);
    if device.write(&request).is_err() {
        return G735Reply::NoAnswer;
    }

    let mut buffer = [0u8; G735_REPORT_LEN];
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return G735Reply::NoAnswer;
        }
        let wait = i32::try_from(left.as_millis()).unwrap_or(i32::MAX).max(1);
        match device.read_timeout(&mut buffer, wait) {
            Ok(0) | Err(_) => return G735Reply::NoAnswer,
            Ok(n) => {
                if n < G735_PAYLOAD + 4 || buffer[0] != G735_REPORT || buffer[1] != 0x00 {
                    continue;
                }
                let message = &buffer[G735_PAYLOAD..n];
                if message[0] == idx && message[1] == function_and_sw {
                    return G735Reply::Answered(buffer[G735_PAYLOAD + 2..n].to_vec());
                }
                if message[0] == 0xFF && message.len() >= 3 && message[1] == idx
                    && message[2] == function_and_sw
                {
                    return G735Reply::Error;
                }
            }
        }
    }
}

pub(super) fn probe_g735(
    api: &HidApi,
    infos: &[DeviceInfo],
    claimed: &mut HashSet<(u16, u16)>,
    out: &mut Vec<BatteryDevice>,
) {
    if claimed.contains(&(LOGITECH_VID, G735_PID)) {
        return;
    }
    let Some(info) = infos.iter().find(|info| {
        info.vendor_id() == LOGITECH_VID
            && info.product_id() == G735_PID
            && info.usage_page() == 0xFF03
            && info.usage() == 0x0001
    }) else {
        return;
    };
    let Ok(device) = open_info(api, info) else {
        return;
    };

    let mut state = BatteryDevice {
        key: format!("g735:{G735_PID:04X}"),
        name: "Logitech G735".to_string(),
        via: "2.4 GHz receiver".to_string(),
        kind: "headset".to_string(),
        percent: -1,
        level: String::new(),
        detail: String::new(),
        charging: false,
        asleep: false,
        connected: true,
        millivolts: 0,
        grace_sec: 0,
    };

    let deadline = Instant::now() + Duration::from_millis(G735_DEADLINE_MS);
    // The dongle answers for an absent headset with an error or not at all.
    let feature = match g735_call(&device, deadline, 0x00, 0, &[0x01, 0x04]) {
        G735Reply::Answered(payload) => payload.first().copied().unwrap_or(0),
        _ => 0,
    };
    let read = if feature != 0 {
        match g735_call(&device, deadline, feature, 0, &[]) {
            G735Reply::Answered(payload) => match payload.first() {
                Some(&percent) if percent <= 100 => {
                    state.percent = i32::from(percent);
                    state.charging =
                        payload.len() >= 3 && (payload[2] == 1 || payload[2] == 2);
                    true
                }
                _ => false,
            },
            _ => false,
        }
    } else {
        false
    };
    if !read {
        state.connected = false; // headset off or out of range
    }

    out.push(state);
    claimed.insert((LOGITECH_VID, G735_PID));
}
