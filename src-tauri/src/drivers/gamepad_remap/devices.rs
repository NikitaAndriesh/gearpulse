//! Read-only enumeration of physical gamepads for input source selection and HidHide cloaking.
//!
//! Virtual controllers spawned by ViGEmBus / LuminalVGBus are explicitly tagged
//! (`is_virtual_vigem = true`) and excluded from cloakable device lists so
//! GearPulse never hides its own virtual output controller.

use serde::{Deserialize, Serialize};

/// A physical (or detected virtual) gamepad candidate visible on the system.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemapDeviceCandidate {
    /// Stable identifier (`hid:<instance_id>` or `xinput:<slot>`).
    pub id: String,
    pub name: String,
    pub transport: String,
    pub vendor_id: u16,
    pub product_id: u16,
    /// PnP Device Instance ID (`HID\VID_...`) passed to HidHide `IOCTL_SET_BLACKLIST`.
    pub instance_id: Option<String>,
    /// Raw `hidapi` device path used to open the HID interface for reading.
    pub hid_path: Option<String>,
    /// XInput user index `0..=3` if active on XInput.
    pub xinput_slot: Option<u8>,
    pub family_hint: String,
    pub has_gyro: bool,
    pub cloakable: bool,
    pub cloak_note: Option<String>,
    pub is_virtual_vigem: bool,
}

/// Pure helper: detects whether a PnP instance ID or ancestor hardware ID belongs to ViGEmBus.
pub(crate) fn is_vigem_pnp_id(id: &str) -> bool {
    let upper = id.to_ascii_uppercase();
    upper.contains("VIGEM")
        || upper.contains("LUMINALVG")
        || upper.contains("NEFARIUS")
}

/// Pure helper: infers controller family hint & gyro capability from VID:PID.
pub(crate) fn classify_gamepad(vid: u16, pid: u16) -> (&'static str, bool) {
    match (vid, pid) {
        (0x054C, 0x05C4 | 0x09CC | 0x0BA0) => ("dualshock4", true),
        (0x054C, 0x0CE6 | 0x0DF2) => ("dualsense", true),
        (0x057E, 0x2009) => ("switch_pro", true),
        (0x045E, 0x028E) => ("xinput_360", false),
        (0x045E, 0x02DD | 0x02E3 | 0x02EA | 0x0B00 | 0x0B05 | 0x0B12 | 0x0B13 | 0x0B22) => {
            ("xbox", false)
        }
        _ => ("generic_hid", false),
    }
}

/// Lists physical gamepads available for remapping and HidHide cloaking.
pub fn list_physical_devices() -> Result<Vec<RemapDeviceCandidate>, String> {
    #[cfg(windows)]
    {
        imp::list_physical_devices_win()
    }
    #[cfg(not(windows))]
    {
        Ok(Vec::new())
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use crate::drivers::gamepad_remap::hidhide::normalize_instance_id;
    use crate::drivers::hid_context;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::mem;
    use std::ptr;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_IDW, CM_Get_Parent, SetupDiDestroyDeviceInfoList,
        SetupDiEnumDeviceInterfaces, SetupDiGetClassDevsW, SetupDiGetDeviceInterfaceDetailW,
        CR_SUCCESS, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, SP_DEVICE_INTERFACE_DATA,
        SP_DEVICE_INTERFACE_DETAIL_DATA_W, SP_DEVINFO_DATA,
    };
    use windows_sys::Win32::Devices::HumanInterfaceDevice::GUID_DEVINTERFACE_HID;
    use windows_sys::Win32::Foundation::{INVALID_HANDLE_VALUE, MAX_PATH};
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    use windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE;

    type FnXInputGetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;

    fn load_xinput_get_state() -> Option<FnXInputGetState> {
        let dll: Vec<u16> = "xinput1_4.dll"
            .encode_utf16()
            .chain(std::iter::once(0))
            .collect();
        unsafe {
            let module = LoadLibraryW(dll.as_ptr());
            if module.is_null() {
                return None;
            }
            let proc = GetProcAddress(module, b"XInputGetState\0".as_ptr());
            proc.map(|p| mem::transmute::<_, FnXInputGetState>(p))
        }
    }

    fn get_devnode_id(devinst: u32) -> Option<String> {
        let mut buf = [0u16; MAX_PATH as usize + 64];
        let cr = unsafe { CM_Get_Device_IDW(devinst, buf.as_mut_ptr(), buf.len() as u32, 0) };
        if cr != CR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    fn check_vigem_ancestor(mut devinst: u32) -> bool {
        for _ in 0..4 {
            if let Some(id) = get_devnode_id(devinst) {
                if is_vigem_pnp_id(&id) {
                    return true;
                }
            }
            let mut parent = 0u32;
            let cr = unsafe { CM_Get_Parent(&mut parent, devinst, 0) };
            if cr != CR_SUCCESS || parent == 0 || parent == devinst {
                break;
            }
            devinst = parent;
        }
        false
    }

    /// Maps normalized HID interface path (lowercase `\\?\hid#...`) -> (instance_id, is_virtual_vigem).
    fn enumerate_hid_instances() -> HashMap<String, (String, bool)> {
        let mut map = HashMap::new();
        unsafe {
            let set = SetupDiGetClassDevsW(
                &GUID_DEVINTERFACE_HID,
                ptr::null(),
                ptr::null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            );
            if set == INVALID_HANDLE_VALUE as isize {
                return map;
            }

            let mut idx = 0u32;
            let mut if_data: SP_DEVICE_INTERFACE_DATA = mem::zeroed();
            if_data.cbSize = mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;

            while SetupDiEnumDeviceInterfaces(
                set,
                ptr::null(),
                &GUID_DEVINTERFACE_HID,
                idx,
                &mut if_data,
            ) != 0
            {
                idx += 1;
                let mut required = 0u32;
                SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &if_data,
                    ptr::null_mut(),
                    0,
                    &mut required,
                    ptr::null_mut(),
                );
                if required < mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32 {
                    continue;
                }
                let mut detail_buf = vec![0u8; required as usize];
                let detail_ptr = detail_buf.as_mut_ptr() as *mut SP_DEVICE_INTERFACE_DETAIL_DATA_W;
                (*detail_ptr).cbSize = mem::size_of::<SP_DEVICE_INTERFACE_DETAIL_DATA_W>() as u32;

                let mut dev_info: SP_DEVINFO_DATA = mem::zeroed();
                dev_info.cbSize = mem::size_of::<SP_DEVINFO_DATA>() as u32;

                if SetupDiGetDeviceInterfaceDetailW(
                    set,
                    &if_data,
                    detail_ptr,
                    required,
                    ptr::null_mut(),
                    &mut dev_info,
                ) == 0
                {
                    continue;
                }

                let path_ptr = ptr::addr_of!((*detail_ptr).DevicePath) as *const u16;
                let mut len = 0usize;
                while *path_ptr.add(len) != 0 {
                    len += 1;
                }
                let path = String::from_utf16_lossy(std::slice::from_raw_parts(path_ptr, len));
                if let Some(inst_id) = get_devnode_id(dev_info.DevInst) {
                    let is_vigem = check_vigem_ancestor(dev_info.DevInst);
                    map.insert(
                        path.to_ascii_lowercase(),
                        (normalize_instance_id(&inst_id), is_vigem),
                    );
                }
            }

            SetupDiDestroyDeviceInfoList(set);
        }
        let _ = std::mem::size_of::<c_void>();
        map
    }

    pub(super) fn list_physical_devices_win() -> Result<Vec<RemapDeviceCandidate>, String> {
        let api = hid_context::current()?;
        let pnp_map = enumerate_hid_instances();
        let mut candidates = Vec::new();
        let mut seen_ids = std::collections::HashSet::new();

        for info in api.device_list() {
            // Generic Desktop (0x0001): Joystick (0x0004) or Game Pad (0x0005).
            if info.usage_page() != 0x0001 || (info.usage() != 0x0004 && info.usage() != 0x0005) {
                continue;
            }
            let path_str = info.path().to_string_lossy().into_owned();
            let (instance_id, is_virtual_vigem) = pnp_map
                .get(&path_str.to_ascii_lowercase())
                .map(|(inst, vig)| (Some(inst.clone()), *vig))
                .unwrap_or((None, false));

            if is_virtual_vigem {
                continue;
            }

            let vid = info.vendor_id();
            let pid = info.product_id();
            let (family_hint, has_gyro) = classify_gamepad(vid, pid);
            let product = info
                .product_string()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| format!("HID Gamepad ({vid:04X}:{pid:04X})"));

            let id = instance_id
                .as_ref()
                .map(|inst| format!("hid:{inst}"))
                .unwrap_or_else(|| format!("hidpath:{path_str}"));
            if !seen_ids.insert(id.clone()) {
                continue;
            }

            let is_xinput_bridge = instance_id
                .as_deref()
                .is_some_and(|inst| inst.contains("&IG_"));
            let cloak_note = if is_xinput_bridge {
                Some("HidHide hides the HID/DirectInput node; native XInput drivers (xusb22) sit below HIDClass and may still expose XInput slot 0.".into())
            } else {
                None
            };

            candidates.push(RemapDeviceCandidate {
                id,
                name: product,
                transport: if path_str.to_ascii_lowercase().contains("bth") {
                    "Bluetooth".into()
                } else {
                    "USB / HID".into()
                },
                vendor_id: vid,
                product_id: pid,
                cloakable: instance_id.is_some(),
                instance_id,
                hid_path: Some(path_str),
                xinput_slot: None,
                family_hint: family_hint.into(),
                has_gyro,
                cloak_note,
                is_virtual_vigem: false,
            });
        }

        if let Some(xinput_get_state) = load_xinput_get_state() {
            for slot in 0u8..4 {
                let mut state: XINPUT_STATE = unsafe { mem::zeroed() };
                let rc = unsafe { xinput_get_state(slot as u32, &mut state) };
                if rc == 0 {
                    candidates.push(RemapDeviceCandidate {
                        id: format!("xinput:{slot}"),
                        name: format!("XInput Controller (Slot {})", slot + 1),
                        transport: "XInput".into(),
                        vendor_id: 0x045E,
                        product_id: 0x028E,
                        instance_id: None,
                        hid_path: None,
                        xinput_slot: Some(slot),
                        family_hint: "xinput".into(),
                        has_gyro: false,
                        cloakable: false,
                        cloak_note: Some("Pick the matching HID node above to cloak via HidHide.".into()),
                        is_virtual_vigem: false,
                    });
                }
            }
        }

        Ok(candidates)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vigem_pnp_ids_detected() {
        assert!(is_vigem_pnp_id(r"ROOT\VIGEMBUS\0000"));
        assert!(is_vigem_pnp_id(r"HID\VID_045E&PID_028E&IG_00\NefariusVirtual"));
        assert!(is_vigem_pnp_id(r"ROOT\LuminalVGBus\0000"));
        assert!(!is_vigem_pnp_id(r"HID\VID_054C&PID_0CE6\7&1234&0&0000"));
    }

    #[test]
    fn classifies_known_controllers() {
        assert_eq!(classify_gamepad(0x054C, 0x0CE6), ("dualsense", true));
        assert_eq!(classify_gamepad(0x054C, 0x09CC), ("dualshock4", true));
        assert_eq!(classify_gamepad(0x057E, 0x2009), ("switch_pro", true));
        assert_eq!(classify_gamepad(0x045E, 0x028E), ("xinput_360", false));
    }
}
