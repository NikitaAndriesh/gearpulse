//! Native Rust port of HeadsetControl's Corsair and HyperX HID drivers.
//!
//! Packet layouts, timeouts, byte indexes and value mappings are taken from the
//! upstream C++ headers in `tmp-dev/upstream/headsetcontrol/lib/devices/`:
//! `corsair_device.hpp`, `corsair_void_rich.hpp`, `corsair_void_v2w.hpp`,
//! `corsair_virtuoso_xt.hpp`, `hyperx_cloud_2_wireless.hpp`,
//! `hyperx_cloud_2_wireless_kingston.hpp`, `hyperx_cloud_flight.hpp`,
//! `hyperx_cloud_alpha_s.hpp`, `hyperx_cloud_alpha_wireless.hpp`,
//! `hyperx_cloud_alpha_2_wireless.hpp`, `hyperx_cloud_3.hpp` and
//! `hyperx_cloud_3s_wireless.hpp`.
//!
//! HID I/O never panics: a query the interface does not answer turns into `None`
//! in `read_device` and into `Err` in `apply_setting`.

use std::collections::BTreeMap;
use std::thread;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use crate::drivers::open_info;
use crate::models::{HeadsetControls, HeadsetDevice, HeadsetSettingRequest};

use super::HeadsetDriver;

const VENDOR_CORSAIR: u16 = 0x1b1c;
const VENDOR_KINGSTON: u16 = 0x0951;
const VENDOR_HP: u16 = 0x03f0;
/// `hsc_device_timeout` in the upstream library defaults to 5000 ms.
const DEVICE_TIMEOUT_MS: i32 = 5_000;

const BATTERY_AVAILABLE: &str = "BATTERY_AVAILABLE";
const BATTERY_CHARGING: &str = "BATTERY_CHARGING";
const BATTERY_UNAVAILABLE: &str = "BATTERY_UNAVAILABLE";

// Capability identifiers and their HeadsetControl JSON names.
const CAP_SIDETONE: (&str, &str) = ("CAP_SIDETONE", "sidetone");
const CAP_BATTERY_STATUS: (&str, &str) = ("CAP_BATTERY_STATUS", "battery");
const CAP_NOTIFICATION_SOUND: (&str, &str) = ("CAP_NOTIFICATION_SOUND", "notification sound");
const CAP_LIGHTS: (&str, &str) = ("CAP_LIGHTS", "lights");
const CAP_INACTIVE_TIME: (&str, &str) = ("CAP_INACTIVE_TIME", "inactive time");
const CAP_CHATMIX_STATUS: (&str, &str) = ("CAP_CHATMIX_STATUS", "chatmix");
const CAP_VOICE_PROMPTS: (&str, &str) = ("CAP_VOICE_PROMPTS", "voice prompts");
const CAP_EQUALIZER_PRESET: (&str, &str) = ("CAP_EQUALIZER_PRESET", "equalizer preset");
const CAP_EQUALIZER: (&str, &str) = ("CAP_EQUALIZER", "equalizer");
const CAP_MIC_MUTE_STATUS: (&str, &str) = ("CAP_MICROPHONE_MUTE_STATUS", "microphone mute status");
const CAP_SIDETONE_STATUS: (&str, &str) = ("CAP_SIDETONE_STATUS", "sidetone status");

type Caps = &'static [(&'static str, &'static str)];
type Reading = Result<(Option<BatteryReading>, Option<i32>), String>;

const CAPS_VOID: Caps =
    &[CAP_SIDETONE, CAP_BATTERY_STATUS, CAP_NOTIFICATION_SOUND, CAP_LIGHTS, CAP_MIC_MUTE_STATUS];
const CAPS_V2W: Caps = &[CAP_SIDETONE, CAP_BATTERY_STATUS, CAP_INACTIVE_TIME, CAP_MIC_MUTE_STATUS];
const CAPS_VIRTUOSO: Caps = &[CAP_BATTERY_STATUS, CAP_INACTIVE_TIME, CAP_LIGHTS];
const CAPS_VIRTUOSO_XT: Caps = &[CAP_SIDETONE, CAP_BATTERY_STATUS, CAP_INACTIVE_TIME, CAP_LIGHTS];
const CAPS_CLOUD2: Caps = &[CAP_BATTERY_STATUS, CAP_INACTIVE_TIME];
const CAPS_CLOUD2_KINGSTON: Caps = &[CAP_BATTERY_STATUS, CAP_SIDETONE, CAP_INACTIVE_TIME];
const CAPS_CLOUD_FLIGHT: Caps = &[CAP_BATTERY_STATUS];
const CAPS_ALPHA_S: Caps = &[
    CAP_SIDETONE,
    CAP_CHATMIX_STATUS,
    CAP_MIC_MUTE_STATUS,
    CAP_SIDETONE_STATUS,
];
const CAPS_ALPHA_WIRELESS: Caps =
    &[CAP_BATTERY_STATUS, CAP_INACTIVE_TIME, CAP_SIDETONE, CAP_VOICE_PROMPTS];
const CAPS_ALPHA2: Caps = &[
    CAP_BATTERY_STATUS,
    CAP_SIDETONE,
    CAP_CHATMIX_STATUS,
    CAP_EQUALIZER_PRESET,
    CAP_SIDETONE_STATUS,
];
const CAPS_CLOUD3: Caps = &[CAP_SIDETONE];
const CAPS_CLOUD3S: Caps = &[CAP_BATTERY_STATUS, CAP_SIDETONE, CAP_INACTIVE_TIME, CAP_EQUALIZER];

/// One supported model; the variant selects both packet layout and capability set.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Model {
    CorsairVoid,
    CorsairVoidV2W,
    CorsairVirtuosoXt,
    Cloud2,
    Cloud2Kingston,
    CloudFlight,
    CloudAlphaS,
    CloudAlphaWireless,
    CloudAlpha2,
    Cloud3,
    Cloud3SWireless,
}

impl Model {
    /// Exact IDs from each upstream `SUPPORTED_PRODUCT_IDS`.
    fn for_ids(vendor_id: u16, product_id: u16) -> Option<Self> {
        match (vendor_id, product_id) {
            (VENDOR_CORSAIR, 0x1b1c | 0x1b27 | 0x0a14 | 0x0a16 | 0x0a17 | 0x0a1d | 0x0a1a
            | 0x1b2a | 0x1b23 | 0x1b29 | 0x0a55 | 0x0a51 | 0x0a52 | 0x0a38 | 0x0a4f | 0x0a2b
            | 0x0a75 | 0x0a56) => Some(Self::CorsairVoid),
            (VENDOR_CORSAIR, 0x2a08 | 0x2a02 | 0x0a97) => Some(Self::CorsairVoidV2W),
            (VENDOR_CORSAIR, 0x0a64 | 0x0a62 | 0x0a3e | 0x0a3d) => Some(Self::CorsairVirtuosoXt),
            (VENDOR_HP, 0x0696 | 0x018b) => Some(Self::Cloud2),
            (VENDOR_KINGSTON, 0x1718) => Some(Self::Cloud2Kingston),
            (VENDOR_KINGSTON, 0x16c4 | 0x1723) => Some(Self::CloudFlight),
            (VENDOR_KINGSTON, 0x16ed) => Some(Self::CloudAlphaS),
            (VENDOR_HP, 0x098d) => Some(Self::CloudAlphaWireless),
            (VENDOR_HP, 0x08be) => Some(Self::CloudAlpha2),
            (VENDOR_HP, 0x089d | 0x03cc) => Some(Self::Cloud3),
            (VENDOR_HP, 0x02cc) => Some(Self::Cloud3SWireless),
            _ => None,
        }
    }

    fn for_info(info: &DeviceInfo) -> Option<Self> {
        let model = Self::for_ids(info.vendor_id(), info.product_id())?;
        model
            .accepts_interface(info.usage_page(), info.usage(), info.interface_number())
            .then_some(model)
    }

    /// Usage page/usage and interface filters from `getCapabilityDetail()`.
    /// Unknown enumeration values (0 / -1) never reject a device.
    fn accepts_interface(&self, usage_page: u16, usage: u16, interface: i32) -> bool {
        let pages: &[(u16, u16)] = match self {
            Self::CorsairVoid => &[(0xff00, 0x0001), (0xffc5, 0x0001)],
            Self::CorsairVirtuosoXt => &[(0xff42, 0x0001)],
            Self::Cloud2 => &[(0xff90, 0x0303)],
            Self::CloudAlphaS => &[(0xff13, 0x0001)],
            Self::CloudAlpha2 => &[(0xff13, 0xff00)],
            Self::Cloud3SWireless => &[(0x01c0, 0x0001)],
            _ => &[],
        };
        let interfaces: &[i32] = match self {
            Self::CorsairVoid => &[0, 3],
            Self::CorsairVoidV2W => &[4],
            Self::CorsairVirtuosoXt => &[3],
            Self::Cloud2 => &[0],
            Self::CloudAlphaS => &[5],
            Self::CloudAlpha2 => &[2],
            Self::Cloud3SWireless => &[3],
            _ => &[],
        };
        let page_ok = usage_page == 0 || pages.is_empty() || pages.contains(&(usage_page, usage));
        let interface_ok =
            interface < 0 || interfaces.is_empty() || interfaces.contains(&interface);
        page_ok && interface_ok
    }

    /// Collection that carries the commands, when it is not the one the device
    /// happened to be enumerated on.
    fn command_collection(&self) -> Option<(u16, u16)> {
        match self {
            Self::CorsairVoid => Some((0xffc5, 0x0001)),
            _ => None,
        }
    }

    fn sidetone_collection(&self) -> Option<(u16, u16)> {
        match self {
            Self::CorsairVoid => Some((0xff00, 0x0001)),
            _ => None,
        }
    }

    fn display_name(&self) -> &'static str {
        match self {
            Self::CorsairVoid => "Corsair Void",
            Self::CorsairVoidV2W => "Corsair Wireless V2 Headset",
            Self::CorsairVirtuosoXt => "Corsair Virtuoso XT/SE",
            Self::Cloud2 => "HyperX Cloud II Wireless",
            Self::Cloud2Kingston => "HyperX Cloud II Wireless (Kingston)",
            Self::CloudFlight => "HyperX Cloud Flight Wireless",
            Self::CloudAlphaS => "HyperX Cloud Alpha S",
            Self::CloudAlphaWireless => "HyperX Cloud Alpha Wireless",
            Self::CloudAlpha2 => "HyperX Cloud Alpha 2 Wireless",
            Self::Cloud3 => "HyperX Cloud 3",
            Self::Cloud3SWireless => "HyperX Cloud III S Wireless",
        }
    }

    fn brand(&self) -> &'static str {
        match self {
            Self::CorsairVoid | Self::CorsairVoidV2W | Self::CorsairVirtuosoXt => "Corsair",
            _ => "HyperX",
        }
    }

    fn unsupported(&self, feature: &str) -> String {
        format!("{} does not support {feature}", self.display_name())
    }

    /// `getCapabilities()`, plus the derived sidetone status where readable.
    fn capabilities(&self, product_id: u16) -> Caps {
        match self {
            Self::CorsairVoid => CAPS_VOID,
            Self::CorsairVoidV2W => CAPS_V2W,
            Self::CorsairVirtuosoXt
                if product_id == PID_XT_WIRELESS || product_id == PID_XT_WIRED =>
            {
                CAPS_VIRTUOSO_XT
            }
            Self::CorsairVirtuosoXt => CAPS_VIRTUOSO,
            Self::Cloud2 => CAPS_CLOUD2,
            Self::Cloud2Kingston => CAPS_CLOUD2_KINGSTON,
            Self::CloudFlight => CAPS_CLOUD_FLIGHT,
            Self::CloudAlphaS => CAPS_ALPHA_S,
            Self::CloudAlphaWireless => CAPS_ALPHA_WIRELESS,
            Self::CloudAlpha2 => CAPS_ALPHA2,
            Self::Cloud3 => CAPS_CLOUD3,
            Self::Cloud3SWireless => CAPS_CLOUD3S,
        }
    }

    fn describe(
        &self,
        info: &DeviceInfo,
        battery: Option<BatteryReading>,
        chatmix: Option<i32>,
    ) -> HeadsetDevice {
        let brand = info
            .manufacturer_string()
            .unwrap_or_else(|| self.brand())
            .trim()
            .to_string();
        let product = info
            .product_string()
            .unwrap_or_else(|| self.display_name())
            .trim()
            .to_string();
        let device = if product.to_ascii_lowercase().contains(&brand.to_ascii_lowercase()) {
            product.clone()
        } else {
            format!("{brand} {product}")
        };
        let capabilities = self.capabilities(info.product_id());
        HeadsetDevice {
            id: format!("0x{:04x}:0x{:04x}", info.vendor_id(), info.product_id()),
            status: "success".to_string(),
            device,
            vendor: brand,
            product,
            id_vendor: format!("0x{:04x}", info.vendor_id()),
            id_product: format!("0x{:04x}", info.product_id()),
            capabilities: capabilities.iter().map(|(name, _)| (*name).to_string()).collect(),
            capabilities_str: capabilities.iter().map(|(_, text)| (*text).to_string()).collect(),
            battery_status: battery.map(|reading| reading.status.to_string()),
            battery_level: battery.and_then(|reading| reading.level).filter(|level| *level >= 0),
            time_to_empty_min: battery.and_then(|reading| reading.time_to_empty_min),
            chatmix,
            equalizer_presets: BTreeMap::new(),
        }
    }
}

/// Native driver for every Corsair and HyperX/Kingston/HP headset that
/// HeadsetControl supports.
pub struct CorsairHyperxHeadsetDriver;

impl HeadsetDriver for CorsairHyperxHeadsetDriver {
    fn id(&self) -> &'static str {
        "corsair_hyperx"
    }

    fn matches(&self, info: &DeviceInfo) -> bool {
        Model::for_info(info).is_some()
    }

    fn read_device(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetDevice> {
        let model = Model::for_info(info)?;
        // The wired Cloud 3 exposes no readable feature, so nothing to query.
        if model == Model::Cloud3 {
            return Some(model.describe(info, None, None));
        }
        let device = open_collection(api, info, model.command_collection()).ok()?;
        let (battery, chatmix) = model.read(&device, info.product_id()).ok()?;
        Some(model.describe(info, battery, chatmix))
    }

    fn read_controls(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetControls> {
        let model = Model::for_info(info)?;
        let device = open_collection(api, info, model.command_collection()).ok()?;
        model.read_controls(&device)
    }

    fn apply_setting(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        req: &HeadsetSettingRequest,
    ) -> Result<(), String> {
        let model = Model::for_info(info).ok_or_else(|| {
            format!(
                "0x{:04x}:0x{:04x} is not a supported Corsair/HyperX headset",
                info.vendor_id(),
                info.product_id()
            )
        })?;
        let product_id = info.product_id();
        let mut applied = false;

        if req.rotate_to_mute.is_some() {
            return Err(model.unsupported("rotate to mute"));
        }
        if req.light_color.is_some() {
            return Err(model.unsupported("light color"));
        }
        if req.parametric_equalizer.is_some() {
            return Err(model.unsupported("parametric equalizer"));
        }
        if req.microphone_mute_led_brightness.is_some() {
            return Err(model.unsupported("microphone mute LED brightness"));
        }
        if req.microphone_volume.is_some() {
            return Err(model.unsupported("microphone volume"));
        }
        if req.volume_limiter.is_some() {
            return Err(model.unsupported("volume limiter"));
        }
        if req.bt_when_powered_on.is_some() {
            return Err(model.unsupported("Bluetooth power-on setting"));
        }
        if req.bt_call_volume.is_some() {
            return Err(model.unsupported("Bluetooth call volume"));
        }
        if req.noise_filter.is_some() {
            return Err(model.unsupported("noise filter"));
        }
        if req.headset_volume.is_some() {
            return Err(model.unsupported("headset volume"));
        }
        if req.anc_mode.is_some() || req.anc_startup_mode.is_some() || req.anc_button_modes.is_some() {
            return Err(model.unsupported("ANC settings"));
        }

        if let Some(level) = req.sidetone {
            if level > 128 {
                return Err("Sidetone must be between 0 and 128".to_string());
            }
            let collection = model.sidetone_collection().or_else(|| model.command_collection());
            let device = open_collection(api, info, collection)?;
            model.set_sidetone(&device, product_id, level)?;
            applied = true;
        }
        if let Some(minutes) = req.inactive_time {
            if minutes > 90 {
                return Err("Inactive time must be between 0 and 90 minutes".to_string());
            }
            let device = open_collection(api, info, model.command_collection())?;
            model.set_inactive_time(&device, product_id, minutes)?;
            applied = true;
        }
        if let Some(on) = req.lights {
            let device = open_collection(api, info, model.command_collection())?;
            model.set_lights(&device, product_id, on)?;
            applied = true;
        }
        if let Some(enabled) = req.voice_prompts {
            let device = open_collection(api, info, model.command_collection())?;
            model.set_voice_prompts(&device, enabled)?;
            applied = true;
        }
        if let Some(sound_id) = req.notification_sound {
            let device = open_collection(api, info, model.command_collection())?;
            model.set_notification_sound(&device, sound_id)?;
            applied = true;
        }
        if let Some(preset) = req.equalizer_preset {
            let device = open_collection(api, info, model.command_collection())?;
            model.set_equalizer_preset(&device, preset)?;
            applied = true;
        }
        if let Some(curve) = req.equalizer_curve.as_deref() {
            if curve.is_empty() || curve.iter().any(|value| !value.is_finite()) {
                return Err("An equalizer curve must contain finite band values".to_string());
            }
            let device = open_collection(api, info, model.command_collection())?;
            model.set_equalizer_curve(&device, curve)?;
            applied = true;
        }

        if applied { Ok(()) } else { Err("No headset setting was requested".to_string()) }
    }
}

// ============================================================================
// Battery readings and HID helpers
// ============================================================================

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct BatteryReading {
    status: &'static str,
    level: Option<i32>,
    time_to_empty_min: Option<i32>,
}

impl BatteryReading {
    const UNAVAILABLE: Self =
        Self { status: BATTERY_UNAVAILABLE, level: None, time_to_empty_min: None };

    fn available(level: i32) -> Self {
        Self { status: BATTERY_AVAILABLE, level: Some(level), time_to_empty_min: None }
    }

    fn charging(level: Option<i32>) -> Self {
        Self { status: BATTERY_CHARGING, level, time_to_empty_min: None }
    }
}

fn hid_write(dev: &HidDevice, data: &[u8]) -> Result<(), String> {
    dev.write(data).map(|_| ()).map_err(|error| format!("HID write failed: {error}"))
}

/// Read up to `length` bytes. The buffer is zero-initialised first, like the
/// `std::array<uint8_t, N> response {}` the upstream code parses.
fn hid_read(dev: &HidDevice, length: usize, timeout_ms: i32) -> Result<(usize, Vec<u8>), String> {
    let mut buffer = vec![0u8; length];
    let read = dev
        .read_timeout(&mut buffer, timeout_ms)
        .map_err(|error| format!("HID read failed: {error}"))?;
    if read == 0 {
        return Err("HID read timeout".to_string());
    }
    Ok((read, buffer))
}

fn byte(data: &[u8], index: usize) -> u8 {
    data.get(index).copied().unwrap_or(0)
}

fn u16_le(data: &[u8], index: usize) -> u16 {
    u16::from_le_bytes([byte(data, index), byte(data, index + 1)])
}

fn u16_be(data: &[u8], index: usize) -> u16 {
    u16::from_be_bytes([byte(data, index), byte(data, index + 1)])
}

fn to_array64(data: &[u8]) -> [u8; 64] {
    let mut packet = [0u8; 64];
    for (slot, value) in packet.iter_mut().zip(data.iter()) {
        *slot = *value;
    }
    packet
}

/// `map()` from `device_utils.hpp`: clamp, then linear interpolation with a
/// 64-bit intermediate and C++ integer division semantics.
fn map_range(value: i32, in_min: i32, in_max: i32, out_min: i32, out_max: i32) -> i32 {
    if in_max == in_min {
        return out_min;
    }
    let normalized = i64::from(value.clamp(in_min, in_max) - in_min);
    let range = i64::from(out_max - out_min);
    out_min + (normalized * range / i64::from(in_max - in_min)) as i32
}

/// `round_to_multiples()` from `utility.cpp`.
fn round_to_multiples(number: u32, multiple: u32) -> u32 {
    if multiple == 0 {
        return number;
    }
    ((number + multiple / 2) / multiple) * multiple
}

/// Open the device's vendor collection, or a sibling interface of the same
/// physical device that carries the requested usage page/usage.
fn open_collection(
    api: &HidApi,
    info: &DeviceInfo,
    wanted: Option<(u16, u16)>,
) -> Result<HidDevice, String> {
    if let Some((page, usage)) = wanted {
        if (info.usage_page(), info.usage()) != (page, usage) {
            let sibling = api.device_list().find(|candidate| {
                candidate.vendor_id() == info.vendor_id()
                    && candidate.product_id() == info.product_id()
                    && candidate.usage_page() == page
                    && candidate.usage() == usage
            });
            if let Some(sibling) = sibling {
                return open_info(api, sibling);
            }
        }
    }
    open_info(api, info)
}

// ============================================================================
// Corsair protocol (VOID rich, Wireless V2 and Virtuoso Bragi properties)
// ============================================================================

const RECEIVER_ENDPOINT: u8 = 0x08;
const HEADSET_ENDPOINT: u8 = 0x09;
const V2W_MSG_SIZE: usize = 65;

fn v2w_request(endpoint: u8, command: u8, property: u8) -> Vec<u8> {
    let mut data = vec![0u8; V2W_MSG_SIZE];
    data[..5].copy_from_slice(&[0x00, 0x02, endpoint, command, property]);
    data
}

fn v2w_software_request(endpoint: u8) -> Vec<u8> {
    let mut data = vec![0u8; V2W_MSG_SIZE];
    data[..7].copy_from_slice(&[0x00, 0x02, endpoint, 0x01, 0x03, 0x00, 0x02]);
    data
}

/// `flushHIDBuffer()`: drain replies until a read times out.
fn v2w_flush(dev: &HidDevice) -> Result<(), String> {
    let mut buffer = [0u8; 64];
    for _ in 0..64 {
        match dev.read_timeout(&mut buffer, 5) {
            Ok(0) => return Ok(()),
            Ok(_) => thread::sleep(Duration::from_millis(5)),
            Err(error) => return Err(format!("HID read failed: {error}")),
        }
    }
    Ok(())
}

/// `wakeDevice()` / `initializeDevice()`. `software_mode` also switches the
/// receiver and the headset into software mode, which writes require.
fn v2w_handshake(dev: &HidDevice, software_mode: bool) -> Result<(), String> {
    hid_write(dev, &v2w_request(RECEIVER_ENDPOINT, 0x02, 0x13))?;
    if software_mode {
        hid_write(dev, &v2w_software_request(RECEIVER_ENDPOINT))?;
    }
    hid_write(dev, &v2w_request(RECEIVER_ENDPOINT, 0x02, 0x12))?;
    if software_mode {
        hid_write(dev, &v2w_software_request(HEADSET_ENDPOINT))?;
    }
    v2w_flush(dev)?;
    hid_write(dev, &v2w_request(HEADSET_ENDPOINT, 0x02, 0x12))?;
    hid_read(dev, 64, DEVICE_TIMEOUT_MS)?;
    Ok(())
}

const PID_XT_WIRELESS: u16 = 0x0a64;
const PID_XT_WIRED: u16 = 0x0a62;
const REPORT_ID_OUT: u8 = 0x02;
const REPORT_ID_IN: u8 = 0x01;
const TARGET_HEADSET: u8 = 0x09;
const TARGET_SELF: u8 = 0x08;
const BRAGI_SET: u8 = 0x01;
const BRAGI_GET: u8 = 0x02;
const STATUS_OK: u8 = 0x00;
const STATUS_NO_PROPERTY: u8 = 0x05;
const PROP_BRIGHTNESS: u8 = 0x02;
const PROP_MODE: u8 = 0x03;
const PROP_SLEEP_ENABLED: u8 = 0x0d;
const PROP_SLEEP_TIMEOUT: u8 = 0x0e;
const PROP_BATTERY_LEVEL: u8 = 0x0f;
const PROP_BATTERY_STATUS: u8 = 0x10;
const PROP_SIDETONE_ENABLED: u8 = 0x46;
const PROP_SIDETONE_VOLUME: u8 = 0x47;
const MODE_HARDWARE: u16 = 1;
const MODE_SOFTWARE: u16 = 2;
const BRIGHTNESS_MAX: u16 = 1000;
const BATTERY_LEVEL_MAX: u32 = 1000;
const MAX_INACTIVE_MINUTES: u8 = 90;
const MAX_READ_ATTEMPTS: usize = 8;
const TARGET_PROBE_TIMEOUT_MS: i32 = 300;
const MAX_STALE_REPORTS: usize = 32;

#[derive(Debug)]
enum BragiError {
    Offline,
    NotSupported(String),
    Protocol(String),
    Hid(String),
}

impl BragiError {
    fn message(self) -> String {
        match self {
            Self::Offline => "Headset not connected or powered off".to_string(),
            Self::NotSupported(message) | Self::Protocol(message) | Self::Hid(message) => message,
        }
    }
}

fn bragi_reply_source(target: u8) -> u8 {
    if target == TARGET_SELF { 0x00 } else { 0x01 }
}

/// A reply must come from the addressed target and answer this command;
/// unsolicited volume events on report 0x0e fail this check.
fn bragi_reply_matches(response: &[u8], target: u8, command: u8) -> bool {
    byte(response, 0) == REPORT_ID_IN
        && byte(response, 1) == bragi_reply_source(target)
        && byte(response, 2) == command
}

fn discard_stale_reports(dev: &HidDevice) -> Result<(), BragiError> {
    let mut buffer = [0u8; 64];
    for _ in 0..MAX_STALE_REPORTS {
        match dev.read_timeout(&mut buffer, 0) {
            Ok(0) => return Ok(()),
            Ok(_) => continue,
            Err(error) => return Err(BragiError::Hid(format!("HID read failed: {error}"))),
        }
    }
    Ok(())
}

fn bragi_transact(
    dev: &HidDevice,
    target: u8,
    request: &[u8; 64],
    command: u8,
    timeout_ms: i32,
) -> Result<[u8; 64], BragiError> {
    discard_stale_reports(dev)?;
    hid_write(dev, request).map_err(BragiError::Hid)?;
    for _ in 0..MAX_READ_ATTEMPTS {
        let response = match hid_read(dev, 64, timeout_ms) {
            Ok((_, response)) => response,
            Err(_) => return Err(BragiError::Offline),
        };
        if bragi_reply_matches(&response, target, command) {
            return Ok(to_array64(&response));
        }
    }
    Err(BragiError::Protocol(format!(
        "No reply to command 0x{command:02x} after {MAX_READ_ATTEMPTS} reports"
    )))
}

fn bragi_read_property(
    dev: &HidDevice,
    target: u8,
    property: u8,
    timeout_ms: i32,
) -> Result<u32, BragiError> {
    let mut request = [0u8; 64];
    request[0] = REPORT_ID_OUT;
    request[1] = target;
    request[2] = BRAGI_GET;
    request[3] = property;
    let response = bragi_transact(dev, target, &request, BRAGI_GET, timeout_ms)?;
    match response[3] {
        STATUS_OK => Ok(u32::from_le_bytes([
            response[4], response[5], response[6], response[7],
        ])),
        STATUS_NO_PROPERTY => Err(BragiError::NotSupported(format!(
            "Property 0x{property:02x} not supported by this firmware"
        ))),
        status => Err(BragiError::Protocol(format!(
            "Read of property 0x{property:02x} failed with status 0x{status:02x}"
        ))),
    }
}

fn bragi_write_property(
    dev: &HidDevice,
    target: u8,
    property: u8,
    value: u32,
) -> Result<(), BragiError> {
    let mut request = [0u8; 64];
    request[0] = REPORT_ID_OUT;
    request[1] = target;
    request[2] = BRAGI_SET;
    request[3] = property;
    request[5..9].copy_from_slice(&value.to_le_bytes());
    let response = bragi_transact(dev, target, &request, BRAGI_SET, DEVICE_TIMEOUT_MS)?;
    if response[3] != STATUS_OK {
        return Err(BragiError::Protocol(format!(
            "Write of property 0x{property:02x} rejected with status 0x{:02x}",
            response[3]
        )));
    }
    Ok(())
}

/// Writes are refused unless the headset is in software mode. Settings persist
/// afterwards, so hardware mode is restored even when the write fails.
fn with_software_mode<T>(
    dev: &HidDevice,
    target: u8,
    write: impl FnOnce() -> Result<T, String>,
) -> Result<T, String> {
    bragi_write_property(dev, target, PROP_MODE, u32::from(MODE_SOFTWARE))
        .map_err(BragiError::message)?;
    let result = write();
    let _ = bragi_write_property(dev, target, PROP_MODE, u32::from(MODE_HARDWARE));
    result
}

/// `resolveTarget()`: a wired XT answers for itself; everything else is
/// addressed through the receiver's relay. The battery level doubles as probe.
fn virtuoso_resolve_target(dev: &HidDevice, product_id: u16) -> Result<(u8, u32), String> {
    let self_target = product_id == PID_XT_WIRED;
    let hinted = if self_target { TARGET_SELF } else { TARGET_HEADSET };
    let alternate = if self_target { TARGET_HEADSET } else { TARGET_SELF };

    let mut protocol_error: Option<String> = None;
    for candidate in [hinted, alternate] {
        match bragi_read_property(dev, candidate, PROP_BATTERY_LEVEL, TARGET_PROBE_TIMEOUT_MS) {
            Ok(level) => return Ok((candidate, level)),
            Err(BragiError::Protocol(message)) => {
                protocol_error.get_or_insert(message);
            }
            Err(BragiError::Offline | BragiError::NotSupported(_)) => {}
            Err(other) => return Err(other.message()),
        }
    }
    match protocol_error {
        Some(message) => Err(message),
        None => Err("Headset not connected or powered off".to_string()),
    }
}

// ============================================================================
// HyperX protocol (Cloud II, Flight, Alpha S/Alpha/Alpha 2, Cloud III S)
// ============================================================================

const CLOUD2_WRITE_SIZE: usize = 52;
const CLOUD2_READ_SIZE: usize = 20;

/// `HyperXCloud2Wireless::sendCommand()`: 52-byte request on report 0x06.
fn cloud2_send(
    dev: &HidDevice,
    command: u8,
    value: Option<u8>,
) -> Result<[u8; CLOUD2_READ_SIZE], String> {
    let mut request = [0u8; CLOUD2_WRITE_SIZE];
    request[0] = 0x06;
    request[1] = 0xff;
    request[2] = 0xbb;
    request[3] = command;
    if let Some(value) = value {
        request[4] = value;
        request[5] = 0x00;
    }
    hid_write(dev, &request)?;
    thread::sleep(Duration::from_millis(100));

    let (read, response) = hid_read(dev, CLOUD2_READ_SIZE, 1000)?;
    if read != CLOUD2_READ_SIZE {
        return Err("Invalid response size".to_string());
    }
    if byte(&response, 0) != 0x06
        || byte(&response, 1) != 0xff
        || byte(&response, 2) != 0xbb
        || byte(&response, 3) != command
    {
        return Err("Invalid response header".to_string());
    }
    if let Some(value) = value {
        if byte(&response, 4) != value {
            return Err("Response value does not match request".to_string());
        }
    }
    let mut packet = [0u8; CLOUD2_READ_SIZE];
    for (slot, value) in packet.iter_mut().zip(response.iter()) {
        *slot = *value;
    }
    Ok(packet)
}

const KINGSTON_WRITE_SIZE: usize = 62;
const KINGSTON_READ_SIZE: usize = 64;

/// `HyperXCloud2WirelessKingston::buildRequest()`.
fn kingston_request(command: u8, payload: u8) -> [u8; KINGSTON_WRITE_SIZE] {
    let mut request = [0u8; KINGSTON_WRITE_SIZE];
    request[..17].copy_from_slice(&[
        0x06, 0x00, 0x02, 0x00, 0x9a, 0x00, 0x00, 0x68, 0x4a, 0x8e, 0x0a, 0x00, 0x00, 0x00,
        0xbb, command, payload,
    ]);
    request
}

/// `prepareDevice()`: fetch the input report before writing; failure is fine.
fn kingston_prepare(dev: &HidDevice) {
    let mut report = [0u8; 64];
    report[0] = 0x06;
    let _ = dev.get_input_report(&mut report);
}

fn kingston_send(
    dev: &HidDevice,
    command: u8,
    payload: u8,
) -> Result<[u8; KINGSTON_READ_SIZE], String> {
    kingston_prepare(dev);
    hid_write(dev, &kingston_request(command, payload))?;
    thread::sleep(Duration::from_millis(100));
    // A reply starts with report id 11 (0x0B); the level sits at byte 7.
    let (_, response) = hid_read(dev, KINGSTON_READ_SIZE, 1000)?;
    if byte(&response, 0) != 0x0b || byte(&response, 2) != 0xbb || byte(&response, 3) != command {
        return Err("Invalid response header".to_string());
    }
    Ok(to_array64(&response))
}

fn kingston_fire_and_forget(dev: &HidDevice, command: u8, payload: u8) -> Result<(), String> {
    kingston_prepare(dev);
    hid_write(dev, &kingston_request(command, payload))
}

const ALPHA_S_MSG_SIZE: usize = 62;
const ALPHA_S_STATUS_FLAGS: usize = 14;
const ALPHA_S_STATUS_GAME_DB: usize = 16;
const ALPHA_S_STATUS_CHAT_DB: usize = 20;
const ALPHA_S_BALANCE_STEPS: i32 = 8;

/// `HyperXCloudAlphaS::command()`: report ID 0x06, reply fetched with a control
/// GET_REPORT of the same ID.
fn alpha_s_command(
    dev: &HidDevice,
    kind: u8,
    param: u8,
    value: u8,
) -> Result<[u8; ALPHA_S_MSG_SIZE], String> {
    let mut command = [0u8; ALPHA_S_MSG_SIZE];
    command[..11].copy_from_slice(&[0x06, 0x00, kind, 0x00, 0x9b, value, 0x00, 0x68, 0x4a, 0x8e, param]);
    hid_write(dev, &command)?;
    thread::sleep(Duration::from_millis(100));

    let mut reply = [0u8; ALPHA_S_MSG_SIZE];
    reply[0] = 0x06;
    let read = dev
        .get_input_report(&mut reply)
        .map_err(|error| format!("HID input report failed: {error}"))?;
    if read < ALPHA_S_STATUS_CHAT_DB + 2
        || reply[0] != 0x06
        || reply[4] != 0x9b
        || reply[5] & 0x80 == 0
    {
        return Err("Unexpected reply from HyperX Cloud Alpha S".to_string());
    }
    Ok(reply)
}

/// `attenuationStep()`: dB thresholds used by NGENUITY.
fn alpha_s_attenuation_step(db: f32) -> i32 {
    const THRESHOLDS: [(f32, i32); 8] = [
        (-40.0, -8),
        (-30.0, -7),
        (-20.0, -6),
        (-14.0, -5),
        (-10.0, -4),
        (-6.0, -3),
        (-3.0, -2),
        (-1.0, -1),
    ];
    for (limit, step) in THRESHOLDS {
        if db < limit {
            return step;
        }
    }
    0
}

fn alpha_s_q8_8(data: &[u8], offset: usize) -> f32 {
    f32::from(i16::from_be_bytes([byte(data, offset), byte(data, offset + 1)])) / 256.0
}

fn alpha_s_chatmix(status: &[u8]) -> Result<i32, String> {
    let game = alpha_s_attenuation_step(alpha_s_q8_8(status, ALPHA_S_STATUS_GAME_DB));
    let chat = alpha_s_attenuation_step(alpha_s_q8_8(status, ALPHA_S_STATUS_CHAT_DB));
    Ok(64 - (game - chat) * 64 / ALPHA_S_BALANCE_STEPS)
}

const ALPHA_W_MSG_SIZE: usize = 31;

fn alpha_w_packet(command: u8, value: Option<u8>) -> [u8; ALPHA_W_MSG_SIZE] {
    let mut request = [0u8; ALPHA_W_MSG_SIZE];
    request[0] = 0x21;
    request[1] = 0xbb;
    request[2] = command;
    if let Some(value) = value {
        request[3] = value;
    }
    request
}

fn alpha_w_request(
    dev: &HidDevice,
    command: u8,
    value: Option<u8>,
) -> Result<[u8; ALPHA_W_MSG_SIZE], String> {
    hid_write(dev, &alpha_w_packet(command, value))?;
    let (_, response) = hid_read(dev, ALPHA_W_MSG_SIZE, 2000)?;
    let mut packet = [0u8; ALPHA_W_MSG_SIZE];
    for (slot, value) in packet.iter_mut().zip(response.iter()) {
        *slot = *value;
    }
    Ok(packet)
}

fn alpha_w_write(dev: &HidDevice, command: u8, value: u8) -> Result<(), String> {
    // Upstream always writes the full 31-byte array, not just the payload.
    hid_write(dev, &alpha_w_packet(command, Some(value)))
}

const ALPHA2_MSG_SIZE: usize = 64;
const ALPHA2_TIMEOUT_MS: u64 = 1000;
const ALPHA2_NOT_A_REPLY: u8 = 0x00;
const ALPHA2_RESPONSE_ACK: u8 = 0x01;
const ALPHA2_RESPONSE_NACK: u8 = 0x02;
const ALPHA2_AUDIO_BLOCK_SIZE: usize = 12;
const ALPHA2_SIDETONE_ENABLED: usize = 4;
const ALPHA2_SIDETONE_LEVEL: usize = 5;
const ALPHA2_SIDETONE_DEVICE_MAX: u8 = 20;
const ALPHA2_CHATMIX: usize = 8;
const ALPHA2_CHATMIX_BALANCED: u8 = 0x80;
const ALPHA2_CHATMIX_STEPS: i32 = 5;
const ALPHA2_EQUALIZER_PRESET: usize = 11;
const ALPHA2_EQUALIZER_PRESETS: u8 = 3;

fn alpha2_transact(
    dev: &HidDevice,
    request: &[u8; ALPHA2_MSG_SIZE],
    reply_command: u8,
) -> Result<[u8; ALPHA2_MSG_SIZE], String> {
    hid_write(dev, request)?;
    let deadline = Instant::now() + Duration::from_millis(ALPHA2_TIMEOUT_MS);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err("No reply from base station".to_string());
        }
        let timeout = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        let (_, response) = hid_read(dev, ALPHA2_MSG_SIZE, timeout)?;

        let about_request = byte(&response, 0) == 0xff
            && byte(&response, 14) == request[0]
            && byte(&response, 15) == request[1];
        if about_request && byte(&response, 1) == ALPHA2_RESPONSE_NACK {
            return Err("Base station rejected the request".to_string());
        }
        let matched = if reply_command == ALPHA2_NOT_A_REPLY {
            about_request && byte(&response, 1) == ALPHA2_RESPONSE_ACK
        } else {
            byte(&response, 0) == reply_command && byte(&response, 1) == request[1]
        };
        if matched {
            return Ok(to_array64(&response));
        }
    }
}

fn alpha2_command(
    dev: &HidDevice,
    command: &[u8],
    reply_command: u8,
) -> Result<[u8; ALPHA2_MSG_SIZE], String> {
    let mut request = [0u8; ALPHA2_MSG_SIZE];
    for (slot, value) in request.iter_mut().zip(command.iter()) {
        *slot = *value;
    }
    alpha2_transact(dev, &request, reply_command)
}

fn alpha2_audio_block(dev: &HidDevice) -> Result<[u8; ALPHA2_AUDIO_BLOCK_SIZE], String> {
    let reply = alpha2_command(dev, &[0x60, 0x02], 0x61)?;
    let mut block = [0u8; ALPHA2_AUDIO_BLOCK_SIZE];
    for (index, slot) in block.iter_mut().enumerate() {
        *slot = byte(&reply, 4 + index);
    }
    if block[ALPHA2_SIDETONE_ENABLED] > 1
        || block[ALPHA2_SIDETONE_LEVEL] > ALPHA2_SIDETONE_DEVICE_MAX
        || block[ALPHA2_EQUALIZER_PRESET] < 1
        || block[ALPHA2_EQUALIZER_PRESET] > ALPHA2_EQUALIZER_PRESETS
    {
        return Err("Unexpected audio settings".to_string());
    }
    Ok(block)
}

fn alpha2_write_audio_block(
    dev: &HidDevice,
    block: &[u8; ALPHA2_AUDIO_BLOCK_SIZE],
) -> Result<(), String> {
    let mut request = [0u8; ALPHA2_MSG_SIZE];
    request[0] = 0x60;
    request[1] = 0x01;
    request[2..2 + ALPHA2_AUDIO_BLOCK_SIZE].copy_from_slice(&block[..]);
    alpha2_transact(dev, &request, ALPHA2_NOT_A_REPLY).map(|_| ())
}

fn alpha2_chatmix(block: &[u8]) -> Result<i32, String> {
    let step = i32::from(byte(block, ALPHA2_CHATMIX)) - i32::from(ALPHA2_CHATMIX_BALANCED);
    if step < -ALPHA2_CHATMIX_STEPS || step > ALPHA2_CHATMIX_STEPS {
        return Err("Chat-mix value out of range".to_string());
    }
    Ok(64 + step * 64 / ALPHA2_CHATMIX_STEPS)
}

const CLOUD3S_MSG_SIZE: usize = 64;
const CLOUD3S_REPORT_ID: u8 = 0x0c;
const CLOUD3S_ACCESS_READ: u8 = 0x01;
const CLOUD3S_ACCESS_WRITE: u8 = 0x00;
const CLOUD3S_TIMEOUT_MS: u64 = 1000;
const CLOUD3S_INACTIVE_TIME_NEVER: u16 = 0x7ac0;
const CLOUD3S_INACTIVE_TIME_MAX: u8 = 90;
const CLOUD3S_EQUALIZER_BANDS: usize = 10;
const CLOUD3S_EQUALIZER_APPLY_INDEX: usize = 9;

fn cloud3s_request(opcode: u8, access: u8, params: &[u8]) -> [u8; CLOUD3S_MSG_SIZE] {
    let mut request = [0u8; CLOUD3S_MSG_SIZE];
    request[..6].copy_from_slice(&[CLOUD3S_REPORT_ID, 0x02, 0x03, access, 0x00, opcode]);
    for (slot, value) in request[6..].iter_mut().zip(params.iter()) {
        *slot = *value;
    }
    request
}

fn cloud3s_query(
    dev: &HidDevice,
    opcode: u8,
    value_size: usize,
) -> Result<[u8; CLOUD3S_MSG_SIZE], String> {
    hid_write(dev, &cloud3s_request(opcode, CLOUD3S_ACCESS_READ, &[]))?;
    let deadline = Instant::now() + Duration::from_millis(CLOUD3S_TIMEOUT_MS);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return Err(format!("No reply from the dongle (opcode 0x{opcode:02x})"));
        }
        let timeout = i32::try_from(left.as_millis()).unwrap_or(i32::MAX);
        let (read, response) = hid_read(dev, CLOUD3S_MSG_SIZE, timeout)?;
        if read >= 6 + value_size
            && byte(&response, 0) == CLOUD3S_REPORT_ID
            && byte(&response, 3) == CLOUD3S_ACCESS_READ
            && byte(&response, 5) == opcode
        {
            return Ok(to_array64(&response));
        }
    }
}

fn cloud3s_write(dev: &HidDevice, opcode: u8, params: &[u8]) -> Result<(), String> {
    hid_write(dev, &cloud3s_request(opcode, CLOUD3S_ACCESS_WRITE, params))
}

// ============================================================================
// Per-model reads and writes
// ============================================================================

impl Model {
    fn read(&self, dev: &HidDevice, product_id: u16) -> Reading {
        match self {
            Self::CorsairVoid => read_corsair_void(dev),
            Self::CorsairVoidV2W => read_corsair_v2w(dev),
            Self::CorsairVirtuosoXt => read_virtuoso(dev, product_id),
            Self::Cloud2 => read_cloud2(dev),
            Self::Cloud2Kingston => read_cloud2_kingston(dev),
            Self::CloudFlight => read_cloud_flight(dev),
            Self::CloudAlphaS => read_alpha_s(dev),
            Self::CloudAlphaWireless => read_alpha_wireless(dev),
            Self::CloudAlpha2 => read_alpha2(dev),
            Self::Cloud3 => Ok((None, None)),
            Self::Cloud3SWireless => read_cloud3s(dev),
        }
    }

    fn set_sidetone(&self, dev: &HidDevice, product_id: u16, level: u8) -> Result<(), String> {
        match self {
            Self::CorsairVoid => {
                let mapped = map_range(i32::from(level), 0, 128, 200, 255) as u8;
                let mut data = [0u8; 64];
                data[..12].copy_from_slice(&[
                    0xff, 0x0b, 0x00, 0xff, 0x04, 0x0e, 0xff, 0x05, 0x01, 0x04, 0x00, mapped,
                ]);
                dev.send_feature_report(&data)
                    .map_err(|error| format!("HID feature report failed: {error}"))
            }
            Self::CorsairVoidV2W => {
                v2w_handshake(dev, true)?;
                let mapped = map_range(i32::from(level), 0, 128, 0, 1000);
                let value = round_to_multiples(mapped as u32, 10);
                // ANC has to be off for sidetone; level 0 flips both flags.
                let mut anc = v2w_request(HEADSET_ENDPOINT, 0x01, 0xd1);
                let mut toggle = v2w_request(HEADSET_ENDPOINT, 0x01, 0x46);
                if level == 0 {
                    toggle[6] = 0x01;
                    anc[6] = 0x01;
                }
                hid_write(dev, &anc)?;
                hid_write(dev, &toggle)?;
                let mut data = v2w_request(HEADSET_ENDPOINT, 0x01, 0x47);
                data[6] = (value & 0xff) as u8;
                data[7] = ((value >> 8) & 0xff) as u8;
                hid_write(dev, &data)
            }
            Self::CorsairVirtuosoXt => {
                let (target, _) = virtuoso_resolve_target(dev, product_id)?;
                with_software_mode(dev, target, || {
                    bragi_write_property(
                        dev,
                        target,
                        PROP_SIDETONE_ENABLED,
                        u32::from(u8::from(level > 0)),
                    )
                    .map_err(BragiError::message)?;
                    if level > 0 {
                        let mapped = map_range(i32::from(level), 0, 128, 0, 1000);
                        let value = round_to_multiples(mapped as u32, 10);
                        bragi_write_property(dev, target, PROP_SIDETONE_VOLUME, value)
                            .map_err(BragiError::message)?;
                    }
                    Ok(())
                })
            }
            Self::Cloud2Kingston => kingston_fire_and_forget(dev, 0x19, u8::from(level > 0)),
            Self::CloudAlphaS => {
                // The control box toggles, so only send when the state differs.
                let status = alpha_s_command(dev, 0x01, 0x09, 0)?;
                if (byte(&status, ALPHA_S_STATUS_FLAGS) & 0x01 != 0) != (level > 0) {
                    alpha_s_command(dev, 0x01, 0x07, 0)?;
                }
                Ok(())
            }
            Self::CloudAlphaWireless => {
                alpha_w_write(dev, 0x10, u8::from(level > 0))?;
                if level > 0 {
                    alpha_w_write(dev, 0x11, level)?;
                }
                Ok(())
            }
            Self::CloudAlpha2 => {
                // The base station takes the whole audio settings block.
                let mut block = alpha2_audio_block(dev)?;
                let enabled = level > 0;
                block[ALPHA2_SIDETONE_ENABLED] = u8::from(enabled);
                if enabled {
                    let max = i32::from(ALPHA2_SIDETONE_DEVICE_MAX);
                    block[ALPHA2_SIDETONE_LEVEL] =
                        map_range(i32::from(level), 0, 128, 0, max).max(1) as u8;
                }
                alpha2_write_audio_block(dev, &block)
            }
            Self::Cloud3 => {
                let mut data = [0u8; 62];
                data[..3].copy_from_slice(&[0x20, 0x86, u8::from(level > 0)]);
                dev.send_feature_report(&data)
                    .map_err(|error| format!("HID feature report failed: {error}"))
            }
            Self::Cloud3SWireless => cloud3s_write(dev, 0x0d, &[u8::from(level > 0)]),
            Self::Cloud2 | Self::CloudFlight => Err(self.unsupported("sidetone")),
        }
    }

    fn set_inactive_time(
        &self,
        dev: &HidDevice,
        product_id: u16,
        minutes: u8,
    ) -> Result<(), String> {
        match self {
            Self::CorsairVoidV2W => {
                v2w_handshake(dev, true)?;
                let mut open_endpoint = v2w_request(HEADSET_ENDPOINT, 0x01, 0x0d);
                open_endpoint[6] = u8::from(minutes > 0);
                hid_write(dev, &open_endpoint)?;
                if minutes > 0 {
                    let timeout_ms = u32::from(minutes) * 60 * 1000;
                    let mut timer = v2w_request(HEADSET_ENDPOINT, 0x01, 0x0e);
                    timer[6..10].copy_from_slice(&timeout_ms.to_le_bytes());
                    hid_write(dev, &timer)?;
                }
                Ok(())
            }
            Self::CorsairVirtuosoXt => {
                let minutes = minutes.min(MAX_INACTIVE_MINUTES);
                let (target, _) = virtuoso_resolve_target(dev, product_id)?;
                with_software_mode(dev, target, || {
                    bragi_write_property(
                        dev,
                        target,
                        PROP_SLEEP_ENABLED,
                        u32::from(u8::from(minutes > 0)),
                    )
                    .map_err(BragiError::message)?;
                    if minutes > 0 {
                        let timeout_ms = u32::from(minutes) * 60 * 1000;
                        bragi_write_property(dev, target, PROP_SLEEP_TIMEOUT, timeout_ms)
                            .map_err(BragiError::message)?;
                    }
                    Ok(())
                })
            }
            Self::Cloud2 => cloud2_send(dev, 0x22, Some(minutes)).map(|_| ()),
            Self::Cloud2Kingston => kingston_send(dev, 0x18, minutes.min(30)).map(|_| ()),
            Self::CloudAlphaWireless => alpha_w_write(dev, 0x12, minutes),
            Self::Cloud3SWireless => {
                if minutes > CLOUD3S_INACTIVE_TIME_MAX {
                    return Err("Inactive time must be between 0 and 90 minutes".to_string());
                }
                let seconds = if minutes == 0 {
                    CLOUD3S_INACTIVE_TIME_NEVER
                } else {
                    u16::from(minutes) * 60
                };
                cloud3s_write(dev, 0x4a, &[(seconds >> 8) as u8, (seconds & 0xff) as u8])
            }
            _ => Err(self.unsupported("inactive time")),
        }
    }

    fn set_lights(&self, dev: &HidDevice, product_id: u16, on: bool) -> Result<(), String> {
        match self {
            // Inverted logic: 0x00 = on, 0x01 = off.
            Self::CorsairVoid => hid_write(dev, &[0xc8, if on { 0x00 } else { 0x01 }, 0x00]),
            Self::CorsairVirtuosoXt => {
                let (target, _) = virtuoso_resolve_target(dev, product_id)?;
                with_software_mode(dev, target, || {
                    let brightness = if on { BRIGHTNESS_MAX } else { 0 };
                    bragi_write_property(dev, target, PROP_BRIGHTNESS, u32::from(brightness))
                        .map_err(BragiError::message)
                })
            }
            _ => Err(self.unsupported("lights")),
        }
    }

    fn set_voice_prompts(&self, dev: &HidDevice, enabled: bool) -> Result<(), String> {
        match self {
            Self::CloudAlphaWireless => alpha_w_write(dev, 0x13, u8::from(enabled)),
            _ => Err(self.unsupported("voice prompts")),
        }
    }

    fn set_equalizer_preset(&self, dev: &HidDevice, preset: u8) -> Result<(), String> {
        match self {
            Self::CloudAlpha2 => {
                if preset >= ALPHA2_EQUALIZER_PRESETS {
                    return Err("Device only supports presets 0-2".to_string());
                }
                let mut block = alpha2_audio_block(dev)?;
                // The device counts its presets from one.
                block[ALPHA2_EQUALIZER_PRESET] = preset + 1;
                alpha2_write_audio_block(dev, &block)
            }
            _ => Err(self.unsupported("equalizer preset")),
        }
    }

    fn set_equalizer_curve(&self, dev: &HidDevice, curve: &[f64]) -> Result<(), String> {
        match self {
            Self::Cloud3SWireless => {
                if curve.len() != CLOUD3S_EQUALIZER_BANDS {
                    return Err("Device requires exactly 10 equalizer bands".to_string());
                }
                if curve.iter().any(|gain| !(-12.0..=12.0).contains(gain)) {
                    return Err("Gain values must be between -12 and +12".to_string());
                }
                for (band, gain) in curve.iter().enumerate() {
                    let raw = (gain * 100.0).round() as i32 as i16 as u16;
                    let params = [band as u8, (raw >> 8) as u8, (raw & 0xff) as u8];
                    let mut request = cloud3s_request(0x5f, CLOUD3S_ACCESS_WRITE, &params);
                    if band == CLOUD3S_EQUALIZER_BANDS - 1 {
                        request[CLOUD3S_EQUALIZER_APPLY_INDEX] = 0x01;
                    }
                    hid_write(dev, &request)?;
                }
                Ok(())
            }
            _ => Err(self.unsupported("equalizer")),
        }
    }

    fn set_notification_sound(&self, dev: &HidDevice, sound_id: u8) -> Result<(), String> {
        match self {
            Self::CorsairVoid => hid_write(dev, &corsair_void_notification_payload(sound_id)?),
            _ => Err(self.unsupported("notification sound")),
        }
    }

    fn read_controls(&self, dev: &HidDevice) -> Option<HeadsetControls> {
        match self {
            Self::CorsairVoid => {
                hid_write(dev, &[0xc9, 0x64]).ok()?;
                let (_, response) = hid_read(dev, 5, DEVICE_TIMEOUT_MS).ok()?;
                decode_void_battery(&response).ok()?;
                let muted = (byte(&response, 2) & 0x80) != 0;
                Some(HeadsetControls {
                    mic_muted: Some(muted),
                    ..Default::default()
                })
            }
            Self::CorsairVoidV2W => {
                v2w_handshake(dev, false).ok()?;
                v2w_flush(dev).ok()?;
                let req = v2w_request(HEADSET_ENDPOINT, 0x02, 0xa6);
                hid_write(dev, &req).ok()?;
                let (_, response) = hid_read(dev, 64, DEVICE_TIMEOUT_MS).ok()?;
                Some(HeadsetControls {
                    mic_muted: Some(byte(&response, 4) == 0x01),
                    ..Default::default()
                })
            }
            Self::CloudAlphaS => {
                let status = alpha_s_command(dev, 0x01, 0x09, 0).ok()?;
                let flags = byte(&status, ALPHA_S_STATUS_FLAGS);
                Some(HeadsetControls {
                    readable_caps: vec!["CAP_SIDETONE".to_string()],
                    sidetone: Some(if flags & 0x01 != 0 { 128 } else { 0 }),
                    mic_muted: Some((flags & 0x02) != 0),
                    ..Default::default()
                })
            }
            Self::CloudAlpha2 => {
                let block = alpha2_audio_block(dev).ok()?;
                let sidetone = if block[ALPHA2_SIDETONE_ENABLED] != 0 {
                    map_range(
                        i32::from(block[ALPHA2_SIDETONE_LEVEL]),
                        0,
                        i32::from(ALPHA2_SIDETONE_DEVICE_MAX),
                        0,
                        128,
                    ) as u8
                } else {
                    0
                };
                Some(HeadsetControls {
                    readable_caps: vec![
                        "CAP_SIDETONE".to_string(),
                        "CAP_EQUALIZER_PRESET".to_string(),
                    ],
                    sidetone: Some(sidetone),
                    equalizer_preset: Some(block[ALPHA2_EQUALIZER_PRESET] - 1),
                    ..Default::default()
                })
            }
            _ => None,
        }
    }
}

fn corsair_void_notification_payload(sound_id: u8) -> Result<[u8; 3], String> {
    if sound_id > 1 {
        return Err("Corsair Void only supports notification sound 0 or 1".to_string());
    }
    Ok([0xca, 0x02, sound_id])
}

fn read_corsair_void(dev: &HidDevice) -> Reading {
    hid_write(dev, &[0xc9, 0x64])?;
    let (_, response) = hid_read(dev, 5, DEVICE_TIMEOUT_MS)?;
    Ok((Some(decode_void_battery(&response)?), None))
}

fn read_corsair_v2w(dev: &HidDevice) -> Reading {
    v2w_handshake(dev, false)?;
    v2w_flush(dev)?;
    let request = v2w_request(HEADSET_ENDPOINT, 0x02, 0x0f);
    hid_write(dev, &request)?;
    let mut response = hid_read(dev, 64, DEVICE_TIMEOUT_MS)?.1;
    let mut vendor_level = u16_le(&response, 4);
    // The receiver sometimes answers with the paired headset ID instead of the
    // level; re-request until the value is plausible.
    for _ in 0..3 {
        if vendor_level != 0 && vendor_level <= 1000 {
            break;
        }
        hid_write(dev, &request)?;
        response = hid_read(dev, 64, DEVICE_TIMEOUT_MS)?.1;
        vendor_level = u16_le(&response, 4);
    }
    if vendor_level == 0 || vendor_level > 1000 {
        return Ok((Some(BatteryReading::UNAVAILABLE), None));
    }
    Ok((Some(BatteryReading::available(i32::from(vendor_level / 10))), None))
}

fn read_virtuoso(dev: &HidDevice, product_id: u16) -> Reading {
    let (target, level) = virtuoso_resolve_target(dev, product_id)?;
    if level > BATTERY_LEVEL_MAX {
        return Err(format!("Battery level out of range: {level}"));
    }
    // Charge state is advisory: a firmware without it still yields a level.
    let charging =
        matches!(bragi_read_property(dev, target, PROP_BATTERY_STATUS, DEVICE_TIMEOUT_MS), Ok(1));
    let percent = (level / 10) as i32;
    let reading =
        if charging { BatteryReading::charging(Some(percent)) } else { BatteryReading::available(percent) };
    Ok((Some(reading), None))
}

fn read_cloud2(dev: &HidDevice) -> Reading {
    let level = cloud2_send(dev, 0x02, None)?;
    let charging = cloud2_send(dev, 0x03, None)?;
    let percent = i32::from(byte(&level, 7));
    let reading = if byte(&charging, 4) == 1 {
        BatteryReading::charging(Some(percent))
    } else {
        BatteryReading::available(percent)
    };
    Ok((Some(reading), None))
}

fn read_cloud2_kingston(dev: &HidDevice) -> Reading {
    let level = kingston_send(dev, 0x02, 0)?;
    let charging = kingston_send(dev, 0x03, 0)?;
    let percent = i32::from(byte(&level, 7));
    let reading = if byte(&charging, 4) == 1 {
        BatteryReading::charging(Some(percent))
    } else {
        BatteryReading::available(percent)
    };
    Ok((Some(reading), None))
}

fn read_cloud_flight(dev: &HidDevice) -> Reading {
    let mut request = [0u8; 20];
    request[..3].copy_from_slice(&[0x21, 0xff, 0x05]);
    hid_write(dev, &request)?;
    let (read, response) = hid_read(dev, 20, 2000)?;
    if read != 0x0f && read != 0x14 {
        return Err("Unexpected response length".to_string());
    }
    Ok((Some(flight_battery(u16_be(&response, 3))), None))
}

fn read_alpha_s(dev: &HidDevice) -> Reading {
    let status = alpha_s_command(dev, 0x01, 0x09, 0)?;
    // A malformed chat-mix block should not hide the headset itself.
    Ok((None, alpha_s_chatmix(&status).ok()))
}

fn read_alpha_wireless(dev: &HidDevice) -> Reading {
    let connection = alpha_w_request(dev, 0x03, None)?;
    if byte(&connection, 3) == 0x01 {
        return Err("Headset not connected".to_string());
    }
    let charging = alpha_w_request(dev, 0x0c, None)?;
    if byte(&charging, 3) == 0x01 {
        return Ok((Some(BatteryReading::charging(None)), None));
    }
    let battery = alpha_w_request(dev, 0x0b, None)?;
    Ok((Some(BatteryReading::available(i32::from(byte(&battery, 3)))), None))
}

fn read_alpha2(dev: &HidDevice) -> Reading {
    let connection = alpha2_command(dev, &[0x52, 0x01], 0x53)?;
    if byte(&connection, 2) == 0x00 {
        return Err("Headset not connected".to_string());
    }
    let battery = alpha2_command(dev, &[0x50, 0x02], 0x51)?;
    let level = i32::from(byte(&battery, 2));
    if level > 100 {
        return Err("Battery level out of range".to_string());
    }
    let reading = if byte(&battery, 3) == 0x01 {
        BatteryReading::charging(Some(level))
    } else {
        BatteryReading::available(level)
    };
    let chatmix = alpha2_audio_block(dev).ok().and_then(|block| alpha2_chatmix(&block).ok());
    Ok((Some(reading), chatmix))
}

fn read_cloud3s(dev: &HidDevice) -> Reading {
    let link = cloud3s_query(dev, 0x02, 1)?;
    if byte(&link, 6) != 0x02 {
        return Err("Headset not connected".to_string());
    }
    let battery = cloud3s_query(dev, 0x06, 3)?;
    let level = i32::from(byte(&battery, 6));
    if level > 100 {
        return Err("Headset not connected".to_string());
    }
    let charging = cloud3s_query(dev, 0x48, 1)?;
    let reading = if byte(&charging, 6) == 0x01 {
        BatteryReading::charging(Some(level))
    } else {
        BatteryReading::available(level)
    };
    Ok((Some(reading), None))
}

// ============================================================================
// Pure decoders
// ============================================================================

fn decode_void_battery(response: &[u8]) -> Result<BatteryReading, String> {
    let status = byte(response, 4);
    if status == 0 {
        return Err("Headset not connected to wireless receiver".to_string());
    }
    let charging = status == 4 || status == 5;
    if status != 1 && status != 2 && !charging {
        return Err(format!("Unknown status byte: {status}"));
    }
    // Bit 7 flags the boom microphone being up; it is not part of the level.
    let level = i32::from(byte(response, 2) & 0x7f);
    if charging {
        return Ok(BatteryReading::charging(Some(level)));
    }
    Ok(BatteryReading {
        status: BATTERY_AVAILABLE,
        level: Some(level),
        time_to_empty_min: (level > 0).then(|| level * 720 / 100),
    })
}

/// `HyperXCloudFlight::estimateBatteryLevel()` polynomial, input in millivolts.
fn flight_estimate_level(voltage: u16) -> f64 {
    if voltage <= 3648 {
        return 0.00125 * f64::from(voltage);
    }
    if voltage > 3975 {
        return 100.0;
    }
    let v = f64::from(voltage);
    0.00000002547505 * v.powi(4) - 0.0003900299 * v.powi(3) + 2.238321 * v * v - 5706.256 * v
        + 5_452_299.0
}

fn flight_battery(voltage: u16) -> BatteryReading {
    if voltage > 0x100b {
        return BatteryReading::charging(None);
    }
    BatteryReading::available(flight_estimate_level(voltage).round() as i32)
}

// ============================================================================
// Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_exact_vendor_and_product_ids() {
        assert_eq!(Model::for_ids(VENDOR_CORSAIR, 0x1b1c), Some(Model::CorsairVoid));
        assert_eq!(Model::for_ids(VENDOR_CORSAIR, 0x0a56), Some(Model::CorsairVoid));
        assert_eq!(Model::for_ids(VENDOR_CORSAIR, 0x2a08), Some(Model::CorsairVoidV2W));
        assert_eq!(Model::for_ids(VENDOR_CORSAIR, 0x0a64), Some(Model::CorsairVirtuosoXt));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x0696), Some(Model::Cloud2));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x018b), Some(Model::Cloud2));
        assert_eq!(Model::for_ids(VENDOR_KINGSTON, 0x1718), Some(Model::Cloud2Kingston));
        assert_eq!(Model::for_ids(VENDOR_KINGSTON, 0x16c4), Some(Model::CloudFlight));
        assert_eq!(Model::for_ids(VENDOR_KINGSTON, 0x16ed), Some(Model::CloudAlphaS));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x098d), Some(Model::CloudAlphaWireless));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x08be), Some(Model::CloudAlpha2));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x089d), Some(Model::Cloud3));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x03cc), Some(Model::Cloud3));
        assert_eq!(Model::for_ids(VENDOR_HP, 0x02cc), Some(Model::Cloud3SWireless));
        // Wrong vendor with a known product ID, and unrelated hardware.
        assert_eq!(Model::for_ids(VENDOR_HP, 0x2a08), None);
        assert_eq!(Model::for_ids(VENDOR_CORSAIR, 0x0696), None);
        assert_eq!(Model::for_ids(0x046d, 0x0af7), None);
    }

    #[test]
    fn usage_and_interface_filters_follow_upstream() {
        // Corsair Void: battery/lights on 0xffc5, sidetone on 0xff00.
        assert!(Model::CorsairVoid.accepts_interface(0xffc5, 0x01, 3));
        assert!(Model::CorsairVoid.accepts_interface(0xff00, 0x01, 0));
        assert!(!Model::CorsairVoid.accepts_interface(0x01, 0x06, 1));
        // An unreported usage page keeps the device.
        assert!(Model::CorsairVoid.accepts_interface(0, 0, 3));
        assert!(!Model::CorsairVoid.accepts_interface(0, 0, 7));
        assert!(Model::CorsairVoidV2W.accepts_interface(0, 0, 4));
        assert!(!Model::CorsairVoidV2W.accepts_interface(0, 0, 0));
        assert!(Model::CorsairVirtuosoXt.accepts_interface(0xff42, 0x01, 3));
        assert!(!Model::CorsairVirtuosoXt.accepts_interface(0xffc5, 0x01, 3));
        assert!(Model::Cloud2.accepts_interface(0xff90, 0x0303, 0));
        assert!(!Model::Cloud2.accepts_interface(0x01, 0x06, 0));
        assert!(Model::CloudAlphaS.accepts_interface(0xff13, 0x01, 5));
        assert!(Model::CloudAlpha2.accepts_interface(0xff13, 0xff00, 2));
        assert!(Model::Cloud3SWireless.accepts_interface(0x01c0, 0x01, 3));
        // Models without a capability detail accept every collection.
        assert!(Model::CloudFlight.accepts_interface(0x01, 0x06, 1));
    }

    #[test]
    fn virtuoso_sidetone_capability_depends_on_product_id() {
        let caps = |pid| Model::CorsairVirtuosoXt.capabilities(pid);
        assert!(caps(PID_XT_WIRELESS).contains(&CAP_SIDETONE));
        assert!(caps(PID_XT_WIRED).contains(&CAP_SIDETONE));
        assert!(!caps(0x0a3e).contains(&CAP_SIDETONE));
        assert!(!caps(0x0a3d).contains(&CAP_SIDETONE));
        assert!(caps(0x0a3e).contains(&CAP_BATTERY_STATUS));
    }

    #[test]
    fn decodes_corsair_void_battery_packets() {
        // [100, 0, level, 177, status]
        let available = decode_void_battery(&[100, 0, 55, 177, 1]).unwrap();
        assert_eq!(available.status, "BATTERY_AVAILABLE");
        assert_eq!(available.level, Some(55));
        assert_eq!(available.time_to_empty_min, Some(396));

        assert_eq!(decode_void_battery(&[100, 0, 8, 177, 2]).unwrap().level, Some(8));
        let charging = decode_void_battery(&[100, 0, 84, 177, 4]).unwrap();
        assert_eq!(charging.status, "BATTERY_CHARGING");
        assert_eq!(charging.level, Some(84));
        assert_eq!(charging.time_to_empty_min, None);
        // Bit 7 is the microphone-up flag, not part of the level.
        assert_eq!(decode_void_battery(&[100, 0, 0x80 | 42, 177, 1]).unwrap().level, Some(42));
        // Status 0 means the headset is not linked; unknown statuses error.
        assert!(decode_void_battery(&[100, 0, 50, 177, 0]).is_err());
        assert!(decode_void_battery(&[100, 0, 50, 177, 9]).is_err());
        assert!(decode_void_battery(&[]).is_err());
    }

    #[test]
    fn level_mapping_and_rounding_match_upstream() {
        // V2 receiver reports 1-1000 little-endian; 872 is 87 %.
        let mut packet = vec![0u8; 64];
        packet[4] = 0x68;
        packet[5] = 0x03;
        assert_eq!(u16_le(&packet, 4), 872);
        assert_eq!(i32::from(u16_le(&packet, 4) / 10), 87);
        // Corsair sidetone: 0-128 -> 200-255.
        assert_eq!(map_range(0, 0, 128, 200, 255), 200);
        assert_eq!(map_range(64, 0, 128, 200, 255), 227);
        assert_eq!(map_range(128, 0, 128, 200, 255), 255);
        // Wireless V2 sidetone: 0-128 -> 0-1000 in steps of 10.
        assert_eq!(map_range(64, 0, 128, 0, 1000), 500);
        assert_eq!(round_to_multiples(494, 10), 490);
        assert_eq!(round_to_multiples(496, 10), 500);
        assert_eq!(round_to_multiples(128, 0), 128);
    }

    #[test]
    fn request_layouts_match_upstream_bytes() {
        let hp = {
            let mut request = [0u8; CLOUD2_WRITE_SIZE];
            request[..5].copy_from_slice(&[0x06, 0xff, 0xbb, 0x22, 30]);
            request
        };
        assert_eq!(&hp[..6], &[0x06, 0xff, 0xbb, 0x22, 30, 0]);

        let kingston = kingston_request(0x18, 30);
        assert_eq!(kingston.len(), 62);
        assert_eq!(
            &kingston[..17],
            &[0x06, 0x00, 0x02, 0x00, 0x9a, 0x00, 0x00, 0x68, 0x4a, 0x8e, 0x0a, 0x00, 0x00,
              0x00, 0xbb, 0x18, 30]
        );

        assert_eq!(&alpha_w_packet(0x13, Some(1))[..4], &[0x21, 0xbb, 0x13, 0x01]);
        assert_eq!(&cloud3s_request(0x0d, CLOUD3S_ACCESS_WRITE, &[1])[..7], &[
            0x0c, 0x02, 0x03, 0x00, 0x00, 0x0d, 0x01
        ]);
    }

    #[test]
    fn decodes_hyperx_battery_replies() {
        // Cloud II Wireless: level at byte 7, voltage at 5-6, charging at 4.
        let mut level = [0u8; CLOUD2_READ_SIZE];
        level[..4].copy_from_slice(&[0x06, 0xff, 0xbb, 0x02]);
        level[5] = 0x0f;
        level[6] = 0xa0;
        level[7] = 61;
        assert_eq!(byte(&level, 7), 61);
        assert_eq!((u16::from(level[5]) << 8) | u16::from(level[6]), 4000);
        // Cloud II Kingston: level at byte 7 of a 0x0B report.
        let mut kingston = [0u8; KINGSTON_READ_SIZE];
        kingston[..4].copy_from_slice(&[0x0b, 0x00, 0xbb, 0x02]);
        kingston[7] = 44;
        assert_eq!(byte(&kingston, 7), 44);
        // Cloud Alpha 2: level, charge state and voltage (little-endian).
        let mut alpha2 = [0u8; ALPHA2_MSG_SIZE];
        alpha2[..4].copy_from_slice(&[0x51, 0x02, 42, 0x01]);
        alpha2[6] = 0x0e;
        alpha2[7] = 0x10;
        assert_eq!((i32::from(alpha2[2]), alpha2[3], u16_le(&alpha2, 6)), (42, 1, 4110));
        // Cloud III S: percent at 6, voltage big-endian at 7-8.
        let mut cloud3s = [0u8; CLOUD3S_MSG_SIZE];
        cloud3s[..6].copy_from_slice(&[0x0c, 0x02, 0x03, 0x01, 0x00, 0x06]);
        cloud3s[6] = 77;
        cloud3s[7] = 0x0f;
        cloud3s[8] = 0xa0;
        assert_eq!((byte(&cloud3s, 6), u16_be(&cloud3s, 7)), (77, 4000));
    }

    #[test]
    fn estimates_cloud_flight_level_from_voltage() {
        // Charging threshold is 0x100B (4107 mV).
        assert_eq!(flight_battery(0x100c).status, "BATTERY_CHARGING");
        assert_eq!(flight_battery(0x100c).level, None);
        assert_eq!(flight_battery(3600).level, Some(5));
        assert_eq!(flight_battery(4000).level, Some(100));
        assert!((0..=100).contains(&flight_battery(3800).level.unwrap()));
    }

    #[test]
    fn decodes_chatmix_blocks() {
        let mut status = [0u8; ALPHA_S_MSG_SIZE];
        status[ALPHA_S_STATUS_FLAGS] = 0x03;
        // Game 0 dB, chat -10 dB -> attenuation steps 0 and -3.
        status[ALPHA_S_STATUS_CHAT_DB] = 0xf6;
        assert_eq!(alpha_s_chatmix(&status).unwrap(), 40);
        status[ALPHA_S_STATUS_CHAT_DB + 1] = 0x00;
        assert_eq!(alpha_s_chatmix(&status).unwrap(), 40);
        assert_eq!(alpha_s_attenuation_step(-41.0), -8);
        assert_eq!(alpha_s_attenuation_step(-25.0), -6);
        assert_eq!(alpha_s_attenuation_step(-0.5), 0);

        let mut block = [0u8; ALPHA2_AUDIO_BLOCK_SIZE];
        block[ALPHA2_SIDETONE_ENABLED] = 1;
        block[ALPHA2_SIDETONE_LEVEL] = 10;
        block[ALPHA2_EQUALIZER_PRESET] = 2;
        block[ALPHA2_CHATMIX] = 0x80;
        assert_eq!(alpha2_chatmix(&block).unwrap(), 64);
        block[ALPHA2_CHATMIX] = 0x7b;
        assert_eq!(alpha2_chatmix(&block).unwrap(), 0);
        block[ALPHA2_CHATMIX] = 0x85;
        assert_eq!(alpha2_chatmix(&block).unwrap(), 128);
        block[ALPHA2_CHATMIX] = 0x70;
        assert!(alpha2_chatmix(&block).is_err());
    }

    #[test]
    fn cloud_iii_s_inactive_time_and_equalizer_packets() {
        assert_eq!(CLOUD3S_INACTIVE_TIME_NEVER, 0x7ac0);
        let seconds = 90u16 * 60;
        assert_eq!([(seconds >> 8) as u8, (seconds & 0xff) as u8], [0x15, 0x18]);

        // The last equalizer band carries the apply flag at offset 9.
        let raw = (-150i16) as u16;
        let mut request =
            cloud3s_request(0x5f, CLOUD3S_ACCESS_WRITE, &[9, (raw >> 8) as u8, (raw & 0xff) as u8]);
        request[CLOUD3S_EQUALIZER_APPLY_INDEX] = 0x01;
        assert_eq!(&request[5..10], &[0x5f, 9, 0xff, 0x6a, 0x01]);
    }

    #[test]
    fn bragi_replies_ignore_volume_events_and_foreign_senders() {
        let mut volume_event = [0u8; 64];
        volume_event[..3].copy_from_slice(&[0x0e, 0x01, 0x02]);
        assert!(!bragi_reply_matches(&volume_event, TARGET_HEADSET, BRAGI_GET));

        let mut reply = [0u8; 64];
        reply[..3].copy_from_slice(&[REPORT_ID_IN, 0x00, BRAGI_GET]);
        assert!(!bragi_reply_matches(&reply, TARGET_HEADSET, BRAGI_GET));
        assert!(bragi_reply_matches(&reply, TARGET_SELF, BRAGI_GET));
        reply[1] = 0x01;
        assert!(bragi_reply_matches(&reply, TARGET_HEADSET, BRAGI_GET));
        assert!(!bragi_reply_matches(&reply, TARGET_HEADSET, BRAGI_SET));
    }

    #[test]
    fn corsair_void_notification_sound_encodes_sound_0_and_1() {
        assert_eq!(corsair_void_notification_payload(0).unwrap(), [0xca, 0x02, 0x00]);
        assert_eq!(corsair_void_notification_payload(1).unwrap(), [0xca, 0x02, 0x01]);
        assert!(corsair_void_notification_payload(2).is_err());
    }
}
