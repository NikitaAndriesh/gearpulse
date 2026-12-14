//! Windows XInput (`xinput1_4.dll`), USB Hub descriptor reader (`045E:028E` clone heuristic),
//! and optional `Windows.Gaming.Input` (WGI) impulse trigger vibration support.

use super::{buttons, UsbDescriptorSummary};

#[derive(Clone, Debug)]
pub struct XInputGamepadSample {
    pub slot: u8,
    pub packet_number: u32,
    pub buttons: u32,
    pub left_stick: [f32; 2],
    pub right_stick: [f32; 2],
    pub left_trigger: f32,
    pub right_trigger: f32,
}

#[derive(Clone, Debug)]
pub struct XInputSlotInfo {
    pub slot: u8,
    pub subtype: u8,
    pub battery_type: u8,
    pub battery_level: u8,
    pub battery_percent: Option<i32>,
    pub charging: bool,
    pub wired_power: bool,
    pub battery_label: String,
}

#[derive(Clone, Debug)]
pub struct UsbGamepadNode {
    pub vendor_id: u16,
    pub product_id: u16,
    pub summary: UsbDescriptorSummary,
    pub container_id: Option<String>,
    pub instance_id: Option<String>,
}

/// Normalize signed 16-bit thumbstick axis (`-32768..=32767`) to `-1.0..=1.0`.
pub fn normalize_thumb_i16(raw: i16) -> f32 {
    if raw >= 0 {
        (f32::from(raw) / 32767.0).clamp(-1.0, 1.0)
    } else {
        (f32::from(raw) / 32768.0).clamp(-1.0, 1.0)
    }
}

/// Normalize 8-bit trigger (`0..=255`) to `0.0..=1.0`.
pub fn normalize_trigger_u8(raw: u8) -> f32 {
    (f32::from(raw) / 255.0).clamp(0.0, 1.0)
}

/// Convert `XINPUT_GAMEPAD.wButtons` bitmask into GearPulse's unified button mask.
pub fn decode_xinput_buttons(w_buttons: u16) -> u32 {
    let mut out = 0u32;
    let map: [(u16, u32); 14] = [
        (0x0001, buttons::DPAD_UP),
        (0x0002, buttons::DPAD_DOWN),
        (0x0004, buttons::DPAD_LEFT),
        (0x0008, buttons::DPAD_RIGHT),
        (0x0010, buttons::START),
        (0x0020, buttons::BACK),
        (0x0040, buttons::LS),
        (0x0080, buttons::RS),
        (0x0100, buttons::LB),
        (0x0200, buttons::RB),
        (0x1000, buttons::A),
        (0x2000, buttons::B),
        (0x4000, buttons::X),
        (0x8000, buttons::Y),
    ];
    for (xi_bit, gp_bit) in map {
        if (w_buttons & xi_bit) != 0 {
            out |= gp_bit;
        }
    }
    out
}

/// Parse USB Configuration Descriptor bytes to count interfaces, read `wTotalLength`,
/// and inspect the first interrupt IN endpoint's `bInterval`.
pub fn parse_config_descriptor_summary(cfg: &[u8]) -> (u8, u16, Option<u8>) {
    if cfg.len() < 4 || cfg[1] != 0x02 {
        return (0, cfg.len() as u16, None);
    }
    let total_len = u16::from_le_bytes([cfg[2], cfg[3]]).min(cfg.len() as u16);
    let mut offset = 0usize;
    let mut iface_count = 0u8;
    let mut b_interval_in: Option<u8> = None;

    while offset + 2 <= total_len as usize {
        let len = cfg[offset] as usize;
        if len < 2 || offset + len > total_len as usize {
            break;
        }
        let desc_type = cfg[offset + 1];
        if desc_type == 0x04 && len >= 9 {
            iface_count = iface_count.saturating_add(1);
        } else if desc_type == 0x05 && len >= 7 && b_interval_in.is_none() {
            let ep_addr = cfg[offset + 2];
            if (ep_addr & 0x80) != 0 {
                b_interval_in = Some(cfg[offset + 6]);
            }
        }
        offset += len;
    }

    (iface_count, total_len, b_interval_in)
}

pub fn xinput_battery_to_percent(battery_type: u8, battery_level: u8) -> (Option<i32>, bool, String) {
    // Windows XInput BATTERY_TYPE_* constants:
    // 0 = DISCONNECTED, 1 = WIRED, 2 = ALKALINE, 3 = NIMH, 255 = UNKNOWN
    match battery_type {
        1 => (Some(100), true, "Wired".to_string()),
        2 | 3 => {
            let (pct, label) = match battery_level {
                0 => (Some(10), "Empty".to_string()),
                1 => (Some(30), "Low".to_string()),
                2 => (Some(65), "Medium".to_string()),
                3 => (Some(95), "Full".to_string()),
                _ => (None, "Unknown".to_string()),
            };
            (pct, false, label)
        }
        _ => (None, false, "Unknown".to_string()),
    }
}

#[cfg(windows)]
mod win_impl {
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;

    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiEnumDeviceInterfaces,
        SetupDiGetClassDevsW, SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceInterfaceDetailW,
        DIGCF_ALLCLASSES, DIGCF_DEVICEINTERFACE, DIGCF_PRESENT, HDEVINFO,
        SP_DEVICE_INTERFACE_DATA, SP_DEVINFO_DATA,
    };
    use windows_sys::Win32::UI::Input::XboxController::{
        BATTERY_DEVTYPE_GAMEPAD, XINPUT_BATTERY_INFORMATION, XINPUT_CAPABILITIES,
        XINPUT_FLAG_GAMEPAD, XINPUT_STATE, XINPUT_VIBRATION,
    };

    use super::*;

    type Handle = *mut c_void;
    const INVALID_HANDLE: Handle = (-1isize) as Handle;
    const INVALID_HDEVINFO: HDEVINFO = -1isize;
    const ERROR_SUCCESS: u32 = 0;

    #[repr(C)]
    struct LocalDevPropKey {
        fmtid: windows_sys::core::GUID,
        pid: u32,
    }

    #[allow(clashing_extern_declarations)]
    #[link(name = "setupapi")]
    extern "system" {
        fn SetupDiGetDevicePropertyW(
            device_info_set: HDEVINFO,
            device_info_data: *const SP_DEVINFO_DATA,
            property_key: *const LocalDevPropKey,
            property_type: *mut u32,
            property_buffer: *mut u8,
            property_buffer_size: u32,
            required_size: *mut u32,
            flags: u32,
        ) -> i32;
    }
    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 0x0000_0001;
    const FILE_SHARE_WRITE: u32 = 0x0000_0002;
    const OPEN_EXISTING: u32 = 3;

    const IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX: u32 = 0x0022_0448;
    const IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION: u32 = 0x0022_0410;

    #[link(name = "kernel32")]
    extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *const c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: Handle,
        ) -> Handle;
        fn CloseHandle(hObject: Handle) -> i32;
        fn DeviceIoControl(
            hDevice: Handle,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
    }

    type FnXInputGetState = unsafe extern "system" fn(u32, *mut XINPUT_STATE) -> u32;
    type FnXInputSetState = unsafe extern "system" fn(u32, *const XINPUT_VIBRATION) -> u32;
    type FnXInputGetCapabilities =
        unsafe extern "system" fn(u32, u32, *mut XINPUT_CAPABILITIES) -> u32;
    type FnXInputGetBatteryInformation =
        unsafe extern "system" fn(u32, u8, *mut XINPUT_BATTERY_INFORMATION) -> u32;

    struct XInputApi {
        get_state: FnXInputGetState,
        set_state: FnXInputSetState,
        get_caps: Option<FnXInputGetCapabilities>,
        get_battery: Option<FnXInputGetBatteryInformation>,
    }

    unsafe impl Send for XInputApi {}
    unsafe impl Sync for XInputApi {}

    static XINPUT: OnceLock<Option<XInputApi>> = OnceLock::new();

    fn load_xinput() -> Option<&'static XInputApi> {
        XINPUT
            .get_or_init(|| unsafe {
                let mut module = LoadLibraryW(wide("xinput1_4.dll").as_ptr());
                if module.is_null() {
                    module = LoadLibraryW(wide("xinput9_1_0.dll").as_ptr());
                }
                if module.is_null() {
                    return None;
                }
                let get_state_ptr = GetProcAddress(module, b"XInputGetState\0".as_ptr());
                let set_state_ptr = GetProcAddress(module, b"XInputSetState\0".as_ptr());
                if get_state_ptr.is_null() || set_state_ptr.is_null() {
                    return None;
                }
                let get_caps_ptr = GetProcAddress(module, b"XInputGetCapabilities\0".as_ptr());
                let get_battery_ptr =
                    GetProcAddress(module, b"XInputGetBatteryInformation\0".as_ptr());

                Some(XInputApi {
                    get_state: std::mem::transmute::<*mut c_void, FnXInputGetState>(get_state_ptr),
                    set_state: std::mem::transmute::<*mut c_void, FnXInputSetState>(set_state_ptr),
                    get_caps: (!get_caps_ptr.is_null()).then(|| {
                        std::mem::transmute::<*mut c_void, FnXInputGetCapabilities>(get_caps_ptr)
                    }),
                    get_battery: (!get_battery_ptr.is_null()).then(|| {
                        std::mem::transmute::<*mut c_void, FnXInputGetBatteryInformation>(
                            get_battery_ptr,
                        )
                    }),
                })
            })
            .as_ref()
    }

    fn wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub fn probe_xinput_slots() -> Vec<XInputSlotInfo> {
        let Some(api) = load_xinput() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for slot in 0u8..4 {
            let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
            let rc = unsafe { (api.get_state)(u32::from(slot), &mut state) };
            if rc != ERROR_SUCCESS {
                continue;
            }
            let mut subtype = 1u8;
            if let Some(get_caps) = api.get_caps {
                let mut caps: XINPUT_CAPABILITIES = unsafe { std::mem::zeroed() };
                if unsafe { (get_caps)(u32::from(slot), XINPUT_FLAG_GAMEPAD, &mut caps) }
                    == ERROR_SUCCESS
                {
                    subtype = caps.SubType;
                }
            }
            let (mut battery_type, mut battery_level) = (255u8, 0u8);
            if let Some(get_bat) = api.get_battery {
                let mut info: XINPUT_BATTERY_INFORMATION = unsafe { std::mem::zeroed() };
                if unsafe { (get_bat)(u32::from(slot), BATTERY_DEVTYPE_GAMEPAD, &mut info) }
                    == ERROR_SUCCESS
                {
                    battery_type = info.BatteryType;
                    battery_level = info.BatteryLevel;
                }
            }
            let (battery_percent, wired_power, battery_label) =
                xinput_battery_to_percent(battery_type, battery_level);
            out.push(XInputSlotInfo {
                slot,
                subtype,
                battery_type,
                battery_level,
                battery_percent,
                charging: false,
                wired_power,
                battery_label,
            });
        }
        out
    }

    pub fn read_xinput_slot(slot: u8) -> Option<XInputGamepadSample> {
        if slot >= 4 {
            return None;
        }
        let api = load_xinput()?;
        let mut state: XINPUT_STATE = unsafe { std::mem::zeroed() };
        let rc = unsafe { (api.get_state)(u32::from(slot), &mut state) };
        if rc != ERROR_SUCCESS {
            return None;
        }
        let gp = state.Gamepad;
        Some(XInputGamepadSample {
            slot,
            packet_number: state.dwPacketNumber,
            buttons: decode_xinput_buttons(gp.wButtons),
            left_stick: [
                normalize_thumb_i16(gp.sThumbLX),
                normalize_thumb_i16(gp.sThumbLY),
            ],
            right_stick: [
                normalize_thumb_i16(gp.sThumbRX),
                normalize_thumb_i16(gp.sThumbRY),
            ],
            left_trigger: normalize_trigger_u8(gp.bLeftTrigger),
            right_trigger: normalize_trigger_u8(gp.bRightTrigger),
        })
    }

    pub fn set_xinput_rumble(slot: u8, left_motor: u8, right_motor: u8) -> Result<(), String> {
        if slot >= 4 {
            return Err(format!("Invalid XInput slot {slot}"));
        }
        let api = load_xinput().ok_or_else(|| "xinput1_4.dll not available".to_string())?;
        let vibration = XINPUT_VIBRATION {
            wLeftMotorSpeed: u16::from(left_motor) * 257,
            wRightMotorSpeed: u16::from(right_motor) * 257,
        };
        let rc = unsafe { (api.set_state)(u32::from(slot), &vibration) };
        if rc == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("XInputSetState(slot={slot}) failed with error {rc}"))
        }
    }

    // -----------------------------------------------------------------------
    // USB Hub descriptor enumeration (`IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX`)
    // -----------------------------------------------------------------------

    #[repr(C, packed)]
    #[derive(Clone, Copy)]
    struct UsbDeviceDescriptor {
        b_length: u8,
        b_descriptor_type: u8,
        bcd_usb: u16,
        b_device_class: u8,
        b_device_sub_class: u8,
        b_device_protocol: u8,
        b_max_packet_size0: u8,
        id_vendor: u16,
        id_product: u16,
        bcd_device: u16,
        i_manufacturer: u8,
        i_product: u8,
        i_serial_number: u8,
        b_num_configurations: u8,
    }

    #[repr(C, packed)]
    struct UsbNodeConnectionInfoEx {
        connection_index: u32,
        device_descriptor: UsbDeviceDescriptor,
        current_configuration_value: u8,
        speed: u8,
        device_is_hub: u8,
        device_address: u16,
        number_of_open_pipes: u32,
        connection_status: u32,
        pipe_list: [u8; 1024],
    }

    #[repr(C, packed)]
    struct UsbSetupPacket {
        bm_request: u8,
        b_request: u8,
        w_value: u16,
        w_index: u16,
        w_length: u16,
    }

    #[repr(C, packed)]
    struct UsbDescriptorRequest {
        connection_index: u32,
        setup_packet: UsbSetupPacket,
        data: [u8; 512],
    }

    fn get_usb_string(hub: Handle, port: u32, index: u8) -> Option<String> {
        if index == 0 {
            return None;
        }
        let mut req: UsbDescriptorRequest = unsafe { std::mem::zeroed() };
        req.connection_index = port;
        req.setup_packet.w_value = (0x03u16 << 8) | u16::from(index);
        req.setup_packet.w_index = 0x0409;
        req.setup_packet.w_length = 255;
        let mut bytes_ret = 0u32;
        let sz = std::mem::size_of::<UsbDescriptorRequest>() as u32;
        let ok = unsafe {
            DeviceIoControl(
                hub,
                IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION,
                &mut req as *mut _ as *mut c_void,
                sz,
                &mut req as *mut _ as *mut c_void,
                sz,
                &mut bytes_ret,
                null_mut(),
            )
        };
        if ok == 0 || bytes_ret < 14 {
            return None;
        }
        let b_len = usize::from(req.data[0]);
        if b_len < 2 || b_len > req.data.len() {
            return None;
        }
        let units: Vec<u16> = req.data[2..b_len]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        Some(String::from_utf16_lossy(&units))
    }

    fn get_usb_config(hub: Handle, port: u32) -> Option<Vec<u8>> {
        let mut req: UsbDescriptorRequest = unsafe { std::mem::zeroed() };
        req.connection_index = port;
        req.setup_packet.w_value = 0x02u16 << 8;
        req.setup_packet.w_index = 0;
        req.setup_packet.w_length = 512;
        let mut bytes_ret = 0u32;
        let sz = std::mem::size_of::<UsbDescriptorRequest>() as u32;
        let ok = unsafe {
            DeviceIoControl(
                hub,
                IOCTL_USB_GET_DESCRIPTOR_FROM_NODE_CONNECTION,
                &mut req as *mut _ as *mut c_void,
                sz,
                &mut req as *mut _ as *mut c_void,
                sz,
                &mut bytes_ret,
                null_mut(),
            )
        };
        if ok == 0 || bytes_ret < 21 {
            return None;
        }
        let total = u16::from_le_bytes([req.data[2], req.data[3]]) as usize;
        let clamped = total.min(req.data.len());
        Some(req.data[..clamped].to_vec())
    }

    fn collect_usb_container_ids() -> Vec<(u16, u16, String, String)> {
        const DEVPKEY_DEVICE_CONTAINERID: LocalDevPropKey = LocalDevPropKey {
            fmtid: windows_sys::core::GUID {
                data1: 0x8C7E_D206,
                data2: 0x3F8A,
                data3: 0x4827,
                data4: [0xB3, 0xAB, 0xAE, 0x9E, 0x1F, 0xAE, 0xFC, 0x6C],
            },
            pid: 2,
        };

        let mut out = Vec::new();
        let set = unsafe {
            SetupDiGetClassDevsW(
                null(),
                wide("USB").as_ptr(),
                null_mut(),
                DIGCF_ALLCLASSES | DIGCF_PRESENT,
            )
        };
        if set == INVALID_HDEVINFO || set == 0 {
            return out;
        }
        let mut idx = 0u32;
        loop {
            let mut dev: SP_DEVINFO_DATA = unsafe { std::mem::zeroed() };
            dev.cbSize = std::mem::size_of::<SP_DEVINFO_DATA>() as u32;
            if unsafe { SetupDiEnumDeviceInfo(set, idx, &mut dev) } == 0 {
                break;
            }
            idx += 1;

            let mut inst_buf = [0u16; 260];
            let mut req_len = 0u32;
            if unsafe {
                SetupDiGetDeviceInstanceIdW(
                    set,
                    &dev,
                    inst_buf.as_mut_ptr(),
                    inst_buf.len() as u32,
                    &mut req_len,
                )
            } == 0
            {
                continue;
            }
            let end = inst_buf.iter().position(|&c| c == 0).unwrap_or(inst_buf.len());
            let inst = String::from_utf16_lossy(&inst_buf[..end]);
            let upper = inst.to_ascii_uppercase();
            let Some((vid, pid)) = parse_vid_pid_from_instance(&upper) else {
                continue;
            };

            let mut prop_type = 0u32;
            let mut guid_buf = [0u8; 16];
            let mut needed = 0u32;
            let ok = unsafe {
                SetupDiGetDevicePropertyW(
                    set,
                    &dev,
                    &DEVPKEY_DEVICE_CONTAINERID,
                    &mut prop_type,
                    guid_buf.as_mut_ptr(),
                    16,
                    &mut needed,
                    0,
                )
            };
            if ok != 0 {
                let d1 = u32::from_le_bytes([guid_buf[0], guid_buf[1], guid_buf[2], guid_buf[3]]);
                let d2 = u16::from_le_bytes([guid_buf[4], guid_buf[5]]);
                let d3 = u16::from_le_bytes([guid_buf[6], guid_buf[7]]);
                let container = format!(
                    "{{{d1:08X}-{d2:04X}-{d3:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
                    guid_buf[8],
                    guid_buf[9],
                    guid_buf[10],
                    guid_buf[11],
                    guid_buf[12],
                    guid_buf[13],
                    guid_buf[14],
                    guid_buf[15]
                );
                out.push((vid, pid, container, inst));
            }
        }
        unsafe { SetupDiDestroyDeviceInfoList(set) };
        out
    }

    pub fn parse_vid_pid_from_instance(upper: &str) -> Option<(u16, u16)> {
        let vid_pos = upper.find("VID_")?;
        let pid_pos = upper.find("PID_")?;
        let vid = u16::from_str_radix(upper.get(vid_pos + 4..vid_pos + 8)?, 16).ok()?;
        let pid = u16::from_str_radix(upper.get(pid_pos + 4..pid_pos + 8)?, 16).ok()?;
        Some((vid, pid))
    }

    pub fn enumerate_usb_gamepads() -> Vec<UsbGamepadNode> {
        let guid_usb_hub = windows_sys::core::GUID {
            data1: 0xF18A_0E88,
            data2: 0xC30C,
            data3: 0x11D0,
            data4: [0x88, 0x15, 0x00, 0xA0, 0xC9, 0x06, 0xBE, 0xD8],
        };
        let containers = collect_usb_container_ids();
        let mut nodes = Vec::new();

        let hub_set = unsafe {
            SetupDiGetClassDevsW(
                &guid_usb_hub,
                null(),
                null_mut(),
                DIGCF_PRESENT | DIGCF_DEVICEINTERFACE,
            )
        };
        if hub_set == INVALID_HDEVINFO || hub_set == 0 {
            return nodes;
        }

        let mut idx = 0u32;
        loop {
            let mut iface_data: SP_DEVICE_INTERFACE_DATA = unsafe { std::mem::zeroed() };
            iface_data.cbSize = std::mem::size_of::<SP_DEVICE_INTERFACE_DATA>() as u32;
            if unsafe { SetupDiEnumDeviceInterfaces(hub_set, null(), &guid_usb_hub, idx, &mut iface_data) } == 0 {
                break;
            }
            idx += 1;

            let mut req_bytes = 0u32;
            unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    hub_set,
                    &iface_data,
                    null_mut(),
                    0,
                    &mut req_bytes,
                    null_mut(),
                );
            }
            if req_bytes < 8 || req_bytes > 4096 {
                continue;
            }
            let mut detail_buf = vec![0u8; req_bytes as usize];
            // SP_DEVICE_INTERFACE_DETAIL_DATA_W.cbSize is 8 on 64-bit Windows (4 + 2 aligned to 8).
            let cb_size: u32 = if std::mem::size_of::<usize>() == 8 { 8 } else { 6 };
            detail_buf[0..4].copy_from_slice(&cb_size.to_le_bytes());

            if unsafe {
                SetupDiGetDeviceInterfaceDetailW(
                    hub_set,
                    &iface_data,
                    detail_buf.as_mut_ptr() as *mut _,
                    req_bytes,
                    &mut req_bytes,
                    null_mut(),
                )
            } == 0
            {
                continue;
            }

            let path_ptr = unsafe { detail_buf.as_ptr().add(4) as *const u16 };
            let hub_handle = unsafe {
                CreateFileW(
                    path_ptr,
                    GENERIC_WRITE | GENERIC_READ,
                    FILE_SHARE_READ | FILE_SHARE_WRITE,
                    null(),
                    OPEN_EXISTING,
                    0,
                    null_mut(),
                )
            };
            if hub_handle == INVALID_HANDLE || hub_handle.is_null() {
                continue;
            }

            for port in 1u32..=24 {
                let mut info: UsbNodeConnectionInfoEx = unsafe { std::mem::zeroed() };
                info.connection_index = port;
                let mut bytes_ret = 0u32;
                let sz = std::mem::size_of::<UsbNodeConnectionInfoEx>() as u32;
                let ok = unsafe {
                    DeviceIoControl(
                        hub_handle,
                        IOCTL_USB_GET_NODE_CONNECTION_INFORMATION_EX,
                        &mut info as *mut _ as *mut c_void,
                        sz,
                        &mut info as *mut _ as *mut c_void,
                        sz,
                        &mut bytes_ret,
                        null_mut(),
                    )
                };
                if ok == 0 || info.connection_status != 1 || info.device_is_hub != 0 {
                    continue;
                }
                let desc = info.device_descriptor;
                let vid = desc.id_vendor;
                let pid = desc.id_product;
                if vid == 0 || pid == 0 {
                    continue;
                }
                // Inspect gamepads/controllers (known gamepad VIDs or vendor-specific XUSB class 0xFF).
                let is_candidate = desc.b_device_class == 0xFF
                    || matches!(vid, 0x045E | 0x054C | 0x057E | 0x2DC8 | 0x3537 | 0x04B4 | 0x37D7 | 0x413D | 0x2345 | 0x0F0D | 0x046D | 0x1532 | 0x28DE);
                if !is_candidate {
                    continue;
                }

                let manufacturer = get_usb_string(hub_handle, port, desc.i_manufacturer);
                let product = get_usb_string(hub_handle, port, desc.i_product);
                let serial = get_usb_string(hub_handle, port, desc.i_serial_number);
                let (interface_count, config_total_length, b_interval_in) =
                    get_usb_config(hub_handle, port)
                        .map(|cfg| parse_config_descriptor_summary(&cfg))
                        .unwrap_or((0, 0, None));

                let matched_pnp = containers.iter().find(|(v, p, _, _)| *v == vid && *p == pid);

                nodes.push(UsbGamepadNode {
                    vendor_id: vid,
                    product_id: pid,
                    summary: UsbDescriptorSummary {
                        bcd_device: desc.bcd_device,
                        manufacturer,
                        product,
                        serial,
                        interface_count,
                        config_total_length,
                        b_interval_in,
                    },
                    container_id: matched_pnp.map(|x| x.2.clone()),
                    instance_id: matched_pnp.map(|x| x.3.clone()),
                });
            }

            unsafe { CloseHandle(hub_handle) };
        }

        unsafe { SetupDiDestroyDeviceInfoList(hub_set) };
        nodes
    }

    // -----------------------------------------------------------------------
    // Optional Windows.Gaming.Input (WGI) Impulse Trigger vibration (Xbox One/Series/Elite 2)
    // -----------------------------------------------------------------------

    #[repr(C)]
    #[derive(Clone, Copy)]
    struct WgiGamepadVibration {
        left_motor: f64,
        right_motor: f64,
        left_trigger: f64,
        right_trigger: f64,
    }

    #[repr(C)]
    struct HStringHeader {
        reserved: [u8; 24],
    }

    /// Attempt to drive Xbox Impulse Triggers via `Windows.Gaming.Input.Gamepad` COM WinRT ABI.
    /// Falls back cleanly with an explanatory message if WGI sees 0 gamepads (e.g. windowless thread).
    pub fn set_wgi_impulse_triggers(
        slot_hint: usize,
        left_motor: u8,
        right_motor: u8,
        left_trigger: u8,
        right_trigger: u8,
    ) -> Result<(), String> {
        unsafe {
            let combase = LoadLibraryW(wide("combase.dll").as_ptr());
            if combase.is_null() {
                return Err("combase.dll unavailable for WGI impulse triggers".to_string());
            }
            type FnRoInitialize = unsafe extern "system" fn(i32) -> i32;
            type FnWinCreateStrRef =
                unsafe extern "system" fn(*const u16, u32, *mut HStringHeader, *mut *mut c_void) -> i32;
            type FnRoGetActivationFactory = unsafe extern "system" fn(
                *mut c_void,
                *const windows_sys::core::GUID,
                *mut *mut c_void,
            ) -> i32;

            let ro_init: FnRoInitialize = std::mem::transmute(GetProcAddress(combase, b"RoInitialize\0".as_ptr()));
            let mk_hstr: FnWinCreateStrRef = std::mem::transmute(GetProcAddress(combase, b"WindowsCreateStringReference\0".as_ptr()));
            let get_factory: FnRoGetActivationFactory = std::mem::transmute(GetProcAddress(combase, b"RoGetActivationFactory\0".as_ptr()));

            // RO_INIT_MULTITHREADED = 1 (RPC_E_CHANGED_MODE = 0x80010106 is OK)
            let _ = ro_init(1);

            let class_name = wide("Windows.Gaming.Input.Gamepad");
            let mut header: HStringHeader = std::mem::zeroed();
            let mut hstr: *mut c_void = null_mut();
            let hr = mk_hstr(
                class_name.as_ptr(),
                (class_name.len() - 1) as u32,
                &mut header,
                &mut hstr,
            );
            if hr < 0 {
                return Err(format!("WindowsCreateStringReference failed (0x{hr:08X})"));
            }

            // IGamepadStatics = {8BBCE529-D49C-39E9-9560-E47DDE96B7C8}
            let iid_statics = windows_sys::core::GUID {
                data1: 0x8BBC_E529,
                data2: 0xD49C,
                data3: 0x39E9,
                data4: [0x95, 0x60, 0xE4, 0x7D, 0xDE, 0x96, 0xB7, 0xC8],
            };
            let mut statics: *mut c_void = null_mut();
            let hr = get_factory(hstr, &iid_statics, &mut statics);
            if hr < 0 || statics.is_null() {
                return Err(format!("WGI Gamepad activation factory unavailable (0x{hr:08X})"));
            }

            let statics_vtbl = *(statics as *const *const *const c_void);
            // IGamepadStatics::get_Gamepads is vtable slot 10
            type FnGetGamepads = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
            let get_gamepads: FnGetGamepads = std::mem::transmute(*statics_vtbl.add(10));
            let mut list: *mut c_void = null_mut();
            let hr = get_gamepads(statics, &mut list);
            // Release statics (slot 2)
            type FnRelease = unsafe extern "system" fn(*mut c_void) -> u32;
            let release_statics: FnRelease = std::mem::transmute(*statics_vtbl.add(2));
            release_statics(statics);

            if hr < 0 || list.is_null() {
                return Err(format!("WGI Gamepad.Gamepads failed (0x{hr:08X})"));
            }

            let list_vtbl = *(list as *const *const *const c_void);
            // IVectorView<Gamepad>::GetAt (slot 6), get_Size (slot 7)
            type FnGetSize = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
            type FnGetAt = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
            let get_size: FnGetSize = std::mem::transmute(*list_vtbl.add(7));
            let get_at: FnGetAt = std::mem::transmute(*list_vtbl.add(6));
            let release_list: FnRelease = std::mem::transmute(*list_vtbl.add(2));

            let mut count = 0u32;
            let _ = get_size(list, &mut count);
            if count == 0 {
                release_list(list);
                return Err(
                    "Windows.Gaming.Input returned 0 gamepads (requires an active foreground window session for WGI)"
                        .to_string(),
                );
            }

            let target_idx = (slot_hint as u32).min(count - 1);
            let mut pad: *mut c_void = null_mut();
            let hr = get_at(list, target_idx, &mut pad);
            release_list(list);
            if hr < 0 || pad.is_null() {
                return Err(format!("WGI GetAt({target_idx}) failed (0x{hr:08X})"));
            }

            let pad_vtbl = *(pad as *const *const *const c_void);
            // IGamepad::put_Vibration is vtable slot 7. On x64 Windows ABI, 32-byte struct is passed by ref.
            type FnPutVibration =
                unsafe extern "system" fn(*mut c_void, *const WgiGamepadVibration) -> i32;
            let put_vibration: FnPutVibration = std::mem::transmute(*pad_vtbl.add(7));
            let release_pad: FnRelease = std::mem::transmute(*pad_vtbl.add(2));

            let vib = WgiGamepadVibration {
                left_motor: f64::from(left_motor) / 255.0,
                right_motor: f64::from(right_motor) / 255.0,
                left_trigger: f64::from(left_trigger) / 255.0,
                right_trigger: f64::from(right_trigger) / 255.0,
            };
            let hr = put_vibration(pad, &vib);
            release_pad(pad);
            if hr < 0 {
                Err(format!("WGI put_Vibration failed (0x{hr:08X})"))
            } else {
                Ok(())
            }
        }
    }
}

#[cfg(not(windows))]
mod win_impl {
    use super::*;

    pub fn probe_xinput_slots() -> Vec<XInputSlotInfo> {
        Vec::new()
    }
    pub fn read_xinput_slot(_slot: u8) -> Option<XInputGamepadSample> {
        None
    }
    pub fn set_xinput_rumble(_slot: u8, _left: u8, _right: u8) -> Result<(), String> {
        Err("XInput is Windows-only".to_string())
    }
    pub fn enumerate_usb_gamepads() -> Vec<UsbGamepadNode> {
        Vec::new()
    }
    pub fn set_wgi_impulse_triggers(
        _slot_hint: usize,
        _lm: u8,
        _rm: u8,
        _lt: u8,
        _rt: u8,
    ) -> Result<(), String> {
        Err("Windows.Gaming.Input is Windows-only".to_string())
    }
}

pub use win_impl::{
    enumerate_usb_gamepads, probe_xinput_slots, read_xinput_slot, set_wgi_impulse_triggers,
    set_xinput_rumble,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_thumbsticks_and_triggers() {
        assert_eq!(normalize_thumb_i16(0), 0.0);
        assert!((normalize_thumb_i16(32767) - 1.0).abs() < 1e-5);
        assert!((normalize_thumb_i16(-32768) + 1.0).abs() < 1e-5);
        assert_eq!(normalize_trigger_u8(0), 0.0);
        assert!((normalize_trigger_u8(255) - 1.0).abs() < 1e-5);
    }

    #[test]
    fn decodes_xinput_button_flags() {
        let mask = decode_xinput_buttons(0x1000 | 0x0100 | 0x0001 | 0x0010);
        assert_ne!(mask & buttons::A, 0);
        assert_ne!(mask & buttons::LB, 0);
        assert_ne!(mask & buttons::DPAD_UP, 0);
        assert_ne!(mask & buttons::START, 0);
        assert_eq!(mask & buttons::B, 0);
    }

    #[test]
    fn parses_manba_one_usb_config_descriptor() {
        // Exact config_hex from tmp-dev/gamepads/research/usb_descriptor_045e.json
        let cfg: [u8; 49] = [
            0x09, 0x02, 0x31, 0x00, 0x01, 0x01, 0x00, 0x80, 0xFA, // config (49 bytes)
            0x09, 0x04, 0x00, 0x00, 0x02, 0xFF, 0x5D, 0x01, 0x00, // interface 0
            0x11, 0x21, 0x00, 0x01, 0x01, 0x25, 0x81, 0x14, 0x00, 0x00, 0x00, 0x00, 0x13, 0x01,
            0x08, 0x00, 0x00, // XUSB descriptor
            0x07, 0x05, 0x81, 0x03, 0x20, 0x00, 0x04, // EP IN 0x81, bInterval=4
            0x07, 0x05, 0x01, 0x03, 0x20, 0x00, 0x08, // EP OUT 0x01
        ];
        let (ifaces, total, interval) = parse_config_descriptor_summary(&cfg);
        assert_eq!(ifaces, 1);
        assert_eq!(total, 49);
        assert_eq!(interval, Some(4));
    }
}
