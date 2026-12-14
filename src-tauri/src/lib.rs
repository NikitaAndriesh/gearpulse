mod audio_wasapi;
mod autostart;
mod battery_hub;
mod battery_intel;
mod device_db;
mod drivers;
mod feedback;
mod headset;
mod headset_state;
mod hid_bridge;
mod hid_dump;
mod hotkeys;
mod input_remap;
mod models;
mod settings;
mod taskbar_dock;
mod taskbar_flyout;
mod taskbar_render;
mod taskbar_widget;
mod tray;

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    path::PathBuf,
    sync::{
        atomic::{AtomicU8, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use tauri::{AppHandle, Emitter, Manager, State};
use tauri_plugin_notification::NotificationExt;
use tokio::sync::{Mutex as AsyncMutex, Notify};

use audio_wasapi::AudioSnapshot;
use battery_hub::{live_batteries, BatteryHistory, BatteryReading};
use battery_intel::{AliasStore, BatteryEstimate};
use device_db::DeviceDb;
use drivers::mouse_hidpp::{HidppMouseInfo, HidppMousePatch};
use headset_state::{HeadsetStateStore, SavedHeadsetState};
use hotkeys::{HotkeyAction, HotkeyManager};
use input_remap::{InputRemapManager, KeyTesterManager};
use models::{BatteryHistoryPoint, HeadsetSettingRequest, HubSettings, HubSnapshot};
use taskbar_flyout::FlyoutController;
use taskbar_widget::{
    TaskbarBatteryItem, TaskbarWidget, TaskbarWidgetHandlers, TaskbarWidgetOptions,
};

const AUTOSTART_APP_NAME: &str = "GearPulse";
const SNAPSHOT_CACHE_FILE: &str = "last_snapshot.json";

fn load_cached_snapshot(app_data_dir: &std::path::Path) -> HubSnapshot {
    let path = app_data_dir.join(SNAPSHOT_CACHE_FILE);
    fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<HubSnapshot>(&bytes).ok())
        .unwrap_or_default()
}

fn save_cached_snapshot(app_data_dir: &std::path::Path, snapshot: &HubSnapshot) {
    if snapshot.battery_devices.is_empty() && snapshot.headsets.is_empty() {
        return;
    }
    if let Ok(bytes) = serde_json::to_vec(snapshot) {
        let _ = settings::replace_file(&app_data_dir.join(SNAPSHOT_CACHE_FILE), &bytes);
    }
}

struct AppState {
    app_data_dir: PathBuf,
    settings: Mutex<HubSettings>,
    widget_settings: Mutex<settings::TaskbarWidgetSettings>,
    data: Mutex<HubData>,
    aliases: Mutex<AliasStore>,
    headset_states: Mutex<HeadsetStateStore>,
    restored_headsets: Mutex<HashSet<String>>,
    hotkeys: HotkeyManager,
    key_tester: KeyTesterManager,
    input_remap: InputRemapManager,
    #[cfg(windows)]
    wheel: Mutex<Option<audio_wasapi::wheel_volume::Binding>>,
    taskbar_widget: TaskbarWidget,
    flyout: FlyoutController,
    eq_cycle_index: AtomicU8,
    refresh_lock: AsyncMutex<()>,
    poll_schedule_changed: Notify,
}

struct HubData {
    snapshot: HubSnapshot,
    history: BatteryHistory,
    notified_devices: HashSet<String>,
}

impl AppState {
    fn settings(&self) -> HubSettings {
        *self.settings.lock().expect("hub settings lock poisoned")
    }
}

#[tauri::command]
fn get_hub_snapshot(state: State<'_, AppState>) -> Result<HubSnapshot, String> {
    Ok(state
        .data
        .lock()
        .expect("hub data lock poisoned")
        .snapshot
        .clone())
}

#[tauri::command]
async fn refresh_devices(app: AppHandle) -> Result<HubSnapshot, String> {
    Ok(refresh_devices_inner(&app).await)
}

#[tauri::command]
fn get_battery_history(
    state: State<'_, AppState>,
    device_key: String,
    limit: Option<usize>,
) -> Result<Vec<BatteryHistoryPoint>, String> {
    Ok(state
        .data
        .lock()
        .expect("hub data lock poisoned")
        .history
        .get(&device_key, limit))
}

#[tauri::command]
fn get_battery_estimate(
    state: State<'_, AppState>,
    device_key: String,
) -> Result<BatteryEstimate, String> {
    let points = state
        .data
        .lock()
        .expect("hub data lock poisoned")
        .history
        .get(&device_key, None);
    Ok(battery_intel::estimate_from_history(&points))
}

#[tauri::command]
fn set_device_alias(
    state: State<'_, AppState>,
    device_key: String,
    alias: String,
) -> Result<(), String> {
    let mut store = state.aliases.lock().expect("alias store lock poisoned");
    if alias.trim().is_empty() {
        store.remove(&device_key)
    } else {
        store.set(device_key, alias)
    }
}

#[tauri::command]
fn get_autostart_enabled() -> Result<bool, String> {
    autostart::is_autostart_enabled(AUTOSTART_APP_NAME)
}

#[tauri::command]
fn set_autostart_enabled(enabled: bool) -> Result<bool, String> {
    autostart::set_autostart_enabled(AUTOSTART_APP_NAME, enabled)?;
    autostart::is_autostart_enabled(AUTOSTART_APP_NAME)
}

#[tauri::command]
async fn collect_hid_dump() -> Result<String, String> {
    tokio::task::spawn_blocking(hid_dump::collect_hid_dump)
        .await
        .map_err(|error| format!("HID dump task failed: {error}"))?
}

#[tauri::command]
fn get_device_db(state: State<'_, AppState>) -> Result<DeviceDb, String> {
    Ok(device_db::load_effective_db(&state.app_data_dir))
}

#[tauri::command]
fn update_device_db_json(state: State<'_, AppState>, json_str: String) -> Result<DeviceDb, String> {
    device_db::save_overlay_db(&state.app_data_dir, &json_str)
}

#[tauri::command]
fn get_headset_states(
    state: State<'_, AppState>,
) -> Result<BTreeMap<String, SavedHeadsetState>, String> {
    Ok(state
        .headset_states
        .lock()
        .expect("headset state lock poisoned")
        .all())
}

#[tauri::command]
fn set_headset_auto_restore(
    state: State<'_, AppState>,
    device_id: String,
    enabled: bool,
) -> Result<SavedHeadsetState, String> {
    state
        .headset_states
        .lock()
        .expect("headset state lock poisoned")
        .set_auto_restore(&device_id, enabled)
}

#[tauri::command]
async fn scan_hidpp_mice() -> Result<Vec<HidppMouseInfo>, String> {
    tokio::task::spawn_blocking(drivers::mouse_hidpp::scan_hidpp_mice)
        .await
        .map_err(|error| format!("HID++ mouse scan failed: {error}"))?
}

#[tauri::command]
async fn apply_hidpp_mouse_patch(patch: HidppMousePatch) -> Result<HidppMouseInfo, String> {
    tokio::task::spawn_blocking(move || drivers::mouse_hidpp::apply_hidpp_mouse_patch(&patch))
        .await
        .map_err(|error| format!("HID++ mouse patch failed: {error}"))?
}

#[tauri::command]
async fn get_audio_state() -> Result<AudioSnapshot, String> {
    tokio::task::spawn_blocking(audio_wasapi::get_audio_state)
        .await
        .map_err(|error| format!("WASAPI audio query failed: {error}"))?
}

#[tauri::command]
async fn set_stereo_level(index: u32, level: f32) -> Result<AudioSnapshot, String> {
    tokio::task::spawn_blocking(move || audio_wasapi::set_stereo_level(index, level))
        .await
        .map_err(|error| error.to_string())?
}

#[tauri::command]
async fn set_master_volume(volume: f32, muted: bool) -> Result<AudioSnapshot, String> {
    tokio::task::spawn_blocking(move || audio_wasapi::set_master_volume(volume, muted))
        .await
        .map_err(|error| format!("WASAPI master volume failed: {error}"))?
}

#[tauri::command]
async fn set_mic_volume(
    device_id: String,
    volume: f32,
    muted: bool,
) -> Result<AudioSnapshot, String> {
    tokio::task::spawn_blocking(move || audio_wasapi::set_mic_volume(&device_id, volume, muted))
        .await
        .map_err(|error| format!("WASAPI mic volume failed: {error}"))?
}

#[tauri::command]
async fn set_app_volume(pid: u32, volume: f32, muted: bool) -> Result<AudioSnapshot, String> {
    tokio::task::spawn_blocking(move || audio_wasapi::set_app_volume(pid, volume, muted))
        .await
        .map_err(|error| format!("WASAPI app volume failed: {error}"))?
}

#[tauri::command]
fn toggle_battery_widget(app: AppHandle, state: State<'_, AppState>) -> Result<bool, String> {
    let next = !state.taskbar_widget.is_enabled();
    let updated = taskbar_flyout::set_widget_enabled(&app, next)?;
    Ok(updated.taskbar_widget_enabled)
}

#[tauri::command]
fn get_hotkeys_enabled(state: State<'_, AppState>) -> Result<bool, String> {
    Ok(state.hotkeys.is_enabled())
}

#[tauri::command]
fn set_hotkeys_enabled(
    app: AppHandle,
    state: State<'_, AppState>,
    enabled: bool,
) -> Result<bool, String> {
    if enabled {
        if !state.hotkeys.is_enabled() {
            start_hotkeys(&app, &state.hotkeys)?;
        }
    } else {
        state.hotkeys.stop();
    }
    Ok(state.hotkeys.is_enabled())
}

fn start_hotkeys(app: &AppHandle, manager: &HotkeyManager) -> Result<(), String> {
    let handle = app.clone();
    manager.start(move |action| {
        let app_handle = handle.clone();
        tauri::async_runtime::spawn(async move {
            handle_hotkey_action(&app_handle, action).await;
        });
    })
}

async fn handle_hotkey_action(app: &AppHandle, action: HotkeyAction) {
    match action {
        HotkeyAction::CycleHeadsetEq => {
            let state = app.state::<AppState>();
            let target = {
                let data = state.data.lock().expect("hub data lock poisoned");
                data.snapshot.headsets.first().map(|h| {
                    let count = h.equalizer_presets.len().max(1) as u8;
                    (h.id.clone(), count)
                })
            };
            if let Some((device_id, count)) = target {
                let next = state.eq_cycle_index.fetch_add(1, Ordering::Relaxed) % count;
                let req = HeadsetSettingRequest {
                    device_id: Some(device_id),
                    equalizer_preset: Some(next),
                    ..Default::default()
                };
                let _ = headset::apply_setting(&req).await;
            }
        }
        HotkeyAction::ToggleMicMute => {
            let _ = tokio::task::spawn_blocking(audio_wasapi::toggle_default_mic_mute).await;
        }
    }
}

#[tauri::command]
async fn apply_headset_setting(
    app: AppHandle,
    req: HeadsetSettingRequest,
) -> Result<HubSnapshot, String> {
    let state = app.state::<AppState>();
    let _refresh_guard = state.refresh_lock.lock().await;
    let result = headset::apply_setting(&req).await;
    if result.is_ok() {
        let target_id = req.device_id.clone().or_else(|| {
            state
                .data
                .lock()
                .expect("hub data lock poisoned")
                .snapshot
                .headsets
                .first()
                .map(|h| h.id.clone())
        });
        if let Some(device_id) = target_id {
            let now_ms = chrono::Utc::now().timestamp_millis();
            if let Err(error) = state
                .headset_states
                .lock()
                .expect("headset state lock poisoned")
                .record_applied(&device_id, &req, now_ms)
            {
                eprintln!("Could not persist headset state for {device_id}: {error}");
            }
        }
    }
    // Prefer the target's own readback. A full HID scan can block for over a
    // minute on unrelated drivers and will run on the normal polling schedule.
    if let (Some(id), Ok(Some(controls))) = (&req.device_id, &result) {
        let snapshot = {
            let mut data = state.data.lock().expect("hub data lock poisoned");
            data.snapshot.headset_controls.insert(id.clone(), controls.clone());
            data.snapshot.clone()
        };
        save_cached_snapshot(&state.app_data_dir, &snapshot);
        let _ = app.emit("hub-snapshot", &snapshot);
        return Ok(snapshot);
    }
    // Multiple settings can partially succeed, so publish the new state even on error.
    let snapshot = poll_devices(&app, &state).await;
    result.map(|_| snapshot)
}

#[tauri::command]
fn get_hub_settings(state: State<'_, AppState>) -> Result<HubSettings, String> {
    Ok(state.settings())
}

#[cfg(windows)]
fn start_wheel(app: AppHandle, reverse: bool) -> Result<audio_wasapi::wheel_volume::Binding, String> {
    audio_wasapi::wheel_volume::Binding::start(reverse, move |level| {
        let _ = app.emit("wheel-volume", level);
    })
}

#[tauri::command]
fn update_hub_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: HubSettings,
) -> Result<HubSettings, String> {
    let mut current = state.settings.lock().expect("hub settings lock poisoned");
    #[cfg(windows)]
    let binding = if settings.horizontal_wheel_volume && !current.horizontal_wheel_volume {
        Some(start_wheel(app, settings.reverse_wheel_volume)?)
    } else {
        None
    };
    let widget_settings = *state
        .widget_settings
        .lock()
        .expect("widget settings lock poisoned");
    settings::save_all(&state.app_data_dir, &settings, &widget_settings)?;
    #[cfg(windows)]
    if settings.horizontal_wheel_volume != current.horizontal_wheel_volume {
        *state.wheel.lock().expect("wheel lock poisoned") = binding;
    } else if settings.reverse_wheel_volume != current.reverse_wheel_volume {
        if let Some(active) = state.wheel.lock().expect("wheel lock poisoned").as_ref() {
            active.set_reverse(settings.reverse_wheel_volume);
        }
    }
    let interval_changed = current.poll_interval_sec != settings.poll_interval_sec;
    *current = settings;
    if interval_changed {
        state.poll_schedule_changed.notify_one();
    }
    Ok(settings)
}

async fn refresh_devices_inner(app: &AppHandle) -> HubSnapshot {
    let state = app.state::<AppState>();
    let _refresh_guard = state.refresh_lock.lock().await;
    poll_devices(app, &state).await
}

async fn poll_devices(app: &AppHandle, state: &AppState) -> HubSnapshot {
    // Run battery + headset scans in a single HidApi enumeration pass.
    let combined = tokio::task::spawn_blocking(drivers::scan_all_combined)
        .await
        .map_err(|error| format!("Native device scan task failed: {error}"))
        .and_then(|res| res);
    let mut snapshot = combined.unwrap_or_else(|error| HubSnapshot {
        errors: vec![error],
        ..HubSnapshot::default()
    });
    snapshot.updated_at_ms = chrono::Utc::now().timestamp_millis();
    if snapshot.battery_hub_available {
        let store = state.aliases.lock().expect("alias store lock poisoned");
        for dev in &mut snapshot.battery_devices {
            if let Some(alias) = store.get(&dev.key) {
                snapshot.device_models.insert(dev.key.clone(), dev.name.clone());
                dev.name = alias.to_owned();
            }
        }
    }
    if snapshot.headsetcontrol_available {
        // Auto-restore saved settings once whenever a headset newly appears online.
        let online_ids: HashSet<String> = snapshot
            .headsets
            .iter()
            .filter(|h| h.status == "success")
            .map(|h| h.id.clone())
            .collect();
        let mut to_restore = Vec::new();
        {
            let mut restored = state
                .restored_headsets
                .lock()
                .expect("restored headsets lock poisoned");
            restored.retain(|id| online_ids.contains(id));
            let saved = state
                .headset_states
                .lock()
                .expect("headset state lock poisoned");
            for id in &online_ids {
                if !restored.contains(id) {
                    if let Some(entry) = saved.get(id) {
                        if let Some(req) = HeadsetStateStore::to_restore_request(id, entry) {
                            to_restore.push((id.clone(), req));
                        }
                    }
                    restored.insert(id.clone());
                }
            }
        }
        for (id, req) in to_restore {
            if let Err(error) = headset::apply_setting(&req).await {
                eprintln!("Auto-restore failed for headset {id}: {error}");
            }
        }
    }

    let readings = live_batteries(&snapshot);
    let settings = state.settings();
    let mut poll_errors = Vec::new();
    {
        let mut data = state.data.lock().expect("hub data lock poisoned");
        if let Err(error) = data.history.record(&readings, snapshot.updated_at_ms) {
            poll_errors.push(format!("Could not write battery history: {error}"));
        }
        notify_low_batteries(
            app,
            &readings,
            settings,
            &mut data.notified_devices,
            &mut poll_errors,
        );
    }
    if let Err(error) = tray::update_tooltip(app, &readings) {
        poll_errors.push(format!("Could not update tray tooltip: {error}"));
    }
    let threshold = settings.low_battery_threshold;
    let taskbar_items = snapshot_to_taskbar_items(&snapshot, threshold);
    state.taskbar_widget.update(taskbar_items);
    snapshot.errors.extend(poll_errors);
    save_cached_snapshot(&state.app_data_dir, &snapshot);
    state.data.lock().expect("hub data lock poisoned").snapshot = snapshot.clone();
    if let Err(error) = app.emit("hub-snapshot", &snapshot) {
        eprintln!("Could not emit hub-snapshot: {error}");
    }
    snapshot
}

fn snapshot_to_taskbar_items(snapshot: &HubSnapshot, low_threshold: i32) -> Vec<TaskbarBatteryItem> {
    let readings = live_batteries(snapshot);
    readings
        .iter()
        .map(|r| {
            let kind = snapshot
                .battery_devices
                .iter()
                .find(|d| d.key == r.key)
                .map(|d| d.kind.clone())
                .unwrap_or_else(|| "headset".to_owned());
            TaskbarBatteryItem {
                kind,
                percent: r.percent,
                charging: r.charging,
                low: r.percent <= low_threshold && !r.charging,
            }
        })
        .collect()
}

fn notify_low_batteries(
    app: &AppHandle,
    readings: &[BatteryReading<'_>],
    settings: HubSettings,
    notified: &mut HashSet<String>,
    errors: &mut Vec<String>,
) {
    let threshold = settings.low_battery_threshold;
    for reading in readings {
        if reading.percent > threshold + 5 {
            notified.remove(reading.key);
        } else if settings.notifications_enabled
            && !reading.charging
            && reading.percent <= threshold
            && !notified.contains(reading.key)
        {
            let result = app
                .notification()
                .builder()
                .title("GearPulse")
                .body(format!(
                    "{} battery is low ({}%).",
                    reading.name, reading.percent
                ))
                .show();
            match result {
                Ok(()) => {
                    notified.insert(reading.key.to_owned());
                }
                Err(error) => {
                    errors.push(format!("Could not notify for {}: {error}", reading.name))
                }
            }
        }
    }
}

async fn poll_in_background(app: AppHandle) {
    let state = app.state::<AppState>();
    loop {
        refresh_devices_inner(&app).await;
        let interval = Duration::from_secs(state.settings().poll_interval_sec);
        let _ = tokio::time::timeout(interval, state.poll_schedule_changed.notified()).await;
    }
}

pub fn run() {
    // Release builds have no console: keep panics in %TEMP%\gearpulse-crash.log so a crash leaves a trace.
    let default_hook = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        use std::io::Write;
        let path = std::env::temp_dir().join("gearpulse-crash.log");
        if let Ok(mut file) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
            let thread = std::thread::current();
            let _ = writeln!(
                file,
                "[{:?}] thread '{}': {info}\n{}\n",
                std::time::SystemTime::now(),
                thread.name().unwrap_or("?"),
                std::backtrace::Backtrace::force_capture()
            );
        }
        default_hook(info);
    }));
    #[cfg(windows)]
    drivers::mouse_hidpp::prepare();
    tauri::Builder::default()
        .plugin(tauri_plugin_shell::init())
        .plugin(tauri_plugin_notification::init())
        .plugin(tauri_plugin_process::init())
        .manage(hid_bridge::HidBridgeState::new())
        .setup(|app| {
            // The updater panics on a missing/empty config, and only release builds carry one
            // (tauri.release.conf.json), so register it only when a pubkey and endpoint exist.
            let updater = app.config().plugins.0.get("updater");
            let has = |key: &str| {
                updater.and_then(|value| value.get(key)).is_some_and(|value| {
                    value.as_str().is_some_and(|s| !s.trim().is_empty())
                        || value.as_array().is_some_and(|a| !a.is_empty())
                })
            };
            if has("pubkey") && has("endpoints") {
                app.handle().plugin(tauri_plugin_updater::Builder::new().build())?;
            }
            let app_data_dir = app.path().app_data_dir()?;
            fs::create_dir_all(&app_data_dir)?;
            let (mut settings, widget_settings) = settings::load_all(&app_data_dir).unwrap_or_else(|error| {
                eprintln!("Could not load hub settings: {error}");
                (HubSettings::default(), settings::TaskbarWidgetSettings::default())
            });
            let history = BatteryHistory::load(&app_data_dir).unwrap_or_else(|error| {
                eprintln!("Could not load battery history: {error}");
                BatteryHistory::empty(&app_data_dir)
            });
            let aliases = AliasStore::load(&app_data_dir).unwrap_or_else(|error| {
                eprintln!("Could not load device aliases: {error}");
                AliasStore::empty(&app_data_dir)
            });
            let headset_states = HeadsetStateStore::load(&app_data_dir).unwrap_or_else(|error| {
                eprintln!("Could not load headset states: {error}");
                HeadsetStateStore::empty(&app_data_dir)
            });
            let hotkeys = HotkeyManager::new();
            if let Err(error) = start_hotkeys(app.handle(), &hotkeys) {
                eprintln!("Could not start global hotkeys: {error}");
            }
            let key_tester = KeyTesterManager::new();
            let remap_config = settings::load_remap(&app_data_dir).unwrap_or_else(|error| {
                eprintln!("Could not load keyboard remap settings: {error}");
                input_remap::config::InputRemapConfig::default()
            });
            let input_remap = InputRemapManager::new(remap_config);
            let cached_snapshot = load_cached_snapshot(&app_data_dir);
            // Optional ViGEm/HidHide remap: off by default; reverts leftover HidHide changes on start.
            app.manage(drivers::gamepad_remap::GamepadRemapManager::new(app_data_dir.clone()));
            let taskbar_widget = TaskbarWidget::new();
            taskbar_widget.set_visible(widget_settings.taskbar_widget_enabled);
            taskbar_widget.set_options(TaskbarWidgetOptions {
                background: widget_settings.taskbar_widget_background,
                compact: widget_settings.taskbar_widget_compact,
            });
            let click_handle = app.handle().clone();
            let enter_handle = app.handle().clone();
            let hover_handle = app.handle().clone();
            let leave_handle = app.handle().clone();
            let right_click_handle = app.handle().clone();
            if let Err(error) = taskbar_widget.start_with_handlers(TaskbarWidgetHandlers {
                on_click: Arc::new(move || {
                    taskbar_flyout::handle_strip_left_click(&click_handle);
                }),
                on_enter: Arc::new(move || {
                    taskbar_flyout::handle_strip_enter(&enter_handle);
                }),
                on_hover: Arc::new(move |anchor| {
                    taskbar_flyout::handle_strip_hover(&hover_handle, anchor);
                }),
                on_leave: Arc::new(move || {
                    taskbar_flyout::handle_strip_leave(&leave_handle);
                }),
                on_right_click: Arc::new(move |anchor| {
                    taskbar_flyout::handle_strip_right_click(&right_click_handle, anchor);
                }),
            }) {
                eprintln!("Could not start taskbar battery widget: {error}");
            }
            // Seed the taskbar strip immediately from cached snapshot so it shows
            // at launch without waiting for the first HID scan or main window open.
            let initial_items =
                snapshot_to_taskbar_items(&cached_snapshot, settings.low_battery_threshold);
            if !initial_items.is_empty() {
                taskbar_widget.update(initial_items);
            }
            let flyout = FlyoutController::new();
            flyout.set_flyout_on_hover(widget_settings.taskbar_widget_flyout_on_hover);
            #[cfg(windows)]
            let wheel = if settings.horizontal_wheel_volume {
                start_wheel(app.handle().clone(), settings.reverse_wheel_volume)
                    .map_err(|error| {
                        settings.horizontal_wheel_volume = false;
                        eprintln!("Could not start wheel volume: {error}");
                    })
                    .ok()
            } else {
                None
            };
            let initial_readings = live_batteries(&cached_snapshot);
            let initial_tooltip_needed = !initial_readings.is_empty();
            app.manage(AppState {
                app_data_dir,
                settings: Mutex::new(settings),
                widget_settings: Mutex::new(widget_settings),
                data: Mutex::new(HubData {
                    snapshot: cached_snapshot,
                    history,
                    notified_devices: HashSet::new(),
                }),
                aliases: Mutex::new(aliases),
                headset_states: Mutex::new(headset_states),
                restored_headsets: Mutex::new(HashSet::new()),
                hotkeys,
                key_tester,
                input_remap,
                #[cfg(windows)]
                wheel: Mutex::new(wheel),
                taskbar_widget,
                flyout,
                eq_cycle_index: AtomicU8::new(0),
                refresh_lock: AsyncMutex::new(()),
                poll_schedule_changed: Notify::new(),
            });
            tray::install(app.handle())?;
            if initial_tooltip_needed {
                let state = app.state::<AppState>();
                let data = state.data.lock().expect("hub data lock poisoned");
                let _ = tray::update_tooltip(app.handle(), &live_batteries(&data.snapshot));
            }
            taskbar_flyout::init_windows(app.handle());
            app.state::<AppState>().input_remap.start_if_enabled(app.handle());
            app.state::<drivers::gamepad_remap::GamepadRemapManager>().start_if_enabled();
            tauri::async_runtime::spawn(poll_in_background(app.handle().clone()));
            Ok(())
        })
        .on_window_event(tray::on_window_event)
        .invoke_handler(tauri::generate_handler![
            feedback::read_crash_report,
            feedback::acknowledge_crash_report,
            feedback::collect_diagnostics,
            get_hub_snapshot,
            refresh_devices,
            get_battery_history,
            get_battery_estimate,
            set_device_alias,
            get_autostart_enabled,
            set_autostart_enabled,
            collect_hid_dump,
            get_device_db,
            update_device_db_json,
            get_headset_states,
            set_headset_auto_restore,
            scan_hidpp_mice,
            apply_hidpp_mouse_patch,
            get_audio_state,
            set_master_volume,
            set_stereo_level,
            set_mic_volume,
            set_app_volume,
            toggle_battery_widget,
            taskbar_flyout::get_battery_widget_visible,
            taskbar_flyout::get_taskbar_widget_settings,
            taskbar_flyout::update_taskbar_widget_settings,
            taskbar_flyout::open_main_window,
            taskbar_flyout::hide_flyout,
            taskbar_flyout::hide_panel,
            taskbar_flyout::quit_app,
            taskbar_flyout::resize_flyout,
            taskbar_flyout::set_flyout_interacting,
            get_hotkeys_enabled,
            set_hotkeys_enabled,
            apply_headset_setting,
            get_hub_settings,
            update_hub_settings,
            hid_bridge::hid_bridge_command,
            input_remap::list_raw_keyboards,
            input_remap::list_raw_mice,
            input_remap::start_key_tester,
            input_remap::stop_key_tester,
            input_remap::set_key_tester_capture_all,
            input_remap::get_remap_config,
            input_remap::get_remap_status,
            input_remap::save_remap_config,
            input_remap::set_remap_enabled,
            input_remap::test_rhai_script,
            drivers::gamepad::commands::scan_gamepads,
            drivers::gamepad::commands::apply_gamepad_patch,
            drivers::gamepad::commands::set_gamepad_rumble,
            drivers::gamepad::commands::start_gamepad_stream,
            drivers::gamepad::commands::stop_gamepad_stream,
            drivers::gamepad::commands::set_gamepad_model_override,
            drivers::gamepad::commands::unlock_playstation_bt,
            drivers::gamepad_vendors::commands::get_gamepad_vendor_safety_status,
            drivers::gamepad_vendors::commands::scan_vendor_gamepads,
            drivers::gamepad_vendors::commands::scan_keylinker_ble,
            drivers::gamepad_vendors::commands::read_keylinker_config,
            drivers::gamepad_vendors::commands::apply_keylinker_patch,
            drivers::gamepad_vendors::commands::read_hid_vendor_config,
            drivers::gamepad_vendors::commands::apply_hid_vendor_patch,
            drivers::gamepad_vendors::commands::test_vendor_rumble,
            drivers::gamepad_remap::commands::get_gamepad_remap_status,
            drivers::gamepad_remap::commands::get_gamepad_remap_drivers,
            drivers::gamepad_remap::commands::list_gamepad_remap_devices,
            drivers::gamepad_remap::commands::get_gamepad_remap_config,
            drivers::gamepad_remap::commands::save_gamepad_remap_config,
            drivers::gamepad_remap::commands::set_gamepad_remap_enabled,
            drivers::gamepad_remap::commands::reset_hidhide_changes,
        ])
        .build(tauri::generate_context!())
        .expect("could not build GearPulse")
        .run(|app_handle, event| {
            if let tauri::RunEvent::Exit = event {
                let state = app_handle.state::<AppState>();
                state.key_tester.stop();
                state.input_remap.stop();
                if let Some(remap) = app_handle.try_state::<drivers::gamepad_remap::GamepadRemapManager>() {
                    remap.on_exit();
                }
            }
        });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cached_snapshot_seeds_taskbar_items_on_startup() {
        let snapshot: HubSnapshot = serde_json::from_str(
            r#"{
              "updatedAtMs": 1000,
              "batteryHubAvailable": true,
              "headsetcontrolAvailable": true,
              "errors": [],
              "batteryDevices": [
                {
                  "key": "mx-master-3s",
                  "name": "MX Master 3S",
                  "via": "Bolt",
                  "kind": "mouse",
                  "percent": 15,
                  "level": "low",
                  "detail": "",
                  "charging": false,
                  "asleep": false,
                  "connected": true,
                  "millivolts": 3700,
                  "graceSec": 60
                }
              ],
              "headsets": [
                {
                  "id": "0x046d:0x0af7",
                  "device": "PRO X 2",
                  "vendor": "Logitech",
                  "product": "PRO X 2",
                  "idVendor": "0x046d",
                  "idProduct": "0x0af7",
                  "status": "success",
                  "capabilities": [],
                  "capabilitiesStr": [],
                  "batteryStatus": "BATTERY_CHARGING",
                  "batteryLevel": 82,
                  "equalizerPresets": {}
                }
              ]
            }"#,
        )
        .unwrap();

        let items = snapshot_to_taskbar_items(&snapshot, 20);
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].kind, "mouse");
        assert_eq!(items[0].percent, 15);
        assert!(items[0].low);
        assert_eq!(items[1].kind, "headset");
        assert_eq!(items[1].percent, 82);
        assert!(items[1].charging);
        assert!(!items[1].low);
    }
}
