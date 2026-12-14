//! Dedicated fixed-rate remap worker thread.
//!
//! Reads physical controller input (XInput or raw HID), applies the active
//! [`RemapProfile`] via [`RemapEngineState`], updates the virtual controller,
//! and cleanly unplugs the virtual controller on stop or drop.

use super::devices::RemapDeviceCandidate;
use super::mapper::{
    button_bit, decode_ds4_report, decode_dualsense_report, RawControllerInput, RemapEngineState,
};
use super::profile::{LogicalButton, RemapProfile};
use super::virtual_pad::{VigemVirtualPad, VirtualPadBackend};
use std::sync::{
    atomic::{AtomicBool, AtomicU64, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

/// Live telemetry exposed to the frontend status card.
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EngineTelemetry {
    pub active_device_name: Option<String>,
    pub frames_sent: u64,
    pub poll_rate_hz: u16,
    pub last_error: Option<String>,
}

/// Abstract input source so the remap loop can be tested without real USB/XInput hardware.
pub trait PhysicalInputSource: Send {
    fn name(&self) -> &str;
    fn read_input(&mut self) -> Result<Option<RawControllerInput>, String>;
}

/// Windows XInput / HID input reader for the selected physical gamepad.
#[cfg(windows)]
pub struct WinPhysicalInputSource {
    label: String,
    kind: WinSourceKind,
    last_input: RawControllerInput,
}

#[cfg(windows)]
enum WinSourceKind {
    XInput {
        slot: u8,
        get_state: unsafe extern "system" fn(u32, *mut windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE) -> u32,
    },
    Hid {
        dev: hidapi::HidDevice,
        family: String,
    },
}

#[cfg(windows)]
// SAFETY: WinPhysicalInputSource is constructed on demand and moved once into the worker thread.
unsafe impl Send for WinPhysicalInputSource {}

#[cfg(windows)]
impl WinPhysicalInputSource {
    pub fn open(candidate: &RemapDeviceCandidate) -> Result<Self, String> {
        if let Some(slot) = candidate.xinput_slot {
            let get_state = load_xinput_fn()?;
            return Ok(Self {
                label: candidate.name.clone(),
                kind: WinSourceKind::XInput { slot, get_state },
                last_input: RawControllerInput::default(),
            });
        }

        if let Some(path) = &candidate.hid_path {
            let api = crate::drivers::hid_context::current()?;
            let c_path = std::ffi::CString::new(path.as_str())
                .map_err(|_| "HID device path contains interior NUL byte".to_string())?;
            let dev = api
                .open_path(&c_path)
                .map_err(|e| format!("Could not open HID device {}: {e}", candidate.name))?;
            let _ = dev.set_blocking_mode(false);
            return Ok(Self {
                label: candidate.name.clone(),
                kind: WinSourceKind::Hid {
                    dev,
                    family: candidate.family_hint.clone(),
                },
                last_input: RawControllerInput::default(),
            });
        }

        Err(format!(
            "Selected device '{}' has neither a HID path nor an XInput slot.",
            candidate.name
        ))
    }
}

#[cfg(windows)]
impl PhysicalInputSource for WinPhysicalInputSource {
    fn name(&self) -> &str {
        &self.label
    }

    fn read_input(&mut self) -> Result<Option<RawControllerInput>, String> {
        match &mut self.kind {
            WinSourceKind::XInput { slot, get_state } => {
                let mut st: windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE =
                    unsafe { std::mem::zeroed() };
                let rc = unsafe { get_state(*slot as u32, &mut st) };
                if rc != 0 {
                    return Err(format!("XInput slot {} disconnected (error {rc})", *slot + 1));
                }
                let gp = st.Gamepad;
                Ok(Some(decode_xinput_gamepad(
                    gp.wButtons,
                    gp.bLeftTrigger,
                    gp.bRightTrigger,
                    gp.sThumbLX,
                    gp.sThumbLY,
                    gp.sThumbRX,
                    gp.sThumbRY,
                )))
            }
            WinSourceKind::Hid { dev, family } => {
                let mut buf = [0u8; 96];
                let mut latest: Option<RawControllerInput> = None;
                // Drain queued packets to keep latency minimal.
                for _ in 0..8 {
                    match dev.read(&mut buf) {
                        Ok(n) if n > 0 => {
                            let pkt = &buf[..n];
                            let parsed = match family.as_str() {
                                "dualshock4" => decode_ds4_report(pkt),
                                "dualsense" => decode_dualsense_report(pkt),
                                _ => decode_generic_hid_report(pkt),
                            };
                            if let Some(inp) = parsed {
                                latest = Some(inp);
                            }
                        }
                        Ok(_) => break,
                        Err(e) => return Err(format!("HID read failed: {e}")),
                    }
                }
                if let Some(inp) = latest {
                    self.last_input = inp;
                    Ok(Some(inp))
                } else {
                    Ok(Some(self.last_input))
                }
            }
        }
    }
}

#[cfg(windows)]
fn load_xinput_fn() -> Result<
    unsafe extern "system" fn(u32, *mut windows_sys::Win32::UI::Input::XboxController::XINPUT_STATE) -> u32,
    String,
> {
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
    let dll: Vec<u16> = "xinput1_4.dll"
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        let module = LoadLibraryW(dll.as_ptr());
        if module.is_null() {
            return Err("Could not load xinput1_4.dll".into());
        }
        let proc = GetProcAddress(module, b"XInputGetState\0".as_ptr())
            .ok_or_else(|| "XInputGetState missing in xinput1_4.dll".to_string())?;
        Ok(std::mem::transmute(proc))
    }
}

pub fn decode_xinput_gamepad(
    w_buttons: u16,
    lt: u8,
    rt: u8,
    lx: i16,
    ly: i16,
    rx: i16,
    ry: i16,
) -> RawControllerInput {
    let mut buttons = 0u32;
    if w_buttons & 0x0001 != 0 { buttons |= button_bit(LogicalButton::DpadUp); }
    if w_buttons & 0x0002 != 0 { buttons |= button_bit(LogicalButton::DpadDown); }
    if w_buttons & 0x0004 != 0 { buttons |= button_bit(LogicalButton::DpadLeft); }
    if w_buttons & 0x0008 != 0 { buttons |= button_bit(LogicalButton::DpadRight); }
    if w_buttons & 0x0010 != 0 { buttons |= button_bit(LogicalButton::Start); }
    if w_buttons & 0x0020 != 0 { buttons |= button_bit(LogicalButton::Select); }
    if w_buttons & 0x0040 != 0 { buttons |= button_bit(LogicalButton::L3); }
    if w_buttons & 0x0080 != 0 { buttons |= button_bit(LogicalButton::R3); }
    if w_buttons & 0x0100 != 0 { buttons |= button_bit(LogicalButton::L1); }
    if w_buttons & 0x0200 != 0 { buttons |= button_bit(LogicalButton::R1); }
    if w_buttons & 0x0400 != 0 { buttons |= button_bit(LogicalButton::Home); }
    if w_buttons & 0x1000 != 0 { buttons |= button_bit(LogicalButton::South); }
    if w_buttons & 0x2000 != 0 { buttons |= button_bit(LogicalButton::East); }
    if w_buttons & 0x4000 != 0 { buttons |= button_bit(LogicalButton::West); }
    if w_buttons & 0x8000 != 0 { buttons |= button_bit(LogicalButton::North); }

    let norm_i16 = |v: i16| -> f32 {
        if v >= 0 {
            v as f32 / 32767.0
        } else {
            v as f32 / 32768.0
        }
    };

    RawControllerInput {
        buttons,
        lx: norm_i16(lx),
        ly: norm_i16(ly),
        rx: norm_i16(rx),
        ry: norm_i16(ry),
        lt: lt as f32 / 255.0,
        rt: rt as f32 / 255.0,
        gyro_pitch_dps: 0.0,
        gyro_yaw_dps: 0.0,
    }
}

/// Best-effort fallback decoder for standard 10+ byte HID gamepads (e.g. Switch Pro / DInput).
pub fn decode_generic_hid_report(buf: &[u8]) -> Option<RawControllerInput> {
    if buf.first() == Some(&0x30) && buf.len() >= 12 {
        // Switch Pro input report 0x30
        let b_right = buf[3];
        let b_shared = buf[4];
        let b_left = buf[5];
        let mut buttons = 0u32;
        if b_right & 0x01 != 0 { buttons |= button_bit(LogicalButton::North); } // Y
        if b_right & 0x02 != 0 { buttons |= button_bit(LogicalButton::West); } // X
        if b_right & 0x04 != 0 { buttons |= button_bit(LogicalButton::East); } // B
        if b_right & 0x08 != 0 { buttons |= button_bit(LogicalButton::South); } // A
        if b_right & 0x40 != 0 { buttons |= button_bit(LogicalButton::R1); }
        if b_shared & 0x01 != 0 { buttons |= button_bit(LogicalButton::Select); }
        if b_shared & 0x02 != 0 { buttons |= button_bit(LogicalButton::Start); }
        if b_shared & 0x04 != 0 { buttons |= button_bit(LogicalButton::R3); }
        if b_shared & 0x08 != 0 { buttons |= button_bit(LogicalButton::L3); }
        if b_shared & 0x10 != 0 { buttons |= button_bit(LogicalButton::Home); }
        if b_left & 0x01 != 0 { buttons |= button_bit(LogicalButton::DpadDown); }
        if b_left & 0x02 != 0 { buttons |= button_bit(LogicalButton::DpadUp); }
        if b_left & 0x04 != 0 { buttons |= button_bit(LogicalButton::DpadRight); }
        if b_left & 0x08 != 0 { buttons |= button_bit(LogicalButton::DpadLeft); }
        if b_left & 0x40 != 0 { buttons |= button_bit(LogicalButton::L1); }

        let lt = if b_left & 0x80 != 0 { 1.0 } else { 0.0 };
        let rt = if b_right & 0x80 != 0 { 1.0 } else { 0.0 };

        let lx_raw = (buf[6] as u16) | (((buf[7] & 0x0f) as u16) << 8);
        let ly_raw = ((buf[7] >> 4) as u16) | ((buf[8] as u16) << 4);
        let rx_raw = (buf[9] as u16) | (((buf[10] & 0x0f) as u16) << 8);
        let ry_raw = ((buf[10] >> 4) as u16) | ((buf[11] as u16) << 4);
        let norm12 = |v: u16| -> f32 { ((v as f32 - 2048.0) / 1600.0).clamp(-1.0, 1.0) };

        let (gyro_pitch_dps, gyro_yaw_dps) = if buf.len() >= 25 {
            let gp = i16::from_le_bytes([buf[19], buf[20]]) as f32 * 0.07;
            let gy = i16::from_le_bytes([buf[23], buf[24]]) as f32 * 0.07;
            (gp, -gy)
        } else {
            (0.0, 0.0)
        };

        return Some(RawControllerInput {
            buttons,
            lx: norm12(lx_raw),
            ly: norm12(ly_raw),
            rx: norm12(rx_raw),
            ry: norm12(ry_raw),
            lt,
            rt,
            gyro_pitch_dps,
            gyro_yaw_dps,
        });
    }

    if buf.len() >= 8 {
        let lx = (buf[1] as f32 - 127.5) / 127.5;
        let ly = -((buf[2] as f32 - 127.5) / 127.5);
        let rx = (buf[3] as f32 - 127.5) / 127.5;
        let ry = -((buf[4] as f32 - 127.5) / 127.5);
        let b0 = buf[5];
        let b1 = buf[6];
        let mut buttons = 0u32;
        if b0 & 0x10 != 0 { buttons |= button_bit(LogicalButton::West); }
        if b0 & 0x20 != 0 { buttons |= button_bit(LogicalButton::South); }
        if b0 & 0x40 != 0 { buttons |= button_bit(LogicalButton::East); }
        if b0 & 0x80 != 0 { buttons |= button_bit(LogicalButton::North); }
        if b1 & 0x01 != 0 { buttons |= button_bit(LogicalButton::L1); }
        if b1 & 0x02 != 0 { buttons |= button_bit(LogicalButton::R1); }
        if b1 & 0x10 != 0 { buttons |= button_bit(LogicalButton::Select); }
        if b1 & 0x20 != 0 { buttons |= button_bit(LogicalButton::Start); }
        return Some(RawControllerInput {
            buttons,
            lx: lx.clamp(-1.0, 1.0),
            ly: ly.clamp(-1.0, 1.0),
            rx: rx.clamp(-1.0, 1.0),
            ry: ry.clamp(-1.0, 1.0),
            lt: if b1 & 0x04 != 0 { 1.0 } else { 0.0 },
            rt: if b1 & 0x08 != 0 { 1.0 } else { 0.0 },
            gyro_pitch_dps: 0.0,
            gyro_yaw_dps: 0.0,
        });
    }

    None
}

#[cfg(windows)]
fn send_mouse_delta(dx: i32, dy: i32) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
        SendInput, INPUT, INPUT_0, INPUT_MOUSE, MOUSEEVENTF_MOVE, MOUSEINPUT,
    };
    if dx == 0 && dy == 0 {
        return;
    }
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: 0,
                dwFlags: MOUSEEVENTF_MOVE,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    unsafe {
        SendInput(1, &input, std::mem::size_of::<INPUT>() as i32);
    }
}

#[cfg(not(windows))]
fn send_mouse_delta(_dx: i32, _dy: i32) {}

/// Running background remap thread handle. Stopping or dropping guarantees virtual pad unplug.
pub struct RemapWorker {
    stop_flag: Arc<AtomicBool>,
    profile_slot: Arc<Mutex<RemapProfile>>,
    frames_sent: Arc<AtomicU64>,
    last_error: Arc<Mutex<Option<String>>>,
    device_name: String,
    join: Option<JoinHandle<()>>,
}

impl RemapWorker {
    pub fn start(
        candidate: &RemapDeviceCandidate,
        profile: RemapProfile,
    ) -> Result<Self, String> {
        #[cfg(windows)]
        {
            let source = Box::new(WinPhysicalInputSource::open(candidate)?);
            let pad = Box::new(VigemVirtualPad::new());
            Self::start_with_backends(source, pad, profile)
        }
        #[cfg(not(windows))]
        {
            let _ = (candidate, profile);
            Err("Virtual gamepad remap is only supported on Windows.".into())
        }
    }

    pub fn start_with_backends(
        mut source: Box<dyn PhysicalInputSource>,
        mut pad: Box<dyn VirtualPadBackend>,
        profile: RemapProfile,
    ) -> Result<Self, String> {
        pad.plugin_and_wait(profile.target)?;

        let stop_flag = Arc::new(AtomicBool::new(false));
        let stop_clone = stop_flag.clone();
        let profile_slot = Arc::new(Mutex::new(profile.clone()));
        let profile_clone = profile_slot.clone();
        let frames_sent = Arc::new(AtomicU64::new(0));
        let frames_clone = frames_sent.clone();
        let last_error = Arc::new(Mutex::new(None));
        let err_clone = last_error.clone();
        let device_name = source.name().to_string();

        let join = thread::Builder::new()
            .name("gearpulse-gamepad-remap".into())
            .spawn(move || {
                struct UnplugGuard(Box<dyn VirtualPadBackend>);
                impl Drop for UnplugGuard {
                    fn drop(&mut self) {
                        let _ = self.0.unplug();
                    }
                }

                let mut guard = UnplugGuard(pad);
                let mut engine = RemapEngineState::default();
                let mut prev_tick = Instant::now();
                let mut current_target = profile.target;

                while !stop_clone.load(Ordering::Relaxed) {
                    let active_profile = profile_clone
                        .lock()
                        .unwrap_or_else(|p| p.into_inner())
                        .clone();

                    if active_profile.target != current_target {
                        if let Err(err) = guard.0.plugin_and_wait(active_profile.target) {
                            *err_clone.lock().unwrap_or_else(|p| p.into_inner()) = Some(err);
                            break;
                        }
                        current_target = active_profile.target;
                    }

                    let now = Instant::now();
                    let dt_sec = now.duration_since(prev_tick).as_secs_f32();
                    prev_tick = now;

                    match source.read_input() {
                        Ok(Some(raw)) => {
                            let frame = engine.process_frame(&raw, &active_profile, dt_sec);
                            if let Err(err) = guard.0.update(frame.report) {
                                *err_clone.lock().unwrap_or_else(|p| p.into_inner()) = Some(err);
                                break;
                            }
                            if frame.mouse_dx != 0 || frame.mouse_dy != 0 {
                                send_mouse_delta(frame.mouse_dx, frame.mouse_dy);
                            }
                            frames_clone.fetch_add(1, Ordering::Relaxed);
                        }
                        Ok(None) => {}
                        Err(err) => {
                            *err_clone.lock().unwrap_or_else(|p| p.into_inner()) = Some(err);
                            break;
                        }
                    }

                    let tick = Duration::from_micros(
                        (1_000_000u64 / active_profile.poll_rate_hz.clamp(60, 500) as u64).max(1000),
                    );
                    thread::sleep(tick);
                }
            })
            .map_err(|e| format!("Failed to spawn gamepad remap thread: {e}"))?;

        Ok(Self {
            stop_flag,
            profile_slot,
            frames_sent,
            last_error,
            device_name,
            join: Some(join),
        })
    }

    pub fn update_profile(&self, profile: RemapProfile) {
        *self.profile_slot.lock().unwrap_or_else(|p| p.into_inner()) = profile;
    }

    pub fn telemetry(&self) -> EngineTelemetry {
        let hz = self
            .profile_slot
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .poll_rate_hz;
        EngineTelemetry {
            active_device_name: Some(self.device_name.clone()),
            frames_sent: self.frames_sent.load(Ordering::Relaxed),
            poll_rate_hz: hz,
            last_error: self
                .last_error
                .lock()
                .unwrap_or_else(|p| p.into_inner())
                .clone(),
        }
    }

    pub fn is_running(&self) -> bool {
        self.join
            .as_ref()
            .is_some_and(|h| !h.is_finished())
    }

    pub fn stop(&mut self) {
        self.stop_flag.store(true, Ordering::SeqCst);
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for RemapWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drivers::gamepad_remap::virtual_pad::tests::{MockPadLog, MockVirtualPad};

    struct MockInputSource;
    impl PhysicalInputSource for MockInputSource {
        fn name(&self) -> &str {
            "Mock Pad"
        }
        fn read_input(&mut self) -> Result<Option<RawControllerInput>, String> {
            Ok(Some(RawControllerInput {
                buttons: button_bit(LogicalButton::South),
                ..Default::default()
            }))
        }
    }

    #[test]
    fn worker_loop_updates_virtual_pad_and_unplugs_on_stop() {
        let log = Arc::new(Mutex::new(MockPadLog::default()));
        let mut worker = RemapWorker::start_with_backends(
            Box::new(MockInputSource),
            Box::new(MockVirtualPad::new(log.clone())),
            RemapProfile::default(),
        )
        .unwrap();

        thread::sleep(Duration::from_millis(35));
        worker.stop();

        let snap = log.lock().unwrap();
        assert_eq!(snap.plugged.len(), 1);
        assert!(!snap.updates.is_empty());
        assert_eq!(snap.unplugged_count, 1);
    }
}
