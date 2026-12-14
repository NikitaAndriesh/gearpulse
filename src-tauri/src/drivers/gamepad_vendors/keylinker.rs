//! KeyLinker BLE GATT protocol codec and WinRT transport (ZhiXu ZXD2055 / ZXD2091 family).
//!
//! Covers controllers using Shenzhen ZhiXu's KeyLinker GATT service
//! (`d7f010e0-660d-46e9-96c3-19c4148bdab5`): Manba One / V2, EasySMX X20 / X20 Pro,
//! Machenike G5 Pro V2 / G3 V2, NYXI Flexi / Warrior, abxylute, etc.
//!
//! Protocol codec ported cleanly from `FrenchCaptn/PadTune` (MIT License,
//! `flexi_protocol.py` and `flexi_ble.py`). ZhiXu OUI vendor prefix hints from
//! `AmjadAAYD/Voltgeist` (GPL-3.0-or-later).
//!
//! Safety: GearPulse NEVER accesses the KeyLinker OTA service
//! (`2de516f0-50f5-45d5-a1b2-c3565de543ae`) and refuses all writes if
//! `1A34:F517` (Receiver Update) or `8087:1024` (DFU) is present.
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::time::Duration;

use super::safety;

pub const SERVICE_UUID: &str = "d7f010e0-660d-46e9-96c3-19c4148bdab5";
pub const WRITE_UUID: &str = "d7f010e1-660d-46e9-96c3-19c4148bdab5";
pub const NOTIFY_UUID: &str = "d7f010e2-660d-46e9-96c3-19c4148bdab5";
pub const FORBIDDEN_OTA_SERVICE_UUID: &str = "2de516f0-50f5-45d5-a1b2-c3565de543ae";

/// Known Shenzhen ZhiXu Bluetooth MAC OUI prefixes (first 3 bytes).
pub const ZHIXU_OUI_PREFIXES: [[u8; 3]; 4] = [
    [0x98, 0xB6, 0xE9],
    [0x98, 0xB6, 0xEA],
    [0x98, 0xB6, 0xEC],
    [0x98, 0xB6, 0xED],
];

/// ZhiXu BLE manufacturer company ID observed in Manba One advertisements (`"Blue"` LE).
pub const ZHIXU_MFR_ID: u16 = 0x6C42;

pub const CMD_ACK: u8 = 25; // 0x19
pub const CMD_MODE: u8 = 29; // 0x1D
pub const CMD_DEVICE_INFO: u8 = 30; // 0x1E
pub const CMD_STREAM: u8 = 31; // 0x1F
pub const CMD_WRITE_STICKS: u8 = 49; // 0x31
pub const CMD_WRITE_TRIGGERS: u8 = 50; // 0x32
pub const CMD_WRITE_MOTORS: u8 = 51; // 0x33
pub const CMD_WRITE_REMAP: u8 = 54; // 0x36
pub const CMD_WRITE_LIGHTS: u8 = 55; // 0x37
pub const CMD_READ_LIST: u8 = 176; // 0xB0
pub const CMD_READ_STICKS: u8 = 177; // 0xB1
pub const CMD_READ_TRIGGERS: u8 = 178; // 0xB2
pub const CMD_READ_MOTORS: u8 = 179; // 0xB3
pub const CMD_READ_REMAP: u8 = 182; // 0xB6
pub const CMD_READ_LIGHTS: u8 = 183; // 0xB7

pub const LIST_FEATURES: u8 = 1;
pub const LIST_REMAP_BUTTONS: u8 = 3;
pub const LIST_MACRO_CODES: u8 = 5;

pub const MAX_FRAME: usize = 20;
pub const SLEEP_NEVER_MINUTES: u32 = 357_913;
pub const BUTTON_DISABLED: u16 = 2048;

const TABLE_CRC: [u8; 256] = [
    0, 121, 242, 139, 51, 74, 193, 184, 102, 31, 148, 237, 85, 44, 167, 222, 204, 181, 62, 71, 255,
    134, 13, 116, 170, 211, 88, 33, 153, 224, 107, 18, 79, 54, 189, 196, 124, 5, 142, 247, 41, 80,
    219, 162, 26, 99, 232, 145, 131, 250, 113, 8, 176, 201, 66, 59, 229, 156, 23, 110, 214, 175,
    36, 93, 158, 231, 108, 21, 173, 212, 95, 38, 248, 129, 10, 115, 203, 178, 57, 64, 82, 43, 160,
    217, 97, 24, 147, 234, 52, 77, 198, 191, 7, 126, 245, 140, 209, 168, 35, 90, 226, 155, 16, 105,
    183, 206, 69, 60, 132, 253, 118, 15, 29, 100, 239, 150, 46, 87, 220, 165, 123, 2, 137, 240, 72,
    49, 186, 195, 235, 146, 25, 96, 216, 161, 42, 83, 141, 244, 127, 6, 190, 199, 76, 53, 39, 94,
    213, 172, 20, 109, 230, 159, 65, 56, 179, 202, 114, 11, 128, 249, 164, 221, 86, 47, 151, 238,
    101, 28, 194, 187, 48, 73, 241, 136, 3, 122, 104, 17, 154, 227, 91, 34, 169, 208, 14, 119, 252,
    133, 61, 68, 207, 182, 117, 12, 135, 254, 70, 63, 180, 205, 19, 106, 225, 152, 32, 89, 210, 171,
    185, 192, 75, 50, 138, 243, 120, 1, 223, 166, 45, 84, 236, 149, 30, 103, 58, 67, 200, 177, 9,
    112, 251, 130, 92, 37, 174, 215, 111, 22, 157, 228, 246, 143, 4, 125, 197, 188, 55, 78, 144,
    233, 98, 27, 163, 218, 81, 40,
];

const TABLE_G: [u8; 15] = [51, 99, 157, 121, 242, 219, 162, 26, 170, 33, 139, 232, 116, 211, 88];

const TABLE_H: [u8; 40] = [
    161, 82, 213, 163, 245, 137, 246, 143, 240, 157, 72, 147, 234, 52, 49, 186, 195, 77, 198, 235,
    73, 96, 216, 163, 218, 42, 83, 141, 244, 97, 24, 191, 174, 215, 111, 81, 228, 160, 217, 146,
];

pub fn crc8(data: &[u8]) -> u8 {
    let mut c = 0u8;
    for &b in data {
        c = TABLE_CRC[(c ^ b) as usize];
    }
    c
}

pub fn check_crc(frame: &[u8]) -> bool {
    frame.len() >= 2 && crc8(&frame[..frame.len() - 1]) == frame[frame.len() - 1]
}

/// Scramble a plaintext KeyLinker frame (5..=20 bytes) for transmission on `d7f010e1`.
pub fn scramble(frame: &[u8]) -> Result<Vec<u8>, String> {
    let n = frame.len();
    if !(5..=MAX_FRAME).contains(&n) {
        return Err(format!("invalid KeyLinker frame length: {n}"));
    }
    let b0 = frame[0];
    let b1 = frame[1];
    let b2 = frame[2];
    let b3 = frame[3];
    let sum = b2.wrapping_add(b3);

    let mut out = vec![0u8; n];
    out[0] = b0 ^ sum.wrapping_sub(154);
    out[1] = b1 ^ sum.wrapping_add(155);
    out[2] = b2.wrapping_sub(173) ^ b3;
    out[3] = b3.wrapping_add(191) ^ 219;
    for i in 4..(n - 1) {
        out[i] = frame[i] ^ sum.wrapping_sub(TABLE_G[i - 4]);
    }
    out[n - 1] = frame[n - 1];

    let off = ((out[3] & 2) as usize) * 10;
    for i in 0..n {
        out[i] ^= TABLE_H[off + i];
    }
    Ok(out)
}

/// Unscramble a received notification from `d7f010e2` back into plaintext.
pub fn unscramble(data: &[u8]) -> Result<Vec<u8>, String> {
    let n = data.len();
    if !(5..=MAX_FRAME).contains(&n) {
        return Err(format!("invalid KeyLinker wire frame length: {n}"));
    }
    let off = if ((data[3] ^ TABLE_H[3]) & 2) != 0 {
        20usize
    } else {
        0usize
    };
    let mut t: Vec<u8> = (0..n).map(|i| data[i] ^ TABLE_H[off + i]).collect();
    t[3] = (t[3] ^ 219).wrapping_sub(191);
    t[2] = (t[2] ^ t[3]).wrapping_add(173);
    let sum = t[2].wrapping_add(t[3]);
    t[1] ^= sum.wrapping_add(155);
    t[0] ^= sum.wrapping_sub(154);
    for i in 4..(n - 1) {
        t[i] ^= sum.wrapping_sub(TABLE_G[i - 4]);
    }
    Ok(t)
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Reply {
    pub cmd: u8,
    pub serial: u8,
    pub payload: Vec<u8>,
    pub raw: Vec<u8>,
}

pub fn parse_notification(data: &[u8]) -> Option<Reply> {
    let f = unscramble(data).ok()?;
    if !check_crc(&f) {
        return None;
    }
    Some(Reply {
        cmd: f[0],
        serial: f[2],
        payload: f[4..f.len() - 1].to_vec(),
        raw: f,
    })
}

/// Frame sequencer reproducing KeyLinker's `K()`, `I()`, and `p()` counters.
#[derive(Clone, Debug)]
pub struct FrameBuilder {
    k: u32,
    i: u32,
    p: u32,
    rng_state: u64,
}

impl Default for FrameBuilder {
    fn default() -> Self {
        Self::new(0xA55A_1234_5678_9ABC)
    }
}

impl FrameBuilder {
    pub fn new(seed: u64) -> Self {
        Self {
            k: 0,
            i: 0,
            p: 8,
            rng_state: if seed == 0 { 1 } else { seed },
        }
    }

    fn next_rand(&mut self) -> u8 {
        // Simple xorshift64* PRNG for wire obfuscation salt byte.
        let mut x = self.rng_state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.rng_state = x;
        ((x.wrapping_mul(0x2545_F491_4F6C_DD1D)) >> 56) as u8
    }

    fn serial_k(&mut self) -> u8 {
        self.k = self.k.wrapping_add(1);
        let low = (self.k % 128) as u8;
        if self.k % 2 == 0 {
            low | 0x80
        } else {
            low
        }
    }

    fn serial_i(&mut self, index: u8) -> u8 {
        self.i = self.i.wrapping_add(1);
        let parity = ((self.i % 2) as u8) << 7;
        let idx_bits = (index & 0x0F) << 3;
        let low = (self.i % 8) as u8;
        parity | idx_bits | low
    }

    fn len_p(&mut self, payload_len: usize) -> u8 {
        if self.p == 0 {
            self.p = 8;
        }
        self.p -= 1;
        (((self.p % 8) as u8) << 5) | (((payload_len + 5) & 0x1F) as u8)
    }

    fn finish(header_and_payload: Vec<u8>) -> Vec<u8> {
        let mut out = header_and_payload;
        let c = crc8(&out);
        out.push(c);
        out
    }

    pub fn simple(&mut self, cmd: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 5);
        out.push(cmd);
        out.push((payload.len() + 5) as u8);
        out.push(self.serial_k());
        out.push(self.next_rand());
        out.extend_from_slice(payload);
        Self::finish(out)
    }

    pub fn data(&mut self, cmd: u8, payload: &[u8], index: u8) -> Vec<u8> {
        let mut out = Vec::with_capacity(payload.len() + 5);
        out.push(cmd);
        out.push(self.len_p(payload.len()));
        out.push(self.serial_i(index));
        out.push(self.next_rand());
        out.extend_from_slice(payload);
        Self::finish(out)
    }

    pub fn device_info(&mut self) -> Vec<u8> {
        // KeyLinker encodes len=8 on [2, 223, 171].
        let serial = self.serial_k();
        let rand = self.next_rand();
        Self::finish(vec![CMD_DEVICE_INFO, 8, serial, rand, 2, 223, 171])
    }

    pub fn mode(&mut self, page: u8) -> Vec<u8> {
        let payload: &[u8] = match page {
            1 => &[5, 223, 171, 0, 0, 0],
            2 => &[5, 223, 171, 0, 6, 5],
            3 => &[5, 223, 171, 0, 6, 2],
            4 => &[5, 223, 171, 0, 10, 2],
            5 => &[5, 223, 171, 0, 2, 6],
            6 => &[5, 223, 171, 0, 2, 14],
            7 => &[5, 223, 171, 0, 2, 12],
            8 => &[5, 223, 171, 0, 10, 3],
            _ => &[2, 223, 171],
        };
        self.simple(CMD_MODE, payload)
    }

    pub fn features(&mut self) -> Vec<u8> {
        self.simple(CMD_READ_LIST, &[0, LIST_FEATURES])
    }

    pub fn read_sticks(&mut self) -> Vec<u8> {
        self.simple(CMD_READ_STICKS, &[0])
    }

    pub fn write_sticks(&mut self, cfg: &SticksConfig) -> Result<Vec<u8>, String> {
        Ok(self.data(CMD_WRITE_STICKS, &cfg.to_payload()?, 0))
    }

    pub fn read_triggers(&mut self) -> Vec<u8> {
        self.simple(CMD_READ_TRIGGERS, &[0])
    }

    pub fn write_triggers(&mut self, cfg: &TriggersConfig) -> Result<Vec<u8>, String> {
        Ok(self.data(CMD_WRITE_TRIGGERS, &cfg.to_payload()?, 0))
    }

    pub fn read_motors(&mut self) -> Vec<u8> {
        self.simple(CMD_READ_MOTORS, &[0])
    }

    pub fn write_motors(&mut self, cfg: &MotorsConfig) -> Result<Vec<u8>, String> {
        Ok(self.data(CMD_WRITE_MOTORS, &cfg.to_payload()?, 0))
    }

    pub fn read_list(&mut self, page: u8, kind: u8) -> Vec<u8> {
        self.simple(CMD_READ_LIST, &[page, kind])
    }

    pub fn read_remap(&mut self, page: u8) -> Vec<u8> {
        self.simple(CMD_READ_REMAP, &[page])
    }

    pub fn write_remap(&mut self, chunk: &[u8], page: u8) -> Vec<u8> {
        self.data(CMD_WRITE_REMAP, chunk, page)
    }

    pub fn read_lights(&mut self, page: u8) -> Vec<u8> {
        self.simple(CMD_READ_LIGHTS, &[page])
    }

    pub fn write_lights(&mut self, chunk: &[u8], page: u8) -> Vec<u8> {
        self.data(CMD_WRITE_LIGHTS, chunk, page)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StickConfig {
    pub inner: u8,
    pub outer: u8,
    pub curve: [u8; 4],
    pub invert_x: bool,
    pub invert_y: bool,
    pub swap: bool,
}

impl Default for StickConfig {
    fn default() -> Self {
        Self {
            inner: 10,
            outer: 100,
            curve: [85, 85, 170, 170],
            invert_x: false,
            invert_y: false,
            swap: false,
        }
    }
}

impl StickConfig {
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() < 7 {
            return Err("stick block too short".to_string());
        }
        let fl = b[6];
        Ok(Self {
            inner: b[0],
            outer: 100u8.saturating_sub(b[1]),
            curve: [b[2], b[3], b[4], b[5]],
            invert_x: (fl & 1) != 0,
            invert_y: (fl & 2) != 0,
            swap: (fl & 4) != 0,
        })
    }

    pub fn to_bytes(&self) -> Result<[u8; 7], String> {
        if self.inner > 100 || self.outer > 100 {
            return Err("stick deadzones must be between 0 and 100".to_string());
        }
        if self.inner >= self.outer {
            return Err("stick inner deadzone must be less than outer limit".to_string());
        }
        let fl = (u8::from(self.swap) << 2)
            | (u8::from(self.invert_y) << 1)
            | u8::from(self.invert_x);
        Ok([
            self.inner,
            100 - self.outer,
            self.curve[0],
            self.curve[1],
            self.curve[2],
            self.curve[3],
            fl,
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SticksConfig {
    pub left: StickConfig,
    pub right: StickConfig,
    pub tag: u8,
}

impl Default for SticksConfig {
    fn default() -> Self {
        Self {
            left: StickConfig::default(),
            right: StickConfig::default(),
            tag: 14,
        }
    }
}

impl SticksConfig {
    pub fn from_payload(p: &[u8]) -> Result<Self, String> {
        if p.len() < 15 {
            return Err(format!("sticks payload too short ({} bytes)", p.len()));
        }
        Ok(Self {
            tag: p[0],
            left: StickConfig::from_bytes(&p[1..8])?,
            right: StickConfig::from_bytes(&p[8..15])?,
        })
    }

    pub fn to_payload(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(15);
        out.push(self.tag);
        out.extend_from_slice(&self.left.to_bytes()?);
        out.extend_from_slice(&self.right.to_bytes()?);
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerConfig {
    /// Internal KeyLinker scale `0..=200` (50% = 100).
    pub inner: u8,
    pub outer: u8,
    pub curve: [u8; 4],
    pub swap: bool,
}

impl Default for TriggerConfig {
    fn default() -> Self {
        Self {
            inner: 20,
            outer: 200,
            curve: [85, 85, 170, 170],
            swap: false,
        }
    }
}

impl TriggerConfig {
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() < 7 {
            return Err("trigger block too short".to_string());
        }
        Ok(Self {
            inner: b[0],
            outer: 200u8.saturating_sub(b[1]),
            curve: [b[2], b[3], b[4], b[5]],
            swap: (b[6] & 4) != 0,
        })
    }

    pub fn to_bytes(&self) -> Result<[u8; 7], String> {
        if self.inner >= self.outer || self.outer > 200 {
            return Err("triggers require 0 <= inner < outer <= 200".to_string());
        }
        Ok([
            self.inner,
            200 - self.outer,
            self.curve[0],
            self.curve[1],
            self.curve[2],
            self.curve[3],
            u8::from(self.swap) << 2,
        ])
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggersConfig {
    pub left: TriggerConfig,
    pub right: TriggerConfig,
    pub tag: u8,
}

impl Default for TriggersConfig {
    fn default() -> Self {
        Self {
            left: TriggerConfig::default(),
            right: TriggerConfig::default(),
            tag: 14,
        }
    }
}

impl TriggersConfig {
    pub fn from_payload(p: &[u8]) -> Result<Self, String> {
        if p.len() < 15 {
            return Err(format!("triggers payload too short ({} bytes)", p.len()));
        }
        Ok(Self {
            tag: p[0],
            left: TriggerConfig::from_bytes(&p[1..8])?,
            right: TriggerConfig::from_bytes(&p[8..15])?,
        })
    }

    pub fn to_payload(&self) -> Result<Vec<u8>, String> {
        let mut out = Vec::with_capacity(15);
        out.push(self.tag);
        out.extend_from_slice(&self.left.to_bytes()?);
        out.extend_from_slice(&self.right.to_bytes()?);
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotorsConfig {
    pub motors: [u8; 4],
    pub sleep_minutes: u32,
    pub tag: u8,
}

impl Default for MotorsConfig {
    fn default() -> Self {
        Self {
            motors: [255, 255, 0, 0],
            sleep_minutes: 10,
            tag: 8,
        }
    }
}

impl MotorsConfig {
    pub fn from_payload(p: &[u8]) -> Result<Self, String> {
        if p.len() < 9 {
            return Err(format!("motors payload too short ({} bytes)", p.len()));
        }
        let raw = u32::from_le_bytes([p[5], p[6], p[7], p[8]]);
        let sleep_minutes = if raw == u32::MAX {
            SLEEP_NEVER_MINUTES
        } else {
            raw.saturating_mul(5) / 60_000
        };
        Ok(Self {
            tag: p[0],
            motors: [p[1], p[2], p[3], p[4]],
            sleep_minutes,
        })
    }

    pub fn to_payload(&self) -> Result<Vec<u8>, String> {
        let raw = if self.sleep_minutes >= SLEEP_NEVER_MINUTES {
            u32::MAX
        } else {
            self.sleep_minutes.saturating_mul(60_000) / 5
        };
        let mut out = Vec::with_capacity(9);
        out.push(self.tag);
        out.extend_from_slice(&self.motors);
        out.extend_from_slice(&raw.to_le_bytes());
        Ok(out)
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightZone {
    pub color: [u8; 3],
    pub breathing: bool,
    pub brightness: u8,
    pub speed: u16,
}

impl Default for LightZone {
    fn default() -> Self {
        Self {
            color: [255, 255, 255],
            breathing: false,
            brightness: 255,
            speed: 1024,
        }
    }
}

impl LightZone {
    pub fn from_bytes(b: &[u8]) -> Result<Self, String> {
        if b.len() < 6 {
            return Err("light zone block too short".to_string());
        }
        let s_lo = b[3] as u16;
        let s_hi = b[4];
        Ok(Self {
            color: [b[0], b[1], b[2]],
            breathing: (s_hi & 0x80) != 0,
            brightness: b[5],
            speed: (((s_hi & 0x0F) as u16) << 8) | s_lo,
        })
    }

    pub fn to_bytes(&self) -> Result<[u8; 6], String> {
        if self.speed > 4095 {
            return Err("light speed must be <= 4095".to_string());
        }
        let mode_bit = if self.breathing { 0x80 } else { 0 };
        Ok([
            self.color[0],
            self.color[1],
            self.color[2],
            (self.speed & 0xFF) as u8,
            mode_bit | (((self.speed >> 8) & 0x0F) as u8),
            self.brightness,
        ])
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightsConfig {
    pub zones: Vec<LightZone>,
}

impl LightsConfig {
    pub fn from_items(items: &[u8]) -> Result<Self, String> {
        let mut zones = Vec::new();
        let mut i = 0;
        while i + 6 <= items.len() && zones.len() < 4 {
            zones.push(LightZone::from_bytes(&items[i..i + 6])?);
            i += 6;
        }
        Ok(Self { zones })
    }

    pub fn to_raw(&self) -> Result<Vec<u8>, String> {
        let mut body = Vec::with_capacity(self.zones.len() * 6);
        for z in &self.zones {
            body.extend_from_slice(&z.to_bytes()?);
        }
        let mut out = Vec::with_capacity(1 + body.len());
        out.push(body.len() as u8);
        out.extend_from_slice(&body);
        Ok(out)
    }

    pub fn chunks(&self) -> Result<Vec<Vec<u8>>, String> {
        let raw = self.to_raw()?;
        Ok(raw.chunks(15).map(|c| c.to_vec()).collect())
    }
}

/// Decompress RLE-encoded KeyLinker button list (`0xB0 [pg, 3]` or `[pg, 5]`).
pub fn decompress_codes(items: &[u8]) -> Vec<u8> {
    if items.len() <= 1 {
        return Vec::new();
    }
    let mut out: Vec<u8> = Vec::new();
    for &v in &items[1..] {
        if v > 128 {
            let Some(&last) = out.last() else {
                continue;
            };
            let run = (v - 128).saturating_sub(1);
            for offset in 1..=run {
                out.push(last.saturating_add(offset));
            }
        } else {
            out.push(v);
        }
    }
    out
}

pub fn compress_codes(codes: &[u8]) -> Vec<u8> {
    let mut out = vec![codes.len() as u8];
    let mut i = 0;
    while i < codes.len() {
        let mut j = i;
        while j + 1 < codes.len() && codes[j + 1] == codes[j].wrapping_add(1) {
            j += 1;
        }
        out.push(codes[i]);
        if j > i {
            out.push(128 + (j - i) as u8 + 1);
        }
        i = j + 1;
    }
    out
}

pub fn button_name(code: u16) -> String {
    if code == BUTTON_DISABLED {
        return "Disabled".to_string();
    }
    match code {
        1 => "A",
        2 => "B",
        3 => "X",
        4 => "Y",
        5 => "L1 (LB)",
        6 => "R1 (RB)",
        7 => "L2 (LT)",
        8 => "R2 (RT)",
        9 => "Select / View",
        10 => "Start / Menu",
        11 => "L3",
        12 => "R3",
        13 => "D-Pad Down",
        14 => "D-Pad Up",
        15 => "D-Pad Right",
        16 => "D-Pad Left",
        17 => "Home",
        18 => "Left Stick",
        19 => "Right Stick",
        20 => "L4",
        21 => "R4",
        22 => "L5",
        23 => "R5",
        24 => "Mouse Left",
        25 => "Mouse Right",
        26 => "Mouse Middle",
        27 => "M",
        93 => "Macro -",
        94 => "Macro +",
        95 => "Capture",
        96 => "Toggle",
        97 => "ML",
        98 => "MR",
        99 => "Mode",
        100 => "Fn",
        101 => "SL",
        102 => "SR",
        103 => "M1",
        104 => "M2",
        105 => "M3",
        106 => "M4",
        107 => "M5",
        108 => "M6",
        146 => "Left Stick 3D",
        147 => "Right Stick 3D",
        220 => "Gyro",
        _ => return format!("Code {code}"),
    }
    .to_string()
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemapConfig {
    pub buttons: Vec<u8>,
    pub targets: Vec<u16>,
    pub button_names: Vec<String>,
}

impl RemapConfig {
    pub fn from_raw(buttons: &[u8], raw: &[u8]) -> Self {
        let mut targets: Vec<u16> = buttons.iter().map(|&b| b as u16).collect();
        for (i, &v) in raw.iter().take(buttons.len()).enumerate() {
            if v == 0 {
                continue;
            }
            targets[i] = if v == buttons[i] {
                BUTTON_DISABLED
            } else {
                v as u16
            };
        }
        let button_names = buttons.iter().map(|&b| button_name(b as u16)).collect();
        Self {
            buttons: buttons.to_vec(),
            targets,
            button_names,
        }
    }

    pub fn to_raw(&self) -> Result<Vec<u8>, String> {
        if self.targets.len() != self.buttons.len() {
            return Err("remap button/target length mismatch".to_string());
        }
        for &t in &self.targets {
            if t != BUTTON_DISABLED && (t == 0 || t >= 256) {
                return Err(format!("invalid remap target code: {t}"));
            }
        }
        if self
            .buttons
            .iter()
            .zip(&self.targets)
            .all(|(&b, &t)| t == b as u16)
        {
            return Ok(vec![0]);
        }
        let mut out = Vec::with_capacity(1 + self.buttons.len());
        out.push(self.buttons.len() as u8);
        for (&b, &t) in self.buttons.iter().zip(&self.targets) {
            if t == b as u16 {
                out.push(0);
            } else if t == BUTTON_DISABLED {
                out.push(b);
            } else {
                out.push(t as u8);
            }
        }
        Ok(out)
    }

    pub fn chunks(&self) -> Result<Vec<Vec<u8>>, String> {
        let raw = self.to_raw()?;
        Ok(raw.chunks(15).map(|c| c.to_vec()).collect())
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyLinkerBleCandidate {
    pub address: String,
    pub name: String,
    pub rssi: i16,
    pub is_zhixu_oui: bool,
    pub has_keylinker_service: bool,
    pub has_blue_mfr_data: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyLinkerConfig {
    pub address: String,
    pub device_info_hex: Option<String>,
    pub features: Option<Vec<u8>>,
    pub macro_v2: bool,
    pub sticks: Option<SticksConfig>,
    pub triggers: Option<TriggersConfig>,
    pub motors: Option<MotorsConfig>,
    pub lights: Option<LightsConfig>,
    pub remap: Option<RemapConfig>,
    pub warnings: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyLinkerPatch {
    pub sticks: Option<SticksConfig>,
    pub triggers: Option<TriggersConfig>,
    pub motors: Option<MotorsConfig>,
    pub lights: Option<LightsConfig>,
    pub remap: Option<RemapConfig>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyLinkerWriteOutcome {
    pub previous: KeyLinkerConfig,
    pub applied: KeyLinkerConfig,
    pub verified: bool,
    pub mismatches: Vec<String>,
}

pub fn is_zhixu_mac(addr_bytes: [u8; 6]) -> bool {
    ZHIXU_OUI_PREFIXES
        .iter()
        .any(|oui| addr_bytes[0] == oui[0] && addr_bytes[1] == oui[1] && addr_bytes[2] == oui[2])
}

pub fn format_mac(addr: u64) -> String {
    let b = addr.to_be_bytes();
    format!(
        "{:02X}:{:02X}:{:02X}:{:02X}:{:02X}:{:02X}",
        b[2], b[3], b[4], b[5], b[6], b[7]
    )
}

pub fn parse_mac(s: &str) -> Result<u64, String> {
    let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
    if hex.len() != 12 {
        return Err(format!("invalid BLE MAC address: {s}"));
    }
    u64::from_str_radix(&hex, 16).map_err(|e| format!("invalid BLE MAC {s}: {e}"))
}

pub fn matches_keylinker_hint(name: &str, addr: u64, has_service: bool, has_mfr: bool) -> bool {
    let b = addr.to_be_bytes();
    if has_service || has_mfr || is_zhixu_mac([b[2], b[3], b[4], b[5], b[6], b[7]]) {
        return true;
    }
    let lower = name.to_ascii_lowercase();
    ["keylinker", "update-", "manba", "easysmx", "nyxi", "machenike", "abxylute"]
        .iter()
        .any(|kw| lower.contains(kw))
}

/// Abstract link trait enabling full unit testing of KeyLinker read/write/read-back
/// sequences without physical BLE hardware.
pub trait KeyLinkerLink {
    fn send_and_recv(&mut self, wire_tx: &[u8], timeout: Duration) -> Result<Vec<u8>, String>;
}

pub struct KeyLinkerSession<'a, L: KeyLinkerLink> {
    link: &'a mut L,
    fb: FrameBuilder,
    buffered_replies: HashMap<u8, Reply>,
}

impl<'a, L: KeyLinkerLink> KeyLinkerSession<'a, L> {
    pub fn new(link: &'a mut L) -> Self {
        Self {
            link,
            fb: FrameBuilder::default(),
            buffered_replies: HashMap::new(),
        }
    }

    pub fn request(&mut self, plain_frame: &[u8], timeout: Duration) -> Result<Reply, String> {
        let serial = plain_frame
            .get(2)
            .copied()
            .ok_or_else(|| "frame missing serial".to_string())?;
        let wire = scramble(plain_frame)?;
        let rx_wire = self.link.send_and_recv(&wire, timeout)?;
        let reply = parse_notification(&rx_wire)
            .ok_or_else(|| "invalid CRC or malformed KeyLinker notification".to_string())?;
        if reply.cmd == CMD_ACK && reply.serial == serial {
            return Ok(reply);
        }
        self.buffered_replies.insert(reply.serial, reply);
        self.buffered_replies
            .remove(&serial)
            .ok_or_else(|| format!("unexpected KeyLinker reply for cmd {}", plain_frame[0]))
    }

    fn request_retry(
        &mut self,
        mut make_frame: impl FnMut(&mut FrameBuilder) -> Vec<u8>,
        modes: &[u8],
    ) -> Result<Reply, String> {
        let frame = make_frame(&mut self.fb);
        match self.request(&frame, Duration::from_millis(1500)) {
            Ok(r) => Ok(r),
            Err(first_err) => {
                if modes.is_empty() {
                    return Err(first_err);
                }
                for &m in modes {
                    let mode_frame = self.fb.mode(m);
                    let _ = self.request(&mode_frame, Duration::from_millis(900));
                }
                let retry_frame = make_frame(&mut self.fb);
                self.request(&retry_frame, Duration::from_millis(2500))
            }
        }
    }

    fn read_paged(
        &mut self,
        mut make_frame: impl FnMut(&mut FrameBuilder, u8) -> Vec<u8>,
        modes: &[u8],
    ) -> Result<Vec<u8>, String> {
        let r0 = self.request_retry(|fb| make_frame(fb, 0), modes)?;
        if r0.payload.is_empty() {
            return Ok(Vec::new());
        }
        let total = r0.payload[0] as usize;
        let mut items = r0.payload[1..].to_vec();
        let mut page = 1u8;
        while items.len() < total && page < 24 {
            let rp = self.request_retry(|fb| make_frame(fb, page), modes)?;
            items.extend_from_slice(&rp.payload);
            page += 1;
        }
        if items.len() < total {
            return Err(format!(
                "incomplete paged response ({}/{})",
                items.len(),
                total
            ));
        }
        items.truncate(total);
        Ok(items)
    }

    pub fn read_all(&mut self, address: &str) -> KeyLinkerConfig {
        let mut cfg = KeyLinkerConfig {
            address: address.to_string(),
            ..Default::default()
        };

        let info_frame = self.fb.device_info();
        if let Ok(r) = self.request(&info_frame, Duration::from_millis(1500)) {
            cfg.device_info_hex = Some(hex_bytes(&r.payload));
        }

        let feat_frame = self.fb.features();
        if let Ok(r) = self.request(&feat_frame, Duration::from_millis(1500)) {
            cfg.macro_v2 = r.payload.len() > 8 && r.payload[5] > 0 && (r.payload[8] & 0b10) != 0;
            cfg.features = Some(r.payload);
        }

        match self
            .request_retry(|fb| fb.read_sticks(), &[3, 7])
            .and_then(|r| SticksConfig::from_payload(&r.payload))
        {
            Ok(s) => cfg.sticks = Some(s),
            Err(e) => cfg.warnings.push(format!("sticks: {e}")),
        }

        match self
            .request_retry(|fb| fb.read_triggers(), &[3, 7])
            .and_then(|r| TriggersConfig::from_payload(&r.payload))
        {
            Ok(t) => cfg.triggers = Some(t),
            Err(e) => cfg.warnings.push(format!("triggers: {e}")),
        }

        match self
            .request_retry(|fb| fb.read_motors(), &[3, 7])
            .and_then(|r| MotorsConfig::from_payload(&r.payload))
        {
            Ok(m) => cfg.motors = Some(m),
            Err(e) => cfg.warnings.push(format!("motors: {e}")),
        }

        match self
            .read_paged(|fb, pg| fb.read_lights(pg), &[])
            .and_then(|items| LightsConfig::from_items(&items))
        {
            Ok(l) if !l.zones.is_empty() => cfg.lights = Some(l),
            Ok(_) => cfg.warnings.push("lights: no RGB zones reported".to_string()),
            Err(e) => cfg.warnings.push(format!("lights: {e}")),
        }

        match self
            .read_paged(|fb, pg| fb.read_list(pg, LIST_REMAP_BUTTONS), &[3, 7])
            .and_then(|btn_items| {
                let buttons = decompress_codes(&btn_items);
                if buttons.is_empty() {
                    return Err("no remappable buttons reported".to_string());
                }
                let raw_remap = self.read_paged(|fb, pg| fb.read_remap(pg), &[3, 7])?;
                Ok(RemapConfig::from_raw(&buttons, &raw_remap))
            }) {
            Ok(rm) => cfg.remap = Some(rm),
            Err(e) => cfg.warnings.push(format!("remap: {e}")),
        }

        cfg
    }

    pub fn apply_patch_with_readback(
        &mut self,
        address: &str,
        patch: &KeyLinkerPatch,
    ) -> Result<KeyLinkerWriteOutcome, String> {
        let previous = self.read_all(address);
        let mut mismatches = Vec::new();

        if let Some(sticks) = &patch.sticks {
            let frame = self.fb.write_sticks(sticks)?;
            self.request(&frame, Duration::from_millis(2500))?;
            std::thread::sleep(Duration::from_millis(200));
            let rb = self
                .request_retry(|fb| fb.read_sticks(), &[3, 7])
                .and_then(|r| SticksConfig::from_payload(&r.payload))?;
            if &rb != sticks {
                mismatches.push("sticks read-back did not match written values".to_string());
            }
        }

        if let Some(triggers) = &patch.triggers {
            let frame = self.fb.write_triggers(triggers)?;
            self.request(&frame, Duration::from_millis(2500))?;
            std::thread::sleep(Duration::from_millis(200));
            let rb = self
                .request_retry(|fb| fb.read_triggers(), &[3, 7])
                .and_then(|r| TriggersConfig::from_payload(&r.payload))?;
            if &rb != triggers {
                mismatches.push("triggers read-back did not match written values".to_string());
            }
        }

        if let Some(motors) = &patch.motors {
            let frame = self.fb.write_motors(motors)?;
            self.request(&frame, Duration::from_millis(2500))?;
            std::thread::sleep(Duration::from_millis(200));
            let rb = self
                .request_retry(|fb| fb.read_motors(), &[3, 7])
                .and_then(|r| MotorsConfig::from_payload(&r.payload))?;
            if &rb != motors {
                mismatches.push("motors read-back did not match written values".to_string());
            }
        }

        if let Some(lights) = &patch.lights {
            for (page, chunk) in lights.chunks()?.iter().enumerate() {
                let frame = self.fb.write_lights(chunk, page as u8);
                self.request(&frame, Duration::from_millis(2500))?;
            }
            std::thread::sleep(Duration::from_millis(200));
            let rb_items = self.read_paged(|fb, pg| fb.read_lights(pg), &[])?;
            let rb = LightsConfig::from_items(&rb_items)?;
            if &rb != lights {
                mismatches.push("lights read-back did not match written values".to_string());
            }
        }

        if let Some(remap) = &patch.remap {
            for (page, chunk) in remap.chunks()?.iter().enumerate() {
                let frame = self.fb.write_remap(chunk, page as u8);
                self.request(&frame, Duration::from_millis(2500))?;
            }
            std::thread::sleep(Duration::from_millis(200));
            let raw_rb = self.read_paged(|fb, pg| fb.read_remap(pg), &[3, 7])?;
            let rb = RemapConfig::from_raw(&remap.buttons, &raw_rb);
            if rb.targets != remap.targets {
                mismatches.push("remap read-back did not match written values".to_string());
            }
        }

        let applied = self.read_all(address);
        let verified = mismatches.is_empty();
        Ok(KeyLinkerWriteOutcome {
            previous,
            applied,
            verified,
            mismatches,
        })
    }
}

pub fn hex_bytes(bytes: &[u8]) -> String {
    bytes
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<Vec<_>>()
        .join(" ")
}

#[cfg(windows)]
pub mod ble {
    use super::*;
    use std::collections::BTreeMap;
    use std::sync::{mpsc, Arc, Mutex};
    use windows::core::{GUID, HRESULT};
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEScanningMode,
    };
    use windows::Devices::Bluetooth::GenericAttributeProfile::{
        GattCharacteristic, GattCharacteristicProperties,
        GattClientCharacteristicConfigurationDescriptorValue, GattCommunicationStatus,
        GattDeviceService, GattValueChangedEventArgs, GattWriteOption,
    };
    use windows::Devices::Bluetooth::{BluetoothCacheMode, BluetoothLEDevice};
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, DataWriter};

    fn guid_from_str(s: &str) -> Result<GUID, String> {
        let hex: String = s.chars().filter(|c| c.is_ascii_hexdigit()).collect();
        if hex.len() != 32 {
            return Err(format!("invalid UUID: {s}"));
        }
        let d1 = u32::from_str_radix(&hex[0..8], 16).map_err(|e| e.to_string())?;
        let d2 = u16::from_str_radix(&hex[8..12], 16).map_err(|e| e.to_string())?;
        let d3 = u16::from_str_radix(&hex[12..16], 16).map_err(|e| e.to_string())?;
        let mut d4 = [0u8; 8];
        for i in 0..8 {
            d4[i] = u8::from_str_radix(&hex[16 + i * 2..18 + i * 2], 16)
                .map_err(|e| e.to_string())?;
        }
        Ok(GUID::from_values(d1, d2, d3, d4))
    }

    struct ComApartment;
    impl ComApartment {
        fn enter() -> Self {
            unsafe {
                let _ = windows::Win32::System::Com::CoInitializeEx(
                    None,
                    windows::Win32::System::Com::COINIT_MULTITHREADED,
                );
            }
            Self
        }
    }
    impl Drop for ComApartment {
        fn drop(&mut self) {
            unsafe {
                windows::Win32::System::Com::CoUninitialize();
            }
        }
    }

    pub fn scan_keylinker_ble(timeout_ms: u64) -> Result<Vec<KeyLinkerBleCandidate>, String> {
        let _com = ComApartment::enter();
        let target_svc = guid_from_str(SERVICE_UUID)?;
        let watcher = BluetoothLEAdvertisementWatcher::new()
            .map_err(|e| format!("BLE watcher init failed: {e}"))?;
        let _ = watcher.SetScanningMode(BluetoothLEScanningMode::Active);

        let seen: Arc<Mutex<BTreeMap<u64, KeyLinkerBleCandidate>>> =
            Arc::new(Mutex::new(BTreeMap::new()));
        let seen_cb = Arc::clone(&seen);

        let handler = TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args| {
            let Some(args) = args.as_ref() else {
                return Ok(());
            };
            let addr = args.BluetoothAddress().unwrap_or(0);
            if addr == 0 {
                return Ok(());
            }
            let rssi = args.RawSignalStrengthInDBm().unwrap_or(-100);
            let adv = match args.Advertisement() {
                Ok(a) => a,
                Err(_) => return Ok(()),
            };
            let name = adv
                .LocalName()
                .map(|s| s.to_string_lossy())
                .unwrap_or_default();

            let mut has_svc = false;
            if let Ok(uuids) = adv.ServiceUuids() {
                for u in uuids {
                    if u == target_svc {
                        has_svc = true;
                    }
                }
            }

            let mut has_mfr = false;
            if let Ok(mfrs) = adv.ManufacturerData() {
                for m in mfrs {
                    if m.CompanyId().unwrap_or(0) == ZHIXU_MFR_ID {
                        has_mfr = true;
                    }
                }
            }

            let b = addr.to_be_bytes();
            let is_oui = is_zhixu_mac([b[2], b[3], b[4], b[5], b[6], b[7]]);
            if !matches_keylinker_hint(&name, addr, has_svc, has_mfr) {
                return Ok(());
            }

            if let Ok(mut guard) = seen_cb.lock() {
                let entry = guard.entry(addr).or_insert_with(|| KeyLinkerBleCandidate {
                    address: format_mac(addr),
                    name: name.clone(),
                    rssi,
                    is_zhixu_oui: is_oui,
                    has_keylinker_service: has_svc,
                    has_blue_mfr_data: has_mfr,
                });
                if entry.name.is_empty() && !name.is_empty() {
                    entry.name = name;
                }
                entry.rssi = entry.rssi.max(rssi);
                entry.has_keylinker_service |= has_svc;
                entry.has_blue_mfr_data |= has_mfr;
            }
            Ok(())
        });

        let token = watcher
            .Received(&handler)
            .map_err(|e| format!("BLE watcher Received attach failed: {e}"))?;
        watcher
            .Start()
            .map_err(|e| format!("BLE watcher Start failed: {e}"))?;
        std::thread::sleep(Duration::from_millis(timeout_ms.clamp(500, 15_000)));
        let _ = watcher.Stop();
        let _ = watcher.RemoveReceived(token);

        let mut list: Vec<KeyLinkerBleCandidate> = seen
            .lock()
            .map_err(|_| "BLE scan cache poisoned".to_string())?
            .values()
            .cloned()
            .collect();
        list.sort_by(|a, b| {
            b.has_keylinker_service
                .cmp(&a.has_keylinker_service)
                .then_with(|| b.is_zhixu_oui.cmp(&a.is_zhixu_oui))
                .then_with(|| b.rssi.cmp(&a.rssi))
        });
        Ok(list)
    }

    struct WinRtKeyLinkerLink {
        _device: BluetoothLEDevice,
        _service: GattDeviceService,
        write_char: GattCharacteristic,
        notify_char: GattCharacteristic,
        notify_token: i64,
        write_with_response: bool,
        rx: mpsc::Receiver<Vec<u8>>,
    }

    impl WinRtKeyLinkerLink {
        fn connect(address: &str) -> Result<Self, String> {
            let addr = parse_mac(address)?;
            let svc_guid = guid_from_str(SERVICE_UUID)?;
            let write_guid = guid_from_str(WRITE_UUID)?;
            let notify_guid = guid_from_str(NOTIFY_UUID)?;
            let ota_guid = guid_from_str(FORBIDDEN_OTA_SERVICE_UUID)?;

            // Refuse directly targeting the OTA service UUID anywhere.
            if svc_guid == ota_guid {
                return Err("Refusing forbidden KeyLinker OTA service".to_string());
            }

            let op = BluetoothLEDevice::FromBluetoothAddressAsync(addr)
                .map_err(|e| format!("BLE FromBluetoothAddressAsync failed: {e}"))?;
            let device = op
                .get()
                .map_err(|e| format!("BLE device connect failed for {address}: {e}"))?;

            let svc_op = device
                .GetGattServicesForUuidWithCacheModeAsync(svc_guid, BluetoothCacheMode::Uncached)
                .map_err(|e| format!("GetGattServicesForUuidAsync failed: {e}"))?;
            let svc_res = svc_op
                .get()
                .map_err(|e| format!("GATT service discovery failed: {e}"))?;
            if svc_res.Status().map_err(|e| e.to_string())? != GattCommunicationStatus::Success {
                return Err(format!("KeyLinker GATT service unavailable on {address}"));
            }
            let services = svc_res.Services().map_err(|e| e.to_string())?;
            if services.Size().map_err(|e| e.to_string())? == 0 {
                return Err(format!("KeyLinker GATT service not exposed by {address}"));
            }
            let service = services.GetAt(0).map_err(|e| e.to_string())?;

            let w_op = service
                .GetCharacteristicsForUuidAsync(write_guid)
                .map_err(|e| e.to_string())?;
            let w_res = w_op.get().map_err(|e| e.to_string())?;
            let w_chars = w_res.Characteristics().map_err(|e| e.to_string())?;
            if w_chars.Size().map_err(|e| e.to_string())? == 0 {
                return Err("KeyLinker write characteristic d7f010e1 missing".to_string());
            }
            let write_char = w_chars.GetAt(0).map_err(|e| e.to_string())?;

            let n_op = service
                .GetCharacteristicsForUuidAsync(notify_guid)
                .map_err(|e| e.to_string())?;
            let n_res = n_op.get().map_err(|e| e.to_string())?;
            let n_chars = n_res.Characteristics().map_err(|e| e.to_string())?;
            if n_chars.Size().map_err(|e| e.to_string())? == 0 {
                return Err("KeyLinker notify characteristic d7f010e2 missing".to_string());
            }
            let notify_char = n_chars.GetAt(0).map_err(|e| e.to_string())?;

            let props = write_char
                .CharacteristicProperties()
                .unwrap_or(GattCharacteristicProperties::Write);
            let write_with_response = (props & GattCharacteristicProperties::Write)
                == GattCharacteristicProperties::Write;

            let (tx, rx) = mpsc::channel::<Vec<u8>>();
            let handler =
                TypedEventHandler::<GattCharacteristic, GattValueChangedEventArgs>::new(
                    move |_sender, args| {
                        let Some(args) = args.as_ref() else {
                            return Ok(());
                        };
                        let buf = match args.CharacteristicValue() {
                            Ok(b) => b,
                            Err(_) => return Ok(()),
                        };
                        let len = buf.Length().unwrap_or(0);
                        if len == 0 {
                            return Ok(());
                        }
                        if let Ok(reader) = DataReader::FromBuffer(&buf) {
                            let mut bytes = vec![0u8; len as usize];
                            if reader.ReadBytes(&mut bytes).is_ok() {
                                let _ = tx.send(bytes);
                            }
                        }
                        Ok(())
                    },
                );
            let notify_token = notify_char
                .ValueChanged(&handler)
                .map_err(|e| format!("ValueChanged attach failed: {e}"))?;

            let cccd_op = notify_char
                .WriteClientCharacteristicConfigurationDescriptorAsync(
                    GattClientCharacteristicConfigurationDescriptorValue::Notify,
                )
                .map_err(|e| format!("CCCD notify enable failed: {e}"))?;
            let cccd_status = cccd_op.get().map_err(|e| e.to_string())?;
            if cccd_status != GattCommunicationStatus::Success {
                let _ = notify_char.RemoveValueChanged(notify_token);
                return Err(format!(
                    "Failed to enable GATT notifications (status {:?})",
                    cccd_status
                ));
            }

            Ok(Self {
                _device: device,
                _service: service,
                write_char,
                notify_char,
                notify_token,
                write_with_response,
                rx,
            })
        }
    }

    impl Drop for WinRtKeyLinkerLink {
        fn drop(&mut self) {
            let _ = self.notify_char.RemoveValueChanged(self.notify_token);
        }
    }

    impl KeyLinkerLink for WinRtKeyLinkerLink {
        fn send_and_recv(&mut self, wire_tx: &[u8], timeout: Duration) -> Result<Vec<u8>, String> {
            while self.rx.try_recv().is_ok() {}
            let writer = DataWriter::new().map_err(|e| e.to_string())?;
            writer.WriteBytes(wire_tx).map_err(|e| e.to_string())?;
            let ibuf = writer.DetachBuffer().map_err(|e| e.to_string())?;
            let opt = if self.write_with_response {
                GattWriteOption::WriteWithResponse
            } else {
                GattWriteOption::WriteWithoutResponse
            };
            let res = self
                .write_char
                .WriteValueWithResultAndOptionAsync(&ibuf, opt)
                .map_err(|e| format!("GATT write init failed: {e}"))?
                .get()
                .map_err(|e| format!("GATT write failed: {e}"))?;
            if res.Status().map_err(|e| e.to_string())? != GattCommunicationStatus::Success {
                let proto_err: HRESULT = res.ProtocolError().map(|_| HRESULT(0)).unwrap_or(HRESULT(0));
                return Err(format!("GATT write error status ({:?})", proto_err));
            }

            let deadline = std::time::Instant::now() + timeout;
            loop {
                let remaining = deadline.saturating_duration_since(std::time::Instant::now());
                if remaining.is_zero() {
                    return Err("KeyLinker BLE notification timeout".to_string());
                }
                let pkt = self
                    .rx
                    .recv_timeout(remaining)
                    .map_err(|_| "KeyLinker BLE notification timeout".to_string())?;
                // Skip unsolicited live stream packets (cmd 31) while awaiting ACK.
                if let Some(parsed) = parse_notification(&pkt) {
                    if parsed.cmd == CMD_STREAM {
                        continue;
                    }
                }
                return Ok(pkt);
            }
        }
    }

    pub fn read_keylinker_config(address: &str) -> Result<KeyLinkerConfig, String> {
        let _com = ComApartment::enter();
        let mut link = WinRtKeyLinkerLink::connect(address)?;
        let mut session = KeyLinkerSession::new(&mut link);
        Ok(session.read_all(address))
    }

    pub fn apply_keylinker_patch(
        address: &str,
        patch: &KeyLinkerPatch,
    ) -> Result<KeyLinkerWriteOutcome, String> {
        safety::ensure_writes_allowed()?;
        let _com = ComApartment::enter();
        let mut link = WinRtKeyLinkerLink::connect(address)?;
        let mut session = KeyLinkerSession::new(&mut link);
        session.apply_patch_with_readback(address, patch)
    }
}

#[cfg(not(windows))]
pub mod ble {
    use super::*;

    pub fn scan_keylinker_ble(_timeout_ms: u64) -> Result<Vec<KeyLinkerBleCandidate>, String> {
        Err("KeyLinker WinRT BLE is only supported on Windows".to_string())
    }

    pub fn read_keylinker_config(_address: &str) -> Result<KeyLinkerConfig, String> {
        Err("KeyLinker WinRT BLE is only supported on Windows".to_string())
    }

    pub fn apply_keylinker_patch(
        _address: &str,
        _patch: &KeyLinkerPatch,
    ) -> Result<KeyLinkerWriteOutcome, String> {
        Err("KeyLinker WinRT BLE is only supported on Windows".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_hex(s: &str) -> Vec<u8> {
        s.split_whitespace()
            .map(|h| u8::from_str_radix(h, 16).unwrap())
            .collect()
    }

    #[test]
    fn decodes_live_manba_one_gatt_dump_vectors() {
        // Exact TX/RX frames captured from Manba One 98:B6:ED:DA:01:79 in gatt_and_reads_dump.json.
        let dev_info_rx = parse_hex("f9 b6 ce 79 c8 15 5f 58");
        let parsed = parse_notification(&dev_info_rx).expect("device_info crc");
        assert_eq!(parsed.cmd, CMD_ACK);
        assert_eq!(parsed.serial, 1);
        assert_eq!(parsed.payload, vec![0x02, 0xdf, 0xaa]);

        let features_rx = parse_hex("87 36 57 6e 59 ff ca ef 17 63 7f 2c c5 0c 7f 6e");
        let feat = parse_notification(&features_rx).expect("features crc");
        assert_eq!(feat.serial, 130);
        assert_eq!(
            feat.payload,
            vec![0x0a, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0]
        );

        let sticks_rx = parse_hex("03 fc 64 d1 6e aa 03 ad 5b db fb 6c e7 1b 59 00 35 12 4c 7b");
        let st = parse_notification(&sticks_rx).expect("sticks crc");
        let sticks = SticksConfig::from_payload(&st.payload).expect("sticks parse");
        assert_eq!(sticks.left.inner, 10);
        assert_eq!(sticks.left.outer, 100);
        assert_eq!(sticks.left.curve, [84, 84, 168, 168]);
        assert_eq!(sticks.to_payload().unwrap(), st.payload);

        let triggers_rx = parse_hex("c7 b8 a2 14 2a f0 c7 60 9e 9d 3d a8 3d c7 9c 4d f3 54 00 76");
        let tr = parse_notification(&triggers_rx).expect("triggers crc");
        let triggers = TriggersConfig::from_payload(&tr.payload).expect("triggers parse");
        assert_eq!(triggers.left.inner, 20);
        assert_eq!(triggers.left.outer, 200);
        assert_eq!(triggers.to_payload().unwrap(), tr.payload);
    }

    #[test]
    fn roundtrips_live_manba_lights_and_motors() {
        let before_raw = vec![
            0, 0, 0, 0, 0, 255, 1, 255, 1, 16, 128, 64, 0, 0, 255, 64, 128, 128, 128, 128, 128, 160,
            128, 255,
        ];
        let cfg = LightsConfig::from_items(&before_raw).unwrap();
        assert_eq!(cfg.zones.len(), 4);
        assert!(!cfg.zones[0].breathing);
        assert!(cfg.zones[1].breathing);
        assert_eq!(cfg.zones[1].color, [1, 255, 1]);
        assert_eq!(cfg.zones[1].brightness, 64);
        assert_eq!(cfg.zones[1].speed, 16);
        assert_eq!(&cfg.to_raw().unwrap()[1..], before_raw.as_slice());

        let motors_payload = vec![0x08, 0x4c, 0x4c, 0x00, 0x00, 0xc0, 0xd4, 0x01, 0x00];
        let motors = MotorsConfig::from_payload(&motors_payload).unwrap();
        assert_eq!(motors.motors, [76, 76, 0, 0]);
        assert_eq!(motors.sleep_minutes, 10);
        assert_eq!(motors.to_payload().unwrap(), motors_payload);
    }

    #[test]
    fn decompresses_and_compresses_rle_button_codes() {
        let raw = vec![16, 1, 136, 13, 132, 11, 130, 93, 130];
        let codes = decompress_codes(&raw);
        assert_eq!(
            codes,
            vec![1, 2, 3, 4, 5, 6, 7, 8, 13, 14, 15, 16, 11, 12, 93, 94]
        );
        assert_eq!(compress_codes(&codes), raw);
    }

    struct FakeKeyLinker {
        sticks: SticksConfig,
        triggers: TriggersConfig,
        motors: MotorsConfig,
        lights_raw: Vec<u8>,
        buttons: Vec<u8>,
        remap_raw: Vec<u8>,
        lights_rx: Vec<u8>,
        remap_rx: Vec<u8>,
    }

    impl Default for FakeKeyLinker {
        fn default() -> Self {
            Self {
                sticks: SticksConfig::default(),
                triggers: TriggersConfig::default(),
                motors: MotorsConfig::default(),
                lights_raw: LightsConfig {
                    zones: vec![LightZone::default(), LightZone::default()],
                }
                .to_raw()
                .unwrap(),
                buttons: vec![1, 2, 3, 4, 20, 21],
                remap_raw: vec![0],
                lights_rx: Vec::new(),
                remap_rx: Vec::new(),
            }
        }
    }

    impl FakeKeyLinker {
        fn page(items: &[u8], page: u8) -> Vec<u8> {
            if page == 0 {
                let mut out = vec![items.len() as u8];
                out.extend_from_slice(&items[..items.len().min(14)]);
                out
            } else {
                let start = 14 + ((page as usize) - 1) * 15;
                if start >= items.len() {
                    Vec::new()
                } else {
                    items[start..items.len().min(start + 15)].to_vec()
                }
            }
        }
    }

    impl KeyLinkerLink for FakeKeyLinker {
        fn send_and_recv(&mut self, wire_tx: &[u8], _timeout: Duration) -> Result<Vec<u8>, String> {
            let f = unscramble(wire_tx)?;
            assert!(check_crc(&f));
            let cmd = f[0];
            let serial = f[2];
            let payload = &f[4..f.len() - 1];
            let reply: Vec<u8> = match cmd {
                CMD_DEVICE_INFO => vec![0x02, 0xdf, 0xaa],
                CMD_READ_LIST if payload.get(1) == Some(&LIST_FEATURES) => {
                    vec![10, 0, 0, 0, 0, 0, 0, 0, 0, 0x80, 0]
                }
                CMD_READ_LIST if payload.get(1) == Some(&LIST_REMAP_BUTTONS) => {
                    Self::page(&compress_codes(&self.buttons), payload[0])
                }
                CMD_READ_STICKS => self.sticks.to_payload()?,
                CMD_WRITE_STICKS => {
                    self.sticks = SticksConfig::from_payload(payload)?;
                    Vec::new()
                }
                CMD_READ_TRIGGERS => self.triggers.to_payload()?,
                CMD_WRITE_TRIGGERS => {
                    self.triggers = TriggersConfig::from_payload(payload)?;
                    Vec::new()
                }
                CMD_READ_MOTORS => self.motors.to_payload()?,
                CMD_WRITE_MOTORS => {
                    self.motors = MotorsConfig::from_payload(payload)?;
                    Vec::new()
                }
                CMD_READ_LIGHTS => Self::page(&self.lights_raw[1..], payload[0]),
                CMD_WRITE_LIGHTS => {
                    let pg = (serial >> 3) & 0x0F;
                    if pg == 0 {
                        self.lights_rx.clear();
                    }
                    self.lights_rx.extend_from_slice(payload);
                    if self.lights_rx.first().copied() == Some(0)
                        || self.lights_rx.len() >= self.lights_rx[0] as usize + 1
                    {
                        self.lights_raw = self.lights_rx.clone();
                    }
                    Vec::new()
                }
                CMD_READ_REMAP => {
                    let items = if self.remap_raw == [0] {
                        &[][..]
                    } else {
                        &self.remap_raw[1..]
                    };
                    Self::page(items, payload[0])
                }
                CMD_WRITE_REMAP => {
                    let pg = (serial >> 3) & 0x0F;
                    if pg == 0 {
                        self.remap_rx.clear();
                    }
                    self.remap_rx.extend_from_slice(payload);
                    if self.remap_rx == [0]
                        || self.remap_rx.len() >= self.remap_rx[0] as usize + 1
                    {
                        self.remap_raw = self.remap_rx.clone();
                    }
                    Vec::new()
                }
                _ => vec![1],
            };
            let mut body = vec![CMD_ACK, (reply.len() + 5) as u8, serial, 0x42];
            body.extend_from_slice(&reply);
            let c = crc8(&body);
            body.push(c);
            scramble(&body)
        }
    }

    #[test]
    fn fake_session_writes_and_verifies_readback() {
        let mut fake = FakeKeyLinker::default();
        let mut session = KeyLinkerSession::new(&mut fake);

        let initial = session.read_all("98:B6:ED:DA:01:79");
        assert!(initial.warnings.is_empty());
        assert_eq!(initial.lights.as_ref().unwrap().zones.len(), 2);

        let mut new_lights = initial.lights.clone().unwrap();
        new_lights.zones[0].color = [255, 0, 0];
        let mut new_sticks = initial.sticks.clone().unwrap();
        new_sticks.left.inner = 15;
        let mut new_remap = initial.remap.clone().unwrap();
        new_remap.targets[4] = 1; // L4 -> A

        let outcome = session
            .apply_patch_with_readback(
                "98:B6:ED:DA:01:79",
                &KeyLinkerPatch {
                    sticks: Some(new_sticks.clone()),
                    lights: Some(new_lights.clone()),
                    remap: Some(new_remap.clone()),
                    ..Default::default()
                },
            )
            .unwrap();

        assert!(outcome.verified);
        assert!(outcome.mismatches.is_empty());
        assert_eq!(outcome.previous.sticks.unwrap().left.inner, 10);
        assert_eq!(outcome.applied.sticks.unwrap(), new_sticks);
        assert_eq!(outcome.applied.lights.unwrap(), new_lights);
        assert_eq!(outcome.applied.remap.unwrap().targets, new_remap.targets);
    }

    #[test]
    #[ignore]
    fn live_manba_ble_verification() {
        let guard = safety::check_safety_guard();
        println!("SafetyGuardStatus: {guard:?}");
        assert!(!guard.writes_blocked, "Refusing live test: safety guard blocked");

        let scan_res = crate::drivers::gamepad_vendors::commands::scan_vendor_gamepads_sync();
        println!("Vendor HID scan: {scan_res:?}");

        let candidates = ble::scan_keylinker_ble(5000).expect("WinRT BLE scan");
        println!("KeyLinker BLE candidates ({}): {candidates:?}", candidates.len());
        let Some(target) = candidates
            .iter()
            .find(|c| c.address.eq_ignore_ascii_case("98:B6:ED:DA:01:79") || c.is_zhixu_oui)
        else {
            println!("No ZhiXu/Manba BLE peripheral advertising right now (controller may be asleep).");
            return;
        };

        let cfg = ble::read_keylinker_config(&target.address).expect("KeyLinker BLE read_all");
        println!("Read config: {cfg:?}");

        let Some(orig_lights) = cfg.lights.clone() else {
            println!("No lights block present; skipping reversible RGB write.");
            return;
        };

        let mut test_lights = orig_lights.clone();
        for z in &mut test_lights.zones {
            z.color = [0, 180, 255];
            z.breathing = false;
            z.brightness = 255;
            z.speed = 0;
        }

        let write_res = ble::apply_keylinker_patch(
            &target.address,
            &KeyLinkerPatch {
                lights: Some(test_lights.clone()),
                ..Default::default()
            },
        );
        println!("Write result: {write_res:?}");

        // Always restore original lights regardless of write assertion outcome.
        let restore_res = ble::apply_keylinker_patch(
            &target.address,
            &KeyLinkerPatch {
                lights: Some(orig_lights.clone()),
                ..Default::default()
            },
        )
        .expect("Restore original lights");
        println!("Restore result: verified={}, mismatches={:?}", restore_res.verified, restore_res.mismatches);

        let write_out = write_res.expect("Write test lights");
        assert!(write_out.verified, "Write read-back mismatch: {:?}", write_out.mismatches);
        assert_eq!(write_out.applied.lights.as_ref(), Some(&test_lights));
        assert!(restore_res.verified, "Restore read-back mismatch: {:?}", restore_res.mismatches);
        assert_eq!(restore_res.applied.lights.as_ref(), Some(&orig_lights));
    }
}
