//! Corsair Void / Bragi / Compx (1B1C) and HyperX Pulsefire (03F0, 0951).

use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering},
        Mutex, OnceLock,
    },
};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    clamp100, find_info, guess_kind, hex4, infos_for, new_device, now_ms, open,
    product_name, read_matching, sleep_ms, unique_pids, Collector, CORSAIR_VID, DEFAULT_GRACE_SEC,
    HYPERX_VID_HP, HYPERX_VID_KINGSTON,
};
use crate::drivers::{hid_drain, hid_exchange};

// ---------------------------------------------------------------------------
// Corsair (1B1C): Void (legacy), Bragi Slipstream and Compx mice.
// ---------------------------------------------------------------------------

const CORSAIR_VOID_PIDS: &[u16] = &[
    0x1B1C, 0x1B27, 0x0A14, 0x0A16, 0x0A17, 0x0A1D, 0x0A1A, 0x1B2A, 0x1B23, 0x1B29, 0x0A55, 0x0A51,
    0x0A52, 0x0A38, 0x0A4F, 0x0A2B, 0x0A75, 0x0A56,
];

const CORSAIR_BRAGI_PIDS: &[u16] = &[
    0x2A08, 0x2A02, 0x0A97, 0x0A64, 0x0A62, 0x0A3E, 0x0A3D, 0x2B00, 0x2B22, 0x1BDC, 0x1BA6,
];

const CORSAIR_COMPX_PIDS: &[u16] = &[0x2B2A, 0x2B34];

fn corsair_compx_checksum(bytes: &[u8]) -> u8 {
    let sum: u32 = bytes.iter().take(16).map(|byte| *byte as u32).sum();
    0x55u32.wrapping_sub(sum) as u8
}

fn decode_corsair_compx(reply: &[u8]) -> Option<(i32, bool, i32)> {
    if reply.len() < 17 || reply[0] != 0x08 || reply[16] != corsair_compx_checksum(reply) {
        return None;
    }
    let percent = if reply[6] <= 100 { reply[6] as i32 } else { -1 };
    let millivolts = ((reply[8] as i32) << 8) | reply[9] as i32;
    Some((percent, reply[7] != 0, millivolts))
}

fn corsair_compx_query(dev: &HidDevice, command: u8) -> Option<Vec<u8>> {
    let mut request = [0u8; 17];
    request[0] = 0x08;
    request[1] = command;
    request[16] = corsair_compx_checksum(&request);
    hid_drain(dev, 16);
    dev.write(&request).ok()?;
    read_matching(dev, 500, |reply| {
        reply.len() >= 17 && reply[0] == 0x08 && reply[1] == command
            && reply[16] == corsair_compx_checksum(reply)
    })
}

static BRAGI_MODES: OnceLock<Mutex<HashMap<String, u8>>> = OnceLock::new();

fn bragi_mode(path: &str) -> Option<u8> {
    BRAGI_MODES.get_or_init(|| Mutex::new(HashMap::new())).lock().ok()?.get(path).copied()
}

fn bragi_remember(path: &str, mode: u8) {
    if let Ok(mut modes) = BRAGI_MODES.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        modes.insert(path.to_string(), mode);
    }
}

fn bragi_get_framed(dev: &HidDevice, target: u8, property: u8, mode: u8) -> Option<u32> {
    let request: Vec<u8> = match mode {
        0 => vec![0x00, target, 0x02, property],
        1 => vec![0x00, 0x02, target, 0x02, property],
        _ => vec![0x02, target, 0x02, property],
    };
    hid_drain(dev, 16);
    dev.write(&request).ok()?;
    let source = target & 0x07;
    let deadline = now_ms() + 300;
    let mut buf = [0u8; 128];
    loop {
        let left = deadline.saturating_sub(now_ms());
        if left == 0 {
            return None;
        }
        let n = dev.read_timeout(&mut buf, left as i32).ok()?;
        if n == 0 {
            continue;
        }
        let reply = &buf[..n];
        // Numbered and unnumbered Bragi replies put the source at offset 1 or 0.
        for offset in [0usize, 1] {
            if reply.len() < offset + 7 {
                continue;
            }
            if reply[offset] != source || reply[offset + 1] != 0x02 {
                continue;
            }
            if reply[offset + 2] != 0x00 {
                return None; // a valid error reply (e.g. no such property)
            }
            return Some(
                reply[offset + 3] as u32
                    | (reply[offset + 4] as u32) << 8
                    | (reply[offset + 5] as u32) << 16
                    | (reply[offset + 6] as u32) << 24,
            );
        }
    }
}

fn bragi_get(dev: &HidDevice, path: &str, target: u8, property: u8) -> Option<u32> {
    if let Some(mode) = bragi_mode(path) {
        if let Some(value) = bragi_get_framed(dev, target, property, mode) {
            return Some(value);
        }
        bragi_remember(path, 255); // forget: re-detect framings on the next property
    }
    for mode in [0u8, 1, 2] {
        if let Some(value) = bragi_get_framed(dev, target, property, mode) {
            bragi_remember(path, mode);
            return Some(value);
        }
    }
    None
}

fn bragi_targets(bits: Option<u32>) -> Vec<u8> {
    let mut targets = Vec::new();
    match bits {
        Some(bits) if bits & 0xFE != 0 => {
            for index in 1..=7u8 {
                if (bits >> index) & 1 != 0 {
                    targets.push(0x08 | index);
                }
            }
        }
        _ => {
            for index in 1..=3u8 {
                targets.push(0x08 | index);
            }
        }
    }
    targets.push(0x08);
    targets
}

pub(super) fn poll_corsair(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for pid in unique_pids(infos, CORSAIR_VID) {
        if CORSAIR_VOID_PIDS.contains(&pid) {
            for info in infos_for(infos, CORSAIR_VID, pid) {
                let page = info.usage_page();
                if page != 0xFFC5 && page != 0xFF00 {
                    continue;
                }
                let Some(dev) = open(api, info) else {
                    continue;
                };
                hid_drain(&dev, 16);
                let Ok(reply) = hid_exchange(&dev, &[0xC9, 0x64], 64, 1000) else {
                    continue;
                };
                if reply.len() < 5 {
                    continue;
                }
                let status = reply[4];
                let name = match product_name(info) {
                    name if name.is_empty() => "Corsair wireless headset".to_string(),
                    name => name,
                };
                let mut device = new_device(
                    format!("corsair:{}", hex4(pid)),
                    name,
                    "2.4 GHz receiver",
                    "headset",
                    DEFAULT_GRACE_SEC,
                );
                device.connected = status != 0;
                device.charging = status == 4 || status == 5;
                if matches!(status, 1 | 2 | 4 | 5) {
                    device.percent = clamp100((reply[2] & 0x7F) as i32);
                }
                collector.add(device);
                break;
            }
            continue;
        }

        if CORSAIR_COMPX_PIDS.contains(&pid) {
            for info in infos_for(infos, CORSAIR_VID, pid) {
                if info.usage_page() != 0xFF02 || info.usage() != 0x0002 {
                    continue;
                }
                let Some(dev) = open(api, info) else {
                    continue;
                };
                let mut connected = false;
                let mut answered = false;
                if let Some(reply) = corsair_compx_query(&dev, 0x03) {
                    answered = true;
                    connected = reply[6] != 0;
                }
                let name = match pid {
                    0x2B2A => "Corsair Sabre V2 Pro Ultralight",
                    _ => "Corsair Sabre v2 PRO WIRELESS MG",
                };
                let mut device = new_device(
                    format!("corsair:{}", hex4(pid)),
                    name.to_string(),
                    "2.4 GHz receiver",
                    "mouse",
                    1800,
                );
                if !answered || connected {
                    if let Some(reply) = corsair_compx_query(&dev, 0x04) {
                        if let Some((percent, charging, millivolts)) = decode_corsair_compx(&reply) {
                            answered = true;
                            connected = true;
                            device.percent = percent;
                            device.charging = charging;
                            device.millivolts = millivolts;
                        }
                    } else if answered && connected {
                        device.asleep = true;
                    }
                }
                if !answered {
                    continue;
                }
                if !connected {
                    continue;
                }
                collector.add(device);
                break;
            }
            continue;
        }

        let known_bragi = CORSAIR_BRAGI_PIDS.contains(&pid);
        for info in infos_for(infos, CORSAIR_VID, pid) {
            let page = info.usage_page();
            let is_bragi = page == 0xFF42
                || (known_bragi && page >= 0xFF00)
                || (known_bragi && info.interface_number() == 4);
            if !is_bragi {
                continue;
            }
            let Some(dev) = open(api, info) else {
                continue;
            };
            let path = info.path().to_string_lossy().to_string();
            let product = product_name(info);
            let receiver = product.is_empty() || product.contains("Receiver");
            let bits = bragi_get(&dev, &path, 0x08, 0x36);
            let mut any = false;

            for target in bragi_targets(bits) {
                if target == 0x08 && any {
                    break;
                }
                let Some(mut level) = bragi_get(&dev, &path, target, 0x0F) else {
                    continue;
                };
                let mut retries = 0;
                while (level == 0 || level > 1000) && retries < 2 {
                    retries += 1;
                    let Some(retry) = bragi_get(&dev, &path, target, 0x0F) else {
                        break;
                    };
                    level = retry;
                }
                if level > 1000 {
                    continue;
                }

                let mut name = if product.is_empty() { "Corsair wireless device".to_string() } else { product.clone() };
                let mut kind = guess_kind(&name);
                let mut other_device = false;
                let mut dev_pid = 0u32;
                if target != 0x08 && bragi_get(&dev, &path, target, 0x12).is_some_and(|pid| {
                    dev_pid = pid;
                    pid != 0
                }) {
                    if dev_pid == 0x1B7E {
                        name = "Corsair Dark Core RGB Pro SE".to_string();
                        kind = "mouse";
                    } else if (dev_pid >> 8) == 0x0A {
                        kind = "headset";
                        if receiver {
                            name = "Corsair wireless headset".to_string();
                        }
                    } else {
                        other_device = true;
                        if receiver {
                            name = "Corsair wireless device".to_string();
                        }
                        if kind == "headset" {
                            kind = "other";
                        }
                    }
                }
                let headset_receiver = (pid >> 8) == 0x0A;
                if kind == "other" && headset_receiver && !other_device {
                    kind = "headset";
                }
                if kind == "other" && !(headset_receiver && other_device) {
                    kind = guess_kind(&name);
                }
                if other_device && receiver {
                    name = match kind {
                        "mouse" => "Corsair wireless mouse".to_string(),
                        "keyboard" => "Corsair wireless keyboard".to_string(),
                        _ => name,
                    };
                }
                if headset_receiver && !other_device && kind == "other" {
                    kind = "headset";
                }

                let mut device = new_device(
                    format!("corsair:{}:{}", hex4(pid), target),
                    name,
                    if target == 0x08 { "USB / Bluetooth" } else { "Corsair receiver" },
                    kind,
                    DEFAULT_GRACE_SEC,
                );
                device.percent = clamp100((level as i32 + 5) / 10);
                if let Some(charge) = bragi_get(&dev, &path, target, 0x10) {
                    device.charging = charge == 1 || charge == 3;
                }
                collector.add(device);
                any = true;
            }
            if any {
                break;
            }
        }
    }
}

// ---------------------------------------------------------------------------
// HyperX (03F0 HP / 0951 Kingston): Pulsefire Haste / Dart wireless mice.
// ---------------------------------------------------------------------------

fn hyperx_query(dev: &HidDevice, request: &[u8], timeout_ms: i32, mut accept: impl FnMut(&[u8]) -> bool) -> Option<Vec<u8>> {
    hid_drain(dev, 16);
    dev.write(request).ok()?;
    read_matching(dev, timeout_ms, &mut accept)
}

fn decode_hyperx_haste(reply: &[u8]) -> Option<(i32, bool, i32)> {
    if reply.len() < 8 || reply[0] != 0x51 || reply[1] != 0x02 || reply[2] > 100 {
        return None;
    }
    let millivolts = reply[6] as i32 | (reply[7] as i32) << 8;
    Some((reply[2] as i32, reply[3] == 0x01 || reply[3] == 0x02, millivolts))
}

fn hyperx_haste_name(pid: u16) -> &'static str {
    match pid {
        0x0AB5 => "HyperX Pulsefire Haste 2 Core Wireless",
        0x0DA0 => "HyperX Pulsefire Haste 2 Mini",
        0x06BF => "HyperX Pulsefire Saga Pro",
        _ => "HyperX Pulsefire Haste 2 Wireless",
    }
}

fn hyperx_haste_wireless(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo], pid: u16) {
    let wired = pid == 0x0D97;
    let Some(info) = find_info(infos, HYPERX_VID_HP, pid, |info| info.usage_page() >= 0xFF00) else {
        return;
    };
    let Some(dev) = open(api, info) else {
        return;
    };
    let query = |command: u8, sub: u8| {
        hyperx_query(&dev, &[command, sub], 1000, |reply| {
            reply.len() >= 8 && reply[0] == command + 1 && reply[1] == sub
        })
    };

    let link = query(0x52, 0x01);
    let link_known = link.is_some();
    let linked = wired || !link_known || link.as_ref().is_some_and(|reply| reply[2] != 0);

    let mut battery = None;
    if linked {
        for _ in 0..4 {
            let mut waking = false;
            let reply = hyperx_query(&dev, &[0x50, 0x02], 1000, |reply| {
                if reply.first().copied() == Some(0xFF) {
                    waking = true;
                    return true;
                }
                reply.len() >= 8 && reply[0] == 0x51 && reply[1] == 0x02
            });
            match reply {
                Some(reply) if !waking => {
                    battery = decode_hyperx_haste(&reply);
                    break;
                }
                Some(_) => sleep_ms(30),
                None => break,
            }
        }
    }
    if !link_known && battery.is_none() {
        return;
    }

    // The mouse reports a fake ~40% for a few seconds after power-on; do not trust it.
    static LINK_UP_MS: AtomicU64 = AtomicU64::new(0);
    static POLLED: AtomicBool = AtomicBool::new(false);
    const SETTLE_MS: u64 = 6000;
    let now = now_ms();
    if !linked {
        LINK_UP_MS.store(0, Ordering::Relaxed);
    } else if LINK_UP_MS.load(Ordering::Relaxed) == 0 {
        let started = if POLLED.load(Ordering::Relaxed) { now } else { now.saturating_sub(SETTLE_MS) };
        LINK_UP_MS.store(started, Ordering::Relaxed);
    }
    POLLED.store(true, Ordering::Relaxed);
    let settled = now.saturating_sub(LINK_UP_MS.load(Ordering::Relaxed)) >= SETTLE_MS;

    let mut device = new_device(
        format!("hyperx:{}", hex4(if wired { 0x0F98 } else { pid })),
        hyperx_haste_name(pid).to_string(),
        if wired { "USB cable" } else { "2.4 GHz receiver" },
        "mouse",
        1800,
    );
    device.connected = linked;
    if let Some((percent, charging, millivolts)) = battery {
        if settled {
            device.percent = percent;
            device.charging = charging;
            device.millivolts = millivolts;
        }
    }
    collector.merge(device);
}

pub(super) fn poll_hyperx(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    // Original Pulsefire Haste Wireless (2.4 GHz receiver 028E, cable 048E).
    for pid in [0x028Eu16, 0x048E] {
        let Some(info) = find_info(infos, HYPERX_VID_HP, pid, |info| {
            info.usage_page() == 0xFF00 && info.usage() == 0x0001
        }) else {
            continue;
        };
        let Some(dev) = open(api, info) else {
            continue;
        };
        let Some(reply) = hyperx_query(&dev, &[0x00, 0x51], 800, |reply| reply.len() >= 6 && reply[0] == 0x51) else {
            continue;
        };
        let mut device = new_device(
            format!("hyperx:{}", hex4(pid)),
            "HyperX Pulsefire Haste Wireless".to_string(),
            if pid == 0x028E { "2.4 GHz receiver" } else { "USB cable" },
            "mouse",
            DEFAULT_GRACE_SEC,
        );
        if (1..=100).contains(&reply[4]) {
            device.percent = reply[4] as i32;
            device.charging = reply[5] == 0x01 || reply[5] == 0x02;
        }
        collector.add(device);
    }

    for pid in [0x0AB5u16, 0x0D97, 0x0F98, 0x0DA0, 0x06BF] {
        hyperx_haste_wireless(api, collector, infos, pid);
    }

    // Pulsefire Dart (Kingston dongle 0951:16E1).
    if let Some(info) = find_info(infos, HYPERX_VID_KINGSTON, 0x16E1, |info| info.usage_page() == 0xFF00) {
        if let Some(dev) = open(api, info) {
            if let Some(reply) = hyperx_query(&dev, &[0x00, 0x51], 1000, |reply| reply.len() >= 6 && reply[0] == 0x51) {
                let mut device = new_device(
                    format!("hyperx:{}", hex4(0x16E1)),
                    "HyperX Pulsefire Dart".to_string(),
                    "2.4 GHz receiver",
                    "mouse",
                    DEFAULT_GRACE_SEC,
                );
                if reply[1] == 0x00 && reply[2] == 0x00 && reply[3] == 0x03 && reply[4] <= 100 {
                    device.percent = reply[4] as i32;
                    device.charging = reply[5] == 0x01;
                } else {
                    device.asleep = true;
                }
                collector.add(device);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corsair_compx_checksums_and_decodes() {
        let mut reply = [0u8; 17];
        reply[0] = 0x08;
        reply[1] = 0x04;
        reply[6] = 64;
        reply[7] = 1;
        reply[8] = 0x0F;
        reply[9] = 0xA0;
        reply[16] = corsair_compx_checksum(&reply);
        let sum: u32 = reply[..16].iter().map(|byte| *byte as u32).sum();
        assert_eq!((sum + reply[16] as u32) % 256, 0x55);
        assert_eq!(decode_corsair_compx(&reply), Some((64, true, 0x0FA0)));
        reply[16] ^= 0x01;
        assert_eq!(decode_corsair_compx(&reply), None);
    }

    #[test]
    fn hyperx_haste_decodes_percent_and_charge() {
        let mut reply = [0u8; 12];
        reply[0] = 0x51;
        reply[1] = 0x02;
        reply[2] = 63;
        reply[3] = 0x01;
        reply[6] = 0x10;
        reply[7] = 0x0E;
        assert_eq!(decode_hyperx_haste(&reply), Some((63, true, 0x0E10)));
        reply[2] = 101;
        assert_eq!(decode_hyperx_haste(&reply), None);
    }
}
