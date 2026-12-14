//! Profile model and JSON persistence for optional system-level gamepad remapping.
//!
//! Always defaults to `enabled = false` and `start_on_launch = false` so no
//! virtual controller or HidHide cloaking ever activates without explicit user opt-in.

use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const CONFIG_FILE_NAME: &str = "gamepad_remap.json";

/// Virtual controller type exposed through ViGEmBus / LuminalVGBus.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum OutputTarget {
    #[default]
    Xbox360Wired,
    DualShock4Wired,
}

/// Unified logical button names across PlayStation, Xbox, Switch, and pro paddles.
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum LogicalButton {
    South,
    East,
    West,
    North,
    L1,
    R1,
    L2Click,
    R2Click,
    Select,
    Start,
    L3,
    R3,
    Home,
    DpadUp,
    DpadDown,
    DpadLeft,
    DpadRight,
    Paddle1,
    Paddle2,
    Paddle3,
    Paddle4,
    FnLeft,
    FnRight,
    TouchpadClick,
    MicMute,
}

/// Single button remap entry (`from` physical button -> `to` virtual button).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ButtonMapping {
    pub from: LogicalButton,
    pub to: LogicalButton,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum DeadzoneShape {
    #[default]
    Radial,
    Axial,
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum StickCurve {
    #[default]
    Linear,
    Instant,
    Aggressive,
    Smooth,
    Delayed,
    Custom,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct StickSettings {
    pub inner_deadzone: f32,
    pub outer_deadzone: f32,
    pub anti_deadzone: f32,
    pub shape: DeadzoneShape,
    pub curve: StickCurve,
    pub curve_gamma: f32,
    pub invert_y: bool,
}

impl Default for StickSettings {
    fn default() -> Self {
        Self {
            inner_deadzone: 0.08,
            outer_deadzone: 0.98,
            anti_deadzone: 0.0,
            shape: DeadzoneShape::Radial,
            curve: StickCurve::Linear,
            curve_gamma: 1.0,
            invert_y: false,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct TriggerSettings {
    pub deadzone: f32,
    pub max_threshold: f32,
    pub hair_trigger: bool,
}

impl Default for TriggerSettings {
    fn default() -> Self {
        Self {
            deadzone: 0.03,
            max_threshold: 0.98,
            hair_trigger: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum GyroMode {
    #[default]
    Off,
    RightStick,
    LeftStick,
    Mouse,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct GyroSettings {
    pub mode: GyroMode,
    pub sensitivity: f32,
    pub deadzone_deg_s: f32,
    pub invert_x: bool,
    pub invert_y: bool,
    pub activation_button: Option<LogicalButton>,
}

impl Default for GyroSettings {
    fn default() -> Self {
        Self {
            mode: GyroMode::Off,
            sensitivity: 2.0,
            deadzone_deg_s: 2.5,
            invert_x: false,
            invert_y: false,
            activation_button: Some(LogicalButton::L2Click),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct RemapProfile {
    pub id: String,
    pub name: String,
    pub target: OutputTarget,
    pub button_mappings: Vec<ButtonMapping>,
    pub left_stick: StickSettings,
    pub right_stick: StickSettings,
    pub left_trigger: TriggerSettings,
    pub right_trigger: TriggerSettings,
    pub gyro: GyroSettings,
    pub poll_rate_hz: u16,
}

impl Default for RemapProfile {
    fn default() -> Self {
        Self {
            id: "ps-to-xinput".into(),
            name: "PS -> Xbox 360 (XInput)".into(),
            target: OutputTarget::Xbox360Wired,
            button_mappings: vec![
                ButtonMapping {
                    from: LogicalButton::TouchpadClick,
                    to: LogicalButton::Select,
                },
                ButtonMapping {
                    from: LogicalButton::Paddle1,
                    to: LogicalButton::South,
                },
                ButtonMapping {
                    from: LogicalButton::Paddle2,
                    to: LogicalButton::East,
                },
            ],
            left_stick: StickSettings::default(),
            right_stick: StickSettings::default(),
            left_trigger: TriggerSettings::default(),
            right_trigger: TriggerSettings::default(),
            gyro: GyroSettings::default(),
            poll_rate_hz: 250,
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(default, rename_all = "camelCase")]
pub struct GamepadRemapConfig {
    /// Persisted user preference only; runtime always boots OFF unless `start_on_launch` is opted in.
    pub enabled: bool,
    pub start_on_launch: bool,
    pub active_profile_id: String,
    pub source_device_id: Option<String>,
    pub use_hidhide: bool,
    pub cloak_instance_ids: Vec<String>,
    pub profiles: Vec<RemapProfile>,
}

impl Default for GamepadRemapConfig {
    fn default() -> Self {
        let profiles = default_profiles();
        Self {
            enabled: false,
            start_on_launch: false,
            active_profile_id: profiles[0].id.clone(),
            source_device_id: None,
            use_hidhide: true,
            cloak_instance_ids: Vec::new(),
            profiles,
        }
    }
}

pub fn default_profiles() -> Vec<RemapProfile> {
    vec![
        RemapProfile::default(),
        RemapProfile {
            id: "paddles-swap".into(),
            name: "Pro Paddles & Hair Triggers".into(),
            target: OutputTarget::Xbox360Wired,
            button_mappings: vec![
                ButtonMapping {
                    from: LogicalButton::Paddle1,
                    to: LogicalButton::South,
                },
                ButtonMapping {
                    from: LogicalButton::Paddle2,
                    to: LogicalButton::East,
                },
                ButtonMapping {
                    from: LogicalButton::Paddle3,
                    to: LogicalButton::West,
                },
                ButtonMapping {
                    from: LogicalButton::Paddle4,
                    to: LogicalButton::North,
                },
                ButtonMapping {
                    from: LogicalButton::FnLeft,
                    to: LogicalButton::L3,
                },
                ButtonMapping {
                    from: LogicalButton::FnRight,
                    to: LogicalButton::R3,
                },
            ],
            left_stick: StickSettings {
                inner_deadzone: 0.05,
                curve: StickCurve::Aggressive,
                ..Default::default()
            },
            right_stick: StickSettings {
                inner_deadzone: 0.04,
                curve: StickCurve::Smooth,
                ..Default::default()
            },
            left_trigger: TriggerSettings {
                hair_trigger: true,
                ..Default::default()
            },
            right_trigger: TriggerSettings {
                hair_trigger: true,
                ..Default::default()
            },
            gyro: GyroSettings::default(),
            poll_rate_hz: 250,
        },
        RemapProfile {
            id: "gyro-mouse-ds4".into(),
            name: "Gyro Aim (Mouse) + DS4 Output".into(),
            target: OutputTarget::DualShock4Wired,
            button_mappings: Vec::new(),
            left_stick: StickSettings::default(),
            right_stick: StickSettings::default(),
            left_trigger: TriggerSettings::default(),
            right_trigger: TriggerSettings::default(),
            gyro: GyroSettings {
                mode: GyroMode::Mouse,
                sensitivity: 2.5,
                deadzone_deg_s: 2.0,
                invert_x: false,
                invert_y: false,
                activation_button: Some(LogicalButton::L2Click),
            },
            poll_rate_hz: 250,
        },
    ]
}

/// Validates and clamps numeric fields so malformed JSON cannot produce NaNs or panics.
pub fn validate_and_normalize(cfg: &mut GamepadRemapConfig) -> Result<(), String> {
    if cfg.profiles.is_empty() {
        cfg.profiles = default_profiles();
    }
    let mut seen_ids = std::collections::HashSet::new();
    for profile in &mut cfg.profiles {
        profile.id = profile.id.trim().to_string();
        if profile.id.is_empty() || !seen_ids.insert(profile.id.clone()) {
            return Err("Each gamepad remap profile must have a unique non-empty id.".into());
        }
        profile.name = profile.name.trim().to_string();
        if profile.name.is_empty() {
            profile.name = profile.id.clone();
        }
        clamp_stick(&mut profile.left_stick);
        clamp_stick(&mut profile.right_stick);
        clamp_trigger(&mut profile.left_trigger);
        clamp_trigger(&mut profile.right_trigger);
        profile.gyro.sensitivity = clamp_finite(profile.gyro.sensitivity, 0.1, 15.0, 2.0);
        profile.gyro.deadzone_deg_s = clamp_finite(profile.gyro.deadzone_deg_s, 0.0, 45.0, 2.5);
        profile.poll_rate_hz = profile.poll_rate_hz.clamp(60, 500);
    }
    if !cfg
        .profiles
        .iter()
        .any(|p| p.id == cfg.active_profile_id)
    {
        cfg.active_profile_id = cfg.profiles[0].id.clone();
    }
    cfg.cloak_instance_ids = cfg
        .cloak_instance_ids
        .iter()
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .collect();
    cfg.cloak_instance_ids.sort();
    cfg.cloak_instance_ids.dedup();
    Ok(())
}

fn clamp_finite(value: f32, min: f32, max: f32, fallback: f32) -> f32 {
    if value.is_finite() {
        value.clamp(min, max)
    } else {
        fallback
    }
}

fn clamp_stick(stick: &mut StickSettings) {
    stick.inner_deadzone = clamp_finite(stick.inner_deadzone, 0.0, 0.45, 0.08);
    stick.outer_deadzone = clamp_finite(stick.outer_deadzone, 0.55, 1.0, 0.98);
    if stick.outer_deadzone <= stick.inner_deadzone + 0.05 {
        stick.outer_deadzone = (stick.inner_deadzone + 0.10).min(1.0);
    }
    stick.anti_deadzone = clamp_finite(stick.anti_deadzone, 0.0, 0.35, 0.0);
    stick.curve_gamma = clamp_finite(stick.curve_gamma, 0.2, 4.0, 1.0);
}

fn clamp_trigger(trig: &mut TriggerSettings) {
    trig.deadzone = clamp_finite(trig.deadzone, 0.0, 0.45, 0.03);
    trig.max_threshold = clamp_finite(trig.max_threshold, 0.50, 1.0, 0.98);
    if trig.max_threshold <= trig.deadzone + 0.05 {
        trig.max_threshold = (trig.deadzone + 0.10).min(1.0);
    }
}

pub fn config_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(CONFIG_FILE_NAME)
}

pub fn load_config(app_data_dir: &Path) -> Result<GamepadRemapConfig, String> {
    let path = config_file_path(app_data_dir);
    let bytes = match fs::read(&path) {
        Ok(b) => b,
        Err(err) if err.kind() == io::ErrorKind::NotFound => {
            return Ok(GamepadRemapConfig::default());
        }
        Err(err) => return Err(format!("Could not read {}: {err}", path.display())),
    };
    let mut parsed: GamepadRemapConfig = serde_json::from_slice(&bytes)
        .map_err(|err| format!("Invalid {}: {err}", path.display()))?;
    validate_and_normalize(&mut parsed)?;
    // Always boot disabled unless user explicitly opted into start_on_launch.
    if !parsed.start_on_launch {
        parsed.enabled = false;
    }
    Ok(parsed)
}

pub fn save_config(app_data_dir: &Path, cfg: &GamepadRemapConfig) -> Result<(), String> {
    let mut normalized = cfg.clone();
    validate_and_normalize(&mut normalized)?;
    fs::create_dir_all(app_data_dir)
        .map_err(|e| format!("Could not create {}: {e}", app_data_dir.display()))?;
    let path = config_file_path(app_data_dir);
    let tmp = path.with_extension("json.tmp");
    let bytes = serde_json::to_vec_pretty(&normalized).map_err(|e| e.to_string())?;
    let mut file = File::create(&tmp)
        .map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    file.write_all(&bytes)
        .map_err(|e| format!("Could not write {}: {e}", tmp.display()))?;
    file.sync_all()
        .map_err(|e| format!("Could not sync {}: {e}", tmp.display()))?;
    drop(file);
    fs::rename(&tmp, &path).map_err(|e| format!("Could not save {}: {e}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_off_and_empty_cloaks() {
        let cfg = GamepadRemapConfig::default();
        assert!(!cfg.enabled);
        assert!(!cfg.start_on_launch);
        assert!(cfg.cloak_instance_ids.is_empty());
        assert!(!cfg.profiles.is_empty());
    }

    #[test]
    fn config_roundtrip_persists_profiles_and_resets_enabled_when_not_autostart() {
        let dir = std::env::temp_dir().join("gearpulse-gpremap-cfg-test");
        let _ = fs::remove_dir_all(&dir);
        let mut cfg = GamepadRemapConfig::default();
        cfg.enabled = true;
        cfg.start_on_launch = false;
        cfg.cloak_instance_ids = vec!["hid\\vid_054c&pid_0ce6\\1".into()];
        save_config(&dir, &cfg).unwrap();

        let loaded = load_config(&dir).unwrap();
        assert!(!loaded.enabled);
        assert_eq!(
            loaded.cloak_instance_ids,
            vec!["HID\\VID_054C&PID_0CE6\\1"]
        );
    }
}
