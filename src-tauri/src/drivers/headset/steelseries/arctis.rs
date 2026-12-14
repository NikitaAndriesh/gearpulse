//! Legacy Arctis families (Arctis 1/7/9, Pro Wireless, Nova Pro, Arctis 7+).

use hidapi::HidDevice;

use super::models_table::{
    BatteryProtocol, EqualizerSpec, Family, Model, StatusByte, CAP_BATTERY_STATUS,
    CAP_CHATMIX_STATUS, CAP_EQUALIZER, CAP_EQUALIZER_PRESET, CAP_INACTIVE_TIME, CAP_LIGHTS,
    CAP_SIDETONE,
};
use super::{map, sidetone_quartile, write_cmd};

// --- per-family constructors -------------------------------------------------

pub(super) const fn arctis1(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis (1/7X/7P) Wireless",
        family: Family::LegacyArctis1,
        usage_page: 0xff43,
        usage: 0x202,
        interface: 0x03,
        caps: CAP_SIDETONE | CAP_BATTERY_STATUS | CAP_INACTIVE_TIME,
        battery: BatteryProtocol::Direct {
            request: [0x06, 0x12],
            response_len: 8,
            level_index: 3,
            status: Some(StatusByte {
                index: 2,
                offline: 0x01,
                charging: 0xff,
            }),
            level_min: 0,
            level_max: 100,
        },
        equalizer: None,
    }
}

pub(super) const fn arctis7(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis (7/Pro)",
        family: Family::LegacyArctis7,
        usage_page: 0xff43,
        usage: 0x202,
        interface: 0x05,
        caps: CAP_SIDETONE
            | CAP_BATTERY_STATUS
            | CAP_INACTIVE_TIME
            | CAP_CHATMIX_STATUS
            | CAP_LIGHTS,
        battery: BatteryProtocol::Direct {
            request: [0x06, 0x18],
            response_len: 8,
            level_index: 2,
            status: None,
            level_min: 0,
            level_max: 100,
        },
        equalizer: None,
    }
}

pub(super) const fn arctis9(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis 9",
        family: Family::LegacyArctis9,
        usage_page: 0,
        usage: 0,
        interface: 0,
        caps: CAP_SIDETONE | CAP_BATTERY_STATUS | CAP_INACTIVE_TIME | CAP_CHATMIX_STATUS,
        battery: BatteryProtocol::Direct {
            request: [0x00, 0x20],
            response_len: 12,
            level_index: 3,
            status: Some(StatusByte {
                index: 4,
                offline: 0xff,
                charging: 0x01,
            }),
            level_min: 0x64,
            level_max: 0x9a,
        },
        equalizer: None,
    }
}

pub(super) const fn pro_wireless(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Pro Wireless",
        family: Family::LegacyProWireless,
        usage_page: 0,
        usage: 0,
        interface: 0,
        caps: CAP_SIDETONE | CAP_BATTERY_STATUS | CAP_INACTIVE_TIME,
        battery: BatteryProtocol::ProWireless,
        equalizer: None,
    }
}

pub(super) const fn nova_pro(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis Nova Pro Wireless",
        family: Family::LegacyNovaPro,
        usage_page: 0,
        usage: 0,
        interface: 0x04,
        caps: CAP_SIDETONE
            | CAP_BATTERY_STATUS
            | CAP_LIGHTS
            | CAP_INACTIVE_TIME
            | CAP_EQUALIZER
            | CAP_EQUALIZER_PRESET,
        battery: BatteryProtocol::NovaPro,
        equalizer: Some(EqualizerSpec::NovaPro),
    }
}

pub(super) const fn arctis7plus(pid: u16) -> Model {
    Model {
        pid,
        name: "SteelSeries Arctis 7+",
        family: Family::Arctis7Plus,
        usage_page: 0xffc0,
        usage: 0x1,
        interface: 0x03,
        caps: CAP_SIDETONE
            | CAP_BATTERY_STATUS
            | CAP_CHATMIX_STATUS
            | CAP_INACTIVE_TIME
            | CAP_EQUALIZER
            | CAP_EQUALIZER_PRESET,
        battery: BatteryProtocol::Status {
            min_len: 4,
            offline_index: 1,
            offline_value: 0x01,
            charging_index: 3,
            charging_values: &[0x01],
            level_index: 2,
            level_max: 4,
        },
        equalizer: Some(EqualizerSpec::Arctis7Plus),
    }
}

// --- writers ---------------------------------------------------------

pub(super) fn save_state(device: &HidDevice, model: &Model) -> Result<(), String> {
    let family = model.family;
    match family {
        Family::LegacyArctis1 | Family::LegacyArctis7 | Family::LegacyNovaPro => {
            write_cmd(device, family, &[0x06, 0x09])
        }
        Family::LegacyArctis9 => write_cmd(device, family, &[0x90, 0x00]),
        Family::LegacyProWireless => write_cmd(device, family, &[0x90, 0xaa]),
        Family::Arctis7Plus => write_cmd(device, family, &[0x00, 0x09]),
        _ => Ok(()),
    }
}

pub(super) fn set_sidetone(device: &HidDevice, model: &Model, level: u8) -> Result<(), String> {
    match model.family {
        Family::LegacyArctis1 | Family::LegacyArctis7 => {
            // 0-18 device levels; a plain 0x35 turns sidetone off.
            if level > 0 {
                let mapped = map(i32::from(level), 0, 128, 0, 0x12) as u8;
                write_cmd(device, model.family, &[0x06, 0x35, 0x01, 0x00, mapped])?;
            } else {
                write_cmd(device, model.family, &[0x06, 0x35])?;
            }
            save_state(device, model)
        }
        Family::LegacyArctis9 => {
            // Exponential scaling, unlike every other legacy device.
            let num = if level > 0 {
                let scaled = map((f64::from(level).log2() * 100.0) as i32, 0, 700, 0, 128);
                map(scaled, 0, 128, 0xc0, 0xfd) as u8
            } else {
                0xc0
            };
            write_cmd(device, model.family, &[0x06, 0x00, num])?;
            save_state(device, model)
        }
        Family::LegacyProWireless => {
            let mapped = map(i32::from(level), 0, 128, 0, 0x09) as u8;
            write_cmd(device, model.family, &[0x39, 0xaa, mapped])?;
            save_state(device, model)
        }
        Family::LegacyNovaPro => {
            let device_level = if level == 0 {
                0
            } else if level <= 42 {
                1
            } else if level <= 85 {
                2
            } else {
                3
            };
            write_cmd(device, model.family, &[0x06, 0x39, device_level])?;
            save_state(device, model)
        }
        Family::Arctis7Plus => {
            let mapped = sidetone_quartile(level);
            write_cmd(device, model.family, &[0x00, 0x39, mapped])?;
            save_state(device, model)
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
        Family::LegacyArctis1 => {
            let minutes = minutes.min(90);
            write_cmd(device, model.family, &[0x06, 0x53, minutes])?;
            save_state(device, model)
        }
        Family::LegacyArctis7 => {
            let minutes = minutes.min(90);
            write_cmd(device, model.family, &[0x06, 0x51, minutes])?;
            save_state(device, model)
        }
        Family::LegacyArctis9 => {
            // Arctis 9 wants seconds, big-endian.
            let seconds = u32::from(minutes) * 60;
            write_cmd(
                device,
                model.family,
                &[0x04, 0x00, (seconds >> 8) as u8, seconds as u8],
            )?;
            save_state(device, model)
        }
        Family::LegacyProWireless => {
            // Ten-minute increments.
            let steps = minutes / 10;
            write_cmd(device, model.family, &[0x3c, 0xaa, steps])?;
            save_state(device, model)
        }
        Family::LegacyNovaPro => {
            // Round to the base station's discrete power-off levels.
            let level = if minutes >= 45 {
                6
            } else if minutes >= 23 {
                5
            } else if minutes >= 13 {
                4
            } else if minutes >= 8 {
                3
            } else if minutes >= 3 {
                2
            } else if minutes > 0 {
                1
            } else {
                0
            };
            write_cmd(device, model.family, &[0x06, 0xc1, level])?;
            save_state(device, model)
        }
        Family::Arctis7Plus => {
            let minutes = minutes.min(90);
            write_cmd(device, model.family, &[0x00, 0xa3, minutes])?;
            save_state(device, model)
        }
        _ => Err(format!("{} does not support inactive time", model.name)),
    }
}

pub(super) fn set_lights(device: &HidDevice, model: &Model, on: bool) -> Result<(), String> {
    match model.family {
        Family::LegacyArctis7 => {
            write_cmd(
                device,
                model.family,
                &[0x06, 0x55, 0x01, if on { 0x02 } else { 0x00 }],
            )?;
            save_state(device, model)
        }
        Family::LegacyNovaPro => {
            // The base station only knows a 1-10 LED strength.
            let led_strength = map(i32::from(u8::from(on)), 0, 1, 1, 10) as u8;
            write_cmd(device, model.family, &[0x06, 0xbf, led_strength])?;
            save_state(device, model)
        }
        _ => Err(format!("{} does not support lights", model.name)),
    }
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
        EqualizerSpec::Arctis7Plus => {
            let bands: &[u8; 10] = match preset {
                0 => &[0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18, 0x18],
                1 => &[0x1f, 0x20, 0x1a, 0x15, 0x15, 0x16, 0x16, 0x16, 0x16, 0x23],
                2 => &[0x1e, 0x1b, 0x15, 0x10, 0x10, 0x13, 0x1b, 0x1e, 0x20, 0x1f],
                3 => &[0x0e, 0x16, 0x11, 0x13, 0x20, 0x24, 0x1f, 0x11, 0x18, 0x11],
                _ => return Err("Device only supports presets 0-3".to_string()),
            };
            let mut command = [0u8; 13];
            command[0] = 0x00;
            command[1] = 0x33;
            command[2..12].copy_from_slice(bands);
            write_cmd(device, model.family, &command)?;
            save_state(device, model)
        }
        EqualizerSpec::NovaPro => {
            // Preset 4 ("custom") is written by the equalizer path itself.
            write_cmd(device, model.family, &[0x06, 0x2e, preset])?;
            save_state(device, model)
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
        EqualizerSpec::Arctis7Plus => {
            let mut command = [0u8; super::NOVA_PACKET_SIZE];
            command[0] = 0x00;
            command[1] = 0x33;
            for (index, gain) in curve.iter().enumerate() {
                command[index + 2] = (24.0 + 2.0 * gain) as u8;
            }
            command[12] = 0x00;
            write_cmd(device, model.family, &command)?;
            save_state(device, model)
        }
        EqualizerSpec::NovaPro => {
            // Equalizer writes land on the custom preset, so select it first.
            write_cmd(device, model.family, &[0x06, 0x2e, 0x04])?;
            let mut command = [0u8; super::LEGACY_PACKET_SIZE];
            command[0] = 0x06;
            command[1] = 0x33;
            for (index, gain) in curve.iter().enumerate() {
                command[index + 2] = (20.0 + 2.0 * gain) as u8;
            }
            write_cmd(device, model.family, &command)
        }
        _ => Err(format!("{} does not support equalizer", model.name)),
    }
}
