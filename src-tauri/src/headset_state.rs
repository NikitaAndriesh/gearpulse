//! Persistent record of the headset settings we applied.
//!
//! headsetcontrol writes the settings into the hardware, which forgets them when
//! the headset is unplugged or loses power. Recording every applied setting here
//! lets the hub apply the user's choice again after a reconnect. The file is a
//! best-effort cache: a missing or unreadable one only means "nothing to
//! restore", never a broken hub.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    models::{AncButtonModes, HeadsetSettingRequest, LightColor, ParametricEqBand},
    settings::replace_file,
};

const HEADSET_STATE_FILE: &str = "headset_state.json";
const MAX_DEVICE_ID_LENGTH: usize = 512;

/// The settings last applied to one headset, keyed by its device id.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct SavedHeadsetState {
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
    pub anc_mode: Option<u8>,
    pub anc_startup_mode: Option<u8>,
    pub anc_button_modes: Option<AncButtonModes>,
    pub auto_restore: bool,
    /// When the last setting was applied; `0` for a device we never applied to.
    pub updated_at_ms: i64,
}

impl SavedHeadsetState {
    /// True when the headset itself would be changed by a restore: the
    /// auto-restore flag and the timestamp are not settings of the device.
    fn has_settings(&self) -> bool {
        self.sidetone.is_some()
            || self.inactive_time.is_some()
            || self.lights.is_some()
            || self.light_color.is_some()
            || self.voice_prompts.is_some()
            || self.rotate_to_mute.is_some()
            || self.equalizer_preset.is_some()
            || self.equalizer_curve.is_some()
            || self.parametric_equalizer.is_some()
            || self.microphone_mute_led_brightness.is_some()
            || self.microphone_volume.is_some()
            || self.volume_limiter.is_some()
            || self.bt_when_powered_on.is_some()
            || self.bt_call_volume.is_some()
            || self.noise_filter.is_some()
            || self.headset_volume.is_some()
            || self.anc_mode.is_some()
            || self.anc_startup_mode.is_some()
            || self.anc_button_modes.is_some()
    }

    /// Copies the fields the request actually carries and leaves the rest as
    /// they were, so a partial apply never erases an earlier setting.
    ///
    /// A preset, a custom curve, and a parametric curve are ways to set one
    /// filter: whichever comes later wins, and a single request carrying more
    /// than one resolves in order preset -> curve -> parametric.
    fn merge(&mut self, req: &HeadsetSettingRequest) {
        if let Some(value) = req.sidetone {
            self.sidetone = Some(value);
        }
        if let Some(value) = req.inactive_time {
            self.inactive_time = Some(value);
        }
        if let Some(value) = req.lights {
            self.lights = Some(value);
        }
        if let Some(value) = req.light_color {
            self.light_color = Some(value);
        }
        if let Some(value) = req.voice_prompts {
            self.voice_prompts = Some(value);
        }
        if let Some(value) = req.rotate_to_mute {
            self.rotate_to_mute = Some(value);
        }
        if let Some(value) = req.equalizer_preset {
            self.equalizer_preset = Some(value);
            self.equalizer_curve = None;
            self.parametric_equalizer = None;
        }
        if let Some(curve) = &req.equalizer_curve {
            self.equalizer_curve = Some(curve.clone());
            self.equalizer_preset = None;
            self.parametric_equalizer = None;
        }
        if let Some(bands) = &req.parametric_equalizer {
            self.parametric_equalizer = Some(bands.clone());
            self.equalizer_preset = None;
            self.equalizer_curve = None;
        }
        if let Some(value) = req.microphone_mute_led_brightness {
            self.microphone_mute_led_brightness = Some(value);
        }
        if let Some(value) = req.microphone_volume {
            self.microphone_volume = Some(value);
        }
        if let Some(value) = req.volume_limiter {
            self.volume_limiter = Some(value);
        }
        if let Some(value) = req.bt_when_powered_on {
            self.bt_when_powered_on = Some(value);
        }
        if let Some(value) = req.bt_call_volume {
            self.bt_call_volume = Some(value);
        }
        if let Some(value) = req.noise_filter {
            self.noise_filter = Some(value);
        }
        if let Some(value) = req.headset_volume {
            self.headset_volume = Some(value);
        }
        if let Some(value) = req.anc_mode {
            self.anc_mode = Some(value);
        }
        if let Some(value) = req.anc_startup_mode {
            self.anc_startup_mode = Some(value);
        }
        if let Some(value) = req.anc_button_modes {
            self.anc_button_modes = Some(value);
        }
    }
}

/// Applied headset settings, loaded from and persisted to
/// `<app_data_dir>/headset_state.json`.
pub struct HeadsetStateStore {
    path: PathBuf,
    states: BTreeMap<String, SavedHeadsetState>,
}

impl HeadsetStateStore {
    /// Reads the state file; a missing file is empty, an unreadable or malformed
    /// one is an error the caller may fall back from.
    pub fn load(app_data_dir: &Path) -> Result<Self, String> {
        let path = app_data_dir.join(HEADSET_STATE_FILE);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::empty(app_data_dir));
            }
            Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
        };
        let stored: BTreeMap<String, SavedHeadsetState> = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid {}: {error}", path.display()))?;
        let mut states = BTreeMap::new();
        for (device_id, state) in stored {
            // A key the hub could never look up is noise in the file, not a
            // reason to drop every other device's settings.
            if validate_device_id(&device_id).is_ok() {
                states.insert(device_id, state);
            }
        }
        Ok(Self { path, states })
    }

    /// A store with no entries that still saves to `app_data_dir`.
    pub fn empty(app_data_dir: &Path) -> Self {
        Self {
            path: app_data_dir.join(HEADSET_STATE_FILE),
            states: BTreeMap::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Every saved state, keyed by device id.
    pub fn all(&self) -> BTreeMap<String, SavedHeadsetState> {
        self.states.clone()
    }

    /// The state saved for `device_id`, if we ever applied a setting to it.
    pub fn get(&self, device_id: &str) -> Option<&SavedHeadsetState> {
        self.states.get(device_id)
    }

    /// Merges a successfully applied request into the device's state and
    /// persists it. The device id comes from the argument, not the request: a
    /// request without one still belongs to the headset it was applied to.
    pub fn record_applied(
        &mut self,
        device_id: &str,
        req: &HeadsetSettingRequest,
        now_ms: i64,
    ) -> Result<SavedHeadsetState, String> {
        validate_device_id(device_id)?;
        let mut state = self.states.get(device_id).cloned().unwrap_or_default();
        state.merge(req);
        state.updated_at_ms = now_ms;
        self.store(device_id, state)
    }

    /// Turns automatic restoration on or off for one headset. The applied
    /// settings and their timestamp stay untouched.
    pub fn set_auto_restore(
        &mut self,
        device_id: &str,
        enabled: bool,
    ) -> Result<SavedHeadsetState, String> {
        validate_device_id(device_id)?;
        let mut state = self.states.get(device_id).cloned().unwrap_or_default();
        state.auto_restore = enabled;
        self.store(device_id, state)
    }

    /// The request that re-applies `state` to a reconnected headset, or `None`
    /// when restoration is off or nothing was ever applied.
    ///
    /// A preset and a curve are mutually exclusive on the device, so only one of
    /// them is ever sent: the preset when a file holds both, which only an older
    /// or hand-edited file can produce.
    pub fn to_restore_request(
        device_id: &str,
        state: &SavedHeadsetState,
    ) -> Option<HeadsetSettingRequest> {
        if !state.auto_restore || !state.has_settings() {
            return None;
        }
        let (equalizer_preset, equalizer_curve, parametric_equalizer) = match (
            state.equalizer_preset,
            &state.equalizer_curve,
            &state.parametric_equalizer,
        ) {
            (Some(preset), _, _) => (Some(preset), None, None),
            (None, Some(curve), _) => (None, Some(curve.clone()), None),
            (None, None, parametric) => (None, None, parametric.clone()),
        };
        Some(HeadsetSettingRequest {
            device_id: (!device_id.is_empty()).then(|| device_id.to_owned()),
            sidetone: state.sidetone,
            inactive_time: state.inactive_time,
            lights: state.lights,
            light_color: state.light_color,
            voice_prompts: state.voice_prompts,
            rotate_to_mute: state.rotate_to_mute,
            equalizer_preset,
            equalizer_curve,
            parametric_equalizer,
            microphone_mute_led_brightness: state.microphone_mute_led_brightness,
            microphone_volume: state.microphone_volume,
            volume_limiter: state.volume_limiter,
            bt_when_powered_on: state.bt_when_powered_on,
            bt_call_volume: state.bt_call_volume,
            noise_filter: state.noise_filter,
            headset_volume: state.headset_volume,
            notification_sound: None,
            anc_mode: state.anc_mode,
            anc_startup_mode: state.anc_startup_mode,
            anc_button_modes: state.anc_button_modes,
        })
    }

    /// Inserts and persists one entry, undoing the insert when the write fails
    /// so memory never claims a setting the disk does not hold.
    fn store(
        &mut self,
        device_id: &str,
        state: SavedHeadsetState,
    ) -> Result<SavedHeadsetState, String> {
        let previous = self.states.insert(device_id.to_owned(), state.clone());
        if let Err(error) = self.save() {
            match previous {
                Some(value) => {
                    self.states.insert(device_id.to_owned(), value);
                }
                None => {
                    self.states.remove(device_id);
                }
            }
            return Err(error);
        }
        Ok(state)
    }

    fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.states)
            .map_err(|error| format!("Could not encode headset state: {error}"))?;
        replace_file(&self.path, &bytes)
            .map_err(|error| format!("Could not write {}: {error}", self.path.display()))
    }
}

fn validate_device_id(device_id: &str) -> Result<(), String> {
    if device_id.is_empty() {
        return Err("A headset device id must not be empty.".into());
    }
    if device_id.chars().count() > MAX_DEVICE_ID_LENGTH {
        return Err(format!(
            "A headset device id must be at most {MAX_DEVICE_ID_LENGTH} characters long."
        ));
    }
    if device_id.chars().any(char::is_control) {
        return Err("A headset device id must not contain control characters.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    const NOW_MS: i64 = 1_700_000_000_000;
    const DEVICE: &str = "logi-centurion:0AF7";

    fn temp_dir(name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mouse-head-hub-{name}-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn full_request() -> HeadsetSettingRequest {
        HeadsetSettingRequest {
            device_id: None,
            sidetone: Some(3),
            inactive_time: Some(10),
            lights: Some(false),
            voice_prompts: Some(true),
            rotate_to_mute: Some(true),
            equalizer_preset: Some(2),
            equalizer_curve: None,
            ..HeadsetSettingRequest::default()
        }
    }

    #[test]
    fn merge_keeps_settings_the_request_does_not_touch() {
        let mut state = SavedHeadsetState {
            sidetone: Some(1),
            inactive_time: Some(20),
            lights: Some(true),
            equalizer_curve: Some(vec![-2.0, 0.0, 2.0]),
            ..SavedHeadsetState::default()
        };
        let request = HeadsetSettingRequest {
            sidetone: Some(4),
            rotate_to_mute: Some(true),
            ..HeadsetSettingRequest::default()
        };
        state.merge(&request);

        assert_eq!(state.sidetone, Some(4));
        assert_eq!(
            state.inactive_time,
            Some(20),
            "untouched field must survive"
        );
        assert_eq!(state.lights, Some(true), "untouched field must survive");
        assert_eq!(state.rotate_to_mute, Some(true));
        assert_eq!(
            state.equalizer_curve,
            Some(vec![-2.0, 0.0, 2.0]),
            "a request without an equalizer field must not drop the curve"
        );
    }

    #[test]
    fn record_applied_starts_from_empty_state() {
        let dir = temp_dir("headset-record-first");
        let mut store = HeadsetStateStore::empty(&dir);
        let saved = store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();

        assert_eq!(saved.sidetone, Some(3));
        assert_eq!(saved.inactive_time, Some(10));
        assert_eq!(saved.lights, Some(false));
        assert_eq!(saved.voice_prompts, Some(true));
        assert_eq!(saved.rotate_to_mute, Some(true));
        assert_eq!(saved.equalizer_preset, Some(2));
        assert_eq!(saved.equalizer_curve, None);
        assert!(!saved.auto_restore, "restoring is opt-in");
        assert_eq!(saved.updated_at_ms, NOW_MS);
        assert_eq!(store.get(DEVICE), Some(&saved));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_applied_merges_successive_requests() {
        let dir = temp_dir("headset-merge");
        let mut store = HeadsetStateStore::empty(&dir);
        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();

        let later = HeadsetSettingRequest {
            lights: Some(true),
            ..HeadsetSettingRequest::default()
        };
        let saved = store
            .record_applied(DEVICE, &later, NOW_MS + 5_000)
            .unwrap();

        assert_eq!(saved.lights, Some(true));
        assert_eq!(saved.sidetone, Some(3), "earlier settings are kept");
        assert_eq!(saved.equalizer_preset, Some(2));
        assert_eq!(saved.updated_at_ms, NOW_MS + 5_000);
        assert_eq!(store.get(DEVICE), Some(&saved));
        assert_eq!(store.all().len(), 1);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_applied_stamps_the_timestamp_even_for_an_empty_request() {
        let dir = temp_dir("headset-empty-request");
        let mut store = HeadsetStateStore::empty(&dir);
        let saved = store
            .record_applied(DEVICE, &HeadsetSettingRequest::default(), NOW_MS)
            .unwrap();

        assert_eq!(saved.updated_at_ms, NOW_MS);
        assert!(!saved.has_settings());
        assert!(
            HeadsetStateStore::to_restore_request(DEVICE, &saved).is_none(),
            "nothing applied means nothing to restore"
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_applied_rejects_an_unusable_device_id() {
        let mut store = HeadsetStateStore::empty(Path::new("unused"));

        assert!(store.record_applied("", &full_request(), NOW_MS).is_err());
        assert!(store
            .record_applied("bad\nid", &full_request(), NOW_MS)
            .is_err());
        assert!(store
            .record_applied(
                &"x".repeat(MAX_DEVICE_ID_LENGTH + 1),
                &full_request(),
                NOW_MS
            )
            .is_err());
        assert!(store.all().is_empty());
    }

    #[test]
    fn preset_replaces_a_stored_curve() {
        let dir = temp_dir("headset-preset-wins");
        let mut store = HeadsetStateStore::empty(&dir);
        let curve = HeadsetSettingRequest {
            equalizer_curve: Some(vec![-4.0, 0.0, 4.0]),
            ..HeadsetSettingRequest::default()
        };
        store.record_applied(DEVICE, &curve, NOW_MS).unwrap();

        let preset = HeadsetSettingRequest {
            equalizer_preset: Some(1),
            ..HeadsetSettingRequest::default()
        };
        let saved = store.record_applied(DEVICE, &preset, NOW_MS + 1).unwrap();

        assert_eq!(saved.equalizer_preset, Some(1));
        assert_eq!(saved.equalizer_curve, None);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn curve_replaces_a_stored_preset() {
        let dir = temp_dir("headset-curve-wins");
        let mut store = HeadsetStateStore::empty(&dir);
        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();

        let curve = HeadsetSettingRequest {
            equalizer_curve: Some(vec![1.0, 2.0, 3.0]),
            ..HeadsetSettingRequest::default()
        };
        let saved = store.record_applied(DEVICE, &curve, NOW_MS + 1).unwrap();

        assert_eq!(saved.equalizer_curve, Some(vec![1.0, 2.0, 3.0]));
        assert_eq!(saved.equalizer_preset, None);
        assert_eq!(saved.sidetone, Some(3), "other settings stay");

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn curve_wins_when_one_request_carries_both() {
        let dir = temp_dir("headset-curve-and-preset");
        let mut store = HeadsetStateStore::empty(&dir);
        let request = HeadsetSettingRequest {
            equalizer_preset: Some(3),
            equalizer_curve: Some(vec![0.0, 1.0]),
            ..HeadsetSettingRequest::default()
        };
        let saved = store.record_applied(DEVICE, &request, NOW_MS).unwrap();

        assert_eq!(saved.equalizer_curve, Some(vec![0.0, 1.0]));
        assert_eq!(saved.equalizer_preset, None);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn record_applied_keeps_the_auto_restore_choice() {
        let dir = temp_dir("headset-auto-restore-kept");
        let mut store = HeadsetStateStore::empty(&dir);
        store.set_auto_restore(DEVICE, true).unwrap();
        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();

        let saved = store.get(DEVICE).unwrap();
        assert!(saved.auto_restore, "applying a setting must not opt out");
        assert_eq!(saved.updated_at_ms, NOW_MS);

        let later = HeadsetSettingRequest::default();
        let saved = store.record_applied(DEVICE, &later, NOW_MS + 1).unwrap();
        assert!(saved.auto_restore);
        assert_eq!(saved.sidetone, Some(3));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn set_auto_restore_only_toggles_the_flag() {
        let dir = temp_dir("headset-toggle");
        let mut store = HeadsetStateStore::empty(&dir);
        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();

        let enabled = store.set_auto_restore(DEVICE, true).unwrap();
        assert!(enabled.auto_restore);
        assert_eq!(enabled.sidetone, Some(3));
        assert_eq!(enabled.equalizer_preset, Some(2));
        assert_eq!(
            enabled.updated_at_ms, NOW_MS,
            "the flag is not an applied setting"
        );

        let disabled = store.set_auto_restore(DEVICE, false).unwrap();
        assert!(!disabled.auto_restore);
        assert_eq!(disabled.sidetone, Some(3));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn set_auto_restore_creates_an_entry_for_a_new_device() {
        let dir = temp_dir("headset-auto-restore");
        let mut store = HeadsetStateStore::empty(&dir);
        let saved = store.set_auto_restore(DEVICE, true).unwrap();

        assert!(saved.auto_restore);
        assert!(!saved.has_settings());
        assert_eq!(saved.updated_at_ms, 0);
        assert_eq!(store.all().len(), 1);

        let reloaded = HeadsetStateStore::load(&dir).unwrap();
        assert!(reloaded.get(DEVICE).unwrap().auto_restore);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn restore_request_is_none_without_auto_restore() {
        let state = SavedHeadsetState {
            sidetone: Some(2),
            auto_restore: false,
            updated_at_ms: NOW_MS,
            ..SavedHeadsetState::default()
        };

        assert!(HeadsetStateStore::to_restore_request(DEVICE, &state).is_none());
    }

    #[test]
    fn restore_request_is_none_when_nothing_was_applied() {
        let state = SavedHeadsetState {
            auto_restore: true,
            updated_at_ms: NOW_MS,
            ..SavedHeadsetState::default()
        };

        assert!(HeadsetStateStore::to_restore_request(DEVICE, &state).is_none());
    }

    #[test]
    fn restore_request_carries_every_applied_setting() {
        let state = SavedHeadsetState {
            sidetone: Some(2),
            inactive_time: Some(15),
            lights: Some(false),
            voice_prompts: Some(true),
            rotate_to_mute: Some(false),
            equalizer_curve: Some(vec![-1.5, 0.5, 2.0]),
            auto_restore: true,
            updated_at_ms: NOW_MS,
            ..SavedHeadsetState::default()
        };

        let request = HeadsetStateStore::to_restore_request(DEVICE, &state)
            .expect("an enabled state with settings restores");
        assert_eq!(request.device_id.as_deref(), Some(DEVICE));
        assert_eq!(request.sidetone, Some(2));
        assert_eq!(request.inactive_time, Some(15));
        assert_eq!(request.lights, Some(false));
        assert_eq!(request.voice_prompts, Some(true));
        assert_eq!(request.rotate_to_mute, Some(false));
        assert_eq!(request.equalizer_preset, None);
        assert_eq!(request.equalizer_curve, Some(vec![-1.5, 0.5, 2.0]));
    }

    #[test]
    fn restore_request_sends_preset_or_curve_never_both() {
        let both = SavedHeadsetState {
            equalizer_preset: Some(4),
            equalizer_curve: Some(vec![0.0, 2.0]),
            auto_restore: true,
            ..SavedHeadsetState::default()
        };
        let request = HeadsetStateStore::to_restore_request(DEVICE, &both).unwrap();
        assert_eq!(request.equalizer_preset, Some(4));
        assert_eq!(request.equalizer_curve, None);

        let preset_only = SavedHeadsetState {
            equalizer_preset: Some(4),
            auto_restore: true,
            ..SavedHeadsetState::default()
        };
        let request = HeadsetStateStore::to_restore_request(DEVICE, &preset_only).unwrap();
        assert_eq!(request.equalizer_preset, Some(4));
        assert_eq!(request.equalizer_curve, None);

        let curve_only = SavedHeadsetState {
            equalizer_curve: Some(vec![-3.0, 0.0]),
            auto_restore: true,
            ..SavedHeadsetState::default()
        };
        let request = HeadsetStateStore::to_restore_request(DEVICE, &curve_only).unwrap();
        assert_eq!(request.equalizer_preset, None);
        assert_eq!(request.equalizer_curve, Some(vec![-3.0, 0.0]));
    }

    #[test]
    fn state_round_trips_through_disk() {
        let dir = temp_dir("headset-round-trip");
        let mut store = HeadsetStateStore::load(&dir).unwrap();
        assert!(store.all().is_empty(), "a missing file is an empty store");
        assert_eq!(store.path(), dir.join(HEADSET_STATE_FILE).as_path());

        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();
        store.set_auto_restore(DEVICE, true).unwrap();
        let curve = HeadsetSettingRequest {
            equalizer_curve: Some(vec![-6.0, 0.0, 3.5]),
            ..HeadsetSettingRequest::default()
        };
        store
            .record_applied("usb:1234:5678", &curve, NOW_MS + 2_000)
            .unwrap();
        assert!(store.path().exists());

        let reloaded = HeadsetStateStore::load(&dir).unwrap();
        assert_eq!(reloaded.path(), store.path());
        assert_eq!(reloaded.all(), store.all());

        let headset = reloaded
            .get(DEVICE)
            .expect("the headset survives a restart");
        assert_eq!(headset.sidetone, Some(3));
        assert_eq!(headset.inactive_time, Some(10));
        assert_eq!(headset.lights, Some(false));
        assert_eq!(headset.voice_prompts, Some(true));
        assert_eq!(headset.rotate_to_mute, Some(true));
        assert_eq!(headset.equalizer_preset, Some(2));
        assert_eq!(headset.updated_at_ms, NOW_MS);
        assert!(headset.auto_restore);

        let second = reloaded.get("usb:1234:5678").unwrap();
        assert_eq!(second.equalizer_curve, Some(vec![-6.0, 0.0, 3.5]));
        assert_eq!(second.equalizer_preset, None);
        assert!(!second.auto_restore);
        assert_eq!(second.updated_at_ms, NOW_MS + 2_000);

        let request = HeadsetStateStore::to_restore_request(DEVICE, headset)
            .expect("a restored headset still has its settings");
        assert_eq!(request.equalizer_preset, Some(2));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn disabled_restore_survives_a_restart() {
        let dir = temp_dir("headset-restore-off");
        let mut store = HeadsetStateStore::empty(&dir);
        store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap();
        assert!(
            HeadsetStateStore::to_restore_request(DEVICE, store.get(DEVICE).unwrap()).is_none(),
            "applying a setting does not enable restoration"
        );

        store.set_auto_restore(DEVICE, true).unwrap();
        store.set_auto_restore(DEVICE, false).unwrap();
        let reloaded = HeadsetStateStore::load(&dir).unwrap();
        let state = reloaded.get(DEVICE).unwrap();
        assert!(!state.auto_restore);
        assert!(
            HeadsetStateStore::to_restore_request(DEVICE, state).is_none(),
            "restoring stays off after a restart"
        );

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn corrupt_file_is_reported_and_empty_store_still_works() {
        let dir = temp_dir("headset-corrupt");
        fs::write(dir.join(HEADSET_STATE_FILE), b"{not json").unwrap();

        assert!(HeadsetStateStore::load(&dir).is_err());
        let store = HeadsetStateStore::empty(&dir);
        assert!(store.all().is_empty());
        assert_eq!(store.get(DEVICE), None);
        assert_eq!(store.path(), dir.join(HEADSET_STATE_FILE).as_path());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_skips_unusable_device_ids() {
        let dir = temp_dir("headset-filter");
        let json = r#"{"good:id":{"sidetone":2,"autoRestore":true,"updatedAtMs":5},"":{"sidetone":1,"autoRestore":false,"updatedAtMs":0},"bad\nid":{"sidetone":9,"autoRestore":false,"updatedAtMs":0}}"#;
        fs::write(dir.join(HEADSET_STATE_FILE), json).unwrap();

        let store = HeadsetStateStore::load(&dir).unwrap();
        assert_eq!(store.get("good:id").unwrap().sidetone, Some(2));
        assert!(store.get("good:id").unwrap().auto_restore);
        assert_eq!(store.get(""), None);
        assert_eq!(store.get("bad\nid"), None);
        assert_eq!(store.all().len(), 1);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn saved_state_serializes_with_camel_case_fields() {
        let state = SavedHeadsetState {
            sidetone: Some(1),
            inactive_time: Some(5),
            lights: Some(true),
            voice_prompts: Some(false),
            rotate_to_mute: Some(true),
            equalizer_preset: None,
            equalizer_curve: Some(vec![0.5]),
            auto_restore: true,
            updated_at_ms: NOW_MS,
            ..SavedHeadsetState::default()
        };
        let json = serde_json::to_value(&state).unwrap();

        assert_eq!(json["sidetone"].as_u64(), Some(1));
        assert_eq!(json["inactiveTime"].as_u64(), Some(5));
        assert_eq!(json["lights"].as_bool(), Some(true));
        assert_eq!(json["voicePrompts"].as_bool(), Some(false));
        assert_eq!(json["rotateToMute"].as_bool(), Some(true));
        assert!(json["equalizerPreset"].is_null());
        assert_eq!(json["equalizerCurve"][0].as_f64(), Some(0.5));
        assert_eq!(json["autoRestore"].as_bool(), Some(true));
        assert_eq!(json["updatedAtMs"].as_i64(), Some(NOW_MS));
        assert_eq!(
            serde_json::from_value::<SavedHeadsetState>(json).unwrap(),
            state
        );
    }

    #[test]
    fn a_failed_write_leaves_the_store_unchanged() {
        let dir = temp_dir("headset-failed-write");
        // A directory where the state file belongs makes the atomic replace fail.
        fs::create_dir_all(dir.join(HEADSET_STATE_FILE)).unwrap();
        let mut store = HeadsetStateStore::empty(&dir);

        let error = store
            .record_applied(DEVICE, &full_request(), NOW_MS)
            .unwrap_err();
        assert!(error.contains("headset_state.json"), "error was: {error}");
        assert_eq!(
            store.get(DEVICE),
            None,
            "a rejected write must not leave a phantom setting in memory"
        );

        assert!(store.set_auto_restore(DEVICE, true).is_err());
        assert_eq!(store.get(DEVICE), None);

        fs::remove_dir_all(&dir).ok();
    }
}
