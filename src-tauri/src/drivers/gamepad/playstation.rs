//! Clean-room PlayStation DualShock 4, DualSense, and DualSense Edge HID driver.
//!
//! Covers USB and Bluetooth input parsing (sticks, triggers, buttons, D-pad, Edge Fn/paddles,
//! gyro/accel IMU, 2-point touchpad), output reports (lightbar RGB, player LEDs, mute LED,
//! DS4 flash, rumble, DualSense adaptive triggers), and `0xA2`-seeded CRC32 (`crc32fast`).
//!
//! CRITICAL BT RULE: Over Bluetooth, DualSense starts in reduced report `0x01`. Sending Feature
//! Report `0x05` (or Output Report `0x31`) switches the pad to full `0x31` reports, which hides
//! standard DirectInput/HID input from older games/browsers. Therefore, full-report unlock is
//! strictly opt-in and never performed automatically during background scans.

use std::collections::HashSet;
use std::sync::{Mutex, OnceLock};

use crc32fast::Hasher;
use hidapi::{BusType, DeviceInfo, HidApi};

use super::{buttons, AdaptiveTriggerEffect, GamepadInputFrame, GamepadPatch, TouchPoint};
use crate::drivers::open_info;

pub const SONY_VID: u16 = 0x054C;
pub const PID_DS4_V1: u16 = 0x05C4;
pub const PID_DS4_V2: u16 = 0x09CC;
pub const PID_DS4_ADAPTER: u16 = 0x0BA0;
pub const PID_DUALSENSE: u16 = 0x0CE6;
pub const PID_DUALSENSE_EDGE: u16 = 0x0DF2;

const GYRO_RES_PER_DEGREE: f32 = 1024.0;
const ACCEL_RES_PER_G: f32 = 8192.0;

static UNLOCKED_BT_DEVICES: OnceLock<Mutex<HashSet<String>>> = OnceLock::new();

fn unlocked_set() -> &'static Mutex<HashSet<String>> {
    UNLOCKED_BT_DEVICES.get_or_init(|| Mutex::new(HashSet::new()))
}

pub fn is_bt_unlocked(device_id: &str) -> bool {
    unlocked_set()
        .lock()
        .map(|set| set.contains(device_id))
        .unwrap_or(false)
}

pub fn mark_bt_unlocked(device_id: &str) {
    if let Ok(mut set) = unlocked_set().lock() {
        set.insert(device_id.to_string());
    }
}

pub fn is_ds4_pid(pid: u16) -> bool {
    matches!(pid, PID_DS4_V1 | PID_DS4_V2 | PID_DS4_ADAPTER)
}

pub fn is_dualsense_pid(pid: u16) -> bool {
    matches!(pid, PID_DUALSENSE | PID_DUALSENSE_EDGE)
}

pub fn is_bluetooth_info(info: &DeviceInfo) -> bool {
    if matches!(info.bus_type(), BusType::Bluetooth) {
        return true;
    }
    let path = info.path().to_string_lossy().to_ascii_lowercase();
    path.contains("{00001124-0000-1000-8000-00805f9b34fb}")
        || path.contains("{00001812-0000-1000-8000-00805f9b34fb}")
}

/// Compute Sony Bluetooth HID CRC32 over `[0xA2, payload[..len-4]]`.
pub fn sony_bt_crc32(report_without_crc: &[u8]) -> u32 {
    let mut hasher = Hasher::new();
    hasher.update(&[0xA2]);
    hasher.update(report_without_crc);
    hasher.finalize()
}

pub fn append_sony_bt_crc32(report: &mut [u8]) {
    if report.len() < 5 {
        return;
    }
    let split = report.len() - 4;
    let crc = sony_bt_crc32(&report[..split]);
    report[split..].copy_from_slice(&crc.to_le_bytes());
}

fn norm_u8_stick(v: u8, invert_y: bool) -> f32 {
    let centered = (f32::from(v) - 127.5) / 127.5;
    let clamped = centered.clamp(-1.0, 1.0);
    if invert_y {
        -clamped
    } else {
        clamped
    }
}

fn decode_dpad_hat(hat: u8) -> u32 {
    match hat & 0x0F {
        0 => buttons::DPAD_UP,
        1 => buttons::DPAD_UP | buttons::DPAD_RIGHT,
        2 => buttons::DPAD_RIGHT,
        3 => buttons::DPAD_RIGHT | buttons::DPAD_DOWN,
        4 => buttons::DPAD_DOWN,
        5 => buttons::DPAD_DOWN | buttons::DPAD_LEFT,
        6 => buttons::DPAD_LEFT,
        7 => buttons::DPAD_LEFT | buttons::DPAD_UP,
        _ => 0,
    }
}

fn decode_ps_buttons(b0: u8, b1: u8, b2: u8, is_dualsense_edge: bool) -> u32 {
    let mut mask = decode_dpad_hat(b0);
    if (b0 & 0x10) != 0 {
        mask |= buttons::X; // Square
    }
    if (b0 & 0x20) != 0 {
        mask |= buttons::A; // Cross
    }
    if (b0 & 0x40) != 0 {
        mask |= buttons::B; // Circle
    }
    if (b0 & 0x80) != 0 {
        mask |= buttons::Y; // Triangle
    }
    if (b1 & 0x01) != 0 {
        mask |= buttons::LB; // L1
    }
    if (b1 & 0x02) != 0 {
        mask |= buttons::RB; // R1
    }
    if (b1 & 0x10) != 0 {
        mask |= buttons::BACK; // Share / Create
    }
    if (b1 & 0x20) != 0 {
        mask |= buttons::START; // Options
    }
    if (b1 & 0x40) != 0 {
        mask |= buttons::LS; // L3
    }
    if (b1 & 0x80) != 0 {
        mask |= buttons::RS; // R3
    }
    if (b2 & 0x01) != 0 {
        mask |= buttons::GUIDE; // PS
    }
    if (b2 & 0x02) != 0 {
        mask |= buttons::TOUCHPAD;
    }
    if (b2 & 0x04) != 0 {
        mask |= buttons::MUTE;
    }
    if is_dualsense_edge {
        if (b2 & 0x10) != 0 {
            mask |= buttons::FN_L;
        }
        if (b2 & 0x20) != 0 {
            mask |= buttons::FN_R;
        }
        if (b2 & 0x40) != 0 {
            mask |= buttons::PADDLE_1;
        }
        if (b2 & 0x80) != 0 {
            mask |= buttons::PADDLE_2;
        }
    }
    mask
}

fn read_i16_le(slice: &[u8], idx: usize) -> i16 {
    i16::from_le_bytes([slice[idx], slice[idx + 1]])
}

fn decode_touch_finger(counter_byte: u8, data: &[u8]) -> TouchPoint {
    let active = (counter_byte & 0x80) == 0;
    let id = counter_byte & 0x7F;
    let x = u16::from(data[0]) | (u16::from(data[1] & 0x0F) << 8);
    let y = (u16::from(data[1] & 0xF0) >> 4) | (u16::from(data[2]) << 4);
    TouchPoint { active, id, x, y }
}

/// Decode a DualShock 4 USB (`0x01`) or Bluetooth (`0x11` / reduced `0x01`) input report.
pub fn decode_ds4_input(
    device_id: &str,
    report: &[u8],
    is_bt: bool,
    timestamp_ms: u64,
    polling_rate_hz: f32,
) -> Option<GamepadInputFrame> {
    let &report_id = report.first()?;
    if report_id == 0x01 && is_bt && report.len() < 16 {
        // Reduced DS4 BT report `0x01`: [id, LX, LY, RX, RY, btn0, btn1, btn2, LT, RT]
        if report.len() < 10 {
            return None;
        }
        return Some(GamepadInputFrame {
            device_id: device_id.to_string(),
            timestamp_ms,
            polling_rate_hz,
            buttons: decode_ps_buttons(report[5], report[6], report[7], false),
            left_stick: [
                norm_u8_stick(report[1], false),
                norm_u8_stick(report[2], true),
            ],
            right_stick: [
                norm_u8_stick(report[3], false),
                norm_u8_stick(report[4], true),
            ],
            left_trigger: f32::from(report[8]) / 255.0,
            right_trigger: f32::from(report[9]) / 255.0,
            gyro: None,
            accel: None,
            touchpad: None,
            raw_source: "ds4".to_string(),
        });
    }

    let base = match report_id {
        0x01 => 1usize,
        0x11 => 3usize,
        _ => return None,
    };
    if report.len() < base + 9 {
        return None;
    }
    let p = &report[base..];
    let buttons_mask = decode_ps_buttons(p[4], p[5], p[6], false);

    let (gyro, accel) = if p.len() >= 24 {
        let gx = f32::from(read_i16_le(p, 12)) / 16.0;
        let gy = f32::from(read_i16_le(p, 14)) / 16.0;
        let gz = f32::from(read_i16_le(p, 16)) / 16.0;
        let ax = f32::from(read_i16_le(p, 18)) / ACCEL_RES_PER_G;
        let ay = f32::from(read_i16_le(p, 20)) / ACCEL_RES_PER_G;
        let az = f32::from(read_i16_le(p, 22)) / ACCEL_RES_PER_G;
        (Some([gx, gy, gz]), Some([ax, ay, az]))
    } else {
        (None, None)
    };

    let touchpad = if p.len() >= 42 {
        Some([
            decode_touch_finger(p[34], &p[35..38]),
            decode_touch_finger(p[38], &p[39..42]),
        ])
    } else {
        None
    };

    Some(GamepadInputFrame {
        device_id: device_id.to_string(),
        timestamp_ms,
        polling_rate_hz,
        buttons: buttons_mask,
        left_stick: [norm_u8_stick(p[0], false), norm_u8_stick(p[1], true)],
        right_stick: [norm_u8_stick(p[2], false), norm_u8_stick(p[3], true)],
        left_trigger: f32::from(p[7]) / 255.0,
        right_trigger: f32::from(p[8]) / 255.0,
        gyro,
        accel,
        touchpad,
        raw_source: "ds4".to_string(),
    })
}

/// Decode a DualSense / DualSense Edge USB (`0x01`) or Bluetooth (`0x31` / reduced `0x01`) report.
pub fn decode_dualsense_input(
    device_id: &str,
    report: &[u8],
    is_bt: bool,
    is_edge: bool,
    timestamp_ms: u64,
    polling_rate_hz: f32,
) -> Option<GamepadInputFrame> {
    let &report_id = report.first()?;
    if report_id == 0x01 && (is_bt || report.len() < 20) {
        // Reduced DualSense BT report `0x01`:
        // [id, LX, LY, RX, RY, btn0, btn1, btn2, LT, RT]
        if report.len() < 10 {
            return None;
        }
        return Some(GamepadInputFrame {
            device_id: device_id.to_string(),
            timestamp_ms,
            polling_rate_hz,
            buttons: decode_ps_buttons(report[5], report[6], report[7], is_edge),
            left_stick: [
                norm_u8_stick(report[1], false),
                norm_u8_stick(report[2], true),
            ],
            right_stick: [
                norm_u8_stick(report[3], false),
                norm_u8_stick(report[4], true),
            ],
            left_trigger: f32::from(report[8]) / 255.0,
            right_trigger: f32::from(report[9]) / 255.0,
            gyro: None,
            accel: None,
            touchpad: None,
            raw_source: "dualsense".to_string(),
        });
    }

    let base = match report_id {
        0x01 => 1usize,
        0x31 => 2usize,
        _ => return None,
    };
    if report.len() < base + 11 {
        return None;
    }
    let p = &report[base..];
    let buttons_mask = decode_ps_buttons(p[7], p[8], p[9], is_edge);

    let (gyro, accel) = if p.len() >= 27 {
        let gx = f32::from(read_i16_le(p, 15)) / GYRO_RES_PER_DEGREE * 57.295_78;
        let gy = f32::from(read_i16_le(p, 17)) / GYRO_RES_PER_DEGREE * 57.295_78;
        let gz = f32::from(read_i16_le(p, 19)) / GYRO_RES_PER_DEGREE * 57.295_78;
        let ax = f32::from(read_i16_le(p, 21)) / ACCEL_RES_PER_G;
        let ay = f32::from(read_i16_le(p, 23)) / ACCEL_RES_PER_G;
        let az = f32::from(read_i16_le(p, 25)) / ACCEL_RES_PER_G;
        (Some([gx, gy, gz]), Some([ax, ay, az]))
    } else {
        (None, None)
    };

    let touchpad = if p.len() >= 40 {
        Some([
            decode_touch_finger(p[32], &p[33..36]),
            decode_touch_finger(p[36], &p[37..40]),
        ])
    } else {
        None
    };

    Some(GamepadInputFrame {
        device_id: device_id.to_string(),
        timestamp_ms,
        polling_rate_hz,
        buttons: buttons_mask,
        left_stick: [norm_u8_stick(p[0], false), norm_u8_stick(p[1], true)],
        right_stick: [norm_u8_stick(p[2], false), norm_u8_stick(p[3], true)],
        left_trigger: f32::from(p[4]) / 255.0,
        right_trigger: f32::from(p[5]) / 255.0,
        gyro,
        accel,
        touchpad,
        raw_source: "dualsense".to_string(),
    })
}

/// Encode an 11-byte DualSense adaptive trigger effect block (`rgucRightTriggerEffect` / `rgucLeftTriggerEffect`).
pub fn build_trigger_effect_bytes(effect: &AdaptiveTriggerEffect) -> [u8; 11] {
    let mut out = [0u8; 11];
    let start = effect.start_position.min(9);
    let end = effect.end_position.clamp(start.saturating_add(1), 9);
    let strength = effect.strength.min(8);

    match effect.mode.to_ascii_lowercase().as_str() {
        "off" | "none" => {
            out[0] = 0x05;
        }
        "feedback" | "continuous" => {
            // Mode 0x21 (Continuous Feedback): 10-zone mask + packed 3-bit strengths.
            out[0] = 0x21;
            let mut active_mask: u16 = 0;
            let mut force_lo: u32 = 0;
            for zone in start..=9 {
                active_mask |= 1 << zone;
                if zone < 8 {
                    force_lo |= u32::from(strength) << (zone * 3);
                }
            }
            out[1] = (active_mask & 0xFF) as u8;
            out[2] = ((active_mask >> 8) & 0x03) as u8;
            let lo = force_lo.to_le_bytes();
            out[3] = lo[0];
            out[4] = lo[1];
            out[5] = lo[2];
            out[6] = if start <= 8 { strength } else { 0 };
        }
        "weapon" | "section" => {
            // Mode 0x25 (Weapon): bitmask of [start..end] + strength.
            out[0] = 0x25;
            let mask: u16 = ((1u16 << start) | (1u16 << end)) & 0x03FF;
            out[1] = (mask & 0xFF) as u8;
            out[2] = ((mask >> 8) & 0x03) as u8;
            out[3] = strength.max(1);
        }
        "bow" => {
            // Mode 0x22 (Bow): snap-back resistance from start to end.
            out[0] = 0x22;
            let mask: u16 = ((1u16 << start) | (1u16 << end)) & 0x03FF;
            out[1] = (mask & 0xFF) as u8;
            out[2] = ((mask >> 8) & 0x03) as u8;
            out[3] = ((strength & 0x07) << 3) | (strength & 0x07);
        }
        "gallop" => {
            // Mode 0x23 (Gallop): rhythmic pulse between start & end.
            out[0] = 0x23;
            let mask: u16 = ((1u16 << start) | (1u16 << end)) & 0x03FF;
            out[1] = (mask & 0xFF) as u8;
            out[2] = ((mask >> 8) & 0x03) as u8;
            out[3] = strength.max(1);
            out[4] = effect.frequency.max(1);
        }
        "vibration" | "machine_gun" => {
            // Mode 0x26 (Vibration): zone mask + amplitude + frequency (Hz).
            out[0] = 0x26;
            let mut active_mask: u16 = 0;
            let mut amp_lo: u32 = 0;
            for zone in start..=9 {
                active_mask |= 1 << zone;
                if zone < 8 {
                    amp_lo |= u32::from(strength.max(1)) << (zone * 3);
                }
            }
            out[1] = (active_mask & 0xFF) as u8;
            out[2] = ((active_mask >> 8) & 0x03) as u8;
            let lo = amp_lo.to_le_bytes();
            out[3] = lo[0];
            out[4] = lo[1];
            out[5] = lo[2];
            out[9] = effect.frequency.max(10);
        }
        _ => {
            out[0] = 0x05;
        }
    }
    out
}

/// Build a DS4 output report (32 bytes USB `0x05` or 78 bytes BT `0x11` with CRC32).
pub fn build_ds4_output_report(
    is_bt: bool,
    rumble_left: Option<u8>,
    rumble_right: Option<u8>,
    rgb: Option<[u8; 3]>,
    flash: Option<[u8; 2]>,
) -> Vec<u8> {
    let mut flags: u8 = 0;
    if rumble_left.is_some() || rumble_right.is_some() {
        flags |= 0x01;
    }
    if rgb.is_some() {
        flags |= 0x02;
    }
    if flash.is_some() {
        flags |= 0x04;
    }

    if is_bt {
        let mut buf = vec![0u8; 78];
        buf[0] = 0x11;
        buf[1] = 0xC0;
        buf[2] = 0x00;
        buf[3] = flags;
        buf[6] = rumble_right.unwrap_or(0);
        buf[7] = rumble_left.unwrap_or(0);
        if let Some([r, g, b]) = rgb {
            buf[8] = r;
            buf[9] = g;
            buf[10] = b;
        }
        if let Some([on, off]) = flash {
            buf[11] = on;
            buf[12] = off;
        }
        append_sony_bt_crc32(&mut buf);
        buf
    } else {
        let mut buf = vec![0u8; 32];
        buf[0] = 0x05;
        buf[1] = flags;
        buf[4] = rumble_right.unwrap_or(0);
        buf[5] = rumble_left.unwrap_or(0);
        if let Some([r, g, b]) = rgb {
            buf[6] = r;
            buf[7] = g;
            buf[8] = b;
        }
        if let Some([on, off]) = flash {
            buf[9] = on;
            buf[10] = off;
        }
        buf
    }
}

/// Build a DualSense / Edge output report (48 bytes USB `0x02` or 78 bytes BT `0x31` with CRC32).
pub fn build_dualsense_output_report(
    is_bt: bool,
    patch: Option<&GamepadPatch>,
    rumble: Option<(u8, u8)>,
    reset_led_state: bool,
) -> Vec<u8> {
    let mut effects = [0u8; 47];

    if let Some((left, right)) = rumble {
        effects[0] |= 0x01 | 0x02; // Compatible rumble + disable audio haptics
        effects[2] = right >> 1;
        effects[3] = left >> 1;
    }

    if reset_led_state {
        effects[1] |= 0x08;
    }

    if let Some(p) = patch {
        if let Some(mute) = p.mute_led {
            effects[1] |= 0x01;
            effects[8] = mute.min(2);
        }
        if let Some(ref rt) = p.right_trigger {
            effects[0] |= 0x04;
            effects[10..21].copy_from_slice(&build_trigger_effect_bytes(rt));
        }
        if let Some(ref lt) = p.left_trigger {
            effects[0] |= 0x08;
            effects[21..32].copy_from_slice(&build_trigger_effect_bytes(lt));
        }
        if let Some(brightness) = p.lightbar_brightness {
            effects[1] |= 0x04;
            effects[42] = brightness.min(2);
        }
        if let Some(leds) = p.player_leds {
            effects[1] |= 0x10;
            // Bit 5 (0x20) applies instant change without fade.
            effects[43] = (leds & 0x1F) | if leds != 0 { 0x20 } else { 0 };
        }
        if let Some([r, g, b]) = p.lightbar_rgb {
            effects[1] |= 0x04;
            effects[44] = r;
            effects[45] = g;
            effects[46] = b;
        }
    }

    if is_bt {
        let mut buf = vec![0u8; 78];
        buf[0] = 0x31;
        buf[1] = 0x02;
        buf[2..49].copy_from_slice(&effects);
        append_sony_bt_crc32(&mut buf);
        buf
    } else {
        let mut buf = vec![0u8; 48];
        buf[0] = 0x02;
        buf[1..48].copy_from_slice(&effects);
        buf
    }
}

/// Explicitly opt in to DualSense Bluetooth full report `0x31` mode by requesting Feature Report `0x05`.
pub fn unlock_dualsense_bt_full_reports(
    api: &HidApi,
    device_id: &str,
    hid_path: &str,
) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "PlayStation HID interface not found".to_string())?;
    let dev = open_info(api, info)?;
    let mut feat = [0u8; 41];
    feat[0] = 0x05;
    dev.get_feature_report(&mut feat)
        .map_err(|e| format!("Failed to read DualSense calibration feature report 0x05: {e}"))?;
    mark_bt_unlocked(device_id);
    Ok(())
}

/// Apply lighting, LEDs, and adaptive trigger effects to a PlayStation controller.
pub fn apply_playstation_patch(
    api: &HidApi,
    device_id: &str,
    hid_path: &str,
    product_id: u16,
    patch: &GamepadPatch,
) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "PlayStation HID interface not found".to_string())?;
    let is_bt = is_bluetooth_info(info);

    if is_dualsense_pid(product_id) && is_bt && !is_bt_unlocked(device_id) {
        if patch.unlock_bt_full_report == Some(true) {
            unlock_dualsense_bt_full_reports(api, device_id, hid_path)?;
        } else {
            return Err(
                "DualSense over Bluetooth is in basic 0x01 mode. Explicit opt-in is required to unlock full 0x31 control (lightbar, adaptive triggers, IMU)."
                    .to_string(),
            );
        }
    }

    let dev = open_info(api, info)?;
    if is_ds4_pid(product_id) {
        let report = build_ds4_output_report(
            is_bt,
            None,
            None,
            patch.lightbar_rgb,
            patch.ds4_flash,
        );
        dev.write(&report)
            .map_err(|e| format!("DS4 output report failed: {e}"))?;
    } else if is_dualsense_pid(product_id) {
        if patch.lightbar_rgb.is_some() || patch.player_leds.is_some() {
            // Release boot lightbar lock first so custom RGB/LEDs stick cleanly.
            let reset = build_dualsense_output_report(is_bt, None, None, true);
            let _ = dev.write(&reset);
        }
        let report = build_dualsense_output_report(is_bt, Some(patch), None, false);
        dev.write(&report)
            .map_err(|e| format!("DualSense output report failed: {e}"))?;
    } else {
        return Err(format!("Unsupported PlayStation PID 0x{product_id:04X}"));
    }
    Ok(())
}

/// Send rumble motor levels to a PlayStation controller (respecting the BT opt-in rule).
pub fn set_playstation_rumble(
    api: &HidApi,
    device_id: &str,
    hid_path: &str,
    product_id: u16,
    left_motor: u8,
    right_motor: u8,
) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "PlayStation HID interface not found".to_string())?;
    let is_bt = is_bluetooth_info(info);

    if is_dualsense_pid(product_id) && is_bt && !is_bt_unlocked(device_id) {
        return Err(
            "DualSense Bluetooth rumble requires unlocking full 0x31 report mode first."
                .to_string(),
        );
    }

    let dev = open_info(api, info)?;
    let report = if is_ds4_pid(product_id) {
        build_ds4_output_report(is_bt, Some(left_motor), Some(right_motor), None, None)
    } else {
        build_dualsense_output_report(is_bt, None, Some((left_motor, right_motor)), false)
    };
    dev.write(&report)
        .map_err(|e| format!("PlayStation rumble write failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sony_bt_crc32_appends_valid_le_checksum() {
        let mut buf = build_ds4_output_report(true, Some(128), Some(64), Some([10, 20, 30]), None);
        assert_eq!(buf.len(), 78);
        assert_eq!(buf[0], 0x11);
        let expected = sony_bt_crc32(&buf[..74]).to_le_bytes();
        assert_eq!(&buf[74..78], &expected);

        buf[8] ^= 0xFF;
        assert_ne!(&buf[74..78], &sony_bt_crc32(&buf[..74]).to_le_bytes());
    }

    #[test]
    fn dualsense_usb_and_bt_reports_pack_rgb_leds_and_triggers() {
        let patch = GamepadPatch {
            device_id: "ps:0CE6".to_string(),
            lightbar_rgb: Some([0x12, 0x34, 0x56]),
            lightbar_brightness: Some(1),
            ds4_flash: None,
            player_leds: Some(0x04),
            mute_led: Some(1),
            left_trigger: Some(AdaptiveTriggerEffect {
                mode: "weapon".to_string(),
                start_position: 2,
                end_position: 6,
                strength: 7,
                frequency: 0,
            }),
            right_trigger: Some(AdaptiveTriggerEffect {
                mode: "feedback".to_string(),
                start_position: 3,
                end_position: 9,
                strength: 5,
                frequency: 0,
            }),
            unlock_bt_full_report: None,
        };

        let usb = build_dualsense_output_report(false, Some(&patch), None, false);
        assert_eq!(usb.len(), 48);
        assert_eq!(usb[0], 0x02);
        assert_eq!(usb[1] & 0x0C, 0x0C); // R2 + L2 triggers enabled
        assert_eq!(usb[2] & 0x15, 0x15); // mic LED + lightbar + player LEDs
        assert_eq!(usb[9], 1); // mute LED solid
        assert_eq!(usb[11], 0x21); // R2 continuous feedback
        assert_eq!(usb[22], 0x25); // L2 weapon
        assert_eq!(usb[43], 1); // brightness
        assert_eq!(usb[44], 0x04 | 0x20); // P1 center + instant
        assert_eq!(&usb[45..48], &[0x12, 0x34, 0x56]);

        let bt = build_dualsense_output_report(true, Some(&patch), None, false);
        assert_eq!(bt.len(), 78);
        assert_eq!(&bt[0..2], &[0x31, 0x02]);
        assert_eq!(&bt[46..49], &[0x12, 0x34, 0x56]);
        assert_eq!(&bt[74..78], &sony_bt_crc32(&bt[..74]).to_le_bytes());
    }

    #[test]
    fn decodes_dualsense_edge_paddles_and_touchpad() {
        let mut usb = [0u8; 64];
        usb[0] = 0x01;
        usb[1] = 0x80; // LX center
        usb[2] = 0x00; // LY full up
        usb[3] = 0xFF; // RX full right
        usb[4] = 0x80;
        usb[5] = 0xFF; // L2 full
        usb[8] = 0x20; // Cross (A) + D-pad up (0x00 -> up)
        usb[10] = 0x40 | 0x80 | 0x10; // Edge Left Paddle + Right Paddle + FnL
        usb[33] = 0x01; // finger 1 active (bit 7 = 0), id=1
        usb[34] = 0x20;
        usb[35] = 0x01; // x=0x120
        usb[36] = 0x10; // y=0x100

        let frame = decode_dualsense_input("edge", &usb, false, true, 100, 250.0).unwrap();
        assert_ne!(frame.buttons & buttons::A, 0);
        assert_ne!(frame.buttons & buttons::DPAD_UP, 0);
        assert_ne!(frame.buttons & buttons::PADDLE_1, 0);
        assert_ne!(frame.buttons & buttons::PADDLE_2, 0);
        assert_ne!(frame.buttons & buttons::FN_L, 0);
        assert!((frame.left_stick[1] - 1.0).abs() < 0.02);
        assert!((frame.left_trigger - 1.0).abs() < 0.01);
        let tp = frame.touchpad.unwrap();
        assert!(tp[0].active);
        assert_eq!(tp[0].x, 0x0120);
        assert_eq!(tp[0].y, 0x0100);
    }
}
