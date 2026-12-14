//! Optional system-level gamepad remap through ViGEmBus + HidHide (OFF by default).
//!
//! Safety guarantees:
//! - Zero bundled drivers and zero silent installs; users opt in explicitly and
//!   are directed to official signed ViGEmBus / LuminalVGBus / HidHide releases.
//! - HidHide modifications are persisted to `hidhide_journal.json` BEFORE writing
//!   to the driver, and ONLY GearPulse's own delta is reverted on toggle-off,
//!   "Reset HidHide changes", startup recovery after a crash, and app exit.

pub mod commands;
pub mod detect;
pub mod devices;
pub mod engine;
pub mod hidhide;
pub mod mapper;
pub mod profile;
pub mod virtual_pad;

use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering},
        Mutex,
    },
};

use self::{
    devices::RemapDeviceCandidate,
    engine::{EngineTelemetry, RemapWorker},
    hidhide::{
        apply_cloaking, current_exe_dos_path, delete_journal_file, journal_file_path, load_journal,
        revert_cloaking, HidHideBackend, HidHideJournal, RevertOutcome,
    },
    profile::{load_config, save_config, validate_and_normalize, GamepadRemapConfig},
};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemapStatusSnapshot {
    pub enabled: bool,
    pub running: bool,
    pub active_profile_id: String,
    pub active_device_name: Option<String>,
    pub frames_sent: u64,
    pub poll_rate_hz: u16,
    pub cloaked_instances: Vec<String>,
    pub pending_journal_revert: bool,
    pub last_error: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ResetHidHideResult {
    pub outcome: String,
    pub removed_whitelist_count: usize,
    pub removed_blacklist_count: usize,
    pub restored_active: Option<bool>,
    pub status: RemapStatusSnapshot,
}

/// Manages lifecycle, persistence, virtual controller worker, and HidHide revert guarantees.
pub struct GamepadRemapManager {
    app_data_dir: PathBuf,
    config: Mutex<GamepadRemapConfig>,
    worker: Mutex<Option<RemapWorker>>,
    last_error: Mutex<Option<String>>,
    pending_journal_revert: AtomicBool,
}

impl GamepadRemapManager {
    /// Initializes the manager and automatically attempts crash-recovery revert if a
    /// leftover `hidhide_journal.json` exists from an ungraceful exit.
    pub fn new(app_data_dir: PathBuf) -> Self {
        let config = load_config(&app_data_dir).unwrap_or_else(|err| {
            eprintln!("Could not load gamepad remap config: {err}");
            GamepadRemapConfig::default()
        });

        let jpath = journal_file_path(&app_data_dir);
        let mut pending = false;
        if let Ok(Some(journal)) = load_journal(&jpath) {
            if !journal.is_empty() {
                #[cfg(windows)]
                {
                    if let Err(err) = revert_cloaking(&hidhide::WinHidHideBackend, &jpath) {
                        eprintln!("Pending HidHide journal could not be reverted on startup: {err}");
                        pending = true;
                    }
                }
                #[cfg(not(windows))]
                {
                    let _ = delete_journal_file(&jpath);
                }
            } else {
                let _ = delete_journal_file(&jpath);
            }
        }

        Self {
            app_data_dir,
            config: Mutex::new(config),
            worker: Mutex::new(None),
            last_error: Mutex::new(None),
            pending_journal_revert: AtomicBool::new(pending),
        }
    }

    pub fn get_config(&self) -> GamepadRemapConfig {
        self.config.lock().unwrap_or_else(|p| p.into_inner()).clone()
    }

    pub fn save_config(&self, mut next: GamepadRemapConfig) -> Result<GamepadRemapConfig, String> {
        validate_and_normalize(&mut next)?;
        let active_profile = next
            .profiles
            .iter()
            .find(|p| p.id == next.active_profile_id)
            .cloned()
            .ok_or_else(|| "Active profile missing.".to_string())?;

        save_config(&self.app_data_dir, &next)?;
        {
            let mut guard = self.config.lock().unwrap_or_else(|p| p.into_inner());
            // Keep live runtime `enabled` authoritative; toggling runtime uses set_enabled().
            next.enabled = guard.enabled;
            *guard = next.clone();
        }

        if let Some(worker) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).as_ref() {
            worker.update_profile(active_profile);
        }

        Ok(next)
    }

    pub fn status(&self) -> RemapStatusSnapshot {
        let cfg = self.get_config();
        let telemetry: EngineTelemetry = self
            .worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .map(RemapWorker::telemetry)
            .unwrap_or_default();
        let running = self
            .worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(RemapWorker::is_running);

        let jpath = journal_file_path(&self.app_data_dir);
        let journal: HidHideJournal = load_journal(&jpath).ok().flatten().unwrap_or_default();
        let last_err = telemetry
            .last_error
            .or_else(|| self.last_error.lock().unwrap_or_else(|p| p.into_inner()).clone());

        RemapStatusSnapshot {
            enabled: cfg.enabled,
            running,
            active_profile_id: cfg.active_profile_id,
            active_device_name: telemetry.active_device_name,
            frames_sent: telemetry.frames_sent,
            poll_rate_hz: telemetry.poll_rate_hz,
            cloaked_instances: journal.added_blacklist_instances,
            pending_journal_revert: self.pending_journal_revert.load(Ordering::Relaxed),
            last_error: last_err,
        }
    }

    /// Enables or disables system-level virtual controller remapping.
    pub fn set_enabled(&self, enabled: bool) -> Result<RemapStatusSnapshot, String> {
        if !enabled {
            self.stop_and_revert();
            return Ok(self.status());
        }

        if self
            .worker
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .as_ref()
            .is_some_and(RemapWorker::is_running)
        {
            return Ok(self.status());
        }

        let drivers = detect::detect_drivers();
        if !drivers.virtual_bus_ready {
            let msg = "ViGEmBus or LuminalVGBus is not installed or not running. Install one of the official drivers first.";
            *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(msg.into());
            return Err(msg.into());
        }

        let cfg = self.get_config();
        let devices = devices::list_physical_devices()?;
        let selected = pick_source_device(&cfg, &devices).ok_or_else(|| {
            "No physical gamepad detected. Connect a controller before enabling system remap."
                .to_string()
        })?;
        let profile = cfg
            .profiles
            .iter()
            .find(|p| p.id == cfg.active_profile_id)
            .cloned()
            .ok_or_else(|| "No active remap profile found.".to_string())?;

        // Apply HidHide cloaking only for devices explicitly selected by the user.
        if cfg.use_hidhide && !cfg.cloak_instance_ids.is_empty() {
            if !drivers.hidhide_ready {
                let msg = "HidHide is not installed or accessible. Install HidHide or uncheck devices to hide.";
                *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(msg.into());
                return Err(msg.into());
            }
            #[cfg(windows)]
            {
                let exe_dos = current_exe_dos_path()?;
                let jpath = journal_file_path(&self.app_data_dir);
                let now_ms = chrono::Utc::now().timestamp_millis();
                apply_cloaking(
                    &hidhide::WinHidHideBackend,
                    &jpath,
                    &exe_dos,
                    &cfg.cloak_instance_ids,
                    now_ms,
                )?;
            }
        }

        match RemapWorker::start(&selected, profile) {
            Ok(worker) => {
                *self.worker.lock().unwrap_or_else(|p| p.into_inner()) = Some(worker);
                *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = None;
                self.pending_journal_revert.store(false, Ordering::Relaxed);
                let mut guard = self.config.lock().unwrap_or_else(|p| p.into_inner());
                guard.enabled = true;
                let _ = save_config(&self.app_data_dir, &guard);
                Ok(self.status())
            }
            Err(err) => {
                // Never leave HidHide cloaking active if virtual controller startup failed.
                self.revert_hidhide_best_effort();
                *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = Some(err.clone());
                Err(err)
            }
        }
    }

    /// Reverts recorded HidHide changes using an explicit backend (also used in unit tests).
    pub fn reset_hidhide_with_backend<B: HidHideBackend>(
        &self,
        backend: &B,
        force_clear_if_missing: bool,
    ) -> Result<ResetHidHideResult, String> {
        self.stop_worker_only();
        {
            let mut guard = self.config.lock().unwrap_or_else(|p| p.into_inner());
            guard.enabled = false;
            let _ = save_config(&self.app_data_dir, &guard);
        }
        let jpath = journal_file_path(&self.app_data_dir);
        match revert_cloaking(backend, &jpath) {
            Ok(RevertOutcome::NothingToRevert) => {
                self.pending_journal_revert.store(false, Ordering::Relaxed);
                Ok(ResetHidHideResult {
                    outcome: "nothing_to_revert".into(),
                    removed_whitelist_count: 0,
                    removed_blacklist_count: 0,
                    restored_active: None,
                    status: self.status(),
                })
            }
            Ok(RevertOutcome::Reverted {
                removed_whitelist_count,
                removed_blacklist_count,
                restored_active,
            }) => {
                self.pending_journal_revert.store(false, Ordering::Relaxed);
                *self.last_error.lock().unwrap_or_else(|p| p.into_inner()) = None;
                Ok(ResetHidHideResult {
                    outcome: "reverted".into(),
                    removed_whitelist_count,
                    removed_blacklist_count,
                    restored_active,
                    status: self.status(),
                })
            }
            Err(err) => {
                if force_clear_if_missing {
                    delete_journal_file(&jpath)?;
                    self.pending_journal_revert.store(false, Ordering::Relaxed);
                    Ok(ResetHidHideResult {
                        outcome: "cleared_stale_journal".into(),
                        removed_whitelist_count: 0,
                        removed_blacklist_count: 0,
                        restored_active: None,
                        status: self.status(),
                    })
                } else {
                    self.pending_journal_revert.store(true, Ordering::Relaxed);
                    Err(err)
                }
            }
        }
    }

    pub fn reset_hidhide_changes(
        &self,
        force_clear_if_missing: bool,
    ) -> Result<ResetHidHideResult, String> {
        #[cfg(windows)]
        {
            self.reset_hidhide_with_backend(&hidhide::WinHidHideBackend, force_clear_if_missing)
        }
        #[cfg(not(windows))]
        {
            let _ = force_clear_if_missing;
            let jpath = journal_file_path(&self.app_data_dir);
            let _ = delete_journal_file(&jpath);
            Ok(ResetHidHideResult {
                outcome: "nothing_to_revert".into(),
                removed_whitelist_count: 0,
                removed_blacklist_count: 0,
                restored_active: None,
                status: self.status(),
            })
        }
    }

    /// Starts only if the user explicitly opted into `start_on_launch` and `enabled`.
    pub fn start_if_enabled(&self) {
        let should = {
            let cfg = self.config.lock().unwrap_or_else(|p| p.into_inner());
            cfg.start_on_launch && cfg.enabled
        };
        if should {
            if let Err(err) = self.set_enabled(true) {
                eprintln!("Could not auto-start gamepad remap: {err}");
            }
        }
    }

    /// Called on Tauri `RunEvent::Exit` and `Drop` so no virtual pad or HidHide change leaks.
    pub fn on_exit(&self) {
        self.stop_and_revert();
    }

    fn stop_worker_only(&self) {
        if let Some(mut worker) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take() {
            worker.stop();
        }
    }

    fn revert_hidhide_best_effort(&self) {
        #[cfg(windows)]
        {
            let jpath = journal_file_path(&self.app_data_dir);
            match revert_cloaking(&hidhide::WinHidHideBackend, &jpath) {
                Ok(_) => self.pending_journal_revert.store(false, Ordering::Relaxed),
                Err(err) => {
                    eprintln!("Could not revert HidHide journal: {err}");
                    self.pending_journal_revert.store(true, Ordering::Relaxed);
                }
            }
        }
    }

    fn stop_and_revert(&self) {
        self.stop_worker_only();
        self.revert_hidhide_best_effort();
        let mut guard = self.config.lock().unwrap_or_else(|p| p.into_inner());
        guard.enabled = false;
    }
}

impl Drop for GamepadRemapManager {
    fn drop(&mut self) {
        self.on_exit();
    }
}

fn pick_source_device(
    cfg: &GamepadRemapConfig,
    devices: &[RemapDeviceCandidate],
) -> Option<RemapDeviceCandidate> {
    if let Some(wanted) = cfg.source_device_id.as_deref() {
        if let Some(found) = devices.iter().find(|d| d.id == wanted && !d.is_virtual_vigem) {
            return Some(found.clone());
        }
    }
    devices
        .iter()
        .find(|d| !d.is_virtual_vigem && d.hid_path.is_some())
        .or_else(|| devices.iter().find(|d| !d.is_virtual_vigem))
        .cloned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::gamepad_remap::hidhide::tests::MockHidHide;

    #[test]
    fn manager_boots_off_and_recovers_or_resets_journal_with_mock() {
        let dir = std::env::temp_dir().join("gearpulse-gpremap-mgr-test");
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let mgr = GamepadRemapManager::new(dir.clone());
        assert!(!mgr.status().enabled);
        assert!(!mgr.status().running);

        let mock = MockHidHide::default();
        let jpath = journal_file_path(&dir);
        apply_cloaking(
            &mock,
            &jpath,
            r"\Device\HarddiskVolume3\GearPulse.exe",
            &[r"HID\VID_054C&PID_0CE6\PAD".into()],
            10,
        )
        .unwrap();

        let res = mgr.reset_hidhide_with_backend(&mock, false).unwrap();
        assert_eq!(res.outcome, "reverted");
        assert_eq!(res.removed_blacklist_count, 1);
        assert_eq!(res.removed_whitelist_count, 1);
        assert_eq!(res.restored_active, Some(false));
        assert!(!jpath.exists());
    }
}
