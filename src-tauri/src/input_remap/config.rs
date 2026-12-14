//! Persistent configuration for the opt-in software keyboard remap, macros,
//! and Rhai scripts. Saved inside `settings.json` via `src-tauri/src/settings.rs`.

use serde::{Deserialize, Serialize};

use super::keycodes::{VK_PAUSE, VK_RWIN};
use super::mouse::{is_wheel_vk, MouseButton, VK_LBUTTON};

pub const MAX_PROFILES: usize = 64;
pub const MAX_RULES_PER_PROFILE: usize = 256;
pub const MAX_MACRO_STEPS: usize = 128;
pub const MAX_MACRO_STEP_DELAY_MS: u64 = 5_000;
pub const MAX_MACRO_TOTAL_DELAY_MS: u64 = 15_000;
pub const MAX_SCRIPTS: usize = 64;
pub const MAX_SCRIPT_BYTES: usize = 16 * 1024;
pub const DEFAULT_DOUBLE_TAP_MS: u32 = 300;
pub const DEFAULT_HOLD_MS: u32 = 400;
pub const MIN_TRIGGER_TIMING_MS: u32 = 100;
pub const MAX_TRIGGER_TIMING_MS: u32 = 2_000;
pub const MAX_MACRO_REPEAT: u32 = 100;
pub const MAX_WHEEL_NOTCHES: i32 = 20;
pub const MAX_MOUSE_MOVE: i32 = 2_000;

/// Top-level remap configuration persisted in `settings.json`.
///
/// `enabled` is ALWAYS `false` by default (strict opt-in).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct InputRemapConfig {
    pub enabled: bool,
    pub kill_shortcut: KillShortcut,
    pub profiles: Vec<RemapProfile>,
    pub scripts: Vec<RemapScript>,
}

impl Default for InputRemapConfig {
    fn default() -> Self {
        Self {
            enabled: false,
            kill_shortcut: KillShortcut::default(),
            profiles: Vec::new(),
            scripts: default_example_scripts(),
        }
    }
}

/// Global emergency kill shortcut that immediately stops all active remapping.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct KillShortcut {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub vk: u16,
}

impl Default for KillShortcut {
    fn default() -> Self {
        Self {
            ctrl: true,
            alt: true,
            shift: false,
            vk: VK_PAUSE,
        }
    }
}

/// A collection of remap rules scoped to an optional keyboard (`VID:PID`)
/// and/or foreground application executable (`code.exe`).
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct RemapProfile {
    pub id: String,
    pub name: String,
    pub enabled: bool,
    /// Optional uppercase `"VID:PID"` filter, e.g. `"1A2C:4FE8"`. `None` matches any keyboard.
    pub device_vid_pid: Option<String>,
    /// Optional lowercase `.exe` name filter, e.g. `"code.exe"`. `None` matches any app.
    pub app_exe: Option<String>,
    pub rules: Vec<RemapRule>,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct RemapRule {
    pub id: String,
    pub enabled: bool,
    pub trigger: KeyPattern,
    pub action: RemapAction,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct KeyPattern {
    pub vk: u16,
    pub scan_code: Option<u16>,
    pub extended: Option<bool>,
    pub label: String,
    /// Optional layer name (`None` or `"base"` means the default layer).
    pub layer: Option<String>,
    /// How the input must be used: plain press (default), double-tap, or long-press.
    pub mode: TriggerMode,
    /// Modifiers that must be held (hotkey chord). None required = matches regardless.
    pub modifiers: TriggerModifiers,
    /// Double-tap window or hold threshold in ms (`None` = default for the mode).
    pub timing_ms: Option<u32>,
}

impl KeyPattern {
    /// Effective double-tap window / hold threshold for this trigger.
    pub fn timing(&self) -> u32 {
        let fallback = match self.mode {
            TriggerMode::Hold => DEFAULT_HOLD_MS,
            TriggerMode::Press | TriggerMode::DoubleTap => DEFAULT_DOUBLE_TAP_MS,
        };
        self.timing_ms
            .unwrap_or(fallback)
            .clamp(MIN_TRIGGER_TIMING_MS, MAX_TRIGGER_TIMING_MS)
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum TriggerMode {
    #[default]
    Press,
    DoubleTap,
    Hold,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct TriggerModifiers {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
}

impl TriggerModifiers {
    pub fn any(self) -> bool {
        self.ctrl || self.alt || self.shift || self.win
    }

    pub fn count(self) -> u8 {
        u8::from(self.ctrl) + u8::from(self.alt) + u8::from(self.shift) + u8::from(self.win)
    }
}

/// How a macro action plays when its trigger fires.
#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum MacroPlayMode {
    #[default]
    Once,
    /// Plays `repeat_count` times.
    Repeat,
    /// Loops while the trigger stays held; stops on release.
    WhileHeld,
    /// First trigger starts looping, the next one stops it.
    Toggle,
}

fn default_repeat_count() -> u32 {
    1
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "camelCase")]
pub enum RemapAction {
    Key {
        vk: u16,
        scan_code: Option<u16>,
        extended: bool,
        label: String,
    },
    Combo {
        modifiers: Vec<u16>,
        vk: u16,
        scan_code: Option<u16>,
        extended: bool,
        label: String,
    },
    #[serde(rename_all = "camelCase")]
    Macro {
        steps: Vec<MacroStep>,
        #[serde(default)]
        play: MacroPlayMode,
        #[serde(default = "default_repeat_count")]
        repeat_count: u32,
    },
    #[serde(rename_all = "camelCase")]
    LayerHold {
        layer: String,
        tap_vk: Option<u16>,
        tap_scan_code: Option<u16>,
        tap_extended: bool,
        tap_label: Option<String>,
    },
    #[serde(rename_all = "camelCase")]
    Script {
        script_id: String,
    },
}

impl Default for RemapAction {
    fn default() -> Self {
        Self::Key {
            vk: VK_RWIN,
            scan_code: None,
            extended: true,
            label: "RWin".to_string(),
        }
    }
}

#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum MacroStep {
    KeyDown {
        vk: u16,
        scan_code: Option<u16>,
        extended: bool,
        label: String,
    },
    KeyUp {
        vk: u16,
        scan_code: Option<u16>,
        extended: bool,
        label: String,
    },
    KeyTap {
        vk: u16,
        scan_code: Option<u16>,
        extended: bool,
        label: String,
    },
    Delay {
        ms: u64,
    },
    Text {
        text: String,
    },
    MouseDown {
        button: MouseButton,
    },
    MouseUp {
        button: MouseButton,
    },
    MouseClick {
        button: MouseButton,
    },
    MouseDoubleClick {
        button: MouseButton,
    },
    /// Wheel scroll in notches (positive = up / right).
    Wheel {
        notches: i32,
        #[serde(default)]
        horizontal: bool,
    },
    /// Relative pointer move in pixels (subject to Windows pointer acceleration).
    MouseMove {
        dx: i32,
        dy: i32,
    },
}

#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct RemapScript {
    pub id: String,
    pub name: String,
    pub description: String,
    pub code: String,
}

/// Normalizes a `"VID:PID"` string into uppercase `"XXXX:YYYY"`, returning `None` for empty.
pub fn normalize_vid_pid(raw: Option<&str>) -> Result<Option<String>, String> {
    let Some(raw) = raw.map(str::trim).filter(|s| !s.is_empty()) else {
        return Ok(None);
    };
    let parts: Vec<&str> = raw.split(':').collect();
    if parts.len() != 2 {
        return Err(format!("Invalid VID:PID filter '{raw}'. Expected XXXX:YYYY."));
    }
    let parse_hex = |part: &str| -> Result<u16, String> {
        let cleaned = part.trim().trim_start_matches("0x").trim_start_matches("0X");
        if cleaned.is_empty() || cleaned.len() > 4 {
            return Err(format!("Invalid hex id '{part}' in '{raw}'."));
        }
        u16::from_str_radix(cleaned, 16)
            .map_err(|_| format!("Invalid hex id '{part}' in '{raw}'."))
    };
    let vid = parse_hex(parts[0])?;
    let pid = parse_hex(parts[1])?;
    Ok(Some(format!("{vid:04X}:{pid:04X}")))
}

/// Normalizes an executable filter (takes filename component, lowercases).
pub fn normalize_app_exe(raw: Option<&str>) -> Option<String> {
    let trimmed = raw?.trim();
    if trimmed.is_empty() {
        return None;
    }
    let file = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    if file.is_empty() {
        None
    } else {
        Some(file.to_ascii_lowercase())
    }
}

/// Normalizes and validates an `InputRemapConfig` before saving or activating.
pub fn validate_and_normalize(config: &mut InputRemapConfig) -> Result<(), String> {
    if config.profiles.len() > MAX_PROFILES {
        return Err(format!("Too many remap profiles (max {MAX_PROFILES})."));
    }
    if config.scripts.len() > MAX_SCRIPTS {
        return Err(format!("Too many scripts (max {MAX_SCRIPTS})."));
    }
    if config.kill_shortcut.vk == 0 {
        config.kill_shortcut = KillShortcut::default();
    }
    for script in &mut config.scripts {
        script.id = script.id.trim().to_string();
        script.name = script.name.trim().to_string();
        if script.id.is_empty() {
            return Err("Script id cannot be empty.".to_string());
        }
        if script.code.len() > MAX_SCRIPT_BYTES {
            return Err(format!(
                "Script '{}' exceeds {} bytes.",
                script.name, MAX_SCRIPT_BYTES
            ));
        }
    }
    for profile in &mut config.profiles {
        profile.id = profile.id.trim().to_string();
        profile.name = profile.name.trim().to_string();
        if profile.id.is_empty() {
            return Err("Profile id cannot be empty.".to_string());
        }
        profile.device_vid_pid = normalize_vid_pid(profile.device_vid_pid.as_deref())?;
        profile.app_exe = normalize_app_exe(profile.app_exe.as_deref());
        if profile.rules.len() > MAX_RULES_PER_PROFILE {
            return Err(format!(
                "Profile '{}' exceeds {} rules.",
                profile.name, MAX_RULES_PER_PROFILE
            ));
        }
        for rule in &mut profile.rules {
            if rule.trigger.vk == 0 {
                return Err("Rule trigger VK cannot be 0.".to_string());
            }
            if rule.trigger.vk > 0xFF && !is_wheel_vk(rule.trigger.vk) {
                return Err(format!("Unknown trigger code 0x{:X}.", rule.trigger.vk));
            }
            if is_unsafe_left_click_trigger(&rule.trigger) {
                return Err(
                    "Left mouse button can only be a trigger together with Ctrl, Alt, Shift or Win, \
                     so normal clicks always keep working."
                        .to_string(),
                );
            }
            if is_wheel_vk(rule.trigger.vk) {
                // A wheel notch has no hold or release timing.
                rule.trigger.mode = TriggerMode::Press;
            }
            rule.trigger.timing_ms = rule
                .trigger
                .timing_ms
                .map(|ms| ms.clamp(MIN_TRIGGER_TIMING_MS, MAX_TRIGGER_TIMING_MS));
            if let Some(layer) = rule.trigger.layer.as_mut() {
                let trimmed = layer.trim().to_string();
                if trimmed.is_empty() || trimmed.eq_ignore_ascii_case("base") {
                    rule.trigger.layer = None;
                } else {
                    *layer = trimmed;
                }
            }
            match &mut rule.action {
                RemapAction::Key { vk, .. } => {
                    if *vk == 0 {
                        return Err("Target key VK cannot be 0.".to_string());
                    }
                }
                RemapAction::Combo { modifiers, vk, .. } => {
                    if *vk == 0 {
                        return Err("Combo target key VK cannot be 0.".to_string());
                    }
                    if modifiers.len() > 6 {
                        return Err("Combo cannot contain more than 6 modifiers.".to_string());
                    }
                }
                RemapAction::Macro {
                    steps,
                    play,
                    repeat_count,
                } => {
                    if steps.len() > MAX_MACRO_STEPS {
                        return Err(format!(
                            "Macro cannot exceed {MAX_MACRO_STEPS} steps."
                        ));
                    }
                    if steps.is_empty() && matches!(play, MacroPlayMode::WhileHeld | MacroPlayMode::Toggle) {
                        return Err("A looping macro needs at least one step.".to_string());
                    }
                    *repeat_count = (*repeat_count).clamp(1, MAX_MACRO_REPEAT);
                    let mut total_delay = 0u64;
                    for step in steps {
                        match step {
                            MacroStep::Delay { ms } => {
                                *ms = (*ms).min(MAX_MACRO_STEP_DELAY_MS);
                                total_delay = total_delay.saturating_add(*ms);
                            }
                            MacroStep::Wheel { notches, .. } => {
                                *notches = (*notches).clamp(-MAX_WHEEL_NOTCHES, MAX_WHEEL_NOTCHES);
                            }
                            MacroStep::MouseMove { dx, dy } => {
                                *dx = (*dx).clamp(-MAX_MOUSE_MOVE, MAX_MOUSE_MOVE);
                                *dy = (*dy).clamp(-MAX_MOUSE_MOVE, MAX_MOUSE_MOVE);
                            }
                            _ => {}
                        }
                    }
                    if total_delay > MAX_MACRO_TOTAL_DELAY_MS {
                        return Err(format!(
                            "Macro total delay ({total_delay} ms) exceeds {MAX_MACRO_TOTAL_DELAY_MS} ms."
                        ));
                    }
                }
                RemapAction::LayerHold { layer, .. } => {
                    let trimmed = layer.trim().to_string();
                    if trimmed.is_empty() {
                        return Err("Layer-hold target layer cannot be empty.".to_string());
                    }
                    *layer = trimmed;
                }
                RemapAction::Script { script_id } => {
                    let trimmed = script_id.trim().to_string();
                    if trimmed.is_empty() {
                        return Err("Script action must reference a script id.".to_string());
                    }
                    *script_id = trimmed;
                }
            }
        }
    }
    Ok(())
}

/// Left click may only be swallowed by a rule that also requires a modifier.
pub fn is_unsafe_left_click_trigger(trigger: &KeyPattern) -> bool {
    trigger.vk == VK_LBUTTON && !trigger.modifiers.any()
}

pub fn default_example_scripts() -> Vec<RemapScript> {
    vec![
        RemapScript {
            id: "example-iso-stamp".to_string(),
            name: "Type Signature / Snippet".to_string(),
            description: "Logs active app/device and types a quick snippet.".to_string(),
            code: r#"// Runs in a sandboxed Rhai worker (off the hook thread).
let app = active_app();
log("Triggered in app: " + app);
type_text("[GearPulse] ");
tap("Tab");
"#
            .to_string(),
        },
        RemapScript {
            id: "example-app-aware".to_string(),
            name: "App-Aware Shortcut".to_string(),
            description: "Sends Ctrl+Shift+P in VS Code, or F13 elsewhere.".to_string(),
            code: r#"if active_app() == "code.exe" {
    combo("Ctrl+Shift+P");
} else {
    tap("F13");
}
"#
            .to_string(),
        },
        RemapScript {
            id: "example-media-burst".to_string(),
            name: "Delayed Macro Sequence".to_string(),
            description: "Demonstrates combo + bounded sleep_ms + tap.".to_string(),
            code: r#"combo("Ctrl+C");
sleep_ms(40);
combo("Ctrl+V");
"#
            .to_string(),
        },
        RemapScript {
            id: "example-mouse-burst".to_string(),
            name: "Mouse Click Burst".to_string(),
            description: "Clicks three times, then scrolls down two notches.".to_string(),
            code: r#"for i in 0..3 {
    click("left");
    sleep(30);
}
scroll(-2);
"#
            .to_string(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_is_opt_in_disabled() {
        let cfg = InputRemapConfig::default();
        assert!(!cfg.enabled);
        assert!(cfg.kill_shortcut.ctrl);
        assert!(cfg.kill_shortcut.alt);
        assert_eq!(cfg.kill_shortcut.vk, VK_PAUSE);
        assert!(!cfg.scripts.is_empty());
    }

    #[test]
    fn vid_pid_and_exe_normalization() {
        assert_eq!(
            normalize_vid_pid(Some("0x1a2c:0x4fe8")).unwrap().as_deref(),
            Some("1A2C:4FE8")
        );
        assert_eq!(normalize_vid_pid(Some("  ")).unwrap(), None);
        assert!(normalize_vid_pid(Some("1A2C")).is_err());
        assert_eq!(
            normalize_app_exe(Some("C:\\Program Files\\Microsoft VS Code\\Code.exe")).as_deref(),
            Some("code.exe")
        );
    }

    #[test]
    fn rejects_excessive_macro_delay() {
        let mut cfg = InputRemapConfig {
            enabled: false,
            profiles: vec![RemapProfile {
                id: "p1".into(),
                name: "Test".into(),
                enabled: true,
                device_vid_pid: Some("1a2c:4fe8".into()),
                app_exe: None,
                rules: vec![RemapRule {
                    id: "r1".into(),
                    enabled: true,
                    trigger: KeyPattern {
                        vk: 0x7C,
                        scan_code: None,
                        extended: None,
                        label: "F13".into(),
                        layer: None,
                        ..Default::default()
                    },
                    action: RemapAction::Macro {
                        steps: vec![
                            MacroStep::Delay { ms: 5_000 },
                            MacroStep::Delay { ms: 5_000 },
                            MacroStep::Delay { ms: 5_000 },
                            MacroStep::Delay { ms: 100 },
                        ],
                        play: MacroPlayMode::Once,
                        repeat_count: 1,
                    },
                }],
            }],
            ..Default::default()
        };
        assert!(validate_and_normalize(&mut cfg).is_err());
    }

    /// A settings.json written before triggers / mouse / play modes existed.
    const LEGACY_JSON: &str = r#"{
        "enabled": true,
        "killShortcut": { "ctrl": true, "alt": true, "shift": false, "vk": 19 },
        "profiles": [{
            "id": "p1", "name": "Old", "enabled": true,
            "deviceVidPid": null, "appExe": null,
            "rules": [
                { "id": "r1", "enabled": true,
                  "trigger": { "vk": 20, "scanCode": null, "extended": null, "label": "CapsLock", "layer": null },
                  "action": { "type": "macro", "steps": [
                      { "kind": "keyTap", "vk": 65, "scanCode": null, "extended": false, "label": "A" },
                      { "kind": "delay", "ms": 40 },
                      { "kind": "text", "text": "hi" }
                  ] } }
            ]
        }],
        "scripts": []
    }"#;

    #[test]
    fn legacy_config_loads_with_new_defaults() {
        let mut cfg: InputRemapConfig = serde_json::from_str(LEGACY_JSON).expect("legacy json");
        validate_and_normalize(&mut cfg).expect("legacy config stays valid");
        let rule = &cfg.profiles[0].rules[0];
        assert_eq!(rule.trigger.mode, TriggerMode::Press);
        assert!(!rule.trigger.modifiers.any());
        assert_eq!(rule.trigger.timing_ms, None);
        match &rule.action {
            RemapAction::Macro { steps, play, repeat_count } => {
                assert_eq!(steps.len(), 3);
                assert_eq!(*play, MacroPlayMode::Once);
                assert_eq!(*repeat_count, 1);
            }
            other => panic!("unexpected action {other:?}"),
        }
    }

    #[test]
    fn mouse_steps_and_triggers_round_trip_through_json() {
        let action = RemapAction::Macro {
            steps: vec![
                MacroStep::MouseClick { button: MouseButton::X2 },
                MacroStep::MouseDoubleClick { button: MouseButton::Left },
                MacroStep::MouseDown { button: MouseButton::Right },
                MacroStep::MouseUp { button: MouseButton::Right },
                MacroStep::Wheel { notches: -3, horizontal: false },
                MacroStep::MouseMove { dx: 10, dy: -4 },
            ],
            play: MacroPlayMode::WhileHeld,
            repeat_count: 1,
        };
        let json = serde_json::to_value(&action).expect("serialize");
        assert_eq!(json["type"], "macro");
        assert_eq!(json["play"], "whileHeld");
        assert_eq!(json["repeatCount"], 1);
        assert_eq!(json["steps"][0], serde_json::json!({ "kind": "mouseClick", "button": "x2" }));
        assert_eq!(
            json["steps"][4],
            serde_json::json!({ "kind": "wheel", "notches": -3, "horizontal": false })
        );
        assert_eq!(json["steps"][5], serde_json::json!({ "kind": "mouseMove", "dx": 10, "dy": -4 }));
        let back: RemapAction = serde_json::from_value(json).expect("deserialize");
        assert_eq!(back, action);

        // `horizontal` may be omitted by older / hand-written configs.
        let wheel: MacroStep =
            serde_json::from_str(r#"{ "kind": "wheel", "notches": 2 }"#).expect("wheel");
        assert_eq!(wheel, MacroStep::Wheel { notches: 2, horizontal: false });

        let trigger: KeyPattern = serde_json::from_str(
            r#"{ "vk": 6, "label": "X2", "mode": "doubleTap", "timingMs": 250,
                 "modifiers": { "ctrl": true } }"#,
        )
        .expect("trigger");
        assert_eq!(trigger.mode, TriggerMode::DoubleTap);
        assert!(trigger.modifiers.ctrl && !trigger.modifiers.shift);
        assert_eq!(trigger.timing(), 250);
    }

    fn single_rule_config(trigger: KeyPattern, action: RemapAction) -> InputRemapConfig {
        InputRemapConfig {
            profiles: vec![RemapProfile {
                id: "p".into(),
                name: "P".into(),
                enabled: true,
                rules: vec![RemapRule {
                    id: "r".into(),
                    enabled: true,
                    trigger,
                    action,
                }],
                ..Default::default()
            }],
            ..Default::default()
        }
    }

    #[test]
    fn left_click_trigger_requires_a_modifier() {
        let bare = KeyPattern { vk: VK_LBUTTON, ..Default::default() };
        let mut cfg = single_rule_config(bare, RemapAction::default());
        assert!(validate_and_normalize(&mut cfg).is_err());

        let chord = KeyPattern {
            vk: VK_LBUTTON,
            modifiers: TriggerModifiers { ctrl: true, ..Default::default() },
            ..Default::default()
        };
        let mut cfg = single_rule_config(chord, RemapAction::default());
        assert!(validate_and_normalize(&mut cfg).is_ok());
    }

    #[test]
    fn normalizes_wheel_mode_timing_and_repeat_bounds() {
        let trigger = KeyPattern {
            vk: crate::input_remap::mouse::VK_WHEEL_UP,
            mode: TriggerMode::Hold,
            timing_ms: Some(10),
            ..Default::default()
        };
        let action = RemapAction::Macro {
            steps: vec![
                MacroStep::Wheel { notches: 99, horizontal: false },
                MacroStep::MouseMove { dx: 9_999, dy: -9_999 },
            ],
            play: MacroPlayMode::Repeat,
            repeat_count: 5_000,
        };
        let mut cfg = single_rule_config(trigger, action);
        validate_and_normalize(&mut cfg).expect("valid");
        let rule = &cfg.profiles[0].rules[0];
        assert_eq!(rule.trigger.mode, TriggerMode::Press);
        assert_eq!(rule.trigger.timing_ms, Some(MIN_TRIGGER_TIMING_MS));
        match &rule.action {
            RemapAction::Macro { steps, repeat_count, .. } => {
                assert_eq!(*repeat_count, MAX_MACRO_REPEAT);
                assert_eq!(steps[0], MacroStep::Wheel { notches: MAX_WHEEL_NOTCHES, horizontal: false });
                assert_eq!(steps[1], MacroStep::MouseMove { dx: MAX_MOUSE_MOVE, dy: -MAX_MOUSE_MOVE });
            }
            other => panic!("unexpected action {other:?}"),
        }

        let looping = RemapAction::Macro {
            steps: Vec::new(),
            play: MacroPlayMode::Toggle,
            repeat_count: 1,
        };
        let mut cfg = single_rule_config(KeyPattern { vk: 0x7C, ..Default::default() }, looping);
        assert!(validate_and_normalize(&mut cfg).is_err());
    }
}
