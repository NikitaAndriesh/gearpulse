//! Jabra GN, Poly/Plantronics and EPOS H3PRO Hybrid protocol ports.

use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::models::HeadsetControls;

use super::{map_range, map_sidetone_discrete, read_some, write_ok, BatteryReading};

// ---------------------------------------------------------------------------
// Jabra GN Protocol (Link 380/390 dongles, Evolve2 65 Flex over USB)
// ---------------------------------------------------------------------------

const JABRA_REPORT_ID: u8 = 0x05;
const JABRA_SIDETONE_DB: [i8; 6] = [-9, -6, -3, 0, 3, 6];

pub(super) struct Jabra {
    sequence: u8,
    address: u8,
}

fn jabra_frame(
    address: u8,
    frame_type: u8,
    command: u8,
    sub: u8,
    sequence: u8,
    payload: &[u8],
) -> [u8; 64] {
    let mut frame = [0u8; 64];
    let payload = &payload[..payload.len().min(57)];
    frame[0] = JABRA_REPORT_ID;
    frame[1] = address;
    frame[2] = 0x00; // host
    frame[3] = sequence;
    frame[4] = (frame_type << 6) | (6 + payload.len() as u8);
    frame[5] = command;
    frame[6] = sub;
    frame[7..7 + payload.len()].copy_from_slice(payload);
    frame
}

fn jabra_nack_message(reason: u8) -> String {
    match reason {
        0xF3..=0xF5 => {
            "Headset not connected to the Jabra dongle (powered off or out of range)".to_string()
        }
        0xF6 | 0xFF => "The paired Jabra headset does not implement this setting".to_string(),
        _ => "Jabra device rejected the command (NACK)".to_string(),
    }
}

impl Jabra {
    pub(super) fn new_for(pid: u16) -> Self {
        Self {
            sequence: 0,
            // A headset on its own USB cable answers at 0x08; behind a dongle at 0x04.
            address: if matches!(pid, 0x2517..=0x2519 | 0x2546..=0x2548) {
                0x08
            } else {
                0x04
            },
        }
    }

    fn request(
        &mut self,
        dev: &HidDevice,
        frame_type: u8,
        command: u8,
        sub: u8,
        payload: &[u8],
    ) -> Result<Vec<u8>, String> {
        let sequence = self.sequence;
        self.sequence = self.sequence.wrapping_add(1);
        write_ok(
            dev,
            &jabra_frame(self.address, frame_type, command, sub, sequence, payload),
        )?;

        for _ in 0..16 {
            let reply = match read_some(dev, 64, 1000) {
                Ok(reply) => reply,
                Err(_) => return Err("No reply from the Jabra dongle".to_string()),
            };
            if reply.len() < 7
                || reply[0] != JABRA_REPORT_ID
                || (reply[4] >> 6) != 0x03
                || reply[3] != sequence
            {
                continue;
            }
            if reply[5] == 0xFE {
                return Err(jabra_nack_message(reply[6]));
            }
            return Ok(reply);
        }
        Err("No reply for the requested Jabra command".to_string())
    }

    pub(super) fn get(&mut self, dev: &HidDevice, command: u8, sub: u8) -> Result<Vec<u8>, String> {
        let reply = self.request(dev, 0x01, command, sub, &[])?;
        Ok(jabra_payload(&reply).to_vec())
    }

    pub(super) fn set(
        &mut self,
        dev: &HidDevice,
        command: u8,
        sub: u8,
        payload: &[u8],
    ) -> Result<(), String> {
        let reply = self.request(dev, 0x02, command, sub, payload)?;
        if reply[5] == 0xFF {
            Ok(())
        } else {
            Err("Jabra device did not acknowledge the setting".to_string())
        }
    }
}

/// Reply payload: `len` counts from the destination byte to the end of the payload.
fn jabra_payload(reply: &[u8]) -> &[u8] {
    if reply.len() < 7 {
        return &[];
    }
    let length = usize::from(reply[4] & 0x3F).saturating_sub(6);
    let end = (7 + length).min(reply.len());
    &reply[7..end]
}

pub(super) fn jabra_battery(jabra: &mut Jabra, dev: &HidDevice) -> Result<BatteryReading, String> {
    let reply = jabra.get(dev, 0x12, 0x02)?;
    if reply.len() < 2 {
        return Err("Unexpected Jabra battery reply format".to_string());
    }
    Ok(BatteryReading::new(
        i32::from(reply[1].min(100)),
        reply[0] & 0x01 != 0,
    ))
}

fn jabra_sidetone_state(jabra: &mut Jabra, dev: &HidDevice) -> Result<(bool, u8), String> {
    let reply = jabra.get(dev, 0x13, 0x7C)?;
    if reply.len() < 2 {
        return Err("Unexpected Jabra sidetone reply format".to_string());
    }
    let decibels = reply[1] as i8;
    let index = JABRA_SIDETONE_DB
        .iter()
        .position(|value| *value == decibels)
        .ok_or("Invalid Jabra sidetone value")?;
    Ok((reply[0] == 0x01, index as u8))
}

pub(super) fn jabra_set_sidetone(
    jabra: &mut Jabra,
    dev: &HidDevice,
    level: u8,
) -> Result<(), String> {
    let (_, current) = jabra_sidetone_state(jabra, dev)?;
    let muted = level == 0;
    let index = if muted {
        current
    } else {
        map_sidetone_discrete(level, 6)
    };
    jabra.set(
        dev,
        0x13,
        0x7C,
        &[u8::from(muted), JABRA_SIDETONE_DB[usize::from(index)] as u8],
    )
}

pub(super) fn jabra_read_sidetone(jabra: &mut Jabra, dev: &HidDevice) -> Result<u8, String> {
    let (muted, index) = jabra_sidetone_state(jabra, dev)?;
    if muted {
        return Ok(0);
    }
    // `mapDiscreteToSidetone<6>(index)`: bucket width 128/6 = 21, midpoint +10.
    let step = 128 / JABRA_SIDETONE_DB.len();
    Ok((usize::from(index).min(JABRA_SIDETONE_DB.len() - 1) * step + step / 2) as u8)
}

pub(super) fn jabra_set_volume_limiter(
    jabra: &mut Jabra,
    dev: &HidDevice,
    enabled: bool,
) -> Result<(), String> {
    jabra.set(dev, 0x13, 0x01, &[if enabled { 0x03 } else { 0x00 }])
}

// ---------------------------------------------------------------------------
// Poly / Plantronics (BT600, BT700): report 0x07 on usage page 0xFFA2
// ---------------------------------------------------------------------------

const POLY_REPORT_ID: u8 = 0x07;

pub(super) struct Poly {
    output_size: usize,
    nudge: bool,
}

fn poly_frame(op: u8, group: u8, item: u8, value: u8, address: u8) -> [u8; 64] {
    let mut frame = [0u8; 64];
    frame[0] = POLY_REPORT_ID;
    frame[1] = 0x01;
    frame[2] = 0x01;
    frame[3] = 0x10;
    frame[4] = if op == 0x02 { 0x06 } else { 0x07 };
    frame[5] = address;
    frame[8] = op;
    frame[9] = group;
    frame[10] = item;
    if op == 0x05 {
        frame[11] = value;
    }
    frame
}

fn poly_battery(reply: &[u8]) -> Option<BatteryReading> {
    if reply.len() < 16 {
        return None;
    }
    let level = i32::from(reply[11]);
    let count = i32::from(reply[12]);
    if count < 2 {
        return None;
    }
    let minutes = i32::from(u16::from_be_bytes([reply[14], reply[15]]));
    Some(BatteryReading {
        level: (level * 100 / (count - 1)).min(100),
        status: if reply[13] != 0 {
            "BATTERY_CHARGING"
        } else {
            "BATTERY_AVAILABLE"
        },
        time_to_empty_min: Some(minutes),
    })
}

impl Poly {
    pub(super) fn new(pid: u16) -> Self {
        // The BT700's OUTPUT report 0x07 is 504 bytes and it takes no 06 01 nudge.
        let is_bt700 = pid == 0x02E6;
        Self {
            output_size: if is_bt700 { 504 } else { 64 },
            nudge: !is_bt700,
        }
    }

    fn write_frame(&self, dev: &HidDevice, frame: &[u8; 64]) -> Result<(), String> {
        if self.output_size <= 64 {
            return write_ok(dev, frame);
        }
        let mut padded = vec![0u8; self.output_size];
        padded[..64].copy_from_slice(frame);
        write_ok(dev, &padded)
    }

    fn await_reply(
        &self,
        dev: &HidDevice,
        op: u8,
        group: u8,
        item: u8,
        address: u8,
        min_len: usize,
    ) -> Result<Vec<u8>, String> {
        for _ in 0..64 {
            let reply =
                match read_some(dev, 64, 1000) {
                    Ok(reply) => reply,
                    Err(_) => return Err(
                        "Headset not connected to its USB adapter (powered off or out of range)"
                            .to_string(),
                    ),
                };
            if reply.len() <= 10 {
                continue;
            }
            if reply[0] != POLY_REPORT_ID
                || reply[1] != 0x01
                || reply[2] != 0x01
                || reply[3] != 0x10
                || reply[5] != address
                || reply[9] != group
                || reply[10] != item
            {
                continue;
            }
            if op != 0 && reply[8] != op {
                continue;
            }
            if reply.len() < min_len {
                return Err("Truncated reply for the requested Poly setting".to_string());
            }
            return Ok(reply);
        }
        Err("No reply for the requested Poly setting".to_string())
    }

    fn open_session(&self, dev: &HidDevice) -> Result<(), String> {
        if self.nudge {
            write_ok(dev, &[0x06, 0x01])?;
        }
        self.write_frame(dev, &poly_frame(0x01, 0x01, 0x02, 0, 0x00))?;
        self.await_reply(dev, 0x08, 0x01, 0x02, 0x00, 11)?;
        self.write_frame(dev, &poly_frame(0x01, 0x01, 0x02, 0, 0x20))?;
        self.await_reply(dev, 0x08, 0x01, 0x02, 0x02, 11)?;
        Ok(())
    }

    pub(super) fn apply(
        &self,
        dev: &HidDevice,
        group: u8,
        item: u8,
        value: u8,
    ) -> Result<(), String> {
        self.open_session(dev)?;
        self.write_frame(dev, &poly_frame(0x05, group, item, value, 0x20))?;
        self.await_reply(dev, 0, group, item, 0x02, 11)?;
        Ok(())
    }

    pub(super) fn battery(&self, dev: &HidDevice) -> Result<BatteryReading, String> {
        self.open_session(dev)?;
        self.write_frame(dev, &poly_frame(0x02, 0x0A, 0x1A, 0, 0x20))?;
        let reply = self.await_reply(dev, 0x03, 0x0A, 0x1A, 0x02, 16)?;
        poly_battery(&reply).ok_or_else(|| "Unexpected Poly battery reply format".to_string())
    }
}

// ---------------------------------------------------------------------------
// EPOS H3PRO Hybrid: 107-byte little-endian frames with CRC-8
// ---------------------------------------------------------------------------

const EPOS_REPORT_SIZE: usize = 107;
const EPOS_TARGET_DEVICE: u16 = 0x0001;
const EPOS_TARGET_HEADSET: u16 = 0x0005;

fn epos_crc8(data: &[u8]) -> u8 {
    let mut crc = 0xFFu8;
    for byte in data {
        crc ^= *byte;
        for _ in 0..8 {
            crc = if crc & 0x80 != 0 {
                (crc << 1) ^ 0x07
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn epos_request(
    target: u16,
    group: u16,
    command: u16,
    value: Option<u16>,
) -> [u8; EPOS_REPORT_SIZE] {
    let mut payload = Vec::with_capacity(6);
    payload.extend_from_slice(&group.to_le_bytes());
    payload.extend_from_slice(&command.to_le_bytes());
    if let Some(value) = value {
        payload.extend_from_slice(&value.to_le_bytes());
    }

    let mut report = [0u8; EPOS_REPORT_SIZE];
    report[0] = 0x01;
    report[1] = 0xEB;
    report[2] = 0xFE;
    report[3..5].copy_from_slice(&1u16.to_le_bytes());
    report[5..7].copy_from_slice(&0x0004u16.to_le_bytes());
    report[7..9].copy_from_slice(&target.to_le_bytes());
    report[9..11].copy_from_slice(&(payload.len() as u16).to_le_bytes());
    report[11] = epos_crc8(&payload);
    report[13..13 + payload.len()].copy_from_slice(&payload);
    report
}

struct EposFrame {
    target: u16,
    group: u16,
    command: u16,
    values: Vec<u16>,
}

fn epos_parse(report: &[u8]) -> Option<EposFrame> {
    if report.len() < 13 || report[0] != 0x01 || report[1] != 0xEB || report[2] != 0xFE {
        return None;
    }
    let word = |offset: usize| u16::from(report[offset]) | (u16::from(report[offset + 1]) << 8);
    let length = usize::from(word(9));
    if length < 4 || length % 2 != 0 || 13 + length > report.len() {
        return None;
    }
    if word(11) != u16::from(epos_crc8(&report[13..13 + length])) {
        return None;
    }
    let mut values = Vec::new();
    let mut offset = 17;
    while offset + 1 < 13 + length {
        values.push(word(offset));
        offset += 2;
    }
    Some(EposFrame {
        target: word(7),
        group: word(13),
        command: word(15),
        values,
    })
}

fn epos_send(
    dev: &HidDevice,
    target: u16,
    group: u16,
    command: u16,
    value: Option<u16>,
) -> Result<Vec<u16>, String> {
    write_ok(dev, &epos_request(target, group, command, value))?;
    let deadline = Instant::now() + Duration::from_millis(2000);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("No reply from the H3PRO".to_string());
        }
        let report = match read_some(dev, EPOS_REPORT_SIZE, remaining.as_millis().max(1) as i32) {
            Ok(report) => report,
            Err(_) => return Err("No reply from the H3PRO".to_string()),
        };
        let frame = match epos_parse(&report) {
            Some(frame) => frame,
            None => continue,
        };
        if frame.group != group || frame.command != command {
            continue;
        }
        if target == EPOS_TARGET_HEADSET && frame.target == EPOS_TARGET_DEVICE {
            return Err("Headset is switched off or out of range".to_string());
        }
        if frame.target == target.wrapping_sub(1) {
            return Ok(frame.values);
        }
    }
}

fn epos_target(pid: u16) -> u16 {
    if pid == 0x0101 {
        EPOS_TARGET_DEVICE
    } else {
        EPOS_TARGET_HEADSET
    }
}

fn epos_check_connected(dev: &HidDevice, pid: u16) -> Result<(), String> {
    if pid == 0x0101 {
        return Ok(());
    }
    let values = epos_send(dev, EPOS_TARGET_DEVICE, 0x01, 0x09, None)?;
    if values.len() != 1 {
        return Err("Unexpected EPOS connection reply".to_string());
    }
    if values[0] == 0 {
        return Err("Headset is switched off or out of range".to_string());
    }
    Ok(())
}

pub(super) fn epos_battery(dev: &HidDevice, pid: u16) -> Result<BatteryReading, String> {
    epos_check_connected(dev, pid)?;
    let values = epos_send(dev, epos_target(pid), 0x12, 0x03, None)?;
    if values.len() != 1 || values[0] > 100 {
        return Err("Unexpected EPOS battery reply".to_string());
    }
    Ok(BatteryReading::new(i32::from(values[0]), false))
}

pub(super) fn epos_set_sidetone(dev: &HidDevice, pid: u16, level: u8) -> Result<(), String> {
    epos_check_connected(dev, pid)?;
    let device_level = (u32::from(level.min(128)) * 255 + 64) / 128;
    let values = epos_send(dev, epos_target(pid), 0x0A, 0x0B, Some(device_level as u16))?;
    if values.len() != 1 || values[0] != 0 {
        return Err("EPOS rejected the sidetone command".to_string());
    }
    Ok(())
}

pub(super) fn epos_set_noise_filter(dev: &HidDevice, pid: u16, level: u8) -> Result<(), String> {
    if level > 1 {
        return Err("Noise filter level must be 0 (off) or 1 (on)".to_string());
    }
    epos_check_connected(dev, pid)?;
    let values = epos_send(dev, epos_target(pid), 0x0A, 0x11, Some(u16::from(level)))?;
    if values.len() != 1 || values[0] != 0 {
        return Err("EPOS rejected the noise filter command".to_string());
    }
    Ok(())
}

pub(super) fn epos_controls(dev: &HidDevice, pid: u16) -> Option<HeadsetControls> {
    epos_check_connected(dev, pid).ok()?;
    let mut readable_caps = Vec::new();
    let sidetone = epos_send(dev, epos_target(pid), 0x0A, 0x0C, None)
        .ok()
        .and_then(|vals| vals.first().copied())
        .filter(|val| *val <= 255)
        .map(|val| map_range(i64::from(val), 0, 255, 0, 128) as u8);
    if sidetone.is_some() {
        readable_caps.push("CAP_SIDETONE".to_string());
    }
    let noise_filter = epos_send(dev, epos_target(pid), 0x0A, 0x12, None)
        .ok()
        .and_then(|vals| vals.first().copied())
        .filter(|val| *val <= 1)
        .map(|val| val as u8);
    if noise_filter.is_some() {
        readable_caps.push("CAP_NOISE_FILTER".to_string());
    }
    (!readable_caps.is_empty()).then_some(HeadsetControls {
        readable_caps,
        sidetone,
        noise_filter,
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_jabra_frames_and_maps_sidetone() {
        assert_eq!(Jabra::new_for(0x2548).address, 0x08);
        assert_eq!(Jabra::new_for(0x2e57).address, 0x04);
        let frame = jabra_frame(0x04, 0x01, 0x12, 0x02, 7, &[]);
        assert_eq!(&frame[..7], &[0x05, 0x04, 0x00, 0x07, 0x46, 0x12, 0x02]);
        let with_payload = jabra_frame(0x04, 0x02, 0x13, 0x7c, 0, &[0x01, 0xf7]);
        assert_eq!(with_payload[4] & 0x3f, 0x08);
        assert_eq!(&with_payload[7..9], &[0x01, 0xf7]);
        assert_eq!(map_sidetone_discrete(0, 6), 0);
        assert_eq!(map_sidetone_discrete(1, 6), 0);
        assert_eq!(map_sidetone_discrete(21, 6), 1);
        assert_eq!(map_sidetone_discrete(128, 6), 5);
    }

    #[test]
    fn parses_poly_battery_reply() {
        let mut reply = [0u8; 64];
        reply[..4].copy_from_slice(&[0x07, 0x01, 0x01, 0x10]);
        reply[5] = 0x02;
        reply[8] = 0x03;
        reply[9] = 0x0a;
        reply[10] = 0x1a;
        reply[11] = 7; // level
        reply[12] = 11; // levels incl. 0
        reply[13] = 1; // charging
        reply[14] = 0x02;
        reply[15] = 0xEE; // 750 minutes
        let battery = poly_battery(&reply).expect("battery");
        assert_eq!(
            (battery.level, battery.status, battery.time_to_empty_min),
            (70, "BATTERY_CHARGING", Some(750))
        );
        reply[12] = 1;
        assert!(poly_battery(&reply).is_none());
    }

    #[test]
    fn builds_and_parses_epos_frames() {
        let request = epos_request(EPOS_TARGET_HEADSET, 0x12, 0x03, None);
        assert_eq!(&request[..3], &[0x01, 0xeb, 0xfe]);
        assert_eq!(request[3..5], 1u16.to_le_bytes());
        assert_eq!(request[5..7], 0x0004u16.to_le_bytes());
        assert_eq!(request[7..9], EPOS_TARGET_HEADSET.to_le_bytes());
        assert_eq!(request[9..11], 4u16.to_le_bytes());
        assert_eq!(request[11], epos_crc8(&request[13..17]));

        let mut reply = request;
        reply[5..7].copy_from_slice(&0x0004u16.to_le_bytes());
        reply[7..9].copy_from_slice(&EPOS_TARGET_HEADSET.wrapping_sub(1).to_le_bytes());
        reply[9..11].copy_from_slice(&(6u16.to_le_bytes()));
        let payload = [0x12u8, 0x00, 0x03, 0x00, 0x64, 0x00];
        reply[13..19].copy_from_slice(&payload);
        reply[11] = epos_crc8(&payload);
        let frame = epos_parse(&reply).expect("valid frame");
        assert_eq!(
            (frame.group, frame.command, frame.values),
            (0x12, 0x03, vec![100])
        );
        reply[11] ^= 0xff;
        assert!(epos_parse(&reply).is_none());
    }
}
