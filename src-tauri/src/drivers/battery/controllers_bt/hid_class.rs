//! Standard HID battery collections (hid_battery_class.cpp / generic.cpp).

use std::collections::{HashMap, HashSet};

use hidapi::{DeviceInfo, HidApi, HidDevice, MAX_REPORT_DESCRIPTOR_SIZE};

use super::playstation_switch::is_playstation;
use super::{
    build_device, clamp100, is_bluetooth, product_name, BatteryReading, NINTENDO_VENDOR_ID,
    SWITCH_PRO_PRODUCT_ID,
};
use crate::drivers::open_info;
use crate::models::BatteryDevice;

/// Control reports are small; the buffer only has to hold one HID report.
const MAX_REPORT_BYTES: usize = 512;

/// A declared report count can be huge in a broken descriptor. Only the first
/// entries can ever be battery usages, and the offsets still advance by the
/// full declared count.
const MAX_USAGES_PER_ITEM: u32 = 1024;

const HID_FALLBACK_READ_MS: i32 = 30;

/// `hid_battery_class.cpp` only reads models whose battery Windows surfaces as
/// a HID battery device.
const HID_BATTERY_MODELS: [(u16, u16, &str, &str); 1] = [(0x3654, 0x4A55, "QCY H3 Pro", "headset")];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FieldKind {
    Percent,
    Charging,
}

#[derive(Clone, Copy, Debug)]
struct ReportField {
    is_feature: bool,
    report_id: u8,
    usage: u16,
    bit_offset: u32,
    bit_size: u8,
    logical_min: i32,
    logical_max: i32,
    kind: FieldKind,
}

#[derive(Clone, Copy, Debug)]
struct Globals {
    usage_page: u16,
    report_id: u8,
    report_size: u32,
    report_count: u32,
    logical_min: i32,
    logical_max: i32,
}

impl Default for Globals {
    fn default() -> Self {
        Self {
            usage_page: 0,
            report_id: 0,
            report_size: 0,
            report_count: 0,
            logical_min: 0,
            // The C++ fallback starts from this range and only scales when a
            // descriptor declares a different maximum.
            logical_max: 100,
        }
    }
}

#[derive(Clone, Debug)]
struct RawReport {
    data: Vec<u8>,
    /// 1 for control getters (they keep the report ID byte), 0 for an
    /// unnumbered interrupt read on Windows/Linux where HIDAPI strips it.
    payload_start: usize,
}

/// Battery Strength (Generic Device Controls), Absolute State Of Charge and
/// Remaining Capacity (Battery System). `Power Device` (0x84) collections nest
/// Battery System usages, so they are found here too.
fn battery_field_kind(usage_page: u16, usage: u16) -> Option<FieldKind> {
    match (usage_page, usage) {
        (0x06, 0x20) | (0x85, 0x65) | (0x85, 0x66) => Some(FieldKind::Percent),
        (0x85, 0x44) | (0x85, 0x45) | (0x85, 0x46) | (0x85, 0xD0) => Some(FieldKind::Charging),
        _ => None,
    }
}

fn resolve_usage(data: &[u8], value: u32, usage_page: u16) -> (u16, u16) {
    if data.len() == 4 {
        ((value >> 16) as u16, value as u16)
    } else {
        (usage_page, value as u16)
    }
}

/// Scans a raw HID report descriptor for battery percentage and charge-state
/// fields, tracking the bit offset of input and feature reports separately so
/// a field can be read straight out of a report buffer.
fn parse_battery_fields(descriptor: &[u8]) -> Vec<ReportField> {
    let mut fields = Vec::new();
    let mut globals = Globals::default();
    let mut saved_globals: Vec<Globals> = Vec::new();
    let mut usages: Vec<(u16, u16)> = Vec::new();
    let mut usage_min: Option<(u16, u16)> = None;
    let mut usage_max: Option<u16> = None;
    let mut offsets: HashMap<(bool, u8), u32> = HashMap::new();
    let mut index = 0usize;

    while index < descriptor.len() {
        let prefix = descriptor[index];
        index += 1;

        // Long item: skip the data size byte and its payload.
        if prefix == 0xFE {
            let Some(&length) = descriptor.get(index) else {
                break;
            };
            index = index.saturating_add(1 + usize::from(length));
            continue;
        }

        let data_size = match prefix & 0x03 {
            3 => 4,
            size => usize::from(size),
        };
        let Some(data) = descriptor.get(index..index.saturating_add(data_size)) else {
            break;
        };
        index += data_size;

        let unsigned = data.iter().enumerate().fold(0u32, |value, (byte, item)| {
            value | (u32::from(*item) << (8 * byte))
        });
        let signed = match data {
            [a] => i32::from(*a as i8),
            [a, b] => i32::from(i16::from_le_bytes([*a, *b])),
            [a, b, c, d] => i32::from_le_bytes([*a, *b, *c, *d]),
            _ => 0,
        };

        let item_type = (prefix >> 2) & 0x03;
        let tag = (prefix >> 4) & 0x0F;

        match item_type {
            // Global
            1 => match tag {
                0 => globals.usage_page = unsigned as u16,
                1 => globals.logical_min = signed,
                2 => globals.logical_max = signed,
                7 => globals.report_size = unsigned,
                8 => globals.report_id = unsigned as u8,
                9 => globals.report_count = unsigned,
                0x0A => saved_globals.push(globals),
                0x0B => {
                    if let Some(restored) = saved_globals.pop() {
                        globals = restored;
                    }
                }
                _ => {}
            },
            // Local: Usage, Usage Minimum, Usage Maximum. Local items apply
            // only to the next main item and are cleared below.
            2 => match tag {
                0 => usages.push(resolve_usage(data, unsigned, globals.usage_page)),
                1 => usage_min = Some(resolve_usage(data, unsigned, globals.usage_page)),
                2 => usage_max = Some(unsigned as u16),
                _ => {}
            },
            // Main
            0 => {
                if tag == 0x08 || tag == 0x0B {
                    let is_feature = tag == 0x0B;
                    let key = (is_feature, globals.report_id);
                    let mut offset = offsets.get(&key).copied().unwrap_or(0);
                    let count = globals.report_count.min(MAX_USAGES_PER_ITEM);
                    let logical_min = globals.logical_min;
                    let logical_max = globals.logical_max;

                    for k in 0..count {
                        let usage = if usages.is_empty() {
                            usage_min.map(|(page, min_usage)| {
                                let max_usage = usage_max.unwrap_or(min_usage);
                                (page, min_usage.saturating_add(k as u16).min(max_usage))
                            })
                        } else {
                            // A usage list is matched by position; the last
                            // entry repeats, as in the C++ descriptor scan.
                            let position = (k as usize).min(usages.len() - 1);
                            usages.get(position).copied()
                        };

                        if let Some((usage_page, usage)) = usage {
                            if let Some(kind) = battery_field_kind(usage_page, usage) {
                                if (1..=16).contains(&globals.report_size) {
                                    fields.push(ReportField {
                                        is_feature,
                                        report_id: globals.report_id,
                                        usage,
                                        bit_offset: offset,
                                        bit_size: globals.report_size as u8,
                                        logical_min,
                                        logical_max,
                                        kind,
                                    });
                                }
                            }
                        }
                        offset = offset.saturating_add(globals.report_size);
                    }

                    if globals.report_count > count {
                        offset = offset.saturating_add(
                            globals
                                .report_size
                                .saturating_mul(globals.report_count - count),
                        );
                    }
                    offsets.insert(key, offset);
                }
                usages.clear();
                usage_min = None;
                usage_max = None;
            }
            _ => {}
        }
    }

    fields
}

fn descriptor_fields(device: &HidDevice) -> Option<Vec<ReportField>> {
    let mut descriptor = vec![0u8; MAX_REPORT_DESCRIPTOR_SIZE];
    let size = device.get_report_descriptor(&mut descriptor).ok()?;
    if size == 0 || size > descriptor.len() {
        return None;
    }
    let fields = parse_battery_fields(&descriptor[..size]);
    (!fields.is_empty()).then_some(fields)
}

fn read_feature_report(device: &HidDevice, report_id: u8) -> Option<RawReport> {
    let mut buffer = vec![0u8; MAX_REPORT_BYTES];
    buffer[0] = report_id;
    let size = device.get_feature_report(&mut buffer).ok()?;
    if size == 0 || size > buffer.len() {
        return None;
    }
    buffer.truncate(size);
    Some(RawReport {
        data: buffer,
        payload_start: 1,
    })
}

fn read_input_report(device: &HidDevice, report_id: u8) -> Option<RawReport> {
    // HIDAPI's control getters keep the report ID byte (0 for unnumbered).
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        let mut buffer = vec![0u8; MAX_REPORT_BYTES];
        buffer[0] = report_id;
        if let Ok(size) = device.get_input_report(&mut buffer) {
            if size > 0 && size <= buffer.len() && buffer[0] == report_id {
                buffer.truncate(size);
                return Some(RawReport {
                    data: buffer,
                    payload_start: 1,
                });
            }
        }
    }

    // Interrupt report as the fallback: on Windows/Linux HIDAPI strips the
    // synthetic zero report ID of unnumbered reports.
    let mut buffer = vec![0u8; MAX_REPORT_BYTES];
    let size = device
        .read_timeout(&mut buffer, HID_FALLBACK_READ_MS)
        .ok()?;
    if size == 0 || size > buffer.len() {
        return None;
    }
    buffer.truncate(size);
    let payload_start = if report_id == 0 {
        0
    } else if buffer[0] == report_id {
        1
    } else {
        return None;
    };
    Some(RawReport {
        data: buffer,
        payload_start,
    })
}

fn cached_report(
    device: &HidDevice,
    field: &ReportField,
    cache: &mut HashMap<(bool, u8), Option<RawReport>>,
) -> Option<RawReport> {
    let key = (field.is_feature, field.report_id);
    if let Some(cached) = cache.get(&key) {
        return cached.clone();
    }
    let report = if field.is_feature {
        read_feature_report(device, field.report_id)
    } else {
        read_input_report(device, field.report_id)
    };
    cache.insert(key, report.clone());
    report
}

/// Reads the unsigned value of a field out of a report buffer.
fn field_value(report: &RawReport, field: &ReportField) -> Option<u32> {
    let bit_size = u32::from(field.bit_size);
    if bit_size == 0 || bit_size > 16 {
        return None;
    }
    let start_bit = u32::try_from(report.payload_start)
        .ok()?
        .checked_mul(8)?
        .checked_add(field.bit_offset)?;
    let shift = start_bit % 8;
    let needed = usize::try_from((shift + bit_size).div_ceil(8)).ok()?;
    let start_byte = usize::try_from(start_bit / 8).ok()?;
    let end_byte = start_byte.checked_add(needed)?;
    let bytes = report.data.get(start_byte..end_byte)?;

    let mut raw = 0u32;
    for (byte, value) in bytes.iter().enumerate() {
        raw |= u32::from(*value) << (8 * byte);
    }
    let mask = (1u32 << bit_size) - 1;
    Some((raw >> shift) & mask)
}

fn percent_from_value(value: u32, field: &ReportField, apple_quirk: bool) -> Option<i32> {
    let value = i64::from(value);
    // Apple devices report a plain percentage while declaring a 0-255 range.
    if apple_quirk && value <= 100 {
        return Some(value as i32);
    }

    let min = i64::from(field.logical_min);
    let max = i64::from(field.logical_max);
    if max > min && max != 100 && value > 100 {
        return Some(clamp100(((value - min) * 100 / (max - min)) as i32));
    }
    if (0..=100).contains(&value) {
        return Some(value as i32);
    }
    if max > min && value >= min && value <= max {
        return Some(clamp100(((value - min) * 100 / (max - min)) as i32));
    }
    None
}

/// Reads the first percentage field and the charge flags that share its report,
/// mirroring `ReadHidCharge`: 0x44 Charging, 0x45 Discharging, 0x46 Fully
/// Charged, 0xD0 AC Present.
fn read_battery_fields(
    device: &HidDevice,
    fields: &[ReportField],
    apple_quirk: bool,
) -> Option<BatteryReading> {
    if !fields.iter().any(|field| field.kind == FieldKind::Percent) {
        return None;
    }
    let mut cache: HashMap<(bool, u8), Option<RawReport>> = HashMap::new();

    for field in fields
        .iter()
        .filter(|field| field.kind == FieldKind::Percent)
    {
        let Some(report) = cached_report(device, field, &mut cache) else {
            continue;
        };
        let Some(value) = field_value(&report, field) else {
            continue;
        };
        let Some(percent) = percent_from_value(value, field, apple_quirk) else {
            continue;
        };

        let (mut charging, mut full, mut ac, mut discharging) = (false, false, false, false);
        for flag in fields.iter().filter(|flag| {
            flag.kind == FieldKind::Charging
                && flag.is_feature == field.is_feature
                && flag.report_id == field.report_id
        }) {
            if field_value(&report, flag).unwrap_or(0) == 0 {
                continue;
            }
            match flag.usage {
                0x44 => charging = true,
                0x45 => discharging = true,
                0x46 => full = true,
                0xD0 => ac = true,
                _ => {}
            }
        }

        return Some(BatteryReading {
            percent,
            charging: charging || full || (ac && !discharging),
        });
    }
    None
}

/// Level reported through a whole-device collection: page 0x85 (Battery
/// System) or 0x84 (Power Device, whose reports nest Battery System usages).
pub(super) fn probe_hid_battery_class(
    api: &HidApi,
    infos: &[DeviceInfo],
    devices: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    let mut seen: HashSet<(u16, u16)> = HashSet::new();

    for info in infos {
        let vendor_id = info.vendor_id();
        let product_id = info.product_id();
        if vendor_id == 0 && product_id == 0 {
            continue;
        }
        // Models listed by `hid_battery_class.cpp` are always candidates; for
        // everything else the collection itself has to be a battery / power
        // collection.
        if hid_battery_model(vendor_id, product_id).is_none()
            && !matches!(info.usage_page(), 0x84 | 0x85)
        {
            continue;
        }
        if !seen.insert((vendor_id, product_id)) {
            continue;
        }
        let Ok(device) = open_info(api, info) else {
            seen.remove(&(vendor_id, product_id));
            continue;
        };
        let Some(fields) = descriptor_fields(&device) else {
            seen.remove(&(vendor_id, product_id));
            continue;
        };
        let Some(reading) = read_battery_fields(&device, &fields, vendor_id == 0x05AC) else {
            seen.remove(&(vendor_id, product_id));
            continue;
        };
        let percent = generic_level(reading.percent, reading.charging);
        if percent < 0 {
            seen.remove(&(vendor_id, product_id));
            continue;
        }

        let (name, kind) = match hid_battery_model(vendor_id, product_id) {
            Some((name, kind)) => (name.to_string(), kind),
            None => {
                let name = product_name(info).unwrap_or_else(|| "Wireless device".to_string());
                let kind = collections_kind(infos, vendor_id, product_id)
                    .unwrap_or_else(|| guess_kind(&name));
                (name, kind)
            }
        };
        let via = if is_bluetooth(info) {
            "Bluetooth"
        } else {
            "USB cable"
        };
        devices.push(build_device(
            format!("hidbatt:{vendor_id:04x}:{product_id:04x}"),
            name,
            via,
            kind,
            BatteryReading {
                percent,
                charging: reading.charging,
            },
            "",
            0,
        ));
        claimed.insert((vendor_id, product_id));
    }
}

/// Generic HID battery fallback: any interface whose descriptor declares a
/// standard battery usage, except power collections and digitizers. Drawing
/// tablets are never polled (a battery read once flipped the Y axis of an
/// XP-Pen Deco Fun S).
pub(super) fn probe_generic_hid(
    api: &HidApi,
    infos: &[DeviceInfo],
    devices: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    let digitizers: HashSet<(u16, u16)> = infos
        .iter()
        .filter(|info| info.usage_page() == 0x0D)
        .map(|info| (info.vendor_id(), info.product_id()))
        .collect();
    let mut seen_keys: HashSet<String> = HashSet::new();

    for info in infos {
        let vendor_id = info.vendor_id();
        let product_id = info.product_id();
        if vendor_id == 0 && product_id == 0 {
            continue;
        }
        if claimed.contains(&(vendor_id, product_id))
            || digitizers.contains(&(vendor_id, product_id))
        {
            continue;
        }
        // PlayStation / Switch pads are handled above; power pages belong to
        // the HID battery class probe.
        if is_playstation(vendor_id, product_id)
            || (vendor_id == NINTENDO_VENDOR_ID && product_id == SWITCH_PRO_PRODUCT_ID)
        {
            continue;
        }
        if matches!(info.usage_page(), 0x84 | 0x85 | 0x0D) {
            continue;
        }

        let bluetooth = is_bluetooth(info);
        let key = if bluetooth {
            format!("bt:{}", path_hash(info))
        } else {
            format!("hid:{vendor_id:04X}:{product_id:04X}")
        };
        if seen_keys.contains(&key) {
            continue;
        }

        let Ok(device) = open_info(api, info) else {
            continue;
        };
        let Some(fields) = descriptor_fields(&device) else {
            continue;
        };
        let Some(reading) = read_battery_fields(&device, &fields, vendor_id == 0x05AC) else {
            continue;
        };
        let percent = generic_level(reading.percent, reading.charging);
        if percent < 0 {
            continue;
        }

        let name = product_name(info).unwrap_or_else(|| "Wireless device".to_string());
        let kind =
            collections_kind(infos, vendor_id, product_id).unwrap_or_else(|| guess_kind(&name));
        let via = if bluetooth { "Bluetooth" } else { "HID" };
        devices.push(build_device(
            key.clone(),
            name,
            via,
            kind,
            BatteryReading {
                percent,
                charging: reading.charging,
            },
            "",
            0,
        ));
        seen_keys.insert(key);
    }
}

/// A device that answers is never at a true 0%: an empty battery stops the
/// device long before it could report it, so a 0 comes from a battery field the
/// device declares but never fills in.
fn generic_level(percent: i32, charging: bool) -> i32 {
    if !(0..=100).contains(&percent) {
        return -1;
    }
    if percent == 0 && !charging {
        return -1;
    }
    percent
}

fn hid_battery_model(vendor_id: u16, product_id: u16) -> Option<(&'static str, &'static str)> {
    HID_BATTERY_MODELS
        .iter()
        .find(|(vid, pid, _, _)| *vid == vendor_id && *pid == product_id)
        .map(|(_, _, name, kind)| (*name, *kind))
}

/// Mouse > gamepad > keyboard, as in `KindFromCollections`.
fn collections_kind(infos: &[DeviceInfo], vendor_id: u16, product_id: u16) -> Option<&'static str> {
    let (mut mouse, mut gamepad, mut keyboard) = (false, false, false);
    for info in infos {
        if info.vendor_id() != vendor_id || info.product_id() != product_id {
            continue;
        }
        if info.usage_page() != 0x01 {
            continue;
        }
        match info.usage() {
            0x02 => mouse = true,
            0x04 | 0x05 => gamepad = true,
            0x06 => keyboard = true,
            _ => {}
        }
    }
    if mouse {
        Some("mouse")
    } else if gamepad {
        Some("controller")
    } else if keyboard {
        Some("keyboard")
    } else {
        None
    }
}

fn guess_kind(name: &str) -> &'static str {
    let name = name.to_ascii_lowercase();
    let has = |needle: &str| name.contains(needle);
    if has("mouse") || has("mice") || has("trackball") {
        "mouse"
    } else if has("keyboard") || has("keys") {
        "keyboard"
    } else if has("controller")
        || has("gamepad")
        || has("xbox")
        || has("dualsense")
        || has("dualshock")
        || has("joy-con")
    {
        "controller"
    } else if has("head")
        || has("buds")
        || has("pods")
        || has("ear")
        || has("wh-")
        || has("wf-")
        || has("audio")
        || has("speaker")
        || has("arctis")
        || has("cloud")
        || has("void")
        || has("virtuoso")
    {
        "headset"
    } else {
        "other"
    }
}

/// FNV-1a over the UTF-16 device path, the identity BatteryHub uses for the
/// Bluetooth generic keys.
fn path_hash(info: &DeviceInfo) -> u32 {
    let mut hash: u32 = 2_166_136_261;
    for unit in info.path().to_string_lossy().encode_utf16() {
        hash ^= u32::from(unit);
        hash = hash.wrapping_mul(16_777_619);
    }
    hash
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hid_battery_descriptor_reads_charge_flag_and_percentage() {
        let descriptor = [
            0x06, 0x85, 0x00, // Usage Page (Battery System)
            0x09, 0x44, // Usage (Charging)
            0x15, 0x00, // Logical Minimum (0)
            0x25, 0x01, // Logical Maximum (1)
            0x75, 0x01, // Report Size (1)
            0x95, 0x01, // Report Count (1)
            0x81, 0x02, // Input (Data, Variable, Absolute)
            0x06, 0x85, 0x00, // Usage Page (Battery System)
            0x09, 0x65, // Usage (Absolute State Of Charge)
            0x15, 0x00, // Logical Minimum (0)
            0x26, 0x64, 0x00, // Logical Maximum (100)
            0x75, 0x08, // Report Size (8)
            0x95, 0x01, // Report Count (1)
            0x81, 0x02, // Input (Data, Variable, Absolute)
        ];
        assert_eq!(descriptor.len(), 31);

        let fields = parse_battery_fields(&descriptor);
        assert_eq!(fields.len(), 2);
        let charge = fields
            .iter()
            .find(|field| field.kind == FieldKind::Charging)
            .expect("charging field");
        let percent = fields
            .iter()
            .find(|field| field.kind == FieldKind::Percent)
            .expect("percentage field");
        assert_eq!((charge.bit_offset, charge.bit_size), (0, 1));
        assert_eq!((percent.bit_offset, percent.bit_size), (1, 8));

        // Report ID 0 keeps its byte in the control report, so the payload
        // starts at index 1: bit 0 is Charging, bits 1..9 are 75%.
        let report = RawReport {
            data: vec![0x00, 0x97, 0x00],
            payload_start: 1,
        };
        assert_eq!(field_value(&report, charge), Some(1));
        assert_eq!(field_value(&report, percent), Some(75));
        assert_eq!(percent_from_value(75, percent, false), Some(75));
        // Above the declared 0-100 range the value is not a percentage.
        assert_eq!(percent_from_value(255, percent, false), None);

        // A 0-255 declared range is scaled to 0-100.
        let wide = ReportField {
            logical_min: 0,
            logical_max: 255,
            ..*percent
        };
        assert_eq!(percent_from_value(128, &wide, false), Some(50));

        let report = RawReport {
            data: vec![0x00, 0x96, 0x00],
            payload_start: 1,
        };
        assert_eq!(field_value(&report, charge), Some(0));
        assert_eq!(field_value(&report, percent), Some(75));
    }

    #[test]
    fn generic_level_drops_a_declared_but_unused_zero() {
        assert_eq!(generic_level(0, false), -1);
        assert_eq!(generic_level(0, true), 0);
        assert_eq!(generic_level(55, false), 55);
        assert_eq!(generic_level(-1, false), -1);
        assert_eq!(generic_level(101, true), -1);
    }
}
