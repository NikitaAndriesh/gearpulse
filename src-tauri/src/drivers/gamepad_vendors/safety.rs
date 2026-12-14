//! Hardware safety guards for vendor gamepad configuration.
//!
//! Prevents any configuration write while a controller or dongle is enumerated
//! in a bootloader, DFU, or receiver-update state (such as Manba One's
//! `1A34:F517` "Receiver Update" mode, ZhiXu `8087:1024` DFU mass-storage
//! bootloader, or JieLi `4C4A:2342` BR23 UBOOT loader).
//!
//! GearPulse is licensed under AGPL-3.0-or-later.

use hidapi::DeviceInfo;
use serde::{Deserialize, Serialize};

pub const MANBA_RECEIVER_UPDATE_VID: u16 = 0x1A34;
pub const MANBA_RECEIVER_UPDATE_PID: u16 = 0xF517;

pub const ZHIXU_DFU_VID: u16 = 0x8087;
pub const ZHIXU_DFU_PID: u16 = 0x1024;

pub const JIELI_UBOOT_VID: u16 = 0x4C4A;
pub const JIELI_UBOOT_PID: u16 = 0x2342;

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SafetyGuardStatus {
    pub writes_blocked: bool,
    pub receiver_update_mode: bool,
    pub dfu_mode: bool,
    pub jieli_uboot_mode: bool,
    pub detected_devices: Vec<String>,
    pub reasons: Vec<String>,
}

/// Classify a USB VID:PID pair against known firmware/bootloader modes where
/// runtime configuration writes must be refused.
pub fn classify_blocked_vid_pid(vid: u16, pid: u16) -> Option<&'static str> {
    match (vid, pid) {
        (MANBA_RECEIVER_UPDATE_VID, MANBA_RECEIVER_UPDATE_PID) => {
            Some("Manba Receiver Update mode (1A34:F517)")
        }
        (ZHIXU_DFU_VID, ZHIXU_DFU_PID) => Some("ZhiXu DFU bootloader mode (8087:1024)"),
        (JIELI_UBOOT_VID, JIELI_UBOOT_PID) => Some("JieLi BR23 UBOOT mode (4C4A:2342)"),
        _ => None,
    }
}

/// Pure classifier over HID device metadata and optional Windows PnP USB instance IDs.
pub fn evaluate_safety_guard(
    hid_infos: &[DeviceInfo],
    pnp_instance_ids: &[String],
) -> SafetyGuardStatus {
    let mut status = SafetyGuardStatus::default();

    for info in hid_infos {
        let vid = info.vendor_id();
        let pid = info.product_id();
        if let Some(reason) = classify_blocked_vid_pid(vid, pid) {
            record_blocked(&mut status, vid, pid, reason);
        }
    }

    for instance in pnp_instance_ids {
        if let Some((vid, pid)) = parse_pnp_vid_pid(instance) {
            if let Some(reason) = classify_blocked_vid_pid(vid, pid) {
                record_blocked(&mut status, vid, pid, reason);
            }
        }
    }

    status.writes_blocked =
        status.receiver_update_mode || status.dfu_mode || status.jieli_uboot_mode;
    status
}

fn record_blocked(status: &mut SafetyGuardStatus, vid: u16, pid: u16, reason: &'static str) {
    match (vid, pid) {
        (MANBA_RECEIVER_UPDATE_VID, MANBA_RECEIVER_UPDATE_PID) => {
            status.receiver_update_mode = true;
        }
        (ZHIXU_DFU_VID, ZHIXU_DFU_PID) => {
            status.dfu_mode = true;
        }
        (JIELI_UBOOT_VID, JIELI_UBOOT_PID) => {
            status.jieli_uboot_mode = true;
        }
        _ => {}
    }
    let id = format!("{vid:04X}:{pid:04X}");
    if !status.detected_devices.contains(&id) {
        status.detected_devices.push(id);
    }
    let reason_str = reason.to_string();
    if !status.reasons.contains(&reason_str) {
        status.reasons.push(reason_str);
    }
}

/// Parse `VID_XXXX&PID_YYYY` from a Windows PnP device instance ID.
pub fn parse_pnp_vid_pid(instance_id: &str) -> Option<(u16, u16)> {
    let upper = instance_id.to_ascii_uppercase();
    let vid_idx = upper.find("VID_")? + 4;
    let vid_hex = upper.get(vid_idx..vid_idx + 4)?;
    let pid_idx = upper.find("PID_")? + 4;
    let pid_hex = upper.get(pid_idx..pid_idx + 4)?;
    let vid = u16::from_str_radix(vid_hex, 16).ok()?;
    let pid = u16::from_str_radix(pid_hex, 16).ok()?;
    Some((vid, pid))
}

#[cfg(windows)]
fn present_usb_instance_ids() -> Vec<String> {
    use std::ptr;
    use windows_sys::Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_ID_ListW, CM_Get_Device_ID_List_SizeW, CM_GETIDLIST_FILTER_PRESENT,
        CR_SUCCESS,
    };

    let flags = CM_GETIDLIST_FILTER_PRESENT;
    let mut len = 0u32;
    unsafe {
        if CM_Get_Device_ID_List_SizeW(&mut len, ptr::null(), flags) != CR_SUCCESS || len == 0 {
            return Vec::new();
        }
        let mut buf = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(ptr::null(), buf.as_mut_ptr(), len, flags) != CR_SUCCESS {
            return Vec::new();
        }
        buf.split(|&c| c == 0)
            .filter(|slice| !slice.is_empty())
            .map(String::from_utf16_lossy)
            .filter(|s| s.to_ascii_uppercase().starts_with("USB\\"))
            .collect()
    }
}

#[cfg(not(windows))]
fn present_usb_instance_ids() -> Vec<String> {
    Vec::new()
}

/// Live check across current HID interfaces and Windows PnP USB nodes.
pub fn check_safety_guard() -> SafetyGuardStatus {
    let hid_infos: Vec<DeviceInfo> = crate::drivers::hid_context::current()
        .map(|api| api.device_list().cloned().collect())
        .unwrap_or_default();
    let pnp_ids = present_usb_instance_ids();
    evaluate_safety_guard(&hid_infos, &pnp_ids)
}

/// Enforce that no receiver-update / DFU / UBOOT bootloader device is present
/// before issuing any persistent vendor write.
pub fn ensure_writes_allowed() -> Result<SafetyGuardStatus, String> {
    let status = check_safety_guard();
    if status.writes_blocked {
        return Err(format!(
            "Safety guard blocked write: {}",
            status.reasons.join("; ")
        ));
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_manba_receiver_update_from_pnp_id() {
        let status = evaluate_safety_guard(
            &[],
            &["USB\\VID_1A34&PID_F517\\6&D899B0&0&1".to_string()],
        );
        assert!(status.writes_blocked);
        assert!(status.receiver_update_mode);
        assert!(!status.dfu_mode);
        assert_eq!(status.detected_devices, vec!["1A34:F517"]);
    }

    #[test]
    fn detects_zhixu_dfu_and_jieli_uboot() {
        let status = evaluate_safety_guard(
            &[],
            &[
                "USB\\VID_8087&PID_1024\\1234".to_string(),
                "usb\\vid_4c4a&pid_2342\\abcd".to_string(),
            ],
        );
        assert!(status.writes_blocked);
        assert!(status.dfu_mode);
        assert!(status.jieli_uboot_mode);
        assert_eq!(status.detected_devices, vec!["8087:1024", "4C4A:2342"]);
    }

    #[test]
    fn allows_normal_xinput_dongle() {
        let status = evaluate_safety_guard(
            &[],
            &["USB\\VID_045E&PID_028E\\6&D899B0&0&1".to_string()],
        );
        assert!(!status.writes_blocked);
        assert!(status.detected_devices.is_empty());
    }
}
