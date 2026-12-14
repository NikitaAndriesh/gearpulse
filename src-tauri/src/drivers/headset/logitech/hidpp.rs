//! HID++ reports, the G930 feature-report family and the ASTRO A50 vendors.

use std::time::Duration;

use hidapi::HidDevice;

use crate::drivers::hid_exchange;
use crate::models::{HeadsetControls, ParametricEqBand};

use super::{
    map, spline_battery_level, BatteryReading, BATTERY_AVAILABLE, BATTERY_CHARGING,
    BATTERY_UNAVAILABLE, DEVICE_TIMEOUT_MS, OFFLINE,
};

const HIDPP_LONG_MESSAGE: u8 = 0x11;
const HIDPP_DEVICE_RECEIVER: u8 = 0xff;

// ASTRO A50 Gen 5 vendor report (logitech_astro_a50.hpp).
const A50_REPORT_ID: u8 = 0x02;
const A50_MARKER: u8 = 0x0c;
const A50_HEADER_LEN: usize = 3;
pub(super) const A50_CMD_BATTERY: u8 = 0x06;
pub(super) const A50_CMD_VOLUME: u8 = 0x08;
pub(super) const A50_CMD_SIDETONE: u8 = 0x09;
pub(super) const A50_CMD_CHATMIX: u8 = 0x0a;
pub(super) const A50_CMD_EQ: u8 = 0x0d;
pub(super) const A50_CMD_BRIGHTNESS: u8 = 0x0f;
pub(super) const A50_CMD_NOISE_GATE: u8 = 0x14;
pub(super) const A50_HANDLE_CHATMIX: u8 = 0x0c;
pub(super) const A50_HANDLE_VOLUME_GET: u8 = 0x0c;
pub(super) const A50_HANDLE_VOLUME_SET: u8 = 0x1b;
pub(super) const A50_HANDLE_SIDETONE: u8 = 0x1c;
pub(super) const A50_HANDLE_BRIGHTNESS: u8 = 0x1c;
pub(super) const A50_HANDLE_EQ: u8 = 0x2c;
pub(super) const A50_HANDLE_NOISE_GATE: u8 = 0x2d;
pub(super) const A50_HANDLE_BATTERY: u8 = 0x0c;
const A50_VOLUME_LEVELS: usize = 22;
const A50_VOLUME_GET_LEN: u8 = (A50_HEADER_LEN as u8) + 3;
const A50_NOISE_LEVELS: [u8; 3] = [0x00, 0x01, 0x04];
const A50_EQ_BANDS: usize = 10;
const A50_EQ_GAIN_CENTER: f64 = 120.0;
const A50_EQ_GAIN_UNITS_PER_DB: f64 = 20.0;
const A50_EQ_Q_SCALE: f64 = 32.0;

// ASTRO A50 Gen 4 vendor report (logitech_astro_a50_gen4.hpp).
const A50G4_REPORT_ID: u8 = 0x02;
const A50G4_PAYLOAD_OFFSET: usize = 3;
const A50G4_STATUS_ACCEPTED: u8 = 0x00;
const A50G4_STATUS_ERROR: u8 = 0x01;
const A50G4_STATUS_OK: u8 = 0x02;
const A50G4_CMD_HEADSET_STATUS: u8 = 0x54;
const A50G4_CMD_SET_SLIDER: u8 = 0x62;
const A50G4_CMD_SET_EQ_GAIN: u8 = 0x63;
const A50G4_CMD_SET_NOISE_GATE: u8 = 0x64;
const A50G4_CMD_SET_EQ_PRESET: u8 = 0x67;
const A50G4_CMD_GET_SLIDER: u8 = 0x68;
const A50G4_CMD_GET_EQ_PRESET: u8 = 0x6c;
const A50G4_CMD_SET_EQ_BAND: u8 = 0x6f;
const A50G4_CMD_GET_BALANCE: u8 = 0x72;
const A50G4_CMD_GET_BATTERY: u8 = 0x7c;
const A50G4_SLIDER_MIC: u8 = 0x04;
const A50G4_SLIDER_SIDETONE: u8 = 0x05;
const A50G4_SLIDER_MAX: u8 = 100;
const A50G4_STATUS_LINKED: u8 = 0x02;
const A50G4_NOISE_LEVELS: [u8; 3] = [0x00, 0x01, 0x03];
pub(super) const A50G4_EQ_PRESETS: u8 = 3;
const A50G4_EQ_BANDS: usize = 5;
const A50G4_EQ_GAIN_OFFSET: i64 = 12;
const A50G4_EQ_BW_SCALE: f64 = 4096.0;
const A50G4_EQ_BW_MIN: u16 = 409;
const A50G4_EQ_BW_MAX: u16 = 12288;

// HID++ ---------------------------------------------------------------------

fn hidpp_command(command: &[u8]) -> [u8; 20] {
    let mut request = [0u8; 20];
    request[0] = HIDPP_LONG_MESSAGE;
    request[1] = HIDPP_DEVICE_RECEIVER;
    let length = command.len().min(18);
    request[2..2 + length].copy_from_slice(&command[..length]);
    request
}

pub(super) fn hidpp_exchange(
    dev: &HidDevice,
    command: &[u8],
    rx_len: usize,
) -> Result<Vec<u8>, String> {
    let response = hid_exchange(dev, &hidpp_command(command), rx_len, DEVICE_TIMEOUT_MS)?;
    if response.len() > 2 && response[2] == 0xff {
        return Err(OFFLINE.to_string());
    }
    Ok(response)
}

pub(super) fn hidpp_write(dev: &HidDevice, command: &[u8]) -> Result<(), String> {
    dev.write(&hidpp_command(command))
        .map(|_| ())
        .map_err(|error| format!("HID write failed: {error}"))
}

pub(super) fn hidpp_battery(
    dev: &HidDevice,
    command: &[u8],
    percentages: &[i32],
    voltages: &[i32],
) -> Result<BatteryReading, String> {
    let response = hidpp_exchange(dev, command, 7)?;
    let state = response.get(6).copied().unwrap_or(0);
    let voltage = (u16::from(response.get(4).copied().unwrap_or(0)) << 8)
        | u16::from(response.get(5).copied().unwrap_or(0));
    let status = if state == 0x03 {
        BATTERY_CHARGING
    } else {
        BATTERY_AVAILABLE
    };
    let minimum_voltage = voltages.last().copied().unwrap_or(0);
    if i32::from(voltage) < minimum_voltage {
        return Ok(BatteryReading {
            status: BATTERY_UNAVAILABLE,
            level: -1,
            time_to_empty_min: None,
        });
    }
    let level = spline_battery_level(percentages, voltages, voltage);
    let time_to_empty_min = if status == BATTERY_AVAILABLE && level > 0 {
        Some(level * 900 / 100)
    } else {
        None
    };
    Ok(BatteryReading {
        status,
        level,
        time_to_empty_min,
    })
}

pub(super) const G533_PERCENTAGES: [i32; 6] = [100, 50, 30, 20, 5, 0];
pub(super) const G533_VOLTAGES: [i32; 6] = [4200, 3850, 3790, 3750, 3680, 3330];
pub(super) const G535_PERCENTAGES: [i32; 6] = [100, 50, 30, 20, 5, 0];
pub(super) const G535_VOLTAGES: [i32; 6] = [4175, 3817, 3766, 3730, 3664, 3310];
pub(super) const G633_PERCENTAGES: [i32; 8] = [100, 80, 60, 40, 20, 10, 5, 0];
pub(super) const G633_VOLTAGES: [i32; 8] = [4100, 3950, 3850, 3750, 3650, 3500, 3300, 3150];
pub(super) const GPRO_PERCENTAGES: [i32; 6] = [100, 50, 30, 20, 5, 0];
pub(super) const GPRO_VOLTAGES: [i32; 6] = [4150, 3830, 3780, 3740, 3670, 3320];

pub(super) fn g930_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let mut buffer = [0u8; 64];
    buffer[0] = 0xff;
    buffer[1] = 0x09;
    buffer[3] = 0xfd;
    buffer[4] = 0xf4;
    buffer[5] = 0x10;
    buffer[6] = 0x05;
    buffer[7] = 0xb1;
    buffer[8] = 0xbf;
    buffer[9] = 0xa0;
    buffer[10] = 0x04;

    dev.send_feature_report(&buffer)
        .map_err(|error| format!("Failed to send feature report: {error}"))?;

    for attempt in 0..3 {
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(100));
        }
        dev.get_feature_report(&mut buffer)
            .map_err(|error| format!("Failed to get feature report: {error}"))?;
    }

    let level = map(i64::from(buffer[13]), 44, 91, 0, 100) as i32;
    Ok(BatteryReading {
        status: BATTERY_AVAILABLE,
        level,
        time_to_empty_min: None,
    })
}

pub(super) fn g930_sidetone(dev: &HidDevice, level: u8) -> Result<(), String> {
    let mut data = [0u8; 64];
    data[0] = 0xff;
    data[1] = 0x0a;
    data[3] = 0xff;
    data[4] = 0xf4;
    data[5] = 0x10;
    data[6] = 0x05;
    data[7] = 0xda;
    data[8] = 0x8f;
    data[9] = 0xf2;
    data[10] = 0x01;
    data[11] = level;
    dev.send_feature_report(&data)
        .map_err(|error| format!("Failed to send feature report: {error}"))
}

// ASTRO A50 Gen 5 -----------------------------------------------------------

pub(super) fn a50_send(
    dev: &HidDevice,
    command: u8,
    handle: u8,
    payload: &[u8],
    read_reply: bool,
) -> Result<[u8; 64], String> {
    let mut frame = [0u8; 64];
    frame[0] = A50_REPORT_ID;
    frame[1] = A50_MARKER;
    frame[2] = (A50_HEADER_LEN + payload.len()) as u8;
    frame[3] = 0x00;
    frame[4] = command;
    frame[5] = handle;
    let length = payload.len().min(58);
    frame[6..6 + length].copy_from_slice(&payload[..length]);

    dev.write(&frame)
        .map_err(|error| format!("HID write failed: {error}"))?;

    if !read_reply {
        return Ok(frame);
    }

    for _ in 0..8 {
        let mut response = [0u8; 64];
        let read = dev
            .read_timeout(&mut response, DEVICE_TIMEOUT_MS)
            .map_err(|error| format!("HID read failed: {error}"))?;
        if read == 0 {
            continue;
        }
        if response[0] == A50_REPORT_ID
            && response[1] == A50_MARKER
            && response[4] == command
            && response[2] > A50_HEADER_LEN as u8
        {
            return Ok(response);
        }
    }

    Err("ASTRO A50: no response for command".to_string())
}

pub(super) fn a50_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let frame = a50_send(dev, A50_CMD_BATTERY, A50_HANDLE_BATTERY, &[], true)?;
    Ok(BatteryReading {
        status: if frame[8] != 0 {
            BATTERY_CHARGING
        } else {
            BATTERY_AVAILABLE
        },
        level: i32::from(frame[6]),
        time_to_empty_min: None,
    })
}

fn map_sidetone_to_discrete(level: u8, levels: usize) -> u8 {
    if level == 0 || levels <= 1 {
        return 0;
    }
    let step = 128 / levels;
    for idx in 1..levels {
        if usize::from(level) < step * idx {
            return (idx - 1) as u8;
        }
    }
    (levels - 1) as u8
}

fn map_discrete_to_sidetone(index: u8, levels: usize) -> u8 {
    if levels == 0 {
        return 0;
    }
    let step = 128 / levels;
    let clamped = usize::from(index).min(levels - 1);
    (step * clamped + step / 2) as u8
}

pub(super) fn a50_volume_payload(volume: u8) -> [u8; 2] {
    [0xff, map_sidetone_to_discrete(volume, A50_VOLUME_LEVELS)]
}

pub(super) fn a50_set_volume(dev: &HidDevice, volume: u8) -> Result<(), String> {
    let payload = a50_volume_payload(volume);
    a50_send(dev, A50_CMD_VOLUME, A50_HANDLE_VOLUME_SET, &payload, false).map(|_| ())
}

pub(super) fn a50_read_volume(dev: &HidDevice) -> Result<u8, String> {
    let resp = a50_send(dev, A50_CMD_VOLUME, A50_HANDLE_VOLUME_GET, &[], true)?;
    if resp[2] < A50_VOLUME_GET_LEN {
        return Err("ASTRO A50: volume reply too short".to_string());
    }
    let raw = resp[8];
    if usize::from(raw) >= A50_VOLUME_LEVELS {
        return Err("ASTRO A50: volume level out of range".to_string());
    }
    Ok(map_discrete_to_sidetone(raw, A50_VOLUME_LEVELS))
}

pub(super) fn a50_noise_filter_payload(level: u8) -> Result<[u8; 1], String> {
    A50_NOISE_LEVELS
        .get(usize::from(level))
        .copied()
        .map(|byte| [byte])
        .ok_or_else(|| "Noise filter level must be 0, 1, or 2".to_string())
}

pub(super) fn a50_set_noise_filter(dev: &HidDevice, level: u8) -> Result<(), String> {
    let payload = a50_noise_filter_payload(level)?;
    a50_send(
        dev,
        A50_CMD_NOISE_GATE,
        A50_HANDLE_NOISE_GATE,
        &payload,
        false,
    )
    .map(|_| ())
}

pub(super) fn a50_parametric_eq_payload(
    bands: &[ParametricEqBand],
) -> Result<[u8; 3 + A50_EQ_BANDS * 5], String> {
    if bands.len() != A50_EQ_BANDS {
        return Err("ASTRO A50 requires exactly 10 parametric EQ bands".to_string());
    }
    let mut payload = [0u8; 3 + A50_EQ_BANDS * 5];
    payload[0] = 0x01;
    payload[1] = 0x03;
    payload[2] = 0x00;

    for (index, band) in bands.iter().enumerate() {
        if band.filter_type != "peaking" {
            return Err("ASTRO A50 only supports peaking EQ bands".to_string());
        }
        if !band.frequency.is_finite() || !(20.0..=20000.0).contains(&band.frequency) {
            return Err("Frequency must be between 20 Hz and 20000 Hz".to_string());
        }
        if !band.gain.is_finite() || !(-6.0..=6.0).contains(&band.gain) {
            return Err("Gain must be between -6 dB and +6 dB".to_string());
        }
        if !band.q_factor.is_finite() || !(0.031..=7.969).contains(&band.q_factor) {
            return Err("Q factor must be between 0.031 and 7.969".to_string());
        }
        let freq = band.frequency.round().clamp(20.0, 20000.0) as u16;
        let qval = (band.q_factor * A50_EQ_Q_SCALE)
            .round()
            .clamp(1.0, f64::from(u16::MAX)) as u16;
        let gainb = (A50_EQ_GAIN_CENTER + band.gain * A50_EQ_GAIN_UNITS_PER_DB)
            .round()
            .clamp(0.0, 240.0) as u8;
        let offset = 3 + index * 5;
        payload[offset] = (freq >> 8) as u8;
        payload[offset + 1] = (freq & 0xff) as u8;
        payload[offset + 2] = (qval & 0xff) as u8;
        payload[offset + 3] = (qval >> 8) as u8;
        payload[offset + 4] = gainb;
    }
    Ok(payload)
}

pub(super) fn a50_set_parametric_eq(
    dev: &HidDevice,
    bands: &[ParametricEqBand],
) -> Result<(), String> {
    let payload = a50_parametric_eq_payload(bands)?;
    a50_send(dev, A50_CMD_EQ, A50_HANDLE_EQ, &payload, false).map(|_| ())
}

pub(super) fn a50_controls(dev: &HidDevice) -> Result<HeadsetControls, String> {
    let volume = a50_read_volume(dev)?;
    Ok(HeadsetControls {
        readable_caps: vec!["CAP_HEADSET_VOLUME".to_string()],
        headset_volume: Some(volume),
        ..Default::default()
    })
}

// Zone Wired / Zone 750 feature reports (logitech_zone_wired.hpp) ---------

pub(super) fn zone_wired_sidetone_report(level: u8) -> [u8; 20] {
    let raw = map(i64::from(level), 0, 128, 0, 10) as u8;
    let mut data = [0u8; 20];
    data[0] = 0x22;
    data[1] = 0xf1;
    data[2] = 0x04;
    data[3] = 0x00;
    data[4] = 0x04;
    data[5] = 0x3d;
    data[6] = raw;
    data
}

pub(super) fn zone_wired_voice_prompts_report(enabled: bool) -> [u8; 20] {
    let mut data = [0u8; 20];
    data[0] = 0x22;
    data[1] = 0xf1;
    data[2] = 0x04;
    data[3] = 0x00;
    data[4] = 0x05;
    data[5] = 0x3d;
    data[6] = u8::from(enabled);
    data
}

pub(super) fn zone_wired_rotate_to_mute_report(enabled: bool) -> [u8; 20] {
    let mut data = [0u8; 20];
    data[0] = 0x22;
    data[1] = 0xf1;
    data[2] = 0x04;
    data[3] = 0x00;
    data[4] = 0x05;
    data[5] = 0x6d;
    data[6] = u8::from(enabled);
    data
}

pub(super) fn zone_wired_send(dev: &HidDevice, report: &[u8; 20]) -> Result<(), String> {
    dev.send_feature_report(report)
        .map_err(|error| format!("Zone Wired feature report failed: {error}"))
}

// ASTRO A50 Gen 4 -----------------------------------------------------------

fn a50g4_send(
    dev: &HidDevice,
    command: u8,
    payload: &[u8],
    expect_payload: bool,
) -> Result<[u8; 64], String> {
    let mut frame = [0u8; 64];
    frame[0] = A50G4_REPORT_ID;
    frame[1] = command;
    if !payload.is_empty() {
        frame[2] = payload.len() as u8;
        let length = payload.len().min(64 - A50G4_PAYLOAD_OFFSET);
        frame[A50G4_PAYLOAD_OFFSET..A50G4_PAYLOAD_OFFSET + length]
            .copy_from_slice(&payload[..length]);
    }

    dev.write(&frame)
        .map_err(|error| format!("HID write failed: {error}"))?;

    let mut reply = [0u8; 64];
    let read = dev
        .read_timeout(&mut reply, DEVICE_TIMEOUT_MS)
        .map_err(|error| format!("HID read failed: {error}"))?;
    if read == 0 {
        return Err("ASTRO A50 Gen 4: no reply from base station".to_string());
    }
    if read != 64 {
        return Err("ASTRO A50 Gen 4: incomplete reply from base station".to_string());
    }
    if reply[0] != A50G4_REPORT_ID {
        return Err("ASTRO A50 Gen 4: reply does not start with report ID 0x02".to_string());
    }

    match reply[1] {
        A50G4_STATUS_OK => Ok(reply),
        A50G4_STATUS_ACCEPTED if expect_payload => {
            Err("ASTRO A50 Gen 4: base station returned no data".to_string())
        }
        A50G4_STATUS_ACCEPTED => Ok(reply),
        A50G4_STATUS_ERROR => Err(format!(
            "ASTRO A50 Gen 4: base station error (code 0x{:02x})",
            reply[A50G4_PAYLOAD_OFFSET]
        )),
        _ => Err("ASTRO A50 Gen 4: unknown reply status".to_string()),
    }
}

fn a50g4_linked(dev: &HidDevice) -> Result<bool, String> {
    let reply = a50g4_send(dev, A50G4_CMD_HEADSET_STATUS, &[], true)?;
    Ok(reply[A50G4_PAYLOAD_OFFSET] & A50G4_STATUS_LINKED != 0)
}

pub(super) fn a50g4_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    if !a50g4_linked(dev)? {
        return Ok(BatteryReading {
            status: BATTERY_UNAVAILABLE,
            level: -1,
            time_to_empty_min: None,
        });
    }
    let reply = a50g4_send(dev, A50G4_CMD_GET_BATTERY, &[], true)?;
    let raw = reply[A50G4_PAYLOAD_OFFSET];
    Ok(BatteryReading {
        status: if raw & 0x80 != 0 {
            BATTERY_CHARGING
        } else {
            BATTERY_AVAILABLE
        },
        level: i32::from(raw & 0x7f),
        time_to_empty_min: None,
    })
}

pub(super) fn a50g4_chatmix(dev: &HidDevice) -> Result<i32, String> {
    if !a50g4_linked(dev)? {
        return Err(OFFLINE.to_string());
    }
    let reply = a50g4_send(dev, A50G4_CMD_GET_BALANCE, &[], true)?;
    let raw = i64::from(reply[A50G4_PAYLOAD_OFFSET]);
    if (125..=130).contains(&raw) {
        return Ok(64);
    }
    Ok(map(raw, 0, 255, 128, 0) as i32)
}

fn a50g4_set_slider(dev: &HidDevice, slider: u8, value: u8) -> Result<(), String> {
    let reply = a50g4_send(dev, A50G4_CMD_SET_SLIDER, &[slider, value], false)?;
    if reply[1] == A50G4_STATUS_OK && reply[A50G4_PAYLOAD_OFFSET + 1] != slider {
        return Err("ASTRO A50 Gen 4: slider write was not echoed back".to_string());
    }
    Ok(())
}

pub(super) fn a50g4_sidetone(dev: &HidDevice, level: u8) -> Result<(), String> {
    let mapped = map(i64::from(level), 0, 128, 0, i64::from(A50G4_SLIDER_MAX)) as u8;
    a50g4_set_slider(dev, A50G4_SLIDER_SIDETONE, mapped)
}

pub(super) fn a50g4_mic_volume(dev: &HidDevice, volume: u8) -> Result<(), String> {
    let mapped = map(i64::from(volume), 0, 128, 0, i64::from(A50G4_SLIDER_MAX)) as u8;
    a50g4_set_slider(dev, A50G4_SLIDER_MIC, mapped)
}

pub(super) fn a50g4_read_sidetone(dev: &HidDevice) -> Result<u8, String> {
    let reply = a50g4_send(dev, A50G4_CMD_GET_SLIDER, &[A50G4_SLIDER_SIDETONE], true)?;
    if reply[A50G4_PAYLOAD_OFFSET] != A50G4_CMD_GET_SLIDER
        || reply[A50G4_PAYLOAD_OFFSET + 1] != A50G4_SLIDER_SIDETONE
    {
        return Err("ASTRO A50 Gen 4: unexpected slider reply".to_string());
    }
    let raw = reply[A50G4_PAYLOAD_OFFSET + 2].min(A50G4_SLIDER_MAX);
    Ok(map(i64::from(raw), 0, i64::from(A50G4_SLIDER_MAX), 0, 128) as u8)
}

pub(super) fn a50g4_noise_filter(dev: &HidDevice, level: u8) -> Result<(), String> {
    let byte = A50G4_NOISE_LEVELS
        .get(usize::from(level))
        .copied()
        .ok_or_else(|| "Noise filter level must be 0, 1, or 2".to_string())?;
    let reply = a50g4_send(dev, A50G4_CMD_SET_NOISE_GATE, &[byte], false)?;
    if reply[1] == A50G4_STATUS_OK && reply[A50G4_PAYLOAD_OFFSET] != byte {
        return Err("ASTRO A50 Gen 4: noise gate mode was not echoed back".to_string());
    }
    Ok(())
}

fn a50g4_active_preset(dev: &HidDevice) -> Result<u8, String> {
    let reply = a50g4_send(dev, A50G4_CMD_GET_EQ_PRESET, &[], true)?;
    let preset = reply[A50G4_PAYLOAD_OFFSET];
    if !(1..=A50G4_EQ_PRESETS).contains(&preset) {
        return Err("ASTRO A50 Gen 4: active preset out of range".to_string());
    }
    Ok(preset)
}

pub(super) fn a50g4_set_preset(dev: &HidDevice, preset: u8) -> Result<(), String> {
    let device_preset = preset + 1;
    let reply = a50g4_send(dev, A50G4_CMD_SET_EQ_PRESET, &[device_preset], false)?;
    if reply[1] == A50G4_STATUS_OK && reply[A50G4_PAYLOAD_OFFSET + 1] != device_preset {
        return Err("ASTRO A50 Gen 4: preset write was not echoed back".to_string());
    }

    for _ in 0..8 {
        std::thread::sleep(Duration::from_millis(200));
        if a50g4_active_preset(dev)? == device_preset {
            return Ok(());
        }
    }
    Err("ASTRO A50 Gen 4: preset change was not confirmed by the base station".to_string())
}

fn a50g4_write_eq_gains(dev: &HidDevice, device_preset: u8, gains: &[f64]) -> Result<(), String> {
    let mut payload = Vec::with_capacity(1 + A50G4_EQ_BANDS);
    payload.push(device_preset);
    for gain in gains {
        let byte = (gain.round() as i64 + A50G4_EQ_GAIN_OFFSET).clamp(0, 255) as u8;
        payload.push(byte);
    }

    let reply = a50g4_send(dev, A50G4_CMD_SET_EQ_GAIN, &payload, false)?;
    if reply[1] == A50G4_STATUS_OK
        && (reply[A50G4_PAYLOAD_OFFSET] != A50G4_CMD_SET_EQ_GAIN
            || reply[A50G4_PAYLOAD_OFFSET + 1] != device_preset)
    {
        return Err("ASTRO A50 Gen 4: EQ gain write was not echoed back".to_string());
    }
    Ok(())
}

pub(super) fn a50g4_set_gains(dev: &HidDevice, gains: &[f64]) -> Result<(), String> {
    if gains.len() != A50G4_EQ_BANDS {
        return Err("ASTRO A50 Gen 4 requires exactly 5 equalizer gains".to_string());
    }
    for gain in gains {
        if !gain.is_finite() || !(-7.0..=7.0).contains(gain) {
            return Err("Gain must be between -7 dB and +7 dB".to_string());
        }
    }

    let active_preset = a50g4_active_preset(dev)?;
    a50g4_write_eq_gains(dev, active_preset, gains)
}

pub(super) fn a50g4_parametric_band_payloads(
    device_preset: u8,
    bands: &[ParametricEqBand],
) -> Result<(Vec<[u8; 6]>, [f64; A50G4_EQ_BANDS]), String> {
    if bands.len() != A50G4_EQ_BANDS {
        return Err("ASTRO A50 Gen 4 requires exactly 5 parametric EQ bands".to_string());
    }
    let q_min = A50G4_EQ_BW_SCALE / f64::from(A50G4_EQ_BW_MAX);
    let q_max = A50G4_EQ_BW_SCALE / f64::from(A50G4_EQ_BW_MIN);

    let mut payloads = Vec::with_capacity(A50G4_EQ_BANDS);
    let mut gains = [0.0f64; A50G4_EQ_BANDS];
    for (index, band) in bands.iter().enumerate() {
        let expected_type = match index {
            0 => "lowShelf",
            4 => "highShelf",
            _ => "peaking",
        };
        if band.filter_type != expected_type {
            return Err(
                "ASTRO A50 Gen 4 bands must be lowShelf, peaking, peaking, peaking, highShelf"
                    .to_string(),
            );
        }
        if !band.frequency.is_finite() || !(80.0..=15000.0).contains(&band.frequency) {
            return Err("Frequency must be between 80 Hz and 15000 Hz".to_string());
        }
        if !band.gain.is_finite() || !(-7.0..=7.0).contains(&band.gain) {
            return Err("Gain must be between -7 dB and +7 dB".to_string());
        }
        if expected_type == "peaking"
            && (!band.q_factor.is_finite() || band.q_factor < q_min || band.q_factor > q_max)
        {
            return Err(format!("Q factor must be between {q_min:.2} and {q_max:.2}"));
        }

        let bw = if expected_type == "peaking" {
            (A50G4_EQ_BW_SCALE / band.q_factor)
                .round()
                .clamp(f64::from(A50G4_EQ_BW_MIN), f64::from(A50G4_EQ_BW_MAX)) as u16
        } else {
            0
        };
        let freq = band.frequency.round().clamp(80.0, 15000.0) as u16;
        payloads.push([
            device_preset,
            (index + 1) as u8,
            (bw & 0xff) as u8,
            (bw >> 8) as u8,
            (freq & 0xff) as u8,
            (freq >> 8) as u8,
        ]);
        gains[index] = band.gain;
    }
    Ok((payloads, gains))
}

pub(super) fn a50g4_set_parametric_eq(
    dev: &HidDevice,
    bands: &[ParametricEqBand],
) -> Result<(), String> {
    let device_preset = a50g4_active_preset(dev)?;
    let (band_payloads, gains) = a50g4_parametric_band_payloads(device_preset, bands)?;
    for payload in band_payloads {
        let reply = a50g4_send(dev, A50G4_CMD_SET_EQ_BAND, &payload, false)?;
        if reply[1] == A50G4_STATUS_OK && reply[A50G4_PAYLOAD_OFFSET] != A50G4_CMD_SET_EQ_BAND {
            return Err("ASTRO A50 Gen 4: EQ band write was not echoed back".to_string());
        }
    }
    a50g4_write_eq_gains(dev, device_preset, &gains)
}

pub(super) fn a50g4_controls(dev: &HidDevice) -> HeadsetControls {
    let mut readable_caps = Vec::new();
    let sidetone = a50g4_read_sidetone(dev).ok();
    if sidetone.is_some() {
        readable_caps.push("CAP_SIDETONE".to_string());
    }
    let equalizer_preset = a50g4_active_preset(dev).ok().map(|p| p - 1);
    if equalizer_preset.is_some() {
        readable_caps.push("CAP_EQUALIZER_PRESET".to_string());
    }
    HeadsetControls {
        readable_caps,
        sidetone,
        equalizer_preset,
        ..Default::default()
    }
}

// --- tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::super::spline_battery_level;
    use super::*;

    #[test]
    fn battery_spline_matches_upstream_calibration() {
        assert_eq!(
            spline_battery_level(&G533_PERCENTAGES, &G533_VOLTAGES, 4200),
            100
        );
        assert_eq!(
            spline_battery_level(&G533_PERCENTAGES, &G533_VOLTAGES, 3850),
            50
        );
        // Between 30% (3790) and 20% (3750): 3770 is halfway => 25%.
        assert_eq!(
            spline_battery_level(&G533_PERCENTAGES, &G533_VOLTAGES, 3770),
            25
        );
        assert_eq!(
            spline_battery_level(&G533_PERCENTAGES, &G533_VOLTAGES, 3330),
            0
        );
        assert_eq!(
            spline_battery_level(&G633_PERCENTAGES, &G633_VOLTAGES, 3950),
            80
        );
        assert_eq!(spline_battery_level(&[], &[], 3800), 0);
    }

    #[test]
    fn zone_wired_reports_match_upstream_bytes() {
        let st = zone_wired_sidetone_report(64);
        assert_eq!(&st[..7], &[0x22, 0xf1, 0x04, 0x00, 0x04, 0x3d, 5]);
        assert!(st[7..].iter().all(|b| *b == 0));

        let vp = zone_wired_voice_prompts_report(true);
        assert_eq!(&vp[..7], &[0x22, 0xf1, 0x04, 0x00, 0x05, 0x3d, 1]);

        let rtm = zone_wired_rotate_to_mute_report(false);
        assert_eq!(&rtm[..7], &[0x22, 0xf1, 0x04, 0x00, 0x05, 0x6d, 0]);
    }

    #[test]
    fn astro_a50_gen5_and_gen4_payloads_match_upstream() {
        assert_eq!(a50_volume_payload(0), [0xff, 0]);
        assert_eq!(a50_volume_payload(128), [0xff, 21]);
        assert_eq!(a50_noise_filter_payload(0).unwrap(), [0x00]);
        assert_eq!(a50_noise_filter_payload(2).unwrap(), [0x04]);
        assert!(a50_noise_filter_payload(3).is_err());

        let ten_bands: Vec<ParametricEqBand> = [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000]
            .into_iter()
            .map(|freq| ParametricEqBand {
                frequency: f64::from(freq),
                gain: if freq == 1000 { 6.0 } else { 0.0 },
                q_factor: 1.0,
                filter_type: "peaking".to_string(),
            })
            .collect();
        let a50_eq = a50_parametric_eq_payload(&ten_bands).unwrap();
        assert_eq!(&a50_eq[..3], &[0x01, 0x03, 0x00]);
        // Band 5 (1000 Hz = 0x03e8 BE, Q=32 LE = 0x20 0x00, gain=+6dB = 240)
        assert_eq!(&a50_eq[3 + 5 * 5..3 + 6 * 5], &[0x03, 0xe8, 0x20, 0x00, 240]);

        let gen4_bands = vec![
            ParametricEqBand { frequency: 80.0, gain: -2.0, q_factor: 1.0, filter_type: "lowShelf".into() },
            ParametricEqBand { frequency: 500.0, gain: 0.0, q_factor: 1.0, filter_type: "peaking".into() },
            ParametricEqBand { frequency: 1000.0, gain: 3.0, q_factor: 2.0, filter_type: "peaking".into() },
            ParametricEqBand { frequency: 4000.0, gain: 0.0, q_factor: 1.0, filter_type: "peaking".into() },
            ParametricEqBand { frequency: 15000.0, gain: 2.0, q_factor: 1.0, filter_type: "highShelf".into() },
        ];
        let (payloads, gains) = a50g4_parametric_band_payloads(2, &gen4_bands).unwrap();
        // Band 1 shelf has bw=0, freq=80 (0x50 0x00 LE).
        assert_eq!(payloads[0], [2, 1, 0, 0, 80, 0]);
        // Band 3 peaking Q=2.0 -> bw=2048 (0x0800 LE), freq=1000 (0x03e8 LE).
        assert_eq!(payloads[2], [2, 3, 0x00, 0x08, 0xe8, 0x03]);
        assert_eq!(gains[0], -2.0);
    }
}
