//! SteelSeries model table, protocol types and response decoding.

use std::collections::BTreeMap;

use hidapi::{DeviceInfo, HidDevice};

use crate::drivers::{hid_drain, hid_exchange};

use super::arctis::{arctis1, arctis7, arctis7plus, arctis9, nova_pro, pro_wireless};
use super::nova::{
    gamebuds, nova3, nova3p, nova5, nova7, nova7p, nova_pro_omni,
};
use super::{
    chatmix_balanced, chatmix_legacy_arctis7, clamp_percent, map, BATTERY_AVAILABLE,
    BATTERY_CHARGING, DEVICE_TIMEOUT_MS, LEGACY_PACKET_SIZE, NOVA_PACKET_SIZE, STATUS_BUFFER_SIZE,
    VENDOR_STEELSERIES,
};

// Capability bits, numbered exactly like `CAPABILITIES_XLIST` in
// `lib/device.hpp` so the reported arrays keep upstream's order.
pub(super) const CAP_SIDETONE: u32 = 1 << 0;
pub(super) const CAP_BATTERY_STATUS: u32 = 1 << 1;
pub(super) const CAP_LIGHTS: u32 = 1 << 3;
pub(super) const CAP_INACTIVE_TIME: u32 = 1 << 4;
pub(super) const CAP_CHATMIX_STATUS: u32 = 1 << 5;
pub(super) const CAP_EQUALIZER_PRESET: u32 = 1 << 8;
pub(super) const CAP_EQUALIZER: u32 = 1 << 9;
pub(super) const CAP_PARAMETRIC_EQUALIZER: u32 = 1 << 10;
pub(super) const CAP_MICROPHONE_MUTE_LED_BRIGHTNESS: u32 = 1 << 11;
pub(super) const CAP_MICROPHONE_VOLUME: u32 = 1 << 12;
pub(super) const CAP_VOLUME_LIMITER: u32 = 1 << 13;
pub(super) const CAP_BT_WHEN_POWERED_ON: u32 = 1 << 14;
pub(super) const CAP_BT_CALL_VOLUME: u32 = 1 << 15;
pub(super) const CAP_SIDETONE_STATUS: u32 = 1 << 17;

/// `(bit, enum name, human readable name)` in capability-enum order.
const CAPABILITY_TABLE: [(u32, &str, &str); 14] = [
    (CAP_SIDETONE, "CAP_SIDETONE", "sidetone"),
    (CAP_BATTERY_STATUS, "CAP_BATTERY_STATUS", "battery"),
    (CAP_LIGHTS, "CAP_LIGHTS", "lights"),
    (CAP_INACTIVE_TIME, "CAP_INACTIVE_TIME", "inactive time"),
    (CAP_CHATMIX_STATUS, "CAP_CHATMIX_STATUS", "chatmix"),
    (
        CAP_EQUALIZER_PRESET,
        "CAP_EQUALIZER_PRESET",
        "equalizer preset",
    ),
    (CAP_EQUALIZER, "CAP_EQUALIZER", "equalizer"),
    (
        CAP_PARAMETRIC_EQUALIZER,
        "CAP_PARAMETRIC_EQUALIZER",
        "parametric equalizer",
    ),
    (
        CAP_MICROPHONE_MUTE_LED_BRIGHTNESS,
        "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
        "microphone mute led brightness",
    ),
    (
        CAP_MICROPHONE_VOLUME,
        "CAP_MICROPHONE_VOLUME",
        "microphone volume",
    ),
    (CAP_VOLUME_LIMITER, "CAP_VOLUME_LIMITER", "volume limiter"),
    (
        CAP_BT_WHEN_POWERED_ON,
        "CAP_BT_WHEN_POWERED_ON",
        "bluetooth when powered on",
    ),
    (
        CAP_BT_CALL_VOLUME,
        "CAP_BT_CALL_VOLUME",
        "bluetooth call volume",
    ),
    (
        CAP_SIDETONE_STATUS,
        "CAP_SIDETONE_STATUS",
        "sidetone status",
    ),
];

/// Behaviour family; one variant per distinct upstream driver class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Family {
    /// Arctis 1 / 7X / 7P Wireless (`steelseries_arctis_1.hpp`).
    LegacyArctis1,
    /// Arctis 7 / Pro (`steelseries_arctis_7.hpp`).
    LegacyArctis7,
    /// Arctis 9 (`steelseries_arctis_9.hpp`).
    LegacyArctis9,
    /// Arctis Pro Wireless (`steelseries_arctis_pro_wireless.hpp`).
    LegacyProWireless,
    /// Arctis Nova Pro Wireless (`steelseries_arctis_nova_pro_wireless.hpp`).
    LegacyNovaPro,
    /// Arctis Nova 3 (`steelseries_arctis_nova_3.hpp`), feature reports.
    Nova3,
    /// Arctis Nova 3P/3X Wireless (`steelseries_arctis_nova_3p_wireless.hpp`).
    Nova3P,
    /// Arctis Nova 5/5X (`steelseries_arctis_nova_5.hpp`).
    Nova5,
    /// Arctis Nova 7/7X/7P (`steelseries_arctis_nova_7.hpp`, `_7p.hpp`).
    Nova7,
    /// Arctis 7+ (`steelseries_arctis_7_plus.hpp`).
    Arctis7Plus,
    /// Arctis GameBuds (`steelseries_arctis_gamebuds.hpp`).
    GameBuds,
    /// Arctis Nova Pro Omni GameHub (`steelseries_arctis_nova_pro_omni.hpp`).
    NovaProOmni,
}

impl Family {
    pub(super) fn packet_size(self) -> usize {
        match self {
            Family::LegacyArctis1
            | Family::LegacyArctis7
            | Family::LegacyArctis9
            | Family::LegacyProWireless
            | Family::LegacyNovaPro => LEGACY_PACKET_SIZE,
            _ => NOVA_PACKET_SIZE,
        }
    }

    /// The Nova 3 family is the only one driven through feature reports.
    pub(super) fn uses_feature_reports(self) -> bool {
        matches!(self, Family::Nova3)
    }
}

/// Status byte layout used by `requestBatteryDirect`.
#[derive(Clone, Copy, Debug)]
pub(super) struct StatusByte {
    pub(super) index: usize,
    pub(super) offline: u8,
    pub(super) charging: u8,
}

/// How a model reports battery and how its packets are decoded.
#[derive(Clone, Copy, Debug)]
pub(super) enum BatteryProtocol {
    /// No battery capability on this collection (Arctis Nova 3).
    None,
    /// `requestBatteryDirect`: one request, direct percentage or 0..N range.
    Direct {
        request: [u8; 2],
        response_len: usize,
        level_index: usize,
        status: Option<StatusByte>,
        level_min: u8,
        level_max: u8,
    },
    /// Nova status report (0x00 0xb0) carrying level and status bytes.
    Status {
        min_len: usize,
        offline_index: usize,
        offline_value: u8,
        charging_index: usize,
        charging_values: &'static [u8],
        level_index: usize,
        level_max: u8,
    },
    /// Arctis Pro Wireless: status packet first, then a 0..4 battery packet.
    ProWireless,
    /// Arctis Nova Pro Wireless: 128-byte status report, battery at byte 6.
    NovaPro,
    /// Arctis GameBuds: per-bud battery inside the status report.
    GameBuds,
    /// Arctis Nova Pro Omni GameHub: 0x01 0xb0 frame skipping 0x07 unsolicited reports.
    NovaProOmni,
}

impl BatteryProtocol {
    /// Decode an already-read response.
    ///
    /// `Ok(None)` means the headset itself is offline (the dongle answered),
    /// `Err` means the response was too short to decode.
    pub(super) fn decode(&self, response: &[u8]) -> Result<Option<BatteryReading>, String> {
        match *self {
            BatteryProtocol::None => Ok(None),
            BatteryProtocol::Direct {
                level_index,
                status,
                level_min,
                level_max,
                ..
            } => {
                let mut charging = false;
                if let Some(StatusByte {
                    index,
                    offline,
                    charging: charging_value,
                }) = status
                {
                    let value = byte(response, index)
                        .ok_or_else(|| "Battery response too short".to_string())?;
                    if value == offline {
                        return Ok(None);
                    }
                    charging = value == charging_value;
                }
                let raw = byte(response, level_index)
                    .ok_or_else(|| "Battery response too short".to_string())?;
                let level = clamp_percent(map(
                    i32::from(raw),
                    i32::from(level_min),
                    i32::from(level_max),
                    0,
                    100,
                ));
                Ok(Some(BatteryReading {
                    level,
                    status: if charging {
                        BATTERY_CHARGING
                    } else {
                        BATTERY_AVAILABLE
                    },
                    // Upstream estimates ~12 hours of runtime for direct batteries.
                    time_to_empty_min: if !charging && level > 0 {
                        Some(level * 720 / 100)
                    } else {
                        None
                    },
                }))
            }
            BatteryProtocol::Status {
                min_len,
                offline_index,
                offline_value,
                charging_index,
                charging_values,
                level_index,
                level_max,
            } => {
                if response.len() < min_len {
                    return Err("SteelSeries battery response too short".to_string());
                }
                if byte(response, offline_index) == Some(offline_value) {
                    return Ok(None);
                }
                let raw = byte(response, level_index)
                    .ok_or_else(|| "Battery response too short".to_string())?;
                let charging =
                    byte(response, charging_index).is_some_and(|v| charging_values.contains(&v));
                Ok(Some(BatteryReading {
                    level: clamp_percent(map(i32::from(raw), 0, i32::from(level_max), 0, 100)),
                    status: if charging {
                        BATTERY_CHARGING
                    } else {
                        BATTERY_AVAILABLE
                    },
                    time_to_empty_min: None,
                }))
            }
            BatteryProtocol::ProWireless => {
                // The caller has already checked the separate status packet.
                let raw =
                    byte(response, 0).ok_or_else(|| "Battery response too short".to_string())?;
                Ok(Some(BatteryReading {
                    level: clamp_percent(map(i32::from(raw), 0, 4, 0, 100)),
                    status: BATTERY_AVAILABLE,
                    time_to_empty_min: None,
                }))
            }
            BatteryProtocol::NovaPro => {
                if response.len() < 16 {
                    return Err("SteelSeries battery response too short".to_string());
                }
                let status = byte(response, 15).unwrap_or(0);
                if status == 0x01 {
                    return Ok(None);
                }
                let raw =
                    byte(response, 6).ok_or_else(|| "Battery response too short".to_string())?;
                Ok(Some(BatteryReading {
                    level: clamp_percent(map(i32::from(raw), 0, 8, 0, 100)),
                    status: if status == 0x02 {
                        BATTERY_CHARGING
                    } else {
                        BATTERY_AVAILABLE
                    },
                    time_to_empty_min: None,
                }))
            }
            BatteryProtocol::GameBuds => {
                if response.len() <= 6 {
                    return Err("Battery status response too short".to_string());
                }
                // Docked buds report 0%; only buds out of the case count.
                let mut level: Option<u8> = None;
                if response[3] == 0x03 {
                    level = Some(response[5]);
                }
                if response[4] == 0x03 {
                    let right = response[6];
                    level = Some(level.map_or(right, |left| left.min(right)));
                }
                match level {
                    None => Ok(None),
                    Some(level) => Ok(Some(BatteryReading {
                        level: i32::from(level.min(100)),
                        status: BATTERY_AVAILABLE,
                        time_to_empty_min: None,
                    })),
                }
            }
            BatteryProtocol::NovaProOmni => {
                if response.len() < 16 {
                    return Err("SteelSeries Nova Pro Omni battery response too short".to_string());
                }
                let status = byte(response, 15).unwrap_or(0);
                if status == 0x01 {
                    return Ok(None);
                }
                let level =
                    byte(response, 6).ok_or_else(|| "Battery response too short".to_string())?;
                if level > 100 {
                    return Err("Invalid SteelSeries Nova Pro Omni battery level".to_string());
                }
                Ok(Some(BatteryReading {
                    level: i32::from(level),
                    status: if status == 0x02 {
                        BATTERY_CHARGING
                    } else {
                        BATTERY_AVAILABLE
                    },
                    time_to_empty_min: None,
                }))
            }
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct BatteryReading {
    pub(super) level: i32,
    pub(super) status: &'static str,
    pub(super) time_to_empty_min: Option<i32>,
}

/// Equalizer layouts; band counts and ranges match upstream `EqualizerInfo`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum EqualizerSpec {
    /// 10 bands, -12..+12 dB, raw = 0x18 + 2 dB.
    Arctis7Plus,
    /// 6 bands, -6..+6 dB, raw = 0x14 + 2 dB, feature reports.
    Nova3,
    /// 10 bands, -12..+12 dB, 6-byte bands with two's-complement gain.
    Nova3P,
    /// 10 bands, -10..+10 dB, raw = 20 + 2 dB with gain flags.
    Nova5,
    /// 10 bands, -10..+10 dB, raw = 0x14 + dB (no doubling, upstream quirk).
    Nova7,
    /// 10 bands, -10..+10 dB, custom preset 4 then raw = 0x14 + 2 dB.
    NovaPro,
}

impl EqualizerSpec {
    pub(super) fn limits(self) -> (usize, f64, f64) {
        match self {
            EqualizerSpec::Nova3 => (6, -6.0, 6.0),
            EqualizerSpec::Arctis7Plus | EqualizerSpec::Nova3P => (10, -12.0, 12.0),
            EqualizerSpec::Nova5 | EqualizerSpec::Nova7 | EqualizerSpec::NovaPro => {
                (10, -10.0, 10.0)
            }
        }
    }
}

/// One supported product ID and everything the driver needs to talk to it.
pub(super) struct Model {
    pub(super) pid: u16,
    pub(super) name: &'static str,
    pub(super) family: Family,
    pub(super) usage_page: u16,
    pub(super) usage: u16,
    pub(super) interface: i32,
    pub(super) caps: u32,
    pub(super) battery: BatteryProtocol,
    pub(super) equalizer: Option<EqualizerSpec>,
}

/// Every product ID from `steelseries_*.hpp`, in upstream order.
pub(super) const MODELS: &[Model] = &[
    // steelseries_arctis_1.hpp
    arctis1(0x12b3),
    arctis1(0x12b6),
    arctis1(0x12d7),
    arctis1(0x12d5),
    // steelseries_arctis_7.hpp
    arctis7(0x1260),
    arctis7(0x12ad),
    arctis7(0x1252),
    arctis7(0x1280),
    // steelseries_arctis_9.hpp
    arctis9(0x12c2),
    arctis9(0x12c4),
    // steelseries_arctis_pro_wireless.hpp
    pro_wireless(0x1290),
    // steelseries_arctis_nova_pro_wireless.hpp
    nova_pro(0x12e0),
    nova_pro(0x12e5),
    // steelseries_arctis_nova_3.hpp
    nova3(0x12ec),
    // steelseries_arctis_nova_3p_wireless.hpp
    nova3p(0x2269),
    nova3p(0x226d),
    // steelseries_arctis_nova_5.hpp
    nova5(0x2232),
    nova5(0x2253),
    // steelseries_arctis_nova_7.hpp (discrete 0-4 battery vs. percentage)
    nova7(0x2202, true, false),
    nova7(0x22a1, false, false),
    nova7(0x227e, false, true),
    nova7(0x2206, true, false),
    nova7(0x2258, false, false),
    nova7(0x229e, false, false),
    nova7(0x22ad, false, false),
    nova7(0x223a, true, false),
    nova7(0x22a9, false, false),
    nova7(0x227a, true, false),
    nova7(0x22a4, true, false),
    nova7(0x22a5, false, false),
    // steelseries_arctis_nova_7p.hpp
    nova7p(0x220a, true),
    nova7p(0x22a7, false),
    nova7p(0x2298, false),
    // steelseries_arctis_7_plus.hpp
    arctis7plus(0x220e),
    arctis7plus(0x2212),
    arctis7plus(0x2216),
    arctis7plus(0x2236),
    // steelseries_arctis_gamebuds.hpp
    gamebuds(0x230a),
    // steelseries_arctis_nova_pro_omni.hpp
    nova_pro_omni(0x2290),
];

/// The HID facts `get_hid_path` uses to pick a collection.
#[derive(Clone, Copy, Debug)]
pub(super) struct Identity {
    pub(super) vendor_id: u16,
    pub(super) product_id: u16,
    pub(super) usage_page: u16,
    pub(super) usage: u16,
    pub(super) interface_number: i32,
}

impl Identity {
    pub(super) fn of(info: &DeviceInfo) -> Self {
        Self {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface_number: info.interface_number(),
        }
    }
}

/// Mirrors `get_hid_path`: the usage page/usage pair is preferred, the
/// interface number is the fallback, and interface 0 means "any".
pub(super) fn model_for_identity(identity: Identity) -> Option<&'static Model> {
    if identity.vendor_id != VENDOR_STEELSERIES {
        return None;
    }
    let model = MODELS.iter().find(|m| m.pid == identity.product_id)?;

    let usage_match = model.usage_page != 0
        && model.usage != 0
        && identity.usage_page == model.usage_page
        && identity.usage == model.usage;
    // interface_id 0 means "first enumerated interface" upstream.
    let interface_match = model.interface == 0
        || identity.interface_number < 0
        || identity.interface_number == model.interface;

    (usage_match || interface_match).then_some(model)
}

pub(super) fn find_model(info: &DeviceInfo) -> Option<&'static Model> {
    model_for_identity(Identity::of(info))
}

// --- reading -----------------------------------------------------------------

fn query(
    device: &HidDevice,
    family: Family,
    request: &[u8],
    response_len: usize,
) -> Result<Vec<u8>, String> {
    hid_drain(device, 4);

    let size = family.packet_size();
    let mut tx = [0u8; NOVA_PACKET_SIZE];
    let len = request.len().min(size);
    tx[..len].copy_from_slice(&request[..len]);
    let mut response = hid_exchange(device, &tx[..size], response_len, DEVICE_TIMEOUT_MS)?;
    // Upstream allocates a zero-filled vector of the response size, so bytes
    // the device did not send read as zero rather than shortening the frame.
    response.resize(response_len, 0);
    Ok(response)
}

fn status_report(device: &HidDevice, family: Family) -> Result<Vec<u8>, String> {
    query(device, family, &[0x00, 0xb0], STATUS_BUFFER_SIZE)
}

pub(super) fn read_battery(
    device: &HidDevice,
    model: &Model,
) -> Result<Option<BatteryReading>, String> {
    match model.battery {
        BatteryProtocol::None => Ok(None),
        BatteryProtocol::Direct {
            request,
            response_len,
            ..
        } => {
            let response = query(device, model.family, &request, response_len)?;
            model.battery.decode(&response)
        }
        BatteryProtocol::Status { .. } | BatteryProtocol::NovaPro | BatteryProtocol::GameBuds => {
            let response = status_report(device, model.family)?;
            model.battery.decode(&response)
        }
        BatteryProtocol::ProWireless => {
            // 0x41 0xaa reports the headset state before the 0x40 0xaa level.
            let status = query(device, model.family, &[0x41, 0xaa], 2)?;
            if byte(&status, 0) == Some(0x02) {
                return Ok(None);
            }
            let level = query(device, model.family, &[0x40, 0xaa], 1)?;
            model.battery.decode(&level)
        }
        BatteryProtocol::NovaProOmni => {
            let mut tx = [0u8; NOVA_PACKET_SIZE];
            tx[0] = 0x01;
            tx[1] = 0xb0;
            device
                .write(&tx)
                .map_err(|error| format!("HID write failed: {error}"))?;

            for _ in 0..16 {
                let mut rx = [0u8; STATUS_BUFFER_SIZE];
                let read = device
                    .read_timeout(&mut rx, DEVICE_TIMEOUT_MS)
                    .map_err(|error| format!("HID read failed: {error}"))?;
                if read == 0 {
                    return Err("No status reply from Nova Pro Omni hub".to_string());
                }
                if read >= 2 && rx[0] == 0x01 && rx[1] == 0xb0 {
                    return model.battery.decode(&rx[..read]);
                }
            }
            Err("No matching 01 B0 status reply from Nova Pro Omni hub".to_string())
        }
    }
}

pub(super) fn read_chatmix(device: &HidDevice, model: &Model) -> Result<Option<i32>, String> {
    match model.family {
        Family::LegacyArctis7 => {
            let response = query(device, model.family, &[0x06, 0x24], 8)?;
            let game =
                byte(&response, 2).ok_or_else(|| "Chatmix response too short".to_string())?;
            let chat =
                byte(&response, 3).ok_or_else(|| "Chatmix response too short".to_string())?;
            Ok(Some(chatmix_legacy_arctis7(game, chat)))
        }
        Family::LegacyArctis9 => {
            let response = query(device, model.family, &[0x00, 0x20], 12)?;
            let game =
                byte(&response, 9).ok_or_else(|| "Chatmix response too short".to_string())?;
            let chat =
                byte(&response, 10).ok_or_else(|| "Chatmix response too short".to_string())?;
            Ok(Some(chatmix_balanced(game, chat, 19)))
        }
        Family::Nova7 | Family::Arctis7Plus => {
            let response = status_report(device, model.family)?;
            if response.len() < 6 {
                return Err("SteelSeries chatmix response too short".to_string());
            }
            Ok(Some(chatmix_balanced(response[4], response[5], 100)))
        }
        Family::Nova5 => {
            let response = status_report(device, model.family)?;
            if response.len() < 7 {
                return Err("SteelSeries chatmix response too short".to_string());
            }
            Ok(Some(chatmix_balanced(response[5], response[6], 100)))
        }
        _ => Ok(None),
    }
}

fn byte(response: &[u8], index: usize) -> Option<u8> {
    response.get(index).copied()
}

pub(super) const EQUALIZER_PRESETS_COUNT: u8 = 4;
pub(super) const BAND_FREQUENCIES: [u16; 10] =
    [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];

pub(super) const PRESET_FLAT: &[f64] = &[0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0];
pub(super) const PRESET_BASS: &[f64] = &[3.5, 5.5, 4.0, 1.0, -1.5, -1.5, -1.0, -1.0, -1.0, -1.0];
pub(super) const PRESET_FOCUS: &[f64] = &[-5.0, -3.5, -1.0, -3.5, -2.5, 4.0, 6.0, -3.5, 0.0, 0.0];
pub(super) const PRESET_SMILEY: &[f64] = &[3.0, 3.5, 1.5, -1.5, -4.0, -4.0, -2.5, 1.5, 3.0, 4.0];

pub(super) fn preset_curve(spec: EqualizerSpec, preset: u8) -> Option<&'static [f64]> {
    if preset >= EQUALIZER_PRESETS_COUNT {
        return None;
    }
    match spec {
        // The Arctis 7+ has its own raw tables and never takes a dB curve.
        EqualizerSpec::Arctis7Plus | EqualizerSpec::Nova3 => None,
        EqualizerSpec::Nova3P | EqualizerSpec::Nova5 | EqualizerSpec::Nova7 => Some(match preset {
            0 => PRESET_FLAT,
            1 => PRESET_BASS,
            2 => PRESET_FOCUS,
            _ => PRESET_SMILEY,
        }),
        EqualizerSpec::NovaPro => None,
    }
}

pub(super) fn equalizer_presets(spec: EqualizerSpec) -> BTreeMap<String, Vec<f64>> {
    let mut presets = BTreeMap::new();
    match spec {
        EqualizerSpec::Arctis7Plus => {
            presets.insert("Flat".to_string(), vec![0.0; 10]);
            presets.insert(
                "Bass Boost".to_string(),
                vec![3.5, 4.0, 1.0, -1.5, -1.5, -1.0, -1.0, -1.0, -1.0, 5.5],
            );
            presets.insert(
                "Smiley".to_string(),
                vec![3.0, 1.5, -1.5, -4.0, -4.0, -2.5, 1.5, 3.0, 4.0, 3.5],
            );
            presets.insert(
                "Focus".to_string(),
                vec![-5.0, -1.0, -3.5, -2.5, 4.0, 6.0, 3.5, -3.5, 0.0, -3.5],
            );
        }
        EqualizerSpec::Nova3 => {
            presets.insert("Flat".to_string(), vec![0.0; 6]);
            presets.insert("Bass".to_string(), vec![4.0, 2.5, -1.5, 0.0, 0.0, 0.0]);
            presets.insert("Smiley".to_string(), vec![3.0, 1.5, -2.5, -1.0, 1.5, 3.0]);
            presets.insert("Focus".to_string(), vec![-4.0, -3.5, -1.5, 2.0, 4.0, 0.0]);
        }
        EqualizerSpec::Nova3P | EqualizerSpec::Nova5 | EqualizerSpec::Nova7 => {
            presets.insert("Flat".to_string(), PRESET_FLAT.to_vec());
            presets.insert("Bass".to_string(), PRESET_BASS.to_vec());
            presets.insert("Focus".to_string(), PRESET_FOCUS.to_vec());
            presets.insert("Smiley".to_string(), PRESET_SMILEY.to_vec());
        }
        // Upstream exposes no preset tables for the Nova Pro Wireless base.
        EqualizerSpec::NovaPro => {}
    }
    presets
}

pub(super) fn capability_lists(caps: u32) -> (Vec<String>, Vec<String>) {
    let mut identifiers = Vec::new();
    let mut names = Vec::new();
    for (bit, identifier, name) in CAPABILITY_TABLE {
        if caps & bit != 0 {
            identifiers.push(identifier.to_string());
            names.push(name.to_string());
        }
    }
    (identifiers, names)
}

pub(super) fn device_string<'a>(value: Option<&'a str>, fallback: &'a str) -> &'a str {
    match value {
        Some(text) if !text.trim().is_empty() => text,
        _ => fallback,
    }
}

pub(super) fn fallback_product_name(model: &Model) -> &'static str {
    model
        .name
        .strip_prefix("SteelSeries ")
        .unwrap_or(model.name)
}

// --- tests ----------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn model(pid: u16) -> &'static Model {
        MODELS
            .iter()
            .find(|model| model.pid == pid)
            .expect("pid is part of the SteelSeries table")
    }

    fn identity(pid: u16) -> Identity {
        Identity {
            vendor_id: VENDOR_STEELSERIES,
            product_id: pid,
            usage_page: 0,
            usage: 0,
            interface_number: -1,
        }
    }

    #[test]
    fn every_supported_product_id_matches_its_vendor() {
        let mut seen = Vec::new();
        for pid in MODELS.iter().map(|model| model.pid) {
            assert!(
                !seen.contains(&pid),
                "PID 0x{pid:04x} is listed twice in MODELS"
            );
            seen.push(pid);
            assert!(
                model_for_identity(identity(pid)).is_some(),
                "PID 0x{pid:04x} should match the SteelSeries driver"
            );
        }
    }

    #[test]
    fn rejects_other_vendors_and_unknown_products() {
        assert!(model_for_identity(Identity {
            vendor_id: 0x046d,
            ..identity(0x12b3)
        })
        .is_none());
        assert!(model_for_identity(identity(0xffff)).is_none());
    }

    #[test]
    fn usage_page_and_interface_filters_pick_the_vendor_collection() {
        // Arctis Nova 7 exposes 0xffc0/0x0001 on interface 3.
        let nova7 = model_for_identity(Identity {
            usage_page: 0xffc0,
            usage: 0x1,
            interface_number: 3,
            ..identity(0x2202)
        })
        .expect("Nova 7 vendor collection");
        assert_eq!(nova7.pid, 0x2202);

        // Another collection on the same interface is the documented fallback.
        assert!(model_for_identity(Identity {
            usage_page: 0xff00,
            usage: 0x2,
            interface_number: 3,
            ..identity(0x2202)
        })
        .is_some());

        // A different interface is not the vendor collection.
        assert!(model_for_identity(Identity {
            usage_page: 0xff00,
            usage: 0x2,
            interface_number: 5,
            ..identity(0x2202)
        })
        .is_none());

        // Arctis 1 filters on 0xff43/0x0202; the usage pair wins over the
        // interface number (get_hid_path checks usage first).
        assert!(model_for_identity(Identity {
            usage_page: 0xff43,
            usage: 0x202,
            interface_number: 3,
            ..identity(0x12b3)
        })
        .is_some());
        assert!(model_for_identity(Identity {
            usage_page: 0xff43,
            usage: 0x202,
            interface_number: 4,
            ..identity(0x12b3)
        })
        .is_some());
        // Without the usage pair the interface number is the fallback.
        assert!(model_for_identity(Identity {
            usage_page: 0xff00,
            usage: 0x2,
            interface_number: 3,
            ..identity(0x12b3)
        })
        .is_some());
        assert!(model_for_identity(Identity {
            usage_page: 0xff00,
            usage: 0x2,
            interface_number: 4,
            ..identity(0x12b3)
        })
        .is_none());

        // interface_id 0 means "first enumerated interface" (Arctis 9).
        assert!(model_for_identity(Identity {
            usage_page: 0xff00,
            usage: 0x2,
            interface_number: 7,
            ..identity(0x12c2)
        })
        .is_some());
    }

    #[test]
    fn decodes_arctis_1_direct_battery_packets() {
        let protocol = model(0x12b3).battery;
        let response = [0x06, 0x12, 0x03, 64, 0, 0, 0, 0];
        let reading = protocol.decode(&response).unwrap().unwrap();
        assert_eq!(reading.level, 64);
        assert_eq!(reading.status, BATTERY_AVAILABLE);
        // Upstream's ~12 hour estimate: level * 720 / 100.
        assert_eq!(reading.time_to_empty_min, Some(460));

        // Status byte 0x01 => headset switched off, not 0%.
        let offline = [0x06, 0x12, 0x01, 0, 0, 0, 0, 0];
        assert!(protocol.decode(&offline).unwrap().is_none());
    }

    #[test]
    fn decodes_arctis_9_scaled_battery_packet() {
        let protocol = model(0x12c2).battery;
        // 0x64..0x9a is 0..100%.
        let low = [0x00, 0x20, 0, 0x64, 0x03, 0, 0, 0, 0, 0, 0, 0];
        let reading = protocol.decode(&low).unwrap().unwrap();
        assert_eq!(reading.level, 0);
        assert_eq!(reading.status, BATTERY_AVAILABLE);

        let high = [0x00, 0x20, 0, 0x9a, 0x01, 0, 0, 0, 0, 0, 0, 0];
        let reading = protocol.decode(&high).unwrap().unwrap();
        assert_eq!(reading.level, 100);
        assert_eq!(reading.status, BATTERY_CHARGING);
        assert_eq!(reading.time_to_empty_min, None);
    }

    #[test]
    fn decodes_nova7_discrete_and_percentage_batteries() {
        let discrete = model(0x2202).battery;
        let packet = [0x00, 0xb0, 3, 0x03, 0, 0];
        let reading = discrete.decode(&packet).unwrap().unwrap();
        assert_eq!(reading.level, 75);

        let charging = [0x00, 0xb0, 2, 0x01, 0, 0];
        let reading = discrete.decode(&charging).unwrap().unwrap();
        assert_eq!(reading.level, 50);
        assert_eq!(reading.status, BATTERY_CHARGING);

        let offline = [0x00, 0xb0, 2, 0x00, 0, 0];
        assert!(discrete.decode(&offline).unwrap().is_none());

        // Gen 2 dongles report the percentage directly at byte 2.
        let percentage = model(0x227e).battery;
        let packet = [0x00, 0xb0, 87, 0x03, 0, 0];
        let reading = percentage.decode(&packet).unwrap().unwrap();
        assert_eq!(reading.level, 87);
    }

    #[test]
    fn rejects_truncated_status_reports() {
        let protocol = model(0x2232).battery; // Nova 5 requires 16 bytes
        assert!(protocol.decode(&[0x00, 0xb0, 0x03]).is_err());
    }

    #[test]
    fn decodes_pro_wireless_battery_from_two_packets() {
        let protocol = model(0x1290).battery;
        // 0x41 0xaa answered 0x02: headset offline.
        let status = [0x02, 0x00];
        assert_eq!(byte(&status, 0), Some(0x02));
        // After a 0x04 status, the level packet carries 0..4.
        let level = [0x03];
        let reading = protocol.decode(&level).unwrap().unwrap();
        assert_eq!(reading.level, 75);
    }

    #[test]
    fn decodes_gamebuds_lowest_active_bud() {
        let protocol = model(0x230a).battery;
        let mut packet = vec![0u8; STATUS_BUFFER_SIZE];
        packet[3] = 0x03; // left active
        packet[4] = 0x02; // right docked
        packet[5] = 80;
        packet[6] = 55;
        let reading = protocol.decode(&packet).unwrap().unwrap();
        assert_eq!(reading.level, 80);
        assert_eq!(reading.status, BATTERY_AVAILABLE);

        packet[3] = 0x02;
        packet[4] = 0x03;
        let reading = protocol.decode(&packet).unwrap().unwrap();
        assert_eq!(reading.level, 55);

        packet[4] = 0x02;
        assert!(protocol.decode(&packet).unwrap().is_none());
    }

    #[test]
    fn exposes_upstream_equalizer_presets() {
        let nova7 = equalizer_presets(EqualizerSpec::Nova7);
        assert_eq!(nova7.len(), 4);
        assert_eq!(nova7["Flat"], vec![0.0; 10]);
        assert_eq!(nova7["Bass"][1], 5.5);
        assert_eq!(nova7["Focus"][6], 6.0);

        let nova3 = equalizer_presets(EqualizerSpec::Nova3);
        assert_eq!(nova3.len(), 4);
        assert_eq!(nova3["Bass"], vec![4.0, 2.5, -1.5, 0.0, 0.0, 0.0]);

        let arctis7plus = equalizer_presets(EqualizerSpec::Arctis7Plus);
        assert_eq!(arctis7plus["Bass Boost"][9], 5.5);
        assert_eq!(arctis7plus["Smiley"][3], -4.0);

        // The Nova Pro base station has no preset table upstream.
        assert!(equalizer_presets(EqualizerSpec::NovaPro).is_empty());
    }

    #[test]
    fn capability_lists_follow_the_upstream_order() {
        let (identifiers, names) = capability_lists(model(0x1260).caps);
        assert_eq!(
            identifiers,
            [
                "CAP_SIDETONE",
                "CAP_BATTERY_STATUS",
                "CAP_LIGHTS",
                "CAP_INACTIVE_TIME",
                "CAP_CHATMIX_STATUS"
            ]
        );
        assert_eq!(
            names,
            ["sidetone", "battery", "lights", "inactive time", "chatmix"]
        );

        let (identifiers, _) = capability_lists(model(0x12ec).caps); // Nova 3
        assert_eq!(
            identifiers,
            [
                "CAP_SIDETONE",
                "CAP_EQUALIZER_PRESET",
                "CAP_EQUALIZER",
                "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
                "CAP_MICROPHONE_VOLUME"
            ]
        );
    }

    #[test]
    fn decodes_nova_pro_omni_battery_and_matches_interface() {
        let omni = model_for_identity(Identity {
            vendor_id: VENDOR_STEELSERIES,
            product_id: 0x2290,
            usage_page: 0xffc0,
            usage: 0x1,
            interface_number: 3,
        })
        .expect("Nova Pro Omni hub");
        assert_eq!(omni.name, "SteelSeries Arctis Nova Pro Omni");

        let mut packet = [0u8; 64];
        packet[0] = 0x01;
        packet[1] = 0xb0;
        packet[6] = 82;
        packet[15] = 0x08; // online
        let reading = omni.battery.decode(&packet).unwrap().unwrap();
        assert_eq!((reading.level, reading.status), (82, BATTERY_AVAILABLE));

        packet[15] = 0x02; // charging
        assert_eq!(omni.battery.decode(&packet).unwrap().unwrap().status, BATTERY_CHARGING);

        packet[15] = 0x01; // offline
        assert!(omni.battery.decode(&packet).unwrap().is_none());
    }
}
