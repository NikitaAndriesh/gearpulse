//! Logitech Centurion (HID++ 1.0 bridge) protocol and equalizer encoders.

use hidapi::HidDevice;

use super::{
    BatteryReading, BATTERY_AVAILABLE, BATTERY_CHARGING, DEVICE_TIMEOUT_MS, ERR_UNSUPPORTED,
    OFFLINE,
};

pub(super) const CENTURION_PREFIX_51: &[u8] = &[0x51];
pub(super) const CENTURION_PREFIX_5023: &[u8] = &[0x50, 0x23];
const CENTURION_FRAME_SIZE: usize = 64;
const CENTURION_SOFTWARE_ID: u8 = 0x01;
const CENTURION_POLL_ATTEMPTS: usize = 8;
const CENTURION_MAX_SINGLE_PAYLOAD: usize = 56;
const CENTURION_MAX_CONTINUATION_PAYLOAD: usize = 60;
const CENTURION_MAX_SUB_MESSAGE: usize = 0x0fff;

// Centurion feature ids (logitech_centurion_protocol.hpp).
pub(super) const FEATURE_BRIDGE: u16 = 0x0003;
pub(super) const FEATURE_BATTERY_SOC: u16 = 0x0104;
pub(super) const FEATURE_AUTO_SLEEP: u16 = 0x0108;
pub(super) const FEATURE_ADVANCED_PARA_EQ: u16 = 0x020d;
pub(super) const FEATURE_MIC_MUTE_LED: u16 = 0x0601;
pub(super) const FEATURE_AUDIO_SIDETONE: u16 = 0x0604;
pub(super) const FEATURE_VOICE_PROMPTS: u16 = 0x060b;
pub(super) const FEATURE_LIGHTING: u16 = 0x0621;
pub(super) const FEATURE_ONBOARD_EQ: u16 = 0x0636;

// Centurion -----------------------------------------------------------------

fn build_centurion_frame(payload: &[u8], flags: u8, prefix: &[u8]) -> [u8; CENTURION_FRAME_SIZE] {
    let mut frame = [0u8; CENTURION_FRAME_SIZE];
    frame[..prefix.len()].copy_from_slice(prefix);
    let header = prefix.len();
    frame[header] = (payload.len() + 1) as u8;
    frame[header + 1] = flags;
    let room = CENTURION_FRAME_SIZE - header - 2;
    let length = payload.len().min(room);
    frame[header + 2..header + 2 + length].copy_from_slice(&payload[..length]);
    frame
}

fn extract_centurion_payload(frame: &[u8], prefix: &[u8]) -> Result<Vec<u8>, String> {
    let header = prefix.len();
    if frame.len() < header + 3 || frame.get(..header) != Some(prefix) {
        return Err("Unexpected Centurion frame prefix".to_string());
    }
    let length = usize::from(frame[header]);
    if length <= 1 || length + header + 1 > frame.len() {
        return Err("Invalid Centurion frame length".to_string());
    }
    Ok(frame[header + 2..header + 1 + length].to_vec())
}

fn centurion_read(dev: &HidDevice, prefix: &[u8]) -> Result<Vec<u8>, String> {
    let mut response = [0u8; CENTURION_FRAME_SIZE];
    let read = dev
        .read_timeout(&mut response, DEVICE_TIMEOUT_MS)
        .map_err(|error| format!("HID read failed: {error}"))?;
    if read == 0 {
        return Err("HID read timeout".to_string());
    }
    extract_centurion_payload(&response, prefix)
}

pub(super) fn direct_request(
    dev: &HidDevice,
    prefix: &[u8],
    feature_index: u8,
    function: u8,
    params: &[u8],
    match_function: bool,
) -> Result<Vec<u8>, String> {
    let mut payload = Vec::with_capacity(params.len() + 2);
    payload.push(feature_index);
    payload.push((function & 0xf0) | CENTURION_SOFTWARE_ID);
    payload.extend_from_slice(params);

    let frame = build_centurion_frame(&payload, 0x00, prefix);
    dev.write(&frame)
        .map_err(|error| format!("HID write failed: {error}"))?;

    let function_sw = (function & 0xf0) | CENTURION_SOFTWARE_ID;
    for _ in 0..CENTURION_POLL_ATTEMPTS {
        let reply = centurion_read(dev, prefix)?;
        if reply.len() < 2 || reply[0] != feature_index {
            continue;
        }
        if match_function && reply[1] != function_sw {
            continue;
        }
        return Ok(reply[2..].to_vec());
    }
    Err("Timed out waiting for Centurion feature response".to_string())
}

fn bridge_index(dev: &HidDevice, prefix: &[u8]) -> Result<u8, String> {
    let reply = direct_request(
        dev,
        prefix,
        0x00,
        0x00,
        &[(FEATURE_BRIDGE >> 8) as u8, (FEATURE_BRIDGE & 0xff) as u8],
        false,
    )?;
    match reply.first() {
        Some(&index) if index != 0 => Ok(index),
        _ => Err("Centurion bridge feature not found".to_string()),
    }
}

fn bridge_request(
    dev: &HidDevice,
    prefix: &[u8],
    bridge: u8,
    sub_feature: u8,
    function: u8,
    params: &[u8],
) -> Result<Vec<u8>, String> {
    let mut sub_message = Vec::with_capacity(params.len() + 3);
    sub_message.push(0x00);
    sub_message.push(sub_feature);
    sub_message.push((function & 0xf0) | CENTURION_SOFTWARE_ID);
    sub_message.extend_from_slice(params);

    let size = sub_message.len();
    if size > CENTURION_MAX_SUB_MESSAGE {
        return Err("Centurion bridge message exceeds the 12-bit size limit".to_string());
    }

    let bridge_prefix = [
        bridge,
        0x10 | CENTURION_SOFTWARE_ID,
        ((size >> 8) & 0x0f) as u8,
        (size & 0xff) as u8,
    ];

    if size <= CENTURION_MAX_SINGLE_PAYLOAD {
        let mut layer3 = bridge_prefix.to_vec();
        layer3.extend_from_slice(&sub_message);
        let frame = build_centurion_frame(&layer3, 0x00, prefix);
        dev.write(&frame)
            .map_err(|error| format!("HID write failed: {error}"))?;
    } else {
        let mut offset = 0usize;
        let mut fragment = 0u8;
        while offset < size {
            let limit = if fragment == 0 {
                CENTURION_MAX_SINGLE_PAYLOAD
            } else {
                CENTURION_MAX_CONTINUATION_PAYLOAD
            };
            let chunk = limit.min(size - offset);
            let has_more = offset + chunk < size;
            let flags = (fragment << 1) | u8::from(has_more);

            let mut layer3 = Vec::new();
            if fragment == 0 {
                layer3.extend_from_slice(&bridge_prefix);
            }
            layer3.extend_from_slice(&sub_message[offset..offset + chunk]);
            let frame = build_centurion_frame(&layer3, flags, prefix);
            dev.write(&frame)
                .map_err(|error| format!("HID write failed: {error}"))?;

            offset += chunk;
            fragment += 1;
        }
    }

    let mut acknowledged = false;
    for _ in 0..CENTURION_POLL_ATTEMPTS {
        let reply = centurion_read(dev, prefix)?;
        if reply.len() < 2 || reply[0] != bridge {
            continue;
        }
        if reply.len() >= 4 && reply[1] == 0x00 {
            // Bridge connection event: [bridge, 0, 0, connected].
            if reply[3] == 0x00 {
                return Err(OFFLINE.to_string());
            }
            continue;
        }
        let function_sw = reply[1];
        if function_sw >> 4 != 0x01 {
            continue;
        }
        if function_sw & 0x0f == CENTURION_SOFTWARE_ID {
            acknowledged = true;
            continue;
        }
        if function_sw & 0x0f != 0x00 {
            continue;
        }
        if !is_bridge_response_for(&reply, sub_feature) {
            continue;
        }
        return parse_bridge_response(&reply);
    }

    Err(if acknowledged {
        "Timed out waiting for Centurion bridge response"
    } else {
        "Timed out waiting for Centurion bridge acknowledgment"
    }
    .to_string())
}

fn is_bridge_response_for(reply: &[u8], expected: u8) -> bool {
    if reply.len() < 6 {
        return false;
    }
    if reply[4] != 0x00 {
        return false;
    }
    if reply[5] == expected {
        return true;
    }
    reply[5] == 0xff && reply.len() >= 7 && reply[6] == expected
}

fn parse_bridge_response(reply: &[u8]) -> Result<Vec<u8>, String> {
    if reply.len() < 7 {
        return Err("Malformed Centurion bridge response".to_string());
    }
    if reply[5] == 0xff {
        return Err("Centurion sub-device rejected the request".to_string());
    }
    Ok(reply[7..].to_vec())
}

pub(super) fn feature_request(
    dev: &HidDevice,
    prefix: &[u8],
    feature_id: u16,
    function: u8,
    params: &[u8],
) -> Result<Vec<u8>, String> {
    let bridge = bridge_index(dev, prefix)?;
    let reply = bridge_request(
        dev,
        prefix,
        bridge,
        0x00,
        0x00,
        &[(feature_id >> 8) as u8, (feature_id & 0xff) as u8],
    )?;
    let index = match reply.first() {
        Some(&index) if index != 0 => index,
        _ => return Err(ERR_UNSUPPORTED.to_string()),
    };
    bridge_request(dev, prefix, bridge, index, function, params)
}

pub(super) fn direct_feature_index(
    dev: &HidDevice,
    prefix: &[u8],
    feature_id: u16,
) -> Result<u8, String> {
    let reply = direct_request(
        dev,
        prefix,
        0x00,
        0x00,
        &[(feature_id >> 8) as u8, (feature_id & 0xff) as u8],
        true,
    )?;
    match reply.first() {
        Some(&index) if index != 0 => Ok(index),
        _ => Err("Centurion feature not available on this device".to_string()),
    }
}

pub(super) fn parse_centurion_battery(packet: &[u8]) -> Result<BatteryReading, String> {
    let level = i32::from(*packet.first().ok_or("Empty Centurion battery response")?);
    if level > 100 {
        return Err("Centurion battery percentage out of range".to_string());
    }
    let charging = packet
        .get(2)
        .is_some_and(|state| *state == 1 || *state == 2);
    Ok(BatteryReading {
        status: if charging {
            BATTERY_CHARGING
        } else {
            BATTERY_AVAILABLE
        },
        level,
        time_to_empty_min: None,
    })
}

pub(super) fn centurion_battery(dev: &HidDevice, prefix: &[u8]) -> Result<BatteryReading, String> {
    let packet = feature_request(dev, prefix, FEATURE_BATTERY_SOC, 0x00, &[])?;
    parse_centurion_battery(&packet)
}

pub(super) fn gprox2_legacy_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let mut request = [0u8; 64];
    request[0] = 0x51;
    request[1] = 0x08;
    request[3] = 0x03;
    request[4] = 0x1a;
    request[6] = 0x03;
    request[8] = 0x04;
    request[9] = 0x0a;

    dev.write(&request)
        .map_err(|error| format!("HID write failed: {error}"))?;

    for _ in 0..4 {
        let mut response = [0u8; 64];
        let read = dev
            .read_timeout(&mut response, DEVICE_TIMEOUT_MS)
            .map_err(|error| format!("HID read failed: {error}"))?;
        if read == 0 {
            return Err("HID read timeout".to_string());
        }
        if response[0] == 0x51 && response[1] == 0x05 && response[6] == 0x00 {
            return Err(OFFLINE.to_string());
        }
        if response[0] == 0x51 && matches!(response[1], 0x03 | 0x05) {
            continue;
        }
        if response[0] != 0x51 || response[1] != 0x0b || response[8] != 0x04 {
            continue;
        }
        let level = i32::from(response[10]);
        if level > 100 {
            return Err("Battery percentage out of range".to_string());
        }
        return Ok(BatteryReading {
            status: if response[12] == 0x02 {
                BATTERY_CHARGING
            } else {
                BATTERY_AVAILABLE
            },
            level,
            time_to_empty_min: None,
        });
    }

    Err("Battery response packet not received".to_string())
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct EqBand {
    frequency: u16,
    gain_db: i8,
    q_factor: u8,
}

fn build_peaking_biquad(frequency: f64, gain_db: f64, q_factor: f64, sample_rate: f64) -> [f64; 5] {
    let amplitude = 10f64.powf(gain_db / 40.0);
    let w0 = 2.0 * std::f64::consts::PI * frequency / sample_rate;
    let cos_w0 = w0.cos();
    let alpha = w0.sin() / (2.0 * q_factor);
    let a0 = 1.0 + alpha / amplitude;
    [
        (1.0 + alpha * amplitude) / a0,
        (-2.0 * cos_w0) / a0,
        (1.0 - alpha * amplitude) / a0,
        (-2.0 * cos_w0) / a0,
        (1.0 - alpha / amplitude) / a0,
    ]
}

fn quantize_coefficients(coeffs: &[f64; 5]) -> Vec<u16> {
    const SCALES: [f64; 5] = [
        2147483648.0,
        1073741824.0,
        2147483648.0,
        1073741824.0,
        2147483648.0,
    ];
    let mut words = Vec::with_capacity(10);
    for (index, coefficient) in coeffs.iter().enumerate() {
        let mut value = (coefficient * SCALES[index]).round() as i64;
        value = value.clamp(-(1i64 << 31), (1i64 << 31) - 1);
        value &= !0xffi64;
        words.push(((value >> 16) & 0xffff) as u16);
        words.push((value & 0xffff) as u16);
    }
    words
}

fn build_coefficient_section(bands: &[EqBand], sample_rate: f64, section_type: u8) -> Vec<u8> {
    const HEADROOM: f64 = 1.19;
    let mut raw = Vec::with_capacity(bands.len());
    let mut max_b0 = 1.0f64;
    for band in bands {
        let q_factor = (f64::from(band.q_factor)).max(0.1);
        let coeffs = build_peaking_biquad(
            f64::from(band.frequency),
            f64::from(band.gain_db),
            q_factor,
            sample_rate,
        );
        max_b0 = max_b0.max(coeffs[0].abs());
        raw.push(coeffs);
    }
    let rescale = max_b0.max(1.0) * HEADROOM;

    let mut words = Vec::with_capacity(1 + bands.len() * 10 + 2);
    words.push(bands.len() as u16);
    for coeffs in &raw {
        let normalized = [
            coeffs[0] / rescale,
            coeffs[1] / rescale,
            coeffs[2] / rescale,
            coeffs[3],
            coeffs[4],
        ];
        words.extend(quantize_coefficients(&normalized));
    }

    let mut rescale_q = (rescale * 67108864.0).round() as i64;
    rescale_q = rescale_q.clamp(-(1i64 << 31), (1i64 << 31) - 1);
    rescale_q &= 0xffffff00i64;
    words.push(((rescale_q >> 16) & 0xffff) as u16);
    words.push((rescale_q & 0xffff) as u16);

    let count = (bands.len() * 10 + 3) as u16;
    let mut section = vec![section_type, 0x00, (count & 0xff) as u8, (count >> 8) as u8];
    for word in words {
        section.push((word & 0xff) as u8);
        section.push((word >> 8) as u8);
    }
    section
}

fn build_onboard_eq_payload(slot: u8, bands: &[EqBand]) -> Vec<u8> {
    let mut payload = vec![slot, bands.len() as u8];
    for band in bands {
        payload.push((band.frequency >> 8) as u8);
        payload.push((band.frequency & 0xff) as u8);
        payload.push(band.gain_db as u8);
        payload.push(band.q_factor);
    }
    payload.extend_from_slice(&[0x05, 0x5a, 0xe3, 0x00]);
    payload.extend_from_slice(&[0x03, 0x0e, 0x00, 0x02, 0x00, 0x00, 0x00]);
    payload.extend(build_coefficient_section(bands, 48000.0, 0x01));
    payload.extend(build_coefficient_section(bands, 16000.0, 0x02));
    payload
}

fn read_onboard_eq(dev: &HidDevice, prefix: &[u8]) -> Result<(u8, Vec<EqBand>), String> {
    let info = feature_request(dev, prefix, FEATURE_ONBOARD_EQ, 0x00, &[])?;
    if info.len() < 5 {
        return Err("Onboard EQ info response was too short".to_string());
    }
    let params = feature_request(dev, prefix, FEATURE_ONBOARD_EQ, 0x10, &[0x00])?;
    parse_onboard_eq(&params)
}

fn parse_onboard_eq(params: &[u8]) -> Result<(u8, Vec<EqBand>), String> {
    let bands = parse_eq_bands(params)?;
    // The read request uses zero, but the PRO X 2 returns selector 0x80.
    // Writing zero can acknowledge a change without updating the active curve.
    Ok((params[0], bands))
}

fn parse_eq_bands(params: &[u8]) -> Result<Vec<EqBand>, String> {
    if params.len() < 2 {
        return Err("Onboard EQ parameter response was too short".to_string());
    }

    let count = params[1];
    let mut bands = Vec::with_capacity(usize::from(count));
    let mut offset = 2usize;
    for _ in 0..count {
        if offset + 3 >= params.len() {
            return Err("Incomplete onboard EQ band response".to_string());
        }
        let frequency = (u16::from(params[offset]) << 8) | u16::from(params[offset + 1]);
        bands.push(EqBand {
            frequency,
            gain_db: params[offset + 2] as i8,
            q_factor: params[offset + 3],
        });
        offset += 4;
    }
    if bands.is_empty() {
        return Err("Onboard EQ band response was empty".to_string());
    }
    Ok(bands)
}

pub(super) fn gprox2_controls(dev: &HidDevice) -> crate::models::HeadsetControls {
    let read = |feature| feature_request(dev, CENTURION_PREFIX_51, feature, 0, &[]).ok();
    let inactive_time = read(FEATURE_AUTO_SLEEP)
        .and_then(|bytes| bytes.first().copied())
        .filter(|minutes| *minutes <= 90);
    let sidetone = read(FEATURE_AUDIO_SIDETONE).and_then(|bytes| match bytes.as_slice() {
        [1, 1, level] if *level <= 100 => Some((u16::from(*level) * 128).div_ceil(100) as u8),
        _ => None,
    });
    let (_, bands) = read_onboard_eq(dev, CENTURION_PREFIX_51).unwrap_or_default();
    crate::models::HeadsetControls {
        readable_caps: vec![
            "CAP_INACTIVE_TIME".to_string(),
            "CAP_SIDETONE".to_string(),
            "CAP_EQUALIZER".to_string(),
        ],
        inactive_time,
        sidetone,
        frequencies: bands.iter().map(|band| band.frequency).collect(),
        gains: bands.iter().map(|band| band.gain_db).collect(),
        ..Default::default()
    }
}

pub(super) fn gprox3_controls(dev: &HidDevice) -> crate::models::HeadsetControls {
    let inactive_time = feature_request(dev, CENTURION_PREFIX_5023, FEATURE_AUTO_SLEEP, 0x00, &[])
        .ok()
        .and_then(|bytes| bytes.first().copied())
        .filter(|minutes| *minutes <= 90);
    crate::models::HeadsetControls {
        readable_caps: vec!["CAP_INACTIVE_TIME".to_string()],
        inactive_time,
        ..Default::default()
    }
}

pub(super) fn g522_controls(dev: &HidDevice) -> crate::models::HeadsetControls {
    let inactive_time = feature_request(dev, CENTURION_PREFIX_5023, FEATURE_AUTO_SLEEP, 0x00, &[])
        .ok()
        .and_then(|bytes| bytes.first().copied())
        .filter(|minutes| *minutes <= 90);
    let sidetone = feature_request(dev, CENTURION_PREFIX_5023, FEATURE_AUDIO_SIDETONE, 0x00, &[])
        .ok()
        .and_then(|bytes| {
            let level = *bytes.get(3)?;
            (level <= 9).then(|| super::map(i64::from(level), 0, 9, 0, 128) as u8)
        });
    crate::models::HeadsetControls {
        readable_caps: vec!["CAP_SIDETONE".to_string(), "CAP_INACTIVE_TIME".to_string()],
        inactive_time,
        sidetone,
        ..Default::default()
    }
}

pub(super) fn gprox2_set_equalizer(dev: &HidDevice, gains: &[f64]) -> Result<(), String> {
    let (slot, descriptor) = read_onboard_eq(dev, CENTURION_PREFIX_51)?;
    if gains.len() != descriptor.len() {
        return Err("Equalizer requires one gain value per playback band".to_string());
    }

    let mut bands = Vec::with_capacity(descriptor.len());
    for (band, gain) in descriptor.iter().zip(gains) {
        if !gain.is_finite() || *gain < -12.0 || *gain > 12.0 {
            return Err("Equalizer gain is outside the supported range".to_string());
        }
        bands.push(EqBand {
            frequency: band.frequency,
            gain_db: *gain as i8,
            q_factor: band.q_factor,
        });
    }

    let payload = build_onboard_eq_payload(slot, &bands);
    feature_request(dev, CENTURION_PREFIX_51, FEATURE_ONBOARD_EQ, 0x20, &payload)?;
    // The bridge can acknowledge a write while the headset retains its old curve.
    verify_eq(&bands, || {
        read_onboard_eq(dev, CENTURION_PREFIX_51).map(|(_, bands)| bands)
    })
}

fn verify_eq(
    expected: &[EqBand],
    mut read: impl FnMut() -> Result<Vec<EqBand>, String>,
) -> Result<(), String> {
    if read()? == expected {
        return Ok(());
    }
    std::thread::sleep(std::time::Duration::from_millis(250));
    if read()? == expected {
        return Ok(());
    }
    Err("The headset did not confirm the requested EQ curve. Settings were not saved.".into())
}

pub(super) const GPROX2_PRESETS: [(&str, [f64; 5]); 5] = [
    ("Flat", [0.0, 0.0, 0.0, 0.0, 0.0]),
    ("Bass Boost", [4.0, 2.0, 0.0, 0.0, 0.0]),
    ("Team Chat", [-1.0, 2.0, 1.0, 3.0, 3.0]),
    ("Shooter", [-1.0, -1.0, 4.0, 3.0, 2.0]),
    ("MOBA", [0.0, 1.0, 1.0, 2.0, 4.0]),
];

const G522_DEFAULT_Q: f64 = 22.0 / 32.0;

pub(super) struct G522Preset {
    pub(super) name: &'static str,
    pub(super) bands: [(u16, f64, f64); 10],
}

pub(super) const G522_PRESETS: [G522Preset; 5] = [
    G522Preset {
        name: "Default",
        bands: [
            (20, 0.0, G522_DEFAULT_Q),
            (50, 0.0, G522_DEFAULT_Q),
            (125, 0.0, G522_DEFAULT_Q),
            (250, 0.0, G522_DEFAULT_Q),
            (500, 0.0, G522_DEFAULT_Q),
            (1000, 0.0, G522_DEFAULT_Q),
            (2500, 0.0, G522_DEFAULT_Q),
            (5000, 0.0, G522_DEFAULT_Q),
            (10000, 0.0, G522_DEFAULT_Q),
            (20000, 0.0, G522_DEFAULT_Q),
        ],
    },
    G522Preset {
        name: "Bass Boost",
        bands: [
            (20, 3.0, G522_DEFAULT_Q),
            (50, 2.5, G522_DEFAULT_Q),
            (125, 1.75, G522_DEFAULT_Q),
            (250, 1.0, 1.0),
            (500, 0.0, G522_DEFAULT_Q),
            (1000, 0.0, G522_DEFAULT_Q),
            (2500, 0.0, G522_DEFAULT_Q),
            (5000, 0.0, G522_DEFAULT_Q),
            (10000, 0.0, G522_DEFAULT_Q),
            (20000, 0.0, G522_DEFAULT_Q),
        ],
    },
    G522Preset {
        name: "Gaming",
        bands: [
            (20, 0.0, G522_DEFAULT_Q),
            (50, 0.0, G522_DEFAULT_Q),
            (250, 0.5, G522_DEFAULT_Q),
            (400, 0.5, G522_DEFAULT_Q),
            (800, 0.75, G522_DEFAULT_Q),
            (1500, 1.0, G522_DEFAULT_Q),
            (2500, 1.25, G522_DEFAULT_Q),
            (5000, 1.5, G522_DEFAULT_Q),
            (10000, 1.75, G522_DEFAULT_Q),
            (19000, 2.75, G522_DEFAULT_Q),
        ],
    },
    G522Preset {
        name: "Gaming - FPS",
        bands: [
            (20, 0.0, G522_DEFAULT_Q),
            (50, 0.0, G522_DEFAULT_Q),
            (125, 0.0, G522_DEFAULT_Q),
            (400, -1.0, G522_DEFAULT_Q),
            (800, -1.0, G522_DEFAULT_Q),
            (1250, 3.75, 2.0),
            (2500, 4.5, 1.0),
            (5000, 1.75, G522_DEFAULT_Q),
            (10000, 1.5, G522_DEFAULT_Q),
            (19000, 1.5, G522_DEFAULT_Q),
        ],
    },
    G522Preset {
        name: "Media",
        bands: [
            (20, 4.0, G522_DEFAULT_Q),
            (50, 3.0, G522_DEFAULT_Q),
            (125, 2.0, G522_DEFAULT_Q),
            (250, -0.5, G522_DEFAULT_Q),
            (500, -0.5, G522_DEFAULT_Q),
            (1000, 1.0, G522_DEFAULT_Q),
            (2500, 2.0, G522_DEFAULT_Q),
            (5000, 1.5, G522_DEFAULT_Q),
            (10000, 0.5, G522_DEFAULT_Q),
            (20000, -0.5, G522_DEFAULT_Q),
        ],
    },
];

pub(super) fn build_g522_eq_params(bands: &[(u16, f64, f64); 10]) -> Result<Vec<u8>, String> {
    let mut params = Vec::with_capacity(3 + bands.len() * 5);
    params.extend_from_slice(&[0x00, 0x00, 0x00]);
    for (frequency, gain_db, q_factor) in bands {
        if !gain_db.is_finite() || !(-6.0..=6.0).contains(gain_db) {
            return Err("Gain must be between -6 and +6 dB".to_string());
        }
        if !q_factor.is_finite()
            || (q_factor * 32.0).round() < 1.0
            || (q_factor * 32.0).round() > 255.0
        {
            return Err("Q factor must be between 0.031 and 7.969".to_string());
        }
        let q_raw = (q_factor * 32.0).round().clamp(1.0, 255.0) as u16;
        let gain_raw = ((gain_db / 0.05).round() as i64 + 120).clamp(0, 240);
        params.push((frequency >> 8) as u8);
        params.push((frequency & 0xff) as u8);
        params.push(q_raw as u8);
        params.push((gain_raw >> 8) as u8);
        params.push((gain_raw & 0xff) as u8);
    }
    Ok(params)
}

pub(super) fn build_g522_parametric_eq_params(
    input: &[crate::models::ParametricEqBand],
) -> Result<Vec<u8>, String> {
    if input.len() > 10 {
        return Err("Device only supports up to 10 equalizer bands".to_string());
    }
    let mut bands = G522_PRESETS[0].bands;
    for (slot, band) in bands.iter_mut().zip(input.iter()) {
        if band.filter_type != "peaking" {
            return Err("This headset only supports peaking EQ bands".to_string());
        }
        if !band.frequency.is_finite() || !(20.0..=20000.0).contains(&band.frequency) {
            return Err("Frequency must be between 20 Hz and 20000 Hz".to_string());
        }
        *slot = (band.frequency.round() as u16, band.gain, band.q_factor);
    }
    build_g522_eq_params(&bands)
}

// --- tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn eq_write_requires_matching_device_readback() {
        let requested = parse_eq_bands(&[128, 1, 0, 80, 4, 2]).unwrap();
        let old = parse_eq_bands(&[128, 1, 0, 80, 5, 2]).unwrap();
        assert!(verify_eq(&requested, || Ok(old.clone())).is_err());
        let mut replies = [old, requested.clone()].into_iter();
        assert!(verify_eq(&requested, || Ok(replies.next().unwrap())).is_ok());
        assert!(verify_eq(&requested, || Err("offline".into())).is_err());
    }

    #[test]
    fn eq_write_uses_selector_from_live_readback() {
        for selector in [0x80, 0] {
            let (slot, bands) = parse_onboard_eq(&[selector, 1, 0, 80, 4, 2]).unwrap();
            assert_eq!(
                build_onboard_eq_payload(slot, &bands)[..6],
                [selector, 1, 0, 80, 4, 2]
            );
        }
        assert!(parse_onboard_eq(&[]).is_err());
    }

    #[test]
    fn eq_readback_requires_every_reported_band() {
        let bands = parse_eq_bands(&[128, 2, 0, 80, 5, 2, 0, 240, 253, 2]).unwrap();
        assert_eq!((bands[0].frequency, bands[0].gain_db), (80, 5));
        assert_eq!((bands[1].frequency, bands[1].gain_db), (240, -3));
        assert!(parse_eq_bands(&[128, 2, 0, 80, 5, 2]).is_err());
    }

    #[test]
    fn parses_centurion_battery_replies() {
        let available = parse_centurion_battery(&[94, 0x00, 0x00]).unwrap();
        assert_eq!(available.level, 94);
        assert_eq!(available.status, BATTERY_AVAILABLE);

        for state in [1u8, 2] {
            let charging = parse_centurion_battery(&[64, 0x00, state]).unwrap();
            assert_eq!(charging.status, BATTERY_CHARGING);
        }

        // State 3 (legacy-only charging marker) is not charging for Centurion.
        assert_eq!(
            parse_centurion_battery(&[64, 0x00, 0x03]).unwrap().status,
            BATTERY_AVAILABLE
        );
        assert!(parse_centurion_battery(&[]).is_err());
        assert!(parse_centurion_battery(&[101, 0x00, 0x00]).is_err());
    }

    #[test]
    fn centurion_frames_round_trip() {
        let payload = [0x04, 0x11, 0x64];
        let frame = build_centurion_frame(&payload, 0x00, CENTURION_PREFIX_51);
        assert_eq!(frame[0], 0x51);
        assert_eq!(frame[1], 4);
        assert_eq!(
            extract_centurion_payload(&frame, CENTURION_PREFIX_51).unwrap(),
            payload
        );

        // 50 23 prefix and fragment flags survive the round trip.
        let frame = build_centurion_frame(&[0xaa, 0xbb], 0x03, CENTURION_PREFIX_5023);
        assert_eq!(&frame[..2], &[0x50, 0x23]);
        assert_eq!(frame[2], 3);
        assert_eq!(frame[3], 0x03);
        assert_eq!(
            extract_centurion_payload(&frame, CENTURION_PREFIX_5023).unwrap(),
            [0xaa, 0xbb]
        );

        assert!(extract_centurion_payload(&frame, CENTURION_PREFIX_51).is_err());
        assert!(extract_centurion_payload(&[0x51, 0x00, 0x00], CENTURION_PREFIX_51).is_err());
    }

    #[test]
    fn parses_bridge_responses() {
        // [0, bridge, function_sw, ?, 0, sub_feature, payload...]
        let reply = [0x00, 0x03, 0x10, 0x00, 0x00, 0x05, 0xaa, 0xbb];
        assert!(is_bridge_response_for(&reply, 0x05));
        assert!(!is_bridge_response_for(&reply, 0x06));
        assert_eq!(parse_bridge_response(&reply).unwrap(), [0xbb]);

        let rejected = [0x00, 0x03, 0x10, 0x00, 0x00, 0xff, 0x05, 0x00];
        assert!(is_bridge_response_for(&rejected, 0x05));
        assert!(parse_bridge_response(&rejected).is_err());
        assert!(parse_bridge_response(&[0x00, 0x03]).is_err());
    }

    #[test]
    fn g522_eq_parameters_match_upstream_encoding() {
        let params = build_g522_eq_params(&G522_PRESETS[0].bands).unwrap();
        assert_eq!(params.len(), 3 + 10 * 5);
        assert_eq!(&params[..3], &[0x00, 0x00, 0x00]);
        // 20 Hz, Q = 22/32 -> 0x16, 0 dB -> 0x0078.
        assert_eq!(&params[3..8], &[0x00, 0x14, 0x16, 0x00, 0x78]);
        // 20000 Hz = 0x4e20 on the last band.
        assert_eq!(&params[3 + 9 * 5..3 + 9 * 5 + 2], &[0x4e, 0x20]);

        // Bass boost clamps the 250 Hz Q of 1.0 to 32 and +1.0 dB to 0x008c.
        let params = build_g522_eq_params(&G522_PRESETS[1].bands).unwrap();
        assert_eq!(
            &params[3 + 3 * 5..3 + 3 * 5 + 5],
            &[0x00, 0xfa, 0x20, 0x00, 0x8c]
        );
    }

    #[test]
    fn g522_parametric_eq_accepts_partial_bands_and_rejects_non_peaking() {
        let bands = vec![crate::models::ParametricEqBand {
            frequency: 250.0,
            gain: 1.0,
            q_factor: 1.0,
            filter_type: "peaking".to_string(),
        }];
        let params = build_g522_parametric_eq_params(&bands).unwrap();
        assert_eq!(&params[3..8], &[0x00, 0xfa, 0x20, 0x00, 0x8c]);

        let invalid = vec![crate::models::ParametricEqBand {
            frequency: 250.0,
            gain: 0.0,
            q_factor: 1.0,
            filter_type: "lowShelf".to_string(),
        }];
        assert!(build_g522_parametric_eq_params(&invalid).is_err());
    }
}
