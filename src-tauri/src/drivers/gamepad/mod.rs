//! Unified gamepad driver layer: detection, USB descriptor heuristics,
//! `devices-db.json` + `SDL_GameControllerDB` matching, PlayStation / Switch Pro / XInput
//! control, battery fusion, and on-demand live input streaming.

pub mod commands;
pub mod db_match;
pub mod gamecontroller_db;
pub mod live_stream;
pub mod playstation;
pub mod switch_pro;
pub mod xinput_win;

use std::collections::HashSet;
use std::path::Path;

use hidapi::{DeviceInfo, HidApi};
use serde::{Deserialize, Serialize};

use crate::device_db::{self, DeviceDb};
use crate::drivers::battery;
use crate::drivers::hid_context;
use crate::models::BatteryDevice;

/// Standardized button bitflags for `GamepadInputFrame.buttons`.
pub mod buttons {
    pub const A: u32 = 1 << 0;
    pub const B: u32 = 1 << 1;
    pub const X: u32 = 1 << 2;
    pub const Y: u32 = 1 << 3;
    pub const LB: u32 = 1 << 4;
    pub const RB: u32 = 1 << 5;
    pub const BACK: u32 = 1 << 6;
    pub const START: u32 = 1 << 7;
    pub const GUIDE: u32 = 1 << 8;
    pub const LS: u32 = 1 << 9;
    pub const RS: u32 = 1 << 10;
    pub const DPAD_UP: u32 = 1 << 11;
    pub const DPAD_DOWN: u32 = 1 << 12;
    pub const DPAD_LEFT: u32 = 1 << 13;
    pub const DPAD_RIGHT: u32 = 1 << 14;
    pub const TOUCHPAD: u32 = 1 << 15;
    pub const MUTE: u32 = 1 << 16;
    pub const PADDLE_1: u32 = 1 << 17;
    pub const PADDLE_2: u32 = 1 << 18;
    pub const PADDLE_3: u32 = 1 << 19;
    pub const PADDLE_4: u32 = 1 << 20;
    pub const FN_L: u32 = 1 << 21;
    pub const FN_R: u32 = 1 << 22;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GamepadFamily {
    Xbox360,
    XboxSeries,
    XboxElite2,
    DualShock4,
    DualSense,
    DualSenseEdge,
    SwitchPro,
    ManbaOne,
    GameSir,
    EightBitDo,
    Flydigi,
    BigBigWon,
    GenericXInput,
    GenericDInput,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum GamepadTransport {
    Usb,
    Dongle24G,
    Bluetooth,
    XInput,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadCapabilities {
    pub rumble: bool,
    pub impulse_triggers: bool,
    pub adaptive_triggers: bool,
    pub lightbar_rgb: bool,
    pub player_leds: bool,
    pub mute_led: bool,
    pub gyro: bool,
    pub touchpad: bool,
    pub back_paddles: u8,
    pub onboard_screen_config: bool,
    pub bt_unlock_required: bool,
    pub sdl_mapping_found: bool,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UsbDescriptorSummary {
    pub bcd_device: u16,
    pub manufacturer: Option<String>,
    pub product: Option<String>,
    pub serial: Option<String>,
    pub interface_count: u8,
    pub config_total_length: u16,
    pub b_interval_in: Option<u8>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadInfo {
    pub id: String,
    pub name: String,
    pub detected_model: String,
    pub brand: String,
    pub family: GamepadFamily,
    pub transport: GamepadTransport,
    pub via: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub xinput_slot: Option<u8>,
    pub hid_path: Option<String>,
    pub container_id: Option<String>,
    pub battery_key: Option<String>,
    pub battery_percent: Option<i32>,
    pub battery_level: Option<String>,
    pub charging: bool,
    pub connected: bool,
    pub clone_suspected: bool,
    pub model_override: Option<String>,
    pub suggested_models: Vec<String>,
    pub bt_full_report_unlocked: bool,
    pub polling_rate_hz: Option<f32>,
    pub capabilities: GamepadCapabilities,
    pub usb_descriptor: Option<UsbDescriptorSummary>,
}

#[derive(Clone, Copy, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TouchPoint {
    pub active: bool,
    pub id: u8,
    pub x: u16,
    pub y: u16,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GamepadInputFrame {
    pub device_id: String,
    pub timestamp_ms: u64,
    pub polling_rate_hz: f32,
    pub buttons: u32,
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
    pub left_trigger: f32,
    pub right_trigger: f32,
    pub gyro: Option<[f32; 3]>,
    pub accel: Option<[f32; 3]>,
    pub touchpad: Option<[TouchPoint; 2]>,
    pub raw_source: String,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AdaptiveTriggerEffect {
    pub mode: String,
    pub start_position: u8,
    pub end_position: u8,
    pub strength: u8,
    pub frequency: u8,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct GamepadPatch {
    pub device_id: String,
    pub lightbar_rgb: Option<[u8; 3]>,
    pub lightbar_brightness: Option<u8>,
    pub ds4_flash: Option<[u8; 2]>,
    pub player_leds: Option<u8>,
    pub mute_led: Option<u8>,
    pub left_trigger: Option<AdaptiveTriggerEffect>,
    pub right_trigger: Option<AdaptiveTriggerEffect>,
    pub unlock_bt_full_report: Option<bool>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RumbleRequest {
    pub device_id: String,
    pub left_motor: u8,
    pub right_motor: u8,
    #[serde(default)]
    pub left_trigger: u8,
    #[serde(default)]
    pub right_trigger: u8,
    #[serde(default = "default_rumble_duration_ms")]
    pub duration_ms: u16,
}

fn default_rumble_duration_ms() -> u16 {
    250
}

fn fnv1a_path_hash(path: &str) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in path.encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

fn is_gamepad_hid(info: &DeviceInfo) -> bool {
    info.usage_page() == 0x0001 && matches!(info.usage(), 0x0004 | 0x0005)
}

fn is_xinput_backed_hid(vid: u16, pid: u16) -> bool {
    if vid == 0x045E {
        return matches!(
            pid,
            0x028E | 0x02DD | 0x02EA | 0x02FD | 0x02E3 | 0x0B00 | 0x0B05 | 0x0B12 | 0x0B13
                | 0x0B20 | 0x0B22 | 0x0719
        );
    }
    false
}

fn normalize_name(s: &str) -> String {
    s.to_ascii_lowercase()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect()
}

/// Match an existing `BatteryDevice` from `controllers_bt` / `bluetooth_win` to avoid duplicate
/// Home cards and enrich `GamepadInfo` with live battery state.
pub fn find_matching_battery<'a>(
    vid: u16,
    pid: u16,
    hid_path: Option<&str>,
    container_id: Option<&str>,
    detected_model: &str,
    batteries: &'a [BatteryDevice],
) -> Option<&'a BatteryDevice> {
    if let Some(path) = hid_path {
        let hash = fnv1a_path_hash(path);
        let ps_key = format!("ps:{pid:04X}:{hash}");
        if let Some(found) = batteries.iter().find(|b| b.key == ps_key) {
            return Some(found);
        }
        let sw_key = format!("switchpro:{hash}");
        if let Some(found) = batteries.iter().find(|b| b.key == sw_key) {
            return Some(found);
        }
    }

    if let Some(cid) = container_id {
        let bt_key = format!("bt:{cid}");
        if let Some(found) = batteries.iter().find(|b| b.key.eq_ignore_ascii_case(&bt_key)) {
            return Some(found);
        }
    }

    let model_norm = normalize_name(detected_model);
    if model_norm.len() >= 4 {
        if let Some(found) = batteries.iter().find(|b| {
            b.kind.eq_ignore_ascii_case("controller") && {
                let bn = normalize_name(&b.name);
                bn == model_norm || (bn.len() >= 6 && (bn.contains(&model_norm) || model_norm.contains(&bn)))
            }
        }) {
            return Some(found);
        }
    }

    let _ = vid;
    None
}

fn scan_with_sources(
    app_data_dir: &Path,
    api: Option<&HidApi>,
    hid_infos: &[DeviceInfo],
    xinput_slots: &[xinput_win::XInputSlotInfo],
    usb_nodes: &[xinput_win::UsbGamepadNode],
    batteries: &[BatteryDevice],
) -> Vec<GamepadInfo> {
    let db: DeviceDb = device_db::load_effective_db(app_data_dir);
    let overrides = db_match::GamepadOverrideStore::load(app_data_dir);
    let mut results = Vec::new();
    let mut consumed_hid_paths = HashSet::new();
    let mut consumed_usb_indices = HashSet::new();

    // 1. Enumerate active XInput slots (`0..4`) first and correlate them with USB/BT descriptors.
    for slot_info in xinput_slots {
        let bt_xbox_hid = hid_infos.iter().find(|info| {
            is_gamepad_hid(info)
                && info.vendor_id() == 0x045E
                && playstation::is_bluetooth_info(info)
                && !consumed_hid_paths.contains(&info.path().to_string_lossy().to_string())
        });

        let usb_match = if bt_xbox_hid.is_some() {
            None
        } else {
            usb_nodes
                .iter()
                .enumerate()
                .find(|(idx, node)| {
                    !consumed_usb_indices.contains(idx)
                        && (node.vendor_id == 0x045E
                            || node.summary.product.as_deref() == Some("Controller"))
                })
        };

        let (vid, pid, usb_summary, container_id, is_bt, hid_path) =
            if let Some(hid) = bt_xbox_hid {
                let p = hid.path().to_string_lossy().to_string();
                consumed_hid_paths.insert(p.clone());
                (
                    hid.vendor_id(),
                    hid.product_id(),
                    None,
                    None,
                    true,
                    Some(p),
                )
            } else if let Some((idx, node)) = usb_match {
                consumed_usb_indices.insert(idx);
                (
                    node.vendor_id,
                    node.product_id,
                    Some(node.summary.clone()),
                    node.container_id.clone(),
                    false,
                    None,
                )
            } else {
                (0x045E, 0x028E, None, None, false, None)
            };

        // Mark any XInput-backed HID wrapper node with matching VID:PID as consumed so we don't double-list it.
        for info in hid_infos {
            if is_gamepad_hid(info) && info.vendor_id() == vid && info.product_id() == pid {
                consumed_hid_paths.insert(info.path().to_string_lossy().to_string());
            }
        }

        let mut matched = db_match::classify_controller(
            vid,
            pid,
            usb_summary.as_ref().and_then(|u| u.product.as_deref()),
            usb_summary.as_ref(),
            &db,
            is_bt,
            true,
        );

        let stable_id = if let Some(ref cid) = container_id {
            format!("xinput:{vid:04X}:{pid:04X}:{cid}")
        } else {
            format!("xinput:{vid:04X}:{pid:04X}:slot{}", slot_info.slot)
        };

        let override_val = overrides
            .get(&stable_id)
            .or_else(|| overrides.get(&format!("{vid:04X}:{pid:04X}")))
            .map(str::to_string);
        if let Some(ref ov) = override_val {
            db_match::apply_model_override(&mut matched, ov, is_bt);
        }

        let linked_bat = find_matching_battery(
            vid,
            pid,
            hid_path.as_deref(),
            container_id.as_deref(),
            &matched.detected_model,
            batteries,
        );

        let (battery_percent, charging, battery_level) = if let Some(bat) = linked_bat {
            (
                (bat.percent >= 0).then_some(bat.percent),
                bat.charging,
                (!bat.level.is_empty()).then(|| bat.level.clone()),
            )
        } else if slot_info.wired_power {
            (None, false, Some("Wired / 2.4G".to_string()))
        } else {
            (
                slot_info.battery_percent,
                slot_info.charging,
                Some(slot_info.battery_label.clone()),
            )
        };

        let polling_rate_hz = usb_summary
            .as_ref()
            .and_then(|u| u.b_interval_in)
            .and_then(|b| (b > 0).then(|| 1000.0 / f32::from(b)));

        let transport = if is_bt {
            GamepadTransport::Bluetooth
        } else if matched.family == GamepadFamily::ManbaOne {
            GamepadTransport::Dongle24G
        } else {
            GamepadTransport::XInput
        };
        let via = match transport {
            GamepadTransport::Bluetooth => "Bluetooth".to_string(),
            GamepadTransport::Dongle24G => format!("2.4 GHz / XInput {}", slot_info.slot + 1),
            _ => format!("XInput Slot {}", slot_info.slot + 1),
        };

        results.push(GamepadInfo {
            id: stable_id,
            name: override_val
                .clone()
                .unwrap_or_else(|| matched.detected_model.clone()),
            detected_model: matched.detected_model,
            brand: matched.brand,
            family: matched.family,
            transport,
            via,
            vendor_id: vid,
            product_id: pid,
            xinput_slot: Some(slot_info.slot),
            hid_path,
            container_id,
            battery_key: linked_bat.map(|b| b.key.clone()),
            battery_percent,
            battery_level,
            charging,
            connected: true,
            clone_suspected: matched.clone_suspected,
            model_override: override_val,
            suggested_models: matched.suggested_models,
            bt_full_report_unlocked: false,
            polling_rate_hz,
            capabilities: matched.capabilities,
            usb_descriptor: usb_summary,
        });
    }

    // 2. Enumerate non-XInput HID gamepads (PlayStation, Switch Pro, GameSir/8BitDo/Flydigi/Generic DInput).
    let mut seen_hid_units = HashSet::new();
    for info in hid_infos {
        if !is_gamepad_hid(info) {
            continue;
        }
        let vid = info.vendor_id();
        let pid = info.product_id();
        if db_match::is_forbidden_bootloader(vid, pid) {
            continue;
        }
        let path_str = info.path().to_string_lossy().to_string();
        if consumed_hid_paths.contains(&path_str) {
            continue;
        }
        if is_xinput_backed_hid(vid, pid) && !xinput_slots.is_empty() {
            continue;
        }

        let unit_key = (
            vid,
            pid,
            info.serial_number()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| path_str.clone()),
        );
        if !seen_hid_units.insert(unit_key) {
            continue;
        }

        let is_bt = playstation::is_bluetooth_info(info);
        let usb_summary = usb_nodes
            .iter()
            .find(|n| n.vendor_id == vid && n.product_id == pid)
            .map(|n| n.summary.clone());
        let container_id = usb_nodes
            .iter()
            .find(|n| n.vendor_id == vid && n.product_id == pid)
            .and_then(|n| n.container_id.clone());

        let mut matched = db_match::classify_controller(
            vid,
            pid,
            info.product_string(),
            usb_summary.as_ref(),
            &db,
            is_bt,
            false,
        );

        let stable_id = format!("hid:{vid:04X}:{pid:04X}:{}", fnv1a_path_hash(&path_str));
        let override_val = overrides
            .get(&stable_id)
            .or_else(|| overrides.get(&format!("{vid:04X}:{pid:04X}")))
            .map(str::to_string);
        if let Some(ref ov) = override_val {
            db_match::apply_model_override(&mut matched, ov, is_bt);
        }

        let linked_bat = find_matching_battery(
            vid,
            pid,
            Some(&path_str),
            container_id.as_deref(),
            &matched.detected_model,
            batteries,
        );

        let (battery_percent, charging, battery_level) = if let Some(bat) = linked_bat {
            (
                (bat.percent >= 0).then_some(bat.percent),
                bat.charging,
                (!bat.level.is_empty()).then(|| bat.level.clone()),
            )
        } else {
            (None, false, None)
        };

        let bt_unlocked = playstation::is_bt_unlocked(&stable_id);
        let transport = if is_bt {
            GamepadTransport::Bluetooth
        } else if pid == playstation::PID_DS4_ADAPTER {
            GamepadTransport::Dongle24G
        } else {
            GamepadTransport::Usb
        };
        let via = match transport {
            GamepadTransport::Bluetooth => "Bluetooth".to_string(),
            GamepadTransport::Dongle24G => "Wireless adapter".to_string(),
            _ => "USB".to_string(),
        };

        // DS4 USB adapter without an active pad shouldn't masquerade as connected unless battery probe saw it.
        let _ = api;
        results.push(GamepadInfo {
            id: stable_id,
            name: override_val
                .clone()
                .unwrap_or_else(|| matched.detected_model.clone()),
            detected_model: matched.detected_model,
            brand: matched.brand,
            family: matched.family,
            transport,
            via,
            vendor_id: vid,
            product_id: pid,
            xinput_slot: None,
            hid_path: Some(path_str),
            container_id,
            battery_key: linked_bat.map(|b| b.key.clone()),
            battery_percent,
            battery_level,
            charging,
            connected: true,
            clone_suspected: matched.clone_suspected,
            model_override: override_val,
            suggested_models: matched.suggested_models,
            bt_full_report_unlocked: bt_unlocked,
            polling_rate_hz: usb_summary
                .as_ref()
                .and_then(|u| u.b_interval_in)
                .and_then(|b| (b > 0).then(|| 1000.0 / f32::from(b))),
            capabilities: matched.capabilities,
            usb_descriptor: usb_summary,
        });
    }

    results
}

/// Scan all connected gamepads across XInput, USB descriptors, HID, and existing BatteryHub cards.
pub fn scan_gamepads(app_data_dir: &Path) -> Result<Vec<GamepadInfo>, String> {
    let api = hid_context::current()?;
    let infos: Vec<DeviceInfo> = api.device_list().cloned().collect();
    let xinput_slots = xinput_win::probe_xinput_slots();
    let usb_nodes = xinput_win::enumerate_usb_gamepads();
    let batteries = battery::scan_all_battery_devices().unwrap_or_default();

    Ok(scan_with_sources(
        app_data_dir,
        Some(&api),
        &infos,
        &xinput_slots,
        &usb_nodes,
        &batteries,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_dedupe_matches_bt_container_and_playstation_keys() {
        let batteries = vec![
            BatteryDevice {
                key: "ps:0CE6:12345".to_string(),
                name: "DualSense".to_string(),
                via: "Bluetooth".to_string(),
                kind: "controller".to_string(),
                percent: 75,
                level: "".to_string(),
                detail: String::new(),
                charging: false,
                asleep: false,
                connected: true,
                millivolts: 0,
                grace_sec: 0,
            },
            BatteryDevice {
                key: "bt:{AABBCCDD-0000-1111-2222-333344445555}".to_string(),
                name: "Xbox Wireless Controller".to_string(),
                via: "Bluetooth".to_string(),
                kind: "controller".to_string(),
                percent: 90,
                level: "".to_string(),
                detail: String::new(),
                charging: false,
                asleep: false,
                connected: true,
                millivolts: 0,
                grace_sec: 0,
            },
        ];

        let xbox = find_matching_battery(
            0x045E,
            0x0B13,
            None,
            Some("{AABBCCDD-0000-1111-2222-333344445555}"),
            "Xbox Wireless Controller",
            &batteries,
        );
        assert_eq!(xbox.map(|b| b.percent), Some(90));

        let ps = find_matching_battery(0x054C, 0x0CE6, None, None, "DualSense Wireless Controller", &batteries);
        assert_eq!(ps.map(|b| b.key.as_str()), Some("ps:0CE6:12345"));
    }

    #[test]
    fn scan_with_sources_fuses_manba_one_xinput_and_usb_descriptor() {
        let dir = std::env::temp_dir().join(format!("gearpulse-gp-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();

        let slots = vec![xinput_win::XInputSlotInfo {
            slot: 0,
            subtype: 1,
            battery_type: 1,
            battery_level: 3,
            battery_percent: Some(100),
            charging: false,
            wired_power: true,
            battery_label: "Wired".to_string(),
        }];
        let usb = vec![xinput_win::UsbGamepadNode {
            vendor_id: 0x045E,
            product_id: 0x028E,
            summary: UsbDescriptorSummary {
                bcd_device: 0x0110,
                manufacturer: Some(" ".to_string()),
                product: Some("Controller".to_string()),
                serial: None,
                interface_count: 1,
                config_total_length: 49,
                b_interval_in: Some(4),
            },
            container_id: Some("{95B76760-F6E6-11F1-B3B0-E86538EB3B6A}".to_string()),
            instance_id: None,
        }];

        let found = scan_with_sources(&dir, None, &[], &slots, &usb, &[]);
        assert_eq!(found.len(), 1);
        assert!(found[0].clone_suspected);
        assert_eq!(found[0].family, GamepadFamily::GenericXInput);
        assert_eq!(found[0].polling_rate_hz, Some(250.0));
        assert_eq!(found[0].battery_percent, None);

        // Now persist user override -> Manba One
        let mut store = db_match::GamepadOverrideStore::load(&dir);
        store
            .set(found[0].id.clone(), Some("Manba One".to_string()))
            .unwrap();
        let found2 = scan_with_sources(&dir, None, &[], &slots, &usb, &[]);
        assert_eq!(found2[0].family, GamepadFamily::ManbaOne);
        assert_eq!(found2[0].name, "Manba One");
        assert!(found2[0].capabilities.onboard_screen_config);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    #[ignore]
    fn live_manba_one_smoke_test() {
        let dir = std::env::temp_dir().join("gearpulse-live-manba");
        let _ = std::fs::create_dir_all(&dir);
        let pads = scan_gamepads(&dir).expect("scan_gamepads");
        println!("Detected gamepads: {pads:#?}");
        if let Some(slot) = pads.first().and_then(|p| p.xinput_slot) {
            let state = xinput_win::read_xinput_slot(slot);
            println!("Live XInput state: {state:#?}");
            // Short low-strength rumble pulse <= 0.5 s (250 ms at ~20% strength)
            xinput_win::set_xinput_rumble(slot, 45, 45).expect("xinput rumble start");
            std::thread::sleep(std::time::Duration::from_millis(250));
            xinput_win::set_xinput_rumble(slot, 0, 0).expect("xinput rumble stop");
        }
    }
}
