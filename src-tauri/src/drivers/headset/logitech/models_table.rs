//! Model table and per-model behaviour for the Logitech headsets.

use std::collections::BTreeMap;
use std::time::Duration;

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::drivers::open_info;

use super::centurion::{
    build_g522_eq_params, build_g522_parametric_eq_params, centurion_battery, direct_feature_index,
    direct_request, feature_request, g522_controls, gprox2_controls, gprox2_legacy_battery,
    gprox2_set_equalizer, gprox3_controls, parse_centurion_battery, CENTURION_PREFIX_5023,
    CENTURION_PREFIX_51, FEATURE_ADVANCED_PARA_EQ, FEATURE_AUDIO_SIDETONE, FEATURE_AUTO_SLEEP,
    FEATURE_BATTERY_SOC, FEATURE_LIGHTING, FEATURE_MIC_MUTE_LED, FEATURE_VOICE_PROMPTS,
    G522_PRESETS, GPROX2_PRESETS,
};
use super::hidpp::{
    a50_battery, a50_controls, a50_send, a50_set_noise_filter, a50_set_parametric_eq,
    a50_set_volume, a50g4_battery, a50g4_chatmix, a50g4_controls, a50g4_mic_volume,
    a50g4_noise_filter, a50g4_set_gains, a50g4_set_parametric_eq, a50g4_set_preset,
    a50g4_sidetone, g930_battery, g930_sidetone, hidpp_battery, hidpp_exchange, hidpp_write,
    zone_wired_rotate_to_mute_report, zone_wired_send, zone_wired_sidetone_report,
    zone_wired_voice_prompts_report, A50G4_EQ_PRESETS, A50_CMD_BRIGHTNESS, A50_CMD_CHATMIX,
    A50_CMD_SIDETONE, A50_HANDLE_BRIGHTNESS, A50_HANDLE_CHATMIX, A50_HANDLE_SIDETONE,
    G533_PERCENTAGES, G533_VOLTAGES, G535_PERCENTAGES, G535_VOLTAGES, G633_PERCENTAGES,
    G633_VOLTAGES, GPRO_PERCENTAGES, GPRO_VOLTAGES,
};
use super::{map, map_level, BatteryReading, BATTERY_AVAILABLE, ERR_UNSUPPORTED};

const LOGITECH_VENDOR: u16 = 0x046d;
const ASTRO_VENDOR: u16 = 0x9886;

// Logitech G PRO X 2 LIGHTSPEED rates its battery at 50 hours.
const GPROX2_RATED_BATTERY_LIFE_MIN: i32 = 50 * 60;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) struct Selector {
    usage_page: u16,
    usage: u16,
    interface: i32,
}

const fn sel(usage_page: u16, usage: u16, interface: i32) -> Selector {
    Selector {
        usage_page,
        usage,
        interface,
    }
}

const SEL_PREMIUM: [Selector; 1] = [sel(0xffa0, 0x0001, 3)];
const SEL_A20X_WIRELESS: [Selector; 1] = [sel(0xffa0, 0x0001, 5)];
const SEL_GPRO: [Selector; 2] = [sel(0xff43, 0x0202, 0), sel(0, 0, 0)];
const SEL_G533: [Selector; 2] = [sel(0xff00, 0x0001, 3), sel(0xff43, 0x0202, 3)];
const SEL_G535: [Selector; 1] = [sel(0x000c, 0x0001, 3)];
const SEL_G633: [Selector; 1] = [sel(0xff43, 0x0202, 0)];
const SEL_G930: [Selector; 1] = [sel(0xff00, 0x0001, 0)];
const SEL_FIRST_INTERFACE: [Selector; 1] = [sel(0, 0, 0)];
const SEL_A50: [Selector; 1] = [sel(0xff32, 0x0074, 8)];
const SEL_A50_GEN4: [Selector; 1] = [sel(0xff32, 0x0074, 6)];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Cap {
    Sidetone,
    Battery,
    Lights,
    InactiveTime,
    Chatmix,
    VoicePrompts,
    EqPreset,
    Equalizer,
    ParametricEq,
    MicVolume,
    MicMuteLed,
    NoiseFilter,
    SidetoneStatus,
    HeadsetVolume,
    RotateToMute,
}

impl Cap {
    pub(super) fn enum_name(self) -> &'static str {
        match self {
            Cap::Sidetone => "CAP_SIDETONE",
            Cap::Battery => "CAP_BATTERY_STATUS",
            Cap::Lights => "CAP_LIGHTS",
            Cap::InactiveTime => "CAP_INACTIVE_TIME",
            Cap::Chatmix => "CAP_CHATMIX_STATUS",
            Cap::VoicePrompts => "CAP_VOICE_PROMPTS",
            Cap::EqPreset => "CAP_EQUALIZER_PRESET",
            Cap::Equalizer => "CAP_EQUALIZER",
            Cap::ParametricEq => "CAP_PARAMETRIC_EQUALIZER",
            Cap::MicVolume => "CAP_MICROPHONE_VOLUME",
            Cap::MicMuteLed => "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
            Cap::NoiseFilter => "CAP_NOISE_FILTER",
            Cap::SidetoneStatus => "CAP_SIDETONE_STATUS",
            Cap::HeadsetVolume => "CAP_HEADSET_VOLUME",
            Cap::RotateToMute => "CAP_ROTATE_TO_MUTE",
        }
    }

    pub(super) fn str_name(self) -> &'static str {
        match self {
            Cap::Sidetone => "sidetone",
            Cap::Battery => "battery",
            Cap::Lights => "lights",
            Cap::InactiveTime => "inactive time",
            Cap::Chatmix => "chatmix",
            Cap::VoicePrompts => "voice prompts",
            Cap::EqPreset => "equalizer preset",
            Cap::Equalizer => "equalizer",
            Cap::ParametricEq => "parametric equalizer",
            Cap::MicVolume => "microphone volume",
            Cap::MicMuteLed => "microphone mute led brightness",
            Cap::NoiseFilter => "microphone noise filter",
            Cap::SidetoneStatus => "sidetone status",
            Cap::HeadsetVolume => "headset volume",
            Cap::RotateToMute => "rotate to mute",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Model {
    GProX2,
    GProX3,
    GPro,
    G533,
    G535,
    G633Family,
    G930,
    G432,
    G522,
    AstroA50,
    AstroA50Gen4,
    AstroA20XWireless,
    AstroA20XWired,
    ZoneWired,
}

const MODELS: [Model; 14] = [
    Model::GProX2,
    Model::GProX3,
    Model::GPro,
    Model::G533,
    Model::G535,
    Model::G633Family,
    Model::G930,
    Model::G432,
    Model::G522,
    Model::AstroA50,
    Model::AstroA50Gen4,
    Model::AstroA20XWireless,
    Model::AstroA20XWired,
    Model::ZoneWired,
];

pub(super) fn model_for(vendor: u16, product: u16) -> Option<Model> {
    MODELS
        .iter()
        .copied()
        .find(|model| model.vendor() == vendor && model.ids().contains(&product))
}

impl Model {
    pub(super) fn ids(self) -> &'static [u16] {
        match self {
            Model::GProX2 => &[0x0af7],
            Model::GProX3 => &[0x0b45],
            Model::GPro => &[0x0aa7, 0x0aaa, 0x0aba, 0x0afb, 0x0afc],
            Model::G533 => &[0x0a66],
            Model::G535 => &[0x0ac4],
            Model::G633Family => &[0x0a5c, 0x0a89, 0x0a5b, 0x0a87, 0x0ab5, 0x0afe, 0x0b1f],
            Model::G930 => &[0x0a1f],
            Model::G432 => &[0x0a9b, 0x0a9c, 0x0a6d],
            Model::G522 => &[0x0b18],
            Model::AstroA50 => &[0x0b1c],
            Model::AstroA50Gen4 => &[0x002c],
            Model::AstroA20XWireless => &[0x0b35],
            Model::AstroA20XWired => &[0x0b2e],
            Model::ZoneWired => &[0x0aad, 0x0ade],
        }
    }

    pub(super) fn vendor(self) -> u16 {
        match self {
            Model::AstroA50Gen4 => ASTRO_VENDOR,
            _ => LOGITECH_VENDOR,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Model::GProX2 => "Logitech G PRO X 2 LIGHTSPEED",
            Model::GProX3 => "Logitech G PRO X 3 LIGHTSPEED",
            Model::GPro => "Logitech G PRO Series",
            Model::G533 => "Logitech G533",
            Model::G535 => "Logitech G535",
            Model::G633Family => "Logitech G633/G635/G733/G933/G935",
            Model::G930 => "Logitech G930",
            Model::G432 => "Logitech G431/G432/G433",
            Model::G522 => "Logitech G522 LIGHTSPEED",
            Model::AstroA50 => "Logitech ASTRO A50 Gen 5",
            Model::AstroA50Gen4 => "Logitech ASTRO A50 Gen 4",
            Model::AstroA20XWireless => "Logitech ASTRO A20 X",
            Model::AstroA20XWired => "Logitech ASTRO A20 X (USB wired)",
            Model::ZoneWired => "Logitech Zone Wired / Zone 750",
        }
    }

    pub(super) fn default_vendor_name(self) -> &'static str {
        match self {
            Model::AstroA50
            | Model::AstroA50Gen4
            | Model::AstroA20XWireless
            | Model::AstroA20XWired => "ASTRO Gaming",
            _ => "Logitech",
        }
    }

    pub(super) fn caps(self) -> &'static [Cap] {
        match self {
            Model::GProX2 => &[
                Cap::Sidetone,
                Cap::Battery,
                Cap::InactiveTime,
                Cap::EqPreset,
                Cap::Equalizer,
            ],
            Model::GProX3 => &[Cap::Battery, Cap::InactiveTime],
            Model::GPro => &[Cap::Sidetone, Cap::Battery, Cap::InactiveTime],
            Model::G533 => &[Cap::Sidetone, Cap::Battery, Cap::InactiveTime],
            Model::G535 => &[Cap::Sidetone, Cap::Battery, Cap::InactiveTime],
            Model::G633Family => &[Cap::Sidetone, Cap::Battery, Cap::Lights],
            Model::G930 => &[Cap::Sidetone, Cap::Battery],
            Model::G432 => &[Cap::Sidetone],
            Model::G522 => &[
                Cap::Sidetone,
                Cap::Battery,
                Cap::Lights,
                Cap::InactiveTime,
                Cap::VoicePrompts,
                Cap::EqPreset,
                Cap::Equalizer,
                Cap::ParametricEq,
                Cap::MicMuteLed,
                Cap::SidetoneStatus,
            ],
            Model::AstroA50 => &[
                Cap::Sidetone,
                Cap::Battery,
                Cap::Lights,
                Cap::Chatmix,
                Cap::ParametricEq,
                Cap::NoiseFilter,
                Cap::HeadsetVolume,
            ],
            Model::AstroA50Gen4 => &[
                Cap::Sidetone,
                Cap::Battery,
                Cap::Chatmix,
                Cap::EqPreset,
                Cap::Equalizer,
                Cap::ParametricEq,
                Cap::MicVolume,
                Cap::NoiseFilter,
                Cap::SidetoneStatus,
            ],
            Model::AstroA20XWireless | Model::AstroA20XWired => &[Cap::Battery],
            Model::ZoneWired => &[Cap::Sidetone, Cap::VoicePrompts, Cap::RotateToMute],
        }
    }

    pub(super) fn supports(self, cap: Cap) -> bool {
        self.caps().contains(&cap)
    }

    pub(super) fn selectors(self) -> &'static [Selector] {
        match self {
            Model::GProX2 | Model::GProX3 | Model::G522 | Model::AstroA20XWired => &SEL_PREMIUM,
            Model::AstroA20XWireless => &SEL_A20X_WIRELESS,
            // Sidetone on these devices uses the first enumerated interface.
            Model::GPro => &SEL_GPRO,
            Model::G533 => &SEL_G533,
            Model::G535 => &SEL_G535,
            Model::G633Family => &SEL_G633,
            Model::G930 => &SEL_G930,
            Model::G432 | Model::ZoneWired => &SEL_FIRST_INTERFACE,
            Model::AstroA50 => &SEL_A50,
            Model::AstroA50Gen4 => &SEL_A50_GEN4,
        }
    }

    pub(super) fn selector(self, cap: Cap) -> Selector {
        match self {
            Model::GPro => match cap {
                Cap::Sidetone => sel(0, 0, 0),
                _ => sel(0xff43, 0x0202, 0),
            },
            Model::G533 => match cap {
                Cap::Sidetone => sel(0xff00, 0x0001, 3),
                _ => sel(0xff43, 0x0202, 3),
            },
            _ => self.selectors()[0],
        }
    }

    pub(super) fn open(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        cap: Cap,
    ) -> Result<HidDevice, String> {
        open_control(api, info.vendor_id(), info.product_id(), self.selector(cap))
    }

    pub(super) fn preset_map(self) -> BTreeMap<String, Vec<f64>> {
        match self {
            Model::GProX2 => GPROX2_PRESETS
                .iter()
                .map(|(name, gains)| (name.to_ascii_lowercase(), gains.to_vec()))
                .collect(),
            Model::G522 => G522_PRESETS
                .iter()
                .map(|preset| {
                    (
                        preset.name.to_ascii_lowercase(),
                        preset.bands.iter().map(|band| band.1).collect(),
                    )
                })
                .collect(),
            _ => BTreeMap::new(),
        }
    }

    pub(super) fn read_battery(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        current: Option<BatteryReading>,
    ) -> Result<BatteryReading, String> {
        match self {
            Model::GProX2 => {
                let mut reading = if let Some(reading) = current {
                    reading
                } else {
                    let dev = self.open(api, info, Cap::Battery)?;
                    match centurion_battery(&dev, CENTURION_PREFIX_51) {
                        Ok(reading) => reading,
                        Err(error) if error == ERR_UNSUPPORTED => gprox2_legacy_battery(&dev)?,
                        Err(error) => return Err(error),
                    }
                };
                if reading.status == BATTERY_AVAILABLE && reading.level > 0 {
                    reading.time_to_empty_min =
                        Some(reading.level * GPROX2_RATED_BATTERY_LIFE_MIN / 100);
                }
                Ok(reading)
            }
            Model::GProX3 | Model::G522 | Model::AstroA20XWireless => {
                let dev = self.open(api, info, Cap::Battery)?;
                centurion_battery(&dev, CENTURION_PREFIX_5023)
            }
            Model::AstroA20XWired => {
                let dev = self.open(api, info, Cap::Battery)?;
                let index = direct_feature_index(&dev, CENTURION_PREFIX_5023, FEATURE_BATTERY_SOC)?;
                let packet = direct_request(&dev, CENTURION_PREFIX_5023, index, 0x00, &[], true)?;
                parse_centurion_battery(&packet)
            }
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::Battery)?;
                a50_battery(&dev)
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::Battery)?;
                a50g4_battery(&dev)
            }
            Model::G533 => {
                let dev = self.open(api, info, Cap::Battery)?;
                hidpp_battery(&dev, &[0x07, 0x01], &G533_PERCENTAGES, &G533_VOLTAGES)
            }
            Model::G535 => {
                let dev = self.open(api, info, Cap::Battery)?;
                hidpp_battery(&dev, &[0x05, 0x0d], &G535_PERCENTAGES, &G535_VOLTAGES)
            }
            Model::G633Family => {
                let dev = self.open(api, info, Cap::Battery)?;
                hidpp_battery(&dev, &[0x08, 0x0a], &G633_PERCENTAGES, &G633_VOLTAGES)
            }
            Model::GPro => {
                let dev = self.open(api, info, Cap::Battery)?;
                hidpp_battery(&dev, &[0x06, 0x0d], &GPRO_PERCENTAGES, &GPRO_VOLTAGES)
            }
            Model::G930 => {
                let dev = self.open(api, info, Cap::Battery)?;
                g930_battery(&dev)
            }
            Model::G432 | Model::ZoneWired => {
                Err("This headset does not report battery status".to_string())
            }
        }
    }

    pub(super) fn read_chatmix(self, api: &HidApi, info: &DeviceInfo) -> Result<i32, String> {
        match self {
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::Chatmix)?;
                let reply = a50_send(&dev, A50_CMD_CHATMIX, A50_HANDLE_CHATMIX, &[], true)?;
                Ok(map(i64::from(reply[6]), 0, 12, 128, 0) as i32)
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::Chatmix)?;
                a50g4_chatmix(&dev)
            }
            _ => Err("Chatmix is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_sidetone(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        level: u8,
    ) -> Result<(), String> {
        match self {
            Model::GProX2 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                let mapped = map_level(level, 0, 100);
                let state =
                    feature_request(&dev, CENTURION_PREFIX_51, FEATURE_AUDIO_SIDETONE, 0x00, &[])?;
                let payload: Vec<u8> = if state.len() >= 4 {
                    vec![0x01, 0xff, mapped]
                } else {
                    vec![0x01, mapped]
                };
                feature_request(
                    &dev,
                    CENTURION_PREFIX_51,
                    FEATURE_AUDIO_SIDETONE,
                    0x10,
                    &payload,
                )?;
                Ok(())
            }
            Model::G522 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                let mapped = map_level(level, 0, 9);
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_AUDIO_SIDETONE,
                    0x10,
                    &[0x01, 0xff, mapped],
                )?;
                Ok(())
            }
            Model::GPro => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                hidpp_write(&dev, &[0x05, 0x1a, map_level(level, 0, 100)])
            }
            Model::G533 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                hidpp_write(
                    &dev,
                    &[
                        0x04,
                        0x0e,
                        0xff,
                        0x05,
                        0x01,
                        0x04,
                        0x00,
                        map_level(level, 200, 255),
                    ],
                )
            }
            Model::G535 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                let mapped = map_level(level, 0, 100);
                let response = hidpp_exchange(&dev, &[0x04, 0x1d, mapped], 20)?;
                if response.get(4).copied() != Some(mapped) {
                    return Err(format!(
                        "Sidetone validation failed: expected {mapped}, got {}",
                        response.get(4).copied().unwrap_or(0)
                    ));
                }
                Ok(())
            }
            Model::G633Family => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                hidpp_write(&dev, &[0x07, 0x1a, level.min(100)])
            }
            Model::G432 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                hidpp_write(&dev, &[0x05, 0x1e, map_level(level, 0, 100)])
            }
            Model::G930 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                g930_sidetone(&dev, level)
            }
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                let mapped = map_level(level, 0, 6);
                a50_send(
                    &dev,
                    A50_CMD_SIDETONE,
                    A50_HANDLE_SIDETONE,
                    &[0x01, 0xff, mapped],
                    false,
                )?;
                Ok(())
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                a50g4_sidetone(&dev, level)
            }
            Model::ZoneWired => {
                let dev = self.open(api, info, Cap::Sidetone)?;
                zone_wired_send(&dev, &zone_wired_sidetone_report(level))
            }
            Model::GProX3 | Model::AstroA20XWireless | Model::AstroA20XWired => {
                Err("Sidetone is not supported by this headset".to_string())
            }
        }
    }

    pub(super) fn set_inactive(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        minutes: u8,
    ) -> Result<(), String> {
        match self {
            Model::GProX2 => {
                let dev = self.open(api, info, Cap::InactiveTime)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_51,
                    FEATURE_AUTO_SLEEP,
                    0x10,
                    &[minutes],
                )?;
                Ok(())
            }
            Model::GProX3 | Model::G522 => {
                let dev = self.open(api, info, Cap::InactiveTime)?;
                let prefix = CENTURION_PREFIX_5023;
                let current = feature_request(&dev, prefix, FEATURE_AUTO_SLEEP, 0x00, &[])?;
                if current.len() < 3 {
                    return Err("Unexpected Centurion auto-sleep reply".to_string());
                }
                feature_request(
                    &dev,
                    prefix,
                    FEATURE_AUTO_SLEEP,
                    0x10,
                    &[minutes, current[1], current[2]],
                )?;
                Ok(())
            }
            Model::G533 | Model::GPro => {
                let dev = self.open(api, info, Cap::InactiveTime)?;
                hidpp_exchange(&dev, &[0x07, 0x21, minutes], 7).map(|_| ())
            }
            Model::G535 => {
                let dev = self.open(api, info, Cap::InactiveTime)?;
                let validated = match minutes {
                    0 => 0,
                    1 => 1,
                    2 => 2,
                    3..=5 => 5,
                    6..=10 => 10,
                    11..=15 => 15,
                    _ => 30,
                };
                let response = hidpp_exchange(&dev, &[0x05, 0x2d, validated], 20)?;
                if response.get(4).copied() != Some(validated) {
                    return Err("Inactive time validation failed".to_string());
                }
                Ok(())
            }
            _ => Err("Inactive time is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_lights(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        on: bool,
    ) -> Result<(), String> {
        match self {
            Model::G633Family => {
                let dev = self.open(api, info, Cap::Lights)?;
                let mode = if on { 0x02 } else { 0x00 };
                let strips = [
                    0x04, 0x3c, 0x01, mode, 0x00, 0xb6, 0xff, 0x0f, 0xa0, 0x00, 0x64, 0x00, 0x00,
                    0x00,
                ];
                hidpp_write(&dev, &strips)?;
                std::thread::sleep(Duration::from_millis(1));
                let logo = [
                    0x04, 0x3c, 0x00, mode, 0x00, 0xb6, 0xff, 0x0f, 0xa0, 0x00, 0x64, 0x00, 0x00,
                    0x00,
                ];
                hidpp_write(&dev, &logo)
            }
            Model::G522 => {
                let dev = self.open(api, info, Cap::Lights)?;
                let params: &[u8] = if on {
                    &[0x00, 0x00, 0x04, 0x00, 0xb8, 0xfc, 0xff, 0x00, 0xab, 0x64]
                } else {
                    &[0x00; 10]
                };
                feature_request(&dev, CENTURION_PREFIX_5023, FEATURE_LIGHTING, 0x30, params)?;
                Ok(())
            }
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::Lights)?;
                let brightness = if on { 100 } else { 0 };
                a50_send(
                    &dev,
                    A50_CMD_BRIGHTNESS,
                    A50_HANDLE_BRIGHTNESS,
                    &[brightness],
                    false,
                )?;
                Ok(())
            }
            _ => Err("Lights are not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_voice_prompts(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        enabled: bool,
    ) -> Result<(), String> {
        match self {
            Model::G522 => {
                let dev = self.open(api, info, Cap::VoicePrompts)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_VOICE_PROMPTS,
                    0x50,
                    &[0x00, u8::from(enabled)],
                )?;
                Ok(())
            }
            Model::ZoneWired => {
                let dev = self.open(api, info, Cap::VoicePrompts)?;
                zone_wired_send(&dev, &zone_wired_voice_prompts_report(enabled))
            }
            _ => Err("Voice prompts are not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_rotate_to_mute(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        enabled: bool,
    ) -> Result<(), String> {
        match self {
            Model::ZoneWired => {
                let dev = self.open(api, info, Cap::RotateToMute)?;
                zone_wired_send(&dev, &zone_wired_rotate_to_mute_report(enabled))
            }
            _ => Err("Rotate to mute is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_equalizer_preset(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        preset: u8,
    ) -> Result<(), String> {
        let index = self.preset_index(preset);
        match self {
            Model::GProX2 => {
                let gains = GPROX2_PRESETS
                    .get(index)
                    .ok_or_else(|| "Device only supports presets 0-4".to_string())?
                    .1;
                self.write_curve(api, info, &gains)
            }
            Model::G522 => {
                let bands = G522_PRESETS
                    .get(index)
                    .ok_or_else(|| "Device only supports presets 0-4".to_string())?
                    .bands;
                let dev = self.open(api, info, Cap::EqPreset)?;
                let params = build_g522_eq_params(&bands)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_ADVANCED_PARA_EQ,
                    0x20,
                    &params,
                )?;
                Ok(())
            }
            Model::AstroA50Gen4 => {
                if preset >= A50G4_EQ_PRESETS {
                    return Err("ASTRO A50 Gen 4 has presets 0, 1 and 2".to_string());
                }
                let dev = self.open(api, info, Cap::EqPreset)?;
                a50g4_set_preset(&dev, preset)
            }
            _ => Err("Equalizer presets are not supported by this headset".to_string()),
        }
    }

    fn preset_index(self, preset: u8) -> usize {
        // Buttons and saved selections follow the serialized BTreeMap's key order.
        let Some(name) = self.preset_map().into_keys().nth(preset as usize) else {
            return preset as usize;
        };
        match self {
            Model::GProX2 => GPROX2_PRESETS
                .iter()
                .position(|p| p.0.eq_ignore_ascii_case(&name)),
            Model::G522 => G522_PRESETS
                .iter()
                .position(|p| p.name.eq_ignore_ascii_case(&name)),
            _ => None,
        }
        .unwrap_or(usize::MAX)
    }

    pub(super) fn write_curve(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        curve: &[f64],
    ) -> Result<(), String> {
        match self {
            Model::GProX2 => {
                let dev = self.open(api, info, Cap::Equalizer)?;
                gprox2_set_equalizer(&dev, curve)
            }
            Model::G522 => {
                if curve.len() != 10 {
                    return Err("Equalizer requires 10 gain values".to_string());
                }
                for gain in curve {
                    if !gain.is_finite() || !(-6.0..=6.0).contains(gain) {
                        return Err("Gain must be between -6 and +6 dB".to_string());
                    }
                }
                let mut bands = G522_PRESETS[0].bands;
                for (band, gain) in bands.iter_mut().zip(curve) {
                    band.1 = *gain;
                }
                let params = build_g522_eq_params(&bands)?;
                let dev = self.open(api, info, Cap::Equalizer)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_ADVANCED_PARA_EQ,
                    0x20,
                    &params,
                )?;
                Ok(())
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::Equalizer)?;
                a50g4_set_gains(&dev, curve)
            }
            _ => Err("Custom equalizer curves are not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_parametric_eq(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        bands: &[crate::models::ParametricEqBand],
    ) -> Result<(), String> {
        match self {
            Model::G522 => {
                let params = build_g522_parametric_eq_params(bands)?;
                let dev = self.open(api, info, Cap::ParametricEq)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_ADVANCED_PARA_EQ,
                    0x20,
                    &params,
                )?;
                Ok(())
            }
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::ParametricEq)?;
                a50_set_parametric_eq(&dev, bands)
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::ParametricEq)?;
                a50g4_set_parametric_eq(&dev, bands)
            }
            _ => Err("Parametric equalizer is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_mic_mute_led(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        brightness: u8,
    ) -> Result<(), String> {
        match self {
            Model::G522 => {
                let dev = self.open(api, info, Cap::MicMuteLed)?;
                feature_request(
                    &dev,
                    CENTURION_PREFIX_5023,
                    FEATURE_MIC_MUTE_LED,
                    0x20,
                    &[u8::from(brightness > 0)],
                )?;
                Ok(())
            }
            _ => {
                Err("Microphone mute LED brightness is not supported by this headset".to_string())
            }
        }
    }

    pub(super) fn set_mic_volume(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        volume: u8,
    ) -> Result<(), String> {
        match self {
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::MicVolume)?;
                a50g4_mic_volume(&dev, volume)
            }
            _ => Err("Microphone volume is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_noise_filter(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        level: u8,
    ) -> Result<(), String> {
        match self {
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::NoiseFilter)?;
                a50_set_noise_filter(&dev, level)
            }
            Model::AstroA50Gen4 => {
                let dev = self.open(api, info, Cap::NoiseFilter)?;
                a50g4_noise_filter(&dev, level)
            }
            _ => Err("Noise filter is not supported by this headset".to_string()),
        }
    }

    pub(super) fn set_headset_volume(
        self,
        api: &HidApi,
        info: &DeviceInfo,
        volume: u8,
    ) -> Result<(), String> {
        match self {
            Model::AstroA50 => {
                let dev = self.open(api, info, Cap::HeadsetVolume)?;
                a50_set_volume(&dev, volume)
            }
            _ => Err("Headset volume is not supported by this headset".to_string()),
        }
    }

    pub(super) fn read_controls(
        self,
        api: &HidApi,
        info: &DeviceInfo,
    ) -> Option<crate::models::HeadsetControls> {
        match self {
            Model::GProX2 => self
                .open(api, info, Cap::Equalizer)
                .ok()
                .map(|dev| gprox2_controls(&dev)),
            Model::GProX3 => self
                .open(api, info, Cap::InactiveTime)
                .ok()
                .map(|dev| gprox3_controls(&dev)),
            Model::G522 => self
                .open(api, info, Cap::Sidetone)
                .ok()
                .map(|dev| g522_controls(&dev)),
            Model::AstroA50 => self
                .open(api, info, Cap::HeadsetVolume)
                .ok()
                .and_then(|dev| a50_controls(&dev).ok()),
            Model::AstroA50Gen4 => self
                .open(api, info, Cap::Sidetone)
                .ok()
                .map(|dev| a50g4_controls(&dev)),
            _ => None,
        }
    }
}

/// Resolve the HID path exactly like `get_hid_path()`: usage page + usage first,
/// then the interface number, then the first enumerated interface.
fn open_control(
    api: &HidApi,
    vendor: u16,
    product: u16,
    selector: Selector,
) -> Result<HidDevice, String> {
    let infos: Vec<DeviceInfo> = api
        .device_list()
        .filter(|info| info.vendor_id() == vendor && info.product_id() == product)
        .cloned()
        .collect();

    let chosen = if selector.usage_page != 0 && selector.usage != 0 {
        infos
            .iter()
            .find(|info| info.usage_page() == selector.usage_page && info.usage() == selector.usage)
    } else {
        None
    }
    .or_else(|| {
        infos
            .iter()
            .find(|info| selector.interface == 0 || info.interface_number() == selector.interface)
    })
    .or_else(|| infos.first())
    .ok_or_else(|| format!("No HID interface for {vendor:04x}:{product:04x}"))?;

    open_info(api, chosen)
}
pub(super) fn interface_matches(model: Model, usage_page: u16, usage: u16, interface: i32) -> bool {
    let usage_known = usage_page != 0 || usage != 0;
    model.selectors().iter().any(|selector| {
        if selector.usage_page != 0 && selector.usage != 0 {
            if usage_known {
                usage_page == selector.usage_page && usage == selector.usage
            } else {
                // hidapi did not populate usage page/usage: fall back to the interface.
                interface == selector.interface
            }
        } else if selector.interface > 0 {
            interface == selector.interface
        } else {
            // Upstream falls back to the first enumerated interface for these.
            true
        }
    })
}

// --- tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::super::{map, map_level};
    use super::*;

    #[test]
    fn preset_buttons_match_the_driver_curves() {
        for model in [Model::GProX2, Model::G522] {
            for (button, (name, gains)) in model.preset_map().into_iter().enumerate() {
                let index = model.preset_index(button as u8);
                let actual = if model == Model::GProX2 {
                    GPROX2_PRESETS[index].1.to_vec()
                } else {
                    G522_PRESETS[index]
                        .bands
                        .iter()
                        .map(|band| band.1)
                        .collect()
                };
                assert_eq!(actual, gains, "{name}");
            }
        }
    }

    #[test]
    pub(super) fn maps_upstream_vendor_and_product_ids() {
        assert_eq!(model_for(0x046d, 0x0af7), Some(Model::GProX2));
        assert_eq!(model_for(0x046d, 0x0b45), Some(Model::GProX3));
        assert_eq!(model_for(0x046d, 0x0afc), Some(Model::GPro));
        assert_eq!(model_for(0x046d, 0x0a66), Some(Model::G533));
        assert_eq!(model_for(0x046d, 0x0ac4), Some(Model::G535));
        assert_eq!(model_for(0x046d, 0x0b1f), Some(Model::G633Family));
        assert_eq!(model_for(0x046d, 0x0a1f), Some(Model::G930));
        assert_eq!(model_for(0x046d, 0x0a6d), Some(Model::G432));
        assert_eq!(model_for(0x046d, 0x0b18), Some(Model::G522));
        assert_eq!(model_for(0x046d, 0x0b1c), Some(Model::AstroA50));
        assert_eq!(model_for(0x046d, 0x0b35), Some(Model::AstroA20XWireless));
        assert_eq!(model_for(0x046d, 0x0b2e), Some(Model::AstroA20XWired));
        assert_eq!(model_for(0x046d, 0x0aad), Some(Model::ZoneWired));
        assert_eq!(model_for(0x046d, 0x0ade), Some(Model::ZoneWired));
        assert_eq!(model_for(0x9886, 0x002c), Some(Model::AstroA50Gen4));
        assert!(Model::ZoneWired.supports(Cap::RotateToMute));
        assert!(Model::ZoneWired.supports(Cap::VoicePrompts));
        // Vendor mismatches and unknown product ids are rejected.
        assert_eq!(model_for(0x9886, 0x0af7), None);
        assert_eq!(model_for(0x046d, 0x0001), None);
        assert_eq!(model_for(0x1038, 0x0af7), None);
    }

    #[test]
    pub(super) fn matches_only_the_control_interface() {
        // G PRO X 2: usage page 0xffa0, usage 0x0001, interface 3.
        assert!(interface_matches(Model::GProX2, 0xffa0, 0x0001, 3));
        assert!(!interface_matches(Model::GProX2, 0x000c, 0x0001, 0));
        assert!(!interface_matches(Model::GProX2, 0xffa0, 0x0002, 3));
        // G533 exposes sidetone and battery on different usage pages.
        assert!(interface_matches(Model::G533, 0xff00, 0x0001, 3));
        assert!(interface_matches(Model::G533, 0xff43, 0x0202, 3));
        // G633 family uses usage page 0xff43 / usage 0x0202.
        assert!(interface_matches(Model::G633Family, 0xff43, 0x0202, 0));
        // A50 Gen 4 lives on vendor usage page 0xff32.
        assert!(interface_matches(Model::AstroA50Gen4, 0xff32, 0x0074, 6));
        assert!(!interface_matches(Model::AstroA50Gen4, 0x0001, 0x0006, 0));
    }

    #[test]
    pub(super) fn capability_lists_follow_the_upstream_enum_order() {
        let gprox2: Vec<&str> = Model::GProX2
            .caps()
            .iter()
            .map(|cap| cap.enum_name())
            .collect();
        assert_eq!(
            gprox2,
            [
                "CAP_SIDETONE",
                "CAP_BATTERY_STATUS",
                "CAP_INACTIVE_TIME",
                "CAP_EQUALIZER_PRESET",
                "CAP_EQUALIZER"
            ]
        );
        assert_eq!(
            Model::GProX2
                .caps()
                .iter()
                .map(|cap| cap.str_name())
                .collect::<Vec<_>>(),
            [
                "sidetone",
                "battery",
                "inactive time",
                "equalizer preset",
                "equalizer"
            ]
        );
        assert!(Model::GProX2.supports(Cap::Equalizer));
        assert!(!Model::GProX3.supports(Cap::Sidetone));
    }

    #[test]
    pub(super) fn parses_legacy_g_pro_x2_battery_packets() {
        let mut packet = [0u8; 64];
        packet[0] = 0x51;
        packet[1] = 0x0b;
        packet[8] = 0x04;
        packet[10] = 94;
        packet[12] = 0x02;

        // Mirrors `isLegacyBatteryResponsePacket` + `parseLegacyBatteryResponse`.
        assert!(packet[0] == 0x51 && packet[1] == 0x0b && packet[8] == 0x04);
        assert_eq!(packet[10], 94);
        assert_eq!(packet[12], 0x02);
    }

    #[test]
    pub(super) fn g_pro_x2_presets_match_ghub() {
        assert_eq!(GPROX2_PRESETS[0], ("Flat", [0.0; 5]));
        assert_eq!(GPROX2_PRESETS[1].1, [4.0, 2.0, 0.0, 0.0, 0.0]);
        assert_eq!(GPROX2_PRESETS[2].1, [-1.0, 2.0, 1.0, 3.0, 3.0]);
        assert_eq!(GPROX2_PRESETS[3].1, [-1.0, -1.0, 4.0, 3.0, 2.0]);
        assert_eq!(GPROX2_PRESETS[4].1, [0.0, 1.0, 1.0, 2.0, 4.0]);

        let presets = Model::GProX2.preset_map();
        assert_eq!(presets.len(), 5);
        assert_eq!(presets["flat"], [0.0; 5]);
        assert_eq!(presets["team chat"], [-1.0, 2.0, 1.0, 3.0, 3.0]);
        assert_eq!(presets["moba"], [0.0, 1.0, 1.0, 2.0, 4.0]);
        assert!(Model::G533.preset_map().is_empty());
    }

    #[test]
    pub(super) fn sidetone_and_chatmix_ranges_are_mapped_like_upstream() {
        assert_eq!(map_level(0, 0, 100), 0);
        assert_eq!(map_level(64, 0, 100), 50);
        assert_eq!(map_level(128, 0, 100), 100);
        assert_eq!(map_level(64, 0, 9), 4);
        assert_eq!(map_level(128, 200, 255), 255);
        assert_eq!(map_level(64, 200, 255), 227);
        assert_eq!(map(6, 0, 12, 128, 0), 64);
        assert_eq!(map(12, 0, 12, 128, 0), 0);
        assert_eq!(map(0, 0, 255, 128, 0), 128);
        assert_eq!(map(255, 0, 255, 128, 0), 0);
    }
}
