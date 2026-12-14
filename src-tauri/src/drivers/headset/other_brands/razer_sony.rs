//! Sony (PULSE 3D, INZONE, INZONE Buds) and Razer BlackShark V2 Pro ports.

use std::sync::atomic::{AtomicU8, Ordering};
use std::time::{Duration, Instant};

use hidapi::HidDevice;

use crate::models::{AncButtonModes, HeadsetControls};

use super::{map_range, read_input_report, read_some, sleep_ms, write_ok, BatteryReading};

// ---------------------------------------------------------------------------
// Sony INZONE (H5, H9 II): vendor HCI over HID, report 0x02, usage page 0xFF04
// ---------------------------------------------------------------------------

const SONY_REPORT_ID: u8 = 0x02;

#[derive(Default)]
pub(super) struct Sony {
    transaction_id: u16,
}

fn sony_command(address: u8, event_id: u8, event_type: u8, tid: u16, payload: &[u8]) -> [u8; 64] {
    let mut buf = [0u8; 64];
    let payload = &payload[..payload.len().min(50)];
    buf[0] = SONY_REPORT_ID;
    buf[1] = (12 + payload.len()) as u8;
    buf[2] = 0x01; // HCI COMMAND
    buf[3] = 0x00; // opcode 0xFC00, little endian
    buf[4] = 0xFC;
    buf[5] = (8 + payload.len()) as u8;
    buf[6] = 0x96;
    buf[7] = 0xC3;
    buf[8] = address;
    buf[9] = event_id;
    buf[10] = event_type;
    buf[11] = tid as u8;
    buf[12] = (tid >> 8) as u8;
    buf[13..13 + payload.len()].copy_from_slice(payload);
    let sum: u32 = buf[6..=12 + payload.len()]
        .iter()
        .map(|b| u32::from(*b))
        .sum();
    buf[13 + payload.len()] = (sum & 0xff) as u8;
    buf
}

/// Validate and decode a Sony vendor EVENT; returns (event type, payload).
fn sony_parse_event(buf: &[u8], event_id: u8, tid: u16) -> Option<(u8, Vec<u8>)> {
    if buf.len() < 14 || buf[0] != SONY_REPORT_ID {
        return None;
    }
    let hid_length = buf[1] as usize;
    if !(12..=62).contains(&hid_length) || buf.len() < hid_length + 2 {
        return None;
    }
    if buf[2] != 0x04 || buf[3] != 0xFF || buf[5] != 0x00 || buf[6] != 0x96 || buf[7] != 0xC3 {
        return None;
    }
    if buf[8] >> 4 != 0x1 || buf[9] != event_id {
        return None;
    }
    if u16::from_le_bytes([buf[11], buf[12]]) != tid {
        return None;
    }
    let sum: u32 = buf[5..=hid_length].iter().map(|b| u32::from(*b)).sum();
    if (sum & 0xff) as u8 != buf[hid_length + 1] {
        return None;
    }
    Some((buf[10], buf[13..=hid_length].to_vec()))
}

impl Sony {
    fn exchange(
        &mut self,
        dev: &HidDevice,
        event_id: u8,
        event_type: u8,
        payload: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.transaction_id = self.transaction_id.wrapping_add(1);
        if self.transaction_id <= 1 {
            // TID 1 belongs to the dongle's own NTFY_ACTIVE pushes.
            self.transaction_id = 2;
        }
        let tid = self.transaction_id;
        let frame = sony_command(0x41, event_id, event_type, tid, payload);
        write_ok(dev, &frame)?;

        let want = if event_type == 0x02 { 0x20 } else { 0x10 };
        for _ in 0..10 {
            let buf = match read_some(dev, 64, 500) {
                Ok(buf) => buf,
                Err(_) => continue,
            };
            if let Some((kind, payload)) = sony_parse_event(&buf, event_id, tid) {
                if kind == want || kind == 0xA0 {
                    return Ok(payload);
                }
            }
        }
        Err(format!("Sony INZONE: no reply for event 0x{event_id:02x}"))
    }

    pub(super) fn get(&mut self, dev: &HidDevice, event_id: u8) -> Result<Vec<u8>, String> {
        self.exchange(dev, event_id, 0x01, &[])
    }

    pub(super) fn set(
        &mut self,
        dev: &HidDevice,
        event_id: u8,
        payload: &[u8],
    ) -> Result<Vec<u8>, String> {
        self.exchange(dev, event_id, 0x02, payload)
    }
}

pub(super) fn sony_battery(sony: &mut Sony, dev: &HidDevice) -> Result<BatteryReading, String> {
    let payload = sony.get(dev, 0x04)?;
    if payload.len() < 2 {
        return Err("BATTERY_INFO payload too short".to_string());
    }
    let percent = payload[1];
    if percent == 0xFF {
        return Err("Headset reports battery 0xFF (offline)".to_string());
    }
    if percent > 100 {
        return Err(format!("Invalid battery percent: {percent}"));
    }
    Ok(BatteryReading::new(i32::from(percent), payload[0] != 0))
}

fn sony_chatmix_level(balance: u8) -> i32 {
    map_range(i64::from(balance), 0, 90, 0, 128) as i32
}

pub(super) fn sony_chatmix(sony: &mut Sony, dev: &HidDevice) -> Result<i32, String> {
    let payload = sony.get(dev, 0x22)?;
    let balance = *payload
        .first()
        .ok_or("GAME_CHAT_MIX_BALANCE payload empty")?;
    if balance == 0xFF {
        return Err("Headset offline".to_string());
    }
    if balance > 90 {
        return Err(format!("Invalid balance: {balance}"));
    }
    Ok(sony_chatmix_level(balance))
}

pub(super) fn sony_set_mic_volume(sony: &mut Sony, dev: &HidDevice, volume: u8) -> Result<(), String> {
    let dev_level = map_range(i64::from(volume.min(128)), 0, 128, 0, 50) as u8;
    sony.set(dev, 0x24, &[0x00, dev_level, 0xFF]).map(|_| ())
}

pub(super) fn sony_set_anc(sony: &mut Sony, dev: &HidDevice, mode: u8) -> Result<(), String> {
    if mode > 2 {
        return Err("ANC mode must be 0 (off), 1 (ANC), or 2 (ambient sound)".to_string());
    }
    let current = sony.get(dev, 0x41)?;
    if current.len() < 4 {
        return Err("Sony INZONE: AMB_SETTING payload too short".to_string());
    }
    let payload = [mode, current[1], current[2], current[3]];
    sony.set(dev, 0x41, &payload).map(|_| ())
}

pub(super) fn sony_set_anc_startup_mode(
    sony: &mut Sony,
    dev: &HidDevice,
    mode: u8,
) -> Result<(), String> {
    if mode > 3 {
        return Err(
            "ANC startup mode must be 0 (off), 1 (ANC), 2 (ambient), or 3 (last)".to_string(),
        );
    }
    sony.set(dev, 0x43, &[mode]).map(|_| ())
}

pub(super) fn sony_set_anc_button_modes(
    sony: &mut Sony,
    dev: &HidDevice,
    modes: AncButtonModes,
) -> Result<(), String> {
    if !modes.off && !modes.anc && !modes.ambient {
        return Err("At least one ANC button mode must be enabled".to_string());
    }
    let payload = [
        u8::from(modes.off),
        u8::from(modes.anc),
        u8::from(modes.ambient),
    ];
    sony.set(dev, 0x42, &payload).map(|_| ())
}

pub(super) fn sony_set_bt_when_powered_on(
    sony: &mut Sony,
    dev: &HidDevice,
    enabled: bool,
) -> Result<(), String> {
    sony.set(dev, 0x63, &[u8::from(enabled)]).map(|_| ())
}

pub(super) fn sony_controls(dev: &HidDevice, is_h9_ii: bool) -> Option<HeadsetControls> {
    if !is_h9_ii {
        return None;
    }
    let mut sony = Sony::default();
    let mut readable_caps = Vec::new();
    let anc_mode = sony
        .get(dev, 0x41)
        .ok()
        .and_then(|p| p.first().copied())
        .filter(|m| *m <= 2);
    if anc_mode.is_some() {
        readable_caps.push("CAP_ANC".to_string());
    }
    let mic_attached = sony
        .get(dev, 0x8F)
        .ok()
        .and_then(|p| p.first().copied())
        .filter(|v| *v <= 1)
        .map(|removed| removed == 0);
    let mic_muted = sony
        .get(dev, 0x24)
        .ok()
        .and_then(|p| p.first().copied())
        .filter(|v| *v <= 1)
        .map(|v| v == 1);
    Some(HeadsetControls {
        readable_caps,
        anc_mode,
        mic_muted,
        mic_attached,
        ..Default::default()
    })
}

// Sony INZONE Buds: unsolicited reports, byte[1]=0x12, byte[2]=0x04.
const SONY_BUDS_BATTERY_TYPE: u8 = 0x12;
const SONY_BUDS_BATTERY_SUBTYPE: u8 = 0x04;

fn sony_buds_level(report: &[u8]) -> Option<i32> {
    if report.len() > 18
        && report[1] == SONY_BUDS_BATTERY_TYPE
        && report[2] == SONY_BUDS_BATTERY_SUBTYPE
    {
        return Some(i32::from(report[14].min(report[16])));
    }
    None
}

// Sony PULSE 3D: unsolicited status report 0xB0, only on change.
fn pulse3d_parse(report: &[u8]) -> Option<BatteryReading> {
    if report.len() < 8 || report[0] != 0xB0 {
        return None;
    }
    if report[4] & 0x08 == 0 {
        return Some(BatteryReading::unavailable());
    }
    let level = report[3];
    if level == 0x80 {
        return Some(BatteryReading {
            level: -1,
            status: "BATTERY_CHARGING",
            time_to_empty_min: None,
        });
    }
    if level <= 100 {
        return Some(BatteryReading::new(i32::from(level), false));
    }
    None
}

// ---------------------------------------------------------------------------
// Razer BlackShark V2 Pro (PlayStation): Airoha framing with CRC16-CCITT
// ---------------------------------------------------------------------------

const RAZER_REPORT_ID: u8 = 0x02;
const RAZER_FRAME_OUT: u8 = 0x80;
const RAZER_ACK_OK: u8 = 0x4F;
const RAZER_PAYLOAD_OFFSET: usize = 5;
const RAZER_TYPE_OTA: u8 = 0x06;
const RAZER_TYPE_LINK: u8 = 0x0E;
const RAZER_FRAME_CUSTOM: u8 = 0x08;

const RAZER_CALIBRATION: [(u8, u16); 11] = [
    (0, 3304),
    (10, 3683),
    (20, 3734),
    (30, 3766),
    (40, 3782),
    (50, 3809),
    (60, 3869),
    (70, 3929),
    (80, 3982),
    (90, 4074),
    (100, 4150),
];

static RAZER_SEQUENCE: AtomicU8 = AtomicU8::new(0);

fn razer_crc16(data: &[u8]) -> u16 {
    let mut crc: u16 = 0;
    for byte in data {
        crc ^= u16::from(*byte) << 8;
        for _ in 0..8 {
            crc = if crc & 0x8000 != 0 {
                (crc << 1) ^ 0x1021
            } else {
                crc << 1
            };
        }
    }
    crc
}

fn razer_frame(payload: &[u8]) -> [u8; 64] {
    let mut frame = [0u8; 64];
    let payload = &payload[..payload.len().min(64 - RAZER_PAYLOAD_OFFSET)];
    frame[0] = RAZER_REPORT_ID;
    frame[1] = RAZER_FRAME_OUT;
    frame[2] = payload.len() as u8;
    frame[RAZER_PAYLOAD_OFFSET..RAZER_PAYLOAD_OFFSET + payload.len()].copy_from_slice(payload);
    let crc = razer_crc16(&frame);
    frame[3] = (crc & 0xff) as u8;
    frame[4] = (crc >> 8) as u8;
    frame
}

fn razer_voltage_percent(voltage: u16) -> u8 {
    let first = RAZER_CALIBRATION[0];
    let last = RAZER_CALIBRATION[RAZER_CALIBRATION.len() - 1];
    if voltage <= first.1 {
        return first.0;
    }
    if voltage >= last.1 {
        return last.0;
    }
    for window in RAZER_CALIBRATION.windows(2) {
        let (p0, v0) = window[0];
        let (p1, v1) = window[1];
        if voltage <= v1 {
            return map_range(
                i64::from(voltage),
                i64::from(v0),
                i64::from(v1),
                i64::from(p0),
                i64::from(p1),
            ) as u8;
        }
    }
    last.0
}

/// Send one frame, wait for its ack, then for the matching reply.
///
/// `custom_id` is the customer-GET id, whose reply carries no sequence number.
fn razer_command(
    dev: &HidDevice,
    frame_type: u8,
    body: &[u8],
    timeout_ms: u64,
    custom_id: Option<u8>,
) -> Result<Vec<u8>, String> {
    let sequence = RAZER_SEQUENCE.fetch_add(1, Ordering::Relaxed) % 127 + 1;
    let expect = 0x80 | sequence;

    let mut payload = vec![0x50, 0x41, frame_type, sequence, (body.len() & 0xff) as u8];
    if frame_type == RAZER_TYPE_OTA {
        payload.push((body.len() >> 8) as u8);
    }
    payload.extend_from_slice(body);
    let frame = razer_frame(&payload);

    let mut ack = [0u8; 64];
    for copy in 0..3usize {
        if copy > 0 {
            sleep_ms(if copy == 1 { 20 } else { 60 });
        }
        write_ok(dev, &frame)?;
        ack = [0u8; 64];
        ack[0] = RAZER_REPORT_ID;
        let _ = read_input_report(dev, &mut ack);
        if ack[1] == RAZER_ACK_OK {
            break;
        }
    }
    if ack[1] != RAZER_ACK_OK {
        return Err(format!("Razer dongle rejected command 0x{frame_type:02x}"));
    }

    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    loop {
        let remaining = deadline.saturating_duration_since(Instant::now());
        if remaining.is_zero() {
            return Err(format!(
                "No reply from the Razer dongle to command 0x{frame_type:02x}"
            ));
        }
        let buf = match read_some(dev, 64, remaining.as_millis().max(1) as i32) {
            Ok(buf) => buf,
            Err(_) => {
                return Err(format!(
                    "No reply from the Razer dongle to command 0x{frame_type:02x}"
                ))
            }
        };
        if buf.len() < 2 {
            continue;
        }
        let end = buf.len().min(2 + buf[1] as usize);
        let is_ours = end > 14
            && buf[0] == RAZER_REPORT_ID
            && buf[2] == 0x50
            && buf[3] == 0x49
            && buf[4] == 0x01
            && buf[12] == frame_type
            && buf[13] == expect;
        if is_ours && custom_id.is_none() {
            return Ok(buf[14..end].to_vec());
        }
        if end == 16
            && buf[0] == RAZER_REPORT_ID
            && buf[2] == 0x50
            && buf[3] == 0x49
            && buf[4] == RAZER_FRAME_CUSTOM
            && buf[10] == 0x04
            && buf[11] == 0x00
            && buf[13] == 0x01
            && buf[14] == 0x01
        {
            if let Some(id) = custom_id {
                if buf[12] == id {
                    return Ok(vec![buf[12], buf[13], buf[14], buf[15]]);
                }
            }
        }
    }
}

fn razer_link_value(dev: &HidDevice, id: u8) -> Result<u8, String> {
    let mut reply = razer_command(dev, RAZER_TYPE_LINK, &[id], 300, None);
    if reply.is_err() {
        reply = razer_command(dev, RAZER_TYPE_LINK, &[id], 1500, None);
    }
    let data = reply?;
    if data.len() < 13 || data[0] != 0x00 || data[1] != 0x50 || data[2] != 0x49 || data[11] != id {
        return Err(format!("Unexpected reply to Razer link query 0x{id:02x}"));
    }
    Ok(data[12])
}

fn razer_set_mode(dev: &HidDevice, mode: u8) -> bool {
    match razer_command(dev, RAZER_TYPE_LINK, &[0xE1, mode], 1500, None) {
        Ok(reply) if !reply.is_empty() && reply[0] == 0 => {}
        _ => return false,
    }
    sleep_ms(300);
    // IOCTL "read max length", sent by the vendor updater after every switch.
    const READ_MAX_LENGTH: [u8; 13] = [
        0x25, 0x34, 0x12, 0x5A, 0x5A, 0x01, 0x00, 0x00, 0x00, 0xF0, 0x00, 0x00, 0x00,
    ];
    razer_command(dev, RAZER_TYPE_OTA, &READ_MAX_LENGTH, 2500, None).is_ok()
}

fn razer_is_mode(dev: &HidDevice, mode: u8) -> bool {
    matches!(razer_link_value(dev, 0xE0), Ok(current) if current == mode)
}

fn razer_restore_local(dev: &HidDevice) -> bool {
    if razer_is_mode(dev, 0x00) {
        return true;
    }
    for _ in 0..3 {
        let _ = razer_set_mode(dev, 0x00);
        if razer_is_mode(dev, 0x00) {
            return true;
        }
    }
    false
}

fn razer_voltage(dev: &HidDevice) -> Result<u16, String> {
    let mut last = Err("Headset rejected the battery request".to_string());
    for _ in 0..3 {
        let reply = match razer_command(dev, RAZER_TYPE_OTA, &[0x31], 1500, None) {
            Ok(reply) => reply,
            Err(error) => {
                last = Err(error);
                continue;
            }
        };
        if reply.len() < 3 || reply[0] != 0 {
            continue;
        }
        let millivolts = u16::from(reply[1]) | (u16::from(reply[2]) << 8);
        if !(2500..=4500).contains(&millivolts) {
            last = Err(format!("Implausible battery voltage {millivolts} mV"));
            continue;
        }
        return Ok(millivolts);
    }
    last
}

/// One full battery conversation: link status, remote-mode switch, voltage,
/// the headset's own charge state and percentage, then back to local mode.
///
/// Upstream caches the voltage for five minutes and serializes the conversation
/// between processes; this driver is polled from one process with a fresh handle,
/// so every call does the whole conversation and `hid_drain` drops stale replies
/// and notifications instead (the headset's own figures are read explicitly).
pub(super) fn razer_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    let link = razer_link_value(dev, 0xE6)?;
    if link & 0x08 == 0 {
        return Ok(BatteryReading::unavailable());
    }
    let mode = razer_link_value(dev, 0xE0)?;
    if mode > 1 {
        return Err(format!("Razer dongle is in unknown mode 0x{mode:02x}"));
    }

    let mut millivolts = None;
    let mut percent = None;
    let mut charging = false;
    if mode == 0x01 || (razer_set_mode(dev, 0x01) && razer_is_mode(dev, 0x01)) {
        millivolts = razer_voltage(dev).ok();
        if let Ok(reply) = razer_command(
            dev,
            RAZER_FRAME_CUSTOM,
            &[0x2A, 0x00, 0x00],
            500,
            Some(0x2A),
        ) {
            if reply.len() == 4 {
                charging = reply[3] == 0x01;
            }
        }
        if let Ok(reply) = razer_command(
            dev,
            RAZER_FRAME_CUSTOM,
            &[0x21, 0x00, 0x00],
            500,
            Some(0x21),
        ) {
            if reply.len() == 4 && reply[3] <= 100 {
                percent = Some(reply[3]);
            }
        }
    }

    // Local mode is the dongle's normal state and is restored even when the
    // read failed.
    if !razer_restore_local(dev) {
        return Err("Could not switch the Razer dongle back to local mode".to_string());
    }

    match (percent, millivolts) {
        (Some(level), _) => Ok(BatteryReading::new(i32::from(level), charging)),
        (None, Some(voltage)) => Ok(BatteryReading::new(
            i32::from(razer_voltage_percent(voltage)),
            charging,
        )),
        (None, None) => Err("No battery data from the Razer headset".to_string()),
    }
}

pub(super) fn pulse3d_battery(dev: &HidDevice) -> Option<Option<BatteryReading>> {
    let mut status = None;
    for _ in 0..64 {
        match read_some(dev, 64, 50) {
            Ok(report) => {
                if let Some(parsed) = pulse3d_parse(&report) {
                    status = Some(parsed);
                }
            }
            Err(_) => break,
        }
    }
    if status.is_none() {
        let deadline = Instant::now() + Duration::from_millis(1000);
        while Instant::now() < deadline {
            if let Ok(report) = read_some(dev, 64, 200) {
                if let Some(parsed) = pulse3d_parse(&report) {
                    status = Some(parsed);
                    break;
                }
            }
        }
    }
    status.map(Some)
}

pub(super) fn sony_buds_battery(dev: &HidDevice) -> Result<BatteryReading, String> {
    for _ in 0..45 {
        let report = match read_some(dev, 64, 100) {
            Ok(report) => report,
            Err(_) => continue,
        };
        if let Some(level) = sony_buds_level(&report) {
            return Ok(BatteryReading::new(level, false));
        }
    }
    Err("No battery report received within attempt limit".to_string())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builds_sony_inzone_battery_get_frame() {
        let frame = sony_command(0x41, 0x04, 0x01, 2, &[]);
        assert_eq!(
            &frame[..13],
            &[0x02, 0x0c, 0x01, 0x00, 0xfc, 0x08, 0x96, 0xc3, 0x41, 0x04, 0x01, 0x02, 0x00]
        );
        let sum: u32 = frame[6..=12].iter().map(|b| u32::from(*b)).sum();
        assert_eq!(frame[13], (sum & 0xff) as u8);

        let anc_btn = sony_command(0x41, 0x42, 0x02, 3, &[1, 1, 0]);
        assert_eq!(&anc_btn[8..16], &[0x41, 0x42, 0x02, 0x03, 0x00, 1, 1, 0]);
    }

    #[test]
    fn parses_sony_inzone_battery_event() {
        let mut frame = [0u8; 64];
        let payload = [0x01, 0x4b, 0x00];
        frame[0] = 0x02;
        frame[1] = 12 + payload.len() as u8;
        frame[2] = 0x04;
        frame[3] = 0xff;
        frame[5] = 0x00; // dummy byte of an EVENT frame
        frame[6] = 0x96;
        frame[7] = 0xc3;
        frame[8] = 0x14; // reply from RX to PC
        frame[9] = 0x04;
        frame[10] = 0x10;
        frame[11] = 0x02;
        frame[12] = 0x00;
        frame[13..16].copy_from_slice(&payload);
        let sum: u32 = frame[5..=15].iter().map(|b| u32::from(*b)).sum();
        frame[16] = (sum & 0xff) as u8;
        let (kind, decoded) = sony_parse_event(&frame, 0x04, 2).expect("valid event");
        assert_eq!(kind, 0x10);
        assert_eq!(decoded, payload);
        assert!(sony_parse_event(&frame, 0x04, 3).is_none());
    }

    #[test]
    fn maps_sony_chatmix() {
        assert_eq!(sony_chatmix_level(0), 0);
        assert_eq!(sony_chatmix_level(45), 64);
        assert_eq!(sony_chatmix_level(90), 128);
    }

    #[test]
    fn decodes_pulse_3d_status_reports() {
        let charging = pulse3d_parse(&[0xb0, 0, 0, 0x80, 0x08, 0, 0, 0]).expect("status");
        assert_eq!(charging.status, "BATTERY_CHARGING");
        let available = pulse3d_parse(&[0xb0, 0, 0, 60, 0x08, 0, 0, 0]).expect("status");
        assert_eq!(
            (available.level, available.status),
            (60, "BATTERY_AVAILABLE")
        );
        let disconnected = pulse3d_parse(&[0xb0, 0, 0, 60, 0x00, 0, 0, 0]).expect("status");
        assert_eq!(disconnected.status, "BATTERY_UNAVAILABLE");
        assert!(pulse3d_parse(&[0x11, 0, 0, 60, 0x08, 0, 0, 0]).is_none());
    }

    #[test]
    fn decodes_sony_buds_battery() {
        let mut report = [0u8; 64];
        report[1] = 0x12;
        report[2] = 0x04;
        report[14] = 45;
        report[16] = 30;
        report[18] = 80;
        assert_eq!(sony_buds_level(&report), Some(30));
        report[2] = 0x05;
        assert_eq!(sony_buds_level(&report), None);
    }

    #[test]
    fn builds_razer_frames_with_crc16() {
        let frame = razer_frame(&[0x50, 0x41, 0x0e, 0x01, 0x01, 0xe6]);
        assert_eq!(
            &frame[..10],
            &[0x02, 0x80, 0x06, 0x1a, 0x40, 0x50, 0x41, 0x0e, 0x01, 0x01]
        );
        assert_eq!(frame[0], 0x02);
        let mut zeroed = frame;
        zeroed[3] = 0;
        zeroed[4] = 0;
        assert_eq!(
            razer_crc16(&zeroed),
            u16::from_le_bytes([frame[3], frame[4]])
        );
        let battery = razer_frame(&[0x50, 0x41, 0x06, 0x06, 0x01, 0x00, 0x31]);
        assert_eq!(&battery[..7], &[0x02, 0x80, 0x07, 0xf6, 0x5d, 0x50, 0x41]);
        // Captured switch-to-remote request from the upstream test suite.
        let remote = razer_frame(&[0x50, 0x41, 0x0e, 0x03, 0x02, 0xe1, 0x01]);
        assert_eq!(
            &remote[..12],
            &[0x02, 0x80, 0x07, 0xbd, 0xbd, 0x50, 0x41, 0x0e, 0x03, 0x02, 0xe1, 0x01]
        );
    }

    #[test]
    fn interpolates_razer_battery_voltage() {
        assert_eq!(razer_voltage_percent(3304), 0);
        assert_eq!(razer_voltage_percent(3683), 10);
        assert_eq!(razer_voltage_percent(3900), 65);
        assert_eq!(razer_voltage_percent(4200), 100);
    }
}
