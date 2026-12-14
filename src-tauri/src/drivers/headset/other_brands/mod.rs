//! Native Rust ports of HeadsetControl's remaining headset drivers.
//!
//! Every model in this file is a port of the matching upstream C++ device in
//! `headsetcontrol/lib/devices/`: the HID packets, report layouts, checksums,
//! timeouts, pacing and the VID/PID plus usage-page/usage/interface filters are
//! taken from those headers. One model that only speaks USB CDC serial
//! (Sennheiser GSP 370) is matched so it is not silently re-claimed by another
//! driver, but it cannot be read over HID and reports no device.
//!
//! Nothing here panics on I/O: a device that does not answer makes
//! `read_device` return `None`, and a setting a model does not implement makes
//! `apply_setting` return `Err`.

mod audeze;
mod epos_jabra_poly;
mod lenovo;
mod misc;
mod razer_sony;

use std::collections::BTreeMap;
use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::HeadsetDriver;
use crate::drivers::{hid_drain, open_info};
use crate::models::{AncButtonModes, HeadsetControls, HeadsetDevice, HeadsetSettingRequest, LightColor};

use audeze::{
    audeze_battery, audeze_chatmix, audeze_controls, audeze_set_equalizer, audeze_set_inactive,
    audeze_set_noise_filter, audeze_set_sidetone, audeze_set_volume_limiter, audeze_write_key,
    AUDEZE_KEY_EQ_PRESET, AUDEZE_KEY_VOICE_PROMPT_LEVEL,
};
use epos_jabra_poly::{
    epos_battery, epos_controls, epos_set_noise_filter, epos_set_sidetone, jabra_battery,
    jabra_read_sidetone, jabra_set_sidetone, jabra_set_volume_limiter, Jabra, Poly,
};
use lenovo::{
    lenovo_battery, lenovo_presets, lenovo_set_eq_preset, lenovo_set_inactive_time,
    lenovo_set_mic_mute_led, lenovo_set_rotate_to_mute, lenovo_set_sidetone,
    lenovo_set_voice_prompts, lenovo_set_volume_limiter,
};
use misc::{
    fifine_command, fifine_controls, fifine_read_state, fifine_set_light_color, fifine_set_lights,
    mchose_battery, moondrop_battery_level, moondrop_controls, roccat_air_inactive,
    roccat_air_lights, roccat_usb_lights, Moondrop,
};
use razer_sony::{
    pulse3d_battery, razer_battery, sony_battery, sony_buds_battery, sony_chatmix, sony_controls,
    sony_set_anc, sony_set_anc_button_modes, sony_set_anc_startup_mode, sony_set_bt_when_powered_on,
    sony_set_mic_volume, Sony,
};

// ---------------------------------------------------------------------------
// Model table
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kind {
    RazerBlackSharkV2ProPs,
    SonyPulse3D,
    SonyInzone,
    SonyInzoneBuds,
    AudezeMaxwell,
    AudezeMaxwell2,
    SennheiserGsp370,
    EposH3ProHybrid,
    RoccatElo71Air,
    RoccatElo71Usb,
    JabraGnp,
    Mchose5888,
    MoondropGm01Pro,
    FifineHt6,
    PlantronicsPoly,
    LenovoWirelessVoip,
}

struct Model {
    kind: Kind,
    vid: u16,
    pids: &'static [u16],
    usage_page: u16,
    usage_id: u16,
    /// Expected HID interface, or -1 when any interface may carry the collection.
    interface: i32,
    vendor: &'static str,
    product: &'static str,
    caps: &'static [&'static str],
}

#[allow(clippy::too_many_arguments)] // one flat row per upstream model keeps the table readable
const fn model(
    kind: Kind,
    vid: u16,
    pids: &'static [u16],
    usage: (u16, u16),
    interface: i32,
    vendor: &'static str,
    product: &'static str,
    caps: &'static [&'static str],
) -> Model {
    Model {
        kind,
        vid,
        pids,
        usage_page: usage.0,
        usage_id: usage.1,
        interface,
        vendor,
        product,
        caps,
    }
}

#[rustfmt::skip]
const MODELS: &[Model] = &[
    model(Kind::RazerBlackSharkV2ProPs, 0x1532, &[0x1014], (0xff00, 0x0001), 3, "Razer", "BlackShark V2 Pro (PlayStation)", &["CAP_BATTERY_STATUS"]),
    model(Kind::SonyPulse3D, 0x054c, &[0x0d5e], (0xff01, 0x0020), 3, "Sony", "PULSE 3D", &["CAP_BATTERY_STATUS"]),
    model(Kind::SonyInzone, 0x054c, &[0x0ebf], (0xff04, 0x0002), 0, "Sony", "INZONE H5", &["CAP_BATTERY_STATUS", "CAP_CHATMIX_STATUS", "CAP_SIDETONE", "CAP_MICROPHONE_VOLUME"]),
    model(Kind::SonyInzone, 0x054c, &[0x0fa8], (0xff04, 0x0001), 5, "Sony", "INZONE H9 II", &["CAP_BATTERY_STATUS", "CAP_CHATMIX_STATUS", "CAP_SIDETONE", "CAP_INACTIVE_TIME", "CAP_VOICE_PROMPTS", "CAP_BT_WHEN_POWERED_ON", "CAP_ANC", "CAP_ANC_STARTUP_MODE", "CAP_ANC_BUTTON_MODES", "CAP_MICROPHONE_ATTACHMENT_STATUS", "CAP_MICROPHONE_MUTE_STATUS"]),
    model(Kind::SonyInzoneBuds, 0x054c, &[0x0ec2], (0, 0), 0, "Sony", "INZONE Buds", &["CAP_BATTERY_STATUS"]),
    model(Kind::AudezeMaxwell, 0x3329, &[0x4b19, 0x4b18, 0x4b1e], (0xff13, 0x0001), 0, "Audeze", "Maxwell", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_INACTIVE_TIME", "CAP_VOLUME_LIMITER", "CAP_EQUALIZER_PRESET", "CAP_EQUALIZER", "CAP_BATTERY_STATUS", "CAP_CHATMIX_STATUS", "CAP_VOICE_PROMPTS", "CAP_NOISE_FILTER", "CAP_MICROPHONE_MUTE_STATUS"]),
    model(Kind::AudezeMaxwell2, 0x3329, &[0x4b29, 0x4b28, 0x4ba9], (0xff13, 0x0001), 5, "Audeze", "Maxwell 2", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_INACTIVE_TIME", "CAP_EQUALIZER_PRESET", "CAP_BATTERY_STATUS", "CAP_CHATMIX_STATUS", "CAP_VOICE_PROMPTS", "CAP_NOISE_FILTER", "CAP_MICROPHONE_MUTE_STATUS"]),
    model(Kind::SennheiserGsp370, 0x1395, &[0x009a], (0, 0), 3, "Sennheiser", "GSP 370", &["CAP_SIDETONE", "CAP_BATTERY_STATUS"]),
    model(Kind::EposH3ProHybrid, 0x1395, &[0x0303, 0x0101], (0xffff, 0x0001), 3, "EPOS", "H3PRO Hybrid", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_BATTERY_STATUS", "CAP_NOISE_FILTER"]),
    model(Kind::RoccatElo71Air, 0x1e7d, &[0x3a37], (0, 0), 0, "ROCCAT", "Elo 7.1 Air", &["CAP_LIGHTS", "CAP_INACTIVE_TIME"]),
    model(Kind::RoccatElo71Usb, 0x1e7d, &[0x3a34], (0, 0), 0, "ROCCAT", "Elo 7.1 USB", &["CAP_LIGHTS"]),
    model(Kind::JabraGnp, 0x0b0e, &[0x24c7, 0x24c8, 0x24c9, 0x24ca], (0xff00, 0x0001), 3, "Jabra", "Link 380 (paired headset)", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_INACTIVE_TIME", "CAP_VOLUME_LIMITER"]),
    model(Kind::JabraGnp, 0x0b0e, &[0x2e50, 0x2e51, 0x2e56, 0x2e57], (0xff00, 0x0005), 3, "Jabra", "Link 390 (paired headset)", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_INACTIVE_TIME", "CAP_VOLUME_LIMITER"]),
    model(Kind::JabraGnp, 0x0b0e, &[0x2517, 0x2518, 0x2519], (0xff00, 0x0001), 3, "Jabra", "Evolve2 65 Flex (USB)", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_INACTIVE_TIME", "CAP_VOLUME_LIMITER"]),
    model(Kind::JabraGnp, 0x0b0e, &[0x2546, 0x2547, 0x2548], (0xff00, 0x0005), 3, "Jabra", "Evolve3 75 (USB)", &["CAP_SIDETONE", "CAP_SIDETONE_STATUS", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_INACTIVE_TIME", "CAP_VOLUME_LIMITER"]),
    model(Kind::Mchose5888, 0x3837, &[0x6045], (0xff90, 0x0001), 0, "MCHOSE", "X9 Wireless", &["CAP_BATTERY_STATUS"]),
    model(Kind::Mchose5888, 0x291d, &[0x385d], (0xff90, 0x0001), 0, "MCHOSE", "V9 Pro Wireless", &["CAP_BATTERY_STATUS"]),
    model(Kind::MoondropGm01Pro, 0x35d8, &[0x0133], (0x000c, 0x0001), 3, "Moondrop", "GM01 Pro", &["CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS"]),
    model(Kind::FifineHt6, 0x3142, &[0x00c3], (0xff90, 0x0001), 0, "FIFINE", "HT6 Wireless", &["CAP_BATTERY_STATUS", "CAP_INACTIVE_TIME", "CAP_LIGHTS", "CAP_LIGHT_COLOR"]),
    model(Kind::PlantronicsPoly, 0x047f, &[0x02ee], (0xffa2, 0x0003), 3, "Plantronics", "Voyager 8200 UC (BT600)", &["CAP_SIDETONE", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_VOLUME_LIMITER"]),
    model(Kind::PlantronicsPoly, 0x047f, &[0x02e6], (0xffa2, 0x0003), 3, "Poly", "Voyager Focus 2 (BT700)", &["CAP_SIDETONE", "CAP_BATTERY_STATUS", "CAP_LIGHTS", "CAP_VOICE_PROMPTS", "CAP_VOLUME_LIMITER"]),
    model(Kind::LenovoWirelessVoip, 0x17ef, &[0xa07d], (0xff07, 0x0222), 3, "Lenovo", "Wireless VoIP Headset", &["CAP_SIDETONE", "CAP_BATTERY_STATUS", "CAP_INACTIVE_TIME", "CAP_VOICE_PROMPTS", "CAP_ROTATE_TO_MUTE", "CAP_EQUALIZER_PRESET", "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS", "CAP_VOLUME_LIMITER"]),
];

/// Usage-page/usage and interface selector.
///
/// hidapi reports usages on Windows/macOS and often reports none on Linux, where
/// the whole HID interface is one node and the report ID disambiguates. The
/// upstream `get_hid_path` behaves the same way: usages first, interface second.
/// A model without usage hints (upstream detail 0/0) and interface 0 ("first
/// enumerated") place no constraint.
fn usage_matches(m: &Model, usage_page: u16, usage: u16, interface: i32) -> bool {
    if m.usage_page != 0 && usage_page != 0 {
        return usage_page == m.usage_page && usage == m.usage_id;
    }
    if m.interface > 0 && interface >= 0 {
        return interface == m.interface;
    }
    true
}

fn match_model(
    vid: u16,
    pid: u16,
    usage_page: u16,
    usage: u16,
    interface: i32,
) -> Option<(&'static Model, u16)> {
    MODELS
        .iter()
        .find(|m| {
            m.vid == vid && m.pids.contains(&pid) && usage_matches(m, usage_page, usage, interface)
        })
        .map(|m| (m, pid))
}

fn find(info: &DeviceInfo) -> Option<(&'static Model, u16)> {
    match_model(
        info.vendor_id(),
        info.product_id(),
        info.usage_page(),
        info.usage(),
        info.interface_number(),
    )
}

fn model_name(m: &Model) -> String {
    format!("{} {}", m.vendor, m.product)
}

// ---------------------------------------------------------------------------
// Shared types and helpers
// ---------------------------------------------------------------------------

struct BatteryReading {
    level: i32,
    status: &'static str,
    time_to_empty_min: Option<i32>,
}

impl BatteryReading {
    fn new(level: i32, charging: bool) -> Self {
        Self {
            level,
            status: if charging {
                "BATTERY_CHARGING"
            } else {
                "BATTERY_AVAILABLE"
            },
            time_to_empty_min: None,
        }
    }

    fn unavailable() -> Self {
        Self {
            level: -1,
            status: "BATTERY_UNAVAILABLE",
            time_to_empty_min: None,
        }
    }
}

#[derive(Default)]
struct Reading {
    battery: Option<BatteryReading>,
    chatmix: Option<i32>,
    chatmix_failed: bool,
    presets: BTreeMap<String, Vec<f64>>,
}

pub(super) fn write_ok(dev: &HidDevice, data: &[u8]) -> Result<(), String> {
    dev.write(data)
        .map(|_| ())
        .map_err(|e| format!("HID write failed: {e}"))
}

pub(super) fn read_some(dev: &HidDevice, len: usize, timeout_ms: i32) -> Result<Vec<u8>, String> {
    let mut buf = vec![0u8; len];
    let n = dev
        .read_timeout(&mut buf, timeout_ms)
        .map_err(|e| format!("HID read failed: {e}"))?;
    if n == 0 {
        return Err("HID read timeout".to_string());
    }
    buf.truncate(n);
    Ok(buf)
}

/// Read an input report through the control pipe (hid_get_input_report).
pub(super) fn read_input_report(dev: &HidDevice, buf: &mut [u8]) -> Result<usize, String> {
    dev.get_input_report(buf)
        .map_err(|e| format!("HID input report failed: {e}"))
}

pub(super) fn sleep_ms(ms: u64) {
    if ms > 0 {
        std::thread::sleep(Duration::from_millis(ms));
    }
}

pub(super) fn map_range(value: i64, in_min: i64, in_max: i64, out_min: i64, out_max: i64) -> i64 {
    if in_max == in_min {
        return out_min;
    }
    let clamped = value.clamp(in_min, in_max);
    out_min + (clamped - in_min) * (out_max - out_min) / (in_max - in_min)
}

/// `mapSidetoneToDiscrete<N>`: 0..=128 onto N device steps.
pub(super) fn map_sidetone_discrete(level: u8, levels: u8) -> u8 {
    if level == 0 || levels == 0 {
        return 0;
    }
    let step = 128u16 / levels as u16;
    for i in 1..levels as u16 {
        if (level as u16) < step * i {
            return (i - 1) as u8;
        }
    }
    levels - 1
}

fn cap_label(cap: &str) -> &'static str {
    match cap {
        "CAP_SIDETONE" => "sidetone",
        "CAP_BATTERY_STATUS" => "battery",
        "CAP_LIGHTS" => "lights",
        "CAP_INACTIVE_TIME" => "inactive time",
        "CAP_CHATMIX_STATUS" => "chatmix",
        "CAP_VOICE_PROMPTS" => "voice prompts",
        "CAP_ROTATE_TO_MUTE" => "rotate to mute",
        "CAP_EQUALIZER_PRESET" => "equalizer preset",
        "CAP_EQUALIZER" => "equalizer",
        "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS" => "microphone mute led brightness",
        "CAP_MICROPHONE_VOLUME" => "microphone volume",
        "CAP_VOLUME_LIMITER" => "volume limiter",
        "CAP_BT_WHEN_POWERED_ON" => "bluetooth when powered on",
        "CAP_NOISE_FILTER" => "microphone noise filter",
        "CAP_SIDETONE_STATUS" => "sidetone status",
        "CAP_ANC" => "anc",
        "CAP_ANC_STARTUP_MODE" => "anc startup mode",
        "CAP_ANC_BUTTON_MODES" => "anc button modes",
        "CAP_MICROPHONE_ATTACHMENT_STATUS" => "microphone attachment status",
        "CAP_MICROPHONE_MUTE_STATUS" => "microphone mute status",
        "CAP_LIGHT_COLOR" => "light color",
        _ => "unknown",
    }
}

fn build_device(m: &Model, pid: u16, info: &DeviceInfo, reading: Reading) -> HeadsetDevice {
    let vendor = device_string(info.manufacturer_string(), m.vendor);
    let product = device_string(info.product_string(), m.product);
    HeadsetDevice {
        id: format!("0x{:04x}:0x{:04x}", m.vid, pid),
        // Upstream marks a device "partial" when a readable feature fails.
        status: if reading.chatmix_failed {
            "partial"
        } else {
            "success"
        }
        .to_string(),
        device: model_name(m),
        vendor: vendor.to_string(),
        product: product.to_string(),
        id_vendor: format!("0x{:04x}", m.vid),
        id_product: format!("0x{:04x}", pid),
        capabilities: m.caps.iter().map(|c| c.to_string()).collect(),
        capabilities_str: m.caps.iter().map(|c| cap_label(c).to_string()).collect(),
        battery_status: reading.battery.as_ref().map(|b| b.status.to_string()),
        battery_level: reading.battery.as_ref().map(|b| b.level),
        time_to_empty_min: reading.battery.as_ref().and_then(|b| b.time_to_empty_min),
        chatmix: reading.chatmix,
        equalizer_presets: reading.presets,
    }
}

/// HID string from the device, or the model's own name when it is empty.
fn device_string<'a>(value: Option<&'a str>, fallback: &'a str) -> &'a str {
    match value {
        Some(text) if !text.trim().is_empty() => text,
        _ => fallback,
    }
}

// ---------------------------------------------------------------------------
// Dispatch
// ---------------------------------------------------------------------------

fn read_reading(dev: &HidDevice, model: &Model, pid: u16) -> Result<Reading, String> {
    let mut reading = Reading::default();
    match model.kind {
        Kind::RazerBlackSharkV2ProPs => reading.battery = Some(razer_battery(dev)?),
        Kind::SonyPulse3D => {
            reading.battery = pulse3d_battery(dev)
                .ok_or_else(|| "No status report from the PULSE 3D yet".to_string())?
        }
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            reading.battery = Some(sony_battery(&mut sony, dev)?);
            match sony_chatmix(&mut sony, dev) {
                Ok(level) => reading.chatmix = Some(level),
                Err(_) => reading.chatmix_failed = true,
            }
        }
        Kind::SonyInzoneBuds => reading.battery = Some(sony_buds_battery(dev)?),
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => {
            reading.battery = Some(audeze_battery(dev)?);
            match audeze_chatmix(dev) {
                Ok(level) => reading.chatmix = Some(level),
                Err(_) => reading.chatmix_failed = true,
            }
        }
        Kind::SennheiserGsp370 => {
            return Err("GSP 370 is controlled over its USB CDC serial interface, which this HID-only build cannot open".to_string())
        }
        Kind::EposH3ProHybrid => reading.battery = Some(epos_battery(dev, pid)?),
        Kind::RoccatElo71Air | Kind::RoccatElo71Usb => {}
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            reading.battery = Some(jabra_battery(&mut jabra, dev)?);
        }
        Kind::Mchose5888 => reading.battery = Some(mchose_battery(dev)?),
        Kind::FifineHt6 => {
            let (state, level, status) = fifine_read_state(dev)?;
            if state == 0x0A {
                return Err("FIFINE HT6: headset is powered off or out of range".to_string());
            }
            if status == 0x1A {
                return Err("FIFINE HT6: wireless link to the headset was lost".to_string());
            }
            reading.battery = Some(BatteryReading::new(i32::from(level), status == 0x03));
        }
        Kind::MoondropGm01Pro => {
            let mut moondrop = Moondrop::new();
            moondrop.verify_link(dev)?;
            let reply = moondrop.get(dev, 0x27, 6)?;
            let level = moondrop_battery_level(&reply).ok_or("Unexpected Moondrop battery reply")?;
            if level > 100 {
                return Err(format!("Invalid Moondrop battery level: {level}%"));
            }
            reading.battery = Some(BatteryReading::new(i32::from(level), false));
        }
        Kind::PlantronicsPoly => {
            let poly = Poly::new(pid);
            reading.battery = Some(poly.battery(dev)?);
        }
        Kind::LenovoWirelessVoip => {
            reading.battery = Some(lenovo_battery(dev)?);
            reading.presets = lenovo_presets();
        }
    }
    Ok(reading)
}

fn set_sidetone(dev: &HidDevice, model: &Model, pid: u16, level: u8) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            let device_level = map_range(i64::from(level), 0, 128, 0, 50) as u8;
            sony.set(dev, 0x23, &[device_level, 0xFF]).map(|_| ())
        }
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => audeze_set_sidetone(dev, level),
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            jabra_set_sidetone(&mut jabra, dev, level)
        }
        Kind::PlantronicsPoly => {
            Poly::new(pid).apply(dev, 0x04, 0x10, map_sidetone_discrete(level, 3))
        }
        Kind::EposH3ProHybrid => epos_set_sidetone(dev, pid, level),
        Kind::LenovoWirelessVoip => lenovo_set_sidetone(dev, level),
        _ => Err(format!("{} does not support sidetone", model_name(model))),
    }
}

fn set_inactive_time(dev: &HidDevice, model: &Model, pid: u16, minutes: u8) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            if !matches!(minutes, 0 | 5 | 15 | 30 | 60 | 180) {
                return Err(
                    "Sony INZONE auto power off supports 0, 5, 15, 30, 60 or 180 minutes"
                        .to_string(),
                );
            }
            let mut sony = Sony::default();
            sony.set(dev, 0x81, &[minutes, minutes]).map(|_| ())
        }
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => audeze_set_inactive(dev, minutes),
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            jabra.set(dev, 0x13, 0x90, &[(minutes + 2) / 5])
        }
        Kind::RoccatElo71Air => roccat_air_inactive(dev, minutes),
        Kind::FifineHt6 => {
            let clamped = minutes.min(90);
            let value = if clamped == 0 { 0xFF } else { clamped };
            fifine_command(dev, &[0x55, 0x23, 0x01, value])
        }
        Kind::LenovoWirelessVoip => lenovo_set_inactive_time(dev, minutes),
        _ => Err(format!(
            "{} does not support inactive time",
            model_name(model)
        )),
    }
}

fn set_lights(dev: &HidDevice, model: &Model, pid: u16, on: bool) -> Result<(), String> {
    match model.kind {
        Kind::RoccatElo71Air => roccat_air_lights(dev, on),
        Kind::RoccatElo71Usb => roccat_usb_lights(dev, on),
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            jabra.set(dev, 0x12, 0x08, &[u8::from(on), 0x00])
        }
        Kind::PlantronicsPoly => Poly::new(pid).apply(dev, 0x04, 0x09, u8::from(on)),
        Kind::FifineHt6 => fifine_set_lights(dev, on),
        Kind::MoondropGm01Pro => {
            let mut moondrop = Moondrop::new();
            moondrop.verify_link(dev)?;
            moondrop.set(dev, 0x28, &[u8::from(on)], 1)
        }
        _ => Err(format!("{} does not support lights", model_name(model))),
    }
}

fn set_voice_prompts(
    dev: &HidDevice,
    model: &Model,
    pid: u16,
    enabled: bool,
) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony.set(dev, 0x84, &[u8::from(enabled)]).map(|_| ())
        }
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => audeze_write_key(
            dev,
            AUDEZE_KEY_VOICE_PROMPT_LEVEL,
            if enabled { 0x07 } else { 0x00 },
        ),
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            jabra.set(dev, 0x13, 0x3A, &[if enabled { 0x01 } else { 0x00 }])
        }
        Kind::PlantronicsPoly => Poly::new(pid).apply(dev, 0x04, 0x11, u8::from(enabled)),
        Kind::MoondropGm01Pro => {
            let mut moondrop = Moondrop::new();
            moondrop.verify_link(dev)?;
            let current = moondrop.get(dev, 0x2B, 3)?;
            moondrop.set(dev, 0x2B, &[u8::from(enabled), current[5], current[6]], 3)
        }
        Kind::LenovoWirelessVoip => lenovo_set_voice_prompts(dev, enabled),
        _ => Err(format!(
            "{} does not support voice prompts",
            model_name(model)
        )),
    }
}

fn set_rotate_to_mute(dev: &HidDevice, model: &Model, enabled: bool) -> Result<(), String> {
    match model.kind {
        Kind::LenovoWirelessVoip => lenovo_set_rotate_to_mute(dev, enabled),
        _ => Err(format!(
            "{} does not support rotate to mute",
            model_name(model)
        )),
    }
}

fn set_equalizer_preset(dev: &HidDevice, model: &Model, preset: u8) -> Result<(), String> {
    match model.kind {
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => {
            if preset >= 10 {
                return Err("Device only supports presets 0-9".to_string());
            }
            audeze_write_key(dev, AUDEZE_KEY_EQ_PRESET, preset + 1)
        }
        Kind::LenovoWirelessVoip => lenovo_set_eq_preset(dev, preset),
        _ => Err(format!(
            "{} does not support equalizer presets",
            model_name(model)
        )),
    }
}

fn set_equalizer_curve(dev: &HidDevice, model: &Model, curve: &[f64]) -> Result<(), String> {
    match model.kind {
        Kind::AudezeMaxwell => audeze_set_equalizer(dev, curve),
        _ => Err(format!(
            "{} does not support a custom equalizer",
            model_name(model)
        )),
    }
}

fn set_mic_mute_led(dev: &HidDevice, model: &Model, brightness: u8) -> Result<(), String> {
    match model.kind {
        Kind::LenovoWirelessVoip => lenovo_set_mic_mute_led(dev, brightness),
        _ => Err(format!(
            "{} does not support microphone mute LED brightness",
            model_name(model)
        )),
    }
}

fn set_mic_volume(dev: &HidDevice, model: &Model, volume: u8) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony_set_mic_volume(&mut sony, dev, volume)
        }
        _ => Err(format!(
            "{} does not support microphone volume",
            model_name(model)
        )),
    }
}

fn set_volume_limiter(
    dev: &HidDevice,
    model: &Model,
    pid: u16,
    enabled: bool,
) -> Result<(), String> {
    match model.kind {
        Kind::AudezeMaxwell => audeze_set_volume_limiter(dev, enabled),
        Kind::JabraGnp => {
            let mut jabra = Jabra::new_for(pid);
            jabra_set_volume_limiter(&mut jabra, dev, enabled)
        }
        Kind::PlantronicsPoly => {
            Poly::new(pid).apply(dev, 0x0F, 0x0E, if enabled { 0x01 } else { 0x00 })
        }
        Kind::LenovoWirelessVoip => lenovo_set_volume_limiter(dev, enabled),
        _ => Err(format!(
            "{} does not support volume limiter",
            model_name(model)
        )),
    }
}

fn set_bt_when_powered_on(dev: &HidDevice, model: &Model, enabled: bool) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony_set_bt_when_powered_on(&mut sony, dev, enabled)
        }
        _ => Err(format!(
            "{} does not support Bluetooth when powered on",
            model_name(model)
        )),
    }
}

fn set_noise_filter(dev: &HidDevice, model: &Model, pid: u16, level: u8) -> Result<(), String> {
    match model.kind {
        Kind::AudezeMaxwell | Kind::AudezeMaxwell2 => audeze_set_noise_filter(dev, level),
        Kind::EposH3ProHybrid => epos_set_noise_filter(dev, pid, level),
        _ => Err(format!(
            "{} does not support noise filter",
            model_name(model)
        )),
    }
}

fn set_light_color(dev: &HidDevice, model: &Model, color: LightColor) -> Result<(), String> {
    match model.kind {
        Kind::FifineHt6 => fifine_set_light_color(dev, color),
        _ => Err(format!(
            "{} does not support light color",
            model_name(model)
        )),
    }
}

fn set_anc_mode(dev: &HidDevice, model: &Model, mode: u8) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony_set_anc(&mut sony, dev, mode)
        }
        _ => Err(format!("{} does not support ANC", model_name(model))),
    }
}

fn set_anc_startup_mode(dev: &HidDevice, model: &Model, mode: u8) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony_set_anc_startup_mode(&mut sony, dev, mode)
        }
        _ => Err(format!(
            "{} does not support ANC startup mode",
            model_name(model)
        )),
    }
}

fn set_anc_button_modes(
    dev: &HidDevice,
    model: &Model,
    modes: AncButtonModes,
) -> Result<(), String> {
    match model.kind {
        Kind::SonyInzone => {
            let mut sony = Sony::default();
            sony_set_anc_button_modes(&mut sony, dev, modes)
        }
        _ => Err(format!(
            "{} does not support ANC button modes",
            model_name(model)
        )),
    }
}

fn require_cap(model: &Model, cap: &str, label: &str) -> Result<(), String> {
    if model.caps.contains(&cap) {
        Ok(())
    } else {
        Err(format!("{} does not support {label}", model_name(model)))
    }
}

// ---------------------------------------------------------------------------
// Driver
// ---------------------------------------------------------------------------

pub struct OtherBrandsHeadsetDriver;

impl HeadsetDriver for OtherBrandsHeadsetDriver {
    fn id(&self) -> &'static str {
        "other_brands"
    }

    fn matches(&self, info: &DeviceInfo) -> bool {
        find(info).is_some()
    }

    fn read_device(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetDevice> {
        let (model, pid) = find(info)?;
        let dev = open_info(api, info).ok()?;
        if model.kind != Kind::SonyPulse3D {
            // Queued events and stale replies confuse the sequence matching below.
            hid_drain(&dev, 8);
        }
        let reading = read_reading(&dev, model, pid).ok()?;
        Some(build_device(model, pid, info, reading))
    }

    fn read_controls(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetControls> {
        let (model, pid) = find(info)?;
        let dev = open_info(api, info).ok()?;
        hid_drain(&dev, 8);
        match model.kind {
            Kind::SonyInzone => sony_controls(&dev, pid == 0x0fa8),
            Kind::AudezeMaxwell => Some(audeze_controls(&dev, true)),
            Kind::AudezeMaxwell2 => Some(audeze_controls(&dev, false)),
            Kind::EposH3ProHybrid => epos_controls(&dev, pid),
            Kind::JabraGnp => {
                let mut jabra = Jabra::new_for(pid);
                let sidetone = jabra_read_sidetone(&mut jabra, &dev).ok()?;
                Some(HeadsetControls {
                    readable_caps: vec!["CAP_SIDETONE".to_string()],
                    sidetone: Some(sidetone),
                    ..Default::default()
                })
            }
            Kind::FifineHt6 => fifine_controls(&dev),
            Kind::MoondropGm01Pro => moondrop_controls(&dev),
            _ => None,
        }
    }

    fn apply_setting(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        req: &HeadsetSettingRequest,
    ) -> Result<(), String> {
        let (model, pid) = find(info).ok_or("Device is not handled by the other-brands driver")?;
        if model.kind == Kind::SennheiserGsp370 {
            return Err("Sennheiser GSP 370 is controlled over its USB CDC serial interface, which this HID-only build cannot open".to_string());
        }

        if let Some(sidetone) = req.sidetone {
            require_cap(model, "CAP_SIDETONE", "sidetone")?;
            if sidetone > 128 {
                return Err("Sidetone must be between 0 and 128".to_string());
            }
        }
        if let Some(minutes) = req.inactive_time {
            require_cap(model, "CAP_INACTIVE_TIME", "inactive time")?;
            if minutes > 90
                && !matches!(
                    model.kind,
                    Kind::SonyInzone
                        | Kind::AudezeMaxwell
                        | Kind::AudezeMaxwell2
                        | Kind::LenovoWirelessVoip
                )
            {
                return Err("Inactive time must be between 0 and 90 minutes".to_string());
            }
        }
        if req.lights.is_some() {
            require_cap(model, "CAP_LIGHTS", "lights")?;
        }
        if req.light_color.is_some() {
            require_cap(model, "CAP_LIGHT_COLOR", "light color")?;
        }
        if req.voice_prompts.is_some() {
            require_cap(model, "CAP_VOICE_PROMPTS", "voice prompts")?;
        }
        if req.rotate_to_mute.is_some() {
            require_cap(model, "CAP_ROTATE_TO_MUTE", "rotate to mute")?;
        }
        if req.equalizer_preset.is_some() {
            require_cap(model, "CAP_EQUALIZER_PRESET", "equalizer preset")?;
        }
        if req.equalizer_curve.is_some() {
            require_cap(model, "CAP_EQUALIZER", "equalizer")?;
        }
        if req.parametric_equalizer.is_some() {
            require_cap(model, "CAP_PARAMETRIC_EQUALIZER", "parametric equalizer")?;
        }
        if req.microphone_mute_led_brightness.is_some() {
            require_cap(
                model,
                "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
                "microphone mute LED brightness",
            )?;
        }
        if let Some(vol) = req.microphone_volume {
            require_cap(model, "CAP_MICROPHONE_VOLUME", "microphone volume")?;
            if vol > 128 {
                return Err("Microphone volume must be between 0 and 128".to_string());
            }
        }
        if req.volume_limiter.is_some() {
            require_cap(model, "CAP_VOLUME_LIMITER", "volume limiter")?;
        }
        if req.bt_when_powered_on.is_some() {
            require_cap(model, "CAP_BT_WHEN_POWERED_ON", "Bluetooth when powered on")?;
        }
        if req.bt_call_volume.is_some() {
            require_cap(model, "CAP_BT_CALL_VOLUME", "Bluetooth call volume")?;
        }
        if req.noise_filter.is_some() {
            require_cap(model, "CAP_NOISE_FILTER", "noise filter")?;
        }
        if req.headset_volume.is_some() {
            require_cap(model, "CAP_HEADSET_VOLUME", "headset volume")?;
        }
        if req.notification_sound.is_some() {
            require_cap(model, "CAP_NOTIFICATION_SOUND", "notification sound")?;
        }
        if req.anc_mode.is_some() {
            require_cap(model, "CAP_ANC", "ANC")?;
        }
        if req.anc_startup_mode.is_some() {
            require_cap(model, "CAP_ANC_STARTUP_MODE", "ANC startup mode")?;
        }
        if req.anc_button_modes.is_some() {
            require_cap(model, "CAP_ANC_BUTTON_MODES", "ANC button modes")?;
        }

        let dev = open_info(api, info)?;
        hid_drain(&dev, 8);

        let mut applied = false;
        if let Some(sidetone) = req.sidetone {
            set_sidetone(&dev, model, pid, sidetone)?;
            applied = true;
        }
        if let Some(minutes) = req.inactive_time {
            set_inactive_time(&dev, model, pid, minutes)?;
            applied = true;
        }
        if let Some(on) = req.lights {
            set_lights(&dev, model, pid, on)?;
            applied = true;
        }
        if let Some(color) = req.light_color {
            set_light_color(&dev, model, color)?;
            applied = true;
        }
        if let Some(enabled) = req.voice_prompts {
            set_voice_prompts(&dev, model, pid, enabled)?;
            applied = true;
        }
        if let Some(enabled) = req.rotate_to_mute {
            set_rotate_to_mute(&dev, model, enabled)?;
            applied = true;
        }
        if let Some(preset) = req.equalizer_preset {
            set_equalizer_preset(&dev, model, preset)?;
            applied = true;
        }
        if let Some(curve) = &req.equalizer_curve {
            set_equalizer_curve(&dev, model, curve)?;
            applied = true;
        }
        if let Some(brightness) = req.microphone_mute_led_brightness {
            set_mic_mute_led(&dev, model, brightness)?;
            applied = true;
        }
        if let Some(volume) = req.microphone_volume {
            set_mic_volume(&dev, model, volume)?;
            applied = true;
        }
        if let Some(enabled) = req.volume_limiter {
            set_volume_limiter(&dev, model, pid, enabled)?;
            applied = true;
        }
        if let Some(enabled) = req.bt_when_powered_on {
            set_bt_when_powered_on(&dev, model, enabled)?;
            applied = true;
        }
        if let Some(level) = req.noise_filter {
            set_noise_filter(&dev, model, pid, level)?;
            applied = true;
        }
        if let Some(mode) = req.anc_mode {
            set_anc_mode(&dev, model, mode)?;
            applied = true;
        }
        if let Some(mode) = req.anc_startup_mode {
            set_anc_startup_mode(&dev, model, mode)?;
            applied = true;
        }
        if let Some(modes) = req.anc_button_modes {
            set_anc_button_modes(&dev, model, modes)?;
            applied = true;
        }
        if !applied {
            return Err("No supported setting in the request".to_string());
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_models_by_vid_pid_and_usage() {
        assert_eq!(
            match_model(0x1532, 0x1014, 0xff00, 1, 3).map(|(m, _)| m.product),
            Some("BlackShark V2 Pro (PlayStation)")
        );
        assert_eq!(
            match_model(0x054c, 0x0fa8, 0xff04, 1, 5).map(|(m, _)| m.product),
            Some("INZONE H9 II")
        );
        assert_eq!(
            match_model(0x054c, 0x0ebf, 0xff04, 2, 0).map(|(m, _)| m.product),
            Some("INZONE H5")
        );
        assert_eq!(
            match_model(0x3329, 0x4b1e, 0xff13, 1, 0).map(|(m, _)| m.product),
            Some("Maxwell")
        );
        assert_eq!(
            match_model(0x0b0e, 0x2e57, 0xff00, 5, 3).map(|(m, _)| m.product),
            Some("Link 390 (paired headset)")
        );
        assert_eq!(
            match_model(0x291d, 0x385d, 0xff90, 1, 0).map(|(m, _)| m.product),
            Some("V9 Pro Wireless")
        );
        assert_eq!(
            match_model(0x0b0e, 0x2548, 0xff00, 5, 3).map(|(m, _)| m.product),
            Some("Evolve3 75 (USB)")
        );
        assert_eq!(
            match_model(0x17ef, 0xa07d, 0xff07, 0x0222, 3).map(|(m, _)| m.product),
            Some("Wireless VoIP Headset")
        );
    }

    #[test]
    fn rejects_wrong_usage_page_pid_and_interface() {
        assert!(match_model(0x1532, 0x1014, 0xff01, 1, 3).is_none());
        assert!(match_model(0x1532, 0x1015, 0xff00, 1, 3).is_none());
        assert!(match_model(0x054c, 0x0fa8, 0, 0, 3).is_none());
    }

    #[test]
    fn accepts_linux_devices_without_usages_via_interface() {
        // Interface 0 means "first enumerated" upstream, so it places no constraint.
        assert!(match_model(0x1e7d, 0x3a37, 0, 0, 2).is_some());
        assert!(match_model(0x054c, 0x0ec2, 0, 0, 0).is_some());
        // A device with a real interface hint still filters.
        assert!(match_model(0x054c, 0x0fa8, 0, 0, 5).is_some());
        assert!(match_model(0x054c, 0x0fa8, 0, 0, 3).is_none());
        assert!(match_model(0x1395, 0x009a, 0xff00, 1, 3).is_some());
        assert!(match_model(0x1395, 0x009a, 0xff00, 1, 2).is_none());
    }

    #[test]
    fn capability_lists_match_the_model_table() {
        let (model, _) = match_model(0x047f, 0x02e6, 0xffa2, 3, 3).expect("BT700");
        assert!(model.caps.contains(&"CAP_SIDETONE"));
        assert_eq!(cap_label("CAP_VOICE_PROMPTS"), "voice prompts");
        assert_eq!(cap_label("CAP_MICROPHONE_MUTE_LED_BRIGHTNESS"), "microphone mute led brightness");
        assert_eq!(cap_label("CAP_NOT_REAL"), "unknown");

        let (epos, _) = match_model(0x1395, 0x0303, 0xffff, 1, 3).expect("EPOS");
        assert!(epos.caps.contains(&"CAP_SIDETONE_STATUS"));
    }
}
