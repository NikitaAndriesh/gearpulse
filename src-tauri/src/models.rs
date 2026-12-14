use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryDevice {
    pub key: String,
    pub name: String,
    pub via: String,
    pub kind: String,
    pub percent: i32,
    pub level: String,
    pub detail: String,
    pub charging: bool,
    pub asleep: bool,
    pub connected: bool,
    pub millivolts: i32,
    pub grace_sec: i32,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HeadsetDevice {
    pub id: String,
    pub status: String,
    pub device: String,
    pub vendor: String,
    pub product: String,
    pub id_vendor: String,
    pub id_product: String,
    pub capabilities: Vec<String>,
    pub capabilities_str: Vec<String>,
    pub battery_status: Option<String>,
    pub battery_level: Option<i32>,
    pub time_to_empty_min: Option<i32>,
    pub chatmix: Option<i32>,
    pub equalizer_presets: BTreeMap<String, Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ParametricEqBand {
    pub frequency: f64,
    pub gain: f64,
    pub q_factor: f64,
    /// "peaking" | "lowShelf" | "highShelf" | "lowPass" | "highPass" | "notch"
    pub filter_type: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LightColor {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AncButtonModes {
    pub off: bool,
    pub anc: bool,
    pub ambient: bool,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HeadsetSettingRequest {
    pub device_id: Option<String>,
    pub sidetone: Option<u8>,
    pub inactive_time: Option<u8>,
    pub lights: Option<bool>,
    pub light_color: Option<LightColor>,
    pub voice_prompts: Option<bool>,
    pub rotate_to_mute: Option<bool>,
    pub equalizer_preset: Option<u8>,
    pub equalizer_curve: Option<Vec<f64>>,
    pub parametric_equalizer: Option<Vec<ParametricEqBand>>,
    pub microphone_mute_led_brightness: Option<u8>,
    pub microphone_volume: Option<u8>,
    pub volume_limiter: Option<bool>,
    pub bt_when_powered_on: Option<bool>,
    pub bt_call_volume: Option<u8>,
    pub noise_filter: Option<u8>,
    pub headset_volume: Option<u8>,
    pub notification_sound: Option<u8>,
    pub anc_mode: Option<u8>,
    pub anc_startup_mode: Option<u8>,
    pub anc_button_modes: Option<AncButtonModes>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryHistoryPoint {
    pub timestamp_ms: i64,
    pub percent: i32,
    pub charging: bool,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HubSettings {
    pub poll_interval_sec: u64,
    pub low_battery_threshold: i32,
    pub notifications_enabled: bool,
    pub minimize_to_tray: bool,
    pub horizontal_wheel_volume: bool,
    pub reverse_wheel_volume: bool,
}

impl Default for HubSettings {
    fn default() -> Self {
        Self {
            poll_interval_sec: 30,
            low_battery_threshold: 20,
            notifications_enabled: true,
            minimize_to_tray: true,
            horizontal_wheel_volume: false,
            reverse_wheel_volume: false,
        }
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct HeadsetControls {
    /// Capabilities whose current state can be read back live from the device.
    pub readable_caps: Vec<String>,
    pub inactive_time: Option<u8>,
    pub sidetone: Option<u8>,
    pub lights: Option<bool>,
    pub light_color: Option<LightColor>,
    pub voice_prompts: Option<bool>,
    pub equalizer_preset: Option<u8>,
    pub frequencies: Vec<u16>,
    pub gains: Vec<i8>,
    pub microphone_volume: Option<u8>,
    pub volume_limiter: Option<bool>,
    pub noise_filter: Option<u8>,
    pub headset_volume: Option<u8>,
    pub anc_mode: Option<u8>,
    pub mic_muted: Option<bool>,
    pub mic_attached: Option<bool>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HubSnapshot {
    pub updated_at_ms: i64,
    /// Keep the physical model available when the display name is an alias.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub device_models: BTreeMap<String, String>,
    pub battery_devices: Vec<BatteryDevice>,
    pub headsets: Vec<HeadsetDevice>,
    #[serde(default)]
    pub headset_controls: BTreeMap<String, HeadsetControls>,
    pub battery_hub_available: bool,
    pub headsetcontrol_available: bool,
    pub errors: Vec<String>,
}
