//! Vendor gamepad protocols (KeyLinker BLE, GameSir, 8BitDo, BIGBIG WON, Flydigi).
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

#![allow(dead_code, unused_imports)]

pub mod commands;
pub mod eightbitdo;
pub mod flydigi;
pub mod gamesir;
pub mod keylinker;
pub mod safety;
pub mod zkm;

#[allow(unused_imports)]
pub use commands::{
    apply_hid_vendor_patch, apply_keylinker_patch, get_gamepad_vendor_safety_status,
    read_hid_vendor_config, read_keylinker_config, scan_keylinker_ble, scan_vendor_gamepads,
    test_vendor_rumble,
};
