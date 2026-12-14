//! GameSir USB/2.4G vendor HID configuration protocol (`VID 0x3537`, Usage Page `0xFFF0`).
//!
//! Supports GameSir Cyclone 2 (`0x1053`, `0x101D`, `0x100B`, `0x102A`) and detects
//! sibling `0x3537` `0xFFF0` controllers (G7 Pro 8K `0x10B8`, Tarantula 8K `0x103C`).
//!
//! Protocol codec ported cleanly from `iitzrohan/ucon` (MIT License,
//! `crates/ucon-core/src/devices/gamesir/cyclone2/`) and
//! `pedrosegato/gamesir-reverse-engineering` (MIT License).
//!
//! Safety: Never emits firmware/UBOOT opcodes (`0x17` QuickUpdate, `0xFC`
//! RequestUpgrade, `0xF0` Download) and always verifies writes via read-back.
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use hidapi::{DeviceInfo, HidApi, HidDevice};
use serde::{Deserialize, Serialize};
use std::time::{Duration, Instant};

use super::safety;

pub const GAMESIR_VID: u16 = 0x3537;
pub const CONFIG_USAGE_PAGE: u16 = 0xFFF0;

pub const PID_CYCLONE2_WIRED_FW3: u16 = 0x1053;
pub const PID_CYCLONE2_WIRED_FW1: u16 = 0x101D;
pub const PID_CYCLONE2_DONGLE: u16 = 0x100B;
pub const PID_CYCLONE2_WIRELESS: u16 = 0x102A;
pub const PID_G7_PRO_8K: u16 = 0x10B8;
pub const PID_TARANTULA_8K: u16 = 0x103C;

pub const CYCLONE2_PIDS: &[u16] = &[
    PID_CYCLONE2_WIRED_FW3,
    PID_CYCLONE2_WIRED_FW1,
    PID_CYCLONE2_DONGLE,
    PID_CYCLONE2_WIRELESS,
];

pub const OUTPUT_REPORT_ID: u8 = 0x0F;
pub const RESPONSE_REPORT_ID: u8 = 0x10;
pub const STATE_REPORT_ID: u8 = 0x12;

pub const PACKET_SIZE: usize = 64;
pub const CHUNK_SIZE: usize = 58;
pub const GAME_PROFILE_SIZE: usize = 680;
pub const LIGHT_PROFILE_SIZE: usize = 635;

pub const NAME_SIZE: usize = 32;
pub const FUN_RESERVED_SIZE: usize = 17;
pub const MACRO_STEP_COUNT: usize = 30;
pub const CURVE_POINT_COUNT: usize = 5;
pub const LIGHT_ANIMATION_COUNT: usize = 5;
pub const LIGHT_FRAME_COUNT: usize = 8;
pub const LIGHT_ZONE_COUNT: usize = 5;
pub const LIGHT_ANIMATION_HEADER: usize = 4;
pub const LIGHT_FRAME_SIZE: usize = LIGHT_ZONE_COUNT * 3;
pub const LIGHT_ANIMATION_SIZE: usize = LIGHT_ANIMATION_HEADER + LIGHT_FRAME_COUNT * LIGHT_FRAME_SIZE;
pub const LIGHT_TRAILER_OFFSET: usize = 1 + LIGHT_ANIMATION_COUNT * LIGHT_ANIMATION_SIZE;
pub const LIGHT_RESERVED_SIZE: usize = 7;

pub const PROFILE_LIGHT_BANK: u8 = 32;

pub mod cmd {
    pub const WRITE_PROFILE: u8 = 0x03;
    pub const READ_PROFILE: u8 = 0x04;
    pub const READ_PROFILE_ACK: u8 = 0x05;
    pub const ACK: u8 = 0x06;
    pub const SWITCH_PROFILE: u8 = 0x07;
    pub const WRITE_PROFILE_TO_EEPROM: u8 = 0x08;
    pub const READ_FW_VERSION: u8 = 0x09;
    pub const READ_FW_VERSION_ACK: u8 = 0x0A;
    pub const READ_CURRENT_PROFILE: u8 = 0x0B;
    pub const READ_CURRENT_PROFILE_ACK: u8 = 0x0C;
    pub const LIGHT_STATUS: u8 = 0x0D;
    pub const VIBRATE: u8 = 0x20;
    pub const HEARTBEAT: u8 = 0xF2;
}

pub const MAPPED_BUTTON_NAMES: [&str; 16] = [
    "Up", "Down", "Left", "Right", "LB", "RB", "LS", "RS", "A", "B", "X", "Y", "Home", "View",
    "Menu", "Capture",
];

pub type Packet = [u8; PACKET_SIZE];

pub fn build_packet(command: u8, args: &[u8]) -> Packet {
    let mut out = [0u8; PACKET_SIZE];
    out[0] = OUTPUT_REPORT_ID;
    out[1] = command;
    let copy_len = args.len().min(PACKET_SIZE - 2);
    out[2..2 + copy_len].copy_from_slice(&args[..copy_len]);
    out
}

pub fn read_profile_packets(profile_num: u8, profile_size: usize) -> Vec<Packet> {
    let mut packets = Vec::new();
    let mut offset = 0usize;
    while offset < profile_size {
        let size = CHUNK_SIZE.min(profile_size - offset);
        packets.push(build_packet(
            cmd::READ_PROFILE,
            &[
                profile_num,
                (offset >> 8) as u8,
                (offset & 0xFF) as u8,
                size as u8,
            ],
        ));
        offset += size;
    }
    packets
}

pub fn write_profile_packets(profile_num: u8, offset: usize, data: &[u8]) -> Vec<Packet> {
    let mut packets = Vec::new();
    let mut idx = 0usize;
    while idx < data.len() {
        let size = CHUNK_SIZE.min(data.len() - idx);
        let cur_off = offset + idx;
        let mut args = Vec::with_capacity(4 + size);
        args.push(profile_num);
        args.push((cur_off >> 8) as u8);
        args.push((cur_off & 0xFF) as u8);
        args.push(size as u8);
        args.extend_from_slice(&data[idx..idx + size]);
        packets.push(build_packet(cmd::WRITE_PROFILE, &args));
        idx += size;
    }
    packets
}

pub fn diff_range(before: &[u8], after: &[u8]) -> Option<(usize, usize)> {
    let len = before.len().min(after.len());
    let start = (0..len).find(|&i| before[i] != after[i])?;
    let end = (start..len).rev().find(|&i| before[i] != after[i])?;
    Some((start, end))
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FirmwareVersion {
    pub controller: String,
    pub dongle: String,
}

fn decode_utf16le_version(bytes: &[u8]) -> String {
    let mut digits = String::new();
    for pair in bytes.chunks_exact(2) {
        let ch = u16::from_le_bytes([pair[0], pair[1]]);
        if let Some(c) = char::from_u32(u32::from(ch)) {
            if c.is_ascii_alphanumeric() {
                digits.push(c);
            }
        }
    }
    let trimmed = digits.strip_prefix('0').unwrap_or(&digits);
    if trimmed.is_empty() {
        return String::new();
    }
    trimmed
        .chars()
        .map(|c| c.to_string())
        .collect::<Vec<_>>()
        .join(".")
}

pub fn parse_fw_version(raw: &[u8]) -> FirmwareVersion {
    let controller = if raw.len() >= 10 {
        decode_utf16le_version(&raw[2..10])
    } else {
        String::new()
    };
    let dongle = if raw.len() >= 18 {
        decode_utf16le_version(&raw[10..18])
    } else {
        String::new()
    };
    FirmwareVersion { controller, dongle }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Rgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightFrame {
    pub lower_left: Rgb,
    pub lower_right: Rgb,
    pub upper_left: Rgb,
    pub home: Rgb,
    pub upper_right: Rgb,
}

impl LightFrame {
    fn as_wire_zones(&self) -> [Rgb; 5] {
        [
            self.lower_left,
            self.lower_right,
            self.upper_left,
            self.home,
            self.upper_right,
        ]
    }

    fn from_wire_zones(z: [Rgb; 5]) -> Self {
        Self {
            lower_left: z[0],
            lower_right: z[1],
            upper_left: z[2],
            home: z[3],
            upper_right: z[4],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightAnimation {
    pub keyframe_count: u8,
    pub effect_count: u8,
    pub speed: u8,
    pub brightness: u8,
    pub frames: Vec<LightFrame>,
}

impl Default for LightAnimation {
    fn default() -> Self {
        Self {
            keyframe_count: 1,
            effect_count: 5,
            speed: 10,
            brightness: 100,
            frames: vec![LightFrame::default(); LIGHT_FRAME_COUNT],
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LightProfile {
    pub active_animation: u8,
    pub animations: Vec<LightAnimation>,
    pub audio_reactive: bool,
    pub user_effect_index: u8,
    pub profile_led: Rgb,
    pub raise_to_wake: bool,
    pub standby_minutes: u8,
    pub reserved: Vec<u8>,
}

pub fn decode_light_profile(bytes: &[u8]) -> Result<LightProfile, String> {
    if bytes.len() != LIGHT_PROFILE_SIZE {
        return Err(format!(
            "GameSir light profile must be {LIGHT_PROFILE_SIZE} bytes, got {}",
            bytes.len()
        ));
    }
    let rgb_at = |o: usize| Rgb {
        r: bytes[o],
        g: bytes[o + 1],
        b: bytes[o + 2],
    };
    let mut animations = Vec::with_capacity(LIGHT_ANIMATION_COUNT);
    for a in 0..LIGHT_ANIMATION_COUNT {
        let base = 1 + a * LIGHT_ANIMATION_SIZE;
        let mut frames = Vec::with_capacity(LIGHT_FRAME_COUNT);
        for f in 0..LIGHT_FRAME_COUNT {
            let fb = base + LIGHT_ANIMATION_HEADER + f * LIGHT_FRAME_SIZE;
            frames.push(LightFrame::from_wire_zones([
                rgb_at(fb),
                rgb_at(fb + 3),
                rgb_at(fb + 6),
                rgb_at(fb + 9),
                rgb_at(fb + 12),
            ]));
        }
        animations.push(LightAnimation {
            keyframe_count: bytes[base].clamp(1, LIGHT_FRAME_COUNT as u8),
            effect_count: bytes[base + 1],
            speed: 20u8.saturating_sub(bytes[base + 2].min(20)),
            brightness: bytes[base + 3].min(100),
            frames,
        });
    }
    Ok(LightProfile {
        active_animation: bytes[0].min(3),
        animations,
        audio_reactive: (bytes[LIGHT_TRAILER_OFFSET] & 1) == 1,
        user_effect_index: bytes[LIGHT_TRAILER_OFFSET + 1],
        profile_led: rgb_at(LIGHT_TRAILER_OFFSET + 2),
        raise_to_wake: (bytes[LIGHT_TRAILER_OFFSET + 5] & 1) == 1,
        standby_minutes: bytes[LIGHT_TRAILER_OFFSET + 6],
        reserved: bytes[LIGHT_TRAILER_OFFSET + 7..LIGHT_TRAILER_OFFSET + 7 + LIGHT_RESERVED_SIZE]
            .to_vec(),
    })
}

pub fn encode_light_profile(p: &LightProfile) -> [u8; LIGHT_PROFILE_SIZE] {
    let mut out = [0u8; LIGHT_PROFILE_SIZE];
    let put_rgb = |buf: &mut [u8], o: usize, c: Rgb| {
        buf[o] = c.r;
        buf[o + 1] = c.g;
        buf[o + 2] = c.b;
    };

    out[0] = p.active_animation.min(3);
    for (a_idx, anim) in p.animations.iter().take(LIGHT_ANIMATION_COUNT).enumerate() {
        let base = 1 + a_idx * LIGHT_ANIMATION_SIZE;
        out[base] = anim.keyframe_count.clamp(1, LIGHT_FRAME_COUNT as u8);
        out[base + 1] = if anim.effect_count == 0 {
            5
        } else {
            anim.effect_count
        };
        out[base + 2] = 20u8.saturating_sub(anim.speed.min(20));
        out[base + 3] = anim.brightness.min(100);
        for (f_idx, fr) in anim.frames.iter().take(LIGHT_FRAME_COUNT).enumerate() {
            let fb = base + LIGHT_ANIMATION_HEADER + f_idx * LIGHT_FRAME_SIZE;
            for (z_idx, c) in fr.as_wire_zones().into_iter().enumerate() {
                put_rgb(&mut out, fb + z_idx * 3, c);
            }
        }
    }

    out[LIGHT_TRAILER_OFFSET] = u8::from(p.audio_reactive);
    out[LIGHT_TRAILER_OFFSET + 1] = p.user_effect_index;
    put_rgb(&mut out, LIGHT_TRAILER_OFFSET + 2, p.profile_led);
    out[LIGHT_TRAILER_OFFSET + 5] = u8::from(p.raise_to_wake);
    out[LIGHT_TRAILER_OFFSET + 6] = p.standby_minutes;
    let res_len = p.reserved.len().min(LIGHT_RESERVED_SIZE);
    out[LIGHT_TRAILER_OFFSET + 7..LIGHT_TRAILER_OFFSET + 7 + res_len]
        .copy_from_slice(&p.reserved[..res_len]);
    out
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct KeyMapping {
    pub turbo_enabled: bool,
    pub turbo_speed: u8,
    pub map_enabled: bool,
    pub map_to: [u8; 3],
    pub toggle: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroStep {
    pub key: u8,
    pub hold_ms: u16,
    pub delay_ms: u16,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MacroConfig {
    pub enabled: bool,
    pub hold_to_trigger: bool,
    pub loop_enabled: bool,
    pub loop_ms: u16,
    pub steps: Vec<MacroStep>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BackButton {
    pub mapping: KeyMapping,
    pub macro_cfg: MacroConfig,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Deadzone {
    pub enabled: bool,
    pub start: u8,
    pub end: u8,
    pub anti_start: u8,
    pub anti_end: u8,
}

impl Default for Deadzone {
    fn default() -> Self {
        Self {
            enabled: true,
            start: 10,
            end: 100,
            anti_start: 0,
            anti_end: 100,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Curve {
    pub enabled: bool,
    pub curve_type: u8,
    pub curvature: u8,
    pub points: [[u8; 2]; CURVE_POINT_COUNT],
}

impl Default for Curve {
    fn default() -> Self {
        Self {
            enabled: false,
            curve_type: 0,
            curvature: 100,
            points: [[0, 0], [64, 64], [128, 128], [192, 192], [255, 255]],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HairTrigger {
    pub enabled: bool,
    pub mode: u8,
    pub start: u8,
    pub end: u8,
}

impl Default for HairTrigger {
    fn default() -> Self {
        Self {
            enabled: false,
            mode: 1,
            start: 1,
            end: 100,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct TriggerConfig {
    pub mapping: KeyMapping,
    pub deadzone: Deadzone,
    pub hair_trigger: HairTrigger,
    pub curve: Curve,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AxisMapping {
    pub enabled: bool,
    pub flip_x: bool,
    pub flip_y: bool,
    pub axis_ratio: u8,
    pub mouse_dpi: u8,
    pub output: u8,
    pub cross: u8,
    pub up: u8,
    pub down: u8,
    pub left: u8,
    pub right: u8,
    pub outline: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StickConfig {
    pub enabled: bool,
    pub square: u8,
    pub deadzone: Deadzone,
    pub curve: Curve,
    pub map: AxisMapping,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionConfig {
    pub activation: u8,
    pub activation_key: u8,
    pub active_axis: u8,
    pub deadzone: Deadzone,
    pub curve: Curve,
    pub map: AxisMapping,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct MotorsConfig {
    pub left: u8,
    pub right: u8,
    pub left_trigger: u8,
    pub right_trigger: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioConfig {
    pub enabled: bool,
    pub volume: u8,
    pub mixer: u8,
    pub mic_mute: u8,
    pub mic_sensitivity: u8,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShiftConfig {
    pub enabled: bool,
    pub value: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct FunData {
    pub motors: MotorsConfig,
    pub audio: AudioConfig,
    pub shift: ShiftConfig,
    pub dpad_diagonal_lock: bool,
    pub xinput_abxy_swap: bool,
    pub switch_abxy_swap: bool,
    pub report_rate: u8,
    pub reserved: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameProfile {
    pub name: String,
    pub fun: FunData,
    pub buttons: Vec<KeyMapping>,
    pub l4: BackButton,
    pub r4: BackButton,
    pub lt: TriggerConfig,
    pub rt: TriggerConfig,
    pub left_stick: StickConfig,
    pub right_stick: StickConfig,
    pub gyro_aim: MotionConfig,
    pub gyro_tilt: MotionConfig,
}

struct Reader<'a> {
    buf: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn new(buf: &'a [u8]) -> Self {
        Self { buf, pos: 0 }
    }
    fn u8(&mut self) -> u8 {
        let v = self.buf[self.pos];
        self.pos += 1;
        v
    }
    fn flag(&mut self) -> bool {
        (self.u8() & 1) != 0
    }
    fn u16be(&mut self) -> u16 {
        let hi = self.u8();
        let lo = self.u8();
        u16::from_be_bytes([hi, lo])
    }
    fn slice(&mut self, n: usize) -> &'a [u8] {
        let s = &self.buf[self.pos..self.pos + n];
        self.pos += n;
        s
    }
}

struct Writer {
    buf: Vec<u8>,
}

impl Writer {
    fn new() -> Self {
        Self {
            buf: Vec::with_capacity(GAME_PROFILE_SIZE),
        }
    }
    fn u8(&mut self, v: u8) {
        self.buf.push(v);
    }
    fn flag(&mut self, v: bool) {
        self.buf.push(u8::from(v));
    }
    fn u16be(&mut self, v: u16) {
        self.buf.extend_from_slice(&v.to_be_bytes());
    }
    fn bytes_padded(&mut self, data: &[u8], len: usize) {
        let n = data.len().min(len);
        self.buf.extend_from_slice(&data[..n]);
        self.buf.resize(self.buf.len() + (len - n), 0);
    }
}

const MACRO_FLAG_ENABLED: u8 = 1;
const MACRO_FLAG_HOLD: u8 = 2;
const MACRO_FLAG_LOOP: u8 = 4;
const HAIR_TRIGGER_ON: u8 = 0x80;
const HAIR_TRIGGER_MODE_MASK: u8 = 0x03;

fn read_key_mapping(r: &mut Reader<'_>) -> KeyMapping {
    KeyMapping {
        turbo_enabled: r.flag(),
        turbo_speed: r.u8(),
        map_enabled: r.flag(),
        map_to: [r.u8(), r.u8(), r.u8()],
        toggle: r.flag(),
    }
}

fn write_key_mapping(w: &mut Writer, k: &KeyMapping) {
    w.flag(k.turbo_enabled);
    w.u8(k.turbo_speed.min(30));
    w.flag(k.map_enabled);
    w.bytes_padded(&k.map_to, 3);
    w.flag(k.toggle);
}

fn read_macro(r: &mut Reader<'_>) -> MacroConfig {
    let flags = r.u8();
    let loop_ms = r.u16be();
    let step_count = (r.u8() as usize).min(MACRO_STEP_COUNT);
    let mut steps = Vec::with_capacity(step_count);
    for i in 0..MACRO_STEP_COUNT {
        let key = r.u8();
        let hold_ms = r.u16be();
        let delay_ms = if i < MACRO_STEP_COUNT - 1 {
            r.u16be()
        } else {
            0
        };
        if i < step_count {
            steps.push(MacroStep {
                key,
                hold_ms,
                delay_ms,
            });
        }
    }
    MacroConfig {
        enabled: (flags & MACRO_FLAG_ENABLED) != 0,
        hold_to_trigger: (flags & MACRO_FLAG_HOLD) != 0,
        loop_enabled: (flags & MACRO_FLAG_LOOP) != 0,
        loop_ms,
        steps,
    }
}

fn write_macro(w: &mut Writer, m: &MacroConfig) {
    let flags = (if m.enabled { MACRO_FLAG_ENABLED } else { 0 })
        | (if m.hold_to_trigger { MACRO_FLAG_HOLD } else { 0 })
        | (if m.loop_enabled { MACRO_FLAG_LOOP } else { 0 });
    let count = m.steps.len().min(MACRO_STEP_COUNT);
    w.u8(flags);
    w.u16be(m.loop_ms);
    w.u8(count as u8);
    for i in 0..MACRO_STEP_COUNT {
        let step = m.steps.get(i).copied().unwrap_or_default();
        w.u8(step.key);
        w.u16be(step.hold_ms);
        if i < MACRO_STEP_COUNT - 1 {
            w.u16be(step.delay_ms);
        }
    }
}

fn read_deadzone(r: &mut Reader<'_>) -> Deadzone {
    Deadzone {
        enabled: r.flag(),
        start: r.u8(),
        end: r.u8(),
        anti_start: r.u8(),
        anti_end: r.u8(),
    }
}

fn write_deadzone(w: &mut Writer, d: &Deadzone) {
    w.flag(d.enabled);
    w.u8(d.start.min(100));
    w.u8(d.end.min(100));
    w.u8(d.anti_start.min(100));
    w.u8(d.anti_end.min(100));
}

fn read_curve(r: &mut Reader<'_>) -> Curve {
    let enabled = r.flag();
    let curve_type = r.u8();
    let curvature = r.u8();
    let points = std::array::from_fn(|_| [r.u8(), r.u8()]);
    Curve {
        enabled,
        curve_type,
        curvature,
        points,
    }
}

fn write_curve(w: &mut Writer, c: &Curve) {
    w.flag(c.enabled);
    w.u8(c.curve_type);
    w.u8(c.curvature.min(100));
    for pt in c.points {
        w.u8(pt[0]);
        w.u8(pt[1]);
    }
}

fn read_trigger(r: &mut Reader<'_>) -> TriggerConfig {
    let turbo_enabled = r.flag();
    let turbo_speed = r.u8();
    let deadzone = read_deadzone(r);
    let map_enabled = r.flag();
    let map_to = [r.u8(), r.u8(), r.u8()];
    let toggle = r.flag();
    let status = r.u8();
    let hair_trigger = HairTrigger {
        enabled: (status & HAIR_TRIGGER_ON) != 0,
        mode: status & HAIR_TRIGGER_MODE_MASK,
        start: r.u8(),
        end: r.u8(),
    };
    let curve = read_curve(r);
    TriggerConfig {
        mapping: KeyMapping {
            turbo_enabled,
            turbo_speed,
            map_enabled,
            map_to,
            toggle,
        },
        deadzone,
        hair_trigger,
        curve,
    }
}

fn write_trigger(w: &mut Writer, t: &TriggerConfig) {
    w.flag(t.mapping.turbo_enabled);
    w.u8(t.mapping.turbo_speed.min(30));
    write_deadzone(w, &t.deadzone);
    w.flag(t.mapping.map_enabled);
    w.bytes_padded(&t.mapping.map_to, 3);
    w.flag(t.mapping.toggle);
    let status = (if t.hair_trigger.enabled {
        HAIR_TRIGGER_ON
    } else {
        0
    }) | (t.hair_trigger.mode & HAIR_TRIGGER_MODE_MASK);
    w.u8(status);
    w.u8(t.hair_trigger.start.clamp(1, 100));
    w.u8(t.hair_trigger.end.clamp(1, 100));
    write_curve(w, &t.curve);
}

fn read_axis_mapping(r: &mut Reader<'_>) -> AxisMapping {
    AxisMapping {
        enabled: r.flag(),
        flip_x: r.flag(),
        flip_y: r.flag(),
        axis_ratio: r.u8(),
        mouse_dpi: r.u8(),
        output: r.u8(),
        cross: r.u8(),
        up: r.u8(),
        down: r.u8(),
        left: r.u8(),
        right: r.u8(),
        outline: r.u8(),
    }
}

fn write_axis_mapping(w: &mut Writer, m: &AxisMapping) {
    w.flag(m.enabled);
    w.flag(m.flip_x);
    w.flag(m.flip_y);
    w.u8(m.axis_ratio);
    w.u8(m.mouse_dpi);
    w.u8(m.output);
    w.u8(m.cross);
    w.u8(m.up);
    w.u8(m.down);
    w.u8(m.left);
    w.u8(m.right);
    w.u8(m.outline);
}

fn read_stick(r: &mut Reader<'_>) -> StickConfig {
    StickConfig {
        enabled: r.flag(),
        square: r.u8(),
        deadzone: read_deadzone(r),
        curve: read_curve(r),
        map: read_axis_mapping(r),
    }
}

fn write_stick(w: &mut Writer, s: &StickConfig) {
    w.flag(s.enabled);
    w.u8(s.square);
    write_deadzone(w, &s.deadzone);
    write_curve(w, &s.curve);
    write_axis_mapping(w, &s.map);
}

fn read_motion(r: &mut Reader<'_>) -> MotionConfig {
    MotionConfig {
        activation: r.u8(),
        activation_key: r.u8(),
        active_axis: r.u8(),
        deadzone: read_deadzone(r),
        curve: read_curve(r),
        map: read_axis_mapping(r),
    }
}

fn write_motion(w: &mut Writer, m: &MotionConfig) {
    w.u8(m.activation);
    w.u8(m.activation_key);
    w.u8(m.active_axis);
    write_deadzone(w, &m.deadzone);
    write_curve(w, &m.curve);
    write_axis_mapping(w, &m.map);
}

pub fn decode_game_profile(bytes: &[u8]) -> Result<GameProfile, String> {
    if bytes.len() != GAME_PROFILE_SIZE {
        return Err(format!(
            "GameSir game profile must be {GAME_PROFILE_SIZE} bytes, got {}",
            bytes.len()
        ));
    }
    let mut r = Reader::new(bytes);
    let name_bytes = r.slice(NAME_SIZE);
    let end = name_bytes.iter().position(|&b| b == 0).unwrap_or(NAME_SIZE);
    let name = String::from_utf8_lossy(&name_bytes[..end]).to_string();

    let fun = FunData {
        motors: MotorsConfig {
            left: r.u8(),
            right: r.u8(),
            left_trigger: r.u8(),
            right_trigger: r.u8(),
        },
        audio: AudioConfig {
            enabled: r.flag(),
            volume: r.u8(),
            mixer: r.u8(),
            mic_mute: r.u8(),
            mic_sensitivity: r.u8(),
        },
        shift: ShiftConfig {
            enabled: r.flag(),
            value: r.u8(),
        },
        dpad_diagonal_lock: r.flag(),
        xinput_abxy_swap: r.flag(),
        switch_abxy_swap: r.flag(),
        report_rate: r.u8(),
        reserved: r.slice(FUN_RESERVED_SIZE).to_vec(),
    };

    let buttons = (0..16).map(|_| read_key_mapping(&mut r)).collect();
    let l4 = BackButton {
        mapping: read_key_mapping(&mut r),
        macro_cfg: read_macro(&mut r),
    };
    let r4 = BackButton {
        mapping: read_key_mapping(&mut r),
        macro_cfg: read_macro(&mut r),
    };
    let lt = read_trigger(&mut r);
    let rt = read_trigger(&mut r);
    let left_stick = read_stick(&mut r);
    let right_stick = read_stick(&mut r);
    let gyro_aim = read_motion(&mut r);
    let gyro_tilt = read_motion(&mut r);

    Ok(GameProfile {
        name,
        fun,
        buttons,
        l4,
        r4,
        lt,
        rt,
        left_stick,
        right_stick,
        gyro_aim,
        gyro_tilt,
    })
}

pub fn encode_game_profile(p: &GameProfile) -> [u8; GAME_PROFILE_SIZE] {
    let mut w = Writer::new();
    let name_bytes = p.name.as_bytes();
    w.bytes_padded(&name_bytes[..name_bytes.len().min(NAME_SIZE - 1)], NAME_SIZE);
    w.u8(p.fun.motors.left);
    w.u8(p.fun.motors.right);
    w.u8(p.fun.motors.left_trigger);
    w.u8(p.fun.motors.right_trigger);
    w.flag(p.fun.audio.enabled);
    w.u8(p.fun.audio.volume);
    w.u8(p.fun.audio.mixer);
    w.u8(p.fun.audio.mic_mute);
    w.u8(p.fun.audio.mic_sensitivity);
    w.flag(p.fun.shift.enabled);
    w.u8(p.fun.shift.value);
    w.flag(p.fun.dpad_diagonal_lock);
    w.flag(p.fun.xinput_abxy_swap);
    w.flag(p.fun.switch_abxy_swap);
    w.u8(p.fun.report_rate);
    w.bytes_padded(&p.fun.reserved, FUN_RESERVED_SIZE);

    for i in 0..16 {
        let km = p.buttons.get(i).cloned().unwrap_or_default();
        write_key_mapping(&mut w, &km);
    }
    write_key_mapping(&mut w, &p.l4.mapping);
    write_macro(&mut w, &p.l4.macro_cfg);
    write_key_mapping(&mut w, &p.r4.mapping);
    write_macro(&mut w, &p.r4.macro_cfg);
    write_trigger(&mut w, &p.lt);
    write_trigger(&mut w, &p.rt);
    write_stick(&mut w, &p.left_stick);
    write_stick(&mut w, &p.right_stick);
    write_motion(&mut w, &p.gyro_aim);
    write_motion(&mut w, &p.gyro_tilt);

    let mut out = [0u8; GAME_PROFILE_SIZE];
    out.copy_from_slice(&w.buf[..GAME_PROFILE_SIZE]);
    out
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSirDeviceInfo {
    pub path: String,
    pub product: String,
    pub vendor_id: u16,
    pub product_id: u16,
    pub profile_writable: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSirConfig {
    pub firmware: Option<FirmwareVersion>,
    pub active_profile: u8,
    pub profile_writable: bool,
    pub game_profile: Option<GameProfile>,
    pub light_profile: Option<LightProfile>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct GameSirPatch {
    pub active_profile: Option<u8>,
    pub game_profile: Option<GameProfile>,
    pub light_profile: Option<LightProfile>,
}

pub fn model_name(pid: u16) -> &'static str {
    match pid {
        PID_CYCLONE2_WIRED_FW3 | PID_CYCLONE2_WIRED_FW1 | PID_CYCLONE2_DONGLE | PID_CYCLONE2_WIRELESS => {
            "GameSir Cyclone 2"
        }
        PID_G7_PRO_8K => "GameSir G7 Pro 8K",
        PID_TARANTULA_8K => "GameSir Tarantula Pro 8K",
        _ => "GameSir Controller",
    }
}

pub fn discover_gamesir(infos: &[DeviceInfo]) -> Vec<GameSirDeviceInfo> {
    let mut out = Vec::new();
    for info in infos {
        if info.vendor_id() != GAMESIR_VID || info.usage_page() != CONFIG_USAGE_PAGE {
            continue;
        }
        let pid = info.product_id();
        let product = info
            .product_string()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| model_name(pid))
            .to_string();
        let path = info.path().to_string_lossy().to_string();
        if out.iter().any(|d: &GameSirDeviceInfo| d.path == path) {
            continue;
        }
        out.push(GameSirDeviceInfo {
            path,
            product,
            vendor_id: GAMESIR_VID,
            product_id: pid,
            profile_writable: CYCLONE2_PIDS.contains(&pid),
        });
    }
    out
}

fn open_gamesir_path(api: &HidApi, path: &str) -> Result<(HidDevice, u16), String> {
    let info = api
        .device_list()
        .find(|i| i.path().to_string_lossy() == path && i.vendor_id() == GAMESIR_VID)
        .ok_or_else(|| format!("GameSir config interface not found at {path}"))?;
    let pid = info.product_id();
    let dev = crate::drivers::open_info(api, info)?;
    Ok((dev, pid))
}

fn exchange_cmd(dev: &HidDevice, pkt: &Packet, expected_cmd: u8) -> Result<Vec<u8>, String> {
    dev.write(pkt).map_err(|e| format!("GameSir HID write failed: {e}"))?;
    let deadline = Instant::now() + Duration::from_millis(900);
    let mut buf = [0u8; PACKET_SIZE];
    while Instant::now() < deadline {
        let n = dev
            .read_timeout(&mut buf, 120)
            .map_err(|e| format!("GameSir HID read failed: {e}"))?;
        if n == 0 {
            continue;
        }
        if buf[0] == STATE_REPORT_ID {
            continue;
        }
        if buf[0] == RESPONSE_REPORT_ID && n >= 2 && buf[1] == expected_cmd {
            return Ok(buf[..n].to_vec());
        }
        if buf[0] == RESPONSE_REPORT_ID && n >= 3 && buf[1] == cmd::ACK && buf[2] == 1 {
            std::thread::sleep(Duration::from_millis(25));
            continue;
        }
    }
    Err(format!("GameSir HID timeout waiting for cmd 0x{expected_cmd:02X}"))
}

fn read_bank_bytes(dev: &HidDevice, bank: u8, size: usize) -> Result<Vec<u8>, String> {
    let mut out = vec![0u8; size];
    for pkt in read_profile_packets(bank, size) {
        let resp = exchange_cmd(dev, &pkt, cmd::READ_PROFILE_ACK)?;
        if resp.len() < 6 {
            return Err("GameSir short profile chunk".to_string());
        }
        let off = ((resp[3] as usize) << 8) | (resp[4] as usize);
        let len = (resp[5] as usize).min(resp.len().saturating_sub(6));
        if off + len <= out.len() {
            out[off..off + len].copy_from_slice(&resp[6..6 + len]);
        }
    }
    Ok(out)
}

pub fn read_gamesir_config(path: &str) -> Result<GameSirConfig, String> {
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, pid) = open_gamesir_path(&api, path)?;
    crate::drivers::hid_drain(&dev, 8);
    let _ = dev.write(&build_packet(cmd::HEARTBEAT, &[0]));

    let firmware = exchange_cmd(&dev, &build_packet(cmd::READ_FW_VERSION, &[]), cmd::READ_FW_VERSION_ACK)
        .ok()
        .map(|raw| parse_fw_version(&raw));

    let active_profile = exchange_cmd(
        &dev,
        &build_packet(cmd::READ_CURRENT_PROFILE, &[]),
        cmd::READ_CURRENT_PROFILE_ACK,
    )
    .ok()
    .and_then(|r| r.get(2).copied())
    .unwrap_or(1)
    .clamp(1, 5);

    let profile_writable = CYCLONE2_PIDS.contains(&pid);
    if !profile_writable {
        return Ok(GameSirConfig {
            firmware,
            active_profile,
            profile_writable: false,
            game_profile: None,
            light_profile: None,
        });
    }

    let gp_bytes = read_bank_bytes(&dev, active_profile, GAME_PROFILE_SIZE)?;
    let lp_bytes = read_bank_bytes(&dev, PROFILE_LIGHT_BANK, LIGHT_PROFILE_SIZE)?;

    Ok(GameSirConfig {
        firmware,
        active_profile,
        profile_writable: true,
        game_profile: Some(decode_game_profile(&gp_bytes)?),
        light_profile: Some(decode_light_profile(&lp_bytes)?),
    })
}

pub fn apply_gamesir_patch(
    path: &str,
    patch: &GameSirPatch,
) -> Result<(GameSirConfig, GameSirConfig, bool, Vec<String>), String> {
    safety::ensure_writes_allowed()?;
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, pid) = open_gamesir_path(&api, path)?;
    if !CYCLONE2_PIDS.contains(&pid) {
        return Err(format!(
            "Refusing profile write for unverified GameSir PID 0x{pid:04X}; read-only diagnostics only"
        ));
    }

    let previous = read_gamesir_config(path)?;
    let mut mismatches = Vec::new();
    let target_slot = patch.active_profile.unwrap_or(previous.active_profile).clamp(1, 5);

    if let Some(new_slot) = patch.active_profile {
        if new_slot != previous.active_profile {
            let _ = exchange_cmd(&dev, &build_packet(cmd::SWITCH_PROFILE, &[target_slot]), cmd::ACK)?;
        }
    }

    if let Some(gp) = &patch.game_profile {
        let before = read_bank_bytes(&dev, target_slot, GAME_PROFILE_SIZE)?;
        let after = encode_game_profile(gp);
        if let Some((start, end)) = diff_range(&before, &after) {
            for pkt in write_profile_packets(target_slot, start, &after[start..=end]) {
                exchange_cmd(&dev, &pkt, cmd::ACK)?;
            }
            let _ = exchange_cmd(
                &dev,
                &build_packet(cmd::WRITE_PROFILE_TO_EEPROM, &[target_slot]),
                cmd::ACK,
            );
            std::thread::sleep(Duration::from_millis(80));
            let rb = read_bank_bytes(&dev, target_slot, GAME_PROFILE_SIZE)?;
            if rb != after {
                mismatches.push("GameSir game profile read-back mismatch".to_string());
            }
        }
    }

    if let Some(lp) = &patch.light_profile {
        let before = read_bank_bytes(&dev, PROFILE_LIGHT_BANK, LIGHT_PROFILE_SIZE)?;
        let after = encode_light_profile(lp);
        if let Some((start, end)) = diff_range(&before, &after) {
            for pkt in write_profile_packets(PROFILE_LIGHT_BANK, start, &after[start..=end]) {
                exchange_cmd(&dev, &pkt, cmd::ACK)?;
            }
            let _ = exchange_cmd(
                &dev,
                &build_packet(cmd::WRITE_PROFILE_TO_EEPROM, &[PROFILE_LIGHT_BANK]),
                cmd::ACK,
            );
            let _ = exchange_cmd(&dev, &build_packet(cmd::LIGHT_STATUS, &[1, 0]), cmd::ACK);
            std::thread::sleep(Duration::from_millis(80));
            let rb = read_bank_bytes(&dev, PROFILE_LIGHT_BANK, LIGHT_PROFILE_SIZE)?;
            if rb != after {
                mismatches.push("GameSir light profile read-back mismatch".to_string());
            }
        }
    }

    let applied = read_gamesir_config(path)?;
    let verified = mismatches.is_empty();
    Ok((previous, applied, verified, mismatches))
}

pub fn test_gamesir_rumble(path: &str, left: u8, right: u8, duration_ms: u16) -> Result<(), String> {
    let api = crate::drivers::hid_context::for_command()?;
    let (dev, _) = open_gamesir_path(&api, path)?;
    dev.write(&build_packet(cmd::VIBRATE, &[0x66, 0x55, left, right]))
        .map_err(|e| format!("GameSir vibrate write failed: {e}"))?;
    if duration_ms > 0 {
        std::thread::sleep(Duration::from_millis(duration_ms.min(2000) as u64));
        let _ = dev.write(&build_packet(cmd::VIBRATE, &[0x66, 0x55, 0, 0]));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrips_cyclone2_game_profile_680_bytes() {
        let mut p = GameProfile {
            name: "Competitive".to_string(),
            fun: FunData {
                motors: MotorsConfig {
                    left: 80,
                    right: 60,
                    left_trigger: 50,
                    right_trigger: 50,
                },
                report_rate: 2,
                xinput_abxy_swap: true,
                reserved: vec![0; FUN_RESERVED_SIZE],
                ..Default::default()
            },
            buttons: vec![KeyMapping::default(); 16],
            l4: BackButton::default(),
            r4: BackButton::default(),
            lt: TriggerConfig::default(),
            rt: TriggerConfig::default(),
            left_stick: StickConfig::default(),
            right_stick: StickConfig::default(),
            gyro_aim: MotionConfig::default(),
            gyro_tilt: MotionConfig::default(),
        };
        p.l4.mapping.map_enabled = true;
        p.l4.mapping.map_to = [9, 0, 0];
        p.lt.hair_trigger = HairTrigger {
            enabled: true,
            mode: 1,
            start: 12,
            end: 24,
        };
        let encoded = encode_game_profile(&p);
        assert_eq!(encoded.len(), GAME_PROFILE_SIZE);
        let decoded = decode_game_profile(&encoded).unwrap();
        assert_eq!(decoded, p);
    }

    #[test]
    fn roundtrips_cyclone2_light_profile_635_bytes() {
        let mut lp = LightProfile {
            active_animation: 2,
            animations: vec![LightAnimation::default(); LIGHT_ANIMATION_COUNT],
            audio_reactive: false,
            user_effect_index: 1,
            profile_led: Rgb { r: 0, g: 170, b: 255 },
            raise_to_wake: true,
            standby_minutes: 10,
            reserved: vec![1, 0, 0, 0, 0, 0, 0],
        };
        lp.animations[2].brightness = 80;
        lp.animations[2].speed = 15;
        lp.animations[2].frames[0].home = Rgb { r: 255, g: 40, b: 80 };
        let encoded = encode_light_profile(&lp);
        assert_eq!(encoded.len(), LIGHT_PROFILE_SIZE);
        let decoded = decode_light_profile(&encoded).unwrap();
        assert_eq!(decoded, lp);
    }

    #[test]
    fn parses_utf16le_firmware_versions() {
        let raw = [
            0x10, 0x0A, 0x30, 0x00, 0x33, 0x00, 0x35, 0x00, 0x36, 0x00, 0x30, 0x00, 0x31, 0x00,
            0x32, 0x00, 0x31, 0x00,
        ];
        let v = parse_fw_version(&raw);
        assert_eq!(v.controller, "3.5.6");
        assert_eq!(v.dongle, "1.2.1");
    }
}
