//! Tauri IPC commands for optional system-level gamepad remapping.

use super::{
    detect::RemapDriversStatus,
    devices::RemapDeviceCandidate,
    profile::GamepadRemapConfig,
    GamepadRemapManager, RemapStatusSnapshot, ResetHidHideResult,
};
use tauri::State;

#[tauri::command]
pub fn get_gamepad_remap_status(
    manager: State<'_, GamepadRemapManager>,
) -> Result<RemapStatusSnapshot, String> {
    Ok(manager.status())
}

#[tauri::command]
pub async fn get_gamepad_remap_drivers() -> Result<RemapDriversStatus, String> {
    tokio::task::spawn_blocking(super::detect::detect_drivers)
        .await
        .map_err(|e| format!("Driver detection task failed: {e}"))
}

#[tauri::command]
pub async fn list_gamepad_remap_devices() -> Result<Vec<RemapDeviceCandidate>, String> {
    tokio::task::spawn_blocking(super::devices::list_physical_devices)
        .await
        .map_err(|e| format!("Device enumeration task failed: {e}"))?
}

#[tauri::command]
pub fn get_gamepad_remap_config(
    manager: State<'_, GamepadRemapManager>,
) -> Result<GamepadRemapConfig, String> {
    Ok(manager.get_config())
}

#[tauri::command]
pub fn save_gamepad_remap_config(
    manager: State<'_, GamepadRemapManager>,
    config: GamepadRemapConfig,
) -> Result<GamepadRemapConfig, String> {
    manager.save_config(config)
}

#[tauri::command]
pub async fn set_gamepad_remap_enabled(
    manager: State<'_, GamepadRemapManager>,
    enabled: bool,
) -> Result<RemapStatusSnapshot, String> {
    manager.set_enabled(enabled)
}

#[tauri::command]
pub async fn reset_hidhide_changes(
    manager: State<'_, GamepadRemapManager>,
    force_clear_if_missing: Option<bool>,
) -> Result<ResetHidHideResult, String> {
    manager.reset_hidhide_changes(force_clear_if_missing.unwrap_or(false))
}
