//! Native port of BatteryHub's enthusiast wireless mouse and keyboard drivers.
//!
//! Ported from `tmp-dev/upstream/wdbm/src/drivers`: `family_readers.h` (Compx CX52850, Nordic 52840,
//! Raigor and Sinowealth readers), `lamzu.cpp`, `pulsar.cpp`, `keychron.cpp`, `rapoo.cpp`,
//! `mchose.cpp`, `vgn_protocol.cpp` + `vgn_table.inc`, `atk_bitmouse.cpp`, `wlmouse.cpp` and
//! `finalmouse.cpp`. Device keys keep BatteryHub's spelling so battery history survives the port.
//! Everything here is read-only, and a silent, asleep or unopenable interface is skipped, never fatal.

mod brands;
mod families;
mod vgn;

use std::collections::HashSet;
use std::time::Instant;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::BatteryDriver;
use crate::drivers::{hid_drain, open_info};
use crate::models::BatteryDevice;

pub struct EnthusiastGenericBatteryDriver;

impl BatteryDriver for EnthusiastGenericBatteryDriver {
    fn id(&self) -> &'static str {
        "enthusiast-generic"
    }

    fn probe(&self, api: &HidApi, infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        let mut out = Vec::new();
        let mut claimed = HashSet::new();
        families::poll_lamzu(api, infos, &mut out, &mut claimed);
        families::poll_pulsar(api, infos, &mut out, &mut claimed);
        brands::poll_keychron(api, infos, &mut out, &mut claimed);
        families::poll_rapoo(api, infos, &mut out, &mut claimed);
        brands::poll_mchose(api, infos, &mut out, &mut claimed);
        brands::poll_atk(api, infos, &mut out, &mut claimed);
        vgn::poll_wlmouse(api, infos, &mut out, &mut claimed);
        vgn::poll_finalmouse(api, infos, &mut out, &mut claimed);
        vgn::poll_vgn(api, infos, &mut out, &mut claimed);
        poll_compx_family(api, infos, &mut out, &mut claimed);
        poll_nordic_family(api, infos, &mut out, &mut claimed);
        poll_raigor_family(api, infos, &mut out, &mut claimed);
        poll_sinowealth_family(api, infos, &mut out, &mut claimed);
        out
    }
}

// ---------------------------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------------------------

pub(super) fn hex4(value: u16) -> String {
    format!("{value:04X}")
}

pub(super) fn dev(key: String, name: &str, via: &str, kind: &str) -> BatteryDevice {
    BatteryDevice {
        key,
        name: name.to_string(),
        via: via.to_string(),
        kind: kind.to_string(),
        percent: -1,
        level: String::new(),
        detail: String::new(),
        charging: false,
        asleep: false,
        connected: true,
        millivolts: 0,
        grace_sec: 0,
    }
}

pub(super) fn add(out: &mut Vec<BatteryDevice>, device: BatteryDevice) {
    if out.iter().any(|known| known.key == device.key) {
        return;
    }
    out.push(device);
}

pub(super) fn open(api: &HidApi, info: &DeviceInfo) -> Option<HidDevice> {
    open_info(api, info).ok()
}

pub(super) fn drain(dev: &HidDevice) {
    hid_drain(dev, 8);
}

pub(super) fn write_out(dev: &HidDevice, data: &[u8]) -> bool {
    dev.write(data).is_ok()
}

pub(super) fn write_feature(dev: &HidDevice, data: &[u8]) -> bool {
    dev.send_feature_report(data).is_ok()
}

pub(super) fn read_feature(dev: &HidDevice, report_id: u8, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len.max(1)];
    buf[0] = report_id;
    match dev.get_feature_report(&mut buf) {
        Ok(n) if n > 0 => {
            buf.truncate(n);
            Some(buf)
        }
        _ => None,
    }
}

pub(super) fn read_input(dev: &HidDevice, len: usize, timeout_ms: i32) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len.max(1)];
    match dev.read_timeout(&mut buf, timeout_ms) {
        Ok(n) if n > 0 => {
            buf.truncate(n);
            Some(buf)
        }
        _ => None,
    }
}

pub(super) fn read_until(
    dev: &HidDevice,
    len: usize,
    deadline: Instant,
    mut accept: impl FnMut(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let packet = read_input(dev, len, (left.as_millis().min(500) as i32).max(1))?;
        if accept(&packet) {
            return Some(packet);
        }
    }
}

pub(super) fn pids(infos: &[DeviceInfo], vid: u16) -> Vec<u16> {
    let mut found: Vec<u16> = Vec::new();
    for info in infos.iter().filter(|info| info.vendor_id() == vid) {
        if !found.contains(&info.product_id()) {
            found.push(info.product_id());
        }
    }
    found
}

pub(super) fn has(info: &DeviceInfo, page: u16, usage: u16) -> bool {
    info.usage_page() == page && info.usage() == usage
}

pub(super) fn product(info: &DeviceInfo) -> String {
    info.product_string().unwrap_or("").trim().to_string()
}

pub(super) fn percent(level: i32) -> i32 {
    if (0..=100).contains(&level) {
        level
    } else {
        -1
    }
}

// ---------------------------------------------------------------------------------------------
// Shared family fallbacks over known ids: Compx (Kysona / Redragon / Hitscan / G-Wolves / ATK),
// Nordic 52840 (Sprime PM1, Ninjutso Sora V2), Raigor dongles and the Sinowealth receiver.
// ---------------------------------------------------------------------------------------------

fn compx_cable(vid: u16, pid: u16) -> bool {
    (vid == 0x3554 && matches!(pid, 0xF55E | 0xFB43))
        || (vid == 0x373B && pid == 0x1272)
        || (vid == 0x35BB && matches!(pid, 0xD3FA | 0xD3FC | 0xD3FD))
}

fn compx_name(vid: u16, pid: u16, info: &DeviceInfo) -> String {
    if vid == 0x3554 && matches!(pid, 0xF55D | 0xF5D5 | 0xF55E) {
        return "Redragon wireless mouse".to_string();
    }
    if vid == 0x3770 {
        return "Hitscan Hyperlight".to_string();
    }
    if vid == 0x33E4 {
        return "G-Wolves mouse".to_string();
    }
    let mut name = product(info);
    for suffix in [" Dongle", " Receiver", " 2.4G", " Wireless Receiver"] {
        if name.len() > suffix.len() && name.ends_with(suffix) {
            name.truncate(name.len() - suffix.len());
        }
    }
    if name.is_empty() {
        if vid == 0x373B {
            "ATK wireless mouse".to_string()
        } else {
            "Wireless mouse".to_string()
        }
    } else {
        name
    }
}

fn poll_compx_family(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    for vid in [0x3554u16, 0x373B, 0x3770, 0x33E4, 0x35BB, 0x379A] {
        for pid in pids(infos, vid) {
            if claimed.contains(&(vid, pid)) {
                continue;
            }
            if vid == 0x3554 && matches!(pid, 0xFA09 | 0xFB40) {
                continue;
            }
            if vid == 0x35BB && !matches!(pid, 0xD3FA..=0xD3FD) {
                continue;
            }
            if vid == 0x379A && !matches!(pid, 0x3328 | 0x0CEC | 0x3319) {
                continue;
            }
            for info in infos.iter().filter(|info| {
                info.vendor_id() == vid && info.product_id() == pid && info.usage_page() >= 0xFF00
            }) {
                let Some(hid) = open(api, info) else { continue };
                let Some(link) = families::compx_query(&hid, 0x03) else {
                    continue;
                };
                let connected = link[6] != 0;
                if !connected {
                    claimed.insert((vid, pid));
                    break;
                }
                let mut device = dev(
                    format!("kysona:{}:{}", hex4(vid), hex4(pid)),
                    &compx_name(vid, pid, info),
                    if compx_cable(vid, pid) {
                        "USB cable"
                    } else {
                        "2.4 GHz receiver"
                    },
                    "mouse",
                );
                device.grace_sec = 1800;
                if let Some(battery) = families::compx_query(&hid, 0x04) {
                    device.percent = percent(battery[6] as i32);
                    device.charging = battery[7] != 0;
                    device.millivolts = (battery[8] as i32) << 8 | battery[9] as i32;
                } else {
                    device.asleep = true;
                }
                claimed.insert((vid, pid));
                add(out, device);
                break;
            }
        }
    }
}

fn poll_nordic_family(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x1915;
    for pid in [0xAC11u16, 0xAC12, 0xAC13, 0xAC1C, 0xAD8C, 0xAE1C, 0xAE11] {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFFA0, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let cable = matches!(pid, 0xAC11 | 0xAC12 | 0xAC13 | 0xAE11);
            let sora = pid == 0xAE1C || pid == 0xAE11;
            let Some((level, charging, connected)) = families::nordic_read(&hid, cable, sora) else {
                continue;
            };
            let mut device = dev(
                format!(
                    "{}:{}:{}",
                    if sora { "ninjutso" } else { "sprime" },
                    hex4(VID),
                    hex4(pid)
                ),
                if sora {
                    "Ninjutso Sora V2"
                } else {
                    "Sprime PM1"
                },
                if cable {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.connected = connected;
            device.percent = level;
            device.charging = charging;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
}

fn poll_raigor_family(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    for (vid, pid) in [(0x1EA7u16, 0x0066u16), (0x1EA7, 0x0064), (0x32C2, 0x0064)] {
        if claimed.contains(&(vid, pid)) {
            continue;
        }
        for info in infos.iter().filter(|info| {
            info.vendor_id() == vid && info.product_id() == pid && has(info, 0xFFB5, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(level) = families::raigor_read(&hid) else {
                continue;
            };
            let name = product(info);
            let mut device = dev(
                format!("raigor:{}:{}", hex4(vid), hex4(pid)),
                if name.is_empty() {
                    "2.4 GHz mouse"
                } else {
                    &name
                },
                "2.4 GHz receiver",
                "mouse",
            );
            device.percent = level;
            device.grace_sec = 1800;
            claimed.insert((vid, pid));
            add(out, device);
            break;
        }
    }
}

fn poll_sinowealth_family(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x258A;
    const PID: u16 = 0x002F;
    if claimed.contains(&(VID, PID)) {
        return;
    }
    for info in infos.iter().filter(|info| {
        info.vendor_id() == VID && info.product_id() == PID && has(info, 0xFF00, 0x0001)
    }) {
        let Some(hid) = open(api, info) else { continue };
        let Some(level) = families::sinowealth_read(&hid) else {
            continue;
        };
        let mut device = dev(
            format!("sinowealth:{}:{}", hex4(VID), hex4(PID)),
            "Sinowealth wireless mouse",
            "2.4 GHz receiver",
            "mouse",
        );
        device.percent = level;
        claimed.insert((VID, PID));
        add(out, device);
        break;
    }
}

