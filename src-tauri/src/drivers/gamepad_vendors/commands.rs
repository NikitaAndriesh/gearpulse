//! Tauri IPC commands for vendor gamepad configuration (KeyLinker BLE, GameSir,
//! 8BitDo, BIGBIG WON ZKM, Flydigi).
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

#![allow(dead_code)]

use serde::{Deserialize, Serialize};

use super::eightbitdo::{
    self, EightBitDoConfig, EightBitDoDeviceInfo, EightBitDoPatch,
};
use super::flydigi::{self, FlydigiConfig, FlydigiDeviceInfo, FlydigiPatch};
use super::gamesir::{self, GameSirConfig, GameSirDeviceInfo, GameSirPatch};
use super::keylinker::{
    self, KeyLinkerBleCandidate, KeyLinkerConfig, KeyLinkerPatch, KeyLinkerWriteOutcome,
};
use super::safety::{self, SafetyGuardStatus};
use super::zkm::{self, ZkmConfig, ZkmDeviceInfo, ZkmPatch};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum VendorBrand {
    GameSir,
    EightBitDo,
    BigBigWonZkm,
    Flydigi,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct VendorScanSnapshot {
    pub safety: SafetyGuardStatus,
    pub gamesir: Vec<GameSirDeviceInfo>,
    pub eightbitdo: Vec<EightBitDoDeviceInfo>,
    pub zkm: Vec<ZkmDeviceInfo>,
    pub flydigi: Vec<FlydigiDeviceInfo>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "brand", content = "config", rename_all = "camelCase")]
pub enum HidVendorConfig {
    GameSir(GameSirConfig),
    EightBitDo(EightBitDoConfig),
    BigBigWonZkm(ZkmConfig),
    Flydigi(FlydigiConfig),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "brand", content = "patch", rename_all = "camelCase")]
pub enum HidVendorPatch {
    GameSir(GameSirPatch),
    EightBitDo(EightBitDoPatch),
    BigBigWonZkm(ZkmPatch),
    Flydigi(FlydigiPatch),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HidVendorWriteOutcome {
    pub previous: HidVendorConfig,
    pub applied: HidVendorConfig,
    pub verified: bool,
    pub mismatches: Vec<String>,
}

pub fn scan_vendor_gamepads_sync() -> Result<VendorScanSnapshot, String> {
    let api = crate::drivers::hid_context::current()?;
    let infos: Vec<hidapi::DeviceInfo> = api.device_list().cloned().collect();
    let safety = safety::check_safety_guard();
    Ok(VendorScanSnapshot {
        safety,
        gamesir: gamesir::discover_gamesir(&infos),
        eightbitdo: eightbitdo::discover_eightbitdo(&infos),
        zkm: zkm::discover_zkm(&infos),
        flydigi: flydigi::discover_flydigi(&infos),
    })
}

#[tauri::command]
pub async fn get_gamepad_vendor_safety_status() -> Result<SafetyGuardStatus, String> {
    tokio::task::spawn_blocking(safety::check_safety_guard)
        .await
        .map_err(|e| format!("Safety guard check failed: {e}"))
}

#[tauri::command]
pub async fn scan_vendor_gamepads() -> Result<VendorScanSnapshot, String> {
    tokio::task::spawn_blocking(scan_vendor_gamepads_sync)
        .await
        .map_err(|e| format!("Vendor gamepad scan failed: {e}"))?
}

#[tauri::command]
pub async fn scan_keylinker_ble(
    timeout_ms: Option<u64>,
) -> Result<Vec<KeyLinkerBleCandidate>, String> {
    let ms = timeout_ms.unwrap_or(4500);
    tokio::task::spawn_blocking(move || keylinker::ble::scan_keylinker_ble(ms))
        .await
        .map_err(|e| format!("KeyLinker BLE scan failed: {e}"))?
}

#[tauri::command]
pub async fn read_keylinker_config(address: String) -> Result<KeyLinkerConfig, String> {
    tokio::task::spawn_blocking(move || keylinker::ble::read_keylinker_config(&address))
        .await
        .map_err(|e| format!("KeyLinker BLE read failed: {e}"))?
}

#[tauri::command]
pub async fn apply_keylinker_patch(
    address: String,
    patch: KeyLinkerPatch,
) -> Result<KeyLinkerWriteOutcome, String> {
    tokio::task::spawn_blocking(move || keylinker::ble::apply_keylinker_patch(&address, &patch))
        .await
        .map_err(|e| format!("KeyLinker BLE write failed: {e}"))?
}

#[tauri::command]
pub async fn read_hid_vendor_config(
    brand: VendorBrand,
    path: String,
) -> Result<HidVendorConfig, String> {
    tokio::task::spawn_blocking(move || match brand {
        VendorBrand::GameSir => gamesir::read_gamesir_config(&path).map(HidVendorConfig::GameSir),
        VendorBrand::EightBitDo => {
            eightbitdo::read_eightbitdo_config(&path).map(HidVendorConfig::EightBitDo)
        }
        VendorBrand::BigBigWonZkm => {
            zkm::read_zkm_config(&path).map(HidVendorConfig::BigBigWonZkm)
        }
        VendorBrand::Flydigi => flydigi::read_flydigi_config(&path).map(HidVendorConfig::Flydigi),
    })
    .await
    .map_err(|e| format!("HID vendor read failed: {e}"))?
}

#[tauri::command]
pub async fn apply_hid_vendor_patch(
    path: String,
    payload: HidVendorPatch,
) -> Result<HidVendorWriteOutcome, String> {
    tokio::task::spawn_blocking(move || match payload {
        HidVendorPatch::GameSir(patch) => {
            let (prev, app, verified, mismatches) = gamesir::apply_gamesir_patch(&path, &patch)?;
            Ok(HidVendorWriteOutcome {
                previous: HidVendorConfig::GameSir(prev),
                applied: HidVendorConfig::GameSir(app),
                verified,
                mismatches,
            })
        }
        HidVendorPatch::EightBitDo(patch) => {
            let (prev, app, verified, mismatches) =
                eightbitdo::apply_eightbitdo_patch(&path, &patch)?;
            Ok(HidVendorWriteOutcome {
                previous: HidVendorConfig::EightBitDo(prev),
                applied: HidVendorConfig::EightBitDo(app),
                verified,
                mismatches,
            })
        }
        HidVendorPatch::BigBigWonZkm(patch) => {
            let (prev, app, verified, mismatches) = zkm::apply_zkm_patch(&path, &patch)?;
            Ok(HidVendorWriteOutcome {
                previous: HidVendorConfig::BigBigWonZkm(prev),
                applied: HidVendorConfig::BigBigWonZkm(app),
                verified,
                mismatches,
            })
        }
        HidVendorPatch::Flydigi(patch) => {
            let (prev, app, verified, mismatches) = flydigi::apply_flydigi_patch(&path, &patch)?;
            Ok(HidVendorWriteOutcome {
                previous: HidVendorConfig::Flydigi(prev),
                applied: HidVendorConfig::Flydigi(app),
                verified,
                mismatches,
            })
        }
    })
    .await
    .map_err(|e| format!("HID vendor write failed: {e}"))?
}

#[tauri::command]
pub async fn test_vendor_rumble(
    brand: VendorBrand,
    path: String,
    left: u8,
    right: u8,
    duration_ms: Option<u16>,
) -> Result<(), String> {
    let ms = duration_ms.unwrap_or(280);
    tokio::task::spawn_blocking(move || match brand {
        VendorBrand::GameSir => gamesir::test_gamesir_rumble(&path, left, right, ms),
        VendorBrand::Flydigi => flydigi::test_flydigi_rumble(&path, left, right, ms),
        VendorBrand::EightBitDo | VendorBrand::BigBigWonZkm => {
            Err("Volatile rumble test is not exposed on this vendor config interface".to_string())
        }
    })
    .await
    .map_err(|e| format!("Vendor rumble test failed: {e}"))?
}
