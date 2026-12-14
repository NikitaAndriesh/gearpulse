//! Shared protocol families (Compx, Nordic, Raigor, Sinowealth), LAMZU, Pulsar and Rapoo.

use std::collections::HashSet;
use std::thread::sleep;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    add, dev, drain, has, hex4, open, percent, pids, product, read_feature, read_input, read_until,
    write_feature, write_out,
};
use crate::models::BatteryDevice;

// ---------------------------------------------------------------------------------------------
// Shared protocol families: Compx CX52850 (17-byte report 08), Nordic 52840 (FFA0 report 05),
// Raigor (FFB5 status page) and Sinowealth (feature report 05).
// ---------------------------------------------------------------------------------------------

fn compx_checksum(frame: &[u8]) -> u8 {
    let mut sum = 0u8;
    for byte in frame.iter().take(16) {
        sum = sum.wrapping_add(*byte);
    }
    0x55u8.wrapping_sub(sum)
}

fn compx_parse(reply: &[u8], command: u8) -> Option<Vec<u8>> {
    if reply.len() < 17
        || reply[0] != 0x08
        || reply[1] != command
        || compx_checksum(reply) != reply[16]
    {
        return None;
    }
    Some(reply.to_vec())
}

pub(super) fn compx_query(dev: &HidDevice, command: u8) -> Option<Vec<u8>> {
    let mut request = [0u8; 17];
    request[0] = 0x08;
    request[1] = command;
    request[16] = compx_checksum(&request);
    drain(dev);
    if !write_out(dev, &request) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(500);
    read_until(dev, 17, deadline, |packet| {
        compx_parse(packet, command).is_some()
    })
}

fn nordic_parse(reply: &[u8], cable: bool) -> Option<(i32, bool, bool, bool)> {
    if reply.len() < 13 || reply[0] != 0x05 || reply[1] != 0x15 || reply[9] > 100 {
        return None;
    }
    let full = reply[11] != 0;
    let connected = cable || reply[12] != 0;
    let level = if !connected {
        -1
    } else if full {
        100
    } else {
        reply[9] as i32
    };
    Some((level, connected && reply[10] != 0 && !full, connected, full))
}

/// Ninjutso Sora V2 speaks the Nordic status query but reads byte 9 = 0 as "full" and has no
/// separate fully-charged byte.
fn nordic_parse_ninjutso(reply: &[u8], cable: bool) -> Option<(i32, bool, bool)> {
    if reply.len() < 13 || reply[0] != 0x05 || reply[1] != 0x15 || reply[9] > 100 {
        return None;
    }
    let connected = cable || reply[12] != 0;
    let level = if !connected {
        -1
    } else if reply[9] == 0 {
        100
    } else {
        reply[9] as i32
    };
    Some((level, connected && reply[10] != 0, connected))
}

pub(super) fn nordic_read(dev: &HidDevice, cable: bool, sora: bool) -> Option<(i32, bool, bool)> {
    let mut answered = None;
    for attempt in 0..4 {
        if attempt > 0 {
            sleep(Duration::from_millis(90));
        }
        let mut request = vec![0u8; 32];
        request[0] = 0x05;
        request[1] = 0x15;
        request[4] = 0x01;
        if !write_feature(dev, &request) {
            break;
        }
        sleep(Duration::from_millis(15));
        let Some(reply) = read_feature(dev, 0x05, 32) else {
            continue;
        };
        let parsed = if sora {
            nordic_parse_ninjutso(&reply, cable)
        } else {
            nordic_parse(&reply, cable)
                .map(|(level, charging, connected, _full)| (level, charging, connected))
        };
        if let Some(status) = parsed {
            if status.2 {
                return Some(status);
            }
            answered = Some(status);
        }
    }
    answered
}

pub(super) fn raigor_read(dev: &HidDevice) -> Option<i32> {
    drain(dev);
    if !write_out(dev, &[0xB5, 0x05, 0, 0, 0, 0, 0, 0]) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(1200);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let packet = read_input(dev, 8, (left.as_millis().min(200) as i32).max(1))?;
        if packet.len() != 8 || packet[0] != 0xB5 {
            continue;
        }
        if packet[1] == 0x05 && packet[2] == 0x94 && packet[3] == 0x04 && packet[6] <= 100 {
            return Some(packet[6] as i32);
        }
        if packet[1] == 0x67 && packet[7] <= 100 {
            return Some(packet[7] as i32);
        }
    }
}

fn sinowealth_query(dev: &HidDevice, command: u8) -> Option<Vec<u8>> {
    if !write_feature(dev, &[0x05, command, 0, 0, 0, 0, 0, 0]) {
        return None;
    }
    sleep(Duration::from_millis(100));
    let reply = read_feature(dev, 0x05, 8)?;
    if reply.len() == 8 && reply[0] == 0x05 && reply[1] == command {
        Some(reply)
    } else {
        None
    }
}

pub(super) fn sinowealth_read(dev: &HidDevice) -> Option<i32> {
    let link = sinowealth_query(dev, 0x80)?;
    if link[2] != 1 {
        return None;
    }
    let battery = sinowealth_query(dev, 0x90)?;
    if battery[2] != 0x11 || battery[3] > 100 {
        return None;
    }
    Some(battery[3] as i32)
}

// ---------------------------------------------------------------------------------------------
// LAMZU (373E / 37B0): DriverCore "XVI" feature report 0, SET 00 00 02 02 00 83, GET A1 .. 02 .. 83.
// ---------------------------------------------------------------------------------------------

const LAMZU_MODELS: &[(u16, &[u16], &str)] = &[
    (0x373E, &[0x001C, 0x001D, 0x001E], "LAMZU Maya X"),
    (0x373E, &[0x0016], "LAMZU Maya X V2"),
    (0x37B0, &[0x001F], "LAMZU Maya X V2"),
    (0x37B0, &[0x0005, 0x000B, 0x000C], "LAMZU Tachi"),
    (0x37B0, &[0x001C, 0x001E], "LAMZU Tachi Lite"),
    (0x37B0, &[0x0009, 0x000F, 0x0010], "LAMZU Inca"),
    (0x37B0, &[0x0011, 0x0013, 0x0015], "LAMZU Maya"),
    (0x37B0, &[0x0007, 0x000D, 0x000E], "LAMZU Paro"),
    (0x37B0, &[0x0017, 0x0019, 0x001B], "LAMZU Thorn"),
    (0x37B0, &[0x0021, 0x0003, 0x0023], "LAMZU Thorn V2"),
    (0x37B0, &[0x0030, 0x0032, 0x0040], "LAMZU Thorn V2"),
    (0x37B0, &[0x0025, 0x0027], "LAMZU Atlantis OG Champion"),
    (0x37B0, &[0x0028, 0x002B, 0x002A], "LAMZU Atlantis Mini"),
    (0x37B0, &[0x003E, 0x003F], "LAMZU Atlantis Mini"),
    (0x37B0, &[0x002C, 0x0052], "LAMZU Maya M"),
    (0x37B0, &[0x003A, 0x003B, 0x0044], "LAMZU Maya X"),
    (0x37B0, &[0x003C, 0x0050], "LAMZU Maya"),
    (0x37B0, &[0x0042, 0x0056], "LAMZU Orcus"),
    (0x37B0, &[0x0046, 0x0054], "LAMZU Mini"),
];

fn lamzu_name(vid: u16, pid: u16) -> Option<&'static str> {
    LAMZU_MODELS
        .iter()
        .find(|(model_vid, model_pids, _)| *model_vid == vid && model_pids.contains(&pid))
        .map(|(_, _, name)| *name)
}

fn lamzu_cable(vid: u16, pid: u16) -> bool {
    if vid == 0x373E {
        return pid == 0x001C;
    }
    matches!(
        pid,
        0x0005
            | 0x0007
            | 0x0009
            | 0x0011
            | 0x0017
            | 0x001C
            | 0x001F
            | 0x0021
            | 0x0025
            | 0x0028
            | 0x002C
            | 0x0030
            | 0x0034
            | 0x0038
            | 0x003A
            | 0x003C
            | 0x003E
            | 0x0040
            | 0x0042
            | 0x0044
            | 0x0046
            | 0x0050
            | 0x0052
            | 0x0056
    )
}

fn driver_core_read(dev: &HidDevice) -> Option<(i32, bool)> {
    let mut request = vec![0u8; 65];
    request[3] = 0x02;
    request[4] = 0x02;
    request[6] = 0x83;
    if !write_feature(dev, &request) {
        return None;
    }
    sleep(Duration::from_millis(100));
    let reply = read_feature(dev, 0x00, 65)?;
    if reply.len() < 10 {
        return None;
    }
    let (charging, level) = if reply[1] == 0xA1 && reply[4] == 0x02 && reply[6] == 0x83 {
        (reply[7], reply[8])
    } else if reply[0] == 0xA1 && reply[3] == 0x02 && reply[5] == 0x83 {
        (reply[6], reply[7])
    } else {
        return None;
    };
    if level > 100 {
        return None;
    }
    Some((level as i32, charging == 1))
}

pub(super) fn poll_lamzu(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    for vid in [0x373Eu16, 0x37B0] {
        for pid in pids(infos, vid) {
            if claimed.contains(&(vid, pid)) {
                continue;
            }
            for info in infos
                .iter()
                .filter(|info| info.vendor_id() == vid && info.product_id() == pid)
            {
                let Some(hid) = open(api, info) else { continue };
                let Some((level, charging)) = driver_core_read(&hid) else {
                    continue;
                };
                let cable = lamzu_cable(vid, pid);
                let mut device = dev(
                    format!("lamzu:{}:{}", hex4(vid), hex4(pid)),
                    lamzu_name(vid, pid).unwrap_or("LAMZU wireless mouse"),
                    if cable {
                        "USB cable"
                    } else {
                        "2.4 GHz receiver"
                    },
                    "mouse",
                );
                device.connected = level > 0 || cable;
                if level > 0 {
                    device.percent = level;
                }
                device.charging = charging;
                claimed.insert((vid, pid));
                add(out, device);
                break;
            }
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Pulsar (3710): Sonix feature report 0 battery read 08 81 01, the 1K dongle exchange and the
// PRO dongle / ZYWOO B4 status report.
// ---------------------------------------------------------------------------------------------

enum Sonix {
    Battery(Vec<u8>),
    Offline,
    None,
}

fn sonix_query(dev: &HidDevice, category: u8, register: u8, sub: u8) -> Sonix {
    let mut offline = false;
    for _ in 0..3 {
        let mut request = vec![0u8; 65];
        request[2] = category;
        request[3] = register;
        request[4] = sub;
        let sum: u32 = request[..62].iter().map(|byte| *byte as u32).sum();
        request[63] = sum as u8;
        request[64] = (sum >> 8) as u8;
        if !write_feature(dev, &request) {
            return Sonix::None;
        }
        for _ in 0..6 {
            sleep(Duration::from_millis(50));
            let Some(reply) = read_feature(dev, 0x00, 65) else {
                return Sonix::None;
            };
            if reply.len() < 65 {
                return Sonix::None;
            }
            if reply[2] != category || reply[3] != register || reply[4] != sub {
                continue;
            }
            if reply[1] == 0x01 {
                return Sonix::Battery(reply[1..].to_vec());
            }
            offline = reply[1] == 0x05;
        }
    }
    if offline {
        Sonix::Offline
    } else {
        Sonix::None
    }
}

fn pulsar_sonix_battery(dev: &HidDevice) -> Sonix {
    match sonix_query(dev, 0x08, 0x81, 0x01) {
        Sonix::Battery(packet) => {
            if packet.get(6).is_some_and(|level| *level <= 100) {
                Sonix::Battery(packet)
            } else {
                Sonix::None
            }
        }
        other => other,
    }
}

fn pulsar_paired_name(vid: u16, pid: u16) -> Option<&'static str> {
    if vid != 0x3710 {
        return None;
    }
    match pid {
        0x3401 => Some("Pulsar Xlite v4"),
        0x3409 => Some("Pulsar X3"),
        _ => None,
    }
}

const PULSAR_PRODUCTS: &[(u16, bool, Option<&str>)] = &[
    (0x3402, true, Some("Pulsar X2 V3")),
    (0x3406, true, Some("Pulsar X2 V3 eS")),
    (0x5402, false, None),
    (0x5403, false, None),
    (0x5404, false, Some("Pulsar Feinmann FO1")),
    (0x7401, true, None),
    (0x5405, false, None),
];

fn pulsar_b4_battery(dev: &HidDevice) -> Option<(i32, bool)> {
    let mut request = vec![0u8; 65];
    request[1] = 0xB4;
    drain(dev);
    if !write_out(dev, &request) {
        return None;
    }
    let deadline = Instant::now() + Duration::from_millis(1000);
    for _ in 0..5 {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let Some(reply) = read_input(dev, 64, (left.as_millis().min(100) as i32).max(1)) else {
            break;
        };
        if reply.len() >= 7
            && reply[0] == 0xB4
            && reply[1] <= 100
            && reply[5] == 0x40
            && reply[6] <= 1
        {
            return Some((reply[1] as i32, reply[6] != 0));
        }
    }
    None
}

const ONE_K_DEADLINE_MS: u64 = 1000;
const ONE_K_POLL_MS: u64 = 10;

struct OneKDongle<'a> {
    dev: &'a HidDevice,
    deadline: Instant,
    previous: Vec<u8>,
    idle: bool,
}

enum PulsarLink {
    Ok(Vec<u8>),
    NoLink,
    NoReply,
    IoError,
}

fn echoes(left: &[u8], right: &[u8]) -> bool {
    left.len() >= 5
        && right.len() >= 5
        && left[2] == right[2]
        && left[3] == right[3]
        && left[4] == right[4]
}

impl OneKDongle<'_> {
    fn read(&mut self, category: u8, register: u8, sub: u8) -> PulsarLink {
        let mut request = vec![0u8; 65];
        request[2] = category;
        request[3] = register;
        request[4] = sub;
        let sum: u32 = request[..62].iter().map(|byte| *byte as u32).sum();
        request[63] = sum as u8;
        request[64] = (sum >> 8) as u8;
        let previous = std::mem::replace(&mut self.previous, request.clone());
        if !self.idle {
            loop {
                let Some(packet) = read_feature(self.dev, 0x00, 65) else {
                    return PulsarLink::IoError;
                };
                if packet.get(1) != Some(&0x02) {
                    break;
                }
                if Instant::now() >= self.deadline {
                    return PulsarLink::NoReply;
                }
                sleep(Duration::from_millis(ONE_K_POLL_MS));
            }
        }
        self.idle = false;
        if !write_feature(self.dev, &request) {
            return PulsarLink::IoError;
        }
        let mut sends = 1;
        let mut stale = 0;
        let mut shown = false;
        loop {
            let Some(reply) = read_feature(self.dev, 0x00, 65) else {
                return PulsarLink::IoError;
            };
            if echoes(&reply, &request) {
                stale = 0;
                if reply.get(1) == Some(&0x01) {
                    self.idle = true;
                    return PulsarLink::Ok(reply[1..].to_vec());
                }
                if reply.get(1) == Some(&0x05) {
                    self.idle = true;
                    return PulsarLink::NoLink;
                }
                shown = true;
            } else if reply.get(1) == Some(&0x01) && (shown || echoes(&reply, &previous)) {
                stale += 1;
                if stale >= 5
                    && sends <= 2
                    && Instant::now() + Duration::from_millis(350) < self.deadline
                {
                    if !write_feature(self.dev, &request) {
                        return PulsarLink::IoError;
                    }
                    sends += 1;
                    stale = 0;
                }
            } else {
                stale = 0;
            }
            if Instant::now() >= self.deadline {
                return PulsarLink::NoReply;
            }
            sleep(Duration::from_millis(ONE_K_POLL_MS));
        }
    }
}

pub(super) fn poll_pulsar(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x3710;
    if infos
        .iter()
        .any(|info| info.vendor_id() == VID && info.product_id() == 0x5402)
    {
        claimed.insert((VID, 0x5402));
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == 0x5402 && has(info, 0xFFFF, 0x0001)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let mut dongle = OneKDongle {
                dev: &hid,
                deadline: Instant::now() + Duration::from_millis(ONE_K_DEADLINE_MS),
                previous: Vec::new(),
                idle: false,
            };
            let link = dongle.read(0x08, 0x81, 0x01);
            if matches!(link, PulsarLink::IoError) {
                continue;
            }
            let mut device = dev(
                "pulsar:5402".to_string(),
                "Pulsar wireless mouse",
                "2.4 GHz receiver",
                "mouse",
            );
            device.grace_sec = 1800;
            match &link {
                PulsarLink::Ok(packet)
                    if (1..=100).contains(&packet.get(6).copied().unwrap_or(0)) =>
                {
                    device.percent = packet[6] as i32;
                    if let PulsarLink::Ok(status) = dongle.read(0x08, 0x83, 0x01) {
                        device.charging = status.get(6) == Some(&1);
                    }
                }
                PulsarLink::Ok(_) => device.connected = false,
                _ => device.asleep = true,
            }
            if !matches!(link, PulsarLink::NoReply) {
                if let PulsarLink::Ok(packet) = dongle.read(0x01, 0x84, 0x04) {
                    let vid = packet.get(6).copied().unwrap_or(0) as u16
                        | (packet.get(7).copied().unwrap_or(0) as u16) << 8;
                    let pid = packet.get(8).copied().unwrap_or(0) as u16
                        | (packet.get(9).copied().unwrap_or(0) as u16) << 8;
                    if let Some(name) = pulsar_paired_name(vid, pid) {
                        device.name = name.to_string();
                    }
                }
            }
            add(out, device);
            break;
        }
    }
    for (pid, cable, name) in PULSAR_PRODUCTS {
        let (pid, cable, name) = (*pid, *cable, *name);
        if pid == 0x5402 || claimed.contains(&(VID, pid)) {
            continue;
        }
        if pid == 0x5405 || pid == 0x7401 {
            for info in infos.iter().filter(|info| {
                info.vendor_id() == VID && info.product_id() == pid && has(info, 0x0001, 0x0000)
            }) {
                let Some(hid) = open(api, info) else { continue };
                let Some((level, charging)) = pulsar_b4_battery(&hid) else {
                    continue;
                };
                let wired = pid == 0x7401;
                let product_name = product(info);
                let mut device = dev(
                    format!("pulsar:{}", hex4(pid)),
                    if product_name.is_empty() {
                        "Pulsar wireless mouse"
                    } else {
                        &product_name
                    },
                    if wired {
                        "USB cable"
                    } else {
                        "2.4 GHz receiver"
                    },
                    "mouse",
                );
                device.percent = level;
                device.charging = charging;
                device.grace_sec = 1800;
                claimed.insert((VID, pid));
                add(out, device);
                break;
            }
            continue;
        }
        for info in infos
            .iter()
            .filter(|info| info.vendor_id() == VID && info.product_id() == pid)
        {
            let Some(hid) = open(api, info) else { continue };
            let reply = pulsar_sonix_battery(&hid);
            if matches!(reply, Sonix::None) {
                continue;
            }
            let mut device = dev(
                format!("pulsar:{}", hex4(pid)),
                name.unwrap_or("Pulsar wireless mouse"),
                if cable {
                    "USB cable"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            if cable {
                device.charging = true;
            } else {
                let product_name = product(info);
                let generic = product_name.is_empty()
                    || product_name.contains("Dongle")
                    || product_name.contains("Receiver");
                if name.is_none() && !generic {
                    device.name = product_name;
                }
            }
            if let Sonix::Battery(packet) = &reply {
                let level = packet.get(6).copied().unwrap_or(0) as i32;
                if level > 0 || cable {
                    device.percent = level;
                }
            }
            if !cable {
                device.connected = matches!(&reply, Sonix::Battery(packet) if packet.get(6).is_some_and(|level| *level > 0));
            }
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Rapoo (24AE): passive status reports (Nordic 54L report 07 and the legacy BB B0 frame) plus the
// VT3SE 06 56 query.
// ---------------------------------------------------------------------------------------------

const RAPOO_MODELS: &[(u16, u16, &str)] = &[
    (0x4610, 0x1410, "Rapoo VT0"),
    (0x4620, 0x1420, "Rapoo VT0 Max"),
    (0x4615, 0x1415, "Rapoo VT1"),
    (0x4644, 0x1444, "Rapoo VT1 Max"),
    (0x4622, 0x1422, "Rapoo VT2"),
    (0x4623, 0x1423, "Rapoo VT2 Max"),
    (0x4612, 0x1412, "Rapoo VT3"),
    (0x4617, 0x1417, "Rapoo VT3 Max (Gen 2)"),
    (0x4B06, 0x1B06, "Rapoo VT3 Max V2"),
    (0x4611, 0x1411, "Rapoo VT3S"),
    (0x4621, 0x1421, "Rapoo VT3S Max"),
    (0x4613, 0x1413, "Rapoo VT7"),
    (0x4616, 0x1416, "Rapoo VT7 Max"),
    (0x4614, 0x1414, "Rapoo VT9 (Gen 2)"),
    (0x4618, 0x1418, "Rapoo VT9 Max"),
    (0x4415, 0x1215, "Rapoo VT3 Pro"),
    (0x4433, 0x1233, "Rapoo VT1 Pro Max"),
    (0x185A, 0x185A, "Rapoo VT9 PRO"),
    (0x1200, 0x1200, "Rapoo VT9 Air"),
];

struct RapooBattery {
    percent: i32,
    charging: bool,
    connection: u8,
    mouse_pid: u16,
}

fn rapoo_decode(data: &[u8], legacy: bool) -> Option<RapooBattery> {
    let (connection, state, level, mouse_pid) = if !legacy && data.first() == Some(&0x07) {
        if data.len() < 9 {
            return None;
        }
        let mode = data[1] & 0x0F;
        if mode > 2 {
            return None;
        }
        let mouse_pid = if data.len() >= 15 {
            data[13] as u16 | (data[14] as u16) << 8
        } else {
            0
        };
        (mode, data[7], data[8], mouse_pid)
    } else if legacy && data.len() >= 7 && data[0] == 0xBB && data[1] == 0xB0 {
        (0, data[5], data[6], 0)
    } else {
        return None;
    };
    if state != 1 && state != 2 {
        return None;
    }
    if level > 100 && !(legacy && state == 2 && level == 0x7F) {
        return None;
    }
    Some(RapooBattery {
        percent: percent(level as i32),
        charging: state == 2,
        connection,
        mouse_pid,
    })
}

fn rapoo_read(dev: &HidDevice, legacy: bool) -> Option<RapooBattery> {
    for _ in 0..64 {
        let Some(packet) = read_input(dev, 64, 30) else {
            break;
        };
        if let Some(battery) = rapoo_decode(&packet, legacy) {
            return Some(battery);
        }
    }
    let deadline = Instant::now() + Duration::from_millis(4000);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return None;
        }
        let packet = read_input(dev, 64, (left.as_millis().min(500) as i32).max(1))?;
        if let Some(battery) = rapoo_decode(&packet, legacy) {
            return Some(battery);
        }
    }
}

fn rapoo_model(pid: u16) -> Option<&'static (u16, u16, &'static str)> {
    RAPOO_MODELS
        .iter()
        .find(|(cable, receiver, _)| pid == *cable || pid == *receiver)
}

fn rapoo_legacy(pid: u16) -> bool {
    matches!(
        pid,
        0x1215 | 0x4415 | 0x1233 | 0x4433 | 0x1244 | 0x185A | 0x1200
    )
}

pub(super) fn poll_rapoo(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x24AE;
    for pid in pids(infos, VID) {
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        let legacy = rapoo_legacy(pid);
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && has(info, 0xFF00, 0x0002)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(battery) = rapoo_read(&hid, legacy) else {
                continue;
            };
            let lookup = if battery.mouse_pid != 0 {
                battery.mouse_pid
            } else {
                pid
            };
            let model = rapoo_model(lookup);
            let identity = model
                .map(|(cable, receiver, _)| if *cable != 0 { *cable } else { *receiver })
                .unwrap_or(lookup);
            let mut name = model
                .map(|(_, _, name)| name.to_string())
                .unwrap_or_else(|| product(info));
            if pid == 0x1244 {
                name = "Rapoo VT3 Pro Max".to_string();
            }
            if name.is_empty() || name == "Rapoo Gaming Device" {
                name = "Rapoo wireless mouse".to_string();
            }
            let cable = battery.connection == 2
                || (battery.connection == 0 && model.is_some_and(|(cable, _, _)| *cable == pid));
            let mut device = dev(
                format!("rapoo:{}", hex4(identity)),
                &name,
                if cable {
                    "USB cable"
                } else if battery.connection == 1 {
                    "Bluetooth"
                } else {
                    "2.4 GHz receiver"
                },
                "mouse",
            );
            device.percent = battery.percent;
            device.charging = battery.charging;
            device.grace_sec = 1800;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
    const VT3SE: u16 = 0x189F;
    if !claimed.contains(&(VID, VT3SE)) {
        let trigger = infos.iter().find(|info| {
            info.vendor_id() == VID && info.product_id() == VT3SE && has(info, 0xFF02, 0x0001)
        });
        let input = infos.iter().find(|info| {
            info.vendor_id() == VID && info.product_id() == VT3SE && has(info, 0xFF01, 0x0001)
        });
        if let (Some(trigger), Some(input)) = (trigger, input) {
            if let (Some(feature_dev), Some(input_dev)) = (open(api, trigger), open(api, input)) {
                if write_feature(
                    &feature_dev,
                    &[0x00, 0x80, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x7E],
                ) {
                    drain(&input_dev);
                    let deadline = Instant::now() + Duration::from_millis(2000);
                    if let Some(reply) = read_until(&input_dev, 64, deadline, |packet| {
                        packet.len() >= 3
                            && packet[0] == 0x06
                            && packet[1] == 0x56
                            && packet[2] <= 100
                    }) {
                        let mut device = dev(
                            "rapoo:vt3se".to_string(),
                            "Rapoo VT3SE",
                            "2.4 GHz receiver",
                            "mouse",
                        );
                        device.percent = reply[2] as i32;
                        device.grace_sec = 1800;
                        claimed.insert((VID, VT3SE));
                        add(out, device);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn compx_frame(command: u8, level: u8, charging: u8, millivolts: u16) -> Vec<u8> {
        let mut frame = vec![0u8; 17];
        frame[0] = 0x08;
        frame[1] = command;
        frame[6] = level;
        frame[7] = charging;
        frame[8] = (millivolts >> 8) as u8;
        frame[9] = millivolts as u8;
        frame[16] = compx_checksum(&frame);
        frame
    }

    #[test]
    fn compx_battery_reply_parses() {
        let reply = compx_frame(0x04, 61, 1, 3900);
        let parsed = compx_parse(&reply, 0x04).expect("valid reply");
        assert_eq!(
            (parsed[6], parsed[7], parsed[8], parsed[9]),
            (61, 1, 0x0F, 0x3C)
        );
        let mut broken = reply.clone();
        broken[16] ^= 0xFF;
        assert!(compx_parse(&broken, 0x04).is_none());
        assert!(compx_parse(&compx_frame(0x03, 1, 0, 0), 0x04).is_none());
    }

    #[test]
    fn nordic_status_reply_parses() {
        let mut reply = vec![0u8; 13];
        reply[0] = 0x05;
        reply[1] = 0x15;
        reply[9] = 57;
        reply[10] = 1;
        reply[12] = 1;
        assert_eq!(nordic_parse(&reply, false), Some((57, true, true, false)));
        reply[11] = 1;
        assert_eq!(nordic_parse(&reply, false), Some((100, false, true, true)));
        reply[12] = 0;
        assert_eq!(nordic_parse(&reply, false), Some((-1, false, false, true)));
        assert_eq!(nordic_parse(&reply, true), Some((100, false, true, true)));
        reply[9] = 101;
        assert!(nordic_parse(&reply, false).is_none());
        // Ninjutso Sora V2: byte 9 = 0 is "full", and there is no separate fully-charged byte.
        let mut sora = vec![0u8; 13];
        sora[0] = 0x05;
        sora[1] = 0x15;
        sora[12] = 1;
        assert_eq!(
            nordic_parse_ninjutso(&sora, false),
            Some((100, false, true))
        );
        sora[9] = 42;
        sora[10] = 1;
        assert_eq!(nordic_parse_ninjutso(&sora, false), Some((42, true, true)));
    }

    #[test]
    fn rapoo_status_frames_parse() {
        let nordic = [0x07u8, 0x02, 0, 0, 0, 0, 0, 2, 95];
        let parsed = rapoo_decode(&nordic, false).expect("nordic frame");
        assert_eq!((parsed.percent, parsed.charging), (95, true));
        let legacy = [0xBBu8, 0xB0, 0x71, 0x84, 0x03, 0x01, 0x64];
        let parsed = rapoo_decode(&legacy, true).expect("legacy frame");
        assert_eq!((parsed.percent, parsed.charging), (100, false));
        assert!(rapoo_decode(&legacy, false).is_none());
        let mut broken = legacy;
        broken[5] = 0;
        assert!(rapoo_decode(&broken, true).is_none());
    }
}
