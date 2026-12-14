//! Audeze Maxwell / Maxwell 2: messages, parameters and the custom EQ DSP.

use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::models::HeadsetControls;

use super::{map_range, read_input_report, sleep_ms, write_ok, BatteryReading};

// ---------------------------------------------------------------------------
// Audeze Maxwell / Maxwell 2: 62-byte fragments, output 0x06, input 0x07
// ---------------------------------------------------------------------------

const AUDEZE_MSG_SIZE: usize = 62;
const AUDEZE_FRAGMENT_MAX: usize = 59;

const AUDEZE_CMD_WRITE_KEY: [u8; 2] = [0x00, 0x09];
const AUDEZE_CMD_READ_KEY: [u8; 2] = [0x01, 0x09];
const AUDEZE_CMD_WRITE_PARAMETER: [u8; 2] = [0x82, 0x2C];
const AUDEZE_CMD_READ_PARAMETER: [u8; 2] = [0x83, 0x2C];
const AUDEZE_CMD_BATTERY: [u8; 2] = [0xD6, 0x0C];
const AUDEZE_CMD_STORAGE_READ: [u8; 2] = [0x0C, 0x0A];
const AUDEZE_CMD_STORAGE_WRITE: [u8; 2] = [0x0D, 0x0A];
const AUDEZE_CMD_STORAGE_RECLAIM: [u8; 2] = [0x03, 0x0A];
const AUDEZE_CMD_EQ_APPLY: [u8; 2] = [0x03, 0x0E];

pub(super) const AUDEZE_KEY_EQ_PRESET: u8 = 0x00;
pub(super) const AUDEZE_KEY_VOICE_PROMPT_LEVEL: u8 = 0x20;
const AUDEZE_KEY_MIC_MUTE: u8 = 0x22;
const AUDEZE_KEY_NOISE_FILTER: u8 = 0x24;
const AUDEZE_KEY_VOLUME_LIMITER: u8 = 0x28;
const AUDEZE_KEY_SIDETONE_LEVEL: u8 = 0x2C;
const AUDEZE_KEY_SIDETONE_MAX_LEVEL: u8 = 0x2D;
const AUDEZE_PARAM_AUTO_POWER_OFF: u8 = 0x01;
const AUDEZE_PARAM_SIDETONE_ENABLED: u8 = 0x07;
const AUDEZE_PARAM_CHATMIX: u8 = 0x0B;
const AUDEZE_VOLUME_LIMITER_ON: u8 = 0x88;
const AUDEZE_VOLUME_LIMITER_OFF: u8 = 0x8E;

fn audeze_message(message_type: u8, body: &[u8]) -> Vec<u8> {
    let mut message = vec![0x05, message_type];
    message.extend_from_slice(&(body.len() as u16).to_le_bytes());
    message.extend_from_slice(body);
    message
}

fn audeze_send(dev: &HidDevice, message: &[u8], fragment_interval_ms: u64) -> Result<(), String> {
    for (i, chunk) in message.chunks(AUDEZE_FRAGMENT_MAX).enumerate() {
        if i > 0 {
            sleep_ms(fragment_interval_ms);
        }
        let mut report = [0u8; AUDEZE_MSG_SIZE];
        report[0] = 0x06;
        report[1] = chunk.len() as u8;
        report[2] = 0x80;
        report[3..3 + chunk.len()].copy_from_slice(chunk);
        write_ok(dev, &report)?;
    }
    Ok(())
}

/// Take the next complete message off the front of a fragment stream.
fn audeze_extract(stream: &mut Vec<u8>) -> Option<Vec<u8>> {
    loop {
        if stream.is_empty() || stream[0] != 0x05 {
            if stream.is_empty() {
                return None;
            }
            stream.remove(0);
            continue;
        }
        if stream.len() < 4 {
            return None;
        }
        let size = 4 + u16::from_le_bytes([stream[2], stream[3]]) as usize;
        if size > 1024 {
            stream.remove(0);
            continue;
        }
        if stream.len() < size {
            return None;
        }
        return Some(stream.drain(..size).collect());
    }
}

fn audeze_accept(message: &[u8], kind: u8, command: [u8; 2]) -> bool {
    message.len() >= 6 && message[1] == kind && message[4..6] == command
}

fn audeze_request(
    dev: &HidDevice,
    body: &[u8],
    kind: u8,
    command: [u8; 2],
    attempts: u32,
    timeout_ms: u64,
    fragment_interval_ms: u64,
) -> Result<Vec<u8>, String> {
    let message = audeze_message(0x5A, body);
    let mut stream: Vec<u8> = Vec::new();
    let mut last = Err("No matching reply from the Maxwell".to_string());
    for _ in 0..attempts {
        audeze_send(dev, &message, fragment_interval_ms)?;
        let deadline = Instant::now() + Duration::from_millis(timeout_ms);
        loop {
            while let Some(candidate) = audeze_extract(&mut stream) {
                if audeze_accept(&candidate, kind, command) {
                    return Ok(candidate);
                }
            }
            if Instant::now() >= deadline {
                last = Err("No matching reply from the Maxwell".to_string());
                break;
            }
            sleep_ms(50);
            let mut report = [0u8; AUDEZE_MSG_SIZE];
            report[0] = 0x07;
            let n = match read_input_report(dev, &mut report) {
                Ok(n) => n,
                Err(_) => continue,
            };
            let length = report[1] as usize;
            if length <= AUDEZE_FRAGMENT_MAX && 3 + length <= n {
                stream.extend_from_slice(&report[3..3 + length]);
            }
        }
    }
    last
}

fn audeze_read_key(dev: &HidDevice, key: u8) -> Result<u8, String> {
    let body = [AUDEZE_CMD_READ_KEY[0], AUDEZE_CMD_READ_KEY[1], key, 0x00];
    let reply = audeze_request(dev, &body, 0x5B, AUDEZE_CMD_READ_KEY, 3, 1250, 0)?;
    if reply.len() < 10 || reply[6] != key || reply[8] != 0x00 {
        return Err(format!("Maxwell rejected reading key 0x{key:02x}"));
    }
    Ok(reply[9])
}

pub(super) fn audeze_write_key(dev: &HidDevice, key: u8, value: u8) -> Result<(), String> {
    let body = [0x00, 0x09, key, 0x00, value];
    audeze_request(dev, &body, 0x5B, AUDEZE_CMD_WRITE_KEY, 1, 1250, 0)?;
    Ok(())
}

fn audeze_read_parameter(dev: &HidDevice, parameter: u8) -> Result<u8, String> {
    let body = [0x83, 0x2C, parameter, 0x00];
    let reply = audeze_request(dev, &body, 0x5B, AUDEZE_CMD_READ_PARAMETER, 3, 1250, 0)?;
    if reply.len() < 10 || reply[7] != parameter || reply[6] != 0x00 {
        return Err(format!(
            "Maxwell rejected reading parameter 0x{parameter:02x}"
        ));
    }
    Ok(reply[9])
}

fn audeze_write_parameter(dev: &HidDevice, parameter: u8, value: &[u8]) -> Result<(), String> {
    let mut body = vec![0x82, 0x2C, parameter, 0x00];
    body.extend_from_slice(value);
    let reply = audeze_request(dev, &body, 0x5B, AUDEZE_CMD_WRITE_PARAMETER, 1, 1250, 0)?;
    if reply.len() < 9 || reply[6] != 0x00 || reply[7] != parameter {
        return Err(format!(
            "Maxwell rejected writing parameter 0x{parameter:02x}"
        ));
    }
    Ok(())
}

pub(super) fn audeze_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let body = [0xD6, 0x0C, 0x00];
    let result = match audeze_request(dev, &body, 0x5D, AUDEZE_CMD_BATTERY, 3, 1250, 0) {
        Ok(reply) => reply,
        Err(_) => {
            // The headset does not answer while it is switched off.
            return Ok(BatteryReading::unavailable());
        }
    };
    if result.len() < 9 {
        return Ok(BatteryReading::unavailable());
    }
    Ok(BatteryReading::new(i32::from(result[8].min(100)), false))
}

pub(super) fn audeze_chatmix(dev: &HidDevice) -> Result<i32, String> {
    let raw = audeze_read_parameter(dev, AUDEZE_PARAM_CHATMIX)?;
    Ok(map_range(i64::from(raw.min(20)), 0, 20, 0, 128) as i32)
}

// ---------------------------------------------------------------------------
// Audeze custom EQ: stored preset layout and DSP coefficients
// ---------------------------------------------------------------------------

const AUDEZE_EQ_FREQUENCIES: [i32; 10] = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const AUDEZE_EQ_SETTINGS_SIZE: usize = 5 + 18 * 10;

#[derive(Clone, Copy)]
struct EqBand {
    frequency: f64,
    gain: f64,
    bandwidth: f64,
}

fn complex_mul(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    (a.0 * b.0 - a.1 * b.1, a.0 * b.1 + a.1 * b.0)
}

fn complex_div(a: (f64, f64), b: (f64, f64)) -> (f64, f64) {
    let d = b.0 * b.0 + b.1 * b.1;
    ((a.0 * b.0 + a.1 * b.1) / d, (a.1 * b.0 - a.0 * b.1) / d)
}

fn complex_abs(a: (f64, f64)) -> f64 {
    (a.0 * a.0 + a.1 * a.1).sqrt()
}

/// Peaking biquad normalised to a0 = 1: [b0, b1, b2, a1, a2].
fn audeze_peaking_filter(band: &EqBand, rate: f64) -> [f64; 5] {
    let omega = band.frequency * 2.0 * std::f64::consts::PI / rate;
    let amplitude = (10f64).powf(band.gain / 20.0).sqrt();
    let alpha = omega.sin() / (2.0 * (band.frequency / band.bandwidth));
    let a0 = 1.0 + alpha / amplitude;
    let b1 = -2.0 * omega.cos() / a0;
    [
        (1.0 + alpha * amplitude) / a0,
        b1,
        (1.0 - alpha * amplitude) / a0,
        b1,
        (1.0 - alpha / amplitude) / a0,
    ]
}

fn audeze_filter_response(filter: &[f64; 5], z: (f64, f64)) -> (f64, f64) {
    let z2 = complex_mul(z, z);
    let num = (
        filter[0] + filter[1] * z.0 + filter[2] * z2.0,
        filter[1] * z.1 + filter[2] * z2.1,
    );
    let den = (
        1.0 + filter[3] * z.0 + filter[4] * z2.0,
        filter[3] * z.1 + filter[4] * z2.1,
    );
    complex_div(num, den)
}

fn audeze_cascade_peaks(filters: &[[f64; 5]], rate: usize) -> Vec<f64> {
    let mut peaks = vec![0.0f64; filters.len()];
    for frequency in 0..rate / 2 {
        let theta = -2.0 * std::f64::consts::PI * frequency as f64 / rate as f64;
        let z = (theta.cos(), theta.sin());
        let mut cascade = (1.0, 0.0);
        for (index, filter) in filters.iter().enumerate() {
            cascade = complex_mul(cascade, audeze_filter_response(filter, z));
            peaks[index] = peaks[index].max(complex_abs(cascade));
        }
    }
    peaks
}

fn audeze_append_dsp32(out: &mut Vec<u8>, value: i32) {
    let bits = value as u32;
    out.extend_from_slice(&((bits >> 16) as u16).to_le_bytes());
    out.extend_from_slice(&(bits as u16).to_le_bytes());
}

fn audeze_coefficients_for_rate(bands: &[EqBand], rate: usize) -> Result<Vec<u8>, String> {
    let mut ordered = bands.to_vec();
    ordered.sort_by(|a, b| {
        b.gain
            .partial_cmp(&a.gain)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    let filters: Vec<[f64; 5]> = ordered
        .iter()
        .map(|b| audeze_peaking_filter(b, rate as f64))
        .collect();
    let peaks = audeze_cascade_peaks(&filters, rate);
    let peak = *peaks.last().ok_or("Maxwell EQ needs at least one band")?;
    let prescale = f64::max(1.0, peak / 4.0);
    let mut scale_product = 1.0f64;
    let mut out = Vec::new();
    out.extend_from_slice(&(bands.len() as u16).to_le_bytes());

    for (index, filter) in filters.iter().enumerate() {
        let mut filter = *filter;
        let mut scale = f64::max(
            filter[0].abs(),
            f64::max((filter[1] * 0.5).abs(), filter[2].abs()),
        );
        let first_scale = if index == 0 { prescale * 1.19 } else { 1.0 };
        if peaks[index] / (scale_product * scale * first_scale) > 4.0 {
            scale = f64::max(1.0, scale);
        }
        scale *= first_scale;
        scale_product *= scale;

        for (j, coefficient) in filter.iter_mut().enumerate() {
            if j < 3 {
                *coefficient /= scale;
            }
            let quantum = if j == 1 || j == 3 {
                4_194_304.0
            } else {
                8_388_608.0
            };
            *coefficient = f64::floor(f64::clamp(
                *coefficient * quantum + 0.5,
                -8_388_608.0,
                8_388_607.0,
            )) / quantum;
        }
        let stable = filter[4].abs() < 1.0
            && 1.0 + filter[3] + filter[4] > 0.0
            && 1.0 - filter[3] + filter[4] > 0.0;
        if !stable {
            return Err("Maxwell EQ filter becomes unstable after quantization".to_string());
        }
        for (j, coefficient) in filter.iter().enumerate() {
            let scale_bits = if j == 1 || j == 3 {
                1_073_741_824.0
            } else {
                2_147_483_648.0
            };
            audeze_append_dsp32(&mut out, (coefficient * scale_bits) as i32);
        }
    }

    let gain = scale_product * f64::min(1.0, 8.0 / peak);
    if !gain.is_finite() || gain <= 0.0 || gain >= 32.0 {
        return Err("Maxwell EQ gain exceeds the DSP range".to_string());
    }
    let fixed_gain = f64::floor(gain * 262_144.0 + 0.5) as i32;
    if fixed_gain > 8_388_607 {
        return Err("Maxwell EQ rounded gain exceeds the DSP range".to_string());
    }
    audeze_append_dsp32(&mut out, fixed_gain * 256);
    Ok(out)
}

fn audeze_coefficients(bands: &[EqBand]) -> Result<Vec<u8>, String> {
    let mut out = vec![4u8, 0, 0, 0];
    for (rate, id) in [(44_100usize, 1u16), (48_000, 2), (88_200, 5), (96_000, 6)] {
        let block = audeze_coefficients_for_rate(bands, rate)?;
        out.extend_from_slice(&id.to_le_bytes());
        out.extend_from_slice(&((block.len() / 2) as u16).to_le_bytes());
        out.extend_from_slice(&block);
    }
    Ok(out)
}

fn audeze_read_bands(settings: &[u8]) -> Result<Vec<EqBand>, String> {
    if settings.len() != AUDEZE_EQ_SETTINGS_SIZE {
        return Err("Unexpected Maxwell custom EQ size (expected ten bands)".to_string());
    }
    let mut bands = Vec::with_capacity(10);
    for (index, expected) in AUDEZE_EQ_FREQUENCIES.iter().enumerate() {
        let offset = 5 + 18 * index;
        let value = |at: usize| -> f64 {
            i32::from_le_bytes([
                settings[at],
                settings[at + 1],
                settings[at + 2],
                settings[at + 3],
            ]) as f64
                * 0.01
        };
        let band = EqBand {
            frequency: value(offset + 2),
            gain: value(offset + 6),
            bandwidth: value(offset + 10),
        };
        if (band.frequency - f64::from(*expected)).abs() > 0.5
            || band.bandwidth <= 0.0
            || band.bandwidth > 48_000.0
        {
            return Err("Unsupported Maxwell EQ band layout or bandwidth".to_string());
        }
        bands.push(band);
    }
    Ok(bands)
}

fn audeze_eq_command(
    dev: &HidDevice,
    body: &[u8],
    command: [u8; 2],
    require_key: bool,
    check_status: bool,
) -> Result<Vec<u8>, String> {
    let reply = audeze_request(dev, body, 0x5B, command, 1, 1500, 20)?;
    if reply.len() < 7 {
        return Err("Truncated Maxwell EQ acknowledgement".to_string());
    }
    if check_status && reply[6] != 0x00 {
        return Err("Maxwell rejected an EQ command; the update may be partial".to_string());
    }
    if require_key && reply.len() < 9 {
        return Err("Truncated Maxwell EQ acknowledgement".to_string());
    }
    Ok(reply)
}

fn audeze_store(dev: &HidDevice, key: u16, data: &[u8]) -> Result<(), String> {
    let mut reclaim = vec![0x03, 0x0A];
    reclaim.extend_from_slice(&(data.len() as u16).to_le_bytes());
    // The reclaim reply's byte 6 is not a zero-success status.
    audeze_eq_command(dev, &reclaim, AUDEZE_CMD_STORAGE_RECLAIM, false, false)?;

    let mut body = vec![0x0D, 0x0A];
    body.extend_from_slice(&key.to_le_bytes());
    body.extend_from_slice(data);
    let reply = audeze_eq_command(dev, &body, AUDEZE_CMD_STORAGE_WRITE, true, true)?;
    if reply[7..9] != key.to_le_bytes() {
        return Err("Maxwell acknowledged another storage key".to_string());
    }
    Ok(())
}

fn audeze_read_stored(dev: &HidDevice, key: u16, expected: usize) -> Result<Vec<u8>, String> {
    let mut body = vec![0x0C, 0x0A];
    body.extend_from_slice(&key.to_le_bytes());
    body.extend_from_slice(&1000u16.to_le_bytes());
    let reply = audeze_eq_command(dev, &body, AUDEZE_CMD_STORAGE_READ, true, true)?;
    if reply[7..9] != key.to_le_bytes() {
        return Err("Maxwell answered another storage key".to_string());
    }
    if reply.len() != 11 + expected
        || u16::from_le_bytes([reply[9], reply[10]]) as usize != expected
    {
        return Err("Maxwell returned an invalid custom EQ slot".to_string());
    }
    Ok(reply[11..].to_vec())
}

pub(super) fn audeze_set_sidetone(dev: &HidDevice, level: u8) -> Result<(), String> {
    let device_max = audeze_read_key(dev, AUDEZE_KEY_SIDETONE_MAX_LEVEL)
        .ok()
        .filter(|max| *max != 0)
        .unwrap_or(31);
    let enabled = level > 0;
    let mapped = if enabled {
        (map_range(i64::from(level), 0, 128, 0, i64::from(device_max)) as u8).max(1)
    } else {
        0
    };

    // Writing this parameter toggles sidetone whatever value is sent, so it is
    // only written when the state differs (and never retried).
    let current = audeze_read_parameter(dev, AUDEZE_PARAM_SIDETONE_ENABLED)?;
    if (current != 0x00) != enabled {
        audeze_write_parameter(
            dev,
            AUDEZE_PARAM_SIDETONE_ENABLED,
            &[if enabled { 1 } else { 0 }],
        )?;
    }
    if enabled {
        audeze_write_key(dev, AUDEZE_KEY_SIDETONE_LEVEL, mapped)?;
    }
    Ok(())
}

pub(super) fn audeze_set_inactive(dev: &HidDevice, minutes: u8) -> Result<(), String> {
    const SUPPORTED: [u16; 9] = [5, 10, 15, 30, 45, 60, 90, 120, 240];
    let seconds = if minutes == 0 {
        0u16
    } else {
        SUPPORTED
            .iter()
            .find(|value| **value >= u16::from(minutes))
            .copied()
            .unwrap_or(360)
            * 60
    };
    let enabled = if seconds > 0 { 1u8 } else { 0 };
    let bytes = seconds.to_le_bytes();
    let value = [
        enabled, 0x00, bytes[0], bytes[1], enabled, 0x00, bytes[0], bytes[1],
    ];
    audeze_write_parameter(dev, AUDEZE_PARAM_AUTO_POWER_OFF, &value)
}

pub(super) fn audeze_set_equalizer(dev: &HidDevice, gains: &[f64]) -> Result<(), String> {
    let valid = gains.len() == 10
        && gains
            .iter()
            .all(|g| g.is_finite() && *g >= -12.0 && *g <= 12.0 && g.round() == *g);
    if !valid {
        return Err("Maxwell EQ needs ten whole-dB gains from -12 to 12".to_string());
    }

    let preset = audeze_read_key(dev, AUDEZE_KEY_EQ_PRESET)?;
    if !(7..=10).contains(&preset) {
        return Err("Select a Maxwell custom preset (index 6..9) before editing EQ".to_string());
    }
    let slot = u16::from(preset - 7);
    let settings_key = 0xEF00u16 + slot;
    let coefficients_key = 0xE42Cu16 + slot;

    let mut settings = audeze_read_stored(dev, settings_key, AUDEZE_EQ_SETTINGS_SIZE)?;
    let mut bands = audeze_read_bands(&settings)?;
    for (index, gain) in gains.iter().enumerate() {
        bands[index].gain = *gain;
        let offset = 5 + 18 * index + 6;
        settings[offset..offset + 4].copy_from_slice(&((gain * 100.0) as i32).to_le_bytes());
    }
    let coefficients = audeze_coefficients(&bands)?;

    let mut apply = vec![0x03, 0x0E, 0x00];
    apply.extend_from_slice(&coefficients);
    audeze_eq_command(dev, &apply, AUDEZE_CMD_EQ_APPLY, false, true)?;

    audeze_store(dev, settings_key, &settings)?;
    audeze_store(dev, coefficients_key, &coefficients)?;
    if audeze_read_stored(dev, settings_key, settings.len())? != settings {
        return Err(
            "Maxwell EQ readback differs from the saved settings; update may be partial"
                .to_string(),
        );
    }
    if audeze_read_stored(dev, coefficients_key, coefficients.len())? != coefficients {
        return Err("Maxwell coefficient readback differs; EQ update may be partial".to_string());
    }
    Ok(())
}

pub(super) fn audeze_set_noise_filter(dev: &HidDevice, level: u8) -> Result<(), String> {
    if level > 2 {
        return Err("Noise filter level must be 0, 1, or 2".to_string());
    }
    audeze_write_key(dev, AUDEZE_KEY_NOISE_FILTER, level)
}

pub(super) fn audeze_set_volume_limiter(dev: &HidDevice, enabled: bool) -> Result<(), String> {
    let value = if enabled {
        AUDEZE_VOLUME_LIMITER_ON
    } else {
        AUDEZE_VOLUME_LIMITER_OFF
    };
    audeze_write_key(dev, AUDEZE_KEY_VOLUME_LIMITER, value)
}

pub(super) fn audeze_controls(dev: &HidDevice, has_volume_limiter: bool) -> HeadsetControls {
    let mut readable_caps = Vec::new();

    let sidetone = match (
        audeze_read_parameter(dev, AUDEZE_PARAM_SIDETONE_ENABLED),
        audeze_read_key(dev, AUDEZE_KEY_SIDETONE_LEVEL),
    ) {
        (Ok(enabled), Ok(raw)) => {
            if enabled == 0 {
                readable_caps.push("CAP_SIDETONE".to_string());
                Some(0)
            } else {
                let device_max = audeze_read_key(dev, AUDEZE_KEY_SIDETONE_MAX_LEVEL)
                    .ok()
                    .filter(|max| *max != 0)
                    .unwrap_or(31)
                    .max(raw);
                readable_caps.push("CAP_SIDETONE".to_string());
                Some(map_range(i64::from(raw), 0, i64::from(device_max), 0, 128) as u8)
            }
        }
        _ => None,
    };

    let mic_muted = audeze_read_key(dev, AUDEZE_KEY_MIC_MUTE)
        .ok()
        .map(|val| val == 0x00);

    let equalizer_preset = audeze_read_key(dev, AUDEZE_KEY_EQ_PRESET)
        .ok()
        .and_then(|val| (1..=10).contains(&val).then_some(val - 1));
    if equalizer_preset.is_some() {
        readable_caps.push("CAP_EQUALIZER_PRESET".to_string());
    }

    let noise_filter = audeze_read_key(dev, AUDEZE_KEY_NOISE_FILTER)
        .ok()
        .filter(|val| *val <= 2);
    if noise_filter.is_some() {
        readable_caps.push("CAP_NOISE_FILTER".to_string());
    }

    let volume_limiter = if has_volume_limiter {
        audeze_read_key(dev, AUDEZE_KEY_VOLUME_LIMITER)
            .ok()
            .filter(|val| matches!(*val, AUDEZE_VOLUME_LIMITER_ON | AUDEZE_VOLUME_LIMITER_OFF))
            .map(|val| val == AUDEZE_VOLUME_LIMITER_ON)
    } else {
        None
    };
    if volume_limiter.is_some() {
        readable_caps.push("CAP_VOLUME_LIMITER".to_string());
    }

    HeadsetControls {
        readable_caps,
        sidetone,
        equalizer_preset,
        volume_limiter,
        noise_filter,
        mic_muted,
        ..Default::default()
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extracts_audeze_messages_from_fragments() {
        // Captured stream from the upstream tests: two messages, garbage, partial.
        let mut stream = vec![
            0x05, 0x5B, 0x03, 0x00, 0xD6, 0x0C, 0x00, 0x05, 0x5D, 0x05, 0x00, 0xD6, 0x0C, 0x00,
            0x00, 0x3E, 0xFF, 0x05, 0x5B, 0x06,
        ];
        assert_eq!(audeze_extract(&mut stream).map(|m| m.len()), Some(7));
        assert_eq!(audeze_extract(&mut stream).map(|m| m.len()), Some(9));
        assert!(audeze_extract(&mut stream).is_none());
        assert_eq!(stream, vec![0x05, 0x5B, 0x06]);
        let mut partial = vec![0x05, 0x5b, 0x09, 0x00, 0x00];
        assert!(audeze_extract(&mut partial).is_none());
        assert_eq!(partial.len(), 5);
    }

    #[test]
    fn encodes_audeze_captured_mic_mute_request() {
        let body = [0x01, 0x09, 0x22, 0x00];
        let message = audeze_message(0x5A, &body);
        assert_eq!(&message, &[0x05, 0x5A, 0x04, 0x00, 0x01, 0x09, 0x22, 0x00]);
        let mut report = [0u8; AUDEZE_MSG_SIZE];
        report[0] = 0x06;
        report[1] = message.len() as u8;
        report[2] = 0x80;
        report[3..3 + message.len()].copy_from_slice(&message);
        assert_eq!(
            &report[..11],
            &[0x06, 0x08, 0x80, 0x05, 0x5A, 0x04, 0x00, 0x01, 0x09, 0x22, 0x00]
        );
    }

    #[test]
    fn reads_audeze_key_reply_and_chatmix() {
        let reply = [0x05, 0x5b, 0x06, 0x00, 0x01, 0x09, 0x2c, 0x00, 0x00, 0x1f];
        assert!(audeze_accept(&reply, 0x5b, AUDEZE_CMD_READ_KEY));
        assert_eq!(reply[9], 0x1f);
        let parameter = [0x05, 0x5b, 0x06, 0x00, 0x83, 0x2c, 0x00, 0x0b, 0x00, 0x14];
        assert!(audeze_accept(&parameter, 0x5b, AUDEZE_CMD_READ_PARAMETER));
        assert_eq!(parameter[9], 20);
    }

    #[test]
    fn audeze_eq_coefficients_span_all_sample_rates() {
        let bands: Vec<EqBand> = AUDEZE_EQ_FREQUENCIES
            .iter()
            .map(|frequency| EqBand {
                frequency: f64::from(*frequency),
                gain: 3.0,
                bandwidth: 1000.0,
            })
            .collect();
        let coefficients = audeze_coefficients(&bands).expect("coefficients");
        assert_eq!(&coefficients[..4], &[4, 0, 0, 0]);
        assert!(coefficients.len() > 100);
        assert_eq!(u16::from_le_bytes([coefficients[4], coefficients[5]]), 1);
    }

    #[test]
    fn rounds_audeze_stored_band_gains() {
        let mut settings = vec![0u8; AUDEZE_EQ_SETTINGS_SIZE];
        for (index, frequency) in AUDEZE_EQ_FREQUENCIES.iter().enumerate() {
            let offset = 5 + 18 * index;
            settings[offset + 2..offset + 6].copy_from_slice(&((*frequency) * 100).to_le_bytes());
            settings[offset + 10..offset + 14].copy_from_slice(&100000i32.to_le_bytes());
        }
        let bands = audeze_read_bands(&settings).expect("bands");
        assert_eq!(bands.len(), 10);
        assert_eq!(bands[0].frequency, 32.0);
        assert_eq!(bands[9].frequency, 16000.0);
        settings[7..11].copy_from_slice(&5000i32.to_le_bytes()); // not the 32 Hz band
        assert!(audeze_read_bands(&settings).is_err());
    }
}
