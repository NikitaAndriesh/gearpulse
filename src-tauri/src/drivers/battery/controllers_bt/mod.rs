//! Battery levels for game controllers and standard HID battery collections.
//!
//! Native port of four BatteryHub (WDBM) C++ drivers:
//!  * `playstation.cpp`: DualShock 4 / DualSense over USB or Bluetooth. The
//!    battery rides in the regular input report, so nothing is ever written to
//!    the pad: a feature read would switch a Bluetooth pad to full reports and
//!    hide its input from games, joy.cpl and browsers.
//!  * `switch_pro.cpp`: Switch Pro-compatible pads (`057E:2009`), including the
//!    GameSir Tarantula Pro behind its 2.4 GHz receiver in Switch mode.
//!  * `hid_battery_class.cpp`: standard HID battery collections, read through
//!    the battery usages in their feature / input reports.
//!  * `generic.cpp`: the descriptor-based HID battery fallback, plus the
//!    Bluetooth link handling for devices whose HID collection carries a
//!    standard battery usage.
//!
//! The C++ `hid_battery_class` reads the Windows battery IOCTLs and
//! `generic.cpp` reads `DEVPKEY_Bluetooth_Battery`; `hidapi` exposes neither, so
//! the same devices are read from the battery usages in their HID reports.
//! Both probe functions only ever read: no feature report is sent to a
//! controller to "unlock" a full report, because that would change how every
//! other program sees the pad.
//!
//! Every HID error is treated as "device not readable right now": the probe
//! skips that interface and never panics.

mod hid_class;
mod playstation_switch;

use std::collections::HashSet;

use hidapi::{BusType, DeviceInfo, HidApi};

use super::BatteryDriver;
use crate::models::BatteryDevice;

const SONY_VENDOR_ID: u16 = 0x054C;
const NINTENDO_VENDOR_ID: u16 = 0x057E;
const SWITCH_PRO_PRODUCT_ID: u16 = 0x2009;

const SWITCH_LEVELS: [&str; 5] = ["Empty", "Critical", "Low", "Medium", "Full"];

pub struct ControllersBtBatteryDriver;

impl BatteryDriver for ControllersBtBatteryDriver {
    fn id(&self) -> &'static str {
        "controllers_bt"
    }

    fn probe(&self, api: &HidApi, infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        let mut devices = Vec::new();
        // Vendor/product ids a driver above already reported, like the C++
        // `ctx.Claim` / `ctx.IsClaimed` pair.
        let mut claimed: HashSet<(u16, u16)> = HashSet::new();

        playstation_switch::probe_playstation(api, infos, &mut devices, &mut claimed);
        playstation_switch::probe_switch_pro(api, infos, &mut devices, &mut claimed);
        hid_class::probe_hid_battery_class(api, infos, &mut devices, &mut claimed);
        hid_class::probe_generic_hid(api, infos, &mut devices, &mut claimed);

        devices
    }
}

// ---------------------------------------------------------------------------
// Shared helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BatteryReading {
    percent: i32,
    charging: bool,
}

fn build_device(
    key: String,
    name: String,
    via: &str,
    kind: &str,
    reading: BatteryReading,
    level: &str,
    grace_sec: i32,
) -> BatteryDevice {
    BatteryDevice {
        key,
        name,
        via: via.to_string(),
        kind: kind.to_string(),
        percent: reading.percent,
        level: level.to_string(),
        detail: String::new(),
        charging: reading.charging,
        asleep: false,
        connected: true,
        millivolts: 0,
        grace_sec,
    }
}

fn clamp100(value: i32) -> i32 {
    value.clamp(0, 100)
}

fn product_name(info: &DeviceInfo) -> Option<String> {
    let name = info.product_string()?.trim_end().to_string();
    (!name.is_empty()).then_some(name)
}

fn is_bluetooth(info: &DeviceInfo) -> bool {
    if matches!(info.bus_type(), BusType::Bluetooth) {
        return true;
    }
    // Windows keeps the Bluetooth HID service GUID in the device path.
    let path = info.path().to_string_lossy().to_ascii_lowercase();
    path.contains("{00001124-0000-1000-8000-00805f9b34fb}")
        || path.contains("{00001812-0000-1000-8000-00805f9b34fb}")
}
