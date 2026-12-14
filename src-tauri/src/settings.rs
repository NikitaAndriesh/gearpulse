use std::{
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

use crate::{input_remap::config::InputRemapConfig, models::HubSettings};

const SETTINGS_FILE: &str = "settings.json";

#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct TaskbarWidgetSettings {
    pub taskbar_widget_enabled: bool,
    pub taskbar_widget_background: bool,
    pub taskbar_widget_flyout_on_hover: bool,
    pub taskbar_widget_compact: bool,
}

impl Default for TaskbarWidgetSettings {
    fn default() -> Self {
        Self {
            taskbar_widget_enabled: true,
            taskbar_widget_background: false,
            taskbar_widget_flyout_on_hover: true,
            taskbar_widget_compact: false,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TaskbarWidgetSettingsPatch {
    pub taskbar_widget_enabled: Option<bool>,
    pub taskbar_widget_background: Option<bool>,
    pub taskbar_widget_flyout_on_hover: Option<bool>,
    pub taskbar_widget_compact: Option<bool>,
}

impl TaskbarWidgetSettings {
    pub fn apply_patch(self, patch: TaskbarWidgetSettingsPatch) -> Self {
        Self {
            taskbar_widget_enabled: patch
                .taskbar_widget_enabled
                .unwrap_or(self.taskbar_widget_enabled),
            taskbar_widget_background: patch
                .taskbar_widget_background
                .unwrap_or(self.taskbar_widget_background),
            taskbar_widget_flyout_on_hover: patch
                .taskbar_widget_flyout_on_hover
                .unwrap_or(self.taskbar_widget_flyout_on_hover),
            taskbar_widget_compact: patch
                .taskbar_widget_compact
                .unwrap_or(self.taskbar_widget_compact),
        }
    }
}

#[derive(Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct SettingsFile {
    #[serde(flatten)]
    hub: HubSettings,
    #[serde(flatten)]
    widget: TaskbarWidgetSettings,
    keyboard_remap: InputRemapConfig,
}

fn read_settings_file(app_data_dir: &Path) -> Result<SettingsFile, String> {
    let path = app_data_dir.join(SETTINGS_FILE);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return Ok(SettingsFile::default());
        }
        Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
    };
    let parsed: SettingsFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("Invalid {}: {error}", path.display()))?;
    validate(&parsed.hub)?;
    Ok(parsed)
}

pub(crate) fn load_all(
    app_data_dir: &Path,
) -> Result<(HubSettings, TaskbarWidgetSettings), String> {
    let parsed = read_settings_file(app_data_dir)?;
    Ok((parsed.hub, parsed.widget))
}

pub(crate) fn load_remap(app_data_dir: &Path) -> Result<InputRemapConfig, String> {
    read_settings_file(app_data_dir).map(|parsed| parsed.keyboard_remap)
}

pub(crate) fn save_all(
    app_data_dir: &Path,
    hub: &HubSettings,
    widget: &TaskbarWidgetSettings,
) -> Result<(), String> {
    let existing_remap = load_remap(app_data_dir).unwrap_or_default();
    save_with_remap(app_data_dir, hub, widget, &existing_remap)
}

pub(crate) fn save_with_remap(
    app_data_dir: &Path,
    hub: &HubSettings,
    widget: &TaskbarWidgetSettings,
    keyboard_remap: &InputRemapConfig,
) -> Result<(), String> {
    validate(hub)?;
    let path = app_data_dir.join(SETTINGS_FILE);
    let file = SettingsFile {
        hub: *hub,
        widget: *widget,
        keyboard_remap: keyboard_remap.clone(),
    };
    let bytes = serde_json::to_vec_pretty(&file).map_err(|error| error.to_string())?;
    replace_file(&path, &bytes)
        .map_err(|error| format!("Could not write {}: {error}", path.display()))
}

pub(crate) fn load(app_data_dir: &Path) -> Result<HubSettings, String> {
    load_all(app_data_dir).map(|(hub, _)| hub)
}

pub(crate) fn save(app_data_dir: &Path, settings: &HubSettings) -> Result<(), String> {
    let widget = load_all(app_data_dir).map(|(_, w)| w).unwrap_or_default();
    save_all(app_data_dir, settings, &widget)
}

fn validate(settings: &HubSettings) -> Result<(), String> {
    if settings.poll_interval_sec == 0
        || tokio::time::Instant::now()
            .checked_add(std::time::Duration::from_secs(settings.poll_interval_sec))
            .is_none()
    {
        return Err("The poll interval must be a positive, representable duration.".into());
    }
    if !(0..=100).contains(&settings.low_battery_threshold) {
        return Err("The low-battery threshold must be between 0% and 100%.".into());
    }
    Ok(())
}

pub(crate) fn replace_file(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let temporary_path = path.with_extension("tmp");
    let mut temporary = File::create(&temporary_path)?;
    temporary.write_all(bytes)?;
    temporary.sync_all()?;
    drop(temporary);
    fs::rename(temporary_path, path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_file_roundtrip_preserves_widget_fields_and_defaults() {
        let legacy_json = br#"{"pollIntervalSec":15,"lowBatteryThreshold":25}"#;
        let parsed: SettingsFile = serde_json::from_slice(legacy_json).unwrap();
        assert_eq!(parsed.hub.poll_interval_sec, 15);
        assert_eq!(parsed.widget, TaskbarWidgetSettings::default());

        let patched = parsed.widget.apply_patch(TaskbarWidgetSettingsPatch {
            taskbar_widget_enabled: Some(false),
            taskbar_widget_background: Some(true),
            taskbar_widget_flyout_on_hover: None,
            taskbar_widget_compact: Some(true),
        });
        assert!(!patched.taskbar_widget_enabled);
        assert!(patched.taskbar_widget_background);
        assert!(patched.taskbar_widget_flyout_on_hover);
        assert!(patched.taskbar_widget_compact);
        assert!(!parsed.keyboard_remap.enabled);
    }

    #[test]
    fn settings_file_roundtrip_preserves_keyboard_remap_config() {
        let dir = std::env::temp_dir().join("gearpulse-settings-remap-test");
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let mut remap = InputRemapConfig::default();
        remap.enabled = false;
        remap.profiles.push(crate::input_remap::config::RemapProfile {
            id: "p1".into(),
            name: "Keyboard".into(),
            enabled: true,
            device_vid_pid: Some("1A2C:4FE8".into()),
            app_exe: Some("code.exe".into()),
            rules: Vec::new(),
        });
        save_with_remap(
            &dir,
            &HubSettings::default(),
            &TaskbarWidgetSettings::default(),
            &remap,
        )
        .unwrap();
        // Saving hub/widget settings must not discard keyboardRemap.
        save_all(&dir, &HubSettings::default(), &TaskbarWidgetSettings::default()).unwrap();
        let loaded = load_remap(&dir).unwrap();
        assert_eq!(loaded.profiles.len(), 1);
        assert_eq!(loaded.profiles[0].device_vid_pid.as_deref(), Some("1A2C:4FE8"));
        let _ = fs::remove_dir_all(&dir);
    }
}
