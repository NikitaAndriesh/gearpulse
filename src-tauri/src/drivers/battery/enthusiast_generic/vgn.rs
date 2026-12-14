//! WLMouse, Finalmouse and the VGN / VXE family table.

use std::collections::HashSet;
use std::thread::sleep;
use std::time::{Duration, Instant};

use hidapi::{DeviceInfo, HidApi, HidDevice};

use super::{
    add, dev, drain, has, hex4, open, product, read_feature, read_input, write_feature, write_out,
};
use crate::models::BatteryDevice;

// ---------------------------------------------------------------------------------------------
// WLMouse (36A7): FFFF:0000 feature report 0, SET 00 00 02 02 00 83, reply A1/A2 .. 83 charging %.
// ---------------------------------------------------------------------------------------------

const WLMOUSE_MODELS: &[(u16, bool, &str, u16)] = &[
    (0xA879, false, "WLMouse Sword X 8K", 0xA878),
    (0xA884, false, "WLMouse Beast X 8K", 0xA883),
    (0xA861, false, "WLMouse Beast G", 0xA860),
    (0xA869, false, "WLMouse Beast X Mini Pro", 0xA868),
    (0xA866, false, "WLMouse mouse", 0),
    (0xA867, false, "WLMouse mouse", 0),
    (0xA871, false, "WLMouse Beast X Pro", 0xA870),
    (0xA886, false, "WLMouse Beast X Mini", 0xA885),
    (0xA856, true, "WLMouse Beast X V2", 0),
    (0xA860, true, "WLMouse Beast G", 0),
    (0xA868, true, "WLMouse Beast X Mini Pro", 0),
    (0xA870, true, "WLMouse Beast X Pro", 0),
    (0xA878, true, "WLMouse Sword X 8K", 0),
    (0xA880, true, "WLMouse Beast MAX", 0),
    (0xA882, true, "WLMouse mouse", 0),
    (0xA883, true, "WLMouse Beast X 8K", 0),
    (0xA885, true, "WLMouse Beast X Mini", 0),
];

enum WlReply {
    Battery(i32, bool),
    Asleep,
    None,
}

fn wlmouse_query(dev: &HidDevice) -> WlReply {
    let mut request = vec![0u8; 65];
    request[3] = 0x02;
    request[4] = 0x02;
    request[6] = 0x83;
    for _ in 0..2 {
        if !write_feature(dev, &request) {
            return WlReply::None;
        }
        for _ in 0..6 {
            sleep(Duration::from_millis(60));
            let Some(reply) = read_feature(dev, 0x00, 65) else {
                return WlReply::None;
            };
            if reply.len() < 9 || reply[3] != 0x02 || reply[4] != 0x02 || reply[6] != 0x83 {
                continue;
            }
            if reply[1] == 0xA0 {
                return WlReply::Asleep;
            }
            if reply[1] != 0xA1 && reply[1] != 0xA2 {
                continue;
            }
            if reply[8] > 100 {
                return WlReply::None;
            }
            return WlReply::Battery(reply[8] as i32, reply[7] == 0x01);
        }
    }
    WlReply::None
}

pub(super) fn poll_wlmouse(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x36A7;
    for (pid, receiver, name, receiver_pid) in WLMOUSE_MODELS {
        let (pid, receiver, name, receiver_pid) = (*pid, *receiver, *name, *receiver_pid);
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID && info.product_id() == pid && info.usage_page() == 0xFFFF
        }) {
            let Some(hid) = open(api, info) else { continue };
            let reply = wlmouse_query(&hid);
            if matches!(reply, WlReply::None) {
                continue;
            }
            let mut device = dev(
                format!("wlmouse:{}", hex4(pid)),
                name,
                if receiver {
                    "2.4 GHz receiver"
                } else {
                    "USB cable"
                },
                "mouse",
            );
            if receiver {
                device.grace_sec = 1800;
            }
            match reply {
                WlReply::Battery(level, charging) => {
                    device.percent = level;
                    device.charging = charging;
                }
                WlReply::Asleep => device.asleep = true,
                WlReply::None => {}
            }
            claimed.insert((VID, pid));
            if receiver_pid != 0 {
                claimed.insert((VID, receiver_pid));
            }
            add(out, device);
            break;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// Finalmouse (361D): xpanel frames [report id][2 + n][0x80 | command][n][payload...].
// ---------------------------------------------------------------------------------------------

const FINALMOUSE_MODELS: &[(u16, &str, bool, u8, u8, u8)] = &[
    (0x0100, "Finalmouse UltralightX", false, 0x04, 0x05, 21),
    (0x0300, "Finalmouse Starlight X", true, 0x01, 0x02, 57),
    (0x0301, "Finalmouse Starlight X", true, 0x01, 0x02, 57),
];

const VOLTAGE: u8 = 5;
const LINK: u8 = 36;
const CHARGING: u8 = 37;
const STATE_OF_CHARGE: u8 = 38;
const WAKE_ALL: u8 = 96;

fn finalmouse_percent(millivolts: i32) -> i32 {
    const MV: [i32; 7] = [3000, 3620, 3660, 3740, 3880, 4170, 4380];
    const PCT: [f64; 7] = [0.2, 5.0, 10.0, 25.0, 50.0, 75.0, 100.0];
    if millivolts <= MV[0] {
        return 0;
    }
    for index in 1..MV.len() {
        if millivolts > MV[index] {
            continue;
        }
        let factor = (millivolts - MV[index - 1]) as f64 / (MV[index] - MV[index - 1]) as f64;
        return (PCT[index - 1] + (PCT[index] - PCT[index - 1]) * factor + 0.5).floor() as i32;
    }
    100
}

struct FinalmouseStatus {
    soc: i32,
    millivolts: i32,
    charging: i32,
    link: i32,
}

fn finalmouse_decode(reply: &[u8], in_id: u8, status: &mut FinalmouseStatus) {
    if reply.len() < 4 || reply[0] != in_id {
        return;
    }
    let inner = (reply[1] as usize).min(reply.len() - 2);
    if inner < 2 {
        return;
    }
    let length = (reply[3] as usize).min(inner - 2);
    let payload = &reply[4..];
    if payload.len() < length {
        return;
    }
    let valid_mv = |mv: i32| mv > 0 && mv < 5000;
    match reply[2] {
        VOLTAGE => {
            if length >= 2 {
                let mv = payload[0] as i32 | (payload[1] as i32) << 8;
                if valid_mv(mv) {
                    status.millivolts = mv;
                }
            }
        }
        STATE_OF_CHARGE => {
            if length >= 3 && payload[0] <= 100 {
                status.soc = payload[0] as i32;
                let mv = payload[1] as i32 | (payload[2] as i32) << 8;
                if valid_mv(mv) {
                    status.millivolts = mv;
                }
            }
        }
        CHARGING => {
            if length >= 1 {
                status.charging = payload[0] as i32;
            }
        }
        LINK if length >= 1 => status.link = payload[0] as i32,
        _ => {}
    }
}

fn finalmouse_query(
    dev: &HidDevice,
    out_id: u8,
    in_id: u8,
    first_get: u8,
    slx: bool,
) -> Option<FinalmouseStatus> {
    drain(dev);
    if !write_out(dev, &[out_id, 2, 0x80 | first_get, 0])
        || !write_out(dev, &[out_id, 2, 0x80 | WAKE_ALL, 0])
    {
        return None;
    }
    let mut status = FinalmouseStatus {
        soc: -1,
        millivolts: 0,
        charging: -1,
        link: -1,
    };
    let mut deadline = Instant::now() + Duration::from_millis(1000);
    let mut shortened = false;
    loop {
        let level = status.soc >= 0 || (!slx && status.millivolts > 0);
        if level && status.charging >= 0 {
            break;
        }
        if level && !shortened {
            deadline = deadline.min(Instant::now() + Duration::from_millis(150));
            shortened = true;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            break;
        }
        let Some(reply) = read_input(dev, 64, (left.as_millis().min(1000) as i32).max(1)) else {
            break;
        };
        finalmouse_decode(&reply, in_id, &mut status);
    }
    Some(status)
}

pub(super) fn poll_finalmouse(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    const VID: u16 = 0x361D;
    for (pid, name, slx, out_id, in_id, first_get) in FINALMOUSE_MODELS {
        let (pid, name, slx, out_id, in_id, first_get) =
            (*pid, *name, *slx, *out_id, *in_id, *first_get);
        if claimed.contains(&(VID, pid)) {
            continue;
        }
        for info in infos.iter().filter(|info| {
            info.vendor_id() == VID
                && info.product_id() == pid
                && (info.usage_page() == 0xFF00 && (slx || info.usage() == 1))
        }) {
            let Some(hid) = open(api, info) else { continue };
            let Some(status) = finalmouse_query(&hid, out_id, in_id, first_get, slx) else {
                continue;
            };
            let mut device = dev(
                format!("finalmouse:{}", hex4(pid)),
                name,
                "2.4 GHz receiver",
                "mouse",
            );
            if status.soc >= 0 {
                device.percent = status.soc;
            } else if status.millivolts > 0 {
                device.percent = finalmouse_percent(status.millivolts);
            } else if status.link == 0 {
                device.asleep = true;
            } else {
                continue;
            }
            device.millivolts = status.millivolts;
            device.charging = status.charging == 1;
            device.grace_sec = 1800;
            claimed.insert((VID, pid));
            add(out, device);
            break;
        }
    }
}

// ---------------------------------------------------------------------------------------------
// VGN / VXE / VGN keyboards: the VGN VHUB device table and its nine read-only battery families.
// ---------------------------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum VgnFamily {
    Da,
    King,
    Kc2,
    LdMs,
    Yongjiaxin,
    Tjx,
    Weisheng,
    Beiying,
    Rongyuan,
}

#[derive(Clone, Copy)]
struct VgnEntry {
    vid: u16,
    pid: u16,
    family: VgnFamily,
    feature: bool,
    page: u16,
    usage: u16,
    report: u8,
    receiver: bool,
}

use VgnFamily::{
    Beiying as By, Da, Kc2, King, LdMs, Rongyuan as Ry, Tjx, Weisheng as Ws, Yongjiaxin as Yj,
};

/// (vid, pid, family, feature channel, usage page, usage, report id, 2.4 GHz dongle)
type VgnRow = (u16, u16, VgnFamily, bool, u16, u16, u8, bool);

static VGN_TABLE: &[VgnRow] = &[
    // Exported verbatim from VGN VHUB 4.0.11's deviceList (vgn_table.inc): vid, pid, family, channel,
    // usage page, usage, report id and whether the id is the 2.4 GHz dongle.
    (0x258A, 0x010C, By, true, 0xFF00, 1, 6, false),
    (0x258A, 0x024E, By, true, 0xFF00, 1, 9, false),
    (0x258A, 0x024F, By, false, 0xFF02, 2, 19, true),
    (0x258A, 0x026A, By, true, 0xFF00, 1, 9, false),
    (0x258A, 0x027B, By, false, 0xFF02, 2, 19, true),
    (0x258A, 0x027E, By, true, 0xFF00, 1, 9, false),
    (0x258A, 0x027F, By, false, 0xFF02, 2, 19, true),
    (0x3151, 0x502D, Ry, true, 0xFFFF, 2, 0, false),
    (0x3151, 0x502F, Ry, true, 0xFFFF, 2, 0, false),
    (0x3151, 0x5054, Ry, true, 0xFFFF, 2, 0, false),
    (0x3151, 0x5055, Ry, true, 0xFFFF, 2, 0, true),
    (0x3554, 0xF502, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xF503, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xF50A, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xF50B, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xF511, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB3D, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB3E, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB49, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB4A, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB4B, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB50, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB51, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB52, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB53, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB54, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB55, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB56, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB57, Da, false, 0xFF02, 2, 8, false),
    (0x3554, 0xFB58, Da, false, 0xFF02, 2, 8, true),
    (0x3554, 0xFB59, Da, false, 0xFF02, 2, 8, false),
    (0x372E, 0x10AC, King, false, 0xFF10, 16, 32, false),
    (0x372E, 0x10AD, King, false, 0xFF10, 16, 32, true),
    (0x373B, 0x1028, Ws, false, 0xFF1C, 146, 4, false),
    (0x373B, 0x1029, Ws, false, 0xFF1C, 146, 4, true),
    (0x3837, 0x4042, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x1001, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x1003, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x1005, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x100A, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x100B, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x1017, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x1019, Yj, false, 0xFF01, 16, 0, false),
    (0x391D, 0x101B, LdMs, false, 0xFFA0, 2, 160, false),
    (0x391D, 0x101D, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1023, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1024, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1025, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1026, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x102D, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x102E, LdMs, false, 0xFFA0, 2, 160, false),
    (0x391D, 0x1032, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1034, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1035, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1036, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1037, LdMs, false, 0xFFA0, 2, 160, false),
    (0x391D, 0x1038, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1039, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x103C, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x103D, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1042, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1043, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1045, Kc2, false, 0xFFC1, 1, 0, false),
    (0x391D, 0x1A01, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A03, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A05, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A09, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A0A, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A14, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A16, Yj, false, 0xFF01, 16, 0, true),
    (0x391D, 0x1A18, LdMs, false, 0xFFA0, 2, 160, true),
    (0x391D, 0x1A1A, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A20, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A21, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A22, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A23, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A29, LdMs, false, 0xFFA0, 2, 160, true),
    (0x391D, 0x1A2A, LdMs, false, 0xFFA0, 2, 160, true),
    (0x391D, 0x1A2F, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A30, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A31, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A32, Da, false, 0xFF02, 2, 8, true),
    (0x391D, 0x1A33, Da, false, 0xFF02, 2, 8, false),
    (0x391D, 0x1A35, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A36, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A3B, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A3C, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x1A3E, Kc2, false, 0xFFC1, 1, 0, true),
    (0x391D, 0x2001, Ry, true, 0xFFFF, 2, 0, false),
    (0x391D, 0x2003, By, true, 0xFF00, 1, 9, false),
    (0x391D, 0x2004, By, true, 0xFF00, 1, 9, false),
    (0x391D, 0x2005, By, true, 0xFF00, 1, 9, false),
    (0x391D, 0x2006, By, true, 0xFF00, 1, 9, false),
    (0x391D, 0x200D, Ry, true, 0xFFFF, 2, 0, false),
    (0x391D, 0x200F, Ry, true, 0xFFFF, 2, 0, false),
    (0x391D, 0x2016, Ry, true, 0xFFFF, 2, 0, false),
    (0x391D, 0x2A01, By, false, 0xFF02, 2, 19, true),
    (0x391D, 0x2A02, By, false, 0xFF02, 2, 19, true),
    (0x391D, 0x2A05, Ry, true, 0xFFFF, 2, 0, true),
    (0x391D, 0x2A07, Ry, true, 0xFFFF, 2, 0, true),
    (0x9981, 0x6002, King, false, 0xFF10, 16, 32, false),
    (0x9981, 0x7002, King, false, 0xFF10, 16, 32, true),
    (0xA8A4, 0x2355, Tjx, false, 0xFF01, 16, 240, false),
    (0xA8A5, 0x2255, Tjx, false, 0xFF01, 16, 240, true),
];

fn vgn_find(vid: u16, pid: u16) -> Option<VgnEntry> {
    VGN_TABLE
        .iter()
        .find(|row| row.0 == vid && row.1 == pid)
        .map(|row| VgnEntry {
            vid: row.0,
            pid: row.1,
            family: row.2,
            feature: row.3,
            page: row.4,
            usage: row.5,
            report: row.6,
            receiver: row.7,
        })
}

fn vgn_wire_id(entry: &VgnEntry) -> u8 {
    if entry.family == Kc2 {
        179
    } else {
        entry.report
    }
}

fn vgn_reply_ids(entry: &VgnEntry) -> (u8, u8) {
    match entry.family {
        Kc2 => (179, 181),
        By => {
            if entry.feature {
                (6, 9)
            } else {
                (19, 0)
            }
        }
        _ => (vgn_wire_id(entry), 0),
    }
}

fn vgn_request(entry: &VgnEntry) -> Vec<u8> {
    match entry.family {
        Da => {
            let mut frame = vec![0u8; 16];
            frame[0] = 4;
            let sum: u32 = frame[..15].iter().map(|byte| *byte as u32).sum();
            frame[15] = (85u32
                .wrapping_sub(sum & 0xFF)
                .wrapping_sub(vgn_wire_id(entry) as u32)) as u8;
            frame
        }
        King => vec![0x11, 0x00, 0x01, 0x01, 0x00, 0x01, 0x00, 0x08],
        Kc2 => {
            let mut frame = vec![0u8; 32];
            frame[0] = 6;
            frame
        }
        LdMs => {
            let mut frame = vec![0u8; 32];
            frame[0] = 2;
            frame[1] = 37;
            frame
        }
        Yj => {
            let mut frame = vec![0u8; 64];
            frame[0] = 0x55;
            frame[1] = 0x30;
            frame
        }
        Tjx => {
            let mut frame = vec![0u8; 63];
            frame[0] = 0x30;
            frame[1] = 0x02;
            frame[3] = 2;
            frame
        }
        Ws => vec![0x00, 0x00, 26, 6, 0, 0, 0],
        By => {
            if entry.feature {
                let mut frame = vec![0u8; 520];
                frame[0] = 135;
                frame[3] = 0x01;
                frame[5] = 0x02;
                frame
            } else {
                let mut frame = vec![0u8; 19];
                frame[0] = 0x4A;
                frame[1] = 0x01;
                let sum: u32 =
                    frame.iter().map(|byte| *byte as u32).sum::<u32>() + vgn_wire_id(entry) as u32;
                frame[18] = sum as u8;
                frame
            }
        }
        Ry => {
            let mut frame = vec![0u8; 64];
            frame[0] = 130;
            frame[7] = (255u32.wrapping_sub(130)) as u8;
            frame
        }
    }
}

#[derive(Clone, Copy)]
struct LinkReading {
    answered: bool,
    percent: i32,
    charging: bool,
    wired: bool,
    millivolts: i32,
}

fn unread() -> LinkReading {
    LinkReading {
        answered: false,
        percent: -1,
        charging: false,
        wired: false,
        millivolts: 0,
    }
}

fn vgn_decode(entry: &VgnEntry, reply: &[u8], report_id: u8) -> LinkReading {
    let mut reading = unread();
    let skip = if report_id != 0 && reply.len() >= 2 && reply[0] == report_id {
        1
    } else {
        0
    };
    let data = reply.get(skip..).unwrap_or(&[]);
    match entry.family {
        Da => {
            if data.len() < 9 || data[0] != 4 {
                return reading;
            }
            reading.percent = data[5] as i32;
            reading.charging = data[6] == 1;
            reading.millivolts = (data[7] as i32) << 8 | data[8] as i32;
        }
        King => {
            if data.len() < 17 {
                return reading;
            }
            let config = &data[7..];
            if config[0] != 8 {
                return reading;
            }
            reading.percent = config[9] as i32;
            reading.wired = config[8] & 0x02 == 0;
            reading.charging = reading.wired;
        }
        Kc2 => {
            if data.len() < 20 || data[0] != 6 {
                return reading;
            }
            reading.percent = (data[19] & 0x7F) as i32;
        }
        LdMs => {
            if data.len() < 3 {
                return reading;
            }
            if data[0] == 2 && data[1] == 37 {
                reading.percent = data[2] as i32;
            } else if data[0] == 0x50 && data.len() >= 8 {
                reading.percent = data[7] as i32;
                reading.wired = data[1] == 0 && data[2] == 0;
                reading.charging = reading.wired;
            } else {
                return reading;
            }
        }
        Yj => {
            if data.len() < 10 || data[0] != 0x55 || data[1] != 0x30 {
                return reading;
            }
            reading.percent = data[8] as i32;
            reading.wired = data[9] == 1;
            reading.charging = reading.wired;
        }
        Tjx => {
            if data.len() < 9 || data[0] != 0x30 || data[1] != 0x02 || data[3] < 2 {
                return reading;
            }
            reading.percent = data[7] as i32;
            reading.charging = data[8] == 1;
        }
        Ws => {
            if data.len() < 9 || data[2] != 26 || data[3] == 0xFF {
                return reading;
            }
            reading.percent = data[7] as i32;
        }
        By => {
            if entry.feature {
                let skip = if reply.len() >= 2 && (reply[0] == 6 || reply[0] == 9) {
                    1
                } else {
                    0
                };
                let Some(data) = reply.get(skip..) else {
                    return reading;
                };
                if data.len() < 9 {
                    return reading;
                }
                reading.percent = data[8] as i32;
            } else {
                let skip = if reply.len() >= 2 && reply[0] == 19 {
                    1
                } else {
                    0
                };
                let Some(data) = reply.get(skip..) else {
                    return reading;
                };
                if data.len() < 5 || data[0] != 0x4A {
                    return reading;
                }
                reading.percent = data[4] as i32;
            }
        }
        Ry => {
            if data.len() >= 2 && data[0] == 130 {
                reading.percent = data[1] as i32;
            } else if !data.is_empty() && data[0] != 130 {
                reading.percent = data[0] as i32;
            }
        }
    }
    if !(0..=100).contains(&reading.percent) {
        return unread();
    }
    reading.answered = true;
    reading
}

fn vgn_rongyuan_fetch(dev: &HidDevice) -> Option<i32> {
    // The receiver parks device replies until they are fetched: 0xF7 (queue/level), then 0xFC.
    let mut request = vec![0u8; 65];
    request[1] = 0xF7;
    request[8] = 255u32.wrapping_sub(0xF7) as u8;
    if !write_feature(dev, &request) {
        return None;
    }
    sleep(Duration::from_millis(150));
    let reply = read_feature(dev, 0, 561)?;
    let level = reply.get(1).copied().unwrap_or(0xFF) as i32;
    request[1] = 0xFC;
    request[8] = 255u32.wrapping_sub(0xFC) as u8;
    let _ = write_feature(dev, &request);
    sleep(Duration::from_millis(30));
    if (0..=100).contains(&level) {
        Some(level)
    } else {
        None
    }
}

fn vgn_output_round(
    dev: &HidDevice,
    entry: &VgnEntry,
    body: &[u8],
    first: u8,
    second: u8,
) -> LinkReading {
    drain(dev);
    if !write_out(dev, body) {
        return unread();
    }
    let deadline = Instant::now() + Duration::from_millis(1000);
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() {
            return unread();
        }
        let Some(reply) = read_input(dev, 256, (left.as_millis().min(500) as i32).max(1)) else {
            return unread();
        };
        let mut reading = vgn_decode(entry, &reply, first);
        if !reading.answered && second != 0 {
            reading = vgn_decode(entry, &reply, second);
        }
        if reading.answered {
            return reading;
        }
    }
}

pub(super) fn poll_vgn(
    api: &HidApi,
    infos: &[DeviceInfo],
    out: &mut Vec<BatteryDevice>,
    claimed: &mut HashSet<(u16, u16)>,
) {
    let mut products: Vec<(u16, u16)> = Vec::new();
    for info in infos {
        if let Some(entry) = vgn_find(info.vendor_id(), info.product_id()) {
            if !products.contains(&(entry.vid, entry.pid)) {
                products.push((entry.vid, entry.pid));
            }
        }
    }
    for (vid, pid) in products {
        if claimed.contains(&(vid, pid)) {
            continue;
        }
        let Some(entry) = vgn_find(vid, pid) else {
            continue;
        };
        for info in infos.iter().filter(|info| {
            info.vendor_id() == vid
                && info.product_id() == pid
                && has(info, entry.page, entry.usage)
        }) {
            let Some(hid) = open(api, info) else { continue };
            let id = vgn_wire_id(&entry);
            let mut body = vec![id];
            body.extend_from_slice(&vgn_request(&entry));
            let (first, second) = vgn_reply_ids(&entry);
            let mut reading = unread();
            if entry.feature {
                for attempt in 0..3 {
                    if attempt > 0 {
                        sleep(Duration::from_millis(60));
                    }
                    if !write_feature(&hid, &body) {
                        break;
                    }
                    sleep(Duration::from_millis(150));
                    let Some(reply) = read_feature(&hid, id, 561) else {
                        continue;
                    };
                    let mut got = vgn_decode(&entry, &reply, first);
                    if !got.answered && second != 0 {
                        got = vgn_decode(&entry, &reply, second);
                    }
                    if got.answered {
                        reading = got;
                        break;
                    }
                }
                if !reading.answered && entry.family == Ry {
                    if let Some(level) = vgn_rongyuan_fetch(&hid) {
                        reading = LinkReading {
                            percent: level,
                            answered: true,
                            ..unread()
                        };
                    }
                }
            } else {
                reading = vgn_output_round(&hid, &entry, &body, first, second);
                if !reading.answered {
                    if entry.family == Ry {
                        if let Some(level) = vgn_rongyuan_fetch(&hid) {
                            reading = LinkReading {
                                percent: level,
                                answered: true,
                                ..unread()
                            };
                        }
                    } else {
                        reading = vgn_output_round(&hid, &entry, &body, first, second);
                    }
                }
            }
            if !reading.answered {
                continue;
            }
            let keyboard = matches!(entry.family, Tjx | Ws | By | Ry);
            let name = product(info);
            let mut device = dev(
                format!(
                    "vgn:{}:{}:{}",
                    hex4(vid),
                    hex4(pid),
                    vgn_family_key(entry.family)
                ),
                if name.is_empty() {
                    if keyboard {
                        "VGN wireless keyboard"
                    } else {
                        "VGN wireless mouse"
                    }
                } else {
                    &name
                },
                if entry.receiver {
                    "2.4 GHz receiver"
                } else if reading.wired {
                    "USB cable"
                } else {
                    "USB"
                },
                if keyboard { "keyboard" } else { "mouse" },
            );
            device.percent = reading.percent;
            device.charging = reading.charging;
            device.millivolts = reading.millivolts;
            device.grace_sec = 1800;
            claimed.insert((vid, pid));
            add(out, device);
            break;
        }
    }
}

fn vgn_family_key(family: VgnFamily) -> &'static str {
    match family {
        Da => "da",
        King => "king",
        Kc2 => "kc2",
        LdMs => "ldms",
        VgnFamily::Yongjiaxin => "yongjiaxin",
        Tjx => "tjx",
        Ws => "weisheng",
        By => "beiying",
        Ry => "rongyuan",
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finalmouse_voltage_curve_matches_xpanel() {
        assert_eq!(finalmouse_percent(3000), 0);
        assert_eq!(finalmouse_percent(3620), 5);
        assert_eq!(finalmouse_percent(3880), 50);
        assert_eq!(finalmouse_percent(4380), 100);
        assert_eq!(finalmouse_percent(4500), 100);
    }
}
