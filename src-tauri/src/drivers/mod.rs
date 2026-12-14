pub mod battery;
pub mod gamepad;
pub mod gamepad_vendors;
pub mod gamepad_remap;
pub mod headset;
pub mod hidpp_io;
pub(crate) mod hid_context;
pub mod mouse_hidpp;

use hidapi::{DeviceInfo, HidApi, HidDevice};

/// Open a specific HID interface by its OS path.
pub fn open_info(api: &HidApi, info: &DeviceInfo) -> Result<HidDevice, String> {
    api.open_path(info.path())
        .map_err(|e| format!("HID open failed for {:04x}:{:04x}: {}", info.vendor_id(), info.product_id(), e))
}

/// Write a HID output report and read a single response packet with timeout.
pub fn hid_exchange(
    dev: &HidDevice,
    tx: &[u8],
    rx_len: usize,
    timeout_ms: i32,
) -> Result<Vec<u8>, String> {
    dev.write(tx)
        .map_err(|e| format!("HID write failed: {e}"))?;
    let mut buf = vec![0u8; rx_len];
    let n = dev
        .read_timeout(&mut buf, timeout_ms)
        .map_err(|e| format!("HID read failed: {e}"))?;
    if n == 0 {
        return Err("HID read timeout".to_string());
    }
    buf.truncate(n);
    Ok(buf)
}

/// Scan both battery devices and headsets in a single `HidApi` enumeration pass
/// so Windows HID enumeration only runs once per poll cycle.
pub fn scan_all_combined() -> Result<crate::models::HubSnapshot, String> {
    let api = hid_context::current()?;
    let infos: Vec<DeviceInfo> = api.device_list().cloned().collect();

    let mut batteries = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();
    for driver in battery::all_drivers() {
        for dev in driver.probe(&api, &infos) {
            if seen_keys.insert(dev.key.clone()) {
                batteries.push(dev);
            }
        }
    }

    let mut headsets = Vec::new();
    let mut headset_controls = std::collections::BTreeMap::new();
    let mut seen_ids = std::collections::HashSet::new();
    for driver in headset::all_drivers() {
        for info in &infos {
            if !driver.matches(info) {
                continue;
            }
            if let Some(dev) = driver.read_with_batteries(&api, info, &batteries) {
                if seen_ids.insert(dev.id.clone()) {
                    if let Some(controls) = driver.read_controls(&api, info) {
                        headset_controls.insert(dev.id.clone(), controls);
                    }
                    headsets.push(dev);
                }
            }
        }
    }

    Ok(crate::models::HubSnapshot {
        battery_devices: batteries,
        headsets,
        headset_controls,
        battery_hub_available: true,
        headsetcontrol_available: true,
        ..Default::default()
    })
}

/// Drain any stale queued input reports before issuing a query.
pub fn hid_drain(dev: &HidDevice, max_packets: usize) {
    let mut buf = [0u8; 64];
    for _ in 0..max_packets {
        match dev.read_timeout(&mut buf, 2) {
            Ok(n) if n > 0 => continue,
            _ => break,
        }
    }
}

#[cfg(test)]
mod live_tests {
    use super::*;

    #[test]
    #[ignore]
    fn live_hardware_probe() {
        for &(label, vid, pid) in &[
            ("Logitech Bolt C548", 0x046du16, 0xc548u16),
            ("Logitech G PRO X 2 0AF7", 0x046d, 0x0af7),
            ("Logitech C232", 0x046d, 0xc232),
            ("MSI 0DB0:0076", 0x0db0, 0x0076),
            ("Semico 1A2C:4FE8", 0x1a2c, 0x4fe8),
        ] {
            let t0 = std::time::Instant::now();
            println!("Testing {label}...");
            let mut api = hidapi::HidApi::new_without_enumerate().expect("hidapi");
            let res = api.add_devices(vid, pid);
            let n = api.device_list().count();
            println!("  -> {label}: {res:?}, {n} ifaces in {:?}", t0.elapsed());
        }
    }
}
