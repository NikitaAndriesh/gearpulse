//! Nova families (Nova 3/3P/5/7 and the Arctis GameBuds).

use hidapi::HidDevice;

use crate::models::{HeadsetControls, ParametricEqBand};

use super::models_table::{
    preset_curve, BatteryProtocol, EqualizerSpec, Family, Model, BAND_FREQUENCIES,
    CAP_BATTERY_STATUS, CAP_BT_CALL_VOLUME, CAP_BT_WHEN_POWERED_ON, CAP_CHATMIX_STATUS,
    CAP_EQUALIZER, CAP_EQUALIZER_PRESET, CAP_INACTIVE_TIME, CAP_MICROPHONE_MUTE_LED_BRIGHTNESS,
    CAP_MICROPHONE_VOLUME, CAP_PARAMETRIC_EQUALIZER, CAP_SIDETONE, CAP_SIDETONE_STATUS,
    CAP_VOLUME_LIMITER,
};
use super::{map, sidetone_quartile, sidetone_to_discrete, write_cmd, DEVICE_TIMEOUT_MS};

const NOVA5_SIDETONE_LEVELS: [u8; 11] = [0, 16, 27, 38, 49, 60, 71, 82, 93, 104, 128];
const NOVA7_SIDETONE_LEVELS: [u8; 4] = [0, 43, 85, 128];
const NOVA_EQ_FREQ_DISABLED: f64 = 20001.0;

pub(super) const fn nova3(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova 3",
        family: Family::Nova3,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x04,
        caps: CAP_SIDETONE
            | CAP_EQUALIZER_PRESET
            | CAP_EQUALIZER
            | CAP_MICROPHONE_MUTE_LED_BRIGHTNESS
            | CAP_MICROPHONE_VOLUME,
        battery: BatteryProtocol::None,
        equalizer: Some(EqualizerSpec::Nova3),
    }
}

pub(super) const fn nova3p(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova 3P Wireless",
        family: Family::Nova3P,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: CAP_SIDETONE
            | CAP_INACTIVE_TIME
            | CAP_MICROPHONE_VOLUME
            | CAP_BATTERY_STATUS
            | CAP_EQUALIZER
            | CAP_EQUALIZER_PRESET
            | CAP_PARAMETRIC_EQUALIZER,
        battery: BatteryProtocol::Status {
            min_len: 5,
            offline_index: 1,
            offline_value: 0x02,
            charging_index: 4,
            charging_values: &[0x01],
            level_index: 3,
            level_max: 100,
        },
        equalizer: Some(EqualizerSpec::Nova3P),
    }
}

pub(super) const fn nova5(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova (5/5X)",
        family: Family::Nova5,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: CAP_SIDETONE
            | CAP_BATTERY_STATUS
            | CAP_CHATMIX_STATUS
            | CAP_MICROPHONE_MUTE_LED_BRIGHTNESS
            | CAP_MICROPHONE_VOLUME
            | CAP_INACTIVE_TIME
            | CAP_VOLUME_LIMITER
            | CAP_EQUALIZER_PRESET
            | CAP_EQUALIZER
            | CAP_PARAMETRIC_EQUALIZER
            | CAP_SIDETONE_STATUS,
        battery: BatteryProtocol::Status {
            min_len: 16,
            offline_index: 1,
            offline_value: 0x02,
            charging_index: 4,
            charging_values: &[0x01],
            level_index: 3,
            level_max: 100,
        },
        equalizer: Some(EqualizerSpec::Nova5),
    }
}

pub(super) const NOVA7_CAPS: u32 = CAP_SIDETONE
    | CAP_BATTERY_STATUS
    | CAP_CHATMIX_STATUS
    | CAP_INACTIVE_TIME
    | CAP_EQUALIZER
    | CAP_EQUALIZER_PRESET
    | CAP_MICROPHONE_MUTE_LED_BRIGHTNESS
    | CAP_MICROPHONE_VOLUME
    | CAP_VOLUME_LIMITER
    | CAP_BT_WHEN_POWERED_ON
    | CAP_BT_CALL_VOLUME;

pub(super) const fn nova7(pid: u16, discrete_battery: bool, sidetone_status: bool) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova 7",
        family: Family::Nova7,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: if sidetone_status {
            NOVA7_CAPS | CAP_SIDETONE_STATUS
        } else {
            NOVA7_CAPS
        },
        battery: BatteryProtocol::Status {
            min_len: 4,
            offline_index: 3,
            offline_value: 0x00,
            charging_index: 3,
            charging_values: &[0x01, 0x02],
            level_index: 2,
            level_max: if discrete_battery { 4 } else { 100 },
        },
        equalizer: Some(EqualizerSpec::Nova7),
    }
}

pub(super) const fn nova7p(pid: u16, discrete_battery: bool) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova 7P",
        family: Family::Nova7,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        // The Nova 7P's dial is sidetone-only and chatmix is a fixed 64.
        caps: CAP_BATTERY_STATUS
            | CAP_INACTIVE_TIME
            | CAP_EQUALIZER
            | CAP_EQUALIZER_PRESET
            | CAP_MICROPHONE_MUTE_LED_BRIGHTNESS
            | CAP_MICROPHONE_VOLUME
            | CAP_VOLUME_LIMITER
            | CAP_BT_WHEN_POWERED_ON
            | CAP_BT_CALL_VOLUME,
        battery: BatteryProtocol::Status {
            min_len: 4,
            offline_index: 3,
            offline_value: 0x00,
            charging_index: 3,
            charging_values: &[0x01, 0x02],
            level_index: 2,
            level_max: if discrete_battery { 4 } else { 100 },
        },
        equalizer: Some(EqualizerSpec::Nova7),
    }
}

pub(super) const fn gamebuds(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis GameBuds",
        family: Family::GameBuds,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: CAP_BATTERY_STATUS,
        battery: BatteryProtocol::GameBuds,
        equalizer: None,
    }
}

pub(super) const fn nova_pro_omni(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova Pro Omni",
        family: Family::NovaProOmni,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: CAP_SIDETONE | CAP_BATTERY_STATUS,
        battery: BatteryProtocol::NovaProOmni,
        equalizer: None,
    }
}

// --- writers ---------------------------------------------------------

pub(super) fn save_state(device: &HidDevice, model: &Model) -> Result<(), String> {
    let family = model.family;
    match family {
        Family::Nova3 => write_cmd(device, family, &[0x06, 0x09]),
        Family::Nova5 => {
            write_cmd(device, family, &[0x00, 0x09])?;
            write_cmd(device, family, &[0x00, 0x35, 0x01])
        }
        Family::Nova3P | Family::Nova7 => write_cmd(device, family, &[0x00, 0x09]),
        Family::GameBuds => Ok(()),
        _ => Ok(()),
    }
}

pub(super) fn set_sidetone(device: &HidDevice, model: &Model, level: u8) -> Result<(), String> {
    match model.family {
        Family::Nova3 => {
            let mapped = sidetone_quartile(level);
            write_cmd(device, model.family, &[0x06, 0x39, mapped])?;
            save_state(device, model)
        }
        Family::Nova3P => {
            let mapped = map(i32::from(level), 0, 128, 0, 0x0a) as u8;
            write_cmd(device, model.family, &[0x00, 0x39, mapped])?;
            save_state(device, model)
        }
        Family::Nova5 => {
            let mapped = sidetone_to_discrete::<11>(level);
            write_cmd(device, model.family, &[0x00, 0x39, mapped])?;
            save_state(device, model)
        }
        Family::Nova7 => {
            let mapped = sidetone_to_discrete::<4>(level);
            write_cmd(device, model.family, &[0x00, 0x39, mapped])?;
            // Only the Nova 7 Gen 2 write is verified to persist upstream.
            if model.pid == 0x227e {
                write_cmd(device, model.family, &[0x00, 0x09])?;
            }
            Ok(())
        }
        Family::NovaProOmni => {
            let mapped = (map(i32::from(level), 0, 128, 0, 10) as u8).min(10);
            let enable = u8::from(mapped > 0);
            write_cmd(device, model.family, &[0x01, 0x38, enable, mapped])
        }
        _ => Err(format!("{} does not support sidetone", model.name)),
    }
}

pub(super) fn set_inactive_time(
    device: &HidDevice,
    model: &Model,
    minutes: u8,
) -> Result<(), String> {
    match model.family {
        Family::Nova3P => {
            let minutes = match minutes {
                90..=u8::MAX => 90,
                75..=89 => 75,
                60..=74 => 60,
                45..=59 => 45,
                30..=44 => 30,
                15..=29 => 15,
                10..=14 => 10,
                5..=9 => 5,
                1..=4 => 1,
                0 => 0,
            };
            write_cmd(device, model.family, &[0x00, 0xa3, minutes])?;
            save_state(device, model)
        }
        Family::Nova5 | Family::Nova7 => {
            // Nova 5/7 store the value without a save command.
            write_cmd(device, model.family, &[0x00, 0xa3, minutes])
        }
        _ => Err(format!("{} does not support inactive time", model.name)),
    }
}

pub(super) fn set_lights(device: &HidDevice, model: &Model, on: bool) -> Result<(), String> {
    let _ = (device, on);
    Err(format!("{} does not support lights", model.name))
}

pub(super) fn set_equalizer_preset(
    device: &HidDevice,
    model: &Model,
    preset: u8,
) -> Result<(), String> {
    let spec = model
        .equalizer
        .ok_or_else(|| format!("{} does not support equalizer presets", model.name))?;

    match spec {
        EqualizerSpec::Nova3 => {
            let bands: &[u8; 6] = match preset {
                0 => &[0x14, 0x14, 0x14, 0x14, 0x14, 0x14],
                1 => &[0x1c, 0x19, 0x11, 0x14, 0x14, 0x14],
                2 => &[0x1a, 0x17, 0x0f, 0x12, 0x17, 0x1a],
                3 => &[0x0c, 0x0d, 0x11, 0x18, 0x1c, 0x14],
                _ => return Err("Device only supports presets 0-3".to_string()),
            };
            let mut command = [0u8; 8];
            command[0] = 0x06;
            command[1] = 0x33;
            command[2..].copy_from_slice(bands);
            write_cmd(device, model.family, &command)?;
            save_state(device, model)
        }
        EqualizerSpec::Nova3P | EqualizerSpec::Nova5 | EqualizerSpec::Nova7 => {
            let curve = preset_curve(spec, preset)
                .ok_or_else(|| "Device only supports presets 0-3".to_string())?;
            set_equalizer(device, model, curve)
        }
        _ => Err(format!("{} does not support equalizer presets", model.name)),
    }
}

pub(super) fn set_equalizer(
    device: &HidDevice,
    model: &Model,
    curve: &[f64],
) -> Result<(), String> {
    let spec = model
        .equalizer
        .ok_or_else(|| format!("{} does not support equalizer", model.name))?;
    super::validate_curve(spec, curve)?;

    match spec {
        EqualizerSpec::Nova3 => {
            let mut command = [0u8; super::NOVA_PACKET_SIZE];
            command[0] = 0x06;
            command[1] = 0x33;
            for (index, gain) in curve.iter().enumerate() {
                command[index + 2] = (20.0 + 2.0 * gain) as u8;
            }
            // Upstream does not save after this command.
            write_cmd(device, model.family, &command)
        }
        EqualizerSpec::Nova3P => {
            let mut command = [0u8; super::NOVA_PACKET_SIZE];
            command[0] = 0x00;
            command[1] = 0x33;
            for (index, gain) in curve.iter().enumerate() {
                let offset = 2 + 6 * index;
                let frequency = BAND_FREQUENCIES[index];
                command[offset] = (frequency & 0xff) as u8;
                command[offset + 1] = (frequency >> 8) as u8;
                command[offset + 2] = 0x01; // peaking
                command[offset + 3] = super::encode_gain(*gain);
                command[offset + 4] = 0x86; // Q 1.414 * 1000 = 0x0586, little-endian
                command[offset + 5] = 0x05;
            }
            write_cmd(device, model.family, &command)?;
            save_state(device, model)
        }
        EqualizerSpec::Nova5 => {
            let mut command = [0u8; super::NOVA_PACKET_SIZE];
            command[0] = 0x00;
            command[1] = 0x33;
            for (index, gain) in curve.iter().enumerate() {
                let raw_gain = (20.0 + 2.0 * gain) as u8;
                let offset = 2 + 6 * index;
                let frequency = BAND_FREQUENCIES[index];
                command[offset] = (frequency & 0xff) as u8;
                command[offset + 1] = (frequency >> 8) as u8;
                command[offset + 2] = if raw_gain == 20 {
                    0x01
                } else if index == 0 {
                    0x04
                } else if index == curve.len() - 1 {
                    0x05
                } else {
                    0x01
                };
                command[offset + 3] = raw_gain;
                command[offset + 4] = 0x86;
                command[offset + 5] = 0x05;
            }
            write_cmd(device, model.family, &command)?;
            save_state(device, model)
        }
        EqualizerSpec::Nova7 => {
            let mut command = [0u8; super::NOVA_PACKET_SIZE];
            command[0] = 0x00;
            command[1] = 0x33;
            // Nova 7 adds the dB value once (no doubling) on a 0x14 baseline.
            for (index, gain) in curve.iter().enumerate() {
                command[index + 2] = (20.0 + gain) as u8;
            }
            command[12] = 0x00;
            write_cmd(device, model.family, &command)
        }
        _ => Err(format!("{} does not support equalizer", model.name)),
    }
}

fn filter_type_byte(filter_type: &str, allow_notch: bool) -> Result<u8, String> {
    match filter_type {
        "peaking" => Ok(1),
        "lowPass" => Ok(2),
        "highPass" => Ok(3),
        "lowShelf" => Ok(4),
        "highShelf" => Ok(5),
        "notch" if allow_notch => Ok(6),
        "notch" => Err("This headset does not support notch EQ filters".to_string()),
        _ => Err(format!("Unsupported EQ filter type: {filter_type}")),
    }
}

pub(super) fn build_nova_parametric_eq_packet(
    family: Family,
    bands: &[ParametricEqBand],
) -> Result<[u8; super::NOVA_PACKET_SIZE], String> {
    if bands.len() > 10 {
        return Err("Device only supports up to 10 equalizer bands".to_string());
    }
    let is_nova3p = family == Family::Nova3P;
    if !matches!(family, Family::Nova3P | Family::Nova5) {
        return Err("Parametric equalizer is not supported by this headset".to_string());
    }
    let (gain_min, gain_max) = if is_nova3p {
        (-12.0, 12.0)
    } else {
        (-10.0, 10.0)
    };

    let mut data = [0u8; super::NOVA_PACKET_SIZE];
    data[0] = 0x00;
    data[1] = 0x33;

    for (index, band) in bands.iter().enumerate() {
        let disabled = (band.frequency - NOVA_EQ_FREQ_DISABLED).abs() < f64::EPSILON;
        if !disabled
            && (!band.frequency.is_finite() || !(20.0..=20000.0).contains(&band.frequency))
        {
            return Err("Frequency must be between 20 and 20000 Hz".to_string());
        }
        if !band.q_factor.is_finite() || !(0.2..=10.0).contains(&band.q_factor) {
            return Err("Q-factor must be between 0.2 and 10.0".to_string());
        }
        if !band.gain.is_finite() || !(gain_min..=gain_max).contains(&band.gain) {
            return Err(format!(
                "Gain must be between {gain_min} and {gain_max} dB"
            ));
        }
        let filter_byte = filter_type_byte(&band.filter_type, is_nova3p)?;
        let freq = band.frequency as u16;
        let q = (band.q_factor * 1000.0) as u16;
        let gain_byte = if is_nova3p {
            super::encode_gain(band.gain)
        } else {
            ((band.gain + 10.0) * 2.0) as u8
        };

        let offset = 2 + 6 * index;
        data[offset] = (freq & 0xff) as u8;
        data[offset + 1] = (freq >> 8) as u8;
        data[offset + 2] = filter_byte;
        data[offset + 3] = gain_byte;
        data[offset + 4] = (q & 0xff) as u8;
        data[offset + 5] = (q >> 8) as u8;
    }

    for index in bands.len()..10 {
        let freq = NOVA_EQ_FREQ_DISABLED as u16;
        let offset = 2 + 6 * index;
        data[offset] = (freq & 0xff) as u8;
        data[offset + 1] = (freq >> 8) as u8;
        data[offset + 2] = 0x01;
        data[offset + 3] = if is_nova3p { 0 } else { 20 };
        data[offset + 4] = 0x86;
        data[offset + 5] = 0x05;
    }

    Ok(data)
}

pub(super) fn set_parametric_equalizer(
    device: &HidDevice,
    model: &Model,
    bands: &[ParametricEqBand],
) -> Result<(), String> {
    let data = build_nova_parametric_eq_packet(model.family, bands)?;
    write_cmd(device, model.family, &data)?;
    save_state(device, model)
}

pub(super) fn mic_mute_led_command(family: Family, brightness: u8) -> Result<[u8; 3], String> {
    if brightness > 3 {
        return Err("Brightness must be between 0 and 3".to_string());
    }
    match family {
        Family::Nova3 => Ok([0x06, 0xae, brightness]),
        Family::Nova5 => {
            let mapped = match brightness {
                2 => 0x04,
                3 => 0x0a,
                other => other,
            };
            Ok([0x00, 0xae, mapped])
        }
        Family::Nova7 => Ok([0x00, 0xae, brightness]),
        _ => Err("Microphone mute LED brightness is not supported by this headset".to_string()),
    }
}

pub(super) fn set_mic_mute_led(
    device: &HidDevice,
    model: &Model,
    brightness: u8,
) -> Result<(), String> {
    let cmd = mic_mute_led_command(model.family, brightness)?;
    write_cmd(device, model.family, &cmd)?;
    if matches!(model.family, Family::Nova3 | Family::Nova5) {
        save_state(device, model)?;
    }
    Ok(())
}

pub(super) fn mic_volume_command(family: Family, volume: u8) -> Result<[u8; 3], String> {
    match family {
        Family::Nova3 => Ok([0x06, 0x37, sidetone_to_discrete::<11>(volume)]),
        Family::Nova3P => Ok([0x00, 0x37, map(i32::from(volume), 0, 128, 0, 0x0f) as u8]),
        Family::Nova5 => Ok([0x00, 0x37, (volume / 8).min(15)]),
        Family::Nova7 => Ok([0x00, 0x37, (volume / 16).min(7)]),
        _ => Err("Microphone volume is not supported by this headset".to_string()),
    }
}

pub(super) fn set_mic_volume(
    device: &HidDevice,
    model: &Model,
    volume: u8,
) -> Result<(), String> {
    let cmd = mic_volume_command(model.family, volume)?;
    write_cmd(device, model.family, &cmd)?;
    if matches!(model.family, Family::Nova3 | Family::Nova3P | Family::Nova5) {
        save_state(device, model)?;
    }
    Ok(())
}

pub(super) fn set_volume_limiter(
    device: &HidDevice,
    model: &Model,
    enabled: bool,
) -> Result<(), String> {
    let value = u8::from(enabled);
    match model.family {
        Family::Nova5 => {
            write_cmd(device, model.family, &[0x00, 0x27, value])?;
            save_state(device, model)
        }
        Family::Nova7 => write_cmd(device, model.family, &[0x00, 0x3a, value]),
        _ => Err(format!("{} does not support volume limiter", model.name)),
    }
}

pub(super) fn set_bt_when_powered_on(
    device: &HidDevice,
    model: &Model,
    enabled: bool,
) -> Result<(), String> {
    match model.family {
        Family::Nova7 => {
            write_cmd(device, model.family, &[0x00, 0xb2, u8::from(enabled)])?;
            // Exact command from steelseries_arctis_nova_7.hpp line 409.
            write_cmd(device, model.family, &[0x06, 0x09])
        }
        _ => Err(format!(
            "{} does not support Bluetooth power-on setting",
            model.name
        )),
    }
}

pub(super) fn set_bt_call_volume(
    device: &HidDevice,
    model: &Model,
    volume: u8,
) -> Result<(), String> {
    if volume > 2 {
        return Err("Bluetooth call volume mode must be 0, 1, or 2".to_string());
    }
    match model.family {
        Family::Nova7 => write_cmd(device, model.family, &[0x00, 0xb3, volume]),
        _ => Err(format!(
            "{} does not support Bluetooth call volume",
            model.name
        )),
    }
}

fn read_audio_settings(device: &HidDevice, family: Family) -> Result<([u8; super::NOVA_PACKET_SIZE], usize), String> {
    write_cmd(device, family, &[0x00, 0x20])?;
    for _ in 0..8 {
        let mut response = [0u8; super::NOVA_PACKET_SIZE];
        let read = device
            .read_timeout(&mut response, DEVICE_TIMEOUT_MS)
            .map_err(|error| format!("HID read failed: {error}"))?;
        if read == 0 {
            return Err("No SteelSeries settings response received".to_string());
        }
        if response[0] == 0xb0 {
            continue;
        }
        if response[0] != 0x20 {
            return Err("Unexpected SteelSeries settings response".to_string());
        }
        return Ok((response, read));
    }
    Err("No SteelSeries settings response received".to_string())
}

pub(super) fn read_controls(device: &HidDevice, model: &Model) -> Option<HeadsetControls> {
    match model.family {
        Family::Nova5 => {
            let (data, len) = read_audio_settings(device, model.family).ok()?;
            if len < 63 {
                return None;
            }
            let sidetone = NOVA5_SIDETONE_LEVELS.get(usize::from(data[62])).copied()?;
            Some(HeadsetControls {
                readable_caps: vec!["CAP_SIDETONE".to_string()],
                sidetone: Some(sidetone),
                ..Default::default()
            })
        }
        Family::Nova7 if model.pid == 0x227e => {
            let (data, len) = read_audio_settings(device, model.family).ok()?;
            if len < 4 {
                return None;
            }
            let sidetone = NOVA7_SIDETONE_LEVELS.get(usize::from(data[2])).copied()?;
            Some(HeadsetControls {
                readable_caps: vec!["CAP_SIDETONE".to_string()],
                sidetone: Some(sidetone),
                ..Default::default()
            })
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nova_commands_match_upstream_payloads() {
        assert_eq!(mic_mute_led_command(Family::Nova3, 3).unwrap(), [0x06, 0xae, 3]);
        assert_eq!(mic_mute_led_command(Family::Nova5, 2).unwrap(), [0x00, 0xae, 0x04]);
        assert_eq!(mic_mute_led_command(Family::Nova5, 3).unwrap(), [0x00, 0xae, 0x0a]);
        assert!(mic_mute_led_command(Family::Nova7, 4).is_err());

        assert_eq!(mic_volume_command(Family::Nova3P, 128).unwrap(), [0x00, 0x37, 0x0f]);
        assert_eq!(mic_volume_command(Family::Nova5, 128).unwrap(), [0x00, 0x37, 15]);
        assert_eq!(mic_volume_command(Family::Nova7, 128).unwrap(), [0x00, 0x37, 7]);

        let bands = vec![ParametricEqBand {
            frequency: 1000.0,
            gain: -2.0,
            q_factor: 1.5,
            filter_type: "peaking".to_string(),
        }];
        let p3 = build_nova_parametric_eq_packet(Family::Nova3P, &bands).unwrap();
        // Band 0: freq=1000 LE (e8 03), peaking (01), -2.0 dB two's complement (-20 = 0xec), Q=1500 LE (dc 05)
        assert_eq!(&p3[0..8], &[0x00, 0x33, 0xe8, 0x03, 0x01, 0xec, 0xdc, 0x05]);
        // Band 1 disabled: freq=20001 LE (21 4e), gain=0, Q=1414 LE (86 05)
        assert_eq!(&p3[8..14], &[0x21, 0x4e, 0x01, 0x00, 0x86, 0x05]);

        let p5 = build_nova_parametric_eq_packet(Family::Nova5, &bands).unwrap();
        // Nova 5: gain=(-2 + 10)*2 = 16
        assert_eq!(&p5[0..8], &[0x00, 0x33, 0xe8, 0x03, 0x01, 16, 0xdc, 0x05]);

        let notch = vec![ParametricEqBand {
            frequency: 1000.0,
            gain: 0.0,
            q_factor: 2.0,
            filter_type: "notch".to_string(),
        }];
        assert!(build_nova_parametric_eq_packet(Family::Nova3P, &notch).is_ok());
        assert!(build_nova_parametric_eq_packet(Family::Nova5, &notch).is_err());
    }
}
