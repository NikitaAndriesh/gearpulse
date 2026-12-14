//! Razer HyperSpeed (1532) and SteelSeries Aerox / Prime / Rival (1038).

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    clamp100, find_info, guess_kind, hex4, infos_for, new_device, now_ms, open, product_name,
    read_matching, sleep_ms, unique_pids, Collector, DEFAULT_GRACE_SEC, RAZER_VID,
    STEELSERIES_VID,
};
use crate::drivers::{hid_drain, hid_exchange};

// ---------------------------------------------------------------------------
// Razer (1532): 90-byte feature report, report id 0, XOR CRC over bytes 2..88.
// ---------------------------------------------------------------------------

const RAZER_KEYBOARDS: &[u16] = &[
    0x010D, 0x010E, 0x010F, 0x0111, 0x0113, 0x0118, 0x011A, 0x011B, 0x011C, 0x0201, 0x0202, 0x0203,
    0x0204, 0x0205, 0x0207, 0x0208, 0x0209, 0x020F, 0x0210, 0x0211, 0x0214, 0x0216, 0x0217, 0x021A,
    0x021E, 0x021F, 0x0220, 0x0221, 0x0224, 0x0225, 0x0226, 0x0227, 0x0228, 0x022A, 0x022B, 0x022C,
    0x022D, 0x022F, 0x0232, 0x0233, 0x0234, 0x0235, 0x0237, 0x0239, 0x023A, 0x023B, 0x023F, 0x0240,
    0x0241, 0x0243, 0x0244, 0x0245, 0x0246, 0x024A, 0x024B, 0x024C, 0x024D, 0x024E, 0x0252, 0x0253,
    0x0255, 0x0256, 0x0257, 0x0258, 0x0259, 0x025A, 0x025C, 0x025D, 0x025E, 0x0266, 0x0268, 0x0269,
    0x026A, 0x026B, 0x026C, 0x026D, 0x026E, 0x026F, 0x0270, 0x0271, 0x0276, 0x0279, 0x027A, 0x0282,
    0x0287, 0x028A, 0x028B, 0x028C, 0x028D, 0x028F, 0x0290, 0x0292, 0x0293, 0x0294, 0x0295, 0x0296,
    0x0298, 0x029D, 0x029E, 0x029F, 0x02A0, 0x02A1, 0x02A2, 0x02A3, 0x02A5, 0x02A6, 0x02A7, 0x02B0,
    0x02B6, 0x02B8, 0x02B9, 0x02BA, 0x02C5, 0x02C6, 0x02C7, 0x02C9, 0x02CD, 0x02CF, 0x02D2, 0x02D4,
    0x02D5, 0x02D7, 0x02E0, 0x02E1, 0x02EA, 0x0A24,
];

const RAZER_MICE: &[u16] = &[
    0x0013, 0x0015, 0x0016, 0x001F, 0x0020, 0x0024, 0x0025, 0x0029, 0x002E, 0x002F, 0x0032, 0x0034,
    0x0036, 0x0037, 0x0038, 0x0039, 0x003E, 0x003F, 0x0040, 0x0041, 0x0042, 0x0043, 0x0044, 0x0045,
    0x0046, 0x0048, 0x004C, 0x004F, 0x0050, 0x0053, 0x0054, 0x0059, 0x005A, 0x005B, 0x005C, 0x005E,
    0x005F, 0x0060, 0x0062, 0x0064, 0x0065, 0x0067, 0x006A, 0x006B, 0x006C, 0x006E, 0x006F, 0x0070,
    0x0071, 0x0072, 0x0073, 0x0077, 0x0078, 0x007A, 0x007B, 0x007C, 0x007D, 0x0080, 0x0083, 0x0084,
    0x0085, 0x0086, 0x0088, 0x008A, 0x008C, 0x008D, 0x008F, 0x0090, 0x0091, 0x0094, 0x0095, 0x0096,
    0x0098, 0x0099, 0x009A, 0x009C, 0x009E, 0x009F, 0x00A1, 0x00A3, 0x00A5, 0x00A6, 0x00A7, 0x00A8,
    0x00AA, 0x00AB, 0x00AF, 0x00B0, 0x00B2, 0x00B3, 0x00B4, 0x00B6, 0x00B7, 0x00B8, 0x00B9, 0x00BE,
    0x00BF, 0x00C0, 0x00C1, 0x00C2, 0x00C3, 0x00C4, 0x00C5, 0x00C7, 0x00C8, 0x00CB, 0x00CC, 0x00CD,
    0x00D0, 0x00D1, 0x00D3, 0x00D4, 0x00D6, 0x00D7, 0x00DA, 0x00DB, 0x00DE, 0x00DF, 0x00E0, 0x00E5,
    0x00E6,
];

fn razer_crc(payload: &[u8]) -> u8 {
    payload
        .get(2..88)
        .map_or(0, |bytes| bytes.iter().fold(0u8, |crc, byte| crc ^ byte))
}

fn razer_percent(raw: u8) -> i32 {
    clamp100((raw as i32 * 100 + 127) / 255)
}

fn razer_keyboard_tid(pid: u16) -> u8 {
    match pid {
        0x025C | 0x0271 | 0x0290 | 0x0296 | 0x02BA | 0x02C9 | 0x02D2 | 0x02D5 => 0x9F,
        0x0258 | 0x0292 | 0x0298 | 0x02B9 | 0x02CD | 0x02D4 | 0x02D7 => 0x1F,
        0x025A => 0x3F,
        _ => 0,
    }
}

fn razer_kind(infos: &[DeviceInfo], pid: u16) -> &'static str {
    if RAZER_KEYBOARDS.contains(&pid) {
        return "keyboard";
    }
    if RAZER_MICE.contains(&pid) {
        return "mouse";
    }
    let mut kind = "other";
    for info in infos.iter().filter(|info| info.vendor_id() == RAZER_VID && info.product_id() == pid) {
        if info.usage_page() != 0x01 {
            continue;
        }
        match info.usage() {
            0x02 => return "mouse",
            0x06 => kind = "keyboard",
            _ => {}
        }
    }
    kind
}

fn razer_clean_name(name: &str) -> String {
    let mut cleaned = name.trim().to_string();
    for suffix in [
        " Dongle",
        " (Wired)",
        " (Wireless)",
        " Wireless Receiver",
        " Receiver",
        " HyperSpeed Dongle",
    ] {
        if cleaned.len() > suffix.len() && cleaned.ends_with(suffix) {
            let keep = cleaned.len() - suffix.len();
            cleaned.truncate(keep);
        }
    }
    if cleaned.is_empty() {
        "Razer device".to_string()
    } else {
        cleaned
    }
}

enum Rz {
    Ok(Vec<u8>),
    Offline,
    Unsupported,
    NoReply,
}

fn razer_command(
    dev: &HidDevice,
    tid: u8,
    class: u8,
    command: u8,
    size: u8,
    first_arg: u8,
    fast: bool,
) -> Rz {
    let mut report = vec![0u8; 91];
    {
        let payload = &mut report[1..];
        payload[1] = tid;
        payload[5] = size;
        payload[6] = class;
        payload[7] = command;
        payload[8] = first_arg;
        let crc = razer_crc(payload);
        payload[88] = crc;
    }

    let slot_query = class == 0x00 && command == 0xBF;
    let attempts = if slot_query { 4 } else { 8 };
    let mut send = true;
    let mut result = Rz::NoReply;

    for attempt in 0..attempts {
        if send && dev.send_feature_report(&report).is_err() {
            return Rz::NoReply;
        }
        sleep_ms(if fast || slot_query {
            5
        } else if attempt == 0 {
            15
        } else {
            40
        });
        send = true;
        result = Rz::NoReply;

        let Some(response) = super::get_feature(dev, 0, 91) else {
            continue;
        };
        if response.len() < 91 {
            continue;
        }
        let payload = &response[1..];
        if payload[1] != tid
            || payload[2] != 0
            || payload[3] != 0
            || payload[4] != 0
            || payload[5] != size
            || payload[6] != class
            || payload[7] != command
            || payload[88] != razer_crc(payload)
        {
            continue;
        }
        match payload[0] {
            0x01 => send = false, // busy: wait for this transaction to finish
            0x02 => return Rz::Ok(payload[8..88].to_vec()),
            0x04 => result = Rz::Offline,
            0x05 | 0x03 => return Rz::Unsupported,
            _ => {}
        }
    }
    result
}

struct RzSlot {
    pid: u16,
    tid: u8,
    active: bool,
}

fn razer_slots(dev: &HidDevice) -> Option<[RzSlot; 2]> {
    let Rz::Ok(args) = razer_command(dev, 0x1F, 0x00, 0xBF, 0x31, 0x10, true) else {
        return None;
    };
    if args.len() < 7 || args[0] != 2 || args[1] > 1 || args[4] > 1 {
        return None;
    }
    let first = u16::from_be_bytes([args[2], args[3]]);
    let second = u16::from_be_bytes([args[5], args[6]]);
    if first == 0 || first == 0xFFFF || second == 0 || second == 0xFFFF || first == second {
        return None;
    }
    Some([
        RzSlot { pid: first, tid: 0x1F, active: args[1] == 1 },
        RzSlot { pid: second, tid: 0x9F, active: args[4] == 1 },
    ])
}

fn razer_slot_name(infos: &[DeviceInfo], pid: u16, kind: &str) -> String {
    if let Some(info) = infos_for(infos, RAZER_VID, pid).next() {
        let name = razer_clean_name(&product_name(info));
        if name != "Razer device" {
            return name;
        }
    }
    match pid {
        0x00A8 => "Razer Naga V2 Pro".to_string(),
        0x00DF => "Razer Viper V3 Pro SE".to_string(),
        0x0296 => "Razer DeathStalker V2 Pro Tenkeyless".to_string(),
        0x02D5 => "Razer BlackWidow V4 Tenkeyless HyperSpeed".to_string(),
        _ => {
            let label = if kind == "mouse" { "Razer Mouse" } else { "Razer Keyboard" };
            format!("{label} ({})", hex4(pid))
        }
    }
}

fn razer_battery(dev: &HidDevice, tid: u8) -> (i32, bool) {
    let mut percent = -1;
    let mut charging = false;
    if let Rz::Ok(args) = razer_command(dev, tid, 0x07, 0x80, 0x02, 0, false) {
        if args.len() > 1 {
            percent = razer_percent(args[1]);
        }
    }
    if let Rz::Ok(args) = razer_command(dev, tid, 0x07, 0x84, 0x02, 0, false) {
        if args.len() > 1 {
            charging = args[1] == 1;
        }
    }
    (percent, charging)
}

fn razer_keyboard_receiver_mouse(infos: &[DeviceInfo], keyboard_pid: u16) -> bool {
    infos.iter().any(|info| {
        info.vendor_id() == RAZER_VID
            && info.product_id() != keyboard_pid
            && razer_kind(infos, info.product_id()) == "mouse"
    })
}

pub(super) fn poll_razer(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for pid in unique_pids(infos, RAZER_VID) {
        let kind = razer_kind(infos, pid);
        let keyboard_tid = razer_keyboard_tid(pid);

        for info in infos_for(infos, RAZER_VID, pid) {
            let Some(dev) = open(api, info) else {
                continue;
            };

            if matches!(kind, "mouse" | "keyboard") {
                if let Some(slots) = razer_slots(&dev) {
                    for slot in slots {
                        let slot_kind = if slot.tid == 0x1F { "mouse" } else { "keyboard" };
                        let mut device = new_device(
                            format!("razer:{}", hex4(slot.pid)),
                            razer_slot_name(infos, slot.pid, slot_kind),
                            "Razer receiver",
                            slot_kind,
                            120,
                        );
                        if slot.active {
                            let (percent, charging) = razer_battery(&dev, slot.tid);
                            device.percent = percent;
                            device.charging = charging;
                            device.connected = percent >= 0;
                            device.asleep = percent < 0;
                        } else {
                            device.connected = false;
                            device.asleep = true;
                        }
                        collector.merge(device);
                    }
                    break;
                }
            }

            let tids: Vec<u8> = if keyboard_tid != 0 {
                vec![keyboard_tid]
            } else {
                vec![0x1F, 0x3F, 0xFF, 0x08, 0x9F]
            };
            let mut answered = false;
            let mut saw_offline = false;
            let mut used_tid = 0u8;
            for tid in tids {
                match razer_command(&dev, tid, 0x07, 0x80, 0x02, 0, keyboard_tid != 0) {
                    Rz::Ok(_) => {
                        answered = true;
                        used_tid = tid;
                        break;
                    }
                    Rz::Offline => saw_offline = true,
                    _ => {}
                }
            }
            if !answered && !saw_offline {
                continue;
            }

            let name = razer_clean_name(&product_name(info));
            let mut device_kind = kind;
            if device_kind == "other" {
                device_kind = guess_kind(&name);
            }
            let (mut key, via) = if pid == 0x00A5 || pid == 0x00A6 {
                (format!("razer:{:04X}", 0x00A6u16), if pid == 0x00A5 { "USB cable" } else { "Razer receiver" })
            } else {
                (format!("razer:{}", hex4(pid)), "Razer receiver")
            };
            let mut device = new_device(key.clone(), name.clone(), via, device_kind, 120);
            if answered {
                let (percent, charging) = razer_battery(&dev, used_tid);
                device.percent = percent;
                device.charging = charging;
                device.connected = true;
            } else {
                device.connected = false;
                device.asleep = true;
            }
            collector.merge(device);

            if keyboard_tid == 0x9F && !razer_keyboard_receiver_mouse(infos, pid) {
                for mouse_tid in [0x1F, 0x3F] {
                    match razer_command(&dev, mouse_tid, 0x07, 0x80, 0x02, 0, false) {
                        Rz::Ok(args) => {
                            if args.len() < 2 {
                                continue;
                            }
                            let suffix = if mouse_tid == 0x1F { ":1F" } else { ":3F" };
                            key.push_str(suffix);
                            let mut mouse = new_device(
                                key.clone(),
                                "Razer mouse".to_string(),
                                "Razer receiver",
                                "mouse",
                                120,
                            );
                            mouse.percent = razer_percent(args[1]);
                            if let Rz::Ok(charge) =
                                razer_command(&dev, mouse_tid, 0x07, 0x84, 0x02, 0, false)
                            {
                                mouse.charging = charge.len() > 1 && charge[1] == 1;
                            }
                            collector.merge(mouse);
                            break;
                        }
                        Rz::Offline | Rz::NoReply => break,
                        Rz::Unsupported => continue,
                    }
                }
            }
            break;
        }
    }
}

// ---------------------------------------------------------------------------
// SteelSeries (1038): Aerox / Prime / Rival wireless mice.
// ---------------------------------------------------------------------------

struct SsAerox {
    pid: u16,
    key_pid: u16,
    name: &'static str,
    wired: bool,
    percent_layout: bool,
}

const SS_AEROX: &[SsAerox] = &[
    SsAerox { pid: 0x1838, key_pid: 0x1838, name: "SteelSeries Aerox 3 Wireless", wired: false, percent_layout: false },
    SsAerox { pid: 0x183A, key_pid: 0x1838, name: "SteelSeries Aerox 3 Wireless", wired: true, percent_layout: false },
    SsAerox { pid: 0x1878, key_pid: 0x1878, name: "SteelSeries Aerox 3 Wireless CS2 Dragon Lore Edition", wired: false, percent_layout: false },
    SsAerox { pid: 0x187A, key_pid: 0x1878, name: "SteelSeries Aerox 3 Wireless CS2 Dragon Lore Edition", wired: true, percent_layout: false },
    SsAerox { pid: 0x1890, key_pid: 0x1890, name: "SteelSeries Aerox 3 Wireless Gen 2", wired: false, percent_layout: true },
    SsAerox { pid: 0x1892, key_pid: 0x1890, name: "SteelSeries Aerox 3 Wireless Gen 2", wired: true, percent_layout: true },
    SsAerox { pid: 0x1852, key_pid: 0x1852, name: "SteelSeries Aerox 5 Wireless", wired: false, percent_layout: false },
    SsAerox { pid: 0x1854, key_pid: 0x1852, name: "SteelSeries Aerox 5 Wireless", wired: true, percent_layout: false },
    SsAerox { pid: 0x185C, key_pid: 0x185C, name: "SteelSeries Aerox 5 Wireless Destiny 2 Lightfall Edition", wired: false, percent_layout: false },
    SsAerox { pid: 0x185E, key_pid: 0x185C, name: "SteelSeries Aerox 5 Wireless Destiny 2 Lightfall Edition", wired: true, percent_layout: false },
    SsAerox { pid: 0x1858, key_pid: 0x1858, name: "SteelSeries Aerox 9 Wireless", wired: false, percent_layout: false },
    SsAerox { pid: 0x185A, key_pid: 0x1858, name: "SteelSeries Aerox 9 Wireless", wired: true, percent_layout: false },
    SsAerox { pid: 0x1840, key_pid: 0x1840, name: "SteelSeries Prime Wireless", wired: false, percent_layout: false },
    SsAerox { pid: 0x1842, key_pid: 0x1840, name: "SteelSeries Prime Wireless", wired: true, percent_layout: false },
    SsAerox { pid: 0x1848, key_pid: 0x1848, name: "SteelSeries Prime Mini Wireless", wired: false, percent_layout: false },
    SsAerox { pid: 0x184A, key_pid: 0x1848, name: "SteelSeries Prime Mini Wireless", wired: true, percent_layout: false },
    SsAerox { pid: 0x1860, key_pid: 0x1860, name: "SteelSeries Aerox 5 Wireless Diablo IV Edition", wired: false, percent_layout: false },
];

fn ss_query_echo(dev: &HidDevice, command: u8, min_len: usize) -> Option<Vec<u8>> {
    hid_drain(dev, 16);
    let start = now_ms();
    let deadline = start + 1000;
    let mut resend = start;
    loop {
        let now = now_ms();
        if now >= deadline {
            return None;
        }
        if now >= resend {
            dev.write(&[0x00, command]).ok()?;
            resend = now + 100;
        }
        let wait = resend.min(deadline).saturating_sub(now);
        if wait == 0 {
            continue;
        }
        let mut buf = [0u8; 64];
        let n = dev.read_timeout(&mut buf, wait as i32).ok()?;
        if n == 0 {
            continue;
        }
        let reply = &buf[..n];
        if reply.len() >= min_len && reply[0] == command {
            return Some(reply.to_vec());
        }
        if reply.len() >= 2 && reply[0] == 0x40 && reply[1] == 0xFF {
            return None;
        }
    }
}

fn decode_aerox(reply: &[u8], percent_layout: bool, wired: bool) -> Option<(i32, bool)> {
    let status = *reply.get(1)?;
    if percent_layout {
        if status > 0x02 {
            return None;
        }
        if !wired && status == 0x00 && reply.get(2).copied().unwrap_or(0) == 0x00 {
            return None; // mouse off or asleep
        }
        let percent = match reply.get(2).copied().unwrap_or(0xFF) {
            level if level <= 100 => level as i32,
            _ => -1,
        };
        return Some((percent, status != 0x00));
    }
    if status & 0x7F == 0 {
        return None;
    }
    if status & 0x7F <= 21 {
        return Some((((status & 0x7F) as i32 - 1) * 5, status & 0x80 != 0));
    }
    Some((-1, false))
}

pub(super) fn poll_steelseries(api: &HidApi, collector: &mut Collector, infos: &[DeviceInfo]) {
    for model in SS_AEROX {
        let Some(info) = find_info(infos, STEELSERIES_VID, model.pid, |info| info.interface_number() == 3) else {
            continue;
        };
        let Some(dev) = open(api, info) else {
            continue;
        };
        let command = if model.wired { 0x92 } else { 0xD2 };
        let Some(reply) = ss_query_echo(&dev, command, if model.percent_layout { 3 } else { 2 }) else {
            continue;
        };
        let Some((percent, charging)) = decode_aerox(&reply, model.percent_layout, model.wired) else {
            continue;
        };
        let mut device = new_device(
            format!("steelseries:{}", hex4(model.key_pid)),
            model.name.to_string(),
            if model.wired { "USB cable" } else { "2.4 GHz receiver" },
            "mouse",
            1800,
        );
        device.percent = percent;
        device.charging = charging;
        collector.merge(device);
    }

    // Rival 3 Wireless (+ Gen 2) on interface 3, Rival 650 on its cable/receiver.
    for (pid, interface) in [(0x1830u16, 3i32), (0x1872, 3), (0x172B, 0), (0x1726, 0)] {
        let Some(info) = find_info(infos, STEELSERIES_VID, pid, |info| info.interface_number() == interface) else {
            continue;
        };
        let Some(dev) = open(api, info) else {
            continue;
        };
        hid_drain(&dev, 16);
        let Ok(reply) = hid_exchange(&dev, &[0x00, 0xAA, 0x01], 64, 300) else {
            continue;
        };
        if reply.len() < 3 {
            continue;
        }
        let rival650 = pid == 0x172B || pid == 0x1726;
        let name = if rival650 {
            "SteelSeries Rival 650 Wireless"
        } else if pid == 0x1872 {
            "SteelSeries Rival 3 Wireless Gen 2"
        } else {
            "SteelSeries Rival 3 Wireless"
        };
        let mut device = new_device(
            format!("steelseries:{}", hex4(if rival650 { 0x172B } else { pid })),
            name.to_string(),
            if pid == 0x172B { "USB cable" } else { "2.4 GHz receiver" },
            "mouse",
            DEFAULT_GRACE_SEC,
        );
        device.percent = clamp100(reply[0] as i32);
        device.charging = reply[2] != 0;
        collector.merge(device);
    }

    // Rival Pro (UWB base station): 92 -> 92 00 <percent> <flag> <spare>.
    if let Some(info) = find_info(infos, STEELSERIES_VID, 0x1880, |info| info.interface_number() == 2) {
        if let Some(dev) = open(api, info) {
            hid_drain(&dev, 16);
            if dev.write(&[0x00, 0x92]).is_ok() {
                if let Some(reply) = read_matching(&dev, 500, |r| r.len() >= 2 && r[0] == 0x92 && r[1] == 0x00) {
                    if reply.len() >= 3 && reply[2] <= 100 {
                        let mut device = new_device(
                            format!("steelseries:{}", hex4(0x1880)),
                            "SteelSeries Rival Pro".to_string(),
                            "UWB base station",
                            "mouse",
                            DEFAULT_GRACE_SEC,
                        );
                        device.percent = reply[2] as i32;
                        collector.add(device);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn razer_crc_xors_bytes_two_to_eighty_seven() {
        let mut payload = [0u8; 90];
        payload[0] = 0xFF; // status and tid are outside the checksum
        payload[1] = 0xFF;
        payload[2] = 0x01;
        payload[3] = 0x02;
        payload[87] = 0x04;
        payload[88] = 0xAA; // reserved / previous crc: excluded
        payload[89] = 0x55;
        assert_eq!(razer_crc(&payload), 0x07);
        assert_eq!(razer_crc(&[0u8; 3]), 0); // too short: no panic
    }

    #[test]
    fn razer_percent_scales_0_to_255() {
        assert_eq!(razer_percent(0), 0);
        assert_eq!(razer_percent(128), 50);
        assert_eq!(razer_percent(255), 100);
    }

    #[test]
    fn steelseries_aerox_decodes_steps_and_percent_layouts() {
        assert_eq!(decode_aerox(&[0xD2, 11], false, false), Some((50, false)));
        assert_eq!(decode_aerox(&[0xD2, 0x8B], false, false), Some((50, true)));
        assert_eq!(decode_aerox(&[0xD2, 0x00], false, false), None); // asleep
        assert_eq!(decode_aerox(&[0x92, 0x00, 0x00], true, false), None); // off
        assert_eq!(decode_aerox(&[0x92, 0x00, 0x00], true, true), Some((0, false))); // wired
        assert_eq!(decode_aerox(&[0x92, 0x01, 45], true, false), Some((45, true)));
        assert_eq!(decode_aerox(&[0x92, 0x01, 0xFF], true, false), Some((-1, true)));
    }
}
