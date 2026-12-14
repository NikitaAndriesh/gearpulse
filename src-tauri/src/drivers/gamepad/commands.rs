//! Tauri v2 IPC commands for the unified gamepad subsystem.

use std::time::Duration;

use tauri::ipc::Channel;
use tauri::{AppHandle, Manager};

use super::{
    db_match, live_stream, playstation, scan_gamepads as scan_all, switch_pro, xinput_win,
    GamepadInfo, GamepadInputFrame, GamepadPatch, RumbleRequest,
};
use crate::drivers::hid_context;

fn app_data_dir(app: &AppHandle) -> Result<std::path::PathBuf, String> {
    app.path()
        .app_data_dir()
        .map_err(|e| format!("Could not resolve app data directory: {e}"))
}

fn find_gamepad(app_data_dir: &std::path::Path, device_id: &str) -> Result<GamepadInfo, String> {
    scan_all(app_data_dir)?
        .into_iter()
        .find(|gp| gp.id == device_id)
        .ok_or_else(|| format!("Gamepad {device_id} not found or disconnected"))
}

#[tauri::command]
pub async fn scan_gamepads(app: AppHandle) -> Result<Vec<GamepadInfo>, String> {
    let dir = app_data_dir(&app)?;
    tokio::task::spawn_blocking(move || scan_all(&dir))
        .await
        .map_err(|e| format!("Gamepad scan task failed: {e}"))?
}

#[tauri::command]
pub async fn apply_gamepad_patch(
    app: AppHandle,
    patch: GamepadPatch,
) -> Result<GamepadInfo, String> {
    let dir = app_data_dir(&app)?;
    tokio::task::spawn_blocking(move || {
        let target = find_gamepad(&dir, &patch.device_id)?;
        let api = hid_context::current()?;

        if target.vendor_id == playstation::SONY_VID {
            let hid_path = target
                .hid_path
                .as_deref()
                .ok_or_else(|| "PlayStation HID path unavailable".to_string())?;
            playstation::apply_playstation_patch(
                &api,
                &target.id,
                hid_path,
                target.product_id,
                &patch,
            )?;
        } else if target.vendor_id == switch_pro::NINTENDO_VID
            && target.product_id == switch_pro::SWITCH_PRO_PID
        {
            if let Some(leds) = patch.player_leds {
                let hid_path = target
                    .hid_path
                    .as_deref()
                    .ok_or_else(|| "Switch Pro HID path unavailable".to_string())?;
                switch_pro::set_switch_pro_player_leds(&api, hid_path, leds)?;
            }
        } else {
            return Err(format!(
                "{} does not support native lighting/trigger patches on this transport",
                target.name
            ));
        }

        find_gamepad(&dir, &patch.device_id)
    })
    .await
    .map_err(|e| format!("apply_gamepad_patch task failed: {e}"))?
}

#[tauri::command]
pub async fn set_gamepad_rumble(app: AppHandle, req: RumbleRequest) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    tokio::task::spawn_blocking(move || {
        let target = find_gamepad(&dir, &req.device_id)?;
        let duration_ms = req.duration_ms.min(2000);

        if let Some(slot) = target.xinput_slot {
            let has_main = req.left_motor > 0 || req.right_motor > 0;
            let has_triggers = req.left_trigger > 0 || req.right_trigger > 0;

            if has_triggers && target.capabilities.impulse_triggers {
                match xinput_win::set_wgi_impulse_triggers(
                    usize::from(slot),
                    req.left_motor,
                    req.right_motor,
                    req.left_trigger,
                    req.right_trigger,
                ) {
                    Ok(()) => {
                        if duration_ms > 0 {
                            std::thread::spawn(move || {
                                std::thread::sleep(Duration::from_millis(u64::from(duration_ms)));
                                let _ = xinput_win::set_wgi_impulse_triggers(
                                    usize::from(slot),
                                    0,
                                    0,
                                    0,
                                    0,
                                );
                                let _ = xinput_win::set_xinput_rumble(slot, 0, 0);
                            });
                        }
                        return Ok(());
                    }
                    Err(wgi_err) if !has_main => return Err(wgi_err),
                    Err(_) => {
                        // Fall through to XInput main motor rumble if main motors were requested too.
                    }
                }
            }

            xinput_win::set_xinput_rumble(slot, req.left_motor, req.right_motor)?;
            if duration_ms > 0 && has_main {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(u64::from(duration_ms)));
                    let _ = xinput_win::set_xinput_rumble(slot, 0, 0);
                });
            }
            return Ok(());
        }

        let api = hid_context::current()?;
        let hid_path = target
            .hid_path
            .clone()
            .ok_or_else(|| "No HID path available for rumble".to_string())?;
        let pid = target.product_id;
        let vid = target.vendor_id;
        let device_id = target.id.clone();

        if vid == playstation::SONY_VID {
            playstation::set_playstation_rumble(
                &api,
                &device_id,
                &hid_path,
                pid,
                req.left_motor,
                req.right_motor,
            )?;
            if duration_ms > 0 && (req.left_motor > 0 || req.right_motor > 0) {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(u64::from(duration_ms)));
                    if let Ok(api) = hid_context::current() {
                        let _ = playstation::set_playstation_rumble(
                            &api,
                            &device_id,
                            &hid_path,
                            pid,
                            0,
                            0,
                        );
                    }
                });
            }
            return Ok(());
        }

        if vid == switch_pro::NINTENDO_VID && pid == switch_pro::SWITCH_PRO_PID {
            switch_pro::set_switch_pro_rumble(&api, &hid_path, req.left_motor, req.right_motor)?;
            if duration_ms > 0 && (req.left_motor > 0 || req.right_motor > 0) {
                std::thread::spawn(move || {
                    std::thread::sleep(Duration::from_millis(u64::from(duration_ms)));
                    if let Ok(api) = hid_context::current() {
                        let _ = switch_pro::set_switch_pro_rumble(&api, &hid_path, 0, 0);
                    }
                });
            }
            return Ok(());
        }

        Err(format!("Rumble is not supported for {}", target.name))
    })
    .await
    .map_err(|e| format!("set_gamepad_rumble task failed: {e}"))?
}

#[tauri::command]
pub async fn start_gamepad_stream(
    app: AppHandle,
    device_id: String,
    channel: Channel<GamepadInputFrame>,
) -> Result<(), String> {
    let dir = app_data_dir(&app)?;
    let device = tokio::task::spawn_blocking(move || find_gamepad(&dir, &device_id))
        .await
        .map_err(|e| format!("Gamepad lookup failed: {e}"))??;
    live_stream::start_stream(device, channel)
}

#[tauri::command]
pub fn stop_gamepad_stream() -> Result<(), String> {
    live_stream::stop_stream();
    Ok(())
}

#[tauri::command]
pub async fn set_gamepad_model_override(
    app: AppHandle,
    device_id: String,
    model: Option<String>,
) -> Result<Vec<GamepadInfo>, String> {
    let dir = app_data_dir(&app)?;
    tokio::task::spawn_blocking(move || {
        let mut store = db_match::GamepadOverrideStore::load(&dir);
        store.set(device_id, model)?;
        scan_all(&dir)
    })
    .await
    .map_err(|e| format!("set_gamepad_model_override failed: {e}"))?
}

#[tauri::command]
pub async fn unlock_playstation_bt(
    app: AppHandle,
    device_id: String,
    confirm: bool,
) -> Result<GamepadInfo, String> {
    if !confirm {
        return Err("Explicit user confirmation is required to unlock DualSense Bluetooth 0x31 mode.".to_string());
    }
    let dir = app_data_dir(&app)?;
    tokio::task::spawn_blocking(move || {
        let target = find_gamepad(&dir, &device_id)?;
        if target.vendor_id != playstation::SONY_VID {
            return Err("Only PlayStation controllers support Bluetooth full-report unlock.".to_string());
        }
        let hid_path = target
            .hid_path
            .as_deref()
            .ok_or_else(|| "PlayStation HID path unavailable".to_string())?;
        let api = hid_context::current()?;
        playstation::unlock_dualsense_bt_full_reports(&api, &target.id, hid_path)?;
        find_gamepad(&dir, &device_id)
    })
    .await
    .map_err(|e| format!("unlock_playstation_bt failed: {e}"))?
}
