pub mod bluetooth_win;
pub mod controllers_bt;
pub mod enthusiast_generic;
pub mod logitech;
pub mod major_brands;

use crate::models::BatteryDevice;
use hidapi::{DeviceInfo, HidApi};

pub trait BatteryDriver: Send + Sync {
    #[allow(dead_code)]
    fn id(&self) -> &'static str;
    fn probe(&self, api: &HidApi, infos: &[DeviceInfo]) -> Vec<BatteryDevice>;
}

pub fn all_drivers() -> Vec<Box<dyn BatteryDriver>> {
    vec![
        Box::new(logitech::LogitechBatteryDriver),
        Box::new(major_brands::MajorBrandsBatteryDriver),
        Box::new(controllers_bt::ControllersBtBatteryDriver),
        Box::new(enthusiast_generic::EnthusiastGenericBatteryDriver),
        Box::new(bluetooth_win::WindowsBluetoothBatteryDriver),
    ]
}

/// Scan all connected HID devices across every native Rust battery driver.
pub fn scan_all_battery_devices() -> Result<Vec<BatteryDevice>, String> {
    let api = super::hid_context::current()?;
    let infos: Vec<DeviceInfo> = api.device_list().cloned().collect();
    let mut results = Vec::new();
    let mut seen_keys = std::collections::HashSet::new();

    for driver in all_drivers() {
        for dev in driver.probe(&api, &infos) {
            if seen_keys.insert(dev.key.clone()) {
                results.push(dev);
            }
        }
    }

    Ok(results)
}
