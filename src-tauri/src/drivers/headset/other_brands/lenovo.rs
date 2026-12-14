//! Lenovo Wireless VoIP Headset (0x17ef:0xa07d) protocol port.
//!
//! Adapted from HeadsetControl's `lib/devices/lenovo_wireless_voip.hpp`
//! (GPL-3.0, compatible with GearPulse's AGPL-3.0-or-later license).

use std::collections::BTreeMap;

use hidapi::HidDevice;

use super::{map_range, read_some, BatteryReading};

pub(super) const LENOVO_MSG_SIZE: usize = 61;
const LENOVO_CMD_ID: u8 = 0x24;
const LENOVO_RSP_ID: u8 = 0x27;

pub(super) const LENOVO_CMD_STATUS: u8 = 0x01;
pub(super) const LENOVO_CMD_EQ_MODE: u8 = 0x02;
pub(super) const LENOVO_CMD_MIC_MUTE: u8 = 0x04;
pub(super) const LENOVO_CMD_VOICE_PROMPTS: u8 = 0x05;
pub(super) const LENOVO_CMD_VOLUME_LIMIT: u8 = 0x07;
pub(super) const LENOVO_CMD_INACTIVE_TIME: u8 = 0x08;
pub(super) const LENOVO_CMD_SIDETONE: u8 = 0x0E;
pub(super) const LENOVO_CMD_MIC_LIGHT: u8 = 0x15;

pub(super) fn lenovo_build_report(cmd: u8, payload: &[u8]) -> [u8; LENOVO_MSG_SIZE] {
    let mut report = [0u8; LENOVO_MSG_SIZE];
    report[0] = LENOVO_CMD_ID;
    report[1] = cmd;
    let len = payload.len().min(LENOVO_MSG_SIZE - 2);
    report[2..2 + len].copy_from_slice(&payload[..len]);
    report
}

pub(super) fn lenovo_inactive_code(minutes: u8) -> u8 {
    match minutes {
        0 => 0x00,
        1..=60 => 0x01,
        61..=120 => 0x02,
        121..=240 => 0x03,
        _ => 0x04,
    }
}

pub(super) fn lenovo_presets() -> BTreeMap<String, Vec<f64>> {
    let mut presets = BTreeMap::new();
    presets.insert("Music".to_string(), Vec::new());
    presets.insert("Movie".to_string(), Vec::new());
    presets.insert("Game".to_string(), Vec::new());
    presets.insert("Voice".to_string(), Vec::new());
    presets
}

/// Maps UI button order (alphabetical `BTreeMap` key order: Game, Movie, Music,
/// Voice) to the wire preset byte expected by the Lenovo dongle.
pub(super) fn lenovo_preset_wire_index(ui_index: u8) -> Result<u8, String> {
    let Some(name) = lenovo_presets().into_keys().nth(usize::from(ui_index)) else {
        return Err("Lenovo Wireless VoIP only supports presets 0-3".to_string());
    };
    match name.as_str() {
        "Music" => Ok(0),
        "Movie" => Ok(1),
        "Game" => Ok(2),
        "Voice" => Ok(3),
        _ => Err("Lenovo Wireless VoIP only supports presets 0-3".to_string()),
    }
}

pub(super) fn lenovo_mic_mute_led_byte(brightness: u8) -> Result<u8, String> {
    if brightness > 1 {
        return Err("Lenovo Wireless VoIP microphone mute LED brightness must be 0 or 1".to_string());
    }
    // Upstream: brightness > 0 ? 0x00 : 0x01
    Ok(if brightness > 0 { 0x00 } else { 0x01 })
}

fn lenovo_exchange(dev: &HidDevice, cmd: u8, payload: &[u8]) -> Result<Vec<u8>, String> {
    let report = lenovo_build_report(cmd, payload);
    dev.send_feature_report(&report)
        .map_err(|e| format!("HID feature report failed: {e}"))?;

    let reply = read_some(dev, LENOVO_MSG_SIZE, 5000)?;
    if reply.len() != LENOVO_MSG_SIZE {
        return Err("Lenovo Wireless VoIP: incomplete input report".to_string());
    }
    if reply[0] != LENOVO_RSP_ID {
        return Err("Lenovo Wireless VoIP: wrong response report ID".to_string());
    }
    if reply[1] != cmd {
        return Err("Lenovo Wireless VoIP: wrong command response".to_string());
    }
    if reply[2] != 0 {
        return Err("Headset not connected to wireless receiver".to_string());
    }
    Ok(reply)
}

pub(super) fn lenovo_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let reply = lenovo_exchange(dev, LENOVO_CMD_STATUS, &[])?;
    Ok(BatteryReading::new(i32::from(reply[7].min(100)), false))
}

pub(super) fn lenovo_set_sidetone(dev: &HidDevice, level: u8) -> Result<(), String> {
    let mapped = map_range(i64::from(level), 0, 128, 0, 5) as u8;
    lenovo_exchange(dev, LENOVO_CMD_SIDETONE, &[0x01, mapped]).map(|_| ())
}

pub(super) fn lenovo_set_inactive_time(dev: &HidDevice, minutes: u8) -> Result<(), String> {
    let code = lenovo_inactive_code(minutes);
    lenovo_exchange(dev, LENOVO_CMD_INACTIVE_TIME, &[0x01, code]).map(|_| ())
}

pub(super) fn lenovo_set_voice_prompts(dev: &HidDevice, enabled: bool) -> Result<(), String> {
    lenovo_exchange(dev, LENOVO_CMD_VOICE_PROMPTS, &[0x01, u8::from(enabled)]).map(|_| ())
}

pub(super) fn lenovo_set_rotate_to_mute(dev: &HidDevice, enabled: bool) -> Result<(), String> {
    lenovo_exchange(dev, LENOVO_CMD_MIC_MUTE, &[0x01, u8::from(enabled)]).map(|_| ())
}

pub(super) fn lenovo_set_eq_preset(dev: &HidDevice, preset: u8) -> Result<(), String> {
    let wire = lenovo_preset_wire_index(preset)?;
    lenovo_exchange(dev, LENOVO_CMD_EQ_MODE, &[0x01, wire]).map(|_| ())
}

pub(super) fn lenovo_set_mic_mute_led(dev: &HidDevice, brightness: u8) -> Result<(), String> {
    let byte = lenovo_mic_mute_led_byte(brightness)?;
    lenovo_exchange(dev, LENOVO_CMD_MIC_LIGHT, &[0x01, byte]).map(|_| ())
}

pub(super) fn lenovo_set_volume_limiter(dev: &HidDevice, enabled: bool) -> Result<(), String> {
    let byte = if enabled { 0x02 } else { 0x00 };
    lenovo_exchange(dev, LENOVO_CMD_VOLUME_LIMIT, &[0x01, byte]).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenovo_commands_match_upstream_payloads() {
        let batt = lenovo_build_report(LENOVO_CMD_STATUS, &[]);
        assert_eq!(batt.len(), 61);
        assert_eq!(&batt[..4], &[0x24, 0x01, 0x00, 0x00]);

        let sidetone = lenovo_build_report(LENOVO_CMD_SIDETONE, &[0x01, 5]);
        assert_eq!(&sidetone[..4], &[0x24, 0x0e, 0x01, 0x05]);

        let rtm = lenovo_build_report(LENOVO_CMD_MIC_MUTE, &[0x01, 0x01]);
        assert_eq!(&rtm[..4], &[0x24, 0x04, 0x01, 0x01]);

        let vp = lenovo_build_report(LENOVO_CMD_VOICE_PROMPTS, &[0x01, 0x01]);
        assert_eq!(&vp[..4], &[0x24, 0x05, 0x01, 0x01]);

        assert_eq!(lenovo_inactive_code(0), 0x00);
        assert_eq!(lenovo_inactive_code(60), 0x01);
        assert_eq!(lenovo_inactive_code(120), 0x02);
        assert_eq!(lenovo_inactive_code(240), 0x03);
        assert_eq!(lenovo_inactive_code(255), 0x04);

        assert_eq!(lenovo_mic_mute_led_byte(1).unwrap(), 0x00);
        assert_eq!(lenovo_mic_mute_led_byte(0).unwrap(), 0x01);
        assert!(lenovo_mic_mute_led_byte(2).is_err());

        // Alphabetical order: Game(0)->2, Movie(1)->1, Music(2)->0, Voice(3)->3.
        assert_eq!(lenovo_preset_wire_index(0).unwrap(), 2);
        assert_eq!(lenovo_preset_wire_index(1).unwrap(), 1);
        assert_eq!(lenovo_preset_wire_index(2).unwrap(), 0);
        assert_eq!(lenovo_preset_wire_index(3).unwrap(), 3);
        assert!(lenovo_preset_wire_index(4).is_err());
    }
}
