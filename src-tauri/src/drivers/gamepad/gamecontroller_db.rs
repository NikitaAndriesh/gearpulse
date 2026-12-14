//! Embedded SDL_GameControllerDB (`zlib` license, https://github.com/mdqinc/SDL_GameControllerDB).
//!
//! Provides zero-cost GUID and VID:PID lookup for DirectInput / generic HID gamepads on Windows
//! and parses button/axis/hat bindings (`a:b0`, `leftx:a0`, `dpup:h0.1`, etc.).

use std::collections::HashMap;
use std::sync::OnceLock;

const EMBEDDED_DB: &str = include_str!("../../../data/gamecontrollerdb.txt");

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BindingSource {
    Button(u16),
    Axis { index: u16, half: AxisHalf },
    Hat { hat: u8, mask: u8 },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AxisHalf {
    Full,
    Positive,
    Negative,
}

#[derive(Clone, Debug)]
pub struct ControllerMapping {
    pub guid: String,
    pub name: String,
    pub vendor_id: Option<u16>,
    pub product_id: Option<u16>,
    pub bindings: HashMap<String, BindingSource>,
}

struct DbIndex {
    total_windows_entries: usize,
    by_guid: HashMap<String, ControllerMapping>,
    by_vid_pid: HashMap<(u16, u16), Vec<usize>>,
    entries: Vec<ControllerMapping>,
}

static INDEX: OnceLock<DbIndex> = OnceLock::new();

fn index() -> &'static DbIndex {
    INDEX.get_or_init(|| parse_database(EMBEDDED_DB))
}

/// Returns the number of Windows mappings indexed from the embedded `gamecontrollerdb.txt`.
pub fn windows_mapping_count() -> usize {
    index().total_windows_entries
}

/// Look up an exact SDL GUID (32 lowercase hex chars).
pub fn lookup_by_guid(guid: &str) -> Option<&'static ControllerMapping> {
    index().by_guid.get(&guid.to_ascii_lowercase())
}

/// Look up the first Windows mapping matching a USB/HID `(vendor_id, product_id)` pair.
pub fn lookup_by_vid_pid(vendor_id: u16, product_id: u16) -> Option<&'static ControllerMapping> {
    let idx = index();
    let list = idx.by_vid_pid.get(&(vendor_id, product_id))?;
    list.first().and_then(|&i| idx.entries.get(i))
}

/// Extract `(vendor_id, product_id)` from a standard 32-char SDL2/SDL3 GUID.
///
/// SDL GUID byte layout (16 bytes, little-endian 16-bit fields):
/// `[bus_lo, bus_hi, crc_lo, crc_hi, vid_lo, vid_hi, 0, 0, pid_lo, pid_hi, 0, 0, ver_lo, ver_hi, 0, 0]`
pub fn vid_pid_from_sdl_guid(guid: &str) -> Option<(u16, u16)> {
    let hex = guid.trim();
    if hex.len() != 32 || !hex.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    let bytes = hex_to_16_bytes(hex)?;
    let vid = u16::from_le_bytes([bytes[4], bytes[5]]);
    let pid = u16::from_le_bytes([bytes[8], bytes[9]]);
    if vid == 0 || pid == 0 {
        return None;
    }
    Some((vid, pid))
}

/// Construct a canonical Windows USB/HID SDL GUID for `(vendor_id, product_id)`.
pub fn sdl_guid_from_vid_pid(bus: u16, vendor_id: u16, product_id: u16, version: u16) -> String {
    let mut bytes = [0u8; 16];
    bytes[0..2].copy_from_slice(&bus.to_le_bytes());
    bytes[4..6].copy_from_slice(&vendor_id.to_le_bytes());
    bytes[8..10].copy_from_slice(&product_id.to_le_bytes());
    bytes[12..14].copy_from_slice(&version.to_le_bytes());
    let mut out = String::with_capacity(32);
    for b in bytes {
        use std::fmt::Write;
        let _ = write!(&mut out, "{b:02x}");
    }
    out
}

fn hex_to_16_bytes(hex: &str) -> Option<[u8; 16]> {
    let mut out = [0u8; 16];
    for (i, slot) in out.iter_mut().enumerate() {
        let slice = hex.get(i * 2..i * 2 + 2)?;
        *slot = u8::from_str_radix(slice, 16).ok()?;
    }
    Some(out)
}

fn parse_binding_source(raw: &str) -> Option<BindingSource> {
    let token = raw.trim().trim_end_matches('~');
    if let Some(rest) = token.strip_prefix('b') {
        let idx = rest.parse::<u16>().ok()?;
        return Some(BindingSource::Button(idx));
    }
    if let Some(rest) = token.strip_prefix("+a") {
        let idx = rest.parse::<u16>().ok()?;
        return Some(BindingSource::Axis {
            index: idx,
            half: AxisHalf::Positive,
        });
    }
    if let Some(rest) = token.strip_prefix("-a") {
        let idx = rest.parse::<u16>().ok()?;
        return Some(BindingSource::Axis {
            index: idx,
            half: AxisHalf::Negative,
        });
    }
    if let Some(rest) = token.strip_prefix('a') {
        let idx = rest.parse::<u16>().ok()?;
        return Some(BindingSource::Axis {
            index: idx,
            half: AxisHalf::Full,
        });
    }
    if let Some(rest) = token.strip_prefix('h') {
        let (hat_str, mask_str) = rest.split_once('.')?;
        let hat = hat_str.parse::<u8>().ok()?;
        let mask = mask_str.parse::<u8>().ok()?;
        return Some(BindingSource::Hat { hat, mask });
    }
    None
}

pub fn parse_mapping_line(line: &str) -> Option<ControllerMapping> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return None;
    }
    let mut parts = trimmed.split(',');
    let guid = parts.next()?.trim().to_ascii_lowercase();
    let name = parts.next()?.trim().to_string();
    if guid.len() != 32 || name.is_empty() {
        return None;
    }

    let mut platform: Option<&str> = None;
    let mut bindings = HashMap::new();
    for field in parts {
        let field = field.trim();
        if field.is_empty() {
            continue;
        }
        let Some((key, value)) = field.split_once(':') else {
            continue;
        };
        if key == "platform" {
            platform = Some(value.trim());
            continue;
        }
        if key == "hint" {
            continue;
        }
        if let Some(src) = parse_binding_source(value) {
            bindings.insert(key.to_string(), src);
        }
    }

    if let Some(plat) = platform {
        if !plat.eq_ignore_ascii_case("Windows") {
            return None;
        }
    }

    let (vendor_id, product_id) = match vid_pid_from_sdl_guid(&guid) {
        Some((v, p)) => (Some(v), Some(p)),
        None => (None, None),
    };

    Some(ControllerMapping {
        guid,
        name,
        vendor_id,
        product_id,
        bindings,
    })
}

fn parse_database(text: &str) -> DbIndex {
    let mut by_guid = HashMap::new();
    let mut by_vid_pid: HashMap<(u16, u16), Vec<usize>> = HashMap::new();
    let mut entries = Vec::new();

    for line in text.lines() {
        let Some(mapping) = parse_mapping_line(line) else {
            continue;
        };
        let entry_idx = entries.len();
        if let (Some(vid), Some(pid)) = (mapping.vendor_id, mapping.product_id) {
            by_vid_pid.entry((vid, pid)).or_default().push(entry_idx);
        }
        by_guid.insert(mapping.guid.clone(), mapping.clone());
        entries.push(mapping);
    }

    DbIndex {
        total_windows_entries: entries.len(),
        by_guid,
        by_vid_pid,
        entries,
    }
}

/// Apply an SDL mapping against raw HID button bits, normalized axes (`-1.0..=1.0`), and hat value (`0..=15` SDL bitmask).
pub fn apply_sdl_mapping(
    mapping: &ControllerMapping,
    raw_buttons: &[bool],
    raw_axes: &[f32],
    hat_mask: u8,
) -> (u32, [f32; 2], [f32; 2], f32, f32) {
    use super::buttons;

    let read_button = |src: &BindingSource| -> bool {
        match *src {
            BindingSource::Button(idx) => raw_buttons.get(idx as usize).copied().unwrap_or(false),
            BindingSource::Axis { index, half } => {
                let v = raw_axes.get(index as usize).copied().unwrap_or(0.0);
                match half {
                    AxisHalf::Positive => v > 0.5,
                    AxisHalf::Negative => v < -0.5,
                    AxisHalf::Full => v.abs() > 0.5,
                }
            }
            BindingSource::Hat { mask, .. } => (hat_mask & mask) != 0,
        }
    };

    let read_axis = |src: &BindingSource| -> f32 {
        match *src {
            BindingSource::Axis { index, half } => {
                let v = raw_axes.get(index as usize).copied().unwrap_or(0.0);
                match half {
                    AxisHalf::Full => v,
                    AxisHalf::Positive => v.max(0.0),
                    AxisHalf::Negative => (-v).max(0.0),
                }
            }
            BindingSource::Button(idx) => {
                if raw_buttons.get(idx as usize).copied().unwrap_or(false) {
                    1.0
                } else {
                    0.0
                }
            }
            BindingSource::Hat { mask, .. } => {
                if (hat_mask & mask) != 0 {
                    1.0
                } else {
                    0.0
                }
            }
        }
    };

    let mut mask: u32 = 0;
    for (sdl_key, flag) in [
        ("a", buttons::A),
        ("b", buttons::B),
        ("x", buttons::X),
        ("y", buttons::Y),
        ("leftshoulder", buttons::LB),
        ("rightshoulder", buttons::RB),
        ("back", buttons::BACK),
        ("start", buttons::START),
        ("guide", buttons::GUIDE),
        ("leftstick", buttons::LS),
        ("rightstick", buttons::RS),
        ("dpup", buttons::DPAD_UP),
        ("dpdown", buttons::DPAD_DOWN),
        ("dpleft", buttons::DPAD_LEFT),
        ("dpright", buttons::DPAD_RIGHT),
        ("touchpad", buttons::TOUCHPAD),
        ("paddle1", buttons::PADDLE_1),
        ("paddle2", buttons::PADDLE_2),
        ("paddle3", buttons::PADDLE_3),
        ("paddle4", buttons::PADDLE_4),
    ] {
        if let Some(src) = mapping.bindings.get(sdl_key) {
            if read_button(src) {
                mask |= flag;
            }
        }
    }

    let lx = mapping.bindings.get("leftx").map(read_axis).unwrap_or(0.0);
    // SDL axes have -1 = up, +1 = down; GearPulse normalizes Y+ = up.
    let ly = -mapping.bindings.get("lefty").map(read_axis).unwrap_or(0.0);
    let rx = mapping.bindings.get("rightx").map(read_axis).unwrap_or(0.0);
    let ry = -mapping.bindings.get("righty").map(read_axis).unwrap_or(0.0);

    let read_trigger = |key: &str| -> f32 {
        match mapping.bindings.get(key) {
            Some(BindingSource::Axis { index, half: AxisHalf::Full }) => {
                let v = raw_axes.get(*index as usize).copied().unwrap_or(-1.0);
                ((v + 1.0) * 0.5).clamp(0.0, 1.0)
            }
            Some(src) => read_axis(src).clamp(0.0, 1.0),
            None => 0.0,
        }
    };

    let lt = read_trigger("lefttrigger");
    let rt = read_trigger("righttrigger");
    (mask, [lx, ly], [rx, ry], lt, rt)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn embedded_database_has_windows_mappings() {
        assert!(
            windows_mapping_count() >= 700,
            "expected >= 700 Windows mappings, got {}",
            windows_mapping_count()
        );
    }

    #[test]
    fn vid_pid_guid_round_trip() {
        let guid = sdl_guid_from_vid_pid(0x0003, 0x054C, 0x0CE6, 0x0100);
        assert_eq!(guid, "030000004c050000e60c000000010000");
        assert_eq!(vid_pid_from_sdl_guid(&guid), Some((0x054C, 0x0CE6)));
    }

    #[test]
    fn lookup_known_controllers_in_db() {
        // Sony DualSense or 8BitDo should be present in SDL_GameControllerDB.
        let ds = lookup_by_vid_pid(0x054C, 0x0CE6);
        assert!(ds.is_some(), "DualSense missing from SDL_GameControllerDB");
        let ds = ds.unwrap();
        assert!(ds.bindings.contains_key("a"));
        assert!(ds.bindings.contains_key("leftx"));
    }

    #[test]
    fn apply_sdl_mapping_decodes_buttons_and_axes() {
        let mapping = parse_mapping_line(
            "030000004c050000e60c000000010000,Test Pad,a:b1,b:b2,dpup:h0.1,leftx:a0,lefty:a1,lefttrigger:a3,platform:Windows,",
        )
        .unwrap();
        let mut buttons = [false; 16];
        buttons[1] = true;
        let axes = [0.5_f32, -0.75_f32, 0.0, 1.0];
        let (mask, left, _right, lt, _rt) = apply_sdl_mapping(&mapping, &buttons, &axes, 0x01);
        assert_ne!(mask & super::super::buttons::A, 0);
        assert_ne!(mask & super::super::buttons::DPAD_UP, 0);
        assert_eq!(mask & super::super::buttons::B, 0);
        assert!((left[0] - 0.5).abs() < 1e-4);
        assert!((left[1] - 0.75).abs() < 1e-4);
        assert!((lt - 1.0).abs() < 1e-4);
    }
}
