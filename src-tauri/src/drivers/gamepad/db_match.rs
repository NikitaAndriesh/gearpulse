//! Device classification, `045E:028E` USB descriptor clone heuristic (e.g. Manba One),
//! `devices-db.json` matching, and persisted user `"this is my ..."` model overrides.

use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::{gamecontroller_db, GamepadCapabilities, GamepadFamily, UsbDescriptorSummary};
use crate::device_db::DeviceDb;
use crate::settings::replace_file;

const OVERRIDES_FILE: &str = "gamepad_overrides.json";

/// Manba One DFU bootloader (`L3` + USB-C) and other forbidden firmware-only VID:PIDs.
pub fn is_forbidden_bootloader(vid: u16, pid: u16) -> bool {
    vid == 0x8087 && pid == 0x1024
}

#[derive(Clone, Debug)]
pub struct MatchResult {
    pub detected_model: String,
    pub brand: String,
    pub family: GamepadFamily,
    pub clone_suspected: bool,
    pub suggested_models: Vec<String>,
    pub capabilities: GamepadCapabilities,
}

/// Inspect USB descriptors for `045E:028E` to distinguish genuine Microsoft Xbox 360 hardware
/// (`bcdDevice = 0x0114`, Microsoft manufacturer string, non-empty serial, 4 interfaces / 153 bytes)
/// from third-party/Chinese XInput pads & dongles (e.g. Manba One: `bcdDevice = 0x0110`,
/// blank `" "` manufacturer, no serial, 1 interface / 49 bytes).
pub fn is_045e_028e_clone(usb: &UsbDescriptorSummary) -> bool {
    let mfg = usb.manufacturer.as_deref().unwrap_or("").trim();
    let has_ms_mfg = mfg.to_ascii_lowercase().contains("microsoft");
    let has_serial = usb
        .serial
        .as_deref()
        .is_some_and(|s| !s.trim().is_empty());

    if usb.bcd_device == 0x0114 && has_ms_mfg && has_serial && usb.interface_count >= 3 {
        return false;
    }
    usb.bcd_device != 0x0114 || !has_ms_mfg || !has_serial || usb.interface_count <= 1
}

pub fn capabilities_for_family(
    family: GamepadFamily,
    is_bluetooth: bool,
    sdl_mapping_found: bool,
) -> GamepadCapabilities {
    match family {
        GamepadFamily::DualSense => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: true,
            lightbar_rgb: true,
            player_leds: true,
            mute_led: true,
            gyro: true,
            touchpad: true,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: is_bluetooth,
            sdl_mapping_found,
        },
        GamepadFamily::DualSenseEdge => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: true,
            lightbar_rgb: true,
            player_leds: true,
            mute_led: true,
            gyro: true,
            touchpad: true,
            back_paddles: 2,
            onboard_screen_config: false,
            bt_unlock_required: is_bluetooth,
            sdl_mapping_found,
        },
        GamepadFamily::DualShock4 => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: true,
            player_leds: false,
            mute_led: false,
            gyro: true,
            touchpad: true,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::SwitchPro => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: true,
            mute_led: false,
            gyro: true,
            touchpad: false,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::XboxSeries => GamepadCapabilities {
            rumble: true,
            impulse_triggers: true,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::XboxElite2 => GamepadCapabilities {
            rumble: true,
            impulse_triggers: true,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 4,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::Xbox360 => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::ManbaOne => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 4,
            onboard_screen_config: true,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::GameSir
        | GamepadFamily::EightBitDo
        | GamepadFamily::Flydigi
        | GamepadFamily::BigBigWon => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 2,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::GenericXInput => GamepadCapabilities {
            rumble: true,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
        GamepadFamily::GenericDInput => GamepadCapabilities {
            rumble: false,
            impulse_triggers: false,
            adaptive_triggers: false,
            lightbar_rgb: false,
            player_leds: false,
            mute_led: false,
            gyro: false,
            touchpad: false,
            back_paddles: 0,
            onboard_screen_config: false,
            bt_unlock_required: false,
            sdl_mapping_found,
        },
    }
}

pub fn classify_controller(
    vid: u16,
    pid: u16,
    product_hint: Option<&str>,
    usb: Option<&UsbDescriptorSummary>,
    db: &DeviceDb,
    is_bluetooth: bool,
    is_xinput: bool,
) -> MatchResult {
    let sdl_found = gamecontroller_db::lookup_by_vid_pid(vid, pid).is_some();

    // 1. Special handling for 045E:028E (Xbox 360 Wired vs Chinese XInput clones such as Manba One).
    if vid == 0x045E && pid == 0x028E {
        let clone = usb.map(is_045e_028e_clone).unwrap_or(true);
        let suggested = vec![
            "Manba One".to_string(),
            "EasySMX X10 / X20".to_string(),
            "Flydigi (XInput mode)".to_string(),
            "8BitDo (XInput mode)".to_string(),
            "GameSir (XInput mode)".to_string(),
            "Xbox 360 Controller (Genuine)".to_string(),
        ];
        if clone {
            return MatchResult {
                detected_model: "Third-Party XInput Controller".to_string(),
                brand: "Generic".to_string(),
                family: GamepadFamily::GenericXInput,
                clone_suspected: true,
                suggested_models: suggested,
                capabilities: capabilities_for_family(
                    GamepadFamily::GenericXInput,
                    is_bluetooth,
                    sdl_found,
                ),
            };
        }
        return MatchResult {
            detected_model: "Xbox 360 Controller".to_string(),
            brand: "Microsoft".to_string(),
            family: GamepadFamily::Xbox360,
            clone_suspected: false,
            suggested_models: suggested,
            capabilities: capabilities_for_family(GamepadFamily::Xbox360, is_bluetooth, sdl_found),
        };
    }

    // 2. Native PlayStation / Xbox / Switch VID:PID matching.
    let known = match (vid, pid) {
        (0x054C, 0x0CE6) => Some(("DualSense Wireless Controller", "Sony", GamepadFamily::DualSense)),
        (0x054C, 0x0DF2) => Some(("DualSense Edge Wireless Controller", "Sony", GamepadFamily::DualSenseEdge)),
        (0x054C, 0x05C4 | 0x09CC | 0x0BA0) => Some(("DualShock 4", "Sony", GamepadFamily::DualShock4)),
        (0x057E, 0x2009) => Some(("Nintendo Switch Pro Controller", "Nintendo", GamepadFamily::SwitchPro)),
        (0x045E, 0x0B00 | 0x0B05 | 0x0B22 | 0x02E3) => {
            Some(("Xbox Elite Wireless Controller Series 2", "Microsoft", GamepadFamily::XboxElite2))
        }
        (0x045E, 0x02DD | 0x02EA | 0x02FD | 0x0B12 | 0x0B13 | 0x0B20) => {
            Some(("Xbox Wireless Controller", "Microsoft", GamepadFamily::XboxSeries))
        }
        (0x045E, 0x0719) => Some(("Xbox 360 Wireless Receiver", "Microsoft", GamepadFamily::Xbox360)),
        _ => None,
    };

    if let Some((model, brand, family)) = known {
        let mut suggested = Vec::new();
        if family == GamepadFamily::SwitchPro {
            suggested.push("Nintendo Switch Pro Controller".to_string());
            suggested.push("Manba One (Switch mode)".to_string());
            suggested.push("GameSir (Switch mode)".to_string());
            suggested.push("8BitDo (Switch mode)".to_string());
        }
        return MatchResult {
            detected_model: model.to_string(),
            brand: brand.to_string(),
            family,
            clone_suspected: family == GamepadFamily::SwitchPro,
            suggested_models: suggested,
            capabilities: capabilities_for_family(family, is_bluetooth, sdl_found),
        };
    }

    // 3. Vendor ID family recognition + devices-db.json + SDL_GameControllerDB name.
    let db_entry = db.lookup(vid, pid);
    let sdl_name = gamecontroller_db::lookup_by_vid_pid(vid, pid).map(|m| m.name.as_str());
    let family = match vid {
        0x3537 => GamepadFamily::GameSir,
        0x2DC8 => GamepadFamily::EightBitDo,
        0x04B4 | 0x37D7 => GamepadFamily::Flydigi,
        0x413D | 0xE2B7 => GamepadFamily::BigBigWon,
        0x045E => GamepadFamily::XboxSeries,
        _ if is_xinput => GamepadFamily::GenericXInput,
        _ => GamepadFamily::GenericDInput,
    };

    let brand = db_entry
        .map(|e| e.brand.clone())
        .unwrap_or_else(|| match family {
            GamepadFamily::GameSir => "GameSir".to_string(),
            GamepadFamily::EightBitDo => "8BitDo".to_string(),
            GamepadFamily::Flydigi => "Flydigi".to_string(),
            GamepadFamily::BigBigWon => "BIGBIG WON".to_string(),
            _ => "Generic".to_string(),
        });

    let detected_model = db_entry
        .map(|e| e.name.clone())
        .or_else(|| sdl_name.map(str::to_string))
        .or_else(|| {
            product_hint
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
        })
        .unwrap_or_else(|| format!("Controller ({vid:04X}:{pid:04X})"));

    MatchResult {
        detected_model,
        brand,
        family,
        clone_suspected: false,
        suggested_models: Vec::new(),
        capabilities: capabilities_for_family(family, is_bluetooth, sdl_found),
    }
}

/// Apply a user-selected model override (e.g. `"Manba One"`) onto an auto-detected match.
pub fn apply_model_override(result: &mut MatchResult, model_override: &str, is_bluetooth: bool) {
    let trimmed = model_override.trim();
    if trimmed.is_empty() {
        return;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower.contains("manba") || lower.contains("mamba") {
        let is_switch = result.family == GamepadFamily::SwitchPro || lower.contains("switch");
        result.brand = "Manba".to_string();
        result.family = GamepadFamily::ManbaOne;
        let mut caps = capabilities_for_family(
            GamepadFamily::ManbaOne,
            is_bluetooth,
            result.capabilities.sdl_mapping_found,
        );
        if is_switch {
            caps.gyro = true;
            caps.player_leds = true;
        }
        result.capabilities = caps;
    } else if lower.contains("gamesir") {
        result.brand = "GameSir".to_string();
        result.family = GamepadFamily::GameSir;
    } else if lower.contains("8bitdo") {
        result.brand = "8BitDo".to_string();
        result.family = GamepadFamily::EightBitDo;
    } else if lower.contains("flydigi") {
        result.brand = "Flydigi".to_string();
        result.family = GamepadFamily::Flydigi;
    } else if lower.contains("bigbig") {
        result.brand = "BIGBIG WON".to_string();
        result.family = GamepadFamily::BigBigWon;
    } else if lower.contains("xbox 360") {
        result.brand = "Microsoft".to_string();
        result.family = GamepadFamily::Xbox360;
        result.clone_suspected = false;
    } else if lower.contains("elite") {
        result.brand = "Microsoft".to_string();
        result.family = GamepadFamily::XboxElite2;
    } else if lower.contains("xbox") {
        result.brand = "Microsoft".to_string();
        result.family = GamepadFamily::XboxSeries;
    }
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct OverridesDocument {
    overrides: BTreeMap<String, String>,
}

/// Persisted user model overrides (`<app_data_dir>/gamepad_overrides.json`).
pub struct GamepadOverrideStore {
    path: PathBuf,
    overrides: BTreeMap<String, String>,
}

impl GamepadOverrideStore {
    pub fn load(app_data_dir: &Path) -> Self {
        let path = app_data_dir.join(OVERRIDES_FILE);
        let overrides = match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice::<OverridesDocument>(&bytes)
                .map(|doc| doc.overrides)
                .unwrap_or_default(),
            Err(err) if err.kind() == io::ErrorKind::NotFound => BTreeMap::new(),
            Err(_) => BTreeMap::new(),
        };
        Self { path, overrides }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.overrides.get(key).map(String::as_str)
    }

    pub fn set(&mut self, key: String, model: Option<String>) -> Result<(), String> {
        match model.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            Some(clean) => {
                if clean.len() > 80 {
                    return Err("Model override must be at most 80 characters.".to_string());
                }
                self.overrides.insert(key, clean.to_string());
            }
            None => {
                self.overrides.remove(&key);
            }
        }
        let doc = OverridesDocument {
            overrides: self.overrides.clone(),
        };
        let bytes = serde_json::to_vec_pretty(&doc)
            .map_err(|e| format!("Failed to encode gamepad overrides: {e}"))?;
        if let Some(parent) = self.path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        replace_file(&self.path, &bytes)
            .map_err(|e| format!("Failed to write {}: {e}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn empty_db() -> DeviceDb {
        DeviceDb {
            version: 1,
            updated_at: "2026-12-13".to_string(),
            devices: Vec::new(),
        }
    }

    #[test]
    fn detects_manba_one_045e_028e_as_clone_and_genuine_360_as_microsoft() {
        let manba_usb = UsbDescriptorSummary {
            bcd_device: 0x0110,
            manufacturer: Some(" ".to_string()),
            product: Some("Controller".to_string()),
            serial: None,
            interface_count: 1,
            config_total_length: 49,
            b_interval_in: Some(4),
        };
        assert!(is_045e_028e_clone(&manba_usb));
        let matched = classify_controller(
            0x045E,
            0x028E,
            None,
            Some(&manba_usb),
            &empty_db(),
            false,
            true,
        );
        assert!(matched.clone_suspected);
        assert_eq!(matched.family, GamepadFamily::GenericXInput);
        assert!(matched.suggested_models.iter().any(|m| m == "Manba One"));

        let ms_usb = UsbDescriptorSummary {
            bcd_device: 0x0114,
            manufacturer: Some("©Microsoft Corporation".to_string()),
            product: Some("Controller".to_string()),
            serial: Some("1234ABCD".to_string()),
            interface_count: 4,
            config_total_length: 153,
            b_interval_in: Some(4),
        };
        assert!(!is_045e_028e_clone(&ms_usb));
        let ms_match = classify_controller(
            0x045E,
            0x028E,
            None,
            Some(&ms_usb),
            &empty_db(),
            false,
            true,
        );
        assert!(!ms_match.clone_suspected);
        assert_eq!(ms_match.family, GamepadFamily::Xbox360);
    }

    #[test]
    fn override_turns_clone_into_manba_one_with_paddles_and_screen() {
        let db = empty_db();
        let mut matched =
            classify_controller(0x045E, 0x028E, None, None, &db, false, true);
        apply_model_override(&mut matched, "Manba One", false);
        assert_eq!(matched.family, GamepadFamily::ManbaOne);
        assert_eq!(matched.brand, "Manba");
        assert_eq!(matched.capabilities.back_paddles, 4);
        assert!(matched.capabilities.onboard_screen_config);
    }

    #[test]
    fn dfu_bootloader_is_blocked() {
        assert!(is_forbidden_bootloader(0x8087, 0x1024));
        assert!(!is_forbidden_bootloader(0x045E, 0x028E));
    }
}
