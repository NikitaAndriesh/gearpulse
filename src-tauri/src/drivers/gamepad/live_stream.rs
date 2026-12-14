//! On-demand gamepad live input streamer (zero idle cost).
//!
//! Spawns a single polling thread only while the user has a Gamepad panel open and
//! tears it down immediately on `stop_stream`, panel switch, or channel disconnect.

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex, OnceLock,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use tauri::ipc::Channel;

use super::{
    buttons, gamecontroller_db, playstation, switch_pro, xinput_win, GamepadFamily,
    GamepadInfo, GamepadInputFrame,
};
use crate::drivers::{hid_context, open_info};

struct ActiveStream {
    device_id: String,
    stop: Arc<AtomicBool>,
    handle: Option<JoinHandle<()>>,
}

static STREAM: OnceLock<Mutex<Option<ActiveStream>>> = OnceLock::new();

fn stream_slot() -> &'static Mutex<Option<ActiveStream>> {
    STREAM.get_or_init(|| Mutex::new(None))
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| u64::try_from(d.as_millis()).unwrap_or(u64::MAX))
        .unwrap_or(0)
}

pub fn stop_stream() {
    let prev = {
        let mut guard = stream_slot().lock().expect("gamepad stream lock poisoned");
        guard.take()
    };
    if let Some(mut active) = prev {
        active.stop.store(true, Ordering::SeqCst);
        if let Some(handle) = active.handle.take() {
            let _ = handle.join();
        }
    }
}

pub fn start_stream(device: GamepadInfo, channel: Channel<GamepadInputFrame>) -> Result<(), String> {
    stop_stream();

    let stop = Arc::new(AtomicBool::new(false));
    let stop_flag = Arc::clone(&stop);
    let device_id = device.id.clone();

    let handle = thread::Builder::new()
        .name(format!("gamepad-stream-{}", device.id))
        .spawn(move || {
            run_stream_loop(&device, &channel, &stop_flag);
        })
        .map_err(|e| format!("Failed to spawn gamepad input stream thread: {e}"))?;

    let mut guard = stream_slot().lock().expect("gamepad stream lock poisoned");
    *guard = Some(ActiveStream {
        device_id,
        stop,
        handle: Some(handle),
    });
    Ok(())
}

pub fn active_stream_device_id() -> Option<String> {
    stream_slot()
        .lock()
        .ok()
        .and_then(|g| g.as_ref().map(|s| s.device_id.clone()))
}

struct RateTracker {
    last_packet_at: Option<Instant>,
    hz_ema: f32,
}

impl RateTracker {
    fn new() -> Self {
        Self {
            last_packet_at: None,
            hz_ema: 0.0,
        }
    }

    fn record_change(&mut self, now: Instant) -> f32 {
        if let Some(prev) = self.last_packet_at {
            let dt = now.duration_since(prev).as_secs_f32();
            if dt > 0.0005 && dt < 0.5 {
                let inst = 1.0 / dt;
                self.hz_ema = if self.hz_ema == 0.0 {
                    inst
                } else {
                    self.hz_ema * 0.8 + inst * 0.2
                };
            }
        }
        self.last_packet_at = Some(now);
        self.hz_ema.clamp(0.0, 2000.0)
    }

    fn current(&self, now: Instant) -> f32 {
        if let Some(prev) = self.last_packet_at {
            if now.duration_since(prev) > Duration::from_millis(600) {
                return 0.0;
            }
        }
        self.hz_ema
    }
}

fn run_stream_loop(
    device: &GamepadInfo,
    channel: &Channel<GamepadInputFrame>,
    stop: &AtomicBool,
) {
    if let Some(slot) = device.xinput_slot {
        run_xinput_loop(device, slot, channel, stop);
        return;
    }
    if let Some(ref hid_path) = device.hid_path {
        run_hid_loop(device, hid_path, channel, stop);
    }
}

fn run_xinput_loop(
    device: &GamepadInfo,
    slot: u8,
    channel: &Channel<GamepadInputFrame>,
    stop: &AtomicBool,
) {
    let mut last_packet: Option<u32> = None;
    let mut last_emit = Instant::now() - Duration::from_secs(1);
    let mut rate = RateTracker::new();

    while !stop.load(Ordering::Relaxed) {
        let now = Instant::now();
        if let Some(sample) = xinput_win::read_xinput_slot(slot) {
            let changed = last_packet != Some(sample.packet_number);
            if changed {
                rate.record_change(now);
                last_packet = Some(sample.packet_number);
            }
            if changed || now.duration_since(last_emit) >= Duration::from_millis(33) {
                let frame = GamepadInputFrame {
                    device_id: device.id.clone(),
                    timestamp_ms: now_ms(),
                    polling_rate_hz: (rate.current(now) * 10.0).round() / 10.0,
                    buttons: sample.buttons,
                    left_stick: sample.left_stick,
                    right_stick: sample.right_stick,
                    left_trigger: sample.left_trigger,
                    right_trigger: sample.right_trigger,
                    gyro: None,
                    accel: None,
                    touchpad: None,
                    raw_source: "xinput".to_string(),
                };
                if channel.send(frame).is_err() {
                    break;
                }
                last_emit = now;
            }
        }
        thread::sleep(Duration::from_millis(8));
    }
}

fn run_hid_loop(
    device: &GamepadInfo,
    hid_path: &str,
    channel: &Channel<GamepadInputFrame>,
    stop: &AtomicBool,
) {
    let Ok(api) = hid_context::current() else {
        return;
    };
    let Some(info) = api
        .device_list()
        .find(|d| d.path().to_string_lossy() == hid_path)
        .cloned()
    else {
        return;
    };

    let is_switch = device.vendor_id == switch_pro::NINTENDO_VID
        && device.product_id == switch_pro::SWITCH_PRO_PID;
    if is_switch {
        let _ = switch_pro::enable_switch_pro_imu_and_full_mode(&api, hid_path);
    }

    let Ok(hid_dev) = open_info(&api, &info) else {
        return;
    };
    let is_bt = playstation::is_bluetooth_info(&info);
    let is_edge = device.family == GamepadFamily::DualSenseEdge
        || (device.vendor_id == playstation::SONY_VID
            && device.product_id == playstation::PID_DUALSENSE_EDGE);
    let is_ds4 = device.vendor_id == playstation::SONY_VID
        && playstation::is_ds4_pid(device.product_id);
    let is_ds5 = device.vendor_id == playstation::SONY_VID
        && playstation::is_dualsense_pid(device.product_id);

    let sdl_mapping = gamecontroller_db::lookup_by_vid_pid(device.vendor_id, device.product_id);

    let mut buf = [0u8; 128];
    let mut rate = RateTracker::new();
    let mut last_emit = Instant::now() - Duration::from_secs(1);

    while !stop.load(Ordering::Relaxed) {
        let read_res = hid_dev.read_timeout(&mut buf, 12);
        let now = Instant::now();
        match read_res {
            Ok(n) if n > 0 => {
                let pkt = &buf[..n.min(buf.len())];
                let hz = rate.record_change(now);
                let ts = now_ms();
                let frame = if is_ds5 {
                    playstation::decode_dualsense_input(&device.id, pkt, is_bt, is_edge, ts, hz)
                } else if is_ds4 {
                    playstation::decode_ds4_input(&device.id, pkt, is_bt, ts, hz)
                } else if is_switch {
                    switch_pro::decode_switch_pro_input(&device.id, pkt, ts, hz)
                } else {
                    decode_generic_hid_input(&device.id, pkt, sdl_mapping, ts, hz)
                };

                if let Some(frame) = frame {
                    if now.duration_since(last_emit) >= Duration::from_millis(8) {
                        if channel.send(frame).is_err() {
                            break;
                        }
                        last_emit = now;
                    }
                }
            }
            Ok(_) => {}
            Err(_) => {
                thread::sleep(Duration::from_millis(20));
            }
        }
    }
}

/// Best-effort generic DirectInput HID report parser paired with `SDL_GameControllerDB`.
/// Handles common 6..64-byte HID gamepads (4x 8-bit axes + hat nibble + 2 button bytes).
pub fn decode_generic_hid_input(
    device_id: &str,
    pkt: &[u8],
    mapping: Option<&gamecontroller_db::ControllerMapping>,
    timestamp_ms: u64,
    polling_rate_hz: f32,
) -> Option<GamepadInputFrame> {
    if pkt.len() < 6 {
        return None;
    }
    // Skip leading report ID byte if packet looks like numbered report (>8 bytes and byte 0 <= 0x10).
    let p = if pkt.len() >= 9 && pkt[0] <= 0x10 {
        &pkt[1..]
    } else {
        pkt
    };
    if p.len() < 6 {
        return None;
    }

    let norm_u8 = |b: u8| ((f32::from(b) - 127.5) / 127.5).clamp(-1.0, 1.0);
    let axes = [
        norm_u8(p[0]),
        norm_u8(p[1]),
        norm_u8(p[2]),
        norm_u8(p[3]),
        if p.len() > 6 { norm_u8(p[6]) } else { -1.0 },
        if p.len() > 7 { norm_u8(p[7]) } else { -1.0 },
    ];

    let hat_nibble = p[4] & 0x0F;
    let hat_mask: u8 = match hat_nibble {
        0 => 0x01,       // up
        1 => 0x01 | 0x02,
        2 => 0x02,       // right
        3 => 0x02 | 0x04,
        4 => 0x04,       // down
        5 => 0x04 | 0x08,
        6 => 0x08,       // left
        7 => 0x08 | 0x01,
        _ => 0,
    };

    let mut raw_btns = [false; 16];
    let btn_lo = p[4] >> 4;
    let btn_hi = p[5];
    for i in 0..4 {
        raw_btns[i] = (btn_lo & (1 << i)) != 0;
    }
    for i in 0..8 {
        raw_btns[4 + i] = (btn_hi & (1 << i)) != 0;
    }
    if p.len() > 6 {
        let extra = p[6];
        for i in 0..4 {
            raw_btns[12 + i] = (extra & (1 << i)) != 0;
        }
    }

    if let Some(m) = mapping {
        let (mask, left, right, lt, rt) =
            gamecontroller_db::apply_sdl_mapping(m, &raw_btns, &axes, hat_mask);
        return Some(GamepadInputFrame {
            device_id: device_id.to_string(),
            timestamp_ms,
            polling_rate_hz,
            buttons: mask,
            left_stick: left,
            right_stick: right,
            left_trigger: lt,
            right_trigger: rt,
            gyro: None,
            accel: None,
            touchpad: None,
            raw_source: "dinput_db".to_string(),
        });
    }

    let mut mask = 0u32;
    if raw_btns[0] {
        mask |= buttons::A;
    }
    if raw_btns[1] {
        mask |= buttons::B;
    }
    if raw_btns[2] {
        mask |= buttons::X;
    }
    if raw_btns[3] {
        mask |= buttons::Y;
    }
    if raw_btns[4] {
        mask |= buttons::LB;
    }
    if raw_btns[5] {
        mask |= buttons::RB;
    }
    if raw_btns[8] {
        mask |= buttons::BACK;
    }
    if raw_btns[9] {
        mask |= buttons::START;
    }
    if raw_btns[10] {
        mask |= buttons::LS;
    }
    if raw_btns[11] {
        mask |= buttons::RS;
    }
    if (hat_mask & 0x01) != 0 {
        mask |= buttons::DPAD_UP;
    }
    if (hat_mask & 0x02) != 0 {
        mask |= buttons::DPAD_RIGHT;
    }
    if (hat_mask & 0x04) != 0 {
        mask |= buttons::DPAD_DOWN;
    }
    if (hat_mask & 0x08) != 0 {
        mask |= buttons::DPAD_LEFT;
    }

    Some(GamepadInputFrame {
        device_id: device_id.to_string(),
        timestamp_ms,
        polling_rate_hz,
        buttons: mask,
        left_stick: [axes[0], -axes[1]],
        right_stick: [axes[2], -axes[3]],
        left_trigger: if raw_btns[6] { 1.0 } else { 0.0 },
        right_trigger: if raw_btns[7] { 1.0 } else { 0.0 },
        gyro: None,
        accel: None,
        touchpad: None,
        raw_source: "dinput_db".to_string(),
    })
}
