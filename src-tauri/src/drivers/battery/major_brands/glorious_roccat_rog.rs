//! Glorious / Hitscan / G-Wolves / WLMouse, ROCCAT Kone and ASUS ROG.

use std::{
    collections::{HashMap, HashSet},
    sync::{Mutex, OnceLock},
};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    find_info, get_feature, guess_kind, hex4, infos_for, new_device, now_ms, open, path_has,
    read_matching, sleep_ms, unique_pids, Collector, DEFAULT_GRACE_SEC, ROCCAT_VID, ROG_VID,
};
use crate::drivers::hid_drain;

// ---------------------------------------------------------------------------
// Glorious / Hitscan / G-Wolves / WLMouse (Sinowealth-style feature report).
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum GloriousVendor {
    Glorious,
    Hitscan,
    GWolves,
    WlMouse,
}

struct GloriousModel {
    vid: u16,
    key_prefix: &'static str,
    delay_ms: u64,
    vendor: GloriousVendor,
}

const GLORIOUS_VENDORS: &[GloriousModel] = &[
    GloriousModel { vid: 0x258A, key_prefix: "glorious:", delay_ms: 50, vendor: GloriousVendor::Glorious },
    GloriousModel { vid: 0x3770, key_prefix: "hitscan:", delay_ms: 200, vendor: GloriousVendor::Hitscan },
    GloriousModel { vid: 0x33E4, key_prefix: "gwolves:", delay_ms: 100, vendor: GloriousVendor::GWolves },
    GloriousModel { vid: 0x36A7, key_prefix: "wlmouse:", delay_ms: 100, vendor: GloriousVendor::WlMouse },
];

fn glorious_name(pid: u16) -> Option<&'static str> {
    match pid {
        0x2022 | 0x2011 => Some("Glorious Model O Wireless"),
        0x2023 | 0x2012 => Some("Glorious Model D Wireless"),
        0x2024 | 0x2013 => Some("Glorious Model O- Wireless"),
        0x2025 | 0x2014 => Some("Glorious Model D- Wireless"),
        0x2033 => Some("Glorious Model O 2 Wireless"),
        0x2034 | 0x2036 | 0x201A => Some("Glorious Model D 2 PRO"),
        _ => None,
    }
}

fn glorious_cable(pid: u16) -> bool {
    matches!(pid, 0x2011 | 0x2012 | 0x2013 | 0x2014 | 0x201A)
}

fn gwolves_name(pid: u16) -> &'static str {
    match pid {
        0x3808 | 0x3817 => "G-Wolves HTM Plus",
        0x6808 | 0x6817 => "G-Wolves HSK Pro 2.0",
        0x5608 | 0x5617 | 0x5618 | 0x5619 => "G-Wolves HTXU",
        0x3608 | 0x3617 | 0x3619 => "G-Wolves Fenrir Pro",
        0x3908 | 0x3917 => "G-Wolves VUK",
        0x7904 | 0x7913 => "G-Wolves HT-S2",
        0x3708 | 0x3717 => "G-Wolves Fenrir Max",
        0x5308 | 0x5317 => "G-Wolves HTS Ultra",
        0x7704 | 0x7713 => "G-Wolves HTR",
        0x3508 | 0x3517 => "G-Wolves Fenrir",
        0x7908 | 0x7917 => "G-Wolves HT-S2 Pro",
        0x5808 | 0x5817 => "G-Wolves HSK Pro",
        0x2708 | 0x2717 | 0x2719 => "G-Wolves HTX Mini",
        0x5408 | 0x5417 | 0x5418 | 0x5419 => "G-Wolves HTS Plus",
        0x5708 | 0x5717 => "G-Wolves HTX",
        0x5908 | 0x5917 => "G-Wolves HSK Plus",
        0x7204 | 0x7203 => "G-Wolves HSK Lite",
        0x7708 | 0x7717 => "G-Wolves HTR Pro",
        0x5804 | 0x5803 => "G-Wolves HSK Pro ACE",
        0x5404 | 0x5403 => "G-Wolves HTS Plus ACE",
        0x5704 | 0x5703 => "G-Wolves HTX ACE",
        0x5904 | 0x5903 => "G-Wolves HSK Plus ACE",
        0x4718 | 0x4719 => "G-Wolves Lycan",
        0x4219 => "G-Wolves WARG",
        0x5219 => "G-Wolves HTS Plus Pro",
        0x3519 => "G-Wolves Fenrir Asym",
        0x2619 => "G-Wolves HTX Mini Asym",
        0x1619 => "G-Wolves Fenrir Max Asym",
        0x2119 => "G-Wolves VUK Mini",
        _ => "G-Wolves wireless mouse",
    }
}

fn gwolves_cable(pid: u16) -> bool {
    matches!(
        pid,
        0x1619 | 0x2119 | 0x2619 | 0x2708 | 0x2719 | 0x3508 | 0x3519 | 0x3608 | 0x3619 | 0x3708
            | 0x3808 | 0x3908 | 0x4219 | 0x4718 | 0x4719 | 0x5219 | 0x5308 | 0x5404 | 0x5408 | 0x5418
            | 0x5419 | 0x5608 | 0x5618 | 0x5619 | 0x5704 | 0x5708 | 0x5804 | 0x5808 | 0x5904 | 0x5908
            | 0x6808 | 0x7204 | 0x7704 | 0x7708 | 0x7904 | 0x7908
    )
}

fn decode_glorious(reply: &[u8]) -> Option<(i32, bool, bool)> {
    if reply.len() < 9 || reply[6] != 0x83 || reply[1] & 0xF0 != 0xA0 {
        return None;
    }
    let charging = reply[7] == 0x01;
    if reply[1] == 0xA1 && reply[8] <= 100 {
        return Some((super::clamp100(reply[8].max(1) as i32), charging, false));
    }
    Some((-1, charging, true))
}

pub(super) fn poll_glorious(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for vendor in GLORIOUS_VENDORS {        for pid in unique_pids(infos, vendor.vid) {
            for info in infos_for(infos, vendor.vid, pid) {
                if matches!(vendor.vendor, GloriousVendor::WlMouse)
                    && !(pid == 0xA874 && info.usage_page() == 0xFFFF && info.usage() == 0)
                {
                    continue;
                }
                let Some(dev) = open(api, info) else {
                    continue;
                };
                let mut parsed = None;
                for attempt in 0..2 {
                    let mut request = vec![0u8; 65];
                    request[3] = 0x02;
                    request[4] = 0x02;
                    request[6] = 0x83;
                    if dev.send_feature_report(&request).is_err() {
                        break;
                    }
                    sleep_ms(vendor.delay_ms);
                    let Some(reply) = get_feature(&dev, 0, 65) else {
                        break;
                    };
                    let Some(decoded) = decode_glorious(&reply) else {
                        break;
                    };
                    if reply[1] == 0xA0 && attempt == 0 {
                        sleep_ms(400);
                        continue;
                    }
                    parsed = Some(decoded);
                    break;
                }
                let Some((percent, charge_flag, asleep)) = parsed else {
                    continue;
                };
                let cable = match vendor.vendor {
                    GloriousVendor::Glorious => glorious_cable(pid),
                    GloriousVendor::Hitscan => pid == 0x0136 || pid == 0x0194,
                    GloriousVendor::GWolves => gwolves_cable(pid),
                    GloriousVendor::WlMouse => false,
                };
                let known = match vendor.vendor {
                    GloriousVendor::Glorious => glorious_name(pid).map(str::to_string),
                    GloriousVendor::Hitscan => Some(
                        match pid {
                            0x0136 => "Hitscan Hyperlight X",
                            0x0194 => "Hitscan Hyperlight N",
                            _ => "Hitscan Hyperlight",
                        }
                        .to_string(),
                    ),
                    GloriousVendor::GWolves => Some(gwolves_name(pid).to_string()),
                    GloriousVendor::WlMouse => Some("WLMouse YING".to_string()),
                };
                let name = known.unwrap_or_else(|| {
                    let product = super::product_name(info);
                    if product.is_empty() { "Wireless device".to_string() } else { product }
                });
                let mut device = new_device(
                    format!("{}{}", vendor.key_prefix, hex4(pid)),
                    name.clone(),
                    if cable { "USB cable" } else { "2.4 GHz receiver" },
                    guess_kind(&name),
                    DEFAULT_GRACE_SEC,
                );
                device.percent = percent;
                device.charging = cable || charge_flag;
                device.asleep = asleep;
                collector.add(device);
                break;
            }
        }
    }

    poll_glorious_model_i(api, collector, infos);
}

const GLORIOUS_MODEL_I_VID: u16 = 0x093A;
const GLORIOUS_MODEL_I_RECEIVER: u16 = 0x821D;
const GLORIOUS_MODEL_I_CABLE: u16 = 0x821A;

struct ModelIListener {
    dev: HidDevice,
    percent: i32,
    last_frame_ms: u64,
}

fn model_i_listeners() -> &'static Mutex<HashMap<String, ModelIListener>> {
    static LISTENERS: OnceLock<Mutex<HashMap<String, ModelIListener>>> = OnceLock::new();
    LISTENERS.get_or_init(|| Mutex::new(HashMap::new()))
}

fn decode_glorious_model_i(report: &[u8]) -> Option<i32> {
    if report.len() >= 3 && report[0] == 0x06 && report[1] == 0xFB && report[2] <= 100 {
        Some(report[2] as i32)
    } else {
        None
    }
}

/// Glorious Model I 2 Wireless: the receiver pushes report 6 every 20-40 s and
/// answers no query, so the handle stays open between polls.
fn poll_glorious_model_i(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    let receivers: Vec<&DeviceInfo> = infos_for(infos, GLORIOUS_MODEL_I_VID, GLORIOUS_MODEL_I_RECEIVER)
        .filter(|info| {
            info.interface_number() == 1 && info.usage_page() == 0xFF00 && info.usage() == 0xFF00
        })
        .collect();
    let Ok(mut listeners) = model_i_listeners().lock() else {
        return;
    };
    if receivers.is_empty() {
        listeners.clear();
        return;
    }
    let cable = infos_for(infos, GLORIOUS_MODEL_I_VID, GLORIOUS_MODEL_I_CABLE).next().is_some();
    let mut present = HashSet::new();

    for info in receivers {
        let path = info.path().to_string_lossy().to_string();
        present.insert(path.clone());
        if !listeners.contains_key(&path) {
            let Some(dev) = open(api, info) else {
                continue;
            };
            listeners.insert(
                path.clone(),
                ModelIListener { dev, percent: -1, last_frame_ms: 0 },
            );
        }
        let Some(listener) = listeners.get_mut(&path) else {
            continue;
        };
        let fresh = listener.last_frame_ms == 0;
        let deadline = now_ms() + if fresh { 5000 } else { 0 };
        let mut buf = [0u8; 64];
        loop {
            if fresh && now_ms() >= deadline {
                break;
            }
            let wait = if fresh { deadline.saturating_sub(now_ms()).max(1) as i32 } else { 30 };
            match listener.dev.read_timeout(&mut buf, wait) {
                Ok(n) if n >= 3 => {
                    if let Some(percent) = decode_glorious_model_i(&buf[..n]) {
                        listener.percent = percent;
                        listener.last_frame_ms = now_ms();
                    }
                }
                _ => break,
            }
        }
        if listener.percent < 0 {
            continue;
        }
        if !cable && now_ms().saturating_sub(listener.last_frame_ms) > 90_000 {
            continue; // off: grace keeps the last value
        }
        let mut device = new_device(
            "glorious:model-i-2".to_string(),
            "Glorious Model I 2 Wireless".to_string(),
            "2.4 GHz receiver",
            "mouse",
            1800,
        );
        device.percent = listener.percent;
        device.charging = cable;
        collector.add(device);
        break;
    }

    listeners.retain(|path, _| present.contains(path));
}

// ---------------------------------------------------------------------------
// ROCCAT (1E7D): Kone Pro Air and Kone XP Air.
// ---------------------------------------------------------------------------

fn decode_roccat_kone(reply: &[u8]) -> Option<i32> {
    if reply.len() >= 6
        && reply[0] == 0x90
        && reply[1] == 0x0A
        && reply[2] == 0x04
        && (1..=100).contains(&reply[5])
    {
        Some(reply[5] as i32)
    } else {
        None
    }
}

fn roccat_kone_pro_air(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for (pid, page, interface, cable) in [(0x2C8Eu16, 0xFF00u16, -1i32, false), (0x2C92, 0xFF13, 1, true)] {
        let Some(info) = find_info(infos, ROCCAT_VID, pid, |info| {
            info.usage_page() == page && (interface < 0 || info.interface_number() == interface)
        }) else {
            continue;
        };
        let Some(dev) = open(api, info) else {
            continue;
        };
        let mut device = new_device(
            "roccat:kone-pro-air".to_string(),
            "ROCCAT Kone Pro Air".to_string(),
            if cable { "USB cable" } else { "2.4 GHz receiver" },
            "mouse",
            1800,
        );
        device.connected = false;
        hid_drain(&dev, 16);
        if dev.write(&[0x00, 0x90, 0x0A]).is_ok() {
            if let Some(reply) = read_matching(&dev, 600, |reply| decode_roccat_kone(reply).is_some()) {
                if let Some(percent) = decode_roccat_kone(&reply) {
                    device.percent = percent;
                    device.connected = true;
                    device.charging = cable;
                }
            }
        }
        if !device.connected && cable {
            continue;
        }
        collector.merge(device);
    }
}

fn roccat_xp_read(dev: &HidDevice, target: u8, command: u8, operation: u8) -> Option<Vec<u8>> {
    let mut request = [0u8; 30];
    request[0] = 0x06;
    request[1] = target;
    request[2] = command;
    request[3] = operation;
    hid_drain(dev, 16);
    dev.send_feature_report(&request).ok()?;
    sleep_ms(90);
    let reply = get_feature(dev, 0x06, 30)?;
    if reply.len() >= 5 && reply[0] == 0x06 {
        Some(reply)
    } else {
        None
    }
}

fn roccat_xp_link(dev: &HidDevice) -> bool {
    let mut linked = false;
    for operation in [0x04u8, 0x05] {
        let mut answered = false;
        let mut last = Vec::new();
        for _ in 0..20 {
            let Some(reply) = roccat_xp_read(dev, 0, 0x00, operation) else {
                return false;
            };
            if reply.len() > 3 && reply[3] != 0 {
                answered = true;
                last = reply;
                break;
            }
            sleep_ms(50);
        }
        if !answered || last.get(3).copied() != Some(0x08) {
            return false;
        }
        if operation == 0x05 {
            linked = last.get(13).copied() == Some(0x01);
        }
    }
    linked
}

fn roccat_kone_xp_air(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for (pid, target, cable) in [(0x2CB2u16, 0u8, true), (0x2CB6, 1, false)] {
        let Some(info) = find_info(infos, ROCCAT_VID, pid, |info| {
            info.interface_number() == 2 && info.usage_page() == 0xFF03 && info.usage() == 0xFF00
        }) else {
            continue;
        };
        let Some(dev) = open(api, info) else {
            continue;
        };
        if !cable && !roccat_xp_link(&dev) {
            continue;
        }
        let Some(reply) = roccat_xp_read(&dev, target, 0x44, 0x07) else {
            continue;
        };
        if reply.len() < 8 || reply[2] != 0x44 || reply[3] != 0x08 || reply[6] > 1 || reply[7] > 100 {
            continue;
        }
        let mut device = new_device(
            "roccat:kone-xp-air".to_string(),
            "ROCCAT Kone XP Air".to_string(),
            if cable { "USB cable" } else { "2.4 GHz receiver" },
            "mouse",
            1800,
        );
        device.percent = reply[7] as i32;
        device.charging = reply[6] == 0 || cable;
        collector.merge(device);
    }
}

pub(super) fn poll_roccat(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    roccat_kone_pro_air(api, collector, infos);
    roccat_kone_xp_air(api, collector, infos);
}

// ---------------------------------------------------------------------------
// ASUS ROG (0B05): [rid] 12 <sub>, 01 keyboard / 07 mouse.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq)]
enum RogKind {
    Keyboard,
    Mouse,
}

struct RogModel {
    pid: u16,
    name: &'static str,
    kind: RogKind,
    report_id: u8,
    interface: i32,
    collection: Option<&'static str>,
    offset: usize,
    scale: i32,
}

const ROG_MODELS: &[RogModel] = &[
    RogModel { pid: 0x1A85, name: "ROG Azoth", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 6, scale: 1 },
    RogModel { pid: 0x1A85, name: "ROG Azoth", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1A83, name: "ROG Azoth", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1C10, name: "ROG Azoth 96 HE", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1B42, name: "ROG Azoth Extreme", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 6, scale: 1 },
    RogModel { pid: 0x1B3F, name: "ROG Azoth Extreme", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1CF1, name: "ROG Azoth Extreme SE", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 6, scale: 1 },
    RogModel { pid: 0x1CEF, name: "ROG Azoth Extreme SE", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1C25, name: "ROG Azoth X", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1C24, name: "ROG Azoth X", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x193E, name: "ROG Falchion", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 11, scale: 1 },
    RogModel { pid: 0x193C, name: "ROG Falchion", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 11, scale: 1 },
    RogModel { pid: 0x1B04, name: "ROG Falchion RX", kind: RogKind::Keyboard, report_id: 0, interface: -1, collection: None, offset: 11, scale: 1 },
    RogModel { pid: 0x1B06, name: "ROG Falchion RX Low Profile", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 11, scale: 1 },
    RogModel { pid: 0x1AB0, name: "ROG Strix Scope II 96", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 6, scale: 1 },
    RogModel { pid: 0x1AAE, name: "ROG Strix Scope II 96", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1B7A, name: "ROG Strix Scope II 96 RX", kind: RogKind::Keyboard, report_id: 2, interface: 2, collection: Some("col02"), offset: 6, scale: 1 },
    RogModel { pid: 0x1B78, name: "ROG Strix Scope II 96 RX", kind: RogKind::Keyboard, report_id: 0, interface: 1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x1A07, name: "ROG Strix Scope RX TKL", kind: RogKind::Keyboard, report_id: 0, interface: -1, collection: None, offset: 6, scale: 1 },
    RogModel { pid: 0x18E5, name: "ROG Chakram", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x18E3, name: "ROG Chakram", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1A1A, name: "ROG Chakram X", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A18, name: "ROG Chakram X", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x18A0, name: "ROG Gladius II Wireless", kind: RogKind::Mouse, report_id: 0, interface: 2, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x197F, name: "ROG Gladius III Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x197D, name: "ROG Gladius III Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A72, name: "ROG Gladius III Aimpoint", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1A72, name: "ROG Gladius III Aimpoint", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A70, name: "ROG Gladius III Aimpoint", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1B0C, name: "ROG Gladius III Aimpoint EVA-02", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1B0A, name: "ROG Gladius III Aimpoint EVA-02", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A94, name: "ROG Harpe Ace Aim Lab Edition", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1A94, name: "ROG Harpe Ace Aim Lab Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A92, name: "ROG Harpe Ace Aim Lab Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1B68, name: "ROG Harpe Ace Extreme", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1B69, name: "ROG Harpe Ace Extreme", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1B67, name: "ROG Harpe Ace Extreme", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1B65, name: "ROG Harpe Ace Mini", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1B63, name: "ROG Harpe Ace Mini", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1AD0, name: "ROG Harpe II Ace", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1C69, name: "ROG Harpe II Ace", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1960, name: "ROG Keris Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x195E, name: "ROG Keris Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1A59, name: "ROG Keris Wireless EVA Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1A57, name: "ROG Keris Wireless EVA Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1A68, name: "ROG Keris Wireless Aimpoint", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1A6A, name: "ROG Keris Wireless Aimpoint", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1A68, name: "ROG Keris Wireless Aimpoint", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A66, name: "ROG Keris Wireless Aimpoint", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1B1A, name: "ROG Keris II Ace", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1B18, name: "ROG Keris II Ace", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1B16, name: "ROG Keris II Ace", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1C0E, name: "ROG Keris II Origin", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1C0C, name: "ROG Keris II Origin", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1D4E, name: "ROG Keris II Origin KJP", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x1D4C, name: "ROG Keris II Origin KJP", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1908, name: "ROG Pugio II", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1906, name: "ROG Pugio II", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1979, name: "ROG Spatha X", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1977, name: "ROG Spatha X", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x18B4, name: "ROG Strix Carry", kind: RogKind::Mouse, report_id: 0, interface: 1, collection: None, offset: 7, scale: 25 },
    RogModel { pid: 0x1949, name: "ROG Strix Impact II Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1947, name: "ROG Strix Impact II Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 25 },
    RogModel { pid: 0x1AD7, name: "ROG Strix Impact III Wireless", kind: RogKind::Mouse, report_id: 3, interface: 2, collection: Some("col03"), offset: 5, scale: 1 },
    RogModel { pid: 0x19F4, name: "TUF Gaming M4 Wireless", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1A8D, name: "TX Gaming Mouse", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1AF5, name: "TX Gaming Mouse Mini", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1AF3, name: "TX Gaming Mouse Mini", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1C57, name: "TUF Gaming Mini Miku Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
    RogModel { pid: 0x1C56, name: "TUF Gaming Mini Miku Edition", kind: RogKind::Mouse, report_id: 0, interface: 0, collection: None, offset: 5, scale: 1 },
];

enum RogReply {
    Ok(Vec<u8>),
    Asleep,
    None,
}

fn rog_query(dev: &HidDevice, report_id: u8, command: u8, sub: u8) -> RogReply {
    hid_drain(dev, 16);
    if dev.write(&[report_id, command, sub]).is_err() {
        return RogReply::None;
    }
    let deadline = now_ms() + 500;
    let mut buf = [0u8; 64];
    loop {
        let left = deadline.saturating_sub(now_ms());
        if left == 0 {
            return RogReply::None;
        }
        let n = match dev.read_timeout(&mut buf, left as i32) {
            Ok(n) => n,
            Err(_) => return RogReply::None,
        };
        if n < 11 {
            continue;
        }
        let mut reply = buf[..n].to_vec();
        if report_id == 0 {
            reply.insert(0, 0x00); // restore the report id slot so offsets match
        }
        if reply.len() < 12 {
            continue;
        }
        if reply[1] == 0xFF && reply[2] == 0xAA {
            return RogReply::Asleep;
        }
        if reply[1] == command && reply[2] == sub {
            return RogReply::Ok(reply);
        }
    }
}

fn decode_rog(reply: &[u8], kind: RogKind, offset: usize, scale: i32) -> (i32, bool, bool) {
    if kind == RogKind::Keyboard {
        let percent = reply.get(offset).copied().map_or(-1, |value| {
            if value <= 100 { value as i32 } else { -1 }
        });
        return (percent, reply.get(9).copied() == Some(1), false);
    }
    let level = reply.get(offset).copied().unwrap_or(0) as i32 * scale;
    if level > 0 && level <= 100 {
        (level, reply.get(10).copied().unwrap_or(0) != 0, false)
    } else {
        (-1, reply.get(10).copied().unwrap_or(0) != 0, true)
    }
}

fn rog_device(model: &RogModel, reply: &[u8]) -> super::BatteryDevice {
    let (percent, charging, asleep) = decode_rog(reply, model.kind, model.offset, model.scale);
    let mut device = new_device(
        format!(
            "rog:{}:{}",
            hex4(model.pid),
            if model.kind == RogKind::Keyboard { "kb" } else { "ms" }
        ),
        model.name.to_string(),
        if model.report_id != 0 { "ROG Omni Receiver" } else { "2.4 GHz receiver / USB" },
        if model.kind == RogKind::Keyboard { "keyboard" } else { "mouse" },
        DEFAULT_GRACE_SEC,
    );
    device.percent = percent;
    device.charging = charging;
    device.asleep = asleep;
    device
}

fn rog_awake() -> &'static Mutex<HashSet<u16>> {
    static AWAKE: OnceLock<Mutex<HashSet<u16>>> = OnceLock::new();
    AWAKE.get_or_init(|| Mutex::new(HashSet::new()))
}

pub(super) fn poll_rog(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    let mut seen_names = HashSet::new();
    let mut claimed: HashSet<u16> = HashSet::new();

    // ROG Omni Receiver: list paired product ids, then read each paired channel.
    for info in infos_for(infos, ROG_VID, 0x1ACE) {
        if info.interface_number() != 2
            || !(path_has(info, "col01") || path_has(info, "col02") || path_has(info, "col03"))
        {
            continue;
        }
        let Some(dev) = open(api, info) else {
            continue;
        };
        let RogReply::Ok(reply) = rog_query(&dev, 0x01, 0xA0, 0x00) else {
            continue;
        };
        claimed.insert(0x1ACE);
        let mut at = 5;
        while at + 1 < reply.len() {
            let pid = u16::from_le_bytes([reply[at], reply[at + 1]]);
            if pid == 0 {
                break;
            }
            for model in ROG_MODELS.iter().filter(|model| model.pid == pid && model.report_id != 0) {
                let Some(target_info) = infos_for(infos, ROG_VID, 0x1ACE)
                    .find(|target| model.collection.is_none_or(|tag| path_has(target, tag)))
                else {
                    continue;
                };
                let Some(target_dev) = open(api, target_info) else {
                    continue;
                };
                let sub = if model.kind == RogKind::Keyboard { 0x01 } else { 0x07 };
                if let RogReply::Ok(target_reply) = rog_query(&target_dev, model.report_id, 0x12, sub) {
                    collector.add_once_by_name(&mut seen_names, rog_device(model, &target_reply));
                }
                break;
            }
            at += 4;
        }
    }

    // Azoth 96 HE behind the SpeedNova 8K receiver (1AD0).
    let mut saw_asleep = false;
    for info in infos_for(infos, ROG_VID, 0x1AD0) {
        if info.interface_number() != 2 || !path_has(info, "col02") {
            continue;
        }
        let Some(dev) = open(api, info) else {
            continue;
        };
        match rog_query(&dev, 0x02, 0x12, 0x01) {
            RogReply::Ok(reply) => {
                if let Ok(mut awake) = rog_awake().lock() {
                    awake.insert(0x1C10);
                }
                let model = RogModel {
                    pid: 0x1C10,
                    name: "ROG Azoth 96 HE",
                    kind: RogKind::Keyboard,
                    report_id: 2,
                    interface: 2,
                    collection: Some("col02"),
                    offset: 6,
                    scale: 1,
                };
                let mut device = rog_device(&model, &reply);
                device.via = "2.4 GHz receiver".to_string();
                collector.add_once_by_name(&mut seen_names, device);
                break;
            }
            RogReply::Asleep => saw_asleep = true,
            RogReply::None => {}
        }
    }
    if saw_asleep && rog_awake().lock().is_ok_and(|awake| awake.contains(&0x1C10)) {
        let model = RogModel {
            pid: 0x1C10,
            name: "ROG Azoth 96 HE",
            kind: RogKind::Keyboard,
            report_id: 2,
            interface: 2,
            collection: Some("col02"),
            offset: 6,
            scale: 1,
        };
        let mut device = rog_device(&model, &[0u8; 16]);
        device.asleep = true;
        device.percent = -1;
        device.via = "2.4 GHz receiver".to_string();
        collector.add_once_by_name(&mut seen_names, device);
    }

    for model in ROG_MODELS {
        if claimed.contains(&model.pid) {
            continue;
        }
        for info in infos_for(infos, ROG_VID, model.pid) {
            if info.usage_page() < 0xFF00 {
                continue;
            }
            if model.interface >= 0 && info.interface_number() != model.interface {
                continue;
            }
            if model.collection.is_some_and(|tag| !path_has(info, tag)) {
                continue;
            }
            let Some(dev) = open(api, info) else {
                continue;
            };
            let sub = if model.kind == RogKind::Keyboard { 0x01 } else { 0x07 };
            match rog_query(&dev, model.report_id, 0x12, sub) {
                RogReply::None => continue,
                RogReply::Asleep => {
                    let awake = rog_awake().lock().is_ok_and(|awake| awake.contains(&model.pid));
                    if model.report_id != 0 && !awake {
                        continue;
                    }
                    let mut device = rog_device(model, &[0u8; 16]);
                    device.asleep = true;
                    device.percent = -1;
                    collector.add_once_by_name(&mut seen_names, device);
                }
                RogReply::Ok(reply) => {
                    if model.report_id != 0 {
                        if let Ok(mut awake) = rog_awake().lock() {
                            awake.insert(model.pid);
                        }
                    }
                    collector.add_once_by_name(&mut seen_names, rog_device(model, &reply));
                }
            }
            claimed.insert(model.pid);
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glorious_decodes_awake_asleep_and_waking() {
        let mut reply = [0u8; 16];
        reply[1] = 0xA1;
        reply[6] = 0x83;
        reply[7] = 0x01;
        reply[8] = 77;
        assert_eq!(decode_glorious(&reply), Some((77, true, false)));
        reply[1] = 0xA4;
        assert_eq!(decode_glorious(&reply), Some((-1, true, true)));
        reply[1] = 0xA0;
        assert_eq!(decode_glorious(&reply), Some((-1, true, true)));
        reply[6] = 0x7F;
        assert_eq!(decode_glorious(&reply), None);
        assert_eq!(decode_glorious_model_i(&[0x06, 0xFB, 64, 0]), Some(64));
        assert_eq!(decode_glorious_model_i(&[0x06, 0xFB, 101, 0]), None);
        assert_eq!(decode_glorious_model_i(&[0x06, 0x00, 64, 0]), None);
    }

    #[test]
    fn rog_decodes_keyboard_and_mouse_gauges() {
        let mut keyboard = [0u8; 16];
        keyboard[6] = 42;
        keyboard[9] = 1;
        assert_eq!(decode_rog(&keyboard, RogKind::Keyboard, 6, 1), (42, true, false));
        let mut mouse = [0u8; 16];
        mouse[5] = 3; // old 0..4 gauge
        mouse[10] = 1;
        assert_eq!(decode_rog(&mouse, RogKind::Mouse, 5, 25), (75, true, false));
        mouse[5] = 0;
        assert_eq!(decode_rog(&mouse, RogKind::Mouse, 5, 25), (-1, true, true));
    }

    #[test]
    fn roccat_kone_decodes_only_valid_levels() {
        let mut reply = [0u8; 8];
        reply[0] = 0x90;
        reply[1] = 0x0A;
        reply[2] = 0x04;
        reply[5] = 77;
        assert_eq!(decode_roccat_kone(&reply), Some(77));
        reply[5] = 0;
        assert_eq!(decode_roccat_kone(&reply), None);
        assert_eq!(decode_roccat_kone(&reply[..4]), None);
    }
}
