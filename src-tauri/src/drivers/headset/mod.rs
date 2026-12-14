pub mod corsair_hyperx;
pub mod logitech;
pub mod other_brands;
pub mod steelseries;

use crate::models::{BatteryDevice, HeadsetControls, HeadsetDevice, HeadsetSettingRequest};
use hidapi::{DeviceInfo, HidApi};

pub trait HeadsetDriver: Send + Sync {
    #[allow(dead_code)]
    fn id(&self) -> &'static str;
    fn matches(&self, info: &DeviceInfo) -> bool;
    fn read_device(&self, api: &HidApi, info: &DeviceInfo) -> Option<HeadsetDevice>;
    /// Combined polls may reuse a reading from this pass, never the saved snapshot.
    fn read_with_batteries(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        _batteries: &[BatteryDevice],
    ) -> Option<HeadsetDevice> {
        self.read_device(api, info)
    }
    fn apply_setting(
        &self,
        api: &HidApi,
        info: &DeviceInfo,
        req: &HeadsetSettingRequest,
    ) -> Result<(), String>;
    fn read_controls(&self, _api: &HidApi, _info: &DeviceInfo) -> Option<HeadsetControls> {
        None
    }
}

pub fn all_drivers() -> Vec<Box<dyn HeadsetDriver>> {
    vec![
        Box::new(logitech::LogitechHeadsetDriver),
        Box::new(steelseries::SteelSeriesHeadsetDriver),
        Box::new(corsair_hyperx::CorsairHyperxHeadsetDriver),
        Box::new(other_brands::OtherBrandsHeadsetDriver),
    ]
}

/// Scan all connected HID devices across every native Rust headset driver.
pub fn scan_all_headsets() -> Result<Vec<HeadsetDevice>, String> {
    let api = super::hid_context::current()?;
    let infos: Vec<DeviceInfo> = api.device_list().cloned().collect();
    let mut results = Vec::new();
    let mut seen_ids = std::collections::HashSet::new();

    for driver in all_drivers() {
        for info in &infos {
            if !driver.matches(info) {
                continue;
            }
            if let Some(dev) = driver.read_device(&api, info) {
                if seen_ids.insert(dev.id.clone()) {
                    results.push(dev);
                }
            }
        }
    }

    Ok(results)
}

/// Apply a headset setting natively via the matching Rust HID driver.
pub fn apply_headset_setting(
    req: &HeadsetSettingRequest,
) -> Result<Option<HeadsetControls>, String> {
    let api = super::hid_context::for_command()?;
    let infos: Vec<DeviceInfo> = api.device_list().cloned().collect();

    for driver in all_drivers() {
        for info in &infos {
            if !driver.matches(info) {
                continue;
            }
            if let Some(target_id) = &req.device_id {
                let candidate = format!("0x{:04x}:0x{:04x}", info.vendor_id(), info.product_id());
                if !target_id.eq_ignore_ascii_case(&candidate) {
                    continue;
                }
            }
            driver.apply_setting(&api, info, req)?;
            return Ok(driver.read_controls(&api, info));
        }
    }

    Err("No matching supported headset found".to_string())
}

#[cfg(test)]
mod live_tests {
    use super::*;

    /// Reads a connected G PRO X 2, then toggles sidetone and restores it, checking read-back.
    #[test]
    #[ignore = "requires a powered-on Logitech G PRO X 2"]
    fn live_pro_x2_read_back() {
        let id = Some("0x046d:0x0af7".to_string());
        let devices = scan_all_headsets().expect("scan");
        println!("scan: {devices:#?}");
        let probe = |req: HeadsetSettingRequest| apply_headset_setting(&req).expect("apply");
        let before = probe(HeadsetSettingRequest { device_id: id.clone(), ..Default::default() });
        println!("before: {before:#?}");
        let original = before.as_ref().and_then(|c| c.sidetone).expect("sidetone not readable");
        let test_value = if original == 0 { 10 } else { 0 };
        let changed = probe(HeadsetSettingRequest { device_id: id.clone(), sidetone: Some(test_value), ..Default::default() });
        let restored = probe(HeadsetSettingRequest { device_id: id, sidetone: Some(original), ..Default::default() });
        println!("sidetone original={original} changed={:?} restored={:?}",
            changed.as_ref().and_then(|c| c.sidetone), restored.as_ref().and_then(|c| c.sidetone));
        // The PRO X 2 stores 0..=100 while the app uses 0..=128, so one app step can round away.
        assert!(changed.and_then(|c| c.sidetone).is_some_and(|v| v.abs_diff(test_value) <= 1));
        assert_eq!(restored.and_then(|c| c.sidetone), Some(original));
    }
}
