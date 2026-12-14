//! Native SteelSeries headset drivers.
//!
//! A faithful Rust port of HeadsetControl's SteelSeries device headers
//! (`lib/devices/steelseries_*.hpp` and the shared bases in
//! `lib/devices/protocols/steelseries_protocol.hpp`). Every model keeps the
//! upstream vendor/product IDs, HID collection filters (usage page/usage and
//! interface number), packet layout and value mapping, so the wires look the
//! same as the C++ implementation:
//!
//! * legacy devices use 31-byte output reports and report ID 0x06 (or 0x00,
//!   0x04, 0x40, 0x41, 0x90 for the older families),
//! * Nova devices use 64-byte output reports with report ID 0x00/0x06,
//! * the Arctis Nova 3 answers on feature reports, everything else on output
//!   reports,
//! * setters are followed by the family's save command (some flash the
//!   value, several Nova setters deliberately do not, exactly as upstream).

mod arctis;
mod models_table;
mod nova;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::HeadsetDriver;
use crate::drivers::open_info;
use crate::models::{HeadsetControls, HeadsetDevice, HeadsetSettingRequest};

use models_table::{
    capability_lists, device_string, equalizer_presets, fallback_product_name, find_model,
    read_battery, read_chatmix, EqualizerSpec, Family, Model, CAP_BATTERY_STATUS,
    CAP_BT_CALL_VOLUME, CAP_BT_WHEN_POWERED_ON, CAP_CHATMIX_STATUS, CAP_EQUALIZER,
    CAP_EQUALIZER_PRESET, CAP_INACTIVE_TIME, CAP_LIGHTS, CAP_MICROPHONE_MUTE_LED_BRIGHTNESS,
    CAP_MICROPHONE_VOLUME, CAP_PARAMETRIC_EQUALIZER, CAP_SIDETONE, CAP_VOLUME_LIMITER,
    EQUALIZER_PRESETS_COUNT,
};

pub(super) const VENDOR_STEELSERIES: u16 = 0x1038;
pub(super) const LEGACY_PACKET_SIZE: usize = 31;
pub(super) const NOVA_PACKET_SIZE: usize = 64;
pub(super) const STATUS_BUFFER_SIZE: usize = 128;
/// HeadsetControl's default `hsc_device_timeout`.
pub(super) const DEVICE_TIMEOUT_MS: i32 = 5_000;

pub(super) const BATTERY_AVAILABLE: &str = "BATTERY_AVAILABLE";
pub(super) const BATTERY_CHARGING: &str = "BATTERY_CHARGING";

// --- driver ------------------------------------------------------------------

/// SteelSeries headsets, both the legacy and the Nova protocols.
pub struct SteelSeriesHeadsetDriver;

impl HeadsetDriver for SteelSeriesHeadsetDriver {
    fn id(&self) -> &'static str {
        "steelseries"
    }

    fn matches(&self, info: &DeviceInfo) -> bool {
        find_model(info).is_some()
    }

    fn read_device(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetDevice> {
        let model = find_model(info)?;
        let device = open_info(api, info).ok()?;

        // A silent interface means this is not the vendor collection (or the
        // dongle is gone): skip the device instead of reporting a fake one.
        let has_battery = model.caps & CAP_BATTERY_STATUS != 0;
        let battery = if has_battery {
            read_battery(&device, model).ok()?
        } else {
            None
        };

        let has_chatmix = model.caps & CAP_CHATMIX_STATUS != 0;
        let mut chatmix_failed = false;
        let chatmix = if has_chatmix {
            match read_chatmix(&device, model) {
                Ok(level) => level,
                Err(_) => {
                    chatmix_failed = true;
                    None
                }
            }
        } else {
            None
        };

        // Upstream marks the whole device "partial" when a readable feature
        // fails, e.g. the dongle answers but the headset is switched off.
        let status = if (has_battery && battery.is_none()) || chatmix_failed {
            "partial"
        } else {
            "success"
        };

        let (capabilities, capabilities_str) = capability_lists(model.caps);
        let product = device_string(info.product_string(), fallback_product_name(model));
        let vendor = device_string(info.manufacturer_string(), "SteelSeries");

        Some(HeadsetDevice {
            id: format!("0x{:04x}:0x{:04x}", VENDOR_STEELSERIES, model.pid),
            status: status.to_string(),
            device: model.name.to_string(),
            vendor: vendor.to_string(),
            product: product.to_string(),
            id_vendor: format!("0x{:04x}", VENDOR_STEELSERIES),
            id_product: format!("0x{:04x}", model.pid),
            capabilities,
            capabilities_str,
            battery_status: battery.map(|reading| reading.status.to_string()),
            battery_level: battery.map(|reading| reading.level),
            time_to_empty_min: battery.and_then(|reading| reading.time_to_empty_min),
            chatmix,
            equalizer_presets: model.equalizer.map(equalizer_presets).unwrap_or_default(),
        })
    }

    fn read_controls(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetControls> {
        let model = find_model(info)?;
        let device = open_info(api, info).ok()?;
        nova::read_controls(&device, model)
    }

    fn apply_setting(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        req: &HeadsetSettingRequest,
    ) -> Result<(), String> {
        let model = find_model(info).ok_or_else(|| {
            format!(
                "0x{:04x}:0x{:04x} is not a supported SteelSeries headset",
                info.vendor_id(),
                info.product_id()
            )
        })?;

        // Validate everything before the first write so a rejected request
        // never leaves half of the settings applied.
        validate_request(model, req)?;

        let device = open_info(api, info)?;

        if let Some(level) = req.sidetone {
            set_sidetone(&device, model, level)?;
        }
        if let Some(minutes) = req.inactive_time {
            set_inactive_time(&device, model, minutes)?;
        }
        if let Some(on) = req.lights {
            set_lights(&device, model, on)?;
        }
        if let Some(preset) = req.equalizer_preset {
            set_equalizer_preset(&device, model, preset)?;
        }
        if let Some(curve) = &req.equalizer_curve {
            set_equalizer(&device, model, curve)?;
        }
        if let Some(bands) = &req.parametric_equalizer {
            nova::set_parametric_equalizer(&device, model, bands)?;
        }
        if let Some(brightness) = req.microphone_mute_led_brightness {
            nova::set_mic_mute_led(&device, model, brightness)?;
        }
        if let Some(volume) = req.microphone_volume {
            nova::set_mic_volume(&device, model, volume)?;
        }
        if let Some(enabled) = req.volume_limiter {
            nova::set_volume_limiter(&device, model, enabled)?;
        }
        if let Some(enabled) = req.bt_when_powered_on {
            nova::set_bt_when_powered_on(&device, model, enabled)?;
        }
        if let Some(volume) = req.bt_call_volume {
            nova::set_bt_call_volume(&device, model, volume)?;
        }

        Ok(())
    }
}

// --- writing -----------------------------------------------------------------

fn validate_request(model: &Model, req: &HeadsetSettingRequest) -> Result<(), String> {
    if let Some(level) = req.sidetone {
        require_capability(model, CAP_SIDETONE, "sidetone")?;
        if level > 128 {
            return Err("Sidetone must be between 0 and 128".to_string());
        }
    }
    if let Some(minutes) = req.inactive_time {
        require_capability(model, CAP_INACTIVE_TIME, "inactive time")?;
        if minutes > 90 {
            return Err("Inactive time must be between 0 and 90 minutes".to_string());
        }
    }
    if req.lights.is_some() {
        require_capability(model, CAP_LIGHTS, "lights")?;
    }
    if req.voice_prompts.is_some() {
        return Err(format!("{} does not support voice prompts", model.name));
    }
    if req.rotate_to_mute.is_some() {
        return Err(format!("{} does not support rotate to mute", model.name));
    }
    if let Some(preset) = req.equalizer_preset {
        require_capability(model, CAP_EQUALIZER_PRESET, "equalizer preset")?;
        if preset >= EQUALIZER_PRESETS_COUNT {
            return Err("Device only supports presets 0-3".to_string());
        }
    }
    if let Some(curve) = &req.equalizer_curve {
        require_capability(model, CAP_EQUALIZER, "equalizer")?;
        let spec = model
            .equalizer
            .ok_or_else(|| format!("{} does not support equalizer", model.name))?;
        validate_curve(spec, curve)?;
    }
    if let Some(bands) = &req.parametric_equalizer {
        require_capability(model, CAP_PARAMETRIC_EQUALIZER, "parametric equalizer")?;
        nova::build_nova_parametric_eq_packet(model.family, bands)?;
    }
    if let Some(brightness) = req.microphone_mute_led_brightness {
        require_capability(
            model,
            CAP_MICROPHONE_MUTE_LED_BRIGHTNESS,
            "microphone mute LED brightness",
        )?;
        nova::mic_mute_led_command(model.family, brightness)?;
    }
    if let Some(volume) = req.microphone_volume {
        require_capability(model, CAP_MICROPHONE_VOLUME, "microphone volume")?;
        if volume > 128 {
            return Err("Microphone volume must be between 0 and 128".to_string());
        }
    }
    if req.volume_limiter.is_some() {
        require_capability(model, CAP_VOLUME_LIMITER, "volume limiter")?;
    }
    if req.bt_when_powered_on.is_some() {
        require_capability(model, CAP_BT_WHEN_POWERED_ON, "Bluetooth when powered on")?;
    }
    if let Some(volume) = req.bt_call_volume {
        require_capability(model, CAP_BT_CALL_VOLUME, "Bluetooth call volume")?;
        if volume > 2 {
            return Err("Bluetooth call volume mode must be 0, 1, or 2".to_string());
        }
    }
    if req.light_color.is_some() {
        return Err(format!("{} does not support light color", model.name));
    }
    if req.noise_filter.is_some() {
        return Err(format!("{} does not support noise filter", model.name));
    }
    if req.headset_volume.is_some() {
        return Err(format!("{} does not support headset volume", model.name));
    }
    if req.notification_sound.is_some() {
        return Err(format!("{} does not support notification sounds", model.name));
    }
    if req.anc_mode.is_some() || req.anc_startup_mode.is_some() || req.anc_button_modes.is_some() {
        return Err(format!("{} does not support ANC settings", model.name));
    }
    Ok(())
}

fn require_capability(model: &Model, cap: u32, feature: &str) -> Result<(), String> {
    if model.caps & cap == 0 {
        return Err(format!("{} does not support {feature}", model.name));
    }
    Ok(())
}

fn validate_curve(spec: EqualizerSpec, curve: &[f64]) -> Result<(), String> {
    let (bands, min, max) = spec.limits();
    if curve.len() != bands {
        return Err(format!(
            "Device requires exactly {bands} equalizer bands, got {}",
            curve.len()
        ));
    }
    if let Some(value) = curve
        .iter()
        .find(|value| !value.is_finite() || **value < min || **value > max)
    {
        return Err(format!(
            "Band values must be between {min} and {max} (got {value})"
        ));
    }
    Ok(())
}

fn write_cmd(device: &HidDevice, family: Family, command: &[u8]) -> Result<(), String> {
    let size = family.packet_size();
    // Command arrays are shorter than the report; upstream copies them into a
    // zero-filled packet of the full report size.
    let mut packet = [0u8; NOVA_PACKET_SIZE];
    let len = command.len().min(size);
    packet[..len].copy_from_slice(&command[..len]);
    let packet = &packet[..size];

    if family.uses_feature_reports() {
        device
            .send_feature_report(packet)
            .map(|_| ())
            .map_err(|error| format!("HID feature report failed: {error}"))
    } else {
        device
            .write(packet)
            .map(|_| ())
            .map_err(|error| format!("HID write failed: {error}"))
    }
}

// --- family dispatch --------------------------------------------------------

fn set_sidetone(device: &hidapi::HidDevice, model: &Model, level: u8) -> Result<(), String> {
    match model.family {
        Family::LegacyArctis1
        | Family::LegacyArctis7
        | Family::LegacyArctis9
        | Family::LegacyProWireless
        | Family::LegacyNovaPro
        | Family::Arctis7Plus => arctis::set_sidetone(device, model, level),
        _ => nova::set_sidetone(device, model, level),
    }
}

fn set_inactive_time(device: &hidapi::HidDevice, model: &Model, minutes: u8) -> Result<(), String> {
    match model.family {
        Family::LegacyArctis1
        | Family::LegacyArctis7
        | Family::LegacyArctis9
        | Family::LegacyProWireless
        | Family::LegacyNovaPro
        | Family::Arctis7Plus => arctis::set_inactive_time(device, model, minutes),
        _ => nova::set_inactive_time(device, model, minutes),
    }
}

fn set_lights(device: &hidapi::HidDevice, model: &Model, on: bool) -> Result<(), String> {
    match model.family {
        Family::LegacyArctis7 | Family::LegacyNovaPro => arctis::set_lights(device, model, on),
        _ => nova::set_lights(device, model, on),
    }
}

fn set_equalizer_preset(
    device: &hidapi::HidDevice,
    model: &Model,
    preset: u8,
) -> Result<(), String> {
    match model.family {
        Family::LegacyNovaPro | Family::Arctis7Plus => {
            arctis::set_equalizer_preset(device, model, preset)
        }
        _ => nova::set_equalizer_preset(device, model, preset),
    }
}

fn set_equalizer(device: &hidapi::HidDevice, model: &Model, curve: &[f64]) -> Result<(), String> {
    match model.family {
        Family::LegacyNovaPro | Family::Arctis7Plus => arctis::set_equalizer(device, model, curve),
        _ => nova::set_equalizer(device, model, curve),
    }
}

/// `headsetcontrol::map`: clamp the input, then scale with truncating integer
/// division, exactly like the C++ helper.
pub(super) fn map(value: i32, in_min: i32, in_max: i32, out_min: i32, out_max: i32) -> i32 {
    if in_max == in_min {
        return out_min;
    }
    let clamped = value.clamp(in_min, in_max);
    let normalized = i64::from(clamped - in_min);
    let out_range = i64::from(out_max - out_min);
    let in_range = i64::from(in_max - in_min);
    out_min + (normalized * out_range / in_range) as i32
}

pub(super) fn clamp_percent(level: i32) -> i32 {
    level.clamp(0, 100)
}

/// `mapSidetoneToDiscrete<N>`: equal buckets across the 0-128 range.
pub(super) fn sidetone_to_discrete<const N: u8>(level: u8) -> u8 {
    if level == 0 {
        return 0;
    }
    let step = 128 / N;
    let mut index = 1;
    while index < N {
        if level < step * index {
            return index - 1;
        }
        index += 1;
    }
    N - 1
}

/// 0-128 в†’ 0-3 for the Nova 3 and Arctis 7+ (thresholds 26/51/76 upstream).
pub(super) fn sidetone_quartile(level: u8) -> u8 {
    if level < 26 {
        0
    } else if level < 51 {
        1
    } else if level < 76 {
        2
    } else {
        3
    }
}

/// `less than zero` в†’ two's-complement gain byte for the Nova 3P.
pub(super) fn encode_gain(gain: f64) -> u8 {
    if gain < 0.0 {
        let raw = ((-gain) / 0.1) as i32;
        ((0xff - raw) + 1) as u8
    } else {
        (gain / 0.1) as u8
    }
}

/// Legacy Arctis 7 dial: game/chat bytes range 191-255, 255 is neutral.
pub(super) fn chatmix_legacy_arctis7(game: u8, chat: u8) -> i32 {
    let game = i32::from(game);
    let chat = i32::from(chat);
    if game == 0 && chat == 0 {
        64
    } else if game == 0 {
        64 - (255 - chat)
    } else {
        64 + (255 - game)
    }
}

/// Nova-style dial: two percentage bytes mapped onto a 0-128 level.
pub(super) fn chatmix_balanced(game_raw: u8, chat_raw: u8, raw_max: i32) -> i32 {
    let game = map(i32::from(game_raw), 0, raw_max, 0, 64);
    let chat = map(i32::from(chat_raw), 0, raw_max, 0, -64);
    64 - (chat + game)
}

// --- tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::models_table::EqualizerSpec;
    use super::*;

    fn model(pid: u16) -> &'static Model {
        models_table::MODELS
            .iter()
            .find(|model| model.pid == pid)
            .expect("pid is part of the SteelSeries table")
    }

    #[test]
    fn decodes_legacy_arctis7_chatmix() {
        assert_eq!(chatmix_legacy_arctis7(0, 0), 64);
        assert_eq!(chatmix_legacy_arctis7(255, 255), 64);
        // A game level away from 255 shifts the balance by 255 - game.
        assert_eq!(chatmix_legacy_arctis7(191, 255), 128);
        assert_eq!(chatmix_legacy_arctis7(200, 255), 119);
        // game == 0 with chat 191 means "chat at max" -> the lowest level.
        assert_eq!(chatmix_legacy_arctis7(0, 191), 0);
    }

    #[test]
    fn decodes_nova_and_arctis7plus_chatmix() {
        assert_eq!(chatmix_balanced(100, 100, 100), 64);
        assert_eq!(chatmix_balanced(100, 0, 100), 0);
        assert_eq!(chatmix_balanced(0, 100, 100), 128);
        assert_eq!(chatmix_balanced(50, 50, 100), 64);
    }

    #[test]
    fn decodes_arctis9_chatmix() {
        // Arctis 9 reports 0-19 at bytes 9 and 10.
        assert_eq!(chatmix_balanced(19, 19, 19), 64);
        assert_eq!(chatmix_balanced(19, 0, 19), 0);
        assert_eq!(chatmix_balanced(0, 19, 19), 128);
    }

    #[test]
    fn maps_sidetone_levels_like_upstream() {
        assert_eq!(sidetone_to_discrete::<4>(0), 0);
        assert_eq!(sidetone_to_discrete::<4>(31), 0);
        assert_eq!(sidetone_to_discrete::<4>(32), 1);
        assert_eq!(sidetone_to_discrete::<4>(64), 2);
        assert_eq!(sidetone_to_discrete::<4>(128), 3);
        assert_eq!(sidetone_to_discrete::<11>(128), 10);
        assert_eq!(sidetone_to_discrete::<11>(16), 1);

        // Legacy 0-18 mapping: 128 -> 18, 64 -> 9.
        assert_eq!(map(128, 0, 128, 0, 0x12), 18);
        assert_eq!(map(64, 0, 128, 0, 0x12), 9);
    }

    #[test]
    fn nova3p_encodes_negative_gain_as_twos_complement() {
        assert_eq!(encode_gain(0.0), 0);
        assert_eq!(encode_gain(12.0), 120);
        assert_eq!(encode_gain(-12.0), 136);
        assert_eq!(encode_gain(-0.1), 255);
    }

    #[test]
    fn validates_equalizer_requests_before_writing() {
        assert!(validate_curve(EqualizerSpec::Nova3, &[0.0; 10]).is_err());
        assert!(validate_curve(EqualizerSpec::Nova3, &[0.0; 6]).is_ok());
        assert!(validate_curve(EqualizerSpec::Nova5, &[10.5; 10]).is_err());
        assert!(validate_curve(EqualizerSpec::Nova5, &[f64::NAN; 10]).is_err());
        assert!(validate_curve(EqualizerSpec::Nova3P, &[-12.0; 10]).is_ok());
    }

    #[test]
    fn rejects_unsupported_or_out_of_range_settings() {
        let nova7 = model(0x2202);
        let voice_prompts = HeadsetSettingRequest {
            voice_prompts: Some(true),
            ..Default::default()
        };
        assert!(validate_request(nova7, &voice_prompts).is_err());

        let rotate_to_mute = HeadsetSettingRequest {
            rotate_to_mute: Some(true),
            ..Default::default()
        };
        assert!(validate_request(nova7, &rotate_to_mute).is_err());

        let loud_sidetone = HeadsetSettingRequest {
            sidetone: Some(200),
            ..Default::default()
        };
        assert!(validate_request(nova7, &loud_sidetone).is_err());

        let bad_preset = HeadsetSettingRequest {
            equalizer_preset: Some(4),
            ..Default::default()
        };
        assert!(validate_request(nova7, &bad_preset).is_err());

        // The Nova 3 has no battery, inactive time or lights.
        let nova3 = model(0x12ec);
        let lights = HeadsetSettingRequest {
            lights: Some(true),
            ..Default::default()
        };
        assert!(validate_request(nova3, &lights).is_err());

        let curve = HeadsetSettingRequest {
            equalizer_preset: Some(1),
            equalizer_curve: Some(vec![0.0; 6]),
            ..Default::default()
        };
        assert!(validate_request(nova3, &curve).is_ok());
    }
}
