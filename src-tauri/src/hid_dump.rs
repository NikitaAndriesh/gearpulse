//! Native HID diagnostic dump.
//!
//! When a device is not recognized, the report produced here lists every HID
//! interface HIDAPI can see together with the identifiers needed to add it to
//! `data/devices-db.json`. The report is meant to be pasted into a public
//! GitHub issue, so serial numbers are masked and OS device paths are omitted.

use hidapi::{BusType, DeviceInfo};

/// Enumerates the connected HID interfaces and renders a support report.
pub fn collect_hid_dump() -> Result<String, String> {
    let api = crate::drivers::hid_context::current()?;
    let interfaces: Vec<HidInterface> = api
        .device_list()
        .map(HidInterface::from_info)
        .collect();
    let generated_at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();
    Ok(render_dump(&interfaces, &generated_at))
}

/// The subset of a HID interface that matters for adding a device.
#[derive(Clone, Debug, PartialEq, Eq)]
struct HidInterface {
    vendor_id: u16,
    product_id: u16,
    usage_page: u16,
    usage: u16,
    interface_number: i32,
    manufacturer: Option<String>,
    product: Option<String>,
    serial_number: Option<String>,
    release_number: u16,
    bus: &'static str,
}

impl HidInterface {
    fn from_info(info: &DeviceInfo) -> Self {
        Self {
            vendor_id: info.vendor_id(),
            product_id: info.product_id(),
            usage_page: info.usage_page(),
            usage: info.usage(),
            interface_number: info.interface_number(),
            manufacturer: present(info.manufacturer_string()),
            product: present(info.product_string()),
            serial_number: info.serial_number().map(str::to_owned),
            release_number: info.release_number(),
            bus: bus_name(info.bus_type()),
        }
    }
}

/// HIDAPI reports an empty string for interfaces that expose no descriptor
/// string; treat those like a missing string in the report.
fn present(value: Option<&str>) -> Option<String> {
    value
        .filter(|text| !text.trim().is_empty())
        .map(str::to_owned)
}

fn bus_name(bus: BusType) -> &'static str {
    match bus {
        BusType::Usb => "USB",
        BusType::Bluetooth => "Bluetooth",
        BusType::I2c => "I2C",
        BusType::Spi => "SPI",
        BusType::Unknown => "Unknown",
    }
}

fn render_dump(interfaces: &[HidInterface], generated_at: &str) -> String {
    let mut sorted: Vec<&HidInterface> = interfaces.iter().collect();
    sorted.sort_by_key(|interface| {
        (
            interface.vendor_id,
            interface.product_id,
            interface.usage_page,
            interface.usage,
            interface.interface_number,
        )
    });

    let mut report = String::new();
    report.push_str("Mouse-Head Hub HID diagnostic dump\n");
    report.push_str(&format!("Generated: {generated_at}\n"));
    report.push_str(&format!("Platform: {}\n", std::env::consts::OS));
    report.push_str(&format!("HID interfaces: {}\n", sorted.len()));
    report.push('\n');
    report.push_str("Paste this report into a GitHub issue to add support for a device.\n");
    report.push_str("Serial numbers are masked; OS device paths are not included.\n");

    if sorted.is_empty() {
        report.push('\n');
        report.push_str(
            "No HID interfaces were found. Connect the device, and for a wireless device \
             plug in its receiver, then run the dump again.\n",
        );
        return report;
    }

    for (index, interface) in sorted.iter().enumerate() {
        report.push('\n');
        report.push_str(&format!(
            "[{:02}] {:04x}:{:04x}\n",
            index + 1,
            interface.vendor_id,
            interface.product_id
        ));
        push_field(
            &mut report,
            "product",
            interface.product.as_deref().unwrap_or("(no product string)"),
        );
        push_field(
            &mut report,
            "manufacturer",
            interface
                .manufacturer
                .as_deref()
                .unwrap_or("(no manufacturer string)"),
        );
        push_field(&mut report, "usage page", format!("0x{:04x}", interface.usage_page));
        push_field(&mut report, "usage", format!("0x{:04x}", interface.usage));
        push_field(
            &mut report,
            "interface",
            if interface.interface_number < 0 {
                format!("not reported ({})", interface.interface_number)
            } else {
                interface.interface_number.to_string()
            },
        );
        push_field(
            &mut report,
            "release",
            format!("0x{:04x}", interface.release_number),
        );
        push_field(&mut report, "bus", interface.bus);
        push_field(
            &mut report,
            "serial",
            mask_serial(interface.serial_number.as_deref()),
        );
    }
    report
}

fn push_field(report: &mut String, label: &str, value: impl std::fmt::Display) {
    report.push_str(&format!("  {label:<12}  {value}\n"));
}

/// Never echoes a serial number: a serial identifies one physical unit and the
/// report is public.
fn mask_serial(serial: Option<&str>) -> &'static str {
    match serial {
        Some(_) => "**** (masked)",
        None => "not reported",
    }
}

#[cfg(test)]
mod tests {
    use super::{bus_name, mask_serial, present, render_dump, HidInterface};
    use hidapi::BusType;

    fn interface(vendor_id: u16, product_id: u16) -> HidInterface {
        HidInterface {
            vendor_id,
            product_id,
            usage_page: 0xff00,
            usage: 0x0006,
            interface_number: 3,
            manufacturer: Some("Logitech".into()),
            product: Some("G PRO X 2 LIGHTSPEED".into()),
            serial_number: Some("SN-ABC123".into()),
            release_number: 0x0102,
            bus: "USB",
        }
    }

    #[test]
    fn renders_every_field_of_an_interface() {
        let report = render_dump(&[interface(0x046d, 0x0af7)], "2026-12-11T00:00:00Z");
        for expected in [
            "Mouse-Head Hub HID diagnostic dump",
            "Generated: 2026-12-11T00:00:00Z",
            "HID interfaces: 1",
            "[01] 046d:0af7",
            "product       G PRO X 2 LIGHTSPEED",
            "manufacturer  Logitech",
            "usage page    0xff00",
            "usage         0x0006",
            "interface     3",
            "release       0x0102",
            "bus           USB",
            "serial        **** (masked)",
        ] {
            assert!(
                report.contains(expected),
                "report is missing {expected:?}:\n{report}"
            );
        }
    }

    #[test]
    fn never_prints_a_serial_number() {
        assert_eq!(mask_serial(None), "not reported");
        assert_eq!(mask_serial(Some("")), "**** (masked)");
        assert_eq!(mask_serial(Some("SN-ABC123")), "**** (masked)");

        let report = render_dump(&[interface(0x046d, 0x0af7)], "2026-12-11T00:00:00Z");
        assert!(!report.contains("SN-ABC123"), "the serial leaked:\n{report}");
    }

    #[test]
    fn handles_missing_strings_and_unknown_values() {
        let mut info = interface(0x054c, 0x0ce6);
        info.product = None;
        info.manufacturer = None;
        info.serial_number = None;
        info.interface_number = -1;
        info.bus = bus_name(BusType::Unknown);
        info.usage_page = 0;
        info.usage = 0;

        let report = render_dump(&[info], "2026-12-11T00:00:00Z");
        assert!(report.contains("product       (no product string)"));
        assert!(report.contains("manufacturer  (no manufacturer string)"));
        assert!(report.contains("serial        not reported"));
        assert!(report.contains("interface     not reported (-1)"));
        assert!(report.contains("bus           Unknown"));
        assert!(report.contains("usage page    0x0000"));
    }

    #[test]
    fn treats_blank_descriptor_strings_as_missing() {
        assert_eq!(present(None), None);
        assert_eq!(present(Some("")), None);
        assert_eq!(present(Some("   ")), None);
        assert_eq!(present(Some("Receiver")), Some("Receiver".to_string()));
    }

    #[test]
    fn sorts_interfaces_for_stable_output() {
        let report = render_dump(
            &[interface(0x1532, 0x00c1), interface(0x046d, 0x0af7)],
            "2026-12-11T00:00:00Z",
        );
        let first = report.find("[01] 046d:0af7").expect("Logitech entry");
        let second = report.find("[02] 1532:00c1").expect("Razer entry");
        assert!(first < second, "interfaces must be sorted by VID/PID");
    }

    #[test]
    fn reports_an_empty_enumeration() {
        let report = render_dump(&[], "2026-12-11T00:00:00Z");
        assert!(report.contains("HID interfaces: 0"));
        assert!(report.contains("No HID interfaces were found"));
        assert!(!report.contains("[01]"));
    }

    #[test]
    fn names_every_bus_type() {
        assert_eq!(bus_name(BusType::Usb), "USB");
        assert_eq!(bus_name(BusType::Bluetooth), "Bluetooth");
        assert_eq!(bus_name(BusType::I2c), "I2C");
        assert_eq!(bus_name(BusType::Spi), "SPI");
        assert_eq!(bus_name(BusType::Unknown), "Unknown");
    }
}
