//! MCHOSE, FIFINE, Moondrop and ROCCAT protocol ports.

use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::models::{HeadsetControls, LightColor};

use super::{read_some, sleep_ms, write_ok, BatteryReading};

// ---------------------------------------------------------------------------
// MCHOSE X9 / V9 Pro: 64-byte report 0x55 on usage page 0xFF90
// ---------------------------------------------------------------------------

fn mchose_battery_level(reply: &[u8]) -> Option<u8> {
    if reply.len() >= 4 && reply[0] == 0x55 && reply[1] == 0x65 && reply[3] == 0x02 {
        return Some(reply[2]);
    }
    None
}

pub(super) fn mchose_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let mut request = [0u8; 64];
    request[0] = 0x55;
    request[1] = 0x65;
    request[2] = 0x01;
    write_ok(dev, &request)?;

    let deadline = Instant::now() + Duration::from_millis(1000);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("No battery reply from the MCHOSE dongle".to_string());
        }
        let reply = match read_some(dev, 64, remaining.as_millis().max(1) as i32) {
            Ok(reply) => reply,
            Err(_) => return Err("No battery reply from the MCHOSE dongle".to_string()),
        };
        if let Some(level) = mchose_battery_level(&reply) {
            return Ok(BatteryReading::new(i32::from(level), false));
        }
    }
}

// ---------------------------------------------------------------------------
// FIFINE HT6: 64-byte report 0x55, state query 55 65 01 00
// ---------------------------------------------------------------------------

pub(super) fn fifine_command(dev: &HidDevice, bytes: &[u8]) -> Result<(), String> {
    let mut report = [0u8; 64];
    let bytes = &bytes[..bytes.len().min(64)];
    report[..bytes.len()].copy_from_slice(bytes);
    write_ok(dev, &report)
}

/// Decode a state reply: (command byte, battery percent, battery/status byte).
fn fifine_state(reply: &[u8]) -> Option<(u8, u8, u8)> {
    if reply.len() >= 4
        && reply[0] == 0x55
        && (reply[1] == 0x65 || reply[1] == 0x0A || reply[3] == 0x1A)
    {
        return Some((reply[1], reply[2], reply[3]));
    }
    None
}

pub(super) fn fifine_read_state(dev: &HidDevice) -> Result<(u8, u8, u8), String> {
    fifine_command(dev, &[0x55, 0x65, 0x01, 0x00])?;
    let deadline = Instant::now() + Duration::from_millis(1000);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("No state reply from the FIFINE HT6 dongle".to_string());
        }
        let reply = match read_some(dev, 64, remaining.as_millis().max(1) as i32) {
            Ok(reply) => reply,
            Err(_) => return Err("No state reply from the FIFINE HT6 dongle".to_string()),
        };
        if let Some(state) = fifine_state(&reply) {
            return Ok(state);
        }
    }
}

fn fifine_led_state(dev: &HidDevice) -> Result<(u8, [u8; 3]), String> {
    fifine_command(dev, &[0x55, 0x06, 0x00])?;
    let deadline = Instant::now() + Duration::from_millis(1000);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err("No LED reply from the FIFINE HT6 dongle".to_string());
        }
        let reply = match read_some(dev, 64, remaining.as_millis().max(1) as i32) {
            Ok(reply) => reply,
            Err(_) => return Err("No LED reply from the FIFINE HT6 dongle".to_string()),
        };
        if reply.len() >= 6 && reply[0] == 0x55 && reply[1] == 0x06 {
            return Ok((reply[2], [reply[3], reply[4], reply[5]]));
        }
    }
}

fn fifine_write_led(dev: &HidDevice, color: [u8; 3], mode: u8, count: u8) -> Result<(), String> {
    fifine_command(dev, &[0x55, 0x0C, 0x01])?;
    sleep_ms(10);
    fifine_command(dev, &[0x55, 0x02, 0x00])?;
    sleep_ms(10);
    fifine_command(dev, &[0x55, 0x03, mode, count, 0x00, 0x0A, 0x00])?;
    sleep_ms(10);

    for base in (0..count).step_by(4) {
        let mut report = [0u8; 64];
        report[0] = 0x55;
        report[1] = 0x04;
        report[2] = base;
        report[3] = (u16::from(base) >> 8) as u8;
        for index in 0..4usize {
            let entry = usize::from(base) + index;
            if entry < usize::from(count) {
                let scale = 1.0 - entry as f64 / 128.0;
                report[4 + index * 3] = (f64::from(color[0]) * scale) as u8;
                report[4 + index * 3 + 1] = (f64::from(color[1]) * scale) as u8;
                report[4 + index * 3 + 2] = (f64::from(color[2]) * scale) as u8;
            }
        }
        write_ok(dev, &report)?;
        sleep_ms(10);
    }

    fifine_command(dev, &[0x55, 0x05, 0x00])?;
    sleep_ms(10);
    fifine_command(dev, &[0x55, 0x01, 0x00])
}

pub(super) fn fifine_set_lights(dev: &HidDevice, on: bool) -> Result<(), String> {
    if !on {
        return fifine_command(dev, &[0x55, 0x0C, 0x00]);
    }
    if let Ok((mode, color)) = fifine_led_state(dev) {
        if mode != 0x04 {
            return fifine_command(dev, &[0x55, 0x0C, 0x01]);
        }
        let color = if color == [0, 0, 0] {
            [0xFF, 0xFF, 0xFF]
        } else {
            color
        };
        return fifine_write_led(dev, color, 0x00, 0x08);
    }
    fifine_write_led(dev, [0xFF, 0xFF, 0xFF], 0x00, 0x08)
}

fn fifine_led_count(mode: u8) -> u8 {
    match mode {
        0x01 => 0x7E,
        0x02 | 0x03 => 0x80,
        _ => 0x08,
    }
}

pub(super) fn fifine_set_light_color(dev: &HidDevice, color: LightColor) -> Result<(), String> {
    let mode = match fifine_led_state(dev) {
        Ok((mode @ (0x02 | 0x03), _)) => mode,
        _ => 0x00,
    };
    fifine_write_led(dev, [color.r, color.g, color.b], mode, fifine_led_count(mode))
}

pub(super) fn fifine_controls(dev: &HidDevice) -> Option<HeadsetControls> {
    let (mode, rgb) = fifine_led_state(dev).ok()?;
    Some(HeadsetControls {
        readable_caps: vec!["CAP_LIGHTS".to_string(), "CAP_LIGHT_COLOR".to_string()],
        lights: Some(mode != 0x04),
        light_color: Some(LightColor {
            r: rgb[0],
            g: rgb[1],
            b: rgb[2],
        }),
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// Moondrop GM01 Pro: 64-byte messages, report 0x4B
// ---------------------------------------------------------------------------

const MOONDROP_REPORT_ID: u8 = 0x4B;
const MOONDROP_GAP_MS: u64 = 50;

pub(super) struct Moondrop {
    last_send: Option<Instant>,
}

pub(super) fn moondrop_battery_level(reply: &[u8]) -> Option<u8> {
    let level = *reply.get(9)?;
    if reply.len() == 64
        && reply[0] == MOONDROP_REPORT_ID
        && reply[1] == 0x80
        && reply[2] == 0x27
        && reply[3] == 6
    {
        return Some(level);
    }
    None
}

impl Moondrop {
    pub(super) fn new() -> Self {
        Self { last_send: None }
    }

    fn pace(&mut self) {
        if let Some(last) = self.last_send {
            let elapsed = last.elapsed();
            if elapsed < Duration::from_millis(MOONDROP_GAP_MS) {
                sleep_ms(MOONDROP_GAP_MS - elapsed.as_millis() as u64);
            }
        }
    }

    fn send(
        &mut self,
        dev: &HidDevice,
        command: u8,
        message_type: u8,
        data: &[u8],
    ) -> Result<(), String> {
        self.pace();
        let data = &data[..data.len().min(60)];
        let mut request = [0u8; 64];
        request[0] = MOONDROP_REPORT_ID;
        request[1] = message_type;
        request[2] = command;
        request[3] = data.len() as u8;
        request[4..4 + data.len()].copy_from_slice(data);
        write_ok(dev, &request)?;
        self.last_send = Some(Instant::now());
        Ok(())
    }

    fn receive(
        &mut self,
        dev: &HidDevice,
        command: u8,
        expected: usize,
    ) -> Result<Vec<u8>, String> {
        let deadline = Instant::now() + Duration::from_millis(1000);
        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            if remaining.is_zero() {
                return Err(format!(
                    "Device did not respond with command 0x{command:02X} in time"
                ));
            }
            let reply = match read_some(dev, 64, remaining.as_millis().max(1) as i32) {
                Ok(reply) => reply,
                Err(_) => {
                    return Err(format!(
                        "Device did not respond with command 0x{command:02X} in time"
                    ))
                }
            };
            if reply.len() == 64
                && reply[0] == MOONDROP_REPORT_ID
                && reply[1] == 0x80
                && reply[2] == command
            {
                if usize::from(reply[3]) != expected {
                    return Err(format!(
                        "Command 0x{command:02X} returned unexpected data size"
                    ));
                }
                return Ok(reply);
            }
        }
    }

    pub(super) fn get(
        &mut self,
        dev: &HidDevice,
        command: u8,
        expected: usize,
    ) -> Result<Vec<u8>, String> {
        self.send(dev, command, 0x80, &[])?;
        self.receive(dev, command, expected)
    }

    pub(super) fn set(
        &mut self,
        dev: &HidDevice,
        command: u8,
        data: &[u8],
        expected: usize,
    ) -> Result<(), String> {
        self.send(dev, command, 0x01, data)?;
        let reply = self.get(dev, command, expected)?;
        if &reply[4..4 + data.len()] != data {
            return Err(format!("Command 0x{command:02X} write failed"));
        }
        Ok(())
    }

    pub(super) fn verify_link(&mut self, dev: &HidDevice) -> Result<(), String> {
        let reply = self.get(dev, 0x31, 1)?;
        if reply[4] == 0 {
            return Err("Headset is not connected to the dongle".to_string());
        }
        Ok(())
    }
}

pub(super) fn moondrop_controls(dev: &HidDevice) -> Option<HeadsetControls> {
    let mut moondrop = Moondrop::new();
    moondrop.verify_link(dev).ok()?;
    let mut readable_caps = Vec::new();
    let lights = moondrop.get(dev, 0x28, 1).ok().map(|r| r[4] != 0);
    if lights.is_some() {
        readable_caps.push("CAP_LIGHTS".to_string());
    }
    let voice_prompts = moondrop.get(dev, 0x2B, 3).ok().map(|r| r[4] != 0);
    if voice_prompts.is_some() {
        readable_caps.push("CAP_VOICE_PROMPTS".to_string());
    }
    (!readable_caps.is_empty()).then_some(HeadsetControls {
        readable_caps,
        lights,
        voice_prompts,
        ..Default::default()
    })
}

// ---------------------------------------------------------------------------
// ROCCAT Elo 7.1 Air / USB: LED and inactivity commands with pacing
// ---------------------------------------------------------------------------

fn roccat_send(
    dev: &HidDevice,
    packet: &[u8],
    size: usize,
    delay_ms: u64,
    expect_reply: bool,
) -> Result<(), String> {
    let mut report = vec![0u8; size];
    let packet = &packet[..packet.len().min(size)];
    report[..packet.len()].copy_from_slice(packet);
    write_ok(dev, &report)?;
    if expect_reply {
        let mut reply = vec![0u8; size];
        let _ = dev.read_timeout(&mut reply, 1000);
    }
    sleep_ms(delay_ms);
    Ok(())
}

pub(super) fn roccat_air_lights(dev: &HidDevice, on: bool) -> Result<(), String> {
    let level = if on { 0xFF } else { 0x00 };
    roccat_send(dev, &[0xFF, 0x02], 64, 75, false)?;
    roccat_send(dev, &[0xFF, 0x03, 0x00, 0x01, 0x00, 0x01], 64, 75, false)?;
    roccat_send(
        dev,
        &[0xFF, 0x04, 0x00, 0x00, level, level, level],
        64,
        75,
        false,
    )?;
    roccat_send(dev, &[0xFF, 0x01], 64, 75, false)
}

pub(super) fn roccat_usb_lights(dev: &HidDevice, on: bool) -> Result<(), String> {
    roccat_send(dev, &[0xFF, 0x02], 16, 40, false)?;
    roccat_send(dev, &[0xFF, 0x03, 0x00, 0x01], 16, 40, false)?;
    if on {
        roccat_send(dev, &[0xFF, 0x04, 0x00, 0x00, 0xF4], 16, 40, false)?;
    } else {
        roccat_send(dev, &[0xFF, 0x04], 16, 40, false)?;
    }
    roccat_send(dev, &[0xFF, 0x01], 16, 40, false)
}

pub(super) fn roccat_air_inactive(dev: &HidDevice, minutes: u8) -> Result<(), String> {
    if minutes > 60 {
        return Err("ROCCAT Elo 7.1 Air only supports up to 60 minutes".to_string());
    }
    let seconds = u16::from(minutes) * 60;
    let packet = [
        0xA1,
        0x04,
        0x06,
        0x54,
        (seconds >> 8) as u8,
        (seconds & 0xFF) as u8,
    ];
    roccat_send(dev, &packet, 64, 75, true)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_mchose_and_fifine_reports() {
        assert_eq!(mchose_battery_level(&[0x55, 0x65, 0x32, 0x02]), Some(50));
        assert_eq!(mchose_battery_level(&[0x55, 0x65, 0x32, 0x03]), None);
        assert_eq!(
            fifine_state(&[0x55, 0x65, 0x47, 0x03]),
            Some((0x65, 0x47, 0x03))
        );
        assert_eq!(fifine_state(&[0x55, 0x0a, 0, 0]), Some((0x0A, 0x00, 0x00)));
        assert_eq!(fifine_state(&[0x55, 0x06, 0x02, 0x00]), None);
    }

    #[test]
    fn decodes_moondrop_battery_reply() {
        let mut reply = [0u8; 64];
        reply[0] = MOONDROP_REPORT_ID;
        reply[1] = 0x80;
        reply[2] = 0x27;
        reply[3] = 6;
        reply[9] = 88;
        assert_eq!(moondrop_battery_level(&reply), Some(88));
        reply[3] = 5;
        assert_eq!(moondrop_battery_level(&reply), None);
    }
}
