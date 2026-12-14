//! Windows Virtual-Key (VK) and scan-code helpers shared by the key tester,
//! remap engine, and Rhai script runner.

use serde::{Deserialize, Serialize};

/// Canonical key specification used for injection (`SendInput`) and script helpers.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct KeySpec {
    pub vk: u16,
    pub scan_code: u16,
    pub extended: bool,
}

impl KeySpec {
    pub const fn new(vk: u16, scan_code: u16, extended: bool) -> Self {
        Self {
            vk,
            scan_code,
            extended,
        }
    }
}

// Common Win32 Virtual-Key constants (kept portable so tests run on any OS).
pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_SHIFT: u16 = 0x10;
pub const VK_CONTROL: u16 = 0x11;
pub const VK_MENU: u16 = 0x12;
pub const VK_PAUSE: u16 = 0x13;
pub const VK_CAPITAL: u16 = 0x14;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_SPACE: u16 = 0x20;
pub const VK_PRIOR: u16 = 0x21;
pub const VK_NEXT: u16 = 0x22;
pub const VK_END: u16 = 0x23;
pub const VK_HOME: u16 = 0x24;
pub const VK_LEFT: u16 = 0x25;
pub const VK_UP: u16 = 0x26;
pub const VK_RIGHT: u16 = 0x27;
pub const VK_DOWN: u16 = 0x28;
pub const VK_SNAPSHOT: u16 = 0x2C;
pub const VK_INSERT: u16 = 0x2D;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_LWIN: u16 = 0x5B;
pub const VK_RWIN: u16 = 0x5C;
pub const VK_APPS: u16 = 0x5D;
pub const VK_NUMPAD0: u16 = 0x60;
pub const VK_MULTIPLY: u16 = 0x6A;
pub const VK_ADD: u16 = 0x6B;
pub const VK_SUBTRACT: u16 = 0x6D;
pub const VK_DECIMAL: u16 = 0x6E;
pub const VK_DIVIDE: u16 = 0x6F;
pub const VK_F1: u16 = 0x70;
#[allow(dead_code)]
pub const VK_F24: u16 = 0x87;
pub const VK_NUMLOCK: u16 = 0x90;
pub const VK_SCROLL: u16 = 0x91;
pub const VK_LSHIFT: u16 = 0xA0;
pub const VK_RSHIFT: u16 = 0xA1;
pub const VK_LCONTROL: u16 = 0xA2;
pub const VK_RCONTROL: u16 = 0xA3;
pub const VK_LMENU: u16 = 0xA4;
pub const VK_RMENU: u16 = 0xA5;
pub const VK_VOLUME_MUTE: u16 = 0xAD;
pub const VK_VOLUME_DOWN: u16 = 0xAE;
pub const VK_VOLUME_UP: u16 = 0xAF;
pub const VK_MEDIA_NEXT_TRACK: u16 = 0xB0;
pub const VK_MEDIA_PREV_TRACK: u16 = 0xB1;
pub const VK_MEDIA_STOP: u16 = 0xB2;
pub const VK_MEDIA_PLAY_PAUSE: u16 = 0xB3;
pub const VK_OEM_1: u16 = 0xBA; // ;:
pub const VK_OEM_PLUS: u16 = 0xBB; // =+
pub const VK_OEM_COMMA: u16 = 0xBC; // ,<
pub const VK_OEM_MINUS: u16 = 0xBD; // -_
pub const VK_OEM_PERIOD: u16 = 0xBE; // .>
pub const VK_OEM_2: u16 = 0xBF; // /?
pub const VK_OEM_3: u16 = 0xC0; // `~
pub const VK_OEM_4: u16 = 0xDB; // [{
pub const VK_OEM_5: u16 = 0xDC; // \|
pub const VK_OEM_6: u16 = 0xDD; // ]}
pub const VK_OEM_7: u16 = 0xDE; // '"

/// Normalizes generic modifier VKs (`VK_CONTROL`, `VK_SHIFT`, `VK_MENU`) when comparing
/// modifier states or looking up default scan codes.
pub fn is_ctrl_vk(vk: u16) -> bool {
    matches!(vk, VK_CONTROL | VK_LCONTROL | VK_RCONTROL)
}

pub fn is_alt_vk(vk: u16) -> bool {
    matches!(vk, VK_MENU | VK_LMENU | VK_RMENU)
}

pub fn is_shift_vk(vk: u16) -> bool {
    matches!(vk, VK_SHIFT | VK_LSHIFT | VK_RSHIFT)
}

#[allow(dead_code)]
pub fn is_win_vk(vk: u16) -> bool {
    matches!(vk, VK_LWIN | VK_RWIN)
}

/// Static scan code + extended flag for common Windows VKs (PS/2 Set 1 make codes).
pub fn default_scan_code(vk: u16) -> (u16, bool) {
    match vk {
        VK_ESCAPE => (0x01, false),
        0x31..=0x39 => ((vk - 0x31 + 0x02), false),
        0x30 => (0x0B, false),
        VK_OEM_MINUS => (0x0C, false),
        VK_OEM_PLUS => (0x0D, false),
        VK_BACK => (0x0E, false),
        VK_TAB => (0x0F, false),
        0x51 => (0x10, false), // Q
        0x57 => (0x11, false), // W
        0x45 => (0x12, false), // E
        0x52 => (0x13, false), // R
        0x54 => (0x14, false), // T
        0x59 => (0x15, false), // Y
        0x55 => (0x16, false), // U
        0x49 => (0x17, false), // I
        0x4F => (0x18, false), // O
        0x50 => (0x19, false), // P
        VK_OEM_4 => (0x1A, false),
        VK_OEM_6 => (0x1B, false),
        VK_RETURN => (0x1C, false),
        VK_CONTROL | VK_LCONTROL => (0x1D, false),
        VK_RCONTROL => (0x1D, true),
        0x41 => (0x1E, false), // A
        0x53 => (0x1F, false), // S
        0x44 => (0x20, false), // D
        0x46 => (0x21, false), // F
        0x47 => (0x22, false), // G
        0x48 => (0x23, false), // H
        0x4A => (0x24, false), // J
        0x4B => (0x25, false), // K
        0x4C => (0x26, false), // L
        VK_OEM_1 => (0x27, false),
        VK_OEM_7 => (0x28, false),
        VK_OEM_3 => (0x29, false),
        VK_SHIFT | VK_LSHIFT => (0x2A, false),
        VK_OEM_5 => (0x2B, false),
        0x5A => (0x2C, false), // Z
        0x58 => (0x2D, false), // X
        0x43 => (0x2E, false), // C
        0x56 => (0x2F, false), // V
        0x42 => (0x30, false), // B
        0x4E => (0x31, false), // N
        0x4D => (0x32, false), // M
        VK_OEM_COMMA => (0x33, false),
        VK_OEM_PERIOD => (0x34, false),
        VK_OEM_2 => (0x35, false),
        VK_RSHIFT => (0x36, false),
        VK_MULTIPLY => (0x37, false),
        VK_MENU | VK_LMENU => (0x38, false),
        VK_RMENU => (0x38, true),
        VK_SPACE => (0x39, false),
        VK_CAPITAL => (0x3A, false),
        0x70..=0x79 => ((vk - 0x70 + 0x3B), false), // F1..F10
        VK_NUMLOCK => (0x45, true),
        VK_SCROLL => (0x46, false),
        0x7A => (0x57, false), // F11
        0x7B => (0x58, false), // F12
        0x7C..=0x87 => ((vk - 0x7C + 0x64), false), // F13..F24
        VK_LWIN => (0x5B, true),
        VK_RWIN => (0x5C, true),
        VK_APPS => (0x5D, true),
        VK_SNAPSHOT => (0x37, true),
        VK_PAUSE => (0x45, false),
        VK_INSERT => (0x52, true),
        VK_DELETE => (0x53, true),
        VK_HOME => (0x47, true),
        VK_END => (0x4F, true),
        VK_PRIOR => (0x49, true),
        VK_NEXT => (0x51, true),
        VK_UP => (0x48, true),
        VK_DOWN => (0x50, true),
        VK_LEFT => (0x4B, true),
        VK_RIGHT => (0x4D, true),
        VK_DIVIDE => (0x35, true),
        VK_SUBTRACT => (0x4A, false),
        VK_ADD => (0x4E, false),
        VK_DECIMAL => (0x53, false),
        VK_NUMPAD0..=0x69 => {
            const NP: [u16; 10] = [0x52, 0x4F, 0x50, 0x51, 0x4B, 0x4C, 0x4D, 0x47, 0x48, 0x49];
            (NP[(vk - VK_NUMPAD0) as usize], false)
        }
        _ => {
            #[cfg(windows)]
            {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
                    MapVirtualKeyW, MAPVK_VK_TO_VSC_EX,
                };
                let vsc = unsafe { MapVirtualKeyW(u32::from(vk), MAPVK_VK_TO_VSC_EX) };
                let ext = (vsc & 0xFF00) == 0xE000 || (vsc & 0xFF00) == 0xE100;
                ((vsc & 0xFF) as u16, ext)
            }
            #[cfg(not(windows))]
            {
                (0, false)
            }
        }
    }
}

/// Human-readable name for a Windows Virtual-Key code.
pub fn vk_name(vk: u16) -> String {
    match vk {
        0x41..=0x5A => char::from(vk as u8).to_string(),
        0x30..=0x39 => char::from(vk as u8).to_string(),
        0x70..=0x87 => format!("F{}", vk - 0x70 + 1),
        0x60..=0x69 => format!("Numpad {}", vk - 0x60),
        VK_BACK => "Backspace".to_string(),
        VK_TAB => "Tab".to_string(),
        VK_RETURN => "Enter".to_string(),
        VK_SHIFT => "Shift".to_string(),
        VK_LSHIFT => "LShift".to_string(),
        VK_RSHIFT => "RShift".to_string(),
        VK_CONTROL => "Ctrl".to_string(),
        VK_LCONTROL => "LCtrl".to_string(),
        VK_RCONTROL => "RCtrl".to_string(),
        VK_MENU => "Alt".to_string(),
        VK_LMENU => "LAlt".to_string(),
        VK_RMENU => "RAlt".to_string(),
        VK_LWIN => "LWin".to_string(),
        VK_RWIN => "RWin".to_string(),
        VK_APPS => "Menu".to_string(),
        VK_PAUSE => "Pause".to_string(),
        VK_CAPITAL => "CapsLock".to_string(),
        VK_ESCAPE => "Esc".to_string(),
        VK_SPACE => "Space".to_string(),
        VK_PRIOR => "PageUp".to_string(),
        VK_NEXT => "PageDown".to_string(),
        VK_END => "End".to_string(),
        VK_HOME => "Home".to_string(),
        VK_LEFT => "Left".to_string(),
        VK_UP => "Up".to_string(),
        VK_RIGHT => "Right".to_string(),
        VK_DOWN => "Down".to_string(),
        VK_SNAPSHOT => "PrintScreen".to_string(),
        VK_INSERT => "Insert".to_string(),
        VK_DELETE => "Delete".to_string(),
        VK_NUMLOCK => "NumLock".to_string(),
        VK_SCROLL => "ScrollLock".to_string(),
        VK_MULTIPLY => "Numpad *".to_string(),
        VK_ADD => "Numpad +".to_string(),
        VK_SUBTRACT => "Numpad -".to_string(),
        VK_DECIMAL => "Numpad .".to_string(),
        VK_DIVIDE => "Numpad /".to_string(),
        VK_VOLUME_MUTE => "VolumeMute".to_string(),
        VK_VOLUME_DOWN => "VolumeDown".to_string(),
        VK_VOLUME_UP => "VolumeUp".to_string(),
        VK_MEDIA_NEXT_TRACK => "MediaNext".to_string(),
        VK_MEDIA_PREV_TRACK => "MediaPrev".to_string(),
        VK_MEDIA_STOP => "MediaStop".to_string(),
        VK_MEDIA_PLAY_PAUSE => "MediaPlayPause".to_string(),
        VK_OEM_1 => ";".to_string(),
        VK_OEM_PLUS => "=".to_string(),
        VK_OEM_COMMA => ",".to_string(),
        VK_OEM_MINUS => "-".to_string(),
        VK_OEM_PERIOD => ".".to_string(),
        VK_OEM_2 => "/".to_string(),
        VK_OEM_3 => "`".to_string(),
        VK_OEM_4 => "[".to_string(),
        VK_OEM_5 => "\\".to_string(),
        VK_OEM_6 => "]".to_string(),
        VK_OEM_7 => "'".to_string(),
        _ => format!("VK_{vk:02X}"),
    }
}

/// Parses a key name (case-insensitive) into a `KeySpec` for scripts and quick rules.
pub fn parse_key_name(raw: &str) -> Option<KeySpec> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let upper = trimmed.to_ascii_uppercase();
    let vk: u16 = if upper.len() == 1 {
        let byte = upper.as_bytes()[0];
        if byte.is_ascii_alphabetic() || byte.is_ascii_digit() {
            u16::from(byte)
        } else {
            match byte {
                b';' => VK_OEM_1,
                b'=' => VK_OEM_PLUS,
                b',' => VK_OEM_COMMA,
                b'-' => VK_OEM_MINUS,
                b'.' => VK_OEM_PERIOD,
                b'/' => VK_OEM_2,
                b'`' => VK_OEM_3,
                b'[' => VK_OEM_4,
                b'\\' => VK_OEM_5,
                b']' => VK_OEM_6,
                b'\'' => VK_OEM_7,
                _ => return None,
            }
        }
    } else if let Some(rest) = upper.strip_prefix('F') {
        let num: u16 = rest.parse().ok()?;
        if !(1..=24).contains(&num) {
            return None;
        }
        VK_F1 + (num - 1)
    } else {
        match upper.as_str() {
            "CTRL" | "CONTROL" | "LCTRL" | "CONTROLLEFT" => VK_LCONTROL,
            "RCTRL" | "CONTROLRIGHT" => VK_RCONTROL,
            "SHIFT" | "LSHIFT" | "SHIFTLEFT" => VK_LSHIFT,
            "RSHIFT" | "SHIFTRIGHT" => VK_RSHIFT,
            "ALT" | "LALT" | "ALTLEFT" => VK_LMENU,
            "RALT" | "ALTRIGHT" => VK_RMENU,
            "WIN" | "LWIN" | "META" | "METALEFT" | "SUPER" => VK_LWIN,
            "RWIN" | "METARIGHT" => VK_RWIN,
            "APPS" | "MENU" | "CONTEXTMENU" => VK_APPS,
            "ESC" | "ESCAPE" => VK_ESCAPE,
            "ENTER" | "RETURN" => VK_RETURN,
            "TAB" => VK_TAB,
            "SPACE" => VK_SPACE,
            "BACKSPACE" | "BACK" => VK_BACK,
            "CAPSLOCK" | "CAPS" => VK_CAPITAL,
            "PAUSE" => VK_PAUSE,
            "PRINTSCREEN" | "PRTSC" => VK_SNAPSHOT,
            "SCROLLLOCK" => VK_SCROLL,
            "NUMLOCK" => VK_NUMLOCK,
            "INSERT" | "INS" => VK_INSERT,
            "DELETE" | "DEL" => VK_DELETE,
            "HOME" => VK_HOME,
            "END" => VK_END,
            "PAGEUP" | "PGUP" => VK_PRIOR,
            "PAGEDOWN" | "PGDN" => VK_NEXT,
            "UP" | "ARROWUP" => VK_UP,
            "DOWN" | "ARROWDOWN" => VK_DOWN,
            "LEFT" | "ARROWLEFT" => VK_LEFT,
            "RIGHT" | "ARROWRIGHT" => VK_RIGHT,
            "VOLUMEMUTE" | "MUTE" => VK_VOLUME_MUTE,
            "VOLUMEDOWN" => VK_VOLUME_DOWN,
            "VOLUMEUP" => VK_VOLUME_UP,
            "MEDIANEXT" => VK_MEDIA_NEXT_TRACK,
            "MEDIAPREV" => VK_MEDIA_PREV_TRACK,
            "MEDIASTOP" => VK_MEDIA_STOP,
            "MEDIAPLAYPAUSE" | "PLAYPAUSE" => VK_MEDIA_PLAY_PAUSE,
            _ => return None,
        }
    };
    let (scan_code, extended) = default_scan_code(vk);
    Some(KeySpec::new(vk, scan_code, extended))
}

/// Parses a chord string like `"Ctrl+Shift+T"` into `(modifiers, target)`.
pub fn parse_combo(combo: &str) -> Option<(Vec<KeySpec>, KeySpec)> {
    let parts: Vec<&str> = combo
        .split('+')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .collect();
    if parts.is_empty() {
        return None;
    }
    let mut mods = Vec::new();
    for part in &parts[..parts.len() - 1] {
        mods.push(parse_key_name(part)?);
    }
    let key = parse_key_name(parts[parts.len() - 1])?;
    Some((mods, key))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_keys_and_combos() {
        assert_eq!(parse_key_name("F13").map(|k| k.vk), Some(0x7C));
        assert_eq!(parse_key_name("CapsLock").map(|k| k.vk), Some(VK_CAPITAL));
        assert_eq!(parse_key_name("Esc").map(|k| k.vk), Some(VK_ESCAPE));
        let (mods, key) = parse_combo("Ctrl + Shift + V").unwrap();
        assert_eq!(mods.len(), 2);
        assert_eq!(mods[0].vk, VK_LCONTROL);
        assert_eq!(mods[1].vk, VK_LSHIFT);
        assert_eq!(key.vk, b'V' as u16);
    }
}
