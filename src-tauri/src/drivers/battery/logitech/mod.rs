//! Logitech battery driver.
//!
//! Native Rust port of BatteryHub's Logitech drivers:
//! - `logitech.cpp`: HID++ 2.0 / 1.0 over Unifying, Bolt and LIGHTSPEED receivers, USB cables and
//!   Bluetooth links, including G headsets.
//! - `logitech_centurion.cpp`: G PRO X 2 LIGHTSPEED, G522 LIGHTSPEED and ASTRO A20 X over their
//!   2.4 GHz receivers (Logitech's "Centurion" transport on the FFA0:0001 vendor collection).
//! - `logitech_g735.cpp`: G735 over its LIGHTSPEED dongle (Centurion-style HID++ in report F2).
//!
//! HID++ message layout: `[report][device index][feature index][function << 4 | sw id][params...]`
//! where report 0x10 is the short (7 byte) and 0x11 the long (20 byte) report. An error reply is
//! `[.., 0xFF, feature, fn | sw, code]` (HID++ 2.0) or `[.., 0x8F, sub id, address, code]`
//! (HID++ 1.0). Battery features: 0x1004 unified battery, 0x1000 battery status, 0x1001 battery
//! voltage, 0x1F20 ADC measurement (headsets). HID++ 1.0 devices answer registers 0x0D and 0x07.
//! Features are discovered through the root feature (0x0000), so no per-model table is needed.

mod centurion;
mod g735;
mod hidpp;

use std::collections::HashSet;

use hidapi::{DeviceInfo, HidApi};

use super::BatteryDriver;
use crate::models::BatteryDevice;

const LOGITECH_VID: u16 = 0x046D;

/// Our HID++ software id; replies addressed to other apps (G HUB, Options+) carry theirs.
const SW_ID: u8 = 0x0D;

const REPORT_SHORT: u8 = 0x10;
const REPORT_LONG: u8 = 0x11;

/// Ping payload for IRoot (0x0000) function 1 (`getProtocolVersion`); the reply's first parameter
/// is the HID++ major version.
const PING_PARAMS: &[u8] = &[0x00, 0x00, 0x5A];

/// The kind of a battery device as the shared `BatteryDevice` model spells it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Other,
    Mouse,
    Headset,
    Keyboard,
    Gamepad,
}

impl Kind {
    fn as_str(self) -> &'static str {
        match self {
            Kind::Other => "other",
            Kind::Mouse => "mouse",
            Kind::Headset => "headset",
            Kind::Keyboard => "keyboard",
            Kind::Gamepad => "controller",
        }
    }
}

/// DEVICE_NAME (0x0005) `getDeviceType`.
fn kind_from_type(kind: u8) -> Kind {
    match kind {
        0x00 | 0x02 => Kind::Keyboard,
        0x03..=0x05 => Kind::Mouse,
        0x08 => Kind::Headset,
        0x0B | 0x0C => Kind::Gamepad,
        _ => Kind::Other,
    }
}

/// Fallback kind from the product name, as the upstream helpers do.
fn guess_kind(name: &str) -> Kind {
    let lowered = name.to_lowercase();
    let has = |needle: &str| lowered.contains(needle);
    if has("mouse") || has("mice") || has("trackball") {
        Kind::Mouse
    } else if has("keyboard") || has("keys") {
        Kind::Keyboard
    } else if has("controller")
        || has("gamepad")
        || has("xbox")
        || has("dualsense")
        || has("dualshock")
        || has("joy-con")
    {
        Kind::Gamepad
    } else if has("head")
        || has("buds")
        || has("pods")
        || has("ear")
        || has("wh-")
        || has("wf-")
        || has("audio")
        || has("speaker")
        || has("arctis")
        || has("cloud")
        || has("void")
        || has("virtuoso")
    {
        Kind::Headset
    } else {
        Kind::Other
    }
}

// ---------------------------------------------------------------------------------------------
// Voltage to percentage tables
// ---------------------------------------------------------------------------------------------

/// Piecewise-linear interpolation between a descending millivolt table and matching percentages.
fn interpolate(millivolts: i32, voltages: &[i32], percents: &[i32]) -> i32 {
    debug_assert_eq!(voltages.len(), percents.len());
    if voltages.is_empty() || percents.is_empty() {
        return -1;
    }
    if millivolts >= voltages[0] {
        return percents[0];
    }
    for i in 1..voltages.len().min(percents.len()) {
        if millivolts >= voltages[i] {
            let span = voltages[i - 1] - voltages[i];
            return percents[i]
                + (percents[i - 1] - percents[i]) * (millivolts - voltages[i])
                    / if span != 0 { span } else { 1 };
        }
    }
    percents[percents.len() - 1]
}

const LI_ION_MV: [i32; 13] = [
    4186, 4067, 3989, 3922, 3859, 3811, 3778, 3751, 3717, 3671, 3646, 3579, 3500,
];
const LI_ION_PCT: [i32; 13] = [100, 90, 80, 70, 60, 50, 40, 30, 20, 10, 5, 2, 0];

/// Voltage to percentage for a typical Li-ion cell (mice / keyboards).
fn li_ion_percent(millivolts: i32) -> i32 {
    interpolate(millivolts, &LI_ION_MV, &LI_ION_PCT)
}

const G533_MV: [i32; 6] = [4200, 3850, 3790, 3750, 3680, 3330];
const G533_PCT: [i32; 6] = [100, 50, 30, 20, 5, 0];
const G535_MV: [i32; 6] = [4175, 3817, 3766, 3730, 3664, 3310];
const G535_PCT: [i32; 6] = [100, 50, 30, 20, 5, 0];
const G633_MV: [i32; 8] = [4100, 3950, 3850, 3750, 3650, 3500, 3300, 3150];
const G633_PCT: [i32; 8] = [100, 80, 60, 40, 20, 10, 5, 0];
/// G733 046D:0AB5: G HUB's `g733_0ab5/battery_0ab5.xml` discharge curve sampled at 5% intervals
/// of remaining energy (the model records discharged mWh).
const G733_MV: [i32; 21] = [
    4175, 4127, 4086, 4054, 4001, 3968, 3944, 3914, 3875, 3840, 3818, 3800, 3783, 3771, 3759,
    3744, 3725, 3695, 3675, 3630, 3341,
];
const G733_PCT: [i32; 21] = [
    100, 95, 90, 85, 80, 75, 70, 65, 60, 55, 50, 45, 40, 35, 30, 25, 20, 15, 10, 5, 0,
];
const G_PRO_MV: [i32; 6] = [4150, 3830, 3780, 3740, 3670, 3320];
const G_PRO_PCT: [i32; 6] = [100, 50, 30, 20, 5, 0];
const PRO_X_MV: [i32; 21] = [
    4102, 4046, 3993, 3950, 3915, 3877, 3838, 3809, 3789, 3772, 3758, 3747, 3736, 3722, 3707,
    3687, 3661, 3644, 3548, 3426, 3293,
];
const PRO_X_PCT: [i32; 21] = [
    100, 95, 90, 85, 80, 75, 70, 65, 60, 55, 50, 45, 40, 35, 30, 25, 20, 15, 10, 5, 0,
];
const HEADSET_DEFAULT_MV: [i32; 6] = [4100, 3850, 3780, 3730, 3650, 3300];
const HEADSET_DEFAULT_PCT: [i32; 6] = [100, 50, 30, 20, 5, 0];

/// Voltage to percentage for G headsets (HeadsetControl and G HUB power models).
fn headset_percent(pid: u16, millivolts: i32) -> i32 {
    match pid {
        0x0A66 => interpolate(millivolts, &G533_MV, &G533_PCT),
        0x0AC4 => interpolate(millivolts, &G535_MV, &G535_PCT),
        0x0A5C | 0x0A89 | 0x0A5B | 0x0A87 | 0x0AFE => {
            interpolate(millivolts, &G633_MV, &G633_PCT)
        }
        0x0AB5 => interpolate(millivolts, &G733_MV, &G733_PCT),
        0x0AAA | 0x0ABA => interpolate(millivolts, &PRO_X_MV, &PRO_X_PCT),
        0x0AA7 | 0x0AFB => interpolate(millivolts, &G_PRO_MV, &G_PRO_PCT),
        _ => interpolate(millivolts, &HEADSET_DEFAULT_MV, &HEADSET_DEFAULT_PCT),
    }
}

// ---------------------------------------------------------------------------------------------
// Battery readings
// ---------------------------------------------------------------------------------------------

/// A battery reading decoded from one device feature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Reading {
    /// 0..=100, or -1 when the device did not report a percentage.
    percent: i32,
    charging: bool,
    /// Battery voltage in millivolts when the device reports it (0 = unknown).
    millivolts: i32,
    /// Set when the device only reports coarse levels ("Full", "Good", "Low", "Critical").
    level: &'static str,
}

impl Reading {
    fn unknown() -> Self {
        Self {
            percent: -1,
            charging: false,
            millivolts: 0,
            level: "",
        }
    }
}

/// UNIFIED_BATTERY (0x1004) `get_status`: `[state of charge][level flags][charging state]`.
fn parse_unified_battery(payload: &[u8]) -> Option<Reading> {
    if payload.len() < 3 {
        return None;
    }
    let soc = i32::from(payload[0]);
    let level = payload[1];
    let state = payload[2];
    let mut reading = Reading::unknown();
    if (1..=100).contains(&soc) {
        reading.percent = soc;
    } else if level != 0 {
        // Coarse level flags: full (8), good (4), low (2), critical (1).
        let (percent, text) = if level & 0x08 != 0 {
            (100, "Full")
        } else if level & 0x04 != 0 {
            (60, "Good")
        } else if level & 0x02 != 0 {
            (20, "Low")
        } else {
            (5, "Critical")
        };
        reading.percent = percent;
        reading.level = text;
    }
    // 1 = discharging, 2 = charging, 3 = charging complete.
    reading.charging = matches!(state, 1..=3);
    Some(reading)
}

/// BATTERY_STATUS (0x1000) `GetBatteryLevelStatus`: `[level %][..][status]`.
fn parse_battery_status(payload: &[u8]) -> Option<Reading> {
    if payload.len() < 3 {
        return None;
    }
    let state = payload[2];
    let mut reading = Reading::unknown();
    reading.charging = matches!(state, 1..=4);
    reading.percent = if payload[0] <= 100 {
        i32::from(payload[0])
    } else {
        -1
    };
    // Firmware that reports 0 % while charging is complete means "full".
    if reading.percent == 0 && state == 3 {
        reading.percent = 100;
    }
    Some(reading)
}

/// BATTERY_VOLTAGE (0x1001) `GetBatteryInfo`: `[millivolts hi][millivolts lo][flags]`.
fn parse_battery_voltage(payload: &[u8]) -> Option<Reading> {
    if payload.len() < 3 {
        return None;
    }
    let millivolts = (i32::from(payload[0]) << 8) | i32::from(payload[1]);
    let mut reading = Reading::unknown();
    reading.millivolts = millivolts;
    reading.charging = payload[2] & 0x80 != 0;
    if millivolts != 0 {
        reading.percent = li_ion_percent(millivolts);
    }
    Some(reading)
}

/// ADC_MEASUREMENT (0x1F20), used by G headsets: `[millivolts hi][millivolts lo][state]`.
fn parse_adc_measurement(payload: &[u8], pid: u16) -> Option<Reading> {
    if payload.len() < 3 {
        return None;
    }
    let millivolts = (i32::from(payload[0]) << 8) | i32::from(payload[1]);
    let mut reading = Reading::unknown();
    reading.millivolts = millivolts;
    reading.charging = payload[2] == 0x03;
    if millivolts != 0 {
        reading.percent = headset_percent(pid, millivolts);
    }
    Some(reading)
}

/// HID++ 1.0 register 0x0D (battery percentage).
fn parse_hidpp10_percent(payload: &[u8]) -> Option<Reading> {
    if payload.len() < 3 || payload[0] == 0 || payload[0] > 100 {
        return None;
    }
    let mut reading = Reading::unknown();
    reading.percent = i32::from(payload[0]);
    reading.charging = (0x21..=0x26).contains(&payload[2]);
    Some(reading)
}

/// HID++ 1.0 register 0x07 (battery level 1..=7 with a charging flag).
fn parse_hidpp10_level(payload: &[u8]) -> Option<Reading> {
    if payload.len() < 2 || payload[0] == 0 {
        return None;
    }
    const PERCENTS: [i32; 8] = [0, 5, 10, 20, 35, 50, 75, 100];
    let level = usize::from(payload[0].min(7));
    let mut reading = Reading::unknown();
    reading.percent = PERCENTS[level];
    reading.level = if level >= 7 {
        "Full"
    } else if level >= 5 {
        "Good"
    } else if level >= 3 {
        "Low"
    } else {
        "Critical"
    };
    reading.charging = (0x21..=0x26).contains(&payload[1]);
    Some(reading)
}

// ---------------------------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------------------------

pub struct LogitechBatteryDriver;

impl BatteryDriver for LogitechBatteryDriver {
    fn id(&self) -> &'static str {
        "logitech"
    }

    fn probe(&self, api: &HidApi, infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        let mut out = Vec::new();
        let mut claimed: HashSet<(u16, u16)> = HashSet::new();
        // Headsets on dedicated dongles first: they share the vendor id with, and would otherwise
        // be probed by, the generic HID++ pass.
        g735::probe_g735(api, infos, &mut claimed, &mut out);
        centurion::probe_centurion(api, infos, &mut claimed, &mut out);
        hidpp::probe_hidpp(api, infos, &mut claimed, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unified_battery_decodes_percentage_and_coarse_levels() {
        let reading = parse_unified_battery(&[87, 0, 1]).unwrap();
        assert_eq!(reading.percent, 87);
        assert!(reading.charging);
        assert_eq!(reading.level, "");

        let full = parse_unified_battery(&[0, 0x08, 0]).unwrap();
        assert_eq!(full.percent, 100);
        assert_eq!(full.level, "Full");
        assert!(!full.charging);

        let low = parse_unified_battery(&[0, 0x02, 3]).unwrap();
        assert_eq!(low.percent, 20);
        assert_eq!(low.level, "Low");
        assert!(low.charging);

        assert!(parse_unified_battery(&[0, 0]).is_none());
    }

    #[test]
    fn battery_status_fills_full_and_rejects_overflow() {
        let charging = parse_battery_status(&[55, 0, 3]).unwrap();
        assert_eq!(charging.percent, 55);
        assert!(charging.charging);

        let complete = parse_battery_status(&[0, 0, 3]).unwrap();
        assert_eq!(complete.percent, 100);

        let unknown = parse_battery_status(&[101, 0, 0]).unwrap();
        assert_eq!(unknown.percent, -1);
        assert!(!unknown.charging);

        assert!(parse_battery_status(&[55, 0]).is_none());
    }

    #[test]
    fn battery_voltage_maps_millivolts_to_percentage() {
        let reading = parse_battery_voltage(&[0x0F, 0xA0, 0x80]).unwrap();
        assert_eq!(reading.millivolts, 4000);
        assert_eq!(reading.percent, 81);
        assert!(reading.charging);

        let empty = parse_battery_voltage(&[0x00, 0x00, 0x00]).unwrap();
        assert_eq!(empty.percent, -1);
        assert_eq!(empty.millivolts, 0);

        assert!(parse_battery_voltage(&[0x0F]).is_none());
    }

    #[test]
    fn adc_measurement_uses_the_headset_curve() {
        // G733 046D:0AB5 reports 4001 mV on the 80 % sample point of its discharge curve.
        let reading = parse_adc_measurement(&[0x0F, 0xA1, 0x03], 0x0AB5).unwrap();
        assert_eq!(reading.percent, 80);
        assert!(reading.charging);

        // An unknown headset falls back to the default G-headset curve: 50 % at 3850 mV.
        let fallback = parse_adc_measurement(&[0x0F, 0x0A, 0x00], 0x1234).unwrap();
        assert_eq!(fallback.percent, 50);
    }

    #[test]
    fn device_type_and_names_map_to_the_shared_kind_strings() {
        assert_eq!(kind_from_type(0x03), Kind::Mouse);
        assert_eq!(kind_from_type(0x08), Kind::Headset);
        assert_eq!(kind_from_type(0x02), Kind::Keyboard);
        assert_eq!(kind_from_type(0x0C), Kind::Gamepad);
        assert_eq!(kind_from_type(0x42), Kind::Other);
        assert_eq!(Kind::Gamepad.as_str(), "controller");

        assert_eq!(guess_kind("USB Receiver"), Kind::Other);
        assert_eq!(guess_kind("Logitech G733 Headset"), Kind::Headset);
        assert_eq!(kind_from_type(0x00).as_str(), "keyboard");
    }

    #[test]
    fn hidpp10_registers_convert_levels_and_charging() {
        let percent = parse_hidpp10_percent(&[64, 0, 0x23]).unwrap();
        assert_eq!(percent.percent, 64);
        assert!(percent.charging);
        assert!(parse_hidpp10_percent(&[0, 0, 0x23]).is_none());
        assert!(parse_hidpp10_percent(&[101, 0, 0x23]).is_none());

        let level = parse_hidpp10_level(&[5, 0x21]).unwrap();
        assert_eq!(level.percent, 50);
        assert_eq!(level.level, "Good");
        assert!(level.charging);
        assert_eq!(parse_hidpp10_level(&[9, 0x00]).unwrap().percent, 100);
    }
}
