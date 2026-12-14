//! Native Rust ports of BatteryHub's major-gaming-brand battery drivers.
//!
//! Protocols are ported from the upstream C++ sources in
//! `tmp-dev/upstream/wdbm/src/drivers/`:
//! * `razer.cpp`   - 90-byte feature reports with an XOR CRC (Razer HyperSpeed).
//! * `steelseries.cpp` - Aerox / Prime / Rival wireless mice (rivalcfg).
//! * `corsair.cpp` - Void, Bragi (Slipstream) and Compx wireless families.
//! * `hyperx.cpp`  - Pulsefire Haste / Dart wireless mice.
//! * `glorious.cpp` - Glorious / Hitscan / G-Wolves / WLMouse Sinowealth mice.
//! * `roccat.cpp`  - Kone Pro Air and Kone XP Air wireless mice.
//! * `rog.cpp`     - ASUS ROG wireless keyboards, mice and the Omni Receiver.
//!
//! Headset-only protocols that have a dedicated driver in `drivers::headset`
//! (SteelSeries Arctis, Corsair Void headset details, HyperX Cloud, ROG Pelta,
//! ROCCAT Syn Max Air) are intentionally left to that module to avoid
//! duplicate entries. Every query below is read-only and every HID error is
//! treated as "this interface does not answer" - nothing panics.

mod corsair_hyperx;
mod glorious_roccat_rog;
mod razer_steelseries;

use std::{collections::HashSet, sync::OnceLock, time::Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::BatteryDriver;
use crate::drivers::open_info;
use crate::models::BatteryDevice;

pub(super) const RAZER_VID: u16 = 0x1532;
pub(super) const STEELSERIES_VID: u16 = 0x1038;
pub(super) const CORSAIR_VID: u16 = 0x1B1C;
pub(super) const HYPERX_VID_HP: u16 = 0x03F0;
pub(super) const HYPERX_VID_KINGSTON: u16 = 0x0951;
pub(super) const ROCCAT_VID: u16 = 0x1E7D;
pub(super) const ROG_VID: u16 = 0x0B05;

pub(super) const DEFAULT_GRACE_SEC: i32 = 60;

pub(super) fn now_ms() -> u64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as u64
}

pub(super) fn sleep_ms(ms: u64) {
    std::thread::sleep(std::time::Duration::from_millis(ms));
}

pub(super) fn clamp100(value: i32) -> i32 {
    value.clamp(0, 100)
}

pub(super) fn hex4(value: u16) -> String {
    format!("{value:04X}")
}

pub(super) fn guess_kind(name: &str) -> &'static str {
    let lowercase = name.to_ascii_lowercase();
    let has = |needle: &str| lowercase.contains(needle);
    if has("mouse") || has("mice") || has("trackball") {
        "mouse"
    } else if has("keyboard") || has("keys") {
        "keyboard"
    } else if has("head") || has("buds") || has("pods") || has("ear") || has("audio") || has("arctis")
        || has("cloud") || has("void") || has("virtuoso")
    {
        "headset"
    } else {
        "other"
    }
}

pub(super) fn product_name(info: &DeviceInfo) -> String {
    info.product_string().unwrap_or("").trim().to_string()
}

pub(super) fn path_has(info: &DeviceInfo, tag: &str) -> bool {
    let path = info.path().to_string_lossy().to_ascii_lowercase();
    path.contains(tag)
}

pub(super) fn new_device(
    key: String,
    name: String,
    via: &str,
    kind: &str,
    grace_sec: i32,
) -> BatteryDevice {
    BatteryDevice {
        key,
        name,
        via: via.to_string(),
        kind: kind.to_string(),
        percent: -1,
        level: String::new(),
        detail: String::new(),
        charging: false,
        asleep: false,
        connected: true,
        millivolts: 0,
        grace_sec,
    }
}

pub(super) fn infos_for(
    infos: &[DeviceInfo],
    vid: u16,
    pid: u16,
) -> impl Iterator<Item = &DeviceInfo> {
    infos
        .iter()
        .filter(move |info| info.vendor_id() == vid && info.product_id() == pid)
}

pub(super) fn find_info<F>(
    infos: &[DeviceInfo],
    vid: u16,
    pid: u16,
    predicate: F,
) -> Option<&DeviceInfo>
where
    F: Fn(&DeviceInfo) -> bool,
{
    infos_for(infos, vid, pid).find(|info| predicate(info))
}

pub(super) fn unique_pids(infos: &[DeviceInfo], vid: u16) -> Vec<u16> {
    let mut pids = Vec::new();
    for info in infos.iter().filter(|info| info.vendor_id() == vid) {
        if !pids.contains(&info.product_id()) {
            pids.push(info.product_id());
        }
    }
    pids
}

pub(super) fn open(api: &HidApi, info: &DeviceInfo) -> Option<HidDevice> {
    open_info(api, info).ok()
}

/// Read input reports until `accept` matches, or the timeout expires.
pub(super) fn read_matching<F>(dev: &HidDevice, timeout_ms: i32, mut accept: F) -> Option<Vec<u8>>
where
    F: FnMut(&[u8]) -> bool,
{
    let deadline = now_ms() + timeout_ms.max(1) as u64;
    let mut buf = [0u8; 128];
    loop {
        let left = deadline.saturating_sub(now_ms());
        if left == 0 {
            return None;
        }
        match dev.read_timeout(&mut buf, left as i32) {
            Ok(n) if n > 0 => {
                if accept(&buf[..n]) {
                    return Some(buf[..n].to_vec());
                }
            }
            _ => return None,
        }
    }
}

pub(super) fn get_feature(dev: &HidDevice, report_id: u8, len: usize) -> Option<Vec<u8>> {
    let mut buf = vec![0u8; len];
    buf[0] = report_id;
    let read = dev.get_feature_report(&mut buf).ok()?;
    if read == 0 {
        return None;
    }
    buf.truncate(read);
    Some(buf)
}

pub(super) struct Collector {
    pub(super) out: Vec<BatteryDevice>,
}

impl Collector {
    pub(super) fn add(&mut self, device: BatteryDevice) {
        if !self.out.iter().any(|known| known.key == device.key) {
            self.out.push(device);
        }
    }

    /// Merge a second reading for the same key: a live level wins over an
    /// unknown one, a cable reading wins over a receiver reading, and charging
    /// flags are OR-ed.
    pub(super) fn merge(&mut self, device: BatteryDevice) {
        if let Some(existing) = self.out.iter_mut().find(|known| known.key == device.key) {
            existing.charging |= device.charging;
            let prefer_new = (device.via == "USB cable" && existing.via != "USB cable")
                || (device.percent >= 0 && existing.percent < 0)
                || (device.percent >= 0 && device.charging && !existing.charging);
            if prefer_new {
                existing.percent = device.percent;
                existing.connected = device.connected;
                existing.asleep = device.asleep;
                existing.millivolts = device.millivolts;
                existing.via = device.via;
            }
        } else {
            self.out.push(device);
        }
    }

    pub(super) fn add_once_by_name(&mut self, seen: &mut HashSet<String>, device: BatteryDevice) {
        if seen.insert(device.name.clone()) {
            self.out.push(device);
        }
    }
}

pub struct MajorBrandsBatteryDriver;

impl BatteryDriver for MajorBrandsBatteryDriver {
    fn id(&self) -> &'static str {
        "major-brands"
    }

    fn probe(&self, api: &HidApi, infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        let mut collector = Collector { out: Vec::new() };
        razer_steelseries::poll_razer(api, &mut collector, infos);
        razer_steelseries::poll_steelseries(api, &mut collector, infos);
        corsair_hyperx::poll_corsair(api, &mut collector, infos);
        glorious_roccat_rog::poll_glorious(api, &mut collector, infos);
        glorious_roccat_rog::poll_roccat(api, &mut collector, infos);
        glorious_roccat_rog::poll_rog(api, &mut collector, infos);
        corsair_hyperx::poll_hyperx(api, &mut collector, infos);
        collector.out
    }
}
