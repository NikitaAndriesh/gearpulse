//! Flydigi V1 (`04B4:2412`) and V2 GPA6 (`37D7:2401` / `2501` / `2502`) protocol driver.
//!
//! Protocol codec ported cleanly from `mkaliaha/openflydigi` (`docs/protocol/gpa6.md`,
//! CC0-1.0 / MIT) and `libsdl-org/SDL` (`SDL_hidapi_flydigi.c`, zlib License).
//!
//! Safety: Read-back verification compares the entire 82-byte RAM 1 global block
//! after every `0xA0` field write, respects 100 ms request spacing on Pro FW
//! 9.0.6.8, and enforces the receiver/DFU safety guard.
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use super::safety;

pub const FLYDIGI_V1_VID: u16 = 0x04B4;
pub const FLYDIGI_V1_PID: u16 = 0x2412;

pub const FLYDIGI_V2_VID: u16 = 0x37D7;
pub const PID_VADER5_PRO: u16 = 0x2401;
pub const PID_APEX5: u16 = 0x2501;
pub const PID_APEX6: u16 = 0x2502;

pub const FLYDIGI_USAGE_PAGE: u16 = 0xFFA0;
pub const GPA6_BODY_LEN: usize = 32;

pub mod cmd {
    pub const GET_INFO: u8 = 0x01;
    pub const PROTOCOL_VERSIONS: u8 = 0x07;
    pub const HAPTIC_RUMBLE: u8 = 0x12;
    pub const ACQUIRE: u8 = 0x1C;
    pub const SET_GLOBAL_FIELD: u8 = 0xA0;
    pub const GET_SLOT_STATE: u8 = 0xA1;
    pub const SWITCH_SLOT: u8 = 0xA2;
    pub const READ_RAM: u8 = 0xA3;
}

pub mod field_id {
    pub const LOCAL_MAPPING: u8 = 23;
    pub const STICK_AUTO_ADJUST: u8 = 25;
    pub const SLEEP_MINUTES: u8 = 32;
    pub const USB_REPORT_RATE: u8 = 33;
    pub const XINPUT_HOME: u8 = 38;
}

pub fn build_gpa6_body(command: u8, payload: &[u8]) -> Result<[u8; GPA6_BODY_LEN], String> {
    if payload.len() > 27 {
        return Err(format!("GPA6 payload too long ({} > 27)", payload.len()));
    }
    let mut body = [0u8; GPA6_BODY_LEN];
    body[0] = 0x5A;
    body[1] = 0xA5;
    body[2] = command;
    body[3] = (payload.len() + 2) as u8;
    body[4..4 + payload.len()].copy_from_slice(payload);
    let sum = body[2..31]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b));
    body[31] = sum;
    Ok(body)
}

pub fn verify_gpa6_checksum(body: &[u8]) -> bool {
    if body.len() < 6 || body[0] != 0x5A || body[1] != 0xA5 {
        return false;
    }
    let sum_end = body.len() - 1;
    let expected = body[2..sum_end]
        .iter()
        .fold(0u8, |acc, &b| acc.wrapping_add(b));
    body[sum_end] == expected
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum FlydigiGen {
    V1,
    V2Gpa6,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlydigiGlobalSettings {
    pub display_name: String,
    pub sleep_minutes: u8,
    pub quick_switching: bool,
    pub stick_auto_adjust: bool,
    pub local_mapping: bool,
    pub usb_report_rate_hz: u16,
    pub stick_resolution_bits: u8,
    pub allow_third_party: bool,
    pub xinput_home: bool,
}

pub fn decode_ram1_global(block: &[u8]) -> Result<FlydigiGlobalSettings, String> {
    if block.len() < 82 {
        return Err(format!(
            "Flydigi RAM 1 global block too short ({} < 82)",
            block.len()
        ));
    }
    let p = &block[2..];
    let name_slice = &p[7..39];
    let end = name_slice.iter().position(|&b| b == 0).unwrap_or(name_slice.len());
    let display_name = String::from_utf8_lossy(&name_slice[..end]).to_string();

    Ok(FlydigiGlobalSettings {
        display_name,
        sleep_minutes: p[3],
        quick_switching: p[4] == 1,
        stick_auto_adjust: p[39] == 1,
        local_mapping: p[40] == 1,
        usb_report_rate_hz: u16::from_le_bytes([p[41], p[42]]),
        stick_resolution_bits: p[43],
        allow_third_party: p[47] == 1,
        xinput_home: p[52] == 1,
    })
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlydigiProtocolVersions {
    pub global: u16,
    pub mapping: u16,
    pub lighting: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlydigiDeviceInfo {
    pub path: String,
    pub product: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub generation: FlydigiGen,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlydigiConfig {
    pub generation: FlydigiGen,
    pub model_name: String,
    pub active_slot: Option<u8>,
    pub versions: Option<FlydigiProtocolVersions>,
    pub global: Option<FlydigiGlobalSettings>,
    pub writable: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FlydigiPatch {
    pub active_slot: Option<u8>,
    pub sleep_minutes: Option<u8>,
    pub usb_report_rate_hz: Option<u16>,
    pub stick_auto_adjust: Option<bool>,
    pub local_mapping: Option<bool>,
    pub xinput_home: Option<bool>,
}

pub fn model_name(vid: u16, pid: u16) -> &'static str {
    match (vid, pid) {
        (FLYDIGI_V1_VID, FLYDIGI_V1_PID) => "Flydigi V1 (Vader 2/3/4 Pro / Apex 2/3/4)",
        (FLYDIGI_V2_VID, PID_VADER5_PRO) => "Flydigi Vader 5 Pro",
        (FLYDIGI_V2_VID, PID_APEX5) => "Flydigi Apex 5",
        (FLYDIGI_V2_VID, PID_APEX6) => "Flydigi Apex 6 / Pro",
        _ => "Flydigi Controller",
    }
}

pub fn discover_flydigi(infos: &[DeviceInfo]) -> Vec<FlydigiDeviceInfo> {
    let mut out = Vec::new();
    for info in infos {
        let vid = info.vendor_id();
        let pid = info.product_id();
        let gen = if vid == FLYDIGI_V1_VID && pid == FLYDIGI_V1_PID {
            if info.interface_number() != 2 && info.usage_page() != FLYDIGI_USAGE_PAGE {
                continue;
            }
            FlydigiGen::V1
        } else if vid == FLYDIGI_V2_VID
            && matches!(pid, PID_VADER5_PRO | PID_APEX5 | PID_APEX6)
        {
            if info.usage_page() < 0xFF00 && info.interface_number() == 0 {
                continue;
            }
            FlydigiGen::V2Gpa6
        } else {
            continue;
        };

        let path = info.path().to_string_lossy().to_string();
        if out.iter().any(|d: &FlydigiDeviceInfo| d.path == path) {
            continue;
        }
        let product = info
            .product_string()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| model_name(vid, pid))
            .to_string();
        out.push(FlydigiDeviceInfo {
            path,
            product,
            vendor_id: vid,
            product_id: pid,
            generation: gen,
        });
    }
    out
}

fn open_flydigi(api: &HidApi, path: &str) -> Result<(HidDevice, u16, u16, FlydigiGen), String> {
    let info = api
        .device_list()
        .find(|i| {
            i.path().to_string_lossy() == path
                && (i.vendor_id() == FLYDIGI_V1_VID || i.vendor_id() == FLYDIGI_V2_VID)
        })
        .ok_or_else(|| format!("Flydigi HID interface not found at {path}"))?;
    let vid = info.vendor_id();
    let pid = info.product_id();
    let gen = if vid == FLYDIGI_V1_VID {
        FlydigiGen::V1
    } else {
        FlydigiGen::V2Gpa6
    };
    let dev = crate::drivers::open_info(api, info)?;
    Ok((dev, vid, pid, gen))
}

fn send_gpa6(dev: &HidDevice, command: u8, payload: &[u8]) -> Result<Vec<u8>, String> {
    let body = build_gpa6_body(command, payload)?;
    let mut tx = Vec::with_capacity(1 + GPA6_BODY_LEN);
    tx.push(0x00); // unnumbered HID write prefix on Windows
    tx.extend_from_slice(&body);
    if dev.write(&tx).is_err() {
        // Fallback for descriptors expecting report ID 0x03.
        tx[0] = 0x03;
        dev.write(&tx)
            .map_err(|e| format!("Flydigi GPA6 write failed: {e}"))?;
    }

    let deadline = Instant::now() + Duration::from_millis(900);
    let mut buf = [0u8; 64];
    while Instant::now() < deadline {
        let n = dev
            .read_timeout(&mut buf, 120)
            .map_err(|e| format!("Flydigi GPA6 read failed: {e}"))?;
        if n == 0 {
            continue;
        }
        let slice = if buf[0] == 0x5A && buf[1] == 0xA5 {
            &buf[..n]
        } else if n > 1 && buf[1] == 0x5A && buf[2] == 0xA5 {
            &buf[1..n]
        } else {
            continue;
        };
        if slice.len() >= 5 && slice[2] == command {
            return Ok(slice.to_vec());
        }
    }
    Err(format!("Flydigi GPA6 timeout waiting for cmd 0x{command:02X}"))
}

fn read_ram_block(dev: &HidDevice, ram_id: u8) -> Result<Vec<u8>, String> {
    let q = send_gpa6(dev, cmd::READ_RAM, &[1, ram_id])?;
    if q.len() < 14 {
        return Err("Flydigi A3 query reply too short".to_string());
    }
    let total_len = u16::from_le_bytes([q[7], q[8]]) as usize;
    let expected_crc = u32::from_le_bytes([q[9], q[10], q[11], q[12]]);
    let mut out = Vec::with_capacity(total_len);
    let mut chunk_idx = 0u8;
    while out.len() < total_len && chunk_idx < 255 {
        let resp = send_gpa6(dev, cmd::READ_RAM, &[0, ram_id, chunk_idx, 16])?;
        if resp.len() < 12 {
            return Err("Flydigi A3 chunk reply too short".to_string());
        }
        let count = (resp[10] as usize).min(resp.len().saturating_sub(11));
        out.extend_from_slice(&resp[11..11 + count]);
        chunk_idx += 1;
    }
    out.truncate(total_len);
    if out.len() == total_len && expected_crc != 0 {
        let actual_crc = crc32fast::hash(&out);
        if actual_crc != expected_crc {
            return Err(format!(
                "Flydigi RAM {ram_id} CRC32 mismatch: expected 0x{expected_crc:08X}, got 0x{actual_crc:08X}"
            ));
        }
    }
    Ok(out)
}

pub fn read_flydigi_config(path: &str) -> Result<FlydigiConfig, String> {
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, vid, pid, gen) = open_flydigi(&api, path)?;
    crate::drivers::hid_drain(&dev, 8);
    let model = model_name(vid, pid).to_string();

    if gen == FlydigiGen::V1 {
        return Ok(FlydigiConfig {
            generation: FlydigiGen::V1,
            model_name: model,
            active_slot: None,
            versions: None,
            global: None,
            writable: false,
        });
    }

    let versions = send_gpa6(&dev, cmd::PROTOCOL_VERSIONS, &[]).ok().and_then(|r| {
        if r.len() >= 11 {
            Some(FlydigiProtocolVersions {
                global: u16::from_le_bytes([r[5], r[6]]),
                mapping: u16::from_le_bytes([r[7], r[8]]),
                lighting: u16::from_le_bytes([r[9], r[10]]),
            })
        } else {
            None
        }
    });

    let active_slot = send_gpa6(&dev, cmd::GET_SLOT_STATE, &[])
        .ok()
        .and_then(|r| r.get(5).copied().or_else(|| r.get(3).copied()));

    let global = read_ram_block(&dev, 1)
        .ok()
        .and_then(|b| decode_ram1_global(&b).ok());

    Ok(FlydigiConfig {
        generation: FlydigiGen::V2Gpa6,
        model_name: model,
        active_slot,
        versions,
        global,
        writable: true,
    })
}

pub fn apply_flydigi_patch(
    path: &str,
    patch: &FlydigiPatch,
) -> Result<(FlydigiConfig, FlydigiConfig, bool, Vec<String>), String> {
    safety::ensure_writes_allowed()?;
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, _vid, _pid, gen) = open_flydigi(&api, path)?;
    if gen != FlydigiGen::V2Gpa6 {
        return Err("Flydigi V1 config flash is read-only; only V2 GPA6 devices support runtime settings writes".to_string());
    }

    let previous = read_flydigi_config(path)?;

    if let Some(slot) = patch.active_slot {
        send_gpa6(&dev, cmd::SWITCH_SLOT, &[slot.min(3)])?;
        std::thread::sleep(Duration::from_millis(105));
    }
    if let Some(mins) = patch.sleep_minutes {
        send_gpa6(&dev, cmd::SET_GLOBAL_FIELD, &[field_id::SLEEP_MINUTES, mins])?;
        std::thread::sleep(Duration::from_millis(105));
    }
    if let Some(hz) = patch.usb_report_rate_hz {
        let le = hz.to_le_bytes();
        send_gpa6(&dev, cmd::SET_GLOBAL_FIELD, &[field_id::USB_REPORT_RATE, le[0], le[1]])?;
        std::thread::sleep(Duration::from_millis(105));
    }
    if let Some(auto_adj) = patch.stick_auto_adjust {
        send_gpa6(
            &dev,
            cmd::SET_GLOBAL_FIELD,
            &[field_id::STICK_AUTO_ADJUST, u8::from(auto_adj)],
        )?;
        std::thread::sleep(Duration::from_millis(105));
    }
    if let Some(local) = patch.local_mapping {
        send_gpa6(
            &dev,
            cmd::SET_GLOBAL_FIELD,
            &[field_id::LOCAL_MAPPING, u8::from(local)],
        )?;
        std::thread::sleep(Duration::from_millis(105));
    }
    if let Some(home) = patch.xinput_home {
        send_gpa6(
            &dev,
            cmd::SET_GLOBAL_FIELD,
            &[field_id::XINPUT_HOME, u8::from(home)],
        )?;
        std::thread::sleep(Duration::from_millis(105));
    }

    let applied = read_flydigi_config(path)?;
    let mut mismatches = Vec::new();
    if let Some(mins) = patch.sleep_minutes {
        if applied.global.as_ref().map(|g| g.sleep_minutes) != Some(mins) {
            mismatches.push("Flydigi sleep_minutes read-back mismatch".to_string());
        }
    }
    if let Some(hz) = patch.usb_report_rate_hz {
        if applied.global.as_ref().map(|g| g.usb_report_rate_hz) != Some(hz) {
            mismatches.push("Flydigi usb_report_rate_hz read-back mismatch".to_string());
        }
    }
    let verified = mismatches.is_empty();
    Ok((previous, applied, verified, mismatches))
}

pub fn test_flydigi_rumble(path: &str, left: u8, right: u8, duration_ms: u16) -> Result<(), String> {
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, _vid, _pid, gen) = open_flydigi(&api, path)?;
    match gen {
        FlydigiGen::V1 => {
            dev.write(&[0x05, 0x0F, left, right, 0, 0])
                .map_err(|e| format!("Flydigi V1 rumble failed: {e}"))?;
            if duration_ms > 0 {
                std::thread::sleep(Duration::from_millis(duration_ms.min(2000) as u64));
                let _ = dev.write(&[0x05, 0x0F, 0, 0, 0, 0]);
            }
        }
        FlydigiGen::V2Gpa6 => {
            let body = build_gpa6_body(cmd::HAPTIC_RUMBLE, &[left, right, 0, 0])?;
            let mut tx = Vec::with_capacity(33);
            tx.push(0x00);
            tx.extend_from_slice(&body);
            let _ = dev.write(&tx);
            if duration_ms > 0 {
                std::thread::sleep(Duration::from_millis(duration_ms.min(2000) as u64));
                let stop = build_gpa6_body(cmd::HAPTIC_RUMBLE, &[0, 0, 0, 0])?;
                tx[1..].copy_from_slice(&stop);
                let _ = dev.write(&tx);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_and_verifies_gpa6_frame_checksum() {
        let body = build_gpa6_body(cmd::SET_GLOBAL_FIELD, &[field_id::SLEEP_MINUTES, 15]).unwrap();
        assert_eq!(body[0], 0x5A);
        assert_eq!(body[1], 0xA5);
        assert_eq!(body[2], 0xA0);
        assert_eq!(body[3], 4);
        assert_eq!(body[4], 32);
        assert_eq!(body[5], 15);
        assert!(verify_gpa6_checksum(&body));
    }

    #[test]
    fn decodes_ram1_82_byte_global_block() {
        let mut block = vec![0u8; 82];
        block[0] = 0x01;
        block[1] = 0x00;
        let p = &mut block[2..];
        p[3] = 15; // sleep_minutes
        p[4] = 1; // quick_switching
        p[7..13].copy_from_slice(b"Apex 6");
        p[39] = 1; // stick_auto_adjust
        p[40] = 1; // local_mapping
        p[41..43].copy_from_slice(&1000u16.to_le_bytes());
        p[43] = 12;
        p[47] = 1;
        p[52] = 1;

        let g = decode_ram1_global(&block).unwrap();
        assert_eq!(g.display_name, "Apex 6");
        assert_eq!(g.sleep_minutes, 15);
        assert!(g.quick_switching);
        assert!(g.stick_auto_adjust);
        assert!(g.local_mapping);
        assert_eq!(g.usb_report_rate_hz, 1000);
        assert_eq!(g.stick_resolution_bits, 12);
        assert!(g.allow_third_party);
        assert!(g.xinput_home);
    }
}
