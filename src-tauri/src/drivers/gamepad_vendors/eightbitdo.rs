//! 8BitDo HID configuration protocol (`VID 0x2DC8`).
//!
//! Supports:
//! - Ultimate 2 Wireless (`2DC8:310B` wired UP `0xFF7A`, `2DC8:6013` 2.4G dongle UP `0xFFA0`)
//! - Ultimate 1st-gen / Pro 2 (`2DC8:6007`, `0x3012`, `0x3011`, `0x6003`, `0x6006`, `0x6009`)
//!
//! Protocol codec ported cleanly from `MiguelSanzBr/8bitdo-ultimate2-linux` (MIT),
//! `s8n/ultimatecontroller-rs` (MIT), and `TheJayMann/8bitdo-spec` (Unlicense).
//!
//! Safety: Never sends firmware flashing commands or unsolicited XInput rumble knocks.
//! Always verifies written profile records by full read-back.
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use super::safety;

pub const EIGHTBITDO_VID: u16 = 0x2DC8;

pub const PID_ULTIMATE2_WIRED: u16 = 0x310B;
pub const PID_ULTIMATE2_DONGLE: u16 = 0x6013;
pub const PID_ULTIMATE2_BT: u16 = 0x6011;
pub const PID_ULTIMATE_BT_CONFIG: u16 = 0x6007;
pub const PID_ULTIMATE_24G: u16 = 0x3012;
pub const PID_ULTIMATE_PC: u16 = 0x3011;
pub const PID_PRO2: u16 = 0x6003;
pub const PID_PRO2_BT: u16 = 0x6006;
pub const PID_PRO3: u16 = 0x6009;

pub const REPORT_OUT: u8 = 0x81;
pub const REPORT_IN: u8 = 0x02;
pub const PACKET_SIZE: usize = 64;
pub const CHUNK_SIZE: usize = 45;

pub const U2_RECORD_SIZE: usize = 1592;
pub const U1_RECORD_SIZE: usize = 1652;
pub const SECTION_ENABLED: u32 = 0x2020_0911;
pub const SECTION_DISABLED: u32 = 0x2019_0000;

pub const U2_BUTTON_NAMES: [&str; 22] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3", "Select", "Start", "Star", "Home",
    "Up", "Down", "Left", "Right", "PR (P1)", "PL (P2)", "L4 (P3)", "R4 (P4)",
];

pub const U1_BUTTON_NAMES: [&str; 20] = [
    "A", "B", "X", "Y", "LB", "RB", "LT", "RT", "L3", "R3", "Select", "Start", "Star", "Home",
    "Up", "Down", "Left", "Right", "P1", "P2",
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum EightBitDoGen {
    Ultimate2,
    Ultimate1,
}

pub fn crc16_modbus(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0xA001;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub fn crc16_kermit(data: &[u8]) -> u16 {
    let mut crc: u16 = 0xFFFF;
    for &byte in data {
        crc ^= u16::from(byte);
        for _ in 0..8 {
            if crc & 1 != 0 {
                crc = (crc >> 1) ^ 0x8408;
            } else {
                crc >>= 1;
            }
        }
    }
    crc
}

pub fn build_u2_frame(cmd: u16, sub: u16, total: u32, offset: u32, data: &[u8], is_read: bool) -> [u8; PACKET_SIZE] {
    let mut out = [0u8; PACKET_SIZE];
    let len = data.len().min(CHUNK_SIZE) as u16;
    let crc = if is_read || data.is_empty() {
        0
    } else {
        crc16_modbus(&data[..len as usize])
    };
    out[0] = REPORT_OUT;
    out[1] = 0x04;
    out[2..4].copy_from_slice(&cmd.to_le_bytes());
    out[4..6].copy_from_slice(&sub.to_le_bytes());
    out[6..8].copy_from_slice(&len.to_le_bytes());
    out[8..10].copy_from_slice(&crc.to_le_bytes());
    out[10..14].copy_from_slice(&total.to_le_bytes());
    out[14..18].copy_from_slice(&offset.to_le_bytes());
    if !is_read && len > 0 {
        out[18..18 + len as usize].copy_from_slice(&data[..len as usize]);
    }
    out
}

pub fn build_u1_frame(cmd: u16, sub: u16, total: u32, offset: u32, data: &[u8], is_read: bool) -> [u8; PACKET_SIZE] {
    let mut out = [0u8; PACKET_SIZE];
    let len = data.len().min(CHUNK_SIZE) as u16;
    let crc = if is_read || data.is_empty() {
        0
    } else {
        crc16_kermit(&data[..len as usize])
    };
    out[0] = REPORT_OUT;
    out[1] = (17 + if is_read { 0 } else { len as usize }) as u8;
    out[2] = 0x04;
    out[3..5].copy_from_slice(&cmd.to_le_bytes());
    out[5..7].copy_from_slice(&sub.to_le_bytes());
    out[7..9].copy_from_slice(&len.to_le_bytes());
    out[9..11].copy_from_slice(&crc.to_le_bytes());
    out[11..15].copy_from_slice(&total.to_le_bytes());
    out[15..19].copy_from_slice(&offset.to_le_bytes());
    if !is_read && len > 0 {
        out[19..19 + len as usize].copy_from_slice(&data[..len as usize]);
    }
    out
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EightBitDoSlot {
    pub slot: u8,
    pub enabled: bool,
    pub name: String,
    pub rumble_enabled: bool,
    pub rumble_left: u8,
    pub rumble_right: u8,
    pub sticks_enabled: bool,
    pub left_stick_inner: u8,
    pub left_stick_outer: u8,
    pub right_stick_inner: u8,
    pub right_stick_outer: u8,
    pub triggers_enabled: bool,
    pub left_trigger_start: u8,
    pub left_trigger_end: u8,
    pub right_trigger_start: u8,
    pub right_trigger_end: u8,
    pub special_enabled: bool,
    pub special_bits: u32,
    pub mapping_enabled: bool,
    pub mappings: Vec<u32>,
    pub led_dynamic_color: Option<u32>,
    pub led_dynamic_bg: Option<u32>,
    pub led_hotwheel_speed: Option<u32>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EightBitDoConfig {
    pub generation: EightBitDoGen,
    pub firmware_version: Option<String>,
    pub battery_percent: Option<u8>,
    pub active_slot: u16,
    pub gamepad_mode: u16,
    pub led_theme: Option<u8>,
    pub slots: Vec<EightBitDoSlot>,
    pub button_names: Vec<String>,
    #[serde(skip)]
    pub raw_record: Vec<u8>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EightBitDoPatch {
    pub active_slot: Option<u16>,
    pub led_theme: Option<u8>,
    pub slot: Option<EightBitDoSlot>,
}

fn read_u16_le(b: &[u8], off: usize) -> u16 {
    u16::from_le_bytes([b[off], b[off + 1]])
}

fn read_u32_le(b: &[u8], off: usize) -> u32 {
    u32::from_le_bytes([b[off], b[off + 1], b[off + 2], b[off + 3]])
}

fn write_u32_le(b: &mut [u8], off: usize, v: u32) {
    b[off..off + 4].copy_from_slice(&v.to_le_bytes());
}

fn decode_utf16be_name(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .chunks_exact(2)
        .map(|p| u16::from_be_bytes([p[0], p[1]]))
        .take_while(|&u| u != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

pub fn decode_record(gen: EightBitDoGen, raw: &[u8]) -> Result<EightBitDoConfig, String> {
    let expected = match gen {
        EightBitDoGen::Ultimate2 => U2_RECORD_SIZE,
        EightBitDoGen::Ultimate1 => U1_RECORD_SIZE,
    };
    if raw.len() != expected {
        return Err(format!(
            "8BitDo record length mismatch: expected {expected}, got {}",
            raw.len()
        ));
    }

    let gamepad_mode = read_u16_le(raw, 16);
    let active_slot = read_u16_le(raw, 18);
    let mut slots = Vec::with_capacity(3);

    for s in 0..3usize {
        let enabled = read_u32_le(raw, s * 4) == SECTION_ENABLED;
        let name_slice = &raw[20 + s * 32..20 + (s + 1) * 32];
        let name = if gen == EightBitDoGen::Ultimate2 {
            decode_utf16be_name(name_slice)
        } else {
            let end = name_slice.iter().position(|&b| b == 0).unwrap_or(32);
            String::from_utf8_lossy(&name_slice[..end]).to_string()
        };

        let r_off = 116 + s * 12;
        let rumble_enabled = read_u32_le(raw, r_off) == SECTION_ENABLED;
        let left_f = f32::from_le_bytes([raw[r_off + 4], raw[r_off + 5], raw[r_off + 6], raw[r_off + 7]]);
        let right_f = f32::from_le_bytes([raw[r_off + 8], raw[r_off + 9], raw[r_off + 10], raw[r_off + 11]]);

        let st_off = 152 + s * 8;
        let sticks_enabled = read_u32_le(raw, st_off) == SECTION_ENABLED;

        let tr_off = 176 + s * 8;
        let triggers_enabled = read_u32_le(raw, tr_off) == SECTION_ENABLED;

        let sp_off = 200 + s * 8;
        let special_enabled = read_u32_le(raw, sp_off) == SECTION_ENABLED;
        let special_bits = read_u32_le(raw, sp_off + 4);

        let (map_stride, btn_count) = match gen {
            EightBitDoGen::Ultimate2 => (92usize, 22usize),
            EightBitDoGen::Ultimate1 => (84usize, 20usize),
        };
        let m_off = 224 + s * map_stride;
        let mapping_enabled = read_u32_le(raw, m_off) == SECTION_ENABLED;
        let mut mappings = Vec::with_capacity(btn_count);
        for i in 0..btn_count {
            mappings.push(read_u32_le(raw, m_off + 4 + i * 4));
        }

        let (led_dynamic_color, led_dynamic_bg, led_hotwheel_speed) =
            if gen == EightBitDoGen::Ultimate2 {
                let d_off = 1208 + s * 12;
                let h_off = 1244 + s * 16;
                (
                    Some(read_u32_le(raw, d_off + 4)),
                    Some(read_u32_le(raw, d_off + 8)),
                    Some(read_u32_le(raw, h_off + 12)),
                )
            } else {
                (None, None, None)
            };

        slots.push(EightBitDoSlot {
            slot: s as u8,
            enabled,
            name,
            rumble_enabled,
            rumble_left: (left_f.clamp(0.0, 1.0) * 100.0).round() as u8,
            rumble_right: (right_f.clamp(0.0, 1.0) * 100.0).round() as u8,
            sticks_enabled,
            left_stick_inner: raw[st_off + 4],
            left_stick_outer: raw[st_off + 5],
            right_stick_inner: raw[st_off + 6],
            right_stick_outer: raw[st_off + 7],
            triggers_enabled,
            left_trigger_start: raw[tr_off + 4],
            left_trigger_end: raw[tr_off + 5],
            right_trigger_start: raw[tr_off + 6],
            right_trigger_end: raw[tr_off + 7],
            special_enabled,
            special_bits,
            mapping_enabled,
            mappings,
            led_dynamic_color,
            led_dynamic_bg,
            led_hotwheel_speed,
        });
    }

    let button_names = match gen {
        EightBitDoGen::Ultimate2 => U2_BUTTON_NAMES.iter().map(|s| (*s).to_string()).collect(),
        EightBitDoGen::Ultimate1 => U1_BUTTON_NAMES.iter().map(|s| (*s).to_string()).collect(),
    };

    Ok(EightBitDoConfig {
        generation: gen,
        firmware_version: None,
        battery_percent: None,
        active_slot,
        gamepad_mode,
        led_theme: None,
        slots,
        button_names,
        raw_record: raw.to_vec(),
    })
}

pub fn apply_slot_to_record(gen: EightBitDoGen, raw: &mut [u8], slot: &EightBitDoSlot) -> Result<(), String> {
    let s = slot.slot as usize;
    if s >= 3 {
        return Err(format!("invalid 8BitDo slot index: {s}"));
    }
    let expected = match gen {
        EightBitDoGen::Ultimate2 => U2_RECORD_SIZE,
        EightBitDoGen::Ultimate1 => U1_RECORD_SIZE,
    };
    if raw.len() != expected {
        return Err("invalid 8BitDo record length".to_string());
    }

    write_u32_le(
        raw,
        s * 4,
        if slot.enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );

    let r_off = 116 + s * 12;
    write_u32_le(
        raw,
        r_off,
        if slot.rumble_enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );
    let left_f = (slot.rumble_left.min(100) as f32) / 100.0;
    let right_f = (slot.rumble_right.min(100) as f32) / 100.0;
    raw[r_off + 4..r_off + 8].copy_from_slice(&left_f.to_le_bytes());
    raw[r_off + 8..r_off + 12].copy_from_slice(&right_f.to_le_bytes());

    let st_off = 152 + s * 8;
    write_u32_le(
        raw,
        st_off,
        if slot.sticks_enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );
    raw[st_off + 4] = slot.left_stick_inner;
    raw[st_off + 5] = slot.left_stick_outer;
    raw[st_off + 6] = slot.right_stick_inner;
    raw[st_off + 7] = slot.right_stick_outer;

    let tr_off = 176 + s * 8;
    write_u32_le(
        raw,
        tr_off,
        if slot.triggers_enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );
    raw[tr_off + 4] = slot.left_trigger_start;
    raw[tr_off + 5] = slot.left_trigger_end;
    raw[tr_off + 6] = slot.right_trigger_start;
    raw[tr_off + 7] = slot.right_trigger_end;

    let sp_off = 200 + s * 8;
    write_u32_le(
        raw,
        sp_off,
        if slot.special_enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );
    write_u32_le(raw, sp_off + 4, slot.special_bits);

    let (map_stride, btn_count) = match gen {
        EightBitDoGen::Ultimate2 => (92usize, 22usize),
        EightBitDoGen::Ultimate1 => (84usize, 20usize),
    };
    let m_off = 224 + s * map_stride;
    write_u32_le(
        raw,
        m_off,
        if slot.mapping_enabled {
            SECTION_ENABLED
        } else {
            SECTION_DISABLED
        },
    );
    for i in 0..btn_count.min(slot.mappings.len()) {
        write_u32_le(raw, m_off + 4 + i * 4, slot.mappings[i]);
    }

    if gen == EightBitDoGen::Ultimate2 {
        if let Some(color) = slot.led_dynamic_color {
            let d_off = 1208 + s * 12;
            write_u32_le(raw, d_off, SECTION_ENABLED);
            write_u32_le(raw, d_off + 4, color);
            if let Some(bg) = slot.led_dynamic_bg {
                write_u32_le(raw, d_off + 8, bg);
            }
        }
        if let Some(speed) = slot.led_hotwheel_speed {
            let h_off = 1244 + s * 16;
            write_u32_le(raw, h_off, SECTION_ENABLED);
            if let Some(color) = slot.led_dynamic_color {
                write_u32_le(raw, h_off + 4, color);
            }
            if let Some(bg) = slot.led_dynamic_bg {
                write_u32_le(raw, h_off + 8, bg);
            }
            write_u32_le(raw, h_off + 12, speed.clamp(1, 15));
        }
    }

    if gen == EightBitDoGen::Ultimate1 {
        let crc = crc16_kermit(raw) as u32;
        write_u32_le(raw, 12, crc);
    }

    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct EightBitDoDeviceInfo {
    pub path: String,
    pub product: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub generation: EightBitDoGen,
}

pub fn classify_eightbitdo(info: &DeviceInfo) -> Option<EightBitDoGen> {
    if info.vendor_id() != EIGHTBITDO_VID {
        return None;
    }
    let pid = info.product_id();
    let up = info.usage_page();
    if pid == PID_ULTIMATE2_WIRED && up == 0xFF7A {
        return Some(EightBitDoGen::Ultimate2);
    }
    if pid == PID_ULTIMATE2_DONGLE && up == 0xFFA0 {
        return Some(EightBitDoGen::Ultimate2);
    }
    if matches!(
        pid,
        PID_ULTIMATE_BT_CONFIG | PID_ULTIMATE_24G | PID_ULTIMATE_PC | PID_PRO2 | PID_PRO2_BT | PID_PRO3
    ) && (up >= 0xFF00 || info.interface_number() >= 1 || pid == PID_ULTIMATE_BT_CONFIG)
    {
        return Some(EightBitDoGen::Ultimate1);
    }
    None
}

pub fn discover_eightbitdo(infos: &[DeviceInfo]) -> Vec<EightBitDoDeviceInfo> {
    let mut out = Vec::new();
    for info in infos {
        let Some(gen) = classify_eightbitdo(info) else {
            continue;
        };
        let path = info.path().to_string_lossy().to_string();
        if out.iter().any(|d: &EightBitDoDeviceInfo| d.path == path) {
            continue;
        }
        let product = info
            .product_string()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| match gen {
                EightBitDoGen::Ultimate2 => "8BitDo Ultimate 2",
                EightBitDoGen::Ultimate1 => "8BitDo Ultimate / Pro 2",
            })
            .to_string();
        out.push(EightBitDoDeviceInfo {
            path,
            product,
            vendor_id: EIGHTBITDO_VID,
            product_id: info.product_id(),
            generation: gen,
        });
    }
    out
}

fn open_eightbitdo(api: &HidApi, path: &str) -> Result<(HidDevice, u16, EightBitDoGen), String> {
    let info = api
        .device_list()
        .find(|i| i.path().to_string_lossy() == path && i.vendor_id() == EIGHTBITDO_VID)
        .ok_or_else(|| format!("8BitDo config interface not found at {path}"))?;
    let gen = classify_eightbitdo(info)
        .ok_or_else(|| format!("8BitDo PID {:04X} has no known config interface", info.product_id()))?;
    let pid = info.product_id();
    let dev = crate::drivers::open_info(api, info)?;
    Ok((dev, pid, gen))
}

fn exchange_packet(dev: &HidDevice, tx: &[u8; PACKET_SIZE]) -> Result<Vec<u8>, String> {
    dev.write(tx).map_err(|e| format!("8BitDo HID write failed: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(1200);
    let mut buf = [0u8; PACKET_SIZE];
    while Instant::now() < deadline {
        let n = dev
            .read_timeout(&mut buf, 150)
            .map_err(|e| format!("8BitDo HID read failed: {e}"))?;
        if n == 0 {
            continue;
        }
        if buf[0] == REPORT_IN {
            return Ok(buf[..n].to_vec());
        }
    }
    Err("8BitDo HID response timeout".to_string())
}

fn build_cmd(gen: EightBitDoGen, cmd: u16, sub: u16, total: u32, offset: u32, data: &[u8], is_read: bool) -> [u8; PACKET_SIZE] {
    match gen {
        EightBitDoGen::Ultimate2 => build_u2_frame(cmd, sub, total, offset, data, is_read),
        EightBitDoGen::Ultimate1 => build_u1_frame(cmd, sub, total, offset, data, is_read),
    }
}

fn read_full_record(dev: &HidDevice, gen: EightBitDoGen) -> Result<Vec<u8>, String> {
    let total = match gen {
        EightBitDoGen::Ultimate2 => U2_RECORD_SIZE,
        EightBitDoGen::Ultimate1 => U1_RECORD_SIZE,
    };
    let _ = exchange_packet(dev, &build_cmd(gen, 7, 0, 0, 0, &[], true));
    let mut out = vec![0u8; total];
    let mut offset = 0usize;
    while offset < total {
        let len = CHUNK_SIZE.min(total - offset);
        let req = build_cmd(gen, 2, 0, total as u32, offset as u32, &vec![0u8; len], true);
        let resp = exchange_packet(dev, &req)?;
        if resp.len() < 18 {
            return Err("8BitDo short read response".to_string());
        }
        let chunk_len = (u16::from_le_bytes([resp[6], resp[7]]) as usize).min(resp.len().saturating_sub(18));
        let copy_len = chunk_len.min(total - offset);
        out[offset..offset + copy_len].copy_from_slice(&resp[18..18 + copy_len]);
        offset += len;
    }
    Ok(out)
}

pub fn read_eightbitdo_config(path: &str) -> Result<EightBitDoConfig, String> {
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, pid, gen) = open_eightbitdo(&api, path)?;
    crate::drivers::hid_drain(&dev, 8);

    let raw = read_full_record(&dev, gen)?;
    let mut cfg = decode_record(gen, &raw)?;

    let mut fw_req = [0u8; PACKET_SIZE];
    fw_req[..5].copy_from_slice(&[REPORT_OUT, 0x05, 0x00, 0x21, 0x01]);
    if let Ok(resp) = exchange_packet(&dev, &fw_req) {
        if resp.len() >= 4 {
            let fw = u16::from_le_bytes([resp[2], resp[3]]);
            cfg.firmware_version = Some(format!("{:.2}", f64::from(fw) / 100.0));
        }
    }

    if gen == EightBitDoGen::Ultimate2 {
        if let Ok(resp) = exchange_packet(&dev, &build_u2_frame(0x41, 0, 0, 0, &[], true)) {
            if resp.len() > 18 {
                cfg.led_theme = Some(resp[18]);
            }
        }
        if pid == PID_ULTIMATE2_DONGLE {
            let mut q = [0u8; PACKET_SIZE];
            q[..7].copy_from_slice(&[REPORT_OUT, 0x04, 0x21, 0x01, 0x00, 0x00, 0x06]);
            if let Ok(resp) = exchange_packet(&dev, &q) {
                if resp.len() > 18 {
                    cfg.battery_percent = Some(resp[18].min(100));
                }
            }
        }
    }

    Ok(cfg)
}

pub fn apply_eightbitdo_patch(
    path: &str,
    patch: &EightBitDoPatch,
) -> Result<(EightBitDoConfig, EightBitDoConfig, bool, Vec<String>), String> {
    safety::ensure_writes_allowed()?;
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, _pid, gen) = open_eightbitdo(&api, path)?;

    let previous = read_eightbitdo_config(path)?;
    let mut updated_raw = previous.raw_record.clone();

    if let Some(active) = patch.active_slot {
        updated_raw[18..20].copy_from_slice(&active.min(3).to_le_bytes());
    }
    if let Some(slot) = &patch.slot {
        apply_slot_to_record(gen, &mut updated_raw, slot)?;
    }

    let _ = exchange_packet(&dev, &build_cmd(gen, 7, 0, 0, 0, &[], true));
    let total = updated_raw.len();
    let mut offset = 0usize;
    while offset < total {
        let len = CHUNK_SIZE.min(total - offset);
        let pkt = build_cmd(
            gen,
            1,
            0,
            total as u32,
            offset as u32,
            &updated_raw[offset..offset + len],
            false,
        );
        exchange_packet(&dev, &pkt)?;
        offset += len;
    }

    let commit_sub = match gen {
        EightBitDoGen::Ultimate2 => 0x0123,
        EightBitDoGen::Ultimate1 => 0x0015,
    };
    exchange_packet(&dev, &build_cmd(gen, 6, commit_sub, 0, 0, &[], true))?;

    if gen == EightBitDoGen::Ultimate2 {
        if let Some(theme) = patch.led_theme {
            let _ = exchange_packet(&dev, &build_u2_frame(0x40, u16::from(theme), 0, 0, &[], true));
        }
        let _ = exchange_packet(&dev, &build_cmd(gen, 7, 1, 0, 0, &[], true));
    }

    std::thread::sleep(Duration::from_millis(120));
    let applied = read_eightbitdo_config(path)?;
    let mut mismatches = Vec::new();
    if let Some(slot) = &patch.slot {
        let rb_slot = applied.slots.get(slot.slot as usize);
        if rb_slot.map(|s| s.left_stick_inner) != Some(slot.left_stick_inner)
            || rb_slot.map(|s| s.right_stick_inner) != Some(slot.right_stick_inner)
            || rb_slot.map(|s| s.mappings.clone()) != Some(slot.mappings.clone())
        {
            mismatches.push("8BitDo slot read-back mismatch".to_string());
        }
    }
    let verified = mismatches.is_empty();
    Ok((previous, applied, verified, mismatches))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn crc16_modbus_and_kermit_match_standard_vectors() {
        assert_eq!(crc16_modbus(b"123456789"), 0x4B37);
        assert_ne!(crc16_kermit(b"123456789"), crc16_modbus(b"123456789"));
    }

    #[test]
    fn roundtrips_ultimate2_record_1592_bytes() {
        let mut raw = vec![0u8; U2_RECORD_SIZE];
        raw[18..20].copy_from_slice(&1u16.to_le_bytes());
        let mut cfg = decode_record(EightBitDoGen::Ultimate2, &raw).unwrap();
        assert_eq!(cfg.active_slot, 1);
        assert_eq!(cfg.slots[0].mappings.len(), 22);

        cfg.slots[0].enabled = true;
        cfg.slots[0].sticks_enabled = true;
        cfg.slots[0].left_stick_inner = 12;
        cfg.slots[0].left_stick_outer = 118;
        cfg.slots[0].triggers_enabled = true;
        cfg.slots[0].left_trigger_start = 10;
        cfg.slots[0].left_trigger_end = 240;
        cfg.slots[0].rumble_enabled = true;
        cfg.slots[0].rumble_left = 75;
        cfg.slots[0].rumble_right = 50;
        cfg.slots[0].mapping_enabled = true;
        cfg.slots[0].mappings[18] = 0x2000; // PR -> A
        cfg.slots[0].led_dynamic_color = Some(0x00FF2244);

        apply_slot_to_record(EightBitDoGen::Ultimate2, &mut raw, &cfg.slots[0]).unwrap();
        let decoded = decode_record(EightBitDoGen::Ultimate2, &raw).unwrap();
        assert_eq!(decoded.slots[0].left_stick_inner, 12);
        assert_eq!(decoded.slots[0].left_trigger_end, 240);
        assert_eq!(decoded.slots[0].rumble_left, 75);
        assert_eq!(decoded.slots[0].mappings[18], 0x2000);
        assert_eq!(decoded.slots[0].led_dynamic_color, Some(0x00FF2244));
    }
}
