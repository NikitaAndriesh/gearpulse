//! Keychron, MCHOSE and ATK / VXE enthusiast keyboards and mice.

use std::collections::HashSet;
use std::thread::sleep;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    add, dev, drain, has, hex4, open, pids, product, read_feature, read_input, read_until,
    write_feature, write_out,
};
use crate::models::BatteryDevice;

// ---------------------------------------------------------------------------------------------
// Keychron (3434): Launcher 64-byte reports, the legacy 51 06 receiver status, the FFC1 8K
// slots/B3 queries and the FF60:0061 raw A7 31 battery tunnel.
// ---------------------------------------------------------------------------------------------

fn keychron_clean_name(name: &str) -> String {
    if name.is_empty() || name.contains("Link") || name.contains("Receiver") {
        "Keychron mouse".to_string()
    } else {
        name.to_string()
    }
}

fn keychron_launcher_query(dev: &HidDevice, command: u8, sub: u8) -> Option<Vec<u8>> {
    let mut frame = vec![0u8; 64];
    frame[0] = command;
    frame[2] = 0x81;
    frame[3] = sub;
    let sum: u32 = frame[..63].iter().map(|byte| *byte as u32).sum();
    frame[63] = 0xA1u32.wrapping_sub(sum) as u8;
    let mut request = vec![0u8; 65];
    request[1..].copy_from_slice(&frame);
    drain(dev);
    if !write_out(dev, &request) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(600);
    read_until(dev, 65, deadline, |packet| {
        packet.len() >= 13 && packet[0] == command && packet[3] == sub
    })
}

fn keychron_launcher_level(reply: &[u8]) -> Option<(i32, bool)> {
    if reply.len() < 13 || reply[11] > 100 {
        return None;
    }
    Some((reply[11] as i32, reply[10] != 0))
}

fn keychron_8k_level(reply: &[u8]) -> Option<(i32, bool)> {
    if reply.len() < 13 || reply[10] > 3 || reply[11] > 100 {
        return None;
    }
    Some((reply[11] as i32, reply[10] == 1))
}

fn keychron_legacy_parse(reply: &[u8], pid: u16, wired: bool) -> Option<(u16, i32, bool)> {
    if reply.len() < 13 || reply[0] != 0x51 || reply[1] != 0x06 || reply[2] != 0x01 {
        return None;
    }
    if (reply[4] as u16 | (reply[5] as u16) << 8) != 0x3434 || reply[11] > 100 {
        return None;
    }
    let mouse = if wired {
        pid
    } else {
        reply[6] as u16 | (reply[7] as u16) << 8
    };
    Some((mouse, reply[11] as i32, reply[12] == 0x01))
}

fn keychron_legacy_name(pid: u16) -> &'static str {
    match pid {
        0xD032 | 0xD033 => "Keychron M3",
        0xD035 => "Keychron M1",
        0xD036 | 0xD03E => "Keychron M3 mini",
        0xD03B => "Keychron M2",
        0xD03D => "Keychron M2 mini",
        0xD03F => "Keychron M6",
        0xD044 => "Keychron M7",
        _ => "Keychron mouse",
    }
}

fn keychron_raw_query(dev: &HidDevice, command: &[u8]) -> Option<Vec<u8>> {
    let mut request = vec![0u8; 33];
    request[1..1 + command.len()].copy_from_slice(command);
    drain(dev);
    if !write_out(dev, &request) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(600);
    read_until(dev, 33, deadline, |packet| {
        packet.len() >= command.len() + 2 && packet[..command.len()] == *command
    })
}

fn keychron_ultra_query(dev: &HidDevice, report: u8, command: u8, reply_id: u8) -> Option<Vec<u8>> {
    drain(dev);
    if !write_out(dev, &[report, command]) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(600);
    read_until(dev, 65, deadline, |packet| {
        packet.len() >= 21 && packet[1] == command && (reply_id == 0 || packet[0] == reply_id)
    })
}

pub(super) fn poll_keychron(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x3434;
    for (pid, via, name, key) in [
        (0xD026u16, "", "Keychron Nape Pro", "keychron:nape"),
        (0x0440, "", "Keychron Nape Pro", "keychron:nape"),
        (
            0x1260,
            "USB cable",
            "Keychron Q6 Ultra 8K",
            "keychron-kb:1260",
        ),
    ] {
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFF60, 0x61)
        }) {
            let Some(hid) = open(api, info) else { continue };
            if pid == 0xD026 {
                // Ask the Link-KM only while a Nape Pro sits in a connected receiver slot.
                let Some(slots) = keychron_raw_query(&hid, &[0xB2]) else {
                    continue;
                };
                let connected = [2usize, 7, 12].iter().any(|offset| {
                    slots.get(*offset..*offset + 5).is_some_and(|slot| {
                        ((slot[2] as u16) << 8 | slot[3] as u16) == 0x4004 && slot[4] == 1
                    })
                });
                if !connected {
                    continue;
                }
            }
            let Some(reply) = keychron_raw_query(&hid, &[0xA7, 0x31]) else {
                continue;
            };
            if reply.len() < 4 || reply[2] < 1 || reply[2] > 100 || reply[3] > 1 {
                continue;
            }
            let via = if via.is_empty() {
                if pid == 0x0440 {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                }
            } else {
                via
            };
            let mut device = dev(
                key.to_string(),
                name,
                via,
                if pid == 0x1260 { "keyboard" } else { "mouse" },
            );
            device.percent = reply[2] as i32;
            device.charging = reply[3] != 0;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
    // Ultra 8K keyboard with the A7 31 patch behind the Ultra-Link 8K receiver: only a known
    // keyboard in a connected slot is asked, and the receiver stays unclaimed for a mouse slot.
    for info in infos.iter().filter(|info| {
        info.vendor_id() == VID && info.product_id() == 0xD028 && has(info, 0xFF60, 0x61)
    }) {
        let Some(hid) = open(api, info) else { continue };
        let Some(slots) = keychron_raw_query(&hid, &[0xB2]) else {
            continue;
        };
        let mut paired = false;
        for offset in [2usize, 7, 12] {
            let Some(slot) = slots.get(offset..offset + 5) else {
                break;
            };
            let slot_pid = slot[2] as u16 | (slot[3] as u16) << 8;
            if (slot[0] as u16 | (slot[1] as u16) << 8) == 0x3434
                && slot_pid == 0x1260
                && slot[4] == 1
            {
                paired = true;
            }
        }
        if !paired {
            continue;
        }
        let Some(reply) = keychron_raw_query(&hid, &[0xA7, 0x31]) else {
            continue;
        };
        if reply.len() < 4 || reply[2] < 1 || reply[2] > 100 || reply[3] > 1 {
            continue;
        }
        let mut device = dev(
            "keychron-kb:1260".to_string(),
            "Keychron Q6 Ultra 8K",
            "2.4 GHz receiver",
            "keyboard",
        );
        device.percent = reply[2] as i32;
        device.charging = reply[3] != 0;
        device.grace_sec = 1800;
        add(out, device);
    }
    for pid in [0xD029u16, 0xD05A, 0xD048, 0xD09D] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let cable = pid == 0xD048 || pid == 0xD09D;
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFFC1, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(slots) = keychron_ultra_query(&hid, 0xB5, 0x03, 0) else {
                if !cable {
                    continue;
                }
                continue;
            };
            let mut connected = cable;
            let mut mouse_pid = 0u16;
            if !cable {
                for offset in [3usize, 8, 13] {
                    let Some(slot) = slots.get(offset..offset + 5) else {
                        break;
                    };
                    let slot_pid = slot[2] as u16 | (slot[3] as u16) << 8;
                    let here = (slot[0] as u16 | (slot[1] as u16) << 8) != 0 && slot[4] != 0;
                    if here && mouse_pid == 0 {
                        mouse_pid = slot_pid;
                    }
                    connected |= here;
                }
            }
            if !connected {
                continue;
            }
            let Some(reply) = keychron_ultra_query(&hid, 0xB3, 0x06, 0) else {
                continue;
            };
            let Some(power) = reply.get(20).copied() else {
                continue;
            };
            let level = (power & 0x7F) as i32;
            if !(1..=100).contains(&level) {
                continue;
            }
            let name = match pid {
                0xD029 if mouse_pid == 0xD064 => "Keychron M6".to_string(),
                0xD029 => "Keychron mouse".to_string(),
                0xD048 => "Keychron M5".to_string(),
                0xD09D => "Keychron G6 HE 8K".to_string(),
                _ => keychron_clean_name(&product(info)),
            };
            let mut device = dev(
                format!("keychron:{}", hex4(pid)),
                &name,
                if cable {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = level;
            device.charging = (power & 0x80) != 0;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
    // BM25 on its cable (D062) or an M6 / M6S through the Link-KM (D026): B6 03 slots, then B4 06.
    'bm25: for pid in [0xD062u16, 0xD026] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let wired = pid == 0xD062;
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFFC1, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let mut mouse = 0xD062u16;
            if !wired {
                let Some(slots) = keychron_ultra_query(&hid, 0xB5, 0x03, 0xB6) else {
                    continue;
                };
                let mut found = 0u16;
                for offset in [3usize, 8, 13] {
                    let Some(slot) = slots.get(offset..offset + 5) else {
                        break;
                    };
                    let slot_vid = slot[0] as u16 | (slot[1] as u16) << 8;
                    let model = slot[2] as u16 | (slot[3] as u16) << 8;
                    if slot_vid == 0x3434
                        && (model == 0xD062 || model == 0xD064)
                        && slot[4] == 1
                        && found == 0
                    {
                        found = model;
                    }
                }
                if found == 0 {
                    continue;
                }
                mouse = found;
            }
            let Some(reply) = keychron_ultra_query(&hid, 0xB3, 0x06, 0xB4) else {
                continue;
            };
            let Some(power) = reply.get(20).copied() else {
                continue;
            };
            let level = (power & 0x7F) as i32;
            if power == 0 || !(1..=100).contains(&level) {
                continue;
            }
            let mut device = dev(
                format!("keychron:{}", hex4(mouse)),
                if mouse == 0xD062 {
                    "Keychron BM25"
                } else {
                    "Keychron M6"
                },
                if wired {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = level;
            device.charging = (power & 0x80) != 0;
            claimed.insert((VID, pid));
            add(out, device);
            break 'bm25;
        }
    }
    for pid in [
        0xD030u16, 0xD031, 0xD032, 0xD033, 0xD035, 0xD036, 0xD03B, 0xD03D, 0xD03E, 0xD03F, 0xD044,
    ] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let wired = pid != 0xD030 && pid != 0xD031;
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && info.usage_page() == 0x008C
        }) {
            let Some(hid) = open(api, info) else { continue };
            if !write_feature(&hid, &[0x51, 0x06]) {
                continue;
            }
            let mut reply = None;
            for _ in 0..5 {
                sleep(Duration::from_millis(40));
                if let Some(packet) = read_feature(&hid, 0x51, 1001) {
                    if keychron_legacy_parse(&packet, pid, wired).is_some() {
                        reply = Some(packet);
                        break;
                    }
                }
            }
            let Some(reply) = reply else { continue };
            let Some((mouse, level, charging)) = keychron_legacy_parse(&reply, pid, wired) else {
                continue;
            };
            let mut device = dev(
                format!("keychron:{}", hex4(mouse)),
                keychron_legacy_name(mouse),
                if wired {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = level;
            device.charging = charging;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
    for pid in pids(infos, VID) {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID
                && info.product_id() == pid
                && info.usage_page() >= 0xFF00
                && info.usage_page() != 0xFF60
                && info.usage_page() != 0xFFC1
                && info.usage_page() != 0x008C
        }) {
            let Some(hid) = open(api, info) else { continue };
            let mut name = keychron_clean_name(&product(info));
            let mut level = -1;
            let mut charging = false;
            let mut wireless = true;
            let first = keychron_launcher_query(&hid, 0x01, 0x01);
            let tag = first
                .as_ref()
                .map(|reply| {
                    reply.get(6).copied().unwrap_or(0) as u16
                        | (reply.get(7).copied().unwrap_or(0) as u16) << 8
                })
                .unwrap_or(0);
            if let Some(reply) = &first {
                if has(info, 0xFF0A, 0x0001) && tag != 0x3434 && tag != 0x362D {
                    let Some(four_k) = keychron_launcher_query(&hid, 0x41, 0x01) else {
                        continue;
                    };
                    if !(1..=100).contains(&four_k.get(6).copied().unwrap_or(0)) {
                        continue;
                    }
                    level = four_k[6] as i32;
                    charging = four_k[5] != 0;
                    if let Some(state) = keychron_launcher_query(&hid, 0x40, 0x00) {
                        let model = state.get(4).copied().unwrap_or(0) as u16
                            | (state.get(5).copied().unwrap_or(0) as u16) << 8;
                        if let Some(named) = keychron_4k_name(model) {
                            name = named.to_string();
                        }
                    }
                } else if tag == 0x3434 {
                    if let Some((value, charge)) = keychron_launcher_level(reply) {
                        level = value;
                        charging = charge;
                    }
                }
            }
            if level < 0 {
                if let Some(reply) = keychron_launcher_query(&hid, 0x41, 0x01) {
                    if let Some((value, charge)) = keychron_8k_level(&reply) {
                        level = value;
                        charging = charge;
                    } else if reply[10] <= 3
                        && (1..=100).contains(&reply[11])
                        && (1..=8).contains(&reply[5])
                    {
                        level = reply[11] as i32;
                        charging = reply[10] == 1;
                        wireless = false;
                    }
                }
            }
            if level < 0 {
                continue;
            }
            let mut device = dev(
                format!("keychron:{}", hex4(pid)),
                &name,
                if wireless {
                    "2.4 GHz receiver"
                } else {
                    "USB cable"
                },
                "mouse",
            );
            device.percent = level;
            device.charging = charging;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
}

fn keychron_4k_name(pid: u16) -> Option<&'static str> {
    match pid {
        0x0620 | 0x0622 => Some("Keychron M3 mini 4K"),
        0x0621 => Some("Keychron M4 4K"),
        0x0624 => Some("Keychron M6 4K"),
        0x07A0 => Some("Keychron M3 4K"),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------
// MCHOSE (5253, Realtek 3837 dongles, 0BDA:4762 A5 Ultra): inverted feature report 12 / 11.
// ---------------------------------------------------------------------------------------------

enum Mchose {
    Status(i32, bool, u8),
    Asleep,
    None,
}

fn mchose_parse(reply: &[u8], report: u8, vid: u16, pid: u16) -> Mchose {
    if reply.len() < 13 || reply[0] != report || reply[1] != (0x06 ^ 0xFF) {
        return Mchose::None;
    }
    let mut payload = [0u8; 11];
    for (index, slot) in payload.iter_mut().enumerate() {
        *slot = reply[2 + index] ^ 0xFF;
    }
    if payload.iter().all(|byte| *byte == 0) {
        return Mchose::Asleep;
    }
    let paired_vid = payload[0] as u16 | (payload[1] as u16) << 8;
    let model = payload[2] as u16 | (payload[3] as u16) << 8;
    if vid == 0x0BDA && pid == 0x4762 {
        if (paired_vid != 0x0001 && paired_vid != 0x0BDA) || model != 0x4762 || payload[9] > 100 {
            return Mchose::None;
        }
        if payload[9] == 0 {
            return Mchose::Asleep;
        }
    } else {
        let l7_ultra_plus =
            vid == 0x5253 && pid == 0x1020 && paired_vid == 0x3837 && model == 0x4016;
        if paired_vid != vid && !(vid == 0x3837 && paired_vid == 0x41E4) && !l7_ultra_plus {
            return Mchose::None;
        }
    }
    if payload[9] > 100 {
        return Mchose::None;
    }
    Mchose::Status(payload[9] as i32, payload[10] != 0, payload[8])
}

fn mchose_probe(api: &HidApi, infos: &[DeviceInfo], vid: u16, pid: u16) -> Option<BatteryDevice> {
    for info in infos.iter().filter(|info| {
        info.vendor_id() == vid && info.product_id() == pid && has(info, 0xFF01, 0x0001)
    }) {
        let Some(hid) = open(api, info) else { continue };
        let mut state = Mchose::None;
        for report in [0x12u8, 0x11] {
            if vid == 0x0BDA && pid == 0x4762 && report != 0x11 {
                continue;
            }
            for attempt in 0..5 {
                if attempt > 0 {
                    sleep(Duration::from_millis(100));
                }
                let mut request = vec![0xFFu8; 65];
                request[0] = report;
                request[1] = 0x06 ^ 0xFF;
                if !write_feature(&hid, &request) {
                    break;
                }
                sleep(Duration::from_millis(120));
                let Some(reply) = read_feature(&hid, report, 65) else {
                    continue;
                };
                let parsed = mchose_parse(&reply, report, vid, pid);
                if matches!(parsed, Mchose::Status(..)) {
                    state = parsed;
                    break;
                }
                if matches!(parsed, Mchose::Asleep) {
                    state = parsed;
                }
            }
            if matches!(state, Mchose::Status(..)) {
                break;
            }
        }
        let mut device = dev(
            format!("mchose:{}", hex4(pid)),
            &if product(info).is_empty() {
                "MCHOSE mouse".to_string()
            } else {
                product(info)
            },
            "2.4 GHz receiver",
            "mouse",
        );
        match state {
            Mchose::Status(level, charging, flags) => {
                device.percent = level;
                device.charging = charging;
                if flags == 0 && charging {
                    device.via = "USB cable".to_string();
                }
            }
            Mchose::Asleep => device.asleep = true,
            Mchose::None => continue,
        }
        return Some(device);
    }
    None
}

pub(super) fn poll_mchose(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    for vid in [0x5253u16, 0x3837] {
        for pid in pids(infos, vid) {
            if claimed.contains(&(vid, pid)) {
                continue;
            }
            if vid == 0x3837 && ![0x100C, 0x100B, 0x100A, 0x1001, 0x1012].contains(&pid) {
                continue;
            }
            if let Some(device) = mchose_probe(api, infos, vid, pid) {
                claimed.insert((vid, pid));
                add(out, device);
            }
        }
    }
    let a5 = (0x0BDAu16, 0x4762u16);
    if !claimed.contains(&a5) {
        let named = infos.iter().any(|info| {
            info.vendor_id() == a5.0
                && info.product_id() == a5.1
                && matches!(
                    product(info).to_lowercase().trim(),
                    "a5 ultra" | "mchose a5 ultra"
                )
        });
        if named {
            if let Some(device) = mchose_probe(api, infos, a5.0, a5.1) {
                claimed.insert(a5);
                add(out, device);
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// ATK / VXE (373B): BITMOUSE frame 08 on FF05:0001, the Holtek 0x82 config on FF10:0001 and the
// ATK Zero link.
// ---------------------------------------------------------------------------------------------

fn atk_query(dev: &HidDevice, command: u8, zero: bool, target: u8) -> Option<u8> {
    let mut request = vec![0u8; 64];
    request[0] = 0x08;
    request[2] = 0x72;
    request[3] = 0x02;
    request[5] = target;
    request[6] = command;
    request[7] = 0x01;
    let sum: u32 = request[2..].iter().map(|byte| *byte as u32).sum();
    request[1] = if zero { 0x7D } else { sum as u8 };
    drain(dev);
    if !write_out(dev, &request) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(if zero { 500 } else { 700 });
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let reply = read_input(dev, 64, (left.as_millis().min(500) as i32).max(1))?;
        if reply.len() < 8 || reply[0] != 0x08 || reply[1] != 0x72 {
            continue;
        }
        if reply[5] != command || (zero && reply[6] != 0x01) {
            continue;
        }
        if if zero {
            reply[2] != 0x00
        } else {
            reply[2] == 0xFF
        } {
            return None;
        }
        return Some(reply[7]);
    }
}

fn atk_nano8k(dev: &HidDevice) -> Option<(u8, u8)> {
    drain(dev);
    if !write_feature(dev, &[0x00, 0x82]) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(700);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let reply = read_input(dev, 32, (left.as_millis().min(500) as i32).max(1))?;
        if reply.len() >= 10 && reply[0] == 0x82 {
            return Some((reply[8], reply[9]));
        }
    }
}

pub(super) fn poll_atk(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x373B;
    for pid in [0x1154u16, 0x124F, 0x1155] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let wired = pid == 0x1154;
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFF05, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(level) = atk_query(&hid, 0x07, true, if wired { 0x00 } else { 0x01 }) else {
                continue;
            };
            if level > 100 {
                continue;
            }
            let mut device = dev(
                format!("atkzero:{}", hex4(0x1154)),
                "ATK Zero",
                if wired {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = level as i32;
            device.charging = wired && atk_query(&hid, 0x08, true, 0x00) == Some(0x02);
            device.grace_sec = 1800;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
    if !claimed.contains(&(VID, 0x1178)) {
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == 0x1178 && has(info, 0xFF10, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some((battery, link)) = atk_nano8k(&hid) else {
                continue;
            };
            let level = (battery & 0x7F) as i32;
            if link == 0 || !(1..=100).contains(&level) {
                claimed.insert((VID, 0x1178));
                break;
            }
            let mut device = dev(
                format!("atknano8k:{}", hex4(0x1178)),
                "ATK 8K Nano mouse",
                "2.4 GHz receiver",
                "mouse",
            );
            device.percent = level;
            device.charging = (battery & 0x80) != 0;
            device.grace_sec = 1800;
            claimed.insert((VID, 0x1178));
            add(out, device);
            break;
        }
    }
    for pid in [0x124Cu16, 0x1216] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let wired = pid == 0x124C;
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFF05, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(level) = atk_query(&hid, 0x07, false, 0x01) else {
                continue;
            };
            if !(1..=100).contains(&(level as i32)) {
                continue;
            }
            let product_name = product(info);
            let mut device = dev(
                format!("atknk:{}", hex4(0x1216)),
                if product_name.is_empty() {
                    "ATK / VXE NK mouse"
                } else {
                    &product_name
                },
                if wired {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = level as i32;
            device.charging = wired || atk_query(&hid, 0x0F, false, 0x01) == Some(1);
            device.grace_sec = 1800;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keychron_replies_parse() {
        let mut launch = vec![0u8; 13];
        launch[0] = 0x01;
        launch[3] = 0x01;
        launch[6] = 0x34;
        launch[7] = 0x34;
        launch[10] = 2;
        launch[11] = 88;
        assert_eq!(keychron_launcher_level(&launch), Some((88, true)));
        assert_eq!(keychron_8k_level(&launch), Some((88, false)));
        let mut legacy = vec![0u8; 13];
        legacy[0] = 0x51;
        legacy[1] = 0x06;
        legacy[2] = 0x01;
        legacy[4] = 0x34;
        legacy[5] = 0x34;
        legacy[6] = 0x33;
        legacy[7] = 0xD0;
        legacy[11] = 74;
        legacy[12] = 0x01;
        assert_eq!(
            keychron_legacy_parse(&legacy, 0xD030, false),
            Some((0xD033, 74, true))
        );
        legacy[2] = 0x00;
        assert!(keychron_legacy_parse(&legacy, 0xD030, false).is_none());
    }
}
