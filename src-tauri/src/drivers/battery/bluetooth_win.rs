//! Native Windows Bluetooth / Bluetooth LE battery reader.
//!
//! This mirrors the Bluetooth path of WDBM's `generic.cpp` (`PollBluetooth`): Windows keeps the
//! level it read over HFP (classic) or the GATT Battery Service (LE) in the
//! `DEVPKEY_Bluetooth_Battery` device property - the same value Settings > Bluetooth & devices
//! shows. No vendor protocol is spoken and no external binary is run: the PnP device tree is
//! enumerated with SetupAPI only, which needs no crate beyond `std`.
//!
//! One physical device exposes several PnP nodes (a headset has a Hands-Free node next to its A2DP
//! node, classic and LE links can coexist). They are folded together by
//! `DEVPKEY_Device_ContainerId`, so every Bluetooth device is reported once, under a stable key.

use crate::models::BatteryDevice;

use super::BatteryDriver;
use hidapi::{DeviceInfo, HidApi};

/// `via` value written into every device this driver reports.
const VIA_BLUETOOTH: &str = "Bluetooth";

pub struct WindowsBluetoothBatteryDriver;

#[cfg(windows)]
impl BatteryDriver for WindowsBluetoothBatteryDriver {
    fn id(&self) -> &'static str {
        "windows-bluetooth"
    }

    fn probe(&self, _api: &HidApi, _infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        scan::bluetooth_devices()
    }
}

#[cfg(not(windows))]
impl BatteryDriver for WindowsBluetoothBatteryDriver {
    fn id(&self) -> &'static str {
        "windows-bluetooth"
    }

    /// The level lives in a Windows PnP device property; there is nothing to read on other hosts.
    fn probe(&self, _api: &HidApi, _infos: &[DeviceInfo]) -> Vec<BatteryDevice> {
        Vec::new()
    }
}

// ---------------------------------------------------------------------------------------------
// Pure helpers. Kept free of FFI so they can be unit-tested on any build.
// ---------------------------------------------------------------------------------------------

/// Decode a UTF-16LE device property buffer, stopping at the first NUL terminator.
#[cfg(any(windows, test))]
fn utf16_bytes_to_string(bytes: &[u8]) -> String {
    let units: Vec<u16> = bytes
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .take_while(|unit| *unit != 0)
        .collect();
    String::from_utf16_lossy(&units)
}

/// Decode a UTF-16LE `DEVPROP_TYPE_STRING_LIST` (`REG_MULTI_SZ`) buffer into non-empty strings.
#[cfg(any(windows, test))]
fn utf16_bytes_to_string_list(bytes: &[u8]) -> Vec<String> {
    let mut out = Vec::new();
    let mut current = Vec::new();
    for pair in bytes.as_chunks::<2>().0 {
        let unit = u16::from_le_bytes(*pair);
        if unit == 0 {
            if current.is_empty() {
                break;
            }
            out.push(String::from_utf16_lossy(&current));
            current.clear();
        } else {
            current.push(unit);
        }
    }
    if !current.is_empty() {
        out.push(String::from_utf16_lossy(&current));
    }
    out
}

/// Decode a UTF-16 buffer of code units (for the instance id API), stopping at the first NUL.
#[cfg(any(windows, test))]
fn utf16_units_to_string(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}

/// A Bluetooth PnP node (`BTHENUM\...`, `BTHLE\...` or `BTHLEDEVICE\...`).
#[cfg(any(windows, test))]
fn is_bluetooth_device_node(instance: &str) -> bool {
    let instance = instance.to_ascii_uppercase();
    instance.starts_with("BTHENUM\\")
        || instance.starts_with("BTHLE\\")
        || instance.starts_with("BTHLEDEVICE\\")
}

/// The node that carries the device identity: `...\DEV_<12 hex digits>\...`.
#[cfg(any(windows, test))]
fn is_main_device_node(instance: &str) -> bool {
    let instance = instance.to_ascii_uppercase();
    instance.starts_with("BTHENUM\\DEV_") || instance.starts_with("BTHLE\\DEV_")
}

/// Bluetooth address from a main device node id (`BTHENUM\DEV_6CFBED129847\...`), if any.
#[cfg(any(windows, test))]
fn bluetooth_address(instance: &str) -> Option<u64> {
    let instance = instance.to_ascii_uppercase();
    let start = instance.find("\\DEV_")? + 5;
    let digits = instance.get(start..start + 12)?;
    if !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        return None;
    }
    u64::from_str_radix(digits, 16).ok()
}

/// Likes WDBM, the container id keeps a device stable across reconnects; without one the
/// Bluetooth address (same address on every node of the device) is the next best identity.
#[cfg(any(windows, test))]
fn format_key(container: Option<&str>, address: Option<u64>, instance: &str) -> String {
    if let Some(container) = container.filter(|container| !container.is_empty()) {
        return format!("bt:{container}");
    }
    if let Some(address) = address {
        return format!("bt:{address:012X}");
    }
    format!("bt:{instance}")
}

/// Kind from the Class of Device value of a classic Bluetooth node (major/minor class).
#[cfg(any(windows, test))]
fn class_of_device_kind(class_of_device: u32) -> &'static str {
    let major = (class_of_device >> 8) & 0x1F;
    let minor = (class_of_device >> 2) & 0x3F;
    match major {
        0x04 => "headset",
        0x05 => {
            let input = minor & 0x0F;
            if input == 0x01 || input == 0x02 {
                "controller"
            } else if (minor >> 4) == 1 {
                "keyboard"
            } else if (minor >> 4) == 2 {
                "mouse"
            } else {
                "other"
            }
        }
        // Phones and everything else are not kinds this hub shows.
        _ => "other",
    }
}

/// Kind from the category Windows files the device under (Bluetooth LE nodes have no class of
/// device, so this is what tells an LE keyboard from an LE mouse).
#[cfg(any(windows, test))]
fn category_kind(category: &str) -> &'static str {
    if category == "Communication.Phone" || category.starts_with("Communication.Phone.") {
        return "other";
    }
    if category == "Input.Keyboard"
        || category.starts_with("Input.Keyboard.")
        || category == "Input.Keypad"
    {
        return "keyboard";
    }
    if category == "Input.Mouse" || category.starts_with("Input.Mouse.") {
        return "mouse";
    }
    if category == "Input.Gaming" || category.starts_with("Input.Gaming.") {
        return "controller";
    }
    if category.starts_with("Communication.Headset") || category == "Audio.Headphones" {
        return "headset";
    }
    "other"
}

/// Pick the first recognizable device kind from a `DEVPROP_TYPE_STRING_LIST` category list.
#[cfg(any(windows, test))]
fn category_list_kind(categories: &[String]) -> Option<&'static str> {
    categories
        .iter()
        .map(|entry| category_kind(entry.trim()))
        .find(|kind| *kind != "other")
}

/// Kind from the friendly name, following WDBM's `GuessKind` token list.
#[cfg(any(windows, test))]
fn infer_kind(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    let has = |needle: &str| lower.contains(needle);

    if has("mouse")
        || has("mice")
        || has("trackball")
        || has("mx master")
        || has("mx anywhere")
        || has("mx vertical")
    {
        return "mouse";
    }
    if has("keyboard")
        || has("keys")
        || has("keypad")
        || has("keychron k")
        || has("keychron q")
        || has("keychron v")
        || has("keychron b")
        || has("keychron c")
        || has("nuphy")
        || has("hhkb")
        || has("anne pro")
        || has("leopold")
        || has("varmilo")
        || has("lofree")
        || has("rk61")
        || has("rk68")
        || has("rk75")
        || has("rk84")
        || has("rk96")
        || has("rk100")
        || has("aula f")
        || has("ajazz ak")
        || has("wooting")
        || has("g915")
        || has("g715")
        || has("blackwidow")
        || has("deathstalker")
        || has("huntsman")
        || has("apex pro")
        || has("rog azoth")
        || has("rog falchion")
        || has("k380")
        || has("k400")
        || has("k780")
        || has("mx mechanical")
    {
        return "keyboard";
    }
    if has("controller")
        || has("gamepad")
        || has("xbox")
        || has("dualsense")
        || has("dualshock")
        || has("joy-con")
        || has("8bitdo")
        || has("switch pro")
    {
        return "controller";
    }
    if has("head")
        || has("buds")
        || has("pods")
        || has("airpods")
        || has("ear")
        || has("wh-")
        || has("wf-")
        || has("arctis")
        || has("audio")
        || has("speaker")
        || has("cloud")
        || has("void")
        || has("virtuoso")
    {
        return "headset";
    }
    "other"
}

/// Strongest signal first: class of device, then Windows' device category, then the name.
/// For combo peripheral CoD (`0x05C0`, keyboard + pointing device), category and name decide
/// before falling back to `"keyboard"`.
#[cfg(any(windows, test))]
fn resolve_kind(name: &str, class_of_device: Option<u32>, category: Option<&str>) -> &'static str {
    if let Some(class_of_device) = class_of_device {
        let kind = class_of_device_kind(class_of_device);
        if kind != "other" {
            return kind;
        }
    }
    if let Some(category) = category {
        let kind = category_kind(category);
        if kind != "other" {
            return kind;
        }
    }
    let guessed = infer_kind(name);
    if guessed != "other" {
        return guessed;
    }
    if let Some(cod) = class_of_device {
        let major = (cod >> 8) & 0x1F;
        let minor = (cod >> 2) & 0x3F;
        if major == 0x05 && (minor >> 4) == 3 {
            return "keyboard";
        }
    }
    "other"
}

/// Audio service nodes are named after their profile (`AirPods Pro Hands-Free AG`); the device is
/// not, and the container name is used when there is one.
#[cfg(any(windows, test))]
fn strip_service_suffix(name: &str) -> String {
    const SUFFIXES: [&str; 5] = [
        " Hands-Free AG",
        " Hands-Free",
        " Avrcp Transport",
        " Stereo",
        " Audio Gateway",
    ];
    for suffix in SUFFIXES {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    name.to_string()
}

/// WDBM's `battery_sanity::GenericLevel`: a device that answers is never truly at 0%, so a zero
/// (or an out-of-range byte) is a property Windows declares but never fills in. Shown as "no
/// reading" (-1) instead of a false empty battery.
#[cfg(any(windows, test))]
fn plausible_level(percent: u8) -> i32 {
    if percent == 0 || percent > 100 {
        -1
    } else {
        i32::from(percent)
    }
}

// ---------------------------------------------------------------------------------------------
// Win32 bindings. `setupapi` and `cfgmgr32` are always present on Windows, so no crate is needed.
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
mod ffi {
    //! Minimal `setupapi.dll` / `cfgmgr32.dll` bindings and safe wrappers.

    #![allow(non_snake_case, non_camel_case_types)]

    use std::ffi::c_void;

    use super::{utf16_bytes_to_string, utf16_units_to_string};

    pub(super) type HdevInfo = isize;
    pub(super) type DevPropType = u32;

    pub(super) const INVALID_HANDLE_VALUE: isize = -1;

    const DIGCF_PRESENT: u32 = 0x0000_0002;
    const DIGCF_ALLCLASSES: u32 = 0x0000_0004;

    const DEVPROP_TYPE_BYTE: DevPropType = 0x0000_0003;
    const DEVPROP_TYPE_UINT32: DevPropType = 0x0000_0007;
    const DEVPROP_TYPE_BOOLEAN: DevPropType = 0x0000_0011;
    const DEVPROP_TYPE_STRING: DevPropType = 0x0000_0012;
    const DEVPROP_TYPE_STRING_LIST: DevPropType = DEVPROP_TYPE_STRING | 0x0000_2000;
    const DEVPROP_TYPE_GUID: DevPropType = 0x0000_000D;

    const DN_HAS_PROBLEM: u32 = 0x0000_0400;
    const CR_SUCCESS: u32 = 0;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub(super) struct Guid {
        pub(super) data1: u32,
        pub(super) data2: u16,
        pub(super) data3: u16,
        pub(super) data4: [u8; 8],
    }

    #[repr(C)]
    pub(super) struct DevPropKey {
        fmtid: Guid,
        pid: u32,
    }

    #[repr(C)]
    pub(super) struct SpDevinfoData {
        cb_size: u32,
        class_guid: Guid,
        pub(super) dev_inst: u32,
        reserved: usize,
    }

    impl SpDevinfoData {
        /// A zeroed structure with `cbSize` set, as every SetupAPI call on it requires.
        pub(super) fn new() -> Self {
            Self {
                cb_size: std::mem::size_of::<Self>() as u32,
                class_guid: Guid::default(),
                dev_inst: 0,
                reserved: 0,
            }
        }
    }

    const fn property_key(
        data1: u32,
        data2: u16,
        data3: u16,
        data4: [u8; 8],
        pid: u32,
    ) -> DevPropKey {
        DevPropKey {
            fmtid: Guid {
                data1,
                data2,
                data3,
                data4,
            },
            pid,
        }
    }

    /// `DEVPKEY_Bluetooth_Battery`: the level Windows read over HFP or the GATT Battery Service.
    pub(super) const BT_BATTERY: DevPropKey = property_key(
        0x104E_A319,
        0x6EE2,
        0x4701,
        [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
        2,
    );

    /// `DEVPKEY_Bluetooth_ClassOfDevice` (classic nodes only).
    pub(super) const BT_CLASS_OF_DEVICE: DevPropKey = property_key(
        0x2BD6_7D8B,
        0x8BEB,
        0x48D5,
        [0x87, 0xE0, 0x6C, 0xDA, 0x34, 0x28, 0x04, 0x0A],
        10,
    );

    /// `DEVPKEY_Device_FriendlyName`.
    pub(super) const DEVICE_FRIENDLY_NAME: DevPropKey = property_key(
        0xA45C_254E,
        0xDF1C,
        0x4EFD,
        [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        14,
    );

    /// `DEVPKEY_Device_DeviceDesc`, used when no friendly name is set.
    pub(super) const DEVICE_DEVICE_DESC: DevPropKey = property_key(
        0xA45C_254E,
        0xDF1C,
        0x4EFD,
        [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0],
        2,
    );

    /// `DEVPKEY_Device_ContainerId`: one id shared by every node of a physical device.
    pub(super) const DEVICE_CONTAINER_ID: DevPropKey = property_key(
        0x8C7E_D206,
        0x3F8A,
        0x4827,
        [0xB3, 0xAB, 0xAE, 0x9E, 0x1F, 0xAE, 0xFC, 0x6C],
        2,
    );

    /// `DEVPKEY_DeviceContainer_Category`: the category Settings files the device under.
    pub(super) const DEVICECONTAINER_CATEGORY: DevPropKey = property_key(
        0x78C3_4FC8,
        0x104A,
        0x4ACA,
        [0x9E, 0xA4, 0x52, 0x4D, 0x52, 0x99, 0x6E, 0x57],
        90,
    );

    /// `DEVPKEY_Device_IsConnected` - not in the public SDK, but Windows' own Bluetooth stack
    /// writes it on every node.
    pub(super) const DEVICE_IS_CONNECTED: DevPropKey = property_key(
        0x83DA_6326,
        0x97A6,
        0x4088,
        [0x94, 0x53, 0xA1, 0x92, 0x3F, 0x57, 0x3B, 0x29],
        15,
    );

    #[link(name = "setupapi")]
    unsafe extern "system" {
        fn SetupDiGetClassDevsW(
            class_guid: *const Guid,
            enumerator: *const u16,
            parent: *mut c_void,
            flags: u32,
        ) -> HdevInfo;
        fn SetupDiEnumDeviceInfo(
            device_info_set: HdevInfo,
            member_index: u32,
            device_info_data: *mut SpDevinfoData,
        ) -> i32;
        fn SetupDiDestroyDeviceInfoList(device_info_set: HdevInfo) -> i32;
        fn SetupDiGetDeviceInstanceIdW(
            device_info_set: HdevInfo,
            device_info_data: *mut SpDevinfoData,
            instance_id: *mut u16,
            instance_id_size: u32,
            required_size: *mut u32,
        ) -> i32;
        fn SetupDiGetDevicePropertyW(
            device_info_set: HdevInfo,
            device_info_data: *mut SpDevinfoData,
            property_key: *const DevPropKey,
            property_type: *mut DevPropType,
            property_buffer: *mut u8,
            property_buffer_size: u32,
            required_size: *mut u32,
            flags: u32,
        ) -> i32;
    }

    #[link(name = "cfgmgr32")]
    unsafe extern "system" {
        fn CM_Get_DevNode_Status(
            status: *mut u32,
            problem_number: *mut u32,
            dev_inst: u32,
            flags: u32,
        ) -> u32;
    }

    /// Owns an `HDEVINFO` list and closes it exactly once, also when a read bails out early.
    pub(super) struct DeviceSet(HdevInfo);

    impl DeviceSet {
        pub(super) fn open_present() -> Option<Self> {
            // SAFETY: a class-less, enumerator-less query; no argument is dereferenced.
            let handle = unsafe {
                SetupDiGetClassDevsW(
                    std::ptr::null(),
                    std::ptr::null(),
                    std::ptr::null_mut(),
                    DIGCF_ALLCLASSES | DIGCF_PRESENT,
                )
            };
            if handle == INVALID_HANDLE_VALUE || handle == 0 {
                None
            } else {
                Some(Self(handle))
            }
        }

        pub(super) fn device_at(&self, index: u32, data: &mut SpDevinfoData) -> bool {
            // SAFETY: `self.0` is a live HDEVINFO and `data` is a sized-up stack structure.
            unsafe { SetupDiEnumDeviceInfo(self.0, index, data) != 0 }
        }

        pub(super) fn instance_id(&self, data: &mut SpDevinfoData) -> Option<String> {
            let mut buffer = [0u16; 512];
            // SAFETY: the buffer is valid for `buffer.len()` UTF-16 code units.
            let ok = unsafe {
                SetupDiGetDeviceInstanceIdW(
                    self.0,
                    data,
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    std::ptr::null_mut(),
                )
            };
            (ok != 0).then(|| utf16_units_to_string(&buffer))
        }

        pub(super) fn string(&self, data: &mut SpDevinfoData, key: &DevPropKey) -> Option<String> {
            let mut buffer = [0u8; 1024];
            match self.property(data, key, &mut buffer)? {
                DEVPROP_TYPE_STRING | DEVPROP_TYPE_STRING_LIST => {
                    Some(utf16_bytes_to_string(&buffer))
                }
                _ => None,
            }
        }

        pub(super) fn string_list(
            &self,
            data: &mut SpDevinfoData,
            key: &DevPropKey,
        ) -> Option<Vec<String>> {
            let mut buffer = [0u8; 1024];
            match self.property(data, key, &mut buffer)? {
                DEVPROP_TYPE_STRING => {
                    let s = utf16_bytes_to_string(&buffer);
                    (!s.is_empty()).then(|| vec![s])
                }
                DEVPROP_TYPE_STRING_LIST => {
                    let list = super::utf16_bytes_to_string_list(&buffer);
                    (!list.is_empty()).then_some(list)
                }
                _ => None,
            }
        }

        pub(super) fn byte(&self, data: &mut SpDevinfoData, key: &DevPropKey) -> Option<u8> {
            let mut buffer = [0u8; 1];
            (self.property(data, key, &mut buffer)? == DEVPROP_TYPE_BYTE).then_some(buffer[0])
        }

        pub(super) fn u32(&self, data: &mut SpDevinfoData, key: &DevPropKey) -> Option<u32> {
            let mut buffer = [0u8; 4];
            (self.property(data, key, &mut buffer)? == DEVPROP_TYPE_UINT32)
                .then(|| u32::from_le_bytes(buffer))
        }

        pub(super) fn boolean(&self, data: &mut SpDevinfoData, key: &DevPropKey) -> Option<bool> {
            let mut buffer = [0u8; 1];
            // DEVPROP_TRUE is 0xFF, so any non-zero byte means connected.
            (self.property(data, key, &mut buffer)? == DEVPROP_TYPE_BOOLEAN)
                .then_some(buffer[0] != 0)
        }

        pub(super) fn guid(&self, data: &mut SpDevinfoData, key: &DevPropKey) -> Option<Guid> {
            let mut buffer = [0u8; 16];
            if self.property(data, key, &mut buffer)? != DEVPROP_TYPE_GUID {
                return None;
            }
            Some(Guid {
                data1: u32::from_le_bytes([buffer[0], buffer[1], buffer[2], buffer[3]]),
                data2: u16::from_le_bytes([buffer[4], buffer[5]]),
                data3: u16::from_le_bytes([buffer[6], buffer[7]]),
                data4: [
                    buffer[8], buffer[9], buffer[10], buffer[11], buffer[12], buffer[13],
                    buffer[14], buffer[15],
                ],
            })
        }

        fn property(
            &self,
            data: &mut SpDevinfoData,
            key: &DevPropKey,
            buffer: &mut [u8],
        ) -> Option<DevPropType> {
            let mut property_type: DevPropType = 0;
            let mut required_size = 0u32;
            // SAFETY: `buffer` is valid for `buffer.len()` bytes and `property_type` is written
            // only by the call.
            let ok = unsafe {
                SetupDiGetDevicePropertyW(
                    self.0,
                    data,
                    key,
                    &mut property_type,
                    buffer.as_mut_ptr(),
                    buffer.len() as u32,
                    &mut required_size,
                    0,
                )
            };
            (ok != 0).then_some(property_type)
        }

        /// A node Windows marked as disabled or failing is skipped, like WDBM does.
        pub(super) fn has_problem(&self, data: &SpDevinfoData) -> bool {
            let mut status = 0u32;
            let mut problem_number = 0u32;
            // SAFETY: plain out-pointers into the stack and a device instance from SetupAPI.
            let result = unsafe {
                CM_Get_DevNode_Status(&mut status, &mut problem_number, data.dev_inst, 0)
            };
            result == CR_SUCCESS && (status & DN_HAS_PROBLEM) != 0
        }
    }

    impl Drop for DeviceSet {
        fn drop(&mut self) {
            // SAFETY: `self.0` came from SetupDiGetClassDevsW and is destroyed exactly once.
            unsafe {
                SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }

    /// Format a GUID the way `StringFromGUID2` does (`{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`),
    /// so keys match what Windows shows and what WDBM uses.
    pub(super) fn format_guid(guid: &Guid) -> String {
        let d = guid.data4;
        let inner = format!(
            "{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}",
            guid.data1, guid.data2, guid.data3, d[0], d[1], d[2], d[3], d[4], d[5], d[6], d[7]
        );
        format!("{{{inner}}}")
    }
}

// ---------------------------------------------------------------------------------------------
// Enumeration: one PnP pass, folded per physical device.
// ---------------------------------------------------------------------------------------------

#[cfg(windows)]
mod scan {
    use std::collections::BTreeMap;

    use super::ffi::{self, DeviceSet, SpDevinfoData};
    use super::*;

    #[derive(Default)]
    struct ContainerInfo {
        name: String,
        /// `None` while no node of the container exposed `DEVPKEY_Device_IsConnected`.
        connected: Option<bool>,
        class_of_device: Option<u32>,
        category: Option<String>,
    }

    struct BatteryNode {
        percent: u8,
        name: String,
        connected: bool,
        container: Option<String>,
        address: Option<u64>,
    }

    pub(super) fn bluetooth_devices() -> Vec<BatteryDevice> {
        let Some(set) = DeviceSet::open_present() else {
            return Vec::new();
        };

        let mut containers: BTreeMap<String, ContainerInfo> = BTreeMap::new();
        let mut batteries: BTreeMap<String, BatteryNode> = BTreeMap::new();
        let mut index = 0u32;

        loop {
            let mut device = SpDevinfoData::new();
            if !set.device_at(index, &mut device) {
                break;
            }
            index += 1;

            let Some(instance) = set.instance_id(&mut device) else {
                continue;
            };
            if !is_bluetooth_device_node(&instance) {
                continue;
            }

            let container = set
                .guid(&mut device, &ffi::DEVICE_CONTAINER_ID)
                .map(|guid| ffi::format_guid(&guid));
            let container_key = container.clone().unwrap_or_else(|| instance.clone());
            let name = set
                .string(&mut device, &ffi::DEVICE_FRIENDLY_NAME)
                .filter(|name| !name.is_empty())
                .or_else(|| set.string(&mut device, &ffi::DEVICE_DEVICE_DESC))
                .unwrap_or_default();

            let category_from_node = |dev: &mut SpDevinfoData| {
                set.string_list(dev, &ffi::DEVICECONTAINER_CATEGORY)
                    .and_then(|list| {
                        category_list_kind(&list)
                            .and_then(|_| {
                                list.iter()
                                    .find(|entry| category_kind(entry.trim()) != "other")
                                    .cloned()
                            })
                            .or_else(|| list.into_iter().next())
                    })
            };

            if is_main_device_node(&instance) {
                let info = containers.entry(container_key.clone()).or_default();
                if !name.is_empty() {
                    info.name = name.clone();
                }
                if let Some(class_of_device) = set.u32(&mut device, &ffi::BT_CLASS_OF_DEVICE) {
                    info.class_of_device = Some(class_of_device);
                }
                if let Some(category) = category_from_node(&mut device) {
                    info.category = Some(category);
                }
                if let Some(connected) = set.boolean(&mut device, &ffi::DEVICE_IS_CONNECTED) {
                    // Classic and LE nodes can share one container: either link being up counts.
                    info.connected = Some(info.connected.unwrap_or(false) || connected);
                }
            } else {
                // On BLE devices Windows sometimes attaches category/battery metadata to
                // `BTHLEDEVICE\...` service nodes rather than `BTHLE\DEV_...`.
                let info = containers.entry(container_key.clone()).or_default();
                if info.name.is_empty() && !name.is_empty() {
                    info.name = name.clone();
                }
                if info.class_of_device.is_none() {
                    if let Some(class_of_device) = set.u32(&mut device, &ffi::BT_CLASS_OF_DEVICE) {
                        info.class_of_device = Some(class_of_device);
                    }
                }
                if info.category.as_deref().map(category_kind) != Some("keyboard")
                    && info.category.is_none()
                {
                    if let Some(category) = category_from_node(&mut device) {
                        info.category = Some(category);
                    }
                }
            }

            let Some(percent) = set.byte(&mut device, &ffi::BT_BATTERY) else {
                continue;
            };
            if set.has_problem(&device) {
                continue;
            }
            let connected = set
                .boolean(&mut device, &ffi::DEVICE_IS_CONNECTED)
                .unwrap_or(true);
            if let Some(previous) = batteries.get(&container_key) {
                // A hands-free service node keeps its level but reads as disconnected while audio
                // runs over A2DP. Prefer the live node, whatever order Windows enumerates in.
                if previous.connected && !connected {
                    continue;
                }
            }
            batteries.insert(
                container_key.clone(),
                BatteryNode {
                    percent,
                    name: name.clone(),
                    connected,
                    container: container.clone(),
                    address: bluetooth_address(&instance),
                },
            );
        }

        let mut devices = Vec::with_capacity(batteries.len());
        for (container_key, node) in batteries {
            let info = containers.get(&container_key);
            let resolved_name = info
                .map(|info| info.name.as_str())
                .filter(|name| !name.is_empty())
                .unwrap_or(node.name.as_str());
            let trimmed = strip_service_suffix(resolved_name);
            let name = if trimmed.is_empty() {
                "Bluetooth device".to_string()
            } else {
                trimmed
            };
            let kind = resolve_kind(
                &name,
                info.and_then(|info| info.class_of_device),
                info.and_then(|info| info.category.as_deref()),
            );

            devices.push(BatteryDevice {
                key: format_key(node.container.as_deref(), node.address, &container_key),
                name,
                via: VIA_BLUETOOTH.to_string(),
                kind: kind.to_string(),
                percent: plausible_level(node.percent),
                level: String::new(),
                detail: String::new(),
                // The PnP property carries a level only; charging and sleep are not exposed.
                charging: false,
                asleep: false,
                connected: info
                    .and_then(|info| info.connected)
                    .unwrap_or(node.connected),
                millivolts: 0,
                grace_sec: 0,
            });
        }
        devices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn utf16le_decodes_property_strings() {
        // "Hey" followed by the NUL terminator and stale bytes from a reused buffer.
        let bytes = [b'H', 0, b'e', 0, b'y', 0, 0, 0, b'X', 0];
        assert_eq!(utf16_bytes_to_string(&bytes), "Hey");
        assert_eq!(utf16_bytes_to_string(&[]), "");
    }

    #[test]
    fn utf16le_handles_surrogate_pairs_and_odd_bytes() {
        // U+1F389 party popper as UTF-16LE (D83C DF89) then a terminator.
        let bytes = [0x3C, 0xD8, 0x89, 0xDF, 0, 0];
        assert_eq!(utf16_bytes_to_string(&bytes), "\u{1F389}");
        // A trailing odd byte is dropped instead of panicking.
        let odd = [b'A', 0, b'B'];
        assert_eq!(utf16_bytes_to_string(&odd), "A");
    }

    #[test]
    fn utf16_units_stop_at_nul() {
        let units = [b'W' as u16, b'H' as u16, 0, b'-' as u16];
        assert_eq!(utf16_units_to_string(&units), "WH");
        assert_eq!(utf16_units_to_string(&[]), "");
    }

    #[test]
    fn keys_prefer_container_then_address_then_instance() {
        let instance = "BTHENUM\\DEV_6CFBED129847\\8&2f3c1de&0&BLUETOOTHDEVICE_6CFBED129847";
        assert_eq!(
            format_key(
                Some("{4C5A1A9E-9B2E-4E0B-9C1F-1A2B3C4D5E6F}"),
                bluetooth_address(instance),
                instance
            ),
            "bt:{4C5A1A9E-9B2E-4E0B-9C1F-1A2B3C4D5E6F}"
        );
        assert_eq!(
            format_key(None, bluetooth_address(instance), instance),
            "bt:6CFBED129847"
        );
        assert_eq!(
            format_key(None, None, instance),
            "bt:BTHENUM\\DEV_6CFBED129847\\8&2f3c1de&0&BLUETOOTHDEVICE_6CFBED129847"
        );
        assert_eq!(
            format_key(Some(""), None, "BTHLE\\DEV_1"),
            "bt:BTHLE\\DEV_1"
        );
    }

    #[test]
    fn bluetooth_address_comes_from_the_device_node_id() {
        assert_eq!(
            bluetooth_address(
                "BTHENUM\\DEV_6CFBED129847\\8&2f3c1de&0&BLUETOOTHDEVICE_6CFBED129847"
            ),
            Some(0x6C_FB_ED_12_98_47)
        );
        assert_eq!(
            bluetooth_address("BTHLE\\DEV_00112233aabb\\8&1"),
            Some(0x00_11_22_33_AA_BB)
        );
        assert_eq!(bluetooth_address("BTHENUM\\0000_12345678\\8&0"), None);
        assert_eq!(bluetooth_address("BTHENUM\\DEV_ZZZZZZZZZZZZ\\8&0"), None);
        assert_eq!(bluetooth_address("USB\\VID_046D&PID_C52B"), None);
    }

    #[test]
    fn bluetooth_instances_are_recognised() {
        assert!(is_bluetooth_device_node("BTHENUM\\DEV_6CFBED129847\\8&0"));
        assert!(is_bluetooth_device_node("BTHLE\\DEV_00112233AABB\\8&0"));
        assert!(is_bluetooth_device_node(
            "BTHLEDEVICE\\{00001812-0000-1000-8000-00805F9B34FB}_DEV_00112233AABB\\8&0"
        ));
        assert!(!is_bluetooth_device_node("USB\\VID_046D&PID_C52B\\5&1"));
        assert!(is_main_device_node("BTHENUM\\DEV_6CFBED129847\\8&0"));
        assert!(!is_main_device_node(
            "BTHENUM\\{0000110B-0000-1000-8000-00805F9B34FB}_LOCALMFG&0002\\7&0"
        ));
    }

    #[test]
    fn kind_inference_covers_audio() {
        assert_eq!(infer_kind("AirPods Pro"), "headset");
        assert_eq!(infer_kind("Galaxy Buds2 Pro"), "headset");
        assert_eq!(infer_kind("WH-1000XM5"), "headset");
        assert_eq!(infer_kind("WF-1000XM4"), "headset");
        assert_eq!(infer_kind("Arctis Nova Pro Wireless"), "headset");
        assert_eq!(infer_kind("Sony WH-CH720N Headset"), "headset");
        assert_eq!(infer_kind("Echo Buds"), "headset");
    }

    #[test]
    fn kind_inference_covers_input_devices() {
        assert_eq!(infer_kind("MX Master 3S"), "mouse");
        assert_eq!(infer_kind("Logitech MX Anywhere 3"), "mouse");
        assert_eq!(infer_kind("Magic Mouse"), "mouse");
        assert_eq!(infer_kind("Slim Trackball"), "mouse");
        assert_eq!(infer_kind("MX Keys"), "keyboard");
        assert_eq!(infer_kind("Keychron K3 Keyboard"), "keyboard");
        assert_eq!(infer_kind("Xbox Wireless Controller"), "controller");
        assert_eq!(infer_kind("DualSense Wireless Controller"), "controller");
        assert_eq!(infer_kind("8BitDo Pro 2"), "controller");
        assert_eq!(infer_kind("Pixel Watch"), "other");
        assert_eq!(infer_kind(""), "other");
    }

    #[test]
    fn class_of_device_maps_major_and_minor_classes() {
        assert_eq!(class_of_device_kind(0x0540), "keyboard");
        assert_eq!(class_of_device_kind(0x0580), "mouse");
        assert_eq!(class_of_device_kind(0x0504), "controller");
        assert_eq!(class_of_device_kind(0x0508), "controller");
        assert_eq!(class_of_device_kind(0x0400), "headset");
        assert_eq!(class_of_device_kind(0x0200), "other");
        assert_eq!(class_of_device_kind(0x0000), "other");
    }

    #[test]
    fn category_kind_covers_le_devices() {
        assert_eq!(category_kind("Input.Keyboard"), "keyboard");
        assert_eq!(category_kind("Input.Mouse"), "mouse");
        assert_eq!(category_kind("Input.Gaming"), "controller");
        assert_eq!(category_kind("Communication.Headset.Headphones"), "headset");
        assert_eq!(category_kind("Communication.Headset.Call"), "headset");
        assert_eq!(category_kind("Audio.Headphones"), "headset");
        assert_eq!(category_kind("Communication.Phone"), "other");
        assert_eq!(category_kind("Unknown"), "other");
    }

    #[test]
    fn class_of_device_and_category_win_over_the_name() {
        assert_eq!(
            resolve_kind("Super Mouse", Some(0x0540), Some("Input.Mouse")),
            "keyboard"
        );
        assert_eq!(
            resolve_kind("Super Mouse", None, Some("Input.Mouse")),
            "mouse"
        );
        assert_eq!(
            resolve_kind("Super Mouse", Some(0x0000), Some("Unknown")),
            "mouse"
        );
        assert_eq!(resolve_kind("Mystery", None, None), "other");
    }

    #[test]
    fn service_suffixes_are_stripped() {
        assert_eq!(
            strip_service_suffix("AirPods Pro Hands-Free AG"),
            "AirPods Pro"
        );
        assert_eq!(strip_service_suffix("Bose QC Hands-Free"), "Bose QC");
        assert_eq!(
            strip_service_suffix("WH-1000XM4 Avrcp Transport"),
            "WH-1000XM4"
        );
        assert_eq!(strip_service_suffix("WH-1000XM4 Stereo"), "WH-1000XM4");
        assert_eq!(strip_service_suffix("Hands-Free AG"), "Hands-Free AG");
        assert_eq!(strip_service_suffix("Sony Audio Gateway"), "Sony");
        assert_eq!(strip_service_suffix("Plain name"), "Plain name");
    }

    #[test]
    fn zero_and_out_of_range_levels_are_reported_as_no_reading() {
        assert_eq!(plausible_level(0), -1);
        assert_eq!(plausible_level(1), 1);
        assert_eq!(plausible_level(57), 57);
        assert_eq!(plausible_level(100), 100);
        assert_eq!(plausible_level(101), -1);
        assert_eq!(plausible_level(255), -1);
    }

    #[test]
    fn category_string_list_and_keyboard_models_resolve_to_keyboard() {
        // Multi-string category list: "Input" followed by "Input.Keyboard".
        let mut bytes = Vec::new();
        for ch in "Input\0Input.Keyboard\0\0".encode_utf16() {
            bytes.extend_from_slice(&ch.to_le_bytes());
        }
        let list = utf16_bytes_to_string_list(&bytes);
        assert_eq!(list, vec!["Input", "Input.Keyboard"]);
        assert_eq!(category_list_kind(&list), Some("keyboard"));

        assert_eq!(infer_kind("Keychron K3 Pro"), "keyboard");
        assert_eq!(infer_kind("NuPhy Air75 V2"), "keyboard");
        assert_eq!(infer_kind("HHKB-Hybrid_1"), "keyboard");
        assert_eq!(infer_kind("MX Mechanical Mini"), "keyboard");
        assert_eq!(infer_kind("Keychron M3 Mouse"), "mouse");
        // Combo CoD (0x05C0 = major 5, minor >> 4 == 3) defaults to keyboard when name/category neutral.
        assert_eq!(resolve_kind("Bluetooth Device", Some(0x05C0), None), "keyboard");
    }

    #[cfg(windows)]
    #[test]
    fn guid_is_formatted_like_string_from_guid2() {
        let guid = ffi::Guid {
            data1: 0x104E_A319,
            data2: 0x6EE2,
            data3: 0x4701,
            data4: [0xBD, 0x47, 0x8D, 0xDB, 0xF4, 0x25, 0xBB, 0xE5],
        };
        assert_eq!(
            ffi::format_guid(&guid),
            "{104EA319-6EE2-4701-BD47-8DDBF425BBE5}"
        );
    }
}
