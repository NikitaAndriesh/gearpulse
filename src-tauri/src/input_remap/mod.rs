//! Universal keyboard tools:
//! - Read-only Windows Raw Input key tester (per-device VID:PID, scan code, VK, chatter, NKRO)
//! - Opt-in software remap / macro / layer-hold / sandboxed Rhai script engine.

pub mod config;
pub mod engine;
pub mod keycodes;
pub mod mouse;
pub mod script_runner;
pub mod win_backend;

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};

use serde::Serialize;
use tauri::{AppHandle, State};

use self::{
    config::{validate_and_normalize, InputRemapConfig, KillShortcut},
    script_runner::{compile_all, dry_run_script, ScriptTestResult},
    win_backend::{
        imp::{enumerate_raw_keyboards, enumerate_raw_mice, KeyTesterWorker, RemapRuntimeWorker},
        CaptureAllConfig, RawKeyboardInfo, RawMouseInfo,
    },
};

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RemapStatus {
    pub enabled: bool,
    pub active: bool,
    pub profile_count: usize,
    pub rule_count: usize,
    pub script_count: usize,
}

/// Holds the active read-only key tester Raw Input listener (stopped on close/exit).
pub struct KeyTesterManager {
    worker: Mutex<Option<KeyTesterWorker>>,
}

impl KeyTesterManager {
    pub fn new() -> Self {
        Self {
            worker: Mutex::new(None),
        }
    }

    pub fn start(&self, app: AppHandle) -> Result<(), String> {
        let mut guard = self.worker.lock().unwrap_or_else(|p| p.into_inner());
        if guard.is_some() {
            return Ok(());
        }
        *guard = Some(KeyTesterWorker::start(app)?);
        Ok(())
    }

    pub fn stop(&self) {
        if let Some(mut worker) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take() {
            worker.stop();
        }
    }

    pub fn set_capture_all(
        &self,
        config: Option<CaptureAllConfig>,
        kill_shortcut: KillShortcut,
    ) -> Result<(), String> {
        let guard = self.worker.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(worker) = guard.as_ref() {
            worker.set_capture_all(config, kill_shortcut)
        } else {
            Ok(())
        }
    }

    pub fn stop_capture_all(&self) {
        let guard = self.worker.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(worker) = guard.as_ref() {
            let _ = worker.set_capture_all(None, KillShortcut::default());
        }
    }
}

impl Default for KeyTesterManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for KeyTesterManager {
    fn drop(&mut self) {
        self.stop();
    }
}

/// Holds the opt-in software remap runtime. Always starts inactive unless `config.enabled`
/// was explicitly saved as `true` by the user. Stopped cleanly on app exit or kill shortcut.
pub struct InputRemapManager {
    config: Mutex<InputRemapConfig>,
    enabled_flag: Arc<AtomicBool>,
    worker: Mutex<Option<RemapRuntimeWorker>>,
}

impl InputRemapManager {
    pub fn new(mut initial: InputRemapConfig) -> Self {
        if validate_and_normalize(&mut initial).is_err() {
            initial = InputRemapConfig::default();
        }
        Self {
            enabled_flag: Arc::new(AtomicBool::new(false)),
            config: Mutex::new(initial),
            worker: Mutex::new(None),
        }
    }

    /// Starts the hook runtime if `config.enabled` is true (called on startup after setup).
    pub fn start_if_enabled(&self, app: &AppHandle) {
        let should_start = self
            .config
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .enabled;
        if should_start {
            if let Err(err) = self.set_enabled(app, true) {
                eprintln!("Could not start saved keyboard remap: {err}");
            }
        }
    }

    pub fn get_config(&self) -> InputRemapConfig {
        let mut cfg = self.config.lock().unwrap_or_else(|p| p.into_inner()).clone();
        // Sync with live kill-shortcut atomic in case Ctrl+Alt+Pause fired.
        if self.worker.lock().unwrap_or_else(|p| p.into_inner()).is_some() {
            cfg.enabled = self.enabled_flag.load(Ordering::SeqCst);
        }
        cfg
    }

    pub fn status(&self) -> RemapStatus {
        let cfg = self.get_config();
        let active = self.worker.lock().unwrap_or_else(|p| p.into_inner()).is_some()
            && self.enabled_flag.load(Ordering::SeqCst);
        let rule_count = cfg.profiles.iter().map(|p| p.rules.len()).sum();
        RemapStatus {
            enabled: cfg.enabled,
            active,
            profile_count: cfg.profiles.len(),
            rule_count,
            script_count: cfg.scripts.len(),
        }
    }

    pub fn save_config(
        &self,
        app: &AppHandle,
        mut next: InputRemapConfig,
    ) -> Result<InputRemapConfig, String> {
        validate_and_normalize(&mut next)?;
        let _ = compile_all(&next.scripts)?;
        let was_killed = self.worker.lock().unwrap_or_else(|p| p.into_inner()).is_some()
            && !self.enabled_flag.load(Ordering::SeqCst);
        if was_killed {
            // Re-enable cleanly if the user explicitly toggled enabled after a kill shortcut.
            self.stop();
        }

        {
            let mut guard = self.config.lock().unwrap_or_else(|p| p.into_inner());
            *guard = next.clone();
        }

        if next.enabled {
            let mut worker_guard = self.worker.lock().unwrap_or_else(|p| p.into_inner());
            if let Some(worker) = worker_guard.as_ref() {
                worker.update_config(next.clone());
            } else {
                self.enabled_flag.store(true, Ordering::SeqCst);
                *worker_guard = Some(RemapRuntimeWorker::start(
                    app.clone(),
                    next.clone(),
                    Arc::clone(&self.enabled_flag),
                )?);
            }
        } else {
            self.stop();
        }
        Ok(next)
    }

    pub fn set_enabled(&self, app: &AppHandle, enabled: bool) -> Result<InputRemapConfig, String> {
        let mut cfg = self.get_config();
        cfg.enabled = enabled;
        self.save_config(app, cfg)
    }

    pub fn stop(&self) {
        self.enabled_flag.store(false, Ordering::SeqCst);
        if let Some(mut worker) = self.worker.lock().unwrap_or_else(|p| p.into_inner()).take() {
            worker.stop();
        }
        if let Ok(mut cfg) = self.config.lock() {
            cfg.enabled = false;
        }
    }
}

impl Drop for InputRemapManager {
    fn drop(&mut self) {
        self.stop();
    }
}

#[tauri::command]
pub async fn list_raw_keyboards() -> Result<Vec<RawKeyboardInfo>, String> {
    tokio::task::spawn_blocking(enumerate_raw_keyboards)
        .await
        .map_err(|err| format!("Raw keyboard scan failed: {err}"))
}

#[tauri::command]
pub async fn list_raw_mice() -> Result<Vec<RawMouseInfo>, String> {
    tokio::task::spawn_blocking(enumerate_raw_mice)
        .await
        .map_err(|err| format!("Raw mouse scan failed: {err}"))
}

#[tauri::command]
pub fn start_key_tester(
    app: AppHandle,
    state: State<'_, crate::AppState>,
) -> Result<(), String> {
    state.key_tester.start(app)
}

#[tauri::command]
pub fn stop_key_tester(state: State<'_, crate::AppState>) -> Result<(), String> {
    state.key_tester.stop();
    Ok(())
}

#[tauri::command]
pub fn set_key_tester_capture_all(
    app: AppHandle,
    state: State<'_, crate::AppState>,
    config: Option<CaptureAllConfig>,
) -> Result<(), String> {
    let enabled = config.as_ref().is_some_and(|c| c.enabled);
    if enabled {
        state.key_tester.start(app)?;
    }
    let kill_shortcut = state.input_remap.get_config().kill_shortcut;
    state
        .key_tester
        .set_capture_all(if enabled { config } else { None }, kill_shortcut)
}

#[tauri::command]
pub fn get_remap_config(state: State<'_, crate::AppState>) -> Result<InputRemapConfig, String> {
    Ok(state.input_remap.get_config())
}

#[tauri::command]
pub fn get_remap_status(state: State<'_, crate::AppState>) -> Result<RemapStatus, String> {
    Ok(state.input_remap.status())
}

#[tauri::command]
pub fn save_remap_config(
    app: AppHandle,
    state: State<'_, crate::AppState>,
    config: InputRemapConfig,
) -> Result<InputRemapConfig, String> {
    let saved = state.input_remap.save_config(&app, config)?;
    let hub = state.settings();
    let widget = *state
        .widget_settings
        .lock()
        .expect("widget settings lock poisoned");
    crate::settings::save_with_remap(&state.app_data_dir, &hub, &widget, &saved)?;
    Ok(saved)
}

#[tauri::command]
pub fn set_remap_enabled(
    app: AppHandle,
    state: State<'_, crate::AppState>,
    enabled: bool,
) -> Result<RemapStatus, String> {
    let saved = state.input_remap.set_enabled(&app, enabled)?;
    let hub = state.settings();
    let widget = *state
        .widget_settings
        .lock()
        .expect("widget settings lock poisoned");
    crate::settings::save_with_remap(&state.app_data_dir, &hub, &widget, &saved)?;
    Ok(state.input_remap.status())
}

#[tauri::command]
pub async fn test_rhai_script(
    code: String,
    active_app: Option<String>,
    active_device: Option<String>,
) -> Result<ScriptTestResult, String> {
    let app = active_app.unwrap_or_default();
    let dev = active_device.unwrap_or_default();
    tokio::task::spawn_blocking(move || dry_run_script(&code, &app, &dev))
        .await
        .map_err(|err| format!("Script test task failed: {err}"))
}

#[cfg(all(test, windows))]
mod live_raw_keyboards {
    /// Prints what Raw Input reports on this PC (read-only).
    #[test]
    #[ignore]
    fn live_dump_raw_keyboards() {
        let list = super::enumerate_raw_keyboards();
        println!("{}", serde_json::to_string_pretty(&list).expect("json"));
    }
}
