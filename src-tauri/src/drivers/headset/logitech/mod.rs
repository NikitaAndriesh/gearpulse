//! Native Rust port of HeadsetControl's Logitech headset drivers.
//!
//! Packet layouts, byte offsets, scaling factors and validation rules follow the
//! upstream C++ headers in `lib/devices/logitech*.hpp` 1:1:
//! HID++ (`protocols/hidpp_protocol.hpp`), Logitech Centurion
//! (`protocols/logitech_centurion_protocol.hpp`) and the ASTRO vendor reports.

mod centurion;
mod hidpp;
mod models_table;

use hidapi::{DeviceInfo, HidApi};

use super::HeadsetDriver;
use crate::models::{BatteryDevice, HeadsetDevice, HeadsetSettingRequest};

use models_table::{interface_matches, model_for, Cap};

pub(super) const DEVICE_TIMEOUT_MS: i32 = 5000;

pub(super) const BATTERY_UNAVAILABLE: &str = "BATTERY_UNAVAILABLE";
pub(super) const BATTERY_CHARGING: &str = "BATTERY_CHARGING";
pub(super) const BATTERY_AVAILABLE: &str = "BATTERY_AVAILABLE";

pub(super) const OFFLINE: &str = "Headset is powered off or not connected";
pub(super) const ERR_UNSUPPORTED: &str = "centurion feature not supported";

/// `HeadsetControl` reports mapped ranges with truncating integer arithmetic.
pub(super) fn map(value: i64, in_min: i64, in_max: i64, out_min: i64, out_max: i64) -> i64 {
    if in_max == in_min {
        return out_min;
    }
    let clamped = value.clamp(in_min, in_max);
    out_min + (clamped - in_min) * (out_max - out_min) / (in_max - in_min)
}

/// Map a normalized 0..=128 level into a device range.
pub(super) fn map_level(level: u8, out_min: u8, out_max: u8) -> u8 {
    map(level as i64, 0, 128, out_min as i64, out_max as i64) as u8
}

/// Port of `headsetcontrol::spline_battery_level` (utility.cpp).
pub(super) fn spline_battery_level(percentages: &[i32], voltages: &[i32], voltage: u16) -> i32 {
    let size = percentages.len().min(voltages.len());
    if size == 0 {
        return 0;
    }
    let measured = i32::from(voltage);
    let mut percent = 0;
    for i in 0..size {
        if measured >= voltages[i] {
            percent = percentages[i];
            break;
        }
        if i + 1 < size && measured >= voltages[i + 1] {
            let voltage_diff = voltages[i] - voltages[i + 1];
            if voltage_diff == 0 {
                percent = percentages[i + 1];
            } else {
                let fraction = (measured - voltages[i + 1]) as f32 / voltage_diff as f32;
                percent = percentages[i + 1]
                    + (fraction * (percentages[i] - percentages[i + 1]) as f32) as i32;
            }
            break;
        }
    }
    percent
}

pub(super) struct BatteryReading {
    pub(super) status: &'static str,
    pub(super) level: i32,
    pub(super) time_to_empty_min: Option<i32>,
}

// Driver --------------------------------------------------------------------

pub struct LogitechHeadsetDriver;

fn centurion_reading(product: u16, batteries: &[BatteryDevice]) -> Option<BatteryReading> {
    let key = format!("logi-centurion:{product:04X}");
    let row = batteries.iter().find(|row| {
        row.key == key && row.connected && !row.asleep && (0..=100).contains(&row.percent)
    })?;
    Some(BatteryReading {
        status: if row.charging { BATTERY_CHARGING } else { BATTERY_AVAILABLE },
        level: row.percent,
        time_to_empty_min: None,
    })
}

impl HeadsetDriver for LogitechHeadsetDriver {
    fn id(&self) -> &'static str {
        "logitech"
    }

    fn matches(&self, info: &DeviceInfo) -> bool {
        model_for(info.vendor_id(), info.product_id()).is_some_and(|model| {
            interface_matches(
                model,
                info.usage_page(),
                info.usage(),
                info.interface_number(),
            )
        })
    }

    fn read_device(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetDevice> {
        self.read_with_batteries(api, info, &[])
    }

    fn read_with_batteries(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        batteries: &[BatteryDevice],
    ) -> Option<HeadsetDevice> {
        let model = model_for(info.vendor_id(), info.product_id())?;

        let mut device = HeadsetDevice {
            id: format!("0x{:04x}:0x{:04x}", info.vendor_id(), info.product_id()),
            status: "success".to_string(),
            device: model.name().to_string(),
            vendor: info
                .manufacturer_string()
                .filter(|name| !name.is_empty())
                .unwrap_or(model.default_vendor_name())
                .to_string(),
            product: info
                .product_string()
                .filter(|name| !name.is_empty())
                .unwrap_or(model.name())
                .to_string(),
            id_vendor: format!("0x{:04x}", info.vendor_id()),
            id_product: format!("0x{:04x}", info.product_id()),
            capabilities: model
                .caps()
                .iter()
                .map(|cap| cap.enum_name().to_string())
                .collect(),
            capabilities_str: model
                .caps()
                .iter()
                .map(|cap| cap.str_name().to_string())
                .collect(),
            battery_status: None,
            battery_level: None,
            time_to_empty_min: None,
            chatmix: None,
            equalizer_presets: model.preset_map(),
        };

        if model.supports(Cap::Battery) {
            // A second Centurion battery request can time out even though the
            // receiver has just answered. Controls still require live readback.
            let current = if model == models_table::Model::GProX2 {
                centurion_reading(info.product_id(), batteries)
            } else {
                None
            };
            let battery = model.read_battery(api, info, current).ok()?;
            device.battery_status = Some(battery.status.to_string());
            device.battery_level = (battery.level >= 0).then_some(battery.level);
            device.time_to_empty_min = battery.time_to_empty_min;
        } else {
            // The interface has to answer for the device to be considered present.
            model.open(api, info, Cap::Sidetone).ok()?;
        }

        if model.supports(Cap::Chatmix) {
            if let Ok(level) = model.read_chatmix(api, info) {
                device.chatmix = Some(level);
            }
        }

        Some(device)
    }

    fn read_controls(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
    ) -> Option<crate::models::HeadsetControls> {
        let model = model_for(info.vendor_id(), info.product_id())?;
        model.read_controls(api, info)
    }

    fn apply_setting(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        req: &HeadsetSettingRequest,
    ) -> Result<(), String> {
        let model = model_for(info.vendor_id(), info.product_id())
            .ok_or_else(|| "Unsupported Logitech headset".to_string())?;

        if req.sidetone.is_some_and(|level| level > 128) {
            return Err("Sidetone must be between 0 and 128".to_string());
        }
        if req.inactive_time.is_some_and(|minutes| minutes > 90) {
            return Err("Inactive time must be between 0 and 90 minutes".to_string());
        }
        if req.light_color.is_some() {
            return Err("Light color is not supported by this headset".to_string());
        }
        if req.volume_limiter.is_some() {
            return Err("Volume limiter is not supported by this headset".to_string());
        }
        if req.bt_when_powered_on.is_some() {
            return Err("Bluetooth power-on setting is not supported by this headset".to_string());
        }
        if req.bt_call_volume.is_some() {
            return Err("Bluetooth call volume is not supported by this headset".to_string());
        }
        if req.notification_sound.is_some() {
            return Err("Notification sounds are not supported by this headset".to_string());
        }
        if req.anc_mode.is_some() || req.anc_startup_mode.is_some() || req.anc_button_modes.is_some() {
            return Err("ANC settings are not supported by this headset".to_string());
        }
        if req.rotate_to_mute.is_some() && !model.supports(Cap::RotateToMute) {
            return Err("Rotate to mute is not supported by this headset".to_string());
        }
        if req.parametric_equalizer.is_some() && !model.supports(Cap::ParametricEq) {
            return Err("Parametric equalizer is not supported by this headset".to_string());
        }
        if req.microphone_mute_led_brightness.is_some() && !model.supports(Cap::MicMuteLed) {
            return Err("Microphone mute LED brightness is not supported by this headset".to_string());
        }
        if req.microphone_volume.is_some() && !model.supports(Cap::MicVolume) {
            return Err("Microphone volume is not supported by this headset".to_string());
        }
        if req.noise_filter.is_some() && !model.supports(Cap::NoiseFilter) {
            return Err("Noise filter is not supported by this headset".to_string());
        }
        if req.headset_volume.is_some() && !model.supports(Cap::HeadsetVolume) {
            return Err("Headset volume is not supported by this headset".to_string());
        }

        if let Some(level) = req.sidetone {
            model.set_sidetone(api, info, level)?;
        }
        if let Some(minutes) = req.inactive_time {
            model.set_inactive(api, info, minutes)?;
        }
        if let Some(on) = req.lights {
            model.set_lights(api, info, on)?;
        }
        if let Some(enabled) = req.voice_prompts {
            model.set_voice_prompts(api, info, enabled)?;
        }
        if let Some(enabled) = req.rotate_to_mute {
            model.set_rotate_to_mute(api, info, enabled)?;
        }
        if let Some(preset) = req.equalizer_preset {
            model.set_equalizer_preset(api, info, preset)?;
        }
        if let Some(curve) = &req.equalizer_curve {
            if curve.is_empty() || curve.iter().any(|value| !value.is_finite()) {
                return Err("An equalizer curve must contain finite band values".to_string());
            }
            model.write_curve(api, info, curve)?;
        }
        if let Some(bands) = &req.parametric_equalizer {
            model.set_parametric_eq(api, info, bands)?;
        }
        if let Some(brightness) = req.microphone_mute_led_brightness {
            model.set_mic_mute_led(api, info, brightness)?;
        }
        if let Some(volume) = req.microphone_volume {
            model.set_mic_volume(api, info, volume)?;
        }
        if let Some(level) = req.noise_filter {
            model.set_noise_filter(api, info, level)?;
        }
        if let Some(volume) = req.headset_volume {
            model.set_headset_volume(api, info, volume)?;
        }

        Ok(())
    }
}


#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_valid_live_receiver_reading_can_replace_a_headset_battery_query() {
        let mut row = BatteryDevice {
            key: "logi-centurion:0AF7".into(),
            connected: true,
            asleep: false,
            percent: 44,
            charging: false,
            name: String::new(),
            via: String::new(),
            kind: "headset".into(),
            level: String::new(),
            detail: String::new(),
            millivolts: 0,
            grace_sec: 0,
        };
        let read = |item: &BatteryDevice| centurion_reading(0x0af7, std::slice::from_ref(item));
        assert_eq!(read(&row).unwrap().level, 44);
        row.charging = true;
        assert_eq!(read(&row).unwrap().status, BATTERY_CHARGING);
        row.connected = false;
        assert!(read(&row).is_none());
        row.connected = true;
        row.percent = -1;
        assert!(read(&row).is_none());
        row.percent = 44;
        row.key = "logi-centurion:1234".into();
        assert!(read(&row).is_none());
    }
}
