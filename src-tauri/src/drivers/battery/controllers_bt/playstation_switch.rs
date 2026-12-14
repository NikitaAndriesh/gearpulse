//! PlayStation DualShock 4 / DualSense and Nintendo Switch Pro controller batteries.

use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi};

use super::{
    build_device, clamp100, is_bluetooth, product_name, BatteryReading, NINTENDO_VENDOR_ID,
    SONY_VENDOR_ID, SWITCH_LEVELS, SWITCH_PRO_PRODUCT_ID,
};
use crate::drivers::open_info;
use crate::models::BatteryDevice;

/// Playstation driver: one collection, one report, at most 500 ms.
const PLAYSTATION_TIMEOUT_MS: i32 = 500;
const PLAYSTATION_READ_MS: i32 = 100;

/// Switch Pro driver: full input report `0x30` arrives at the pad's own rate.
const SWITCH_PRO_TIMEOUT_MS: i32 = 350;

// ---------------------------------------------------------------------------
// PlayStation DualShock 4 / DualSense (playstation.cpp)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PlayStationPacket {
    /// A usable report was decoded.
    Reading { percent: i32, charging: bool },
    /// The Wireless adapter is plugged in but no controller answers.
    PortWithoutController,
    /// Not a report that carries battery data.
    Ignore,
}

fn is_ds4(product_id: u16) -> bool {
    matches!(product_id, 0x05C4 | 0x09CC | 0x0BA0)
}

fn is_dualsense(product_id: u16) -> bool {
    matches!(product_id, 0x0CE6 | 0x0DF2)
}

pub(super) fn is_playstation(vendor_id: u16, product_id: u16) -> bool {
    vendor_id == SONY_VENDOR_ID && (is_ds4(product_id) || is_dualsense(product_id))
}

fn playstation_name(product_id: u16) -> &'static str {
    if is_ds4(product_id) {
        "DualShock 4"
    } else if product_id == 0x0DF2 {
        "DualSense Edge"
    } else {
        "DualSense"
    }
}

/// DualShock 4: USB report `01` byte 30, Bluetooth report `11` byte 32.
/// Bits 0-3 are the level, bit 4 says the cable is attached.
fn decode_ds4(report: &[u8], product_id: u16, bluetooth: bool) -> PlayStationPacket {
    let Some(&report_id) = report.first() else {
        return PlayStationPacket::Ignore;
    };
    let at = match report_id {
        0x01 => 30,
        0x11 => 32,
        _ => return PlayStationPacket::Ignore,
    };
    if report.len() <= at || (report_id == 0x01 && bluetooth) {
        return PlayStationPacket::Ignore;
    }

    let byte = report[at];
    if product_id == 0x0BA0 && byte == 0 {
        return PlayStationPacket::PortWithoutController;
    }

    let level = i32::from(byte & 0x0F);
    let cable = byte & 0x10 != 0;
    let mut percent = if cable {
        if level >= 11 {
            100
        } else {
            clamp100(level * 10)
        }
    } else {
        clamp100(level * 10 + 5)
    };
    let mut charging = cable && level < 11;

    // A real DS4 on USB is powered by that cable, so its cable bit is always
    // set. Pads that only emulate a DS4 over their own 2.4 GHz dongle leave the
    // whole byte at 0, which would read as a constant 5%.
    if !bluetooth && product_id != 0x0BA0 && !cable {
        percent = -1;
        charging = false;
    }

    PlayStationPacket::Reading { percent, charging }
}

/// DualSense: USB report `01` byte 53, Bluetooth report `31` byte 54.
/// Bits 0-3 are the level (0-10), bits 4-7 the charging state.
fn decode_dualsense(report: &[u8], bluetooth: bool) -> PlayStationPacket {
    let Some(&report_id) = report.first() else {
        return PlayStationPacket::Ignore;
    };
    let at = match report_id {
        0x01 => 53,
        0x31 => 54,
        _ => return PlayStationPacket::Ignore,
    };
    if report.len() <= at || (report_id == 0x01 && bluetooth) {
        return PlayStationPacket::Ignore;
    }

    let byte = report[at];
    let level = i32::from(byte & 0x0F);
    let state = byte >> 4;

    let mut percent = clamp100(level * 10 + 5);
    let mut charging = state == 0x1;
    if state == 0x2 {
        percent = 100;
        charging = true;
    }

    PlayStationPacket::Reading { percent, charging }
}

pub(super) fn probe_playstation(
    api: &HidApi,
    infos: &[DeviceInfo],
    devices: &mut Vec<BatteryDevice>,
    claimed: &mut std::collections::HashSet<(u16, u16)>,
) {
    for info in infos {
        let vendor_id = info.vendor_id();
        let product_id = info.product_id();
        if !is_playstation(vendor_id, product_id) {
            continue;
        }
        // Only the gamepad collection carries the battery byte.
        if info.usage_page() != 0x01 || info.usage() != 0x05 {
            continue;
        }
        let Ok(device) = open_info(api, info) else {
            continue;
        };

        let mut bluetooth = is_bluetooth(info);
        let deadline = Instant::now() + Duration::from_millis(PLAYSTATION_TIMEOUT_MS as u64);
        let mut reading: Option<BatteryReading> = None;
        let mut buffer = [0u8; 128];

        while reading.is_none() && Instant::now() < deadline {
            let size = match device.read_timeout(&mut buffer, PLAYSTATION_READ_MS) {
                Ok(0) => continue,
                Ok(size) => size,
                Err(_) => break,
            };
            let size = size.min(buffer.len());
            let report = &buffer[..size];
            if report.len() < 10 {
                continue;
            }

            // `inLen() > 64` marks the Bluetooth collection upstream; a full
            // Bluetooth report is the only way to see it when the bus type is
            // unknown, so use the report size as the second signal.
            let report_bluetooth = bluetooth || report.len() > 64;
            let outcome = if is_ds4(product_id) {
                decode_ds4(report, product_id, report_bluetooth)
            } else {
                decode_dualsense(report, report_bluetooth)
            };

            match outcome {
                PlayStationPacket::Ignore => {}
                PlayStationPacket::PortWithoutController => break,
                PlayStationPacket::Reading { percent, charging } => {
                    reading = Some(BatteryReading { percent, charging });
                    bluetooth = report_bluetooth;
                }
            }
        }

        // Over Bluetooth a pad that has not been switched to full reports by
        // Steam or a game is listed without a level; over USB a silent pad is
        // skipped.
        if reading.is_none() && !bluetooth {
            continue;
        }
        let reading = reading.unwrap_or(BatteryReading {
            percent: -1,
            charging: false,
        });

        let via = if bluetooth {
            "Bluetooth"
        } else if product_id == 0x0BA0 {
            "Wireless adapter"
        } else {
            "USB cable"
        };
        devices.push(build_device(
            format!("ps:{product_id:04X}:{}", path_hash(info)),
            playstation_name(product_id).to_string(),
            via,
            "controller",
            reading,
            "",
            0,
        ));
        claimed.insert((vendor_id, product_id));
    }
}

// ---------------------------------------------------------------------------
// Nintendo Switch Pro (switch_pro.cpp)
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct SwitchReading {
    level: usize,
    percent: i32,
    charging: bool,
}

/// Full input report `0x30`, byte 2: bits 7..5 are the level (0..4), bit 4
/// says charging.
fn decode_switch_pro(report: &[u8]) -> Option<SwitchReading> {
    if report.len() < 13 || report[0] != 0x30 {
        return None;
    }
    let level = usize::from((report[2] & 0xE0) >> 5);
    if level > 4 {
        return None;
    }
    Some(SwitchReading {
        level,
        percent: 25 * level as i32,
        charging: report[2] & 0x10 != 0 && level < 4,
    })
}

pub(super) fn probe_switch_pro(
    api: &HidApi,
    infos: &[DeviceInfo],
    devices: &mut Vec<BatteryDevice>,
    claimed: &mut std::collections::HashSet<(u16, u16)>,
) {
    for info in infos {
        let vendor_id = info.vendor_id();
        let product_id = info.product_id();
        if vendor_id != NINTENDO_VENDOR_ID || product_id != SWITCH_PRO_PRODUCT_ID {
            continue;
        }
        if info.usage_page() != 0x01 || !matches!(info.usage(), 0x04 | 0x05) {
            continue;
        }
        let Ok(device) = open_info(api, info) else {
            continue;
        };

        let deadline = Instant::now() + Duration::from_millis(SWITCH_PRO_TIMEOUT_MS as u64);
        let mut reading: Option<SwitchReading> = None;
        let mut buffer = [0u8; 128];

        while Instant::now() < deadline {
            let remaining = deadline.saturating_duration_since(Instant::now());
            let timeout = i32::try_from(remaining.as_millis())
                .unwrap_or(i32::MAX)
                .max(1);
            let size = match device.read_timeout(&mut buffer, timeout) {
                Ok(0) => continue,
                Ok(size) => size,
                Err(_) => break,
            };
            let size = size.min(buffer.len());
            if let Some(found) = decode_switch_pro(&buffer[..size]) {
                reading = Some(found);
                break;
            }
        }

        let Some(reading) = reading else {
            continue;
        };
        let name =
            product_name(info).unwrap_or_else(|| "Nintendo Switch Pro Controller".to_string());
        let level = SWITCH_LEVELS.get(reading.level).copied().unwrap_or("");
        devices.push(build_device(
            format!("switchpro:{}", path_hash(info)),
            name,
            "Switch mode",
            "controller",
            BatteryReading {
                percent: reading.percent,
                charging: reading.charging,
            },
            level,
            300,
        ));
        claimed.insert((vendor_id, product_id));
    }
}

/// FNV-1a over the UTF-16 device path, the identity BatteryHub uses for the
/// PlayStation and Switch Pro keys.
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

    fn packet(len: usize, report_id: u8, at: usize, value: u8) -> Vec<u8> {
        let mut report = vec![0u8; len];
        report[0] = report_id;
        report[at] = value;
        report
    }

    #[test]
    fn dualshock_4_usb_report_decodes_level_and_cable() {
        // Level 5 with the cable attached: 50%, charging.
        assert_eq!(
            decode_ds4(&packet(64, 0x01, 30, 0x15), 0x05C4, false),
            PlayStationPacket::Reading {
                percent: 50,
                charging: true
            }
        );
        // Level 11 on the cable: full, no longer charging.
        assert_eq!(
            decode_ds4(&packet(64, 0x01, 30, 0x1B), 0x05C4, false),
            PlayStationPacket::Reading {
                percent: 100,
                charging: false
            }
        );
        // A dongle that only emulates a DS4 leaves the byte at 0: unknown level.
        assert_eq!(
            decode_ds4(&packet(64, 0x01, 30, 0x05), 0x05C4, false),
            PlayStationPacket::Reading {
                percent: -1,
                charging: false
            }
        );
    }

    #[test]
    fn dualshock_4_bluetooth_report_uses_byte_32() {
        // Bluetooth report 0x11: level 8, discharging.
        assert_eq!(
            decode_ds4(&packet(78, 0x11, 32, 0x08), 0x09CC, true),
            PlayStationPacket::Reading {
                percent: 85,
                charging: false
            }
        );
        // Level 5 while the USB cable charges the Bluetooth pad.
        assert_eq!(
            decode_ds4(&packet(78, 0x11, 32, 0x15), 0x09CC, true),
            PlayStationPacket::Reading {
                percent: 50,
                charging: true
            }
        );
        // The reduced Bluetooth report (01) carries no battery byte.
        assert_eq!(
            decode_ds4(&packet(64, 0x01, 30, 0x15), 0x09CC, true),
            PlayStationPacket::Ignore
        );
    }

    #[test]
    fn dualshock_4_wireless_adapter_without_a_controller_is_skipped() {
        assert_eq!(
            decode_ds4(&packet(64, 0x01, 30, 0x00), 0x0BA0, false),
            PlayStationPacket::PortWithoutController
        );
    }

    #[test]
    fn dualsense_usb_report_decodes_level_and_charging_state() {
        // Level 2, state 1 (charging): 25%.
        assert_eq!(
            decode_dualsense(&packet(64, 0x01, 53, 0x12), false),
            PlayStationPacket::Reading {
                percent: 25,
                charging: true
            }
        );
        // State 2 is fully charged.
        assert_eq!(
            decode_dualsense(&packet(64, 0x01, 53, 0x22), false),
            PlayStationPacket::Reading {
                percent: 100,
                charging: true
            }
        );
        // Level 7, discharging: 75%.
        assert_eq!(
            decode_dualsense(&packet(64, 0x01, 53, 0x07), false),
            PlayStationPacket::Reading {
                percent: 75,
                charging: false
            }
        );
    }

    #[test]
    fn dualsense_bluetooth_report_uses_byte_54() {
        assert_eq!(
            decode_dualsense(&packet(78, 0x31, 54, 0x07), true),
            PlayStationPacket::Reading {
                percent: 75,
                charging: false
            }
        );
        // The reduced Bluetooth report (01) is ignored when the link is BT.
        assert_eq!(
            decode_dualsense(&packet(64, 0x01, 53, 0x12), true),
            PlayStationPacket::Ignore
        );
    }

    #[test]
    fn switch_pro_battery_nibble_decodes_level_and_charging() {
        // Level 3 with the charging bit set: 75%, charging.
        assert_eq!(
            decode_switch_pro(&packet(13, 0x30, 2, 0x70)),
            Some(SwitchReading {
                level: 3,
                percent: 75,
                charging: true
            })
        );
        // Level 4 without the charging bit: full.
        assert_eq!(
            decode_switch_pro(&packet(13, 0x30, 2, 0x80)),
            Some(SwitchReading {
                level: 4,
                percent: 100,
                charging: false
            })
        );
        // Bit 4 is ignored at a full level.
        assert_eq!(
            decode_switch_pro(&packet(13, 0x30, 2, 0x90)),
            Some(SwitchReading {
                level: 4,
                percent: 100,
                charging: false
            })
        );
        // Levels above 4 and short or non-full reports are not battery data.
        assert_eq!(decode_switch_pro(&packet(13, 0x30, 2, 0xE0)), None);
        assert_eq!(decode_switch_pro(&packet(12, 0x30, 2, 0x70)), None);
        assert_eq!(decode_switch_pro(&packet(13, 0x21, 2, 0x70)), None);
    }
}
