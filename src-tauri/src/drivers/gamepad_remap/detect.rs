//! Read-only detection of optional ViGEmBus, LuminalVGBus, and HidHide kernel drivers.
//!
//! GearPulse never bundles or silently installs kernel drivers. This module only
//! inspects Windows registry, Service Control Manager, PnP device interfaces, and
//! driver file version info in read-only mode.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Official signed release URL for legacy ViGEmBus (BSD-3-Clause, archived v1.22).
pub const VIGEMBUS_RELEASES_URL: &str = "https://github.com/nefarius/ViGEmBus/releases";
/// Official signed release URL for the maintained LuminalVGBus fork (BSD-3-Clause).
pub const LUMINALVGBUS_RELEASES_URL: &str = "https://github.com/NortheBridge/LuminalVGBus/releases";
/// Official signed release URL for HidHide (MIT).
pub const HIDHIDE_RELEASES_URL: &str = "https://github.com/nefarius/HidHide/releases";

/// Presence and health of one optional Windows kernel driver.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DriverPresence {
    pub id: String,
    pub name: String,
    pub installed: bool,
    pub running: bool,
    pub device_accessible: bool,
    pub version: Option<String>,
    pub service_state: String,
    pub image_path: Option<String>,
    pub releases_url: String,
    pub uninstall_hint: String,
}

/// Combined read-only status of the virtual gamepad driver stack.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RemapDriversStatus {
    pub virtual_bus_ready: bool,
    pub active_bus_name: Option<String>,
    pub hidhide_ready: bool,
    pub vigembus: DriverPresence,
    pub luminal_vgbus: DriverPresence,
    pub hidhide: DriverPresence,
    pub anti_cheat_warning: String,
}

/// Resolves a Windows kernel `ImagePath` registry string into a local filesystem path.
pub(crate) fn resolve_kernel_image_path(raw: &str) -> PathBuf {
    let trimmed = raw.trim().trim_matches('"');
    let sys_root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".to_string());
    if let Some(rest) = trimmed.strip_prefix(r"\SystemRoot\") {
        return PathBuf::from(sys_root).join(rest);
    }
    if let Some(rest) = trimmed.strip_prefix(r"System32\") {
        return PathBuf::from(sys_root).join("System32").join(rest);
    }
    if let Some(rest) = trimmed.strip_prefix(r"\??\") {
        return PathBuf::from(rest);
    }
    PathBuf::from(trimmed)
}

/// Formats a `VS_FIXEDFILEINFO` `dwFileVersionMS` / `dwFileVersionLS` pair as `major.minor.build.rev`.
pub(crate) fn format_fixed_version(ms: u32, ls: u32) -> String {
    let major = (ms >> 16) & 0xffff;
    let minor = ms & 0xffff;
    let build = (ls >> 16) & 0xffff;
    let rev = ls & 0xffff;
    format!("{major}.{minor}.{build}.{rev}")
}

/// Maps SCM `dwCurrentState` integer to a stable status label.
pub(crate) fn service_state_label(state: Option<u32>) -> &'static str {
    match state {
        Some(1) => "stopped",
        Some(2) => "start_pending",
        Some(3) => "stop_pending",
        Some(4) => "running",
        Some(5) => "continue_pending",
        Some(6) => "pause_pending",
        Some(7) => "paused",
        Some(_) => "unknown",
        None => "missing",
    }
}

/// Inspects ViGEmBus, LuminalVGBus, and HidHide without modifying any system state.
pub fn detect_drivers() -> RemapDriversStatus {
    #[cfg(windows)]
    {
        imp::detect_drivers_win()
    }
    #[cfg(not(windows))]
    {
        RemapDriversStatus {
            virtual_bus_ready: false,
            active_bus_name: None,
            hidhide_ready: false,
            vigembus: DriverPresence {
                id: "vigembus".into(),
                name: "ViGEmBus".into(),
                installed: false,
                running: false,
                device_accessible: false,
                version: None,
                service_state: "missing".into(),
                image_path: None,
                releases_url: VIGEMBUS_RELEASES_URL.into(),
                uninstall_hint: "Windows only.".into(),
            },
            luminal_vgbus: DriverPresence {
                id: "luminalvgbus".into(),
                name: "LuminalVGBus".into(),
                installed: false,
                running: false,
                device_accessible: false,
                version: None,
                service_state: "missing".into(),
                image_path: None,
                releases_url: LUMINALVGBUS_RELEASES_URL.into(),
                uninstall_hint: "Windows only.".into(),
            },
            hidhide: DriverPresence {
                id: "hidhide".into(),
                name: "HidHide".into(),
                installed: false,
                running: false,
                device_accessible: false,
                version: None,
                service_state: "missing".into(),
                image_path: None,
                releases_url: HIDHIDE_RELEASES_URL.into(),
                uninstall_hint: "Windows only.".into(),
            },
            anti_cheat_warning: "Virtual controllers require Windows.".into(),
        }
    }
}

#[cfg(windows)]
mod imp {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_List_SizeW, CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
    };
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_ACCESS_DENIED, HANDLE, INVALID_HANDLE_VALUE,
    };

    type Hkey = *mut c_void;
    const HKEY_LOCAL_MACHINE: Hkey = (-2147483646i32 as isize) as Hkey; // 0x80000002
    const KEY_READ: u32 = 0x20019;
    const REG_SZ: u32 = 1;
    const REG_EXPAND_SZ: u32 = 2;
    const SC_MANAGER_CONNECT: u32 = 0x0001;
    const SERVICE_QUERY_STATUS: u32 = 0x0004;
    const SC_STATUS_PROCESS_INFO: u32 = 0;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    /// `{96E42B22-F5E9-42F8-B043-ED0F932F014F}` — ViGEmBus / LuminalVGBus interface GUID.
    const GUID_DEVINTERFACE_BUSENUM_VIGEM: windows_sys::core::GUID = windows_sys::core::GUID {
        data1: 0x96E42B22,
        data2: 0xF5E9,
        data3: 0x42F8,
        data4: [0xB0, 0x43, 0xED, 0x0F, 0x93, 0x2F, 0x01, 0x4F],
    };

    #[repr(C)]
    struct ServiceStatusProcess {
        dw_service_type: u32,
        dw_current_state: u32,
        dw_controls_accepted: u32,
        dw_win32_exit_code: u32,
        dw_service_specific_exit_code: u32,
        dw_check_point: u32,
        dw_wait_hint: u32,
        dw_process_id: u32,
        dw_service_flags: u32,
    }

    #[repr(C)]
    struct VsFixedFileInfo {
        dw_signature: u32,
        dw_struc_version: u32,
        dw_file_version_ms: u32,
        dw_file_version_ls: u32,
        dw_product_version_ms: u32,
        dw_product_version_ls: u32,
        dw_file_flags_mask: u32,
        dw_file_flags: u32,
        dw_file_os: u32,
        dw_file_type: u32,
        dw_file_subtype: u32,
        dw_file_date_ms: u32,
        dw_file_date_ls: u32,
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegOpenKeyExW(
            hKey: Hkey,
            lpSubKey: *const u16,
            ulOptions: u32,
            samDesired: u32,
            phkResult: *mut Hkey,
        ) -> u32;
        fn RegQueryValueExW(
            hKey: Hkey,
            lpValueName: *const u16,
            lpReserved: *mut u32,
            lpType: *mut u32,
            lpData: *mut u8,
            lpcbData: *mut u32,
        ) -> u32;
        fn RegCloseKey(hKey: Hkey) -> u32;
        fn OpenSCManagerW(
            lpMachineName: *const u16,
            lpDatabaseName: *const u16,
            dwDesiredAccess: u32,
        ) -> *mut c_void;
        fn OpenServiceW(
            hSCManager: *mut c_void,
            lpServiceName: *const u16,
            dwDesiredAccess: u32,
        ) -> *mut c_void;
        fn QueryServiceStatusEx(
            hService: *mut c_void,
            infoLevel: u32,
            lpBuffer: *mut u8,
            cbBufSize: u32,
            pcbBytesNeeded: *mut u32,
        ) -> i32;
        fn CloseServiceHandle(hSCObject: *mut c_void) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *const c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: HANDLE,
        ) -> HANDLE;
    }

    #[link(name = "version")]
    extern "system" {
        fn GetFileVersionInfoSizeW(lptstrFilename: *const u16, lpdwHandle: *mut u32) -> u32;
        fn GetFileVersionInfoW(
            lptstrFilename: *const u16,
            dwHandle: u32,
            dwLen: u32,
            lpData: *mut c_void,
        ) -> i32;
        fn VerQueryValueW(
            pBlock: *const c_void,
            lpSubBlock: *const u16,
            lplpBuffer: *mut *const c_void,
            puLen: *mut u32,
        ) -> i32;
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn read_service_reg_string(service_name: &str, value_name: &str) -> Option<String> {
        let subkey = to_wide(&format!(r"SYSTEM\CurrentControlSet\Services\{service_name}"));
        let val = to_wide(value_name);
        let mut hkey: Hkey = ptr::null_mut();
        let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc != 0 {
            return None;
        }
        let mut typ = 0u32;
        let mut bytes = 0u32;
        let rc_size = unsafe {
            RegQueryValueExW(
                hkey,
                val.as_ptr(),
                ptr::null_mut(),
                &mut typ,
                ptr::null_mut(),
                &mut bytes,
            )
        };
        if rc_size != 0 || bytes == 0 || (typ != REG_SZ && typ != REG_EXPAND_SZ) {
            unsafe { RegCloseKey(hkey) };
            return None;
        }
        let mut buf = vec![0u16; (bytes as usize + 1) / 2];
        let mut actual_bytes = (buf.len() * 2) as u32;
        let rc_read = unsafe {
            RegQueryValueExW(
                hkey,
                val.as_ptr(),
                ptr::null_mut(),
                &mut typ,
                buf.as_mut_ptr() as *mut u8,
                &mut actual_bytes,
            )
        };
        unsafe { RegCloseKey(hkey) };
        if rc_read != 0 {
            return None;
        }
        let used = (actual_bytes as usize / 2).min(buf.len());
        let end = buf[..used].iter().position(|&c| c == 0).unwrap_or(used);
        Some(String::from_utf16_lossy(&buf[..end]))
    }

    fn service_key_exists(service_name: &str) -> bool {
        let subkey = to_wide(&format!(r"SYSTEM\CurrentControlSet\Services\{service_name}"));
        let mut hkey: Hkey = ptr::null_mut();
        let rc = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_READ, &mut hkey) };
        if rc == 0 {
            unsafe { RegCloseKey(hkey) };
            true
        } else {
            false
        }
    }

    fn query_service_state(service_name: &str) -> Option<u32> {
        unsafe {
            let scm = OpenSCManagerW(ptr::null(), ptr::null(), SC_MANAGER_CONNECT);
            if scm.is_null() {
                return None;
            }
            let svc_w = to_wide(service_name);
            let svc = OpenServiceW(scm, svc_w.as_ptr(), SERVICE_QUERY_STATUS);
            if svc.is_null() {
                CloseServiceHandle(scm);
                return None;
            }
            let mut ssp = ServiceStatusProcess {
                dw_service_type: 0,
                dw_current_state: 0,
                dw_controls_accepted: 0,
                dw_win32_exit_code: 0,
                dw_service_specific_exit_code: 0,
                dw_check_point: 0,
                dw_wait_hint: 0,
                dw_process_id: 0,
                dw_service_flags: 0,
            };
            let mut needed = 0u32;
            let ok = QueryServiceStatusEx(
                svc,
                SC_STATUS_PROCESS_INFO,
                &mut ssp as *mut _ as *mut u8,
                std::mem::size_of::<ServiceStatusProcess>() as u32,
                &mut needed,
            );
            CloseServiceHandle(svc);
            CloseServiceHandle(scm);
            if ok != 0 {
                Some(ssp.dw_current_state)
            } else {
                None
            }
        }
    }

    fn read_file_version(path: &Path) -> Option<String> {
        let path_w = to_wide(&path.to_string_lossy());
        unsafe {
            let mut dummy = 0u32;
            let size = GetFileVersionInfoSizeW(path_w.as_ptr(), &mut dummy);
            if size == 0 {
                return None;
            }
            let mut block = vec![0u8; size as usize];
            if GetFileVersionInfoW(path_w.as_ptr(), 0, size, block.as_mut_ptr() as *mut c_void)
                == 0
            {
                return None;
            }
            let root_w = to_wide(r"\");
            let mut ptr_info: *const c_void = ptr::null();
            let mut len = 0u32;
            if VerQueryValueW(
                block.as_ptr() as *const c_void,
                root_w.as_ptr(),
                &mut ptr_info,
                &mut len,
            ) == 0
                || ptr_info.is_null()
                || (len as usize) < std::mem::size_of::<VsFixedFileInfo>()
            {
                return None;
            }
            let info = &*(ptr_info as *const VsFixedFileInfo);
            if info.dw_signature != 0xFEEF_04BD {
                return None;
            }
            Some(format_fixed_version(
                info.dw_file_version_ms,
                info.dw_file_version_ls,
            ))
        }
    }

    fn vigem_interface_present() -> bool {
        let mut len = 0u32;
        unsafe {
            CM_Get_Device_Interface_List_SizeW(
                &mut len,
                &GUID_DEVINTERFACE_BUSENUM_VIGEM,
                ptr::null(),
                CM_GET_DEVICE_INTERFACE_LIST_PRESENT,
            ) == CR_SUCCESS
                && len > 1
        }
    }

    fn hidhide_device_accessible() -> bool {
        let dev = to_wide(r"\\.\HidHide");
        unsafe {
            let h = CreateFileW(
                dev.as_ptr(),
                0, // read-only attribute check; creates no state change
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            );
            if h != INVALID_HANDLE_VALUE {
                CloseHandle(h);
                true
            } else {
                GetLastError() == ERROR_ACCESS_DENIED
            }
        }
    }

    fn inspect_driver(
        id: &str,
        name: &str,
        service_name: &str,
        releases_url: &str,
        uninstall_hint: &str,
        device_accessible: bool,
    ) -> DriverPresence {
        let reg_exists = service_key_exists(service_name);
        let svc_state = query_service_state(service_name);
        let image_raw = read_service_reg_string(service_name, "ImagePath");
        let resolved = image_raw.as_deref().map(resolve_kernel_image_path);
        let version = resolved
            .as_deref()
            .filter(|p| p.exists())
            .and_then(read_file_version);
        let running = svc_state == Some(4);
        let installed = reg_exists || svc_state.is_some() || device_accessible;

        DriverPresence {
            id: id.to_string(),
            name: name.to_string(),
            installed,
            running,
            device_accessible,
            version,
            service_state: service_state_label(svc_state).to_string(),
            image_path: image_raw,
            releases_url: releases_url.to_string(),
            uninstall_hint: uninstall_hint.to_string(),
        }
    }

    pub(super) fn detect_drivers_win() -> RemapDriversStatus {
        let bus_interface = vigem_interface_present();
        let vigem_svc_running = query_service_state("ViGEmBus") == Some(4);
        let luminal_svc_running = query_service_state("LuminalVGBus") == Some(4);

        let vigembus = inspect_driver(
            "vigembus",
            "ViGEmBus",
            "ViGEmBus",
            VIGEMBUS_RELEASES_URL,
            "Uninstall via Windows Settings -> Apps -> 'ViGEm Bus Driver' (or Device Manager -> System devices -> Nefarius Virtual Gamepad Emulation Bus).",
            bus_interface && (vigem_svc_running || !luminal_svc_running),
        );
        let luminal_vgbus = inspect_driver(
            "luminalvgbus",
            "LuminalVGBus",
            "LuminalVGBus",
            LUMINALVGBUS_RELEASES_URL,
            "Uninstall via Windows Settings -> Apps -> 'LuminalVGBus' (or Device Manager -> System devices -> LuminalVGBus).",
            bus_interface && luminal_svc_running,
        );
        let hidhide_acc = hidhide_device_accessible();
        let hidhide = inspect_driver(
            "hidhide",
            "HidHide",
            "HidHide",
            HIDHIDE_RELEASES_URL,
            "First click 'Reset HidHide changes' in GearPulse so no controller stays hidden, then uninstall via Windows Settings -> Apps -> 'Nefarius HidHide'.",
            hidhide_acc,
        );

        let active_bus_name = if luminal_vgbus.installed && luminal_vgbus.device_accessible {
            Some("LuminalVGBus".to_string())
        } else if vigembus.installed && vigembus.device_accessible {
            Some("ViGEmBus".to_string())
        } else if bus_interface {
            Some("ViGEmBus-compatible".to_string())
        } else {
            None
        };

        RemapDriversStatus {
            virtual_bus_ready: bus_interface,
            active_bus_name,
            hidhide_ready: hidhide.device_accessible,
            vigembus,
            luminal_vgbus,
            hidhide,
            anti_cheat_warning: "Some kernel-level anti-cheat systems flag virtual controllers (ViGEmBus) or HID cloaking (HidHide). Disable system remap before launching competitive anti-cheat games.".to_string(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resolve_kernel_image_paths() {
        let p = resolve_kernel_image_path(r"\SystemRoot\System32\drivers\ViGEmBus.sys");
        assert!(p.to_string_lossy().ends_with(r"System32\drivers\ViGEmBus.sys"));
        assert!(!p.to_string_lossy().starts_with(r"\SystemRoot"));

        let p2 = resolve_kernel_image_path(r"\??\C:\Drivers\HidHide.sys");
        assert_eq!(p2, PathBuf::from(r"C:\Drivers\HidHide.sys"));
    }

    #[test]
    fn format_version_quad() {
        let ms = (1 << 16) | 22;
        let ls = (0 << 16) | 1;
        assert_eq!(format_fixed_version(ms, ls), "1.22.0.1");
    }

    #[test]
    fn service_state_labels() {
        assert_eq!(service_state_label(Some(4)), "running");
        assert_eq!(service_state_label(Some(1)), "stopped");
        assert_eq!(service_state_label(None), "missing");
    }

    #[test]
    fn detect_drivers_is_read_only_and_populates_official_urls() {
        let st = detect_drivers();
        assert_eq!(st.vigembus.releases_url, VIGEMBUS_RELEASES_URL);
        assert_eq!(st.luminal_vgbus.releases_url, LUMINALVGBUS_RELEASES_URL);
        assert_eq!(st.hidhide.releases_url, HIDHIDE_RELEASES_URL);
    }
}
