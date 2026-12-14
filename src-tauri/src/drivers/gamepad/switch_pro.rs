//! Clean-room Nintendo Switch Pro (`057E:2009`) HID driver.
//!
//! Decodes full input report `0x30` (buttons, 12-bit packed sticks, battery level, 6-axis IMU)
//! and sends subcommand `0x01` (player LEDs, IMU enable, vibration enable, full report mode)
//! and `0x10` HD Rumble packets. Covers Manba One when switched to `Switch` (`PC-S`) mode too.

use std::sync::atomic::{AtomicU8, Ordering};

use hidapi::HidApi;

use super::{buttons, GamepadInputFrame};
use crate::drivers::open_info;

pub const NINTENDO_VID: u16 = 0x057E;
pub const SWITCH_PRO_PID: u16 = 0x2009;

// Switch Pro IMU sensitivity factors (dekuNukem / SDL_hidapi_switch.c):
// Accel: ~4096 LSB per 1g; Gyro: ~16.4 LSB per deg/s (full-scale 2000 dps -> 4000/65536 = 0.061035 dps/LSB).
const SWITCH_ACCEL_SCALE: f32 = 1.0 / 4096.0;
const SWITCH_GYRO_SCALE: f32 = 0.061_035_156;

static PKT_COUNTER: AtomicU8 = AtomicU8::new(0);

fn next_packet_num() -> u8 {
    PKT_COUNTER.fetch_add(1, Ordering::Relaxed) & 0x0F
}

/// Neutral HD rumble payload (8 bytes = L 4B + R 4B).
const NEUTRAL_RUMBLE: [u8; 8] = [0x00, 0x01, 0x40, 0x40, 0x00, 0x01, 0x40, 0x40];

/// Encode a `0..=255` rumble strength into Switch Pro 4-byte HD rumble block (low/high band).
pub fn encode_hd_rumble_side(strength: u8, high_freq: bool) -> [u8; 4] {
    if strength == 0 {
        return [0x00, 0x01, 0x40, 0x40];
    }
    let amp_norm = f32::from(strength) / 255.0;
    // Encoded Switch HD amplitude byte (even values 0x02..=0xC8; keep safe <= 0xA0).
    let hf_amp = (((amp_norm * 96.0).round() as u8) & 0xFE).max(2);
    let lf_amp = (((amp_norm * 48.0).round() as u8) & 0x7F) | 0x40;
    let freq_hi: u8 = if high_freq { 0x80 } else { 0x40 };
    let freq_lo: u8 = if high_freq { 0x04 } else { 0x01 };
    [freq_lo, freq_hi | hf_amp, 0x40, lf_amp]
}

/// Build a 64-byte Switch Pro subcommand `0x01` output report.
pub fn build_subcommand_report(subcmd: u8, arg: &[u8]) -> [u8; 64] {
    let mut buf = [0u8; 64];
    buf[0] = 0x01;
    buf[1] = next_packet_num();
    buf[2..10].copy_from_slice(&NEUTRAL_RUMBLE);
    buf[10] = subcmd;
    let copy_len = arg.len().min(64 - 11);
    buf[11..11 + copy_len].copy_from_slice(&arg[..copy_len]);
    buf
}

/// Build a 10-byte Switch Pro HD rumble `0x10` output report.
pub fn build_rumble_report(left_strength: u8, right_strength: u8) -> [u8; 10] {
    let mut buf = [0u8; 10];
    buf[0] = 0x10;
    buf[1] = next_packet_num();
    buf[2..6].copy_from_slice(&encode_hd_rumble_side(left_strength, false));
    buf[6..10].copy_from_slice(&encode_hd_rumble_side(right_strength, true));
    buf
}

fn norm_12bit_axis(raw: u16) -> f32 {
    // Switch Pro sticks typically span ~450..3650 centered around ~2048.
    ((f32::from(raw) - 2048.0) / 1450.0).clamp(-1.0, 1.0)
}

/// Decode Nintendo Switch Pro full input report `0x30` (buttons, sticks, 6-axis IMU).
pub fn decode_switch_pro_input(
    device_id: &str,
    report: &[u8],
    timestamp_ms: u64,
    polling_rate_hz: f32,
) -> Option<GamepadInputFrame> {
    if report.len() < 13 || report[0] != 0x30 {
        return None;
    }
    let b3 = report[3];
    let b4 = report[4];
    let b5 = report[5];

    let mut mask = 0u32;
    // Nintendo layout mapped to GearPulse's unified positions (A=south/B-phys, B=east/A-phys, etc.
    // OR keep logical A->A, B->B, X->X, Y->Y? Use Nintendo logical face labels: B->A, A->B, Y->X, X->Y
    // or physical South/East/West/North: on Switch B is South, A is East, Y is West, X is North).
    if (b3 & 0x04) != 0 {
        mask |= buttons::A; // South (Switch B)
    }
    if (b3 & 0x08) != 0 {
        mask |= buttons::B; // East (Switch A)
    }
    if (b3 & 0x01) != 0 {
        mask |= buttons::X; // West (Switch Y)
    }
    if (b3 & 0x02) != 0 {
        mask |= buttons::Y; // North (Switch X)
    }
    if (b3 & 0x40) != 0 {
        mask |= buttons::RB; // R
    }
    if (b4 & 0x01) != 0 {
        mask |= buttons::BACK; // Minus
    }
    if (b4 & 0x02) != 0 {
        mask |= buttons::START; // Plus
    }
    if (b4 & 0x04) != 0 {
        mask |= buttons::RS;
    }
    if (b4 & 0x08) != 0 {
        mask |= buttons::LS;
    }
    if (b4 & 0x10) != 0 {
        mask |= buttons::GUIDE; // Home
    }
    if (b4 & 0x20) != 0 {
        mask |= buttons::TOUCHPAD; // Capture
    }
    if (b5 & 0x01) != 0 {
        mask |= buttons::DPAD_DOWN;
    }
    if (b5 & 0x02) != 0 {
        mask |= buttons::DPAD_UP;
    }
    if (b5 & 0x04) != 0 {
        mask |= buttons::DPAD_RIGHT;
    }
    if (b5 & 0x08) != 0 {
        mask |= buttons::DPAD_LEFT;
    }
    if (b5 & 0x40) != 0 {
        mask |= buttons::LB; // L
    }

    let lt = if (b5 & 0x80) != 0 { 1.0 } else { 0.0 }; // ZL (digital)
    let rt = if (b3 & 0x80) != 0 { 1.0 } else { 0.0 }; // ZR (digital)

    let lx = u16::from(report[6]) | (u16::from(report[7] & 0x0F) << 8);
    let ly = (u16::from(report[7]) >> 4) | (u16::from(report[8]) << 4);
    let rx = u16::from(report[9]) | (u16::from(report[10] & 0x0F) << 8);
    let ry = (u16::from(report[10]) >> 4) | (u16::from(report[11]) << 4);

    let (gyro, accel) = if report.len() >= 49 {
        // Use the most recent IMU frame (sample 2 at offset 37..49) or average all 3.
        let base = 37usize;
        let i16_at = |o: usize| i16::from_le_bytes([report[o], report[o + 1]]);
        let ax = f32::from(i16_at(base)) * SWITCH_ACCEL_SCALE;
        let ay = f32::from(i16_at(base + 2)) * SWITCH_ACCEL_SCALE;
        let az = f32::from(i16_at(base + 4)) * SWITCH_ACCEL_SCALE;
        let gx = f32::from(i16_at(base + 6)) * SWITCH_GYRO_SCALE;
        let gy = f32::from(i16_at(base + 8)) * SWITCH_GYRO_SCALE;
        let gz = f32::from(i16_at(base + 10)) * SWITCH_GYRO_SCALE;
        (Some([gx, gy, gz]), Some([ax, ay, az]))
    } else {
        (None, None)
    };

    Some(GamepadInputFrame {
        device_id: device_id.to_string(),
        timestamp_ms,
        polling_rate_hz,
        buttons: mask,
        left_stick: [norm_12bit_axis(lx), norm_12bit_axis(ly)],
        right_stick: [norm_12bit_axis(rx), norm_12bit_axis(ry)],
        left_trigger: lt,
        right_trigger: rt,
        gyro,
        accel,
        touchpad: None,
        raw_source: "switch_pro".to_string(),
    })
}

/// Enable Switch Pro full `0x30` reporting + IMU (called only when user opens live tester).
pub fn enable_switch_pro_imu_and_full_mode(api: &HidApi, hid_path: &str) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "Switch Pro HID interface not found".to_string())?;
    let dev = open_info(api, info)?;
    let _ = dev.write(&build_subcommand_report(0x03, &[0x30]));
    let _ = dev.write(&build_subcommand_report(0x40, &[0x01]));
    let _ = dev.write(&build_subcommand_report(0x48, &[0x01]));
    Ok(())
}

/// Set the 4 player LEDs on a Switch Pro controller (bits 0..=3 = solid P1..P4, 4..=7 = flash).
pub fn set_switch_pro_player_leds(
    api: &HidApi,
    hid_path: &str,
    led_mask: u8,
) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "Switch Pro HID interface not found".to_string())?;
    let dev = open_info(api, info)?;
    let report = build_subcommand_report(0x30, &[led_mask]);
    dev.write(&report)
        .map_err(|e| format!("Switch Pro player LED command failed: {e}"))?;
    Ok(())
}

/// Trigger HD rumble on Switch Pro.
pub fn set_switch_pro_rumble(
    api: &HidApi,
    hid_path: &str,
    left_motor: u8,
    right_motor: u8,
) -> Result<(), String> {
    let info = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .ok_or_else(|| "Switch Pro HID interface not found".to_string())?;
    let dev = open_info(api, info)?;
    let _ = dev.write(&build_subcommand_report(0x48, &[0x01]));
    let rumble = build_rumble_report(left_motor, right_motor);
    dev.write(&rumble)
        .map_err(|e| format!("Switch Pro rumble failed: {e}"))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn encodes_subcommand_and_rumble_reports() {
        let led = build_subcommand_report(0x30, &[0x05]);
        assert_eq!(led[0], 0x01);
        assert_eq!(led[10], 0x30);
        assert_eq!(led[11], 0x05);

        let rumble = build_rumble_report(120, 0);
        assert_eq!(rumble[0], 0x10);
        assert_ne!(&rumble[2..6], &[0x00, 0x01, 0x40, 0x40]);
        assert_eq!(&rumble[6..10], &[0x00, 0x01, 0x40, 0x40]);
    }

    #[test]
    fn decodes_switch_pro_0x30_report() {
        let mut r = [0u8; 49];
        r[0] = 0x30;
        r[3] = 0x08 | 0x80; // Switch A (East=B) + ZR
        r[5] = 0x02 | 0x80; // D-pad Up + ZL
        // Center sticks (0x800 = 2048 -> [0x00, 0x08, 0x80])
        r[6] = 0x00;
        r[7] = 0x08;
        r[8] = 0x80;
        r[9] = 0x00;
        r[10] = 0x08;
        r[11] = 0x80;
        // Sample 2 accel Z = 4096 (1.0g)
        r[41..43].copy_from_slice(&4096i16.to_le_bytes());

        let frame = decode_switch_pro_input("sw:1", &r, 500, 120.0).unwrap();
        assert_ne!(frame.buttons & buttons::B, 0);
        assert_ne!(frame.buttons & buttons::DPAD_UP, 0);
        assert_eq!(frame.left_trigger, 1.0);
        assert_eq!(frame.right_trigger, 1.0);
        assert!(frame.left_stick[0].abs() < 0.01);
        let accel = frame.accel.unwrap();
        assert!((accel[2] - 1.0).abs() < 0.01);
    }
}
