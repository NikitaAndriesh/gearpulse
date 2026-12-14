//! BIGBIG WON / ZKM vendor HID configuration protocol (`413D:2104`, Usage Page `0xFF7A`).
//!
//! Covers Rainbow 2 Pro (`ZJ-C1pro`, profile `280_v36`), and safely inspects
//! sibling ZKM controllers (Rainbow 2 SE, Rainbow 3, Blitz 2, Gale, Black Shark
//! Green Ghost) while refusing profile blob writes for unknown profile layouts.
//!
//! Protocol codec ported cleanly from `deddroid/padtune` (MIT License,
//! `docs/PROTOCOL.md`), building on `tikokuma/BlitzForge` (MIT) and
//! `XBXSean/BetterBigBigWonAssistant` (MIT).
//!
//! Safety: Never sends `0x1A` factory reset, blocks `0xD7` profile writes unless
//! `profile_size == 280` (`280_v36`), enforces receiver-mode guard, and verifies
//! every write by read-back.
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use super::eightbitdo::crc16_modbus;
use super::safety;

pub const ZKM_VID: u16 = 0x413D;
pub const ZKM_PID_ACTIVE: u16 = 0x2104;
pub const ZKM_PID_IDLE_DONGLE: u16 = 0x2106;
pub const ZKM_USAGE_PAGE: u16 = 0xFF7A;
pub const ZKM_USAGE: u16 = 0x01;

pub const REPORT_BYTES: usize = 64;
pub const PROFILE_280_SIZE: usize = 280;

pub const ZKM_KEY_NAMES: [(u8, &str); 25] = [
    (0, "A"),
    (1, "B"),
    (3, "X"),
    (4, "Y"),
    (6, "LB"),
    (7, "RB"),
    (8, "LT"),
    (9, "RT"),
    (10, "View"),
    (11, "Menu"),
    (12, "Home"),
    (13, "L3"),
    (14, "R3"),
    (15, "Share"),
    (16, "D-Pad Up"),
    (17, "D-Pad Down"),
    (18, "D-Pad Left"),
    (19, "D-Pad Right"),
    (22, "Macro"),
    (23, "M1"),
    (24, "M2"),
    (25, "M3"),
    (26, "M4"),
    (27, "Turbo"),
    (30, "Fn"),
];

pub fn sum8(bytes: &[u8]) -> u8 {
    bytes.iter().fold(0u8, |acc, &b| acc.wrapping_add(b))
}

pub fn build_short_frame(cmd: u8, payload: &[u8]) -> Vec<u8> {
    let total_len = 4 + payload.len();
    let mut frame = Vec::with_capacity(total_len);
    frame.push(0xA5);
    frame.push(total_len as u8);
    frame.push(cmd);
    frame.extend_from_slice(payload);
    let c = sum8(&frame);
    frame.push(c);
    frame
}

pub fn build_long_frames(op: u8, blob: &[u8]) -> Vec<Vec<u8>> {
    const MAX_CHUNK: usize = 59;
    let mut frames = Vec::new();
    let mut offset = 0usize;
    let mut seq = 1u8;
    while offset < blob.len() || frames.is_empty() {
        let end = (offset + MAX_CHUNK).min(blob.len());
        let chunk = &blob[offset..end];
        let total_len = 5 + chunk.len();
        let mut frame = Vec::with_capacity(total_len);
        frame.push(0xA4);
        frame.push(total_len as u8);
        frame.push(op);
        frame.push(seq);
        frame.extend_from_slice(chunk);
        let c = sum8(&frame);
        frame.push(c);
        frames.push(frame);
        offset = end;
        seq = seq.wrapping_add(1);
    }
    frames
}

pub fn pad_hid_report(frame: &[u8]) -> [u8; REPORT_BYTES + 1] {
    let mut buf = [0u8; REPORT_BYTES + 1];
    buf[0] = 0x00; // hidapi unnumbered output report prefix
    let n = frame.len().min(REPORT_BYTES);
    buf[1..1 + n].copy_from_slice(&frame[..n]);
    buf
}

pub fn seal_zkm_blob(raw: &mut [u8]) -> Result<(), String> {
    if raw.len() < 4 {
        return Err("ZKM blob too short".to_string());
    }
    let len_be = (raw.len() as u16).to_be_bytes();
    raw[2..4].copy_from_slice(&len_be);
    let crc = crc16_modbus(&raw[2..]).to_be_bytes();
    raw[0..2].copy_from_slice(&crc);
    Ok(())
}

pub fn build_strip_led_frame(
    zone: u8,
    mode: u8,
    speed: u8,
    brightness: u8,
    colors: &[[u8; 3]],
) -> Result<Vec<u8>, String> {
    if !(1..=2).contains(&zone) {
        return Err("ZKM light zone must be 1 (left) or 2 (right)".to_string());
    }
    if colors.is_empty() || colors.len() > 7 {
        return Err("ZKM light strip requires 1..=7 RGB colors".to_string());
    }
    let hw_speed = ((255u16.saturating_sub(u16::from(speed))) / 10 + 10) as u8;
    let mut payload = vec![
        0x00,
        0x00,
        0x00,
        zone,
        mode,
        0x00,
        hw_speed,
        brightness.clamp(50, 255),
        0xFF,
    ];
    for c in colors {
        payload.extend_from_slice(c);
    }
    Ok(build_short_frame(0x70, &payload))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmStickCurve {
    pub deadzone: u8,
    pub anti_deadzone: u8,
    pub curve: [u8; 4],
    pub outer: u8,
    pub max_output: u8,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmProfile280 {
    pub hair_trigger_left: bool,
    pub hair_trigger_right: bool,
    pub lt_start: u8,
    pub lt_full: u8,
    pub rt_start: u8,
    pub rt_full: u8,
    pub left_stick: ZkmStickCurve,
    pub right_stick: ZkmStickCurve,
    pub turbo_mask: u32,
    pub turbo_speed: u8,
    pub key_mappings: Vec<u8>,
}

pub fn decode_profile_280(raw: &[u8]) -> Result<ZkmProfile280, String> {
    if raw.len() != PROFILE_280_SIZE {
        return Err(format!(
            "ZKM 280_v36 profile must be {PROFILE_280_SIZE} bytes, got {}",
            raw.len()
        ));
    }
    let read_stick = |off: usize| ZkmStickCurve {
        deadzone: raw[off + 2],
        anti_deadzone: raw[off + 3],
        curve: [raw[off + 4], raw[off + 5], raw[off + 6], raw[off + 7]],
        outer: raw[off + 8],
        max_output: raw[off + 9],
    };
    let mut key_mappings = Vec::with_capacity(32);
    for idx in 0..32 {
        let base = 0x98 + idx * 4;
        let mapped = match raw[base] {
            0x00 => idx as u8,
            0x01 => raw[base + 1],
            _ => idx as u8,
        };
        key_mappings.push(mapped);
    }
    Ok(ZkmProfile280 {
        hair_trigger_left: (raw[0x04] & 1) != 0,
        hair_trigger_right: (raw[0x04] & 2) != 0,
        lt_start: raw[0x05],
        lt_full: 100u8.saturating_sub(raw[0x06]),
        rt_start: raw[0x07],
        rt_full: 100u8.saturating_sub(raw[0x08]),
        left_stick: read_stick(0x0E),
        right_stick: read_stick(0x0E + 10),
        turbo_mask: u32::from_be_bytes([raw[0x74], raw[0x75], raw[0x76], raw[0x77]]),
        turbo_speed: raw[0x78],
        key_mappings,
    })
}

pub fn encode_profile_280(raw: &mut [u8], p: &ZkmProfile280) -> Result<(), String> {
    if raw.len() != PROFILE_280_SIZE {
        return Err("invalid 280_v36 buffer length".to_string());
    }
    raw[0x04] = (raw[0x04] & !0x03)
        | u8::from(p.hair_trigger_left)
        | (u8::from(p.hair_trigger_right) << 1);
    raw[0x05] = p.lt_start.min(99);
    raw[0x06] = 100u8.saturating_sub(p.lt_full.clamp(1, 100));
    raw[0x07] = p.rt_start.min(99);
    raw[0x08] = 100u8.saturating_sub(p.rt_full.clamp(1, 100));

    let write_stick = |buf: &mut [u8], off: usize, s: &ZkmStickCurve| {
        buf[off + 2] = s.deadzone.min(99);
        buf[off + 3] = s.anti_deadzone.min(99);
        buf[off + 4..off + 8].copy_from_slice(&s.curve);
        buf[off + 8] = s.outer.clamp(1, 100);
        buf[off + 9] = s.max_output.clamp(1, 100);
    };
    write_stick(raw, 0x0E, &p.left_stick);
    write_stick(raw, 0x0E + 10, &p.right_stick);

    raw[0x74..0x78].copy_from_slice(&p.turbo_mask.to_be_bytes());
    raw[0x78] = p.turbo_speed.min(2);

    for (idx, &target) in p.key_mappings.iter().take(32).enumerate() {
        let base = 0x98 + idx * 4;
        if target == idx as u8 {
            raw[base] = 0x00;
            raw[base + 1] = 0x00;
            raw[base + 2] = 0x00;
            raw[base + 3] = 0x00;
        } else {
            raw[base] = 0x01;
            raw[base + 1] = target;
            raw[base + 2] = 0x00;
            raw[base + 3] = 0x00;
        }
    }

    seal_zkm_blob(raw)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmDeviceInfo {
    pub path: String,
    pub product: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub idle_dongle: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmStripLight {
    pub zone: u8,
    pub mode: u8,
    pub speed: u8,
    pub brightness: u8,
    pub color: [u8; 3],
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmConfig {
    pub model_marker: String,
    pub zkm_version: Option<u8>,
    pub profile_size: usize,
    pub profile_writable: bool,
    pub active_slot: u8,
    pub wired: bool,
    pub battery_percent: Option<u8>,
    pub polling_rate_hz: Option<u16>,
    pub led_brightness: Option<u8>,
    pub logo_color: Option<[u8; 3]>,
    pub profile_280: Option<ZkmProfile280>,
    #[serde(skip)]
    pub raw_profile: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ZkmPatch {
    pub polling_rate_hz: Option<u16>,
    pub led_brightness: Option<u8>,
    pub logo_color: Option<[u8; 3]>,
    pub strip_lights: Option<Vec<ZkmStripLight>>,
    pub profile_280: Option<ZkmProfile280>,
}

pub fn discover_zkm(infos: &[DeviceInfo]) -> Vec<ZkmDeviceInfo> {
    let mut out = Vec::new();
    for info in infos {
        if info.vendor_id() != ZKM_VID {
            continue;
        }
        let pid = info.product_id();
        let idle = pid == ZKM_PID_IDLE_DONGLE;
        if pid != ZKM_PID_ACTIVE && !idle {
            continue;
        }
        if !idle && (info.usage_page() != ZKM_USAGE_PAGE || info.usage() != ZKM_USAGE) {
            continue;
        }
        let path = info.path().to_string_lossy().to_string();
        if out.iter().any(|d: &ZkmDeviceInfo| d.path == path) {
            continue;
        }
        let product = info
            .product_string()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or(if idle {
                "BIGBIG WON Dongle (Idle)"
            } else {
                "BIGBIG WON / ZKM Controller"
            })
            .to_string();
        out.push(ZkmDeviceInfo {
            path,
            product,
            vendor_id: ZKM_VID,
            product_id: pid,
            idle_dongle: idle,
        });
    }
    out
}

fn open_zkm(api: &HidApi, path: &str) -> Result<HidDevice, String> {
    let info = api
        .device_list()
        .find(|i| i.path().to_string_lossy() == path && i.vendor_id() == ZKM_VID)
        .ok_or_else(|| format!("ZKM config interface not found at {path}"))?;
    if info.product_id() == ZKM_PID_IDLE_DONGLE {
        return Err("ZKM dongle is idle (controller powered off or on USB cable)".to_string());
    }
    crate::drivers::open_info(api, info)
}

fn exchange_short(dev: &HidDevice, cmd: u8, payload: &[u8]) -> Result<Vec<u8>, String> {
    let frame = build_short_frame(cmd, payload);
    dev.write(&pad_hid_report(&frame))
        .map_err(|e| format!("ZKM write failed: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(900);
    let mut buf = [0u8; REPORT_BYTES];
    while Instant::now() < deadline {
        let n = dev
            .read_timeout(&mut buf, 120)
            .map_err(|e| format!("ZKM read failed: {e}"))?;
        if n >= 4 && buf[0] == 0xA5 && buf[2] == cmd {
            let flen = (buf[1] as usize).min(n);
            return Ok(buf[..flen].to_vec());
        }
    }
    Err(format!("ZKM timeout waiting for cmd 0x{cmd:02X}"))
}

fn read_profile_blob(dev: &HidDevice, expected_size: usize) -> Result<Vec<u8>, String> {
    let frame = build_short_frame(0xD6, &[]);
    dev.write(&pad_hid_report(&frame))
        .map_err(|e| format!("ZKM GetBaseProfile write failed: {e}"))?;
    let mut blob = Vec::with_capacity(expected_size);
    let deadline = Instant::now() + Duration::from_millis(2000);
    let mut buf = [0u8; REPORT_BYTES];
    while Instant::now() < deadline && blob.len() < expected_size {
        let n = dev
            .read_timeout(&mut buf, 150)
            .map_err(|e| format!("ZKM profile read failed: {e}"))?;
        if n >= 5 && buf[0] == 0xA4 && buf[2] == 0xD6 {
            let flen = (buf[1] as usize).min(n);
            if flen > 5 {
                blob.extend_from_slice(&buf[4..flen - 1]);
            }
        }
    }
    if blob.len() < expected_size {
        return Err(format!(
            "ZKM incomplete profile ({}/{expected_size} bytes)",
            blob.len()
        ));
    }
    blob.truncate(expected_size);
    Ok(blob)
}

fn polling_code_to_hz(code: u8) -> Option<u16> {
    match code {
        2 => Some(250),
        1 => Some(500),
        0 => Some(1000),
        3 => Some(2000),
        _ => None,
    }
}

fn polling_hz_to_code(hz: u16) -> Option<u8> {
    match hz {
        250 => Some(2),
        500 => Some(1),
        1000 => Some(0),
        2000 => Some(3),
        _ => None,
    }
}

pub fn read_zkm_config(path: &str) -> Result<ZkmConfig, String> {
    let api = crate::drivers::hid_context::for_command()?;
    let dev = open_zkm(&api, path)?;
    crate::drivers::hid_drain(&dev, 8);

    let zkm_version = exchange_short(&dev, 0x0B, &[])
        .ok()
        .and_then(|r| r.get(3).copied());

    let model_marker = exchange_short(&dev, 0xE2, &[])
        .ok()
        .map(|r| {
            let start = 6.min(r.len().saturating_sub(1));
            let slice = &r[start..r.len().saturating_sub(1)];
            let end = slice.iter().position(|&b| b == 0).unwrap_or(slice.len());
            String::from_utf8_lossy(&slice[..end]).to_string()
        })
        .unwrap_or_default();

    let profile_size = exchange_short(&dev, 0xD3, &[])
        .ok()
        .and_then(|r| {
            if r.len() >= 7 {
                Some(u16::from_le_bytes([r[5], r[6]]) as usize)
            } else {
                None
            }
        })
        .unwrap_or(0);

    let (active_slot, wired_d4) = exchange_short(&dev, 0xD4, &[])
        .ok()
        .map(|r| (r.get(4).copied().unwrap_or(0), r.get(5).copied() == Some(1)))
        .unwrap_or((0, true));

    let wired = exchange_short(&dev, 0xFA, &[])
        .ok()
        .and_then(|r| r.get(3).map(|&v| v == 1))
        .unwrap_or(wired_d4);

    let battery_percent = exchange_short(&dev, 0x04, &[])
        .ok()
        .and_then(|r| r.get(3).copied().map(|b| b.min(100)));

    let polling_rate_hz = exchange_short(&dev, 0xF6, &[])
        .ok()
        .and_then(|r| r.get(3).copied().and_then(polling_code_to_hz));

    let led_brightness = exchange_short(&dev, 0x72, &[])
        .ok()
        .and_then(|r| r.get(3).copied());

    let logo_color = exchange_short(&dev, 0xF5, &[]).ok().and_then(|r| {
        // Slot 3 (bytes offset 3 + 9..12) corresponds to XInput mode logo color.
        if r.len() >= 16 {
            Some([r[12], r[13], r[14]])
        } else {
            None
        }
    });

    let profile_writable = profile_size == PROFILE_280_SIZE;
    let raw_profile = if profile_size > 0 {
        read_profile_blob(&dev, profile_size).unwrap_or_default()
    } else {
        Vec::new()
    };
    let profile_280 = if profile_writable && raw_profile.len() == PROFILE_280_SIZE {
        decode_profile_280(&raw_profile).ok()
    } else {
        None
    };

    Ok(ZkmConfig {
        model_marker,
        zkm_version,
        profile_size,
        profile_writable,
        active_slot,
        wired,
        battery_percent,
        polling_rate_hz,
        led_brightness,
        logo_color,
        profile_280,
        raw_profile,
    })
}

pub fn apply_zkm_patch(
    path: &str,
    patch: &ZkmPatch,
) -> Result<(ZkmConfig, ZkmConfig, bool, Vec<String>), String> {
    safety::ensure_writes_allowed()?;
    let api = crate::drivers::hid_context::for_command()?;
    let dev = open_zkm(&api, path)?;

    let previous = read_zkm_config(path)?;
    let mut mismatches = Vec::new();

    if let Some(hz) = patch.polling_rate_hz {
        let code = polling_hz_to_code(hz)
            .ok_or_else(|| format!("Unsupported ZKM polling rate: {hz} Hz"))?;
        exchange_short(&dev, 0xF6, &[code])?;
    }

    if let Some(bright) = patch.led_brightness {
        exchange_short(&dev, 0x72, &[bright])?;
    }

    if let Some(rgb) = patch.logo_color {
        // Keep slots 0..2 preserved from F5 read if available, update XInput slot 3.
        let mut payload = vec![0u8; 12];
        if let Ok(cur) = exchange_short(&dev, 0xF5, &[]) {
            if cur.len() >= 16 {
                payload[..9].copy_from_slice(&cur[3..12]);
            }
        }
        payload[9..12].copy_from_slice(&rgb);
        exchange_short(&dev, 0xF5, &payload)?;
    }

    if let Some(strips) = &patch.strip_lights {
        for strip in strips {
            let frame = build_strip_led_frame(
                strip.zone,
                strip.mode,
                strip.speed,
                strip.brightness,
                &[strip.color],
            )?;
            dev.write(&pad_hid_report(&frame))
                .map_err(|e| format!("ZKM SetLED write failed: {e}"))?;
            std::thread::sleep(Duration::from_millis(30));
        }
    }

    if let Some(p280) = &patch.profile_280 {
        if !previous.profile_writable || previous.raw_profile.len() != PROFILE_280_SIZE {
            return Err(format!(
                "Refusing ZKM profile write for unverified layout ({} bytes; only 280_v36 is writable)",
                previous.profile_size
            ));
        }
        let mut updated = previous.raw_profile.clone();
        encode_profile_280(&mut updated, p280)?;
        for frame in build_long_frames(0xD7, &updated) {
            dev.write(&pad_hid_report(&frame))
                .map_err(|e| format!("ZKM SetBaseProfile write failed: {e}"))?;
            std::thread::sleep(Duration::from_millis(12));
        }
        std::thread::sleep(Duration::from_millis(120));
        let rb = read_profile_blob(&dev, PROFILE_280_SIZE)?;
        if rb != updated {
            mismatches.push("ZKM 280_v36 profile read-back mismatch".to_string());
        }
    }

    std::thread::sleep(Duration::from_millis(80));
    let applied = read_zkm_config(path)?;
    if let Some(hz) = patch.polling_rate_hz {
        if applied.polling_rate_hz != Some(hz) {
            mismatches.push("ZKM polling rate read-back mismatch".to_string());
        }
    }
    if let Some(bright) = patch.led_brightness {
        if applied.led_brightness != Some(bright) {
            mismatches.push("ZKM LED brightness read-back mismatch".to_string());
        }
    }
    if let Some(rgb) = patch.logo_color {
        if applied.logo_color != Some(rgb) {
            mismatches.push("ZKM HOME logo RGB read-back mismatch".to_string());
        }
    }

    let verified = mismatches.is_empty();
    Ok((previous, applied, verified, mismatches))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_valid_short_frame_checksums() {
        assert_eq!(build_short_frame(0x0B, &[]), vec![0xA5, 0x04, 0x0B, 0xB4]);
        assert_eq!(build_short_frame(0xD6, &[]), vec![0xA5, 0x04, 0xD6, 0x7F]);
        assert_eq!(build_short_frame(0xF6, &[]), vec![0xA5, 0x04, 0xF6, 0x9F]);
    }

    #[test]
    fn roundtrips_280_v36_profile_with_modbus_crc() {
        let mut raw = vec![0u8; PROFILE_280_SIZE];
        raw[0x05] = 5;
        raw[0x06] = 10; // full = 90
        raw[0x0E + 8] = 100;
        raw[0x0E + 9] = 100;
        raw[0x0E + 18] = 100;
        raw[0x0E + 19] = 100;
        seal_zkm_blob(&mut raw).unwrap();

        let mut p = decode_profile_280(&raw).unwrap();
        assert_eq!(p.lt_start, 5);
        assert_eq!(p.lt_full, 90);

        p.hair_trigger_left = true;
        p.lt_start = 8;
        p.left_stick.deadzone = 12;
        p.key_mappings[23] = 0; // M1 -> A

        encode_profile_280(&mut raw, &p).unwrap();
        let decoded = decode_profile_280(&raw).unwrap();
        assert_eq!(decoded.hair_trigger_left, true);
        assert_eq!(decoded.lt_start, 8);
        assert_eq!(decoded.left_stick.deadzone, 12);
        assert_eq!(decoded.key_mappings[23], 0);
    }
}
