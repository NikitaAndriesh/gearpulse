//! Windows-specific Raw Input, low-level keyboard hook, foreground app watcher,
//! and `SendInput` backend.
//!
//! Zero kernel drivers are used. Injected keystrokes carry `GEARPULSE_INJECTED_TAG`
//! in `dwExtraInfo` so the `WH_KEYBOARD_LL` callback never re-processes its own output.

use serde::{Deserialize, Serialize};

use super::config::KillShortcut;
use super::keycodes::{
    default_scan_code, is_alt_vk, is_ctrl_vk, is_shift_vk, vk_name, VK_ESCAPE,
};

/// Distinct tag placed in `KEYBDINPUT::dwExtraInfo` / `MOUSEINPUT::dwExtraInfo` for all
/// synthetic events emitted by GearPulse. Ignored by hooks to prevent feedback loops.
pub const GEARPULSE_INJECTED_TAG: usize = 0x4750_524D_5055_4C53u64 as usize;

pub const CAPTURE_IDLE_TIMEOUT_MS: u64 = 60_000;
pub const CAPTURE_MAX_TOTAL_MS: u64 = 300_000;
pub const CAPTURE_ESC_HOLD_MS: u64 = 2_000;

/// Returns `true` when a low-level hook event was injected by GearPulse itself.
pub const fn should_ignore_injected(extra_info: usize) -> bool {
    extra_info == GEARPULSE_INJECTED_TAG
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RawKeyboardInfo {
    pub handle: String,
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub vid_pid: Option<String>,
    pub transport: String,
    pub interface_path: String,
    pub container_id: Option<String>,
    pub key_usages: Vec<u16>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RawMouseInfo {
    pub handle: String,
    pub name: String,
    pub vid: Option<u16>,
    pub pid: Option<u16>,
    pub vid_pid: Option<String>,
    pub transport: String,
    pub interface_path: String,
    pub container_id: Option<String>,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct CaptureAllConfig {
    pub enabled: bool,
    pub selected_handle: Option<String>,
    pub selected_name: Option<String>,
    pub selected_vid_pid: Option<String>,
    pub single_physical_keyboard: bool,
    pub record_mouse: bool,
}

#[derive(Clone, Copy, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum CaptureStopReason {
    EscHold,
    IdleTimeout,
    MaxDuration,
    KillShortcut,
    UserStop,
    WindowClosed,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CaptureStoppedPayload {
    pub reason: CaptureStopReason,
}

/// Pure safety timer and Esc-hold tracker for "capture all keys" mode.
#[derive(Clone, Debug, Default)]
pub struct CaptureSafetyState {
    pub active: bool,
    pub started_ms: u64,
    pub last_activity_ms: u64,
    pub esc_down_since_ms: Option<u64>,
    pub kill_shortcut: KillShortcut,
    ctrl: bool,
    alt: bool,
    shift: bool,
}

impl CaptureSafetyState {
    pub fn start(&mut self, now_ms: u64, kill_shortcut: KillShortcut) {
        self.active = true;
        self.started_ms = now_ms;
        self.last_activity_ms = now_ms;
        self.esc_down_since_ms = None;
        self.kill_shortcut = kill_shortcut;
        self.ctrl = false;
        self.alt = false;
        self.shift = false;
    }

    pub fn stop(&mut self) {
        self.active = false;
        self.esc_down_since_ms = None;
        self.ctrl = false;
        self.alt = false;
        self.shift = false;
    }

    pub fn on_key(&mut self, vk: u16, is_down: bool, now_ms: u64) -> Option<CaptureStopReason> {
        if !self.active {
            return None;
        }
        if is_ctrl_vk(vk) {
            self.ctrl = is_down;
        } else if is_alt_vk(vk) {
            self.alt = is_down;
        } else if is_shift_vk(vk) {
            self.shift = is_down;
        }
        self.last_activity_ms = now_ms;

        if is_down && self.kill_shortcut.vk != 0 && vk == self.kill_shortcut.vk {
            let matches = (!self.kill_shortcut.ctrl || self.ctrl)
                && (!self.kill_shortcut.alt || self.alt)
                && (!self.kill_shortcut.shift || self.shift);
            if matches {
                self.stop();
                return Some(CaptureStopReason::KillShortcut);
            }
        }

        if vk == VK_ESCAPE {
            if is_down {
                let since = *self.esc_down_since_ms.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) >= CAPTURE_ESC_HOLD_MS {
                    self.stop();
                    return Some(CaptureStopReason::EscHold);
                }
            } else {
                self.esc_down_since_ms = None;
            }
        }

        self.check_timers(now_ms)
    }

    pub fn check_timers(&mut self, now_ms: u64) -> Option<CaptureStopReason> {
        if !self.active {
            return None;
        }
        if let Some(since) = self.esc_down_since_ms {
            if now_ms.saturating_sub(since) >= CAPTURE_ESC_HOLD_MS {
                self.stop();
                return Some(CaptureStopReason::EscHold);
            }
        }
        if now_ms.saturating_sub(self.started_ms) >= CAPTURE_MAX_TOTAL_MS {
            self.stop();
            return Some(CaptureStopReason::MaxDuration);
        }
        if now_ms.saturating_sub(self.last_activity_ms) >= CAPTURE_IDLE_TIMEOUT_MS {
            self.stop();
            return Some(CaptureStopReason::IdleTimeout);
        }
        None
    }
}

/// Attributes a swallowed `WH_KEYBOARD_LL` event to the selected keyboard (if sole physical),
/// the last Raw Input keyboard seen, or `"unknown"`.
pub fn attribute_capture_device(
    cfg: &CaptureAllConfig,
    last_seen: Option<&(String, String, Option<String>)>,
) -> (String, String, Option<String>) {
    if cfg.single_physical_keyboard {
        if let Some(handle) = cfg.selected_handle.as_ref().filter(|h| !h.is_empty()) {
            let name = cfg
                .selected_name
                .clone()
                .filter(|n| !n.is_empty())
                .unwrap_or_else(|| "Keyboard".to_string());
            return (handle.clone(), name, cfg.selected_vid_pid.clone());
        }
    }
    if let Some((handle, name, vid_pid)) = last_seen {
        return (handle.clone(), name.clone(), vid_pid.clone());
    }
    ("unknown".to_string(), "Unknown".to_string(), None)
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RawKeyEventPayload {
    pub seq: u64,
    pub timestamp_us: u64,
    pub vk: u16,
    pub scan_code: u16,
    pub full_scan_code: u32,
    pub extended: bool,
    pub is_down: bool,
    pub is_repeat: bool,
    pub key_name: String,
    pub device_handle: String,
    pub device_name: String,
    pub vid_pid: Option<String>,
}

/// Parses `(vid, pid, transport)` from a Windows Raw Input `RIDI_DEVICENAME` path.
pub fn parse_raw_device_identity(path: &str) -> (Option<u16>, Option<u16>, &'static str) {
    let upper = path.to_ascii_uppercase();
    let transport = if upper.contains("BTHLE") || upper.contains("00001812-") || upper.contains("00001124-") || upper.contains("BTHENUM") {
        "Bluetooth"
    } else if upper.contains("ACPI#") || upper.contains("PNP0303") {
        "PS/2"
    } else if upper.contains("RDP_KBD") {
        "Virtual"
    } else if upper.contains("HID#") || upper.contains("USB") {
        "USB / HID"
    } else {
        "HID"
    };

    let vid = extract_hex_tag(&upper, "VID_")
        .or_else(|| extract_hex_tag(&upper, "VID&"));
    let pid = extract_hex_tag(&upper, "PID_")
        .or_else(|| extract_hex_tag(&upper, "PID&"));

    (vid, pid, transport)
}

fn extract_hex_tag(upper: &str, prefix: &str) -> Option<u16> {
    let idx = upper.find(prefix)?;
    let rest = &upper[idx + prefix.len()..];
    let hex: String = rest
        .chars()
        .take_while(|c| c.is_ascii_hexdigit())
        .collect();
    if hex.len() < 4 {
        return None;
    }
    // Bluetooth HID uses 6- or 8-digit prefixes like `VID&0002046D` where the
    // trailing 4 hex digits are the assigned 16-bit Vendor ID.
    let tail = &hex[hex.len() - 4..];
    u16::from_str_radix(tail, 16).ok()
}

pub fn format_vid_pid(vid: Option<u16>, pid: Option<u16>) -> Option<String> {
    match (vid, pid) {
        (Some(v), Some(p)) => Some(format!("{v:04X}:{p:04X}")),
        _ => None,
    }
}

pub fn compute_full_scan_code(make_code: u16, flags: u16) -> (u16, bool, u32) {
    const RI_KEY_E0: u16 = 0x02;
    const RI_KEY_E1: u16 = 0x04;
    let e0 = (flags & RI_KEY_E0) != 0;
    let e1 = (flags & RI_KEY_E1) != 0;
    let extended = e0 || e1;
    let full = if e1 {
        0xE100 | u32::from(make_code)
    } else if e0 {
        0xE000 | u32::from(make_code)
    } else {
        u32::from(make_code)
    };
    let sc = if make_code == 0 {
        default_scan_code(0).0
    } else {
        make_code
    };
    (sc, extended, full)
}

#[allow(dead_code)]
pub fn fallback_key_name(vk: u16, scan_code: u16, extended: bool) -> String {
    let name = vk_name(vk);
    if !name.starts_with("VK_") {
        return name;
    }
    let _ = (scan_code, extended);
    name
}

#[cfg(windows)]
pub mod imp {
    use std::{
        collections::{HashMap, HashSet},
        ffi::c_void,
        mem::{size_of, zeroed},
        ptr,
        sync::{
            atomic::{AtomicBool, Ordering},
            mpsc, Arc, Mutex,
        },
        thread::{self, JoinHandle},
        time::{Duration, Instant},
    };

    use tauri::{AppHandle, Emitter};
    use windows_sys::Win32::{
        Foundation::{CloseHandle, HWND, LPARAM, LRESULT, WPARAM},
        System::{
            LibraryLoader::GetModuleHandleW,
            Threading::{
                GetCurrentThread, GetCurrentThreadId, OpenProcess, QueryFullProcessImageNameW,
                SetThreadPriority, PROCESS_QUERY_LIMITED_INFORMATION, THREAD_PRIORITY_HIGHEST,
            },
        },
        UI::{
            Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK},
            Input::{
                GetRawInputData, GetRawInputDeviceInfoW, GetRawInputDeviceList,
                RegisterRawInputDevices, HRAWINPUT, RAWINPUT, RAWINPUTDEVICE, RAWINPUTDEVICELIST,
                RAWINPUTHEADER, RIDEV_DEVNOTIFY, RIDEV_INPUTSINK, RIDEV_REMOVE, RIDI_DEVICENAME,
                RID_INPUT, RIM_TYPEKEYBOARD, RIM_TYPEMOUSE,
            },
            Input::KeyboardAndMouse::{
                GetKeyNameTextW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE,
                KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, KEYEVENTF_UNICODE, MOUSEINPUT,
            },
            WindowsAndMessaging::{
                CallNextHookEx, CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW,
                GetMessageW, GetWindowThreadProcessId, KillTimer, PeekMessageW, PostThreadMessageW,
                RegisterClassExW, SetTimer, SetWindowsHookExW, TranslateMessage,
                UnhookWindowsHookEx, EVENT_SYSTEM_FOREGROUND, HC_ACTION, HHOOK, HWND_MESSAGE,
                KBDLLHOOKSTRUCT, LLKHF_EXTENDED, LLKHF_UP, MSG, MSLLHOOKSTRUCT, PM_NOREMOVE,
                WH_KEYBOARD_LL, WH_MOUSE_LL, WINEVENT_OUTOFCONTEXT, WM_INPUT,
                WM_INPUT_DEVICE_CHANGE, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
                WM_TIMER, WNDCLASSEXW,
            },
        },
    };

    use super::{
        attribute_capture_device, compute_full_scan_code, format_vid_pid,
        parse_raw_device_identity, should_ignore_injected, CaptureAllConfig, CaptureSafetyState,
        CaptureStopReason, CaptureStoppedPayload, RawKeyEventPayload, RawKeyboardInfo,
        RawMouseInfo, GEARPULSE_INJECTED_TAG,
    };
    use crate::input_remap::{
        config::{InputRemapConfig, KillShortcut, MacroPlayMode, MacroStep},
        engine::{EngineEffect, InjectKeyOp, KeyInputEvent, RemapEngine},
        keycodes::{vk_name, KeySpec},
        mouse::{
            decode_mouse_message, inject_target, mouse_input_fields, mouse_vk_name, InjectTarget,
            MouseOp,
        },
        script_runner::{
            execute_macro_with_mode, interruptible_sleep, run_script, ActionSink, ScriptLimits,
        },
    };

    const RI_KEY_BREAK: u16 = 0x01;
    const WM_REMAP_SYNC: u32 = 0x8000 + 0x41; // WM_APP + 0x41
    const WM_TESTER_CAPTURE_SYNC: u32 = 0x8000 + 0x42; // WM_APP + 0x42
    const REMAP_TIMER_ID: usize = 1;
    const TESTER_TIMER_ID: usize = 2;

    fn wide_str(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    mod raw;
    pub use raw::{enumerate_raw_keyboards, enumerate_raw_mice, KeyTesterWorker};

    fn mouse_op_to_input(op: MouseOp) -> INPUT {
        let (flags, data, dx, dy) = mouse_input_fields(op);
        INPUT {
            r#type: INPUT_MOUSE,
            Anonymous: INPUT_0 {
                mi: MOUSEINPUT {
                    dx,
                    dy,
                    mouseData: data as u32,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: GEARPULSE_INJECTED_TAG,
                },
            },
        }
    }

    fn send_mouse_op(op: MouseOp) {
        let input = mouse_op_to_input(op);
        unsafe {
            SendInput(1, &input, size_of::<INPUT>() as i32);
        }
    }

    fn send_key_ops(ops: &[InjectKeyOp]) {
        if ops.is_empty() {
            return;
        }
        let inputs: Vec<INPUT> = ops
            .iter()
            .filter_map(|op| {
                let (spec, up) = match op {
                    InjectKeyOp::KeyDown(spec) => (*spec, false),
                    InjectKeyOp::KeyUp(spec) => (*spec, true),
                };
                match inject_target(spec.vk, !up) {
                    InjectTarget::Nothing => None,
                    InjectTarget::Mouse(mouse_op) => Some(mouse_op_to_input(mouse_op)),
                    InjectTarget::Keyboard => {
                        let mut flags = 0u32;
                        if up {
                            flags |= KEYEVENTF_KEYUP;
                        }
                        if spec.extended {
                            flags |= KEYEVENTF_EXTENDEDKEY;
                        }
                        Some(INPUT {
                            r#type: INPUT_KEYBOARD,
                            Anonymous: INPUT_0 {
                                ki: KEYBDINPUT {
                                    wVk: spec.vk,
                                    wScan: spec.scan_code,
                                    dwFlags: flags,
                                    time: 0,
                                    dwExtraInfo: GEARPULSE_INJECTED_TAG,
                                },
                            },
                        })
                    }
                }
            })
            .collect();
        if !inputs.is_empty() {
            unsafe {
                SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    size_of::<INPUT>() as i32,
                );
            }
        }
    }

    fn send_unicode_text(text: &str) {
        let mut inputs = Vec::new();
        for unit in text.encode_utf16() {
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE,
                        time: 0,
                        dwExtraInfo: GEARPULSE_INJECTED_TAG,
                    },
                },
            });
            inputs.push(INPUT {
                r#type: INPUT_KEYBOARD,
                Anonymous: INPUT_0 {
                    ki: KEYBDINPUT {
                        wVk: 0,
                        wScan: unit,
                        dwFlags: KEYEVENTF_UNICODE | KEYEVENTF_KEYUP,
                        time: 0,
                        dwExtraInfo: GEARPULSE_INJECTED_TAG,
                    },
                },
            });
        }
        if !inputs.is_empty() {
            unsafe {
                SendInput(
                    inputs.len() as u32,
                    inputs.as_ptr(),
                    size_of::<INPUT>() as i32,
                );
            }
        }
    }

    struct Win32ActionSink;

    impl ActionSink for Win32ActionSink {
        fn key_down(&self, spec: KeySpec) {
            send_key_ops(&[InjectKeyOp::KeyDown(spec)]);
        }

        fn key_up(&self, spec: KeySpec) {
            send_key_ops(&[InjectKeyOp::KeyUp(spec)]);
        }

        fn mouse_op(&self, op: MouseOp) {
            send_mouse_op(op);
        }

        fn type_text(&self, text: &str) {
            send_unicode_text(text);
        }

        fn sleep(&self, duration: Duration, cancel: &AtomicBool) -> bool {
            interruptible_sleep(duration, cancel)
        }
    }

    // -------------------------------------------------------------------------
    // Opt-in Software Remap Hook + Raw Input + Foreground App + Worker Queue
    // -------------------------------------------------------------------------

    enum WorkerTask {
        Macro {
            run_id: u64,
            steps: Vec<MacroStep>,
            play: MacroPlayMode,
            repeat_count: u32,
            cancel: Arc<AtomicBool>,
        },
        Script {
            code: String,
            app_exe: String,
            device_vid_pid: String,
        },
    }

    struct HookSharedState {
        engine: RemapEngine,
        started: Instant,
        hwnd: HWND,
        timer_armed: bool,
        device_vid_pids: HashMap<usize, Option<String>>,
        mouse_vid_pids: HashMap<usize, Option<String>>,
        foreground_exe: Option<String>,
        app_handle: AppHandle,
        enabled_flag: Arc<AtomicBool>,
        worker_tx: mpsc::SyncSender<WorkerTask>,
        cancel_tasks: Arc<AtomicBool>,
        active_macros: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
        pending_config: Arc<Mutex<Option<InputRemapConfig>>>,
    }

    thread_local! {
        static HOOK_CTX: std::cell::Cell<*mut HookSharedState> = const { std::cell::Cell::new(ptr::null_mut()) };
    }

    pub struct RemapRuntimeWorker {
        thread_id: u32,
        pending_config: Arc<Mutex<Option<InputRemapConfig>>>,
        cancel_tasks: Arc<AtomicBool>,
        active_macros: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
        hook_thread: Option<JoinHandle<()>>,
        task_thread: Option<JoinHandle<()>>,
    }

    impl RemapRuntimeWorker {
        pub fn start(
            app: AppHandle,
            config: InputRemapConfig,
            enabled_flag: Arc<AtomicBool>,
        ) -> Result<Self, String> {
            let cancel_tasks = Arc::new(AtomicBool::new(false));
            let active_macros: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>> =
                Arc::new(Mutex::new(HashMap::new()));
            let (worker_tx, worker_rx) = mpsc::sync_channel::<WorkerTask>(32);
            let sink = Arc::new(Win32ActionSink);
            let cancel_for_worker = Arc::clone(&cancel_tasks);
            let active_for_worker = Arc::clone(&active_macros);

            let task_thread = thread::Builder::new()
                .name("gearpulse-remap-actions".to_string())
                .spawn(move || {
                    for task in worker_rx {
                        if cancel_for_worker.load(Ordering::Relaxed) {
                            continue;
                        }
                        match task {
                            WorkerTask::Macro {
                                run_id,
                                steps,
                                play,
                                repeat_count,
                                cancel,
                            } => {
                                let _ = execute_macro_with_mode(
                                    &steps,
                                    play,
                                    repeat_count,
                                    Duration::from_millis(10),
                                    sink.as_ref(),
                                    &cancel,
                                );
                                if let Ok(mut map) = active_for_worker.lock() {
                                    map.remove(&run_id);
                                }
                            }
                            WorkerTask::Script {
                                code,
                                app_exe,
                                device_vid_pid,
                            } => {
                                let _ = run_script(
                                    &code,
                                    &app_exe,
                                    &device_vid_pid,
                                    ScriptLimits::default(),
                                    Arc::clone(&sink) as Arc<dyn ActionSink>,
                                    Arc::clone(&cancel_for_worker),
                                );
                            }
                        }
                    }
                })
                .map_err(|err| format!("Could not spawn remap action thread: {err}"))?;

            let pending_config = Arc::new(Mutex::new(None));
            let pending_clone = Arc::clone(&pending_config);
            let cancel_clone = Arc::clone(&cancel_tasks);
            let macros_clone = Arc::clone(&active_macros);
            let (ready_tx, ready_rx) = mpsc::sync_channel(1);

            let hook_thread = thread::Builder::new()
                .name("gearpulse-remap-hook".to_string())
                .spawn(move || {
                    remap_loop(
                        app,
                        config,
                        enabled_flag,
                        worker_tx,
                        cancel_clone,
                        macros_clone,
                        pending_clone,
                        ready_tx,
                    )
                })
                .map_err(|err| format!("Could not spawn remap hook thread: {err}"))?;

            match ready_rx.recv() {
                Ok(Ok(thread_id)) => Ok(Self {
                    thread_id,
                    pending_config,
                    cancel_tasks,
                    active_macros,
                    hook_thread: Some(hook_thread),
                    task_thread: Some(task_thread),
                }),
                Ok(Err(err)) => {
                    cancel_tasks.store(true, Ordering::Relaxed);
                    let _ = hook_thread.join();
                    let _ = task_thread.join();
                    Err(err)
                }
                Err(_) => {
                    cancel_tasks.store(true, Ordering::Relaxed);
                    let _ = hook_thread.join();
                    let _ = task_thread.join();
                    Err("Remap hook thread stopped unexpectedly.".to_string())
                }
            }
        }

        pub fn update_config(&self, config: InputRemapConfig) {
            if let Ok(mut slot) = self.pending_config.lock() {
                *slot = Some(config);
            }
            unsafe {
                PostThreadMessageW(self.thread_id, WM_REMAP_SYNC, 0, 0);
            }
        }

        pub fn stop(&mut self) {
            self.cancel_tasks.store(true, Ordering::Relaxed);
            if let Ok(map) = self.active_macros.lock() {
                for flag in map.values() {
                    flag.store(true, Ordering::SeqCst);
                }
            }
            unsafe {
                PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
            }
            if let Some(handle) = self.hook_thread.take() {
                let _ = handle.join();
            }
            if let Some(handle) = self.task_thread.take() {
                let _ = handle.join();
            }
        }
    }

    impl Drop for RemapRuntimeWorker {
        fn drop(&mut self) {
            self.stop();
        }
    }

    fn refresh_vid_pid_map() -> HashMap<usize, Option<String>> {
        let mut map = HashMap::new();
        for kb in enumerate_raw_keyboards() {
            if let Ok(addr) = usize::from_str_radix(kb.handle.trim_start_matches("0x"), 16) {
                map.insert(addr, kb.vid_pid);
            }
        }
        map
    }

    fn refresh_mouse_vid_pid_map() -> HashMap<usize, Option<String>> {
        let mut map = HashMap::new();
        for mouse in enumerate_raw_mice() {
            if let Ok(addr) = usize::from_str_radix(mouse.handle.trim_start_matches("0x"), 16) {
                map.insert(addr, mouse.vid_pid);
            }
        }
        map
    }

    fn query_foreground_exe() -> Option<String> {
        unsafe {
            let hwnd = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            foreground_exe_from_hwnd(hwnd)
        }
    }

    fn foreground_exe_from_hwnd(hwnd: HWND) -> Option<String> {
        if hwnd.is_null() {
            return None;
        }
        unsafe {
            let mut pid = 0u32;
            GetWindowThreadProcessId(hwnd, &mut pid);
            if pid == 0 {
                return None;
            }
            let handle = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
            if handle.is_null() {
                return None;
            }
            let mut buf = [0u16; 512];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(handle, 0, buf.as_mut_ptr(), &mut len);
            CloseHandle(handle);
            if ok == 0 || len == 0 {
                return None;
            }
            let full = String::from_utf16_lossy(&buf[..len as usize]);
            full.rsplit(['\\', '/'])
                .next()
                .map(|s| s.to_ascii_lowercase())
        }
    }

    unsafe extern "system" fn remap_wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        let ptr = HOOK_CTX.with(|cell| cell.get());
        if !ptr.is_null() {
            let ctx = unsafe { &mut *ptr };
            match msg {
                WM_INPUT_DEVICE_CHANGE => {
                    ctx.device_vid_pids = refresh_vid_pid_map();
                    ctx.mouse_vid_pids = refresh_mouse_vid_pid_map();
                    return 0;
                }
                WM_TIMER if wparam == REMAP_TIMER_ID => {
                    let now_ms = ctx.started.elapsed().as_millis() as u64;
                    let effects = ctx.engine.tick(now_ms);
                    for effect in effects {
                        let _ = execute_hook_effect(ctx, effect);
                    }
                    sync_remap_timer(ctx);
                    return 0;
                }
                WM_INPUT => {
                    let mut size = 0u32;
                    let header_size = size_of::<RAWINPUTHEADER>() as u32;
                    if unsafe {
                        GetRawInputData(
                            lparam as HRAWINPUT,
                            RID_INPUT,
                            ptr::null_mut(),
                            &mut size,
                            header_size,
                        )
                    } == 0
                        && size > 0
                        && size <= 4096
                    {
                        let mut buf = raw::keyboard_packet_buffer(size);
                        let copied = unsafe {
                            GetRawInputData(
                                lparam as HRAWINPUT,
                                RID_INPUT,
                                buf.as_mut_ptr() as *mut c_void,
                                &mut size,
                                header_size,
                            )
                        };
                        if copied != u32::MAX && (copied as usize) >= size_of::<RAWINPUTHEADER>() {
                            let raw_pkt = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
                            let dev_addr = raw_pkt.header.hDevice as usize;
                            if raw_pkt.header.dwType == RIM_TYPEKEYBOARD
                                && (copied as usize) >= raw::MIN_KEYBOARD_PACKET
                            {
                                let kb = unsafe { raw_pkt.data.keyboard };
                                if dev_addr != 0 && !ctx.device_vid_pids.contains_key(&dev_addr) {
                                    ctx.device_vid_pids = refresh_vid_pid_map();
                                }
                                let vid_pid = ctx
                                    .device_vid_pids
                                    .get(&dev_addr)
                                    .and_then(|v| v.clone());
                                raw::remember_device(kb.VKey, vid_pid);
                            } else if raw_pkt.header.dwType == RIM_TYPEMOUSE {
                                if dev_addr != 0 && !ctx.mouse_vid_pids.contains_key(&dev_addr) {
                                    ctx.mouse_vid_pids = refresh_mouse_vid_pid_map();
                                }
                                let vid_pid = ctx
                                    .mouse_vid_pids
                                    .get(&dev_addr)
                                    .and_then(|v| v.clone());
                                raw::remember_mouse_device(vid_pid);
                            }
                        }
                    }
                    return 0;
                }
                _ => {}
            }
        }
        unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
    }

    unsafe extern "system" fn on_win_event(
        _hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        _id_object: i32,
        _id_child: i32,
        _event_thread: u32,
        _event_time: u32,
    ) {
        if event != EVENT_SYSTEM_FOREGROUND {
            return;
        }
        let ptr = HOOK_CTX.with(|cell| cell.get());
        if ptr.is_null() {
            return;
        }
        let ctx = unsafe { &mut *ptr };
        ctx.foreground_exe = foreground_exe_from_hwnd(hwnd);
    }

    fn sync_remap_timer(ctx: &mut HookSharedState) {
        let need = ctx.engine.has_pending_timers();
        if need && !ctx.timer_armed {
            unsafe {
                SetTimer(ctx.hwnd, REMAP_TIMER_ID, 20, None);
            }
            ctx.timer_armed = true;
        } else if !need && ctx.timer_armed {
            unsafe {
                KillTimer(ctx.hwnd, REMAP_TIMER_ID);
            }
            ctx.timer_armed = false;
        }
    }

    fn stop_macro_ids(ctx: &HookSharedState, ids: &[u64]) {
        if ids.is_empty() {
            return;
        }
        if let Ok(map) = ctx.active_macros.lock() {
            for id in ids {
                if let Some(flag) = map.get(id) {
                    flag.store(true, Ordering::SeqCst);
                }
            }
        }
    }

    fn execute_hook_effect(ctx: &HookSharedState, effect: EngineEffect) -> bool {
        match effect {
            EngineEffect::PassThrough => false,
            EngineEffect::SuppressAndEmit(ops) => {
                send_key_ops(&ops);
                true
            }
            EngineEffect::SuppressAndStartMacro {
                run_id,
                steps,
                play,
                repeat_count,
            } => {
                let run_cancel = Arc::new(AtomicBool::new(false));
                if let Ok(mut map) = ctx.active_macros.lock() {
                    map.insert(run_id, Arc::clone(&run_cancel));
                }
                if matches!(play, MacroPlayMode::WhileHeld | MacroPlayMode::Toggle) {
                    let active_map = Arc::clone(&ctx.active_macros);
                    let global_cancel = Arc::clone(&ctx.cancel_tasks);
                    let flag_for_thread = Arc::clone(&run_cancel);
                    let can_spawn = active_map.lock().map(|m| m.len() <= 8).unwrap_or(false);
                    if can_spawn {
                        let _ = thread::Builder::new()
                            .name(format!("gearpulse-macro-{run_id}"))
                            .spawn(move || {
                                let sink = Win32ActionSink;
                                // Mirror global kill into per-run cancel flag in loop via a small wrapper.
                                while !flag_for_thread.load(Ordering::Relaxed)
                                    && !global_cancel.load(Ordering::Relaxed)
                                {
                                    let _ = execute_macro_with_mode(
                                        &steps,
                                        MacroPlayMode::Once,
                                        1,
                                        Duration::ZERO,
                                        &sink,
                                        &flag_for_thread,
                                    );
                                    if flag_for_thread.load(Ordering::Relaxed)
                                        || global_cancel.load(Ordering::Relaxed)
                                    {
                                        break;
                                    }
                                    let has_delay = steps.iter().any(|s| matches!(s, MacroStep::Delay { ms } if *ms >= 5));
                                    if !has_delay && !interruptible_sleep(Duration::from_millis(10), &flag_for_thread) {
                                        break;
                                    }
                                }
                                if let Ok(mut map) = active_map.lock() {
                                    map.remove(&run_id);
                                }
                            });
                    }
                } else {
                    let _ = ctx.worker_tx.try_send(WorkerTask::Macro {
                        run_id,
                        steps,
                        play,
                        repeat_count,
                        cancel: run_cancel,
                    });
                }
                true
            }
            EngineEffect::SuppressAndStopMacro(run_id) => {
                stop_macro_ids(ctx, &[run_id]);
                true
            }
            EngineEffect::SuppressAndRunScript {
                script_id,
                device_vid_pid,
                app_exe,
            } => {
                if let Some(script) = ctx
                    .engine
                    .config()
                    .scripts
                    .iter()
                    .find(|s| s.id == script_id)
                {
                    let _ = ctx.worker_tx.try_send(WorkerTask::Script {
                        code: script.code.clone(),
                        app_exe: app_exe.unwrap_or_default(),
                        device_vid_pid: device_vid_pid.unwrap_or_default(),
                    });
                }
                true
            }
            EngineEffect::KillAll {
                release_ops,
                stop_macros,
            } => {
                send_key_ops(&release_ops);
                stop_macro_ids(ctx, &stop_macros);
                if let Ok(map) = ctx.active_macros.lock() {
                    for flag in map.values() {
                        flag.store(true, Ordering::SeqCst);
                    }
                }
                ctx.cancel_tasks.store(true, Ordering::Relaxed);
                ctx.enabled_flag.store(false, Ordering::SeqCst);
                let _ = ctx.app_handle.emit("keyboard-remap-killed", ());
                unsafe {
                    windows_sys::Win32::UI::WindowsAndMessaging::PostQuitMessage(0);
                }
                true
            }
        }
    }

    unsafe extern "system" fn on_keyboard_ll(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code != HC_ACTION as i32 || lparam == 0 {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        if should_ignore_injected(kb.dwExtraInfo) || raw::is_capture_all_active() {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }

        let ptr = HOOK_CTX.with(|cell| cell.get());
        if ptr.is_null() {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let ctx = unsafe { &mut *ptr };

        let vk = kb.vkCode as u16;
        let scan_code = kb.scanCode as u16;
        let extended = (kb.flags & LLKHF_EXTENDED) != 0;
        let msg_id = wparam as u32;
        let is_down = (kb.flags & LLKHF_UP) == 0
            && (msg_id == WM_KEYDOWN || msg_id == WM_SYSKEYDOWN);

        let device_vid_pid = raw::recent_device(vk);
        let now_ms = ctx.started.elapsed().as_millis() as u64;

        let event = KeyInputEvent {
            vk,
            scan_code,
            extended,
            is_down,
            device_vid_pid,
            app_exe: ctx.foreground_exe.clone(),
        };

        let effect = ctx.engine.handle_event_at(&event, now_ms);
        for extra in ctx.engine.drain_pending_effects() {
            let _ = execute_hook_effect(ctx, extra);
        }
        let suppressed = execute_hook_effect(ctx, effect);
        sync_remap_timer(ctx);
        if suppressed {
            1
        } else {
            unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
        }
    }

    unsafe extern "system" fn on_mouse_ll(
        code: i32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if code != HC_ACTION as i32 || lparam == 0 {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let ms = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
        if should_ignore_injected(ms.dwExtraInfo) || raw::is_capture_all_active() {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let Some(decoded) = decode_mouse_message(wparam as u32, ms.mouseData) else {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        };

        let ptr = HOOK_CTX.with(|cell| cell.get());
        if ptr.is_null() {
            return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
        }
        let ctx = unsafe { &mut *ptr };

        let now_ms = ctx.started.elapsed().as_millis() as u64;
        let device_vid_pid = raw::recent_mouse_device();
        let event = KeyInputEvent {
            vk: decoded.vk,
            scan_code: 0,
            extended: false,
            is_down: decoded.is_down,
            device_vid_pid: device_vid_pid.clone(),
            app_exe: ctx.foreground_exe.clone(),
        };

        let effect = ctx.engine.handle_event_at(&event, now_ms);
        for extra in ctx.engine.drain_pending_effects() {
            let _ = execute_hook_effect(ctx, extra);
        }
        let suppressed = execute_hook_effect(ctx, effect);

        if decoded.is_wheel {
            let up_event = KeyInputEvent {
                is_down: false,
                ..event
            };
            let up_effect = ctx.engine.handle_event_at(&up_event, now_ms);
            for extra in ctx.engine.drain_pending_effects() {
                let _ = execute_hook_effect(ctx, extra);
            }
            let _ = execute_hook_effect(ctx, up_effect);
        }

        sync_remap_timer(ctx);
        if suppressed {
            1
        } else {
            unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
        }
    }

    fn remap_loop(
        app: AppHandle,
        config: InputRemapConfig,
        enabled_flag: Arc<AtomicBool>,
        worker_tx: mpsc::SyncSender<WorkerTask>,
        cancel_tasks: Arc<AtomicBool>,
        active_macros: Arc<Mutex<HashMap<u64, Arc<AtomicBool>>>>,
        pending_config: Arc<Mutex<Option<InputRemapConfig>>>,
        ready: mpsc::SyncSender<Result<u32, String>>,
    ) {
        unsafe {
            SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let mut msg: MSG = zeroed();
            PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);

            let class_name = wide_str("GearPulseRemapSink");
            let hinst = GetModuleHandleW(ptr::null());
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfnWndProc: Some(remap_wnd_proc),
                cbClsExtra: 0,
                cbWndExtra: 0,
                hInstance: hinst,
                hIcon: ptr::null_mut(),
                hCursor: ptr::null_mut(),
                hbrBackground: ptr::null_mut(),
                lpszMenuName: ptr::null(),
                lpszClassName: class_name.as_ptr(),
                hIconSm: ptr::null_mut(),
            };
            RegisterClassExW(&wc);

            let hwnd = CreateWindowExW(
                0,
                class_name.as_ptr(),
                class_name.as_ptr(),
                0,
                0,
                0,
                0,
                0,
                HWND_MESSAGE,
                ptr::null_mut(),
                hinst,
                ptr::null(),
            );
            if hwnd.is_null() {
                let _ = ready.send(Err("Failed to create remap Raw Input window.".to_string()));
                return;
            }

            let mut shared = Box::new(HookSharedState {
                engine: RemapEngine::new(config),
                started: Instant::now(),
                hwnd,
                timer_armed: false,
                device_vid_pids: refresh_vid_pid_map(),
                mouse_vid_pids: refresh_mouse_vid_pid_map(),
                foreground_exe: query_foreground_exe(),
                app_handle: app,
                enabled_flag,
                worker_tx,
                cancel_tasks,
                active_macros,
                pending_config,
            });
            HOOK_CTX.with(|cell| cell.set((&mut *shared) as *mut HookSharedState));

            raw::set_sink(raw::Sink::Remap, hwnd);

            let win_event_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                ptr::null_mut(),
                Some(on_win_event),
                0,
                0,
                WINEVENT_OUTOFCONTEXT,
            );

            let ll_hook: HHOOK = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_keyboard_ll), ptr::null_mut(), 0);
            if ll_hook.is_null() {
                if !win_event_hook.is_null() {
                    UnhookWinEvent(win_event_hook);
                }
                raw::set_sink(raw::Sink::Remap, ptr::null_mut());
                DestroyWindow(hwnd);
                HOOK_CTX.with(|cell| cell.set(ptr::null_mut()));
                let _ = ready.send(Err(format!(
                    "SetWindowsHookExW(WH_KEYBOARD_LL) failed: {}",
                    std::io::Error::last_os_error()
                )));
                return;
            }

            let mouse_ll_hook: HHOOK = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse_ll), ptr::null_mut(), 0);

            if ready.send(Ok(GetCurrentThreadId())).is_ok() {
                while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                    if msg.message == WM_REMAP_SYNC {
                        let next = shared.pending_config.lock().ok().and_then(|mut g| g.take());
                        if let Some(cfg) = next {
                            let release = shared.engine.update_config(cfg);
                            send_key_ops(&release.ops);
                            stop_macro_ids(&shared, &release.stop_macros);
                            sync_remap_timer(&mut shared);
                        }
                        continue;
                    }
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }

            if shared.timer_armed {
                KillTimer(hwnd, REMAP_TIMER_ID);
            }
            let release = shared.engine.release_all();
            send_key_ops(&release.ops);
            stop_macro_ids(&shared, &release.stop_macros);

            if !mouse_ll_hook.is_null() {
                UnhookWindowsHookEx(mouse_ll_hook);
            }
            UnhookWindowsHookEx(ll_hook);
            if !win_event_hook.is_null() {
                UnhookWinEvent(win_event_hook);
            }
            raw::set_sink(raw::Sink::Remap, ptr::null_mut());
            DestroyWindow(hwnd);
            HOOK_CTX.with(|cell| cell.set(ptr::null_mut()));
        }
    }
}

#[cfg(not(windows))]
pub mod imp {
    use tauri::AppHandle;
    use super::{CaptureAllConfig, RawKeyboardInfo, RawMouseInfo};
    use crate::input_remap::config::{InputRemapConfig, KillShortcut};
    use std::sync::{atomic::AtomicBool, Arc};

    pub fn enumerate_raw_keyboards() -> Vec<RawKeyboardInfo> {
        Vec::new()
    }

    pub fn enumerate_raw_mice() -> Vec<RawMouseInfo> {
        Vec::new()
    }

    pub struct KeyTesterWorker;
    impl KeyTesterWorker {
        pub fn start(_app: AppHandle) -> Result<Self, String> {
            Err("Raw Input key tester is supported on Windows only.".to_string())
        }
        pub fn set_capture_all(
            &self,
            _config: Option<CaptureAllConfig>,
            _kill_shortcut: KillShortcut,
        ) -> Result<(), String> {
            Ok(())
        }
        pub fn stop(&mut self) {}
    }

    pub struct RemapRuntimeWorker;
    impl RemapRuntimeWorker {
        pub fn start(
            _app: AppHandle,
            _config: InputRemapConfig,
            _enabled_flag: Arc<AtomicBool>,
        ) -> Result<Self, String> {
            Err("Software keyboard remap is supported on Windows only.".to_string())
        }
        pub fn update_config(&self, _config: InputRemapConfig) {}
        pub fn stop(&mut self) {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_usb_ble_and_ps2_raw_device_paths() {
        let usb = r"\\?\HID#VID_1A2C&PID_4FE8&MI_00#7&123456&0&0000#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let (v, p, t) = parse_raw_device_identity(usb);
        assert_eq!(format_vid_pid(v, p).as_deref(), Some("1A2C:4FE8"));
        assert_eq!(t, "USB / HID");

        let ble = r"\\?\HID#{00001812-0000-1000-8000-00805f9b34fb}_Dev_VID&02046d_PID&b369_REV&0001_ABCDEF#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let (v, p, t) = parse_raw_device_identity(ble);
        assert_eq!(format_vid_pid(v, p).as_deref(), Some("046D:B369"));
        assert_eq!(t, "Bluetooth");

        let ps2 = r"\\?\ACPI#PNP0303#4&123456&0#{884b96c3-56ef-11d1-bc8c-00a0c91405dd}";
        let (v, p, t) = parse_raw_device_identity(ps2);
        assert_eq!(format_vid_pid(v, p), None);
        assert_eq!(t, "PS/2");
    }

    #[test]
    fn full_scan_code_encodes_e0_and_e1_prefixes() {
        assert_eq!(compute_full_scan_code(0x1E, 0x00), (0x1E, false, 0x1E));
        assert_eq!(compute_full_scan_code(0x4B, 0x02), (0x4B, true, 0xE04B));
        assert_eq!(compute_full_scan_code(0x1D, 0x04), (0x1D, true, 0xE11D));
    }

    #[test]
    fn self_trigger_tag_ignores_synthetic_events() {
        assert!(should_ignore_injected(GEARPULSE_INJECTED_TAG));
        assert!(!should_ignore_injected(0));
        assert!(!should_ignore_injected(12345));
    }

    #[test]
    fn capture_safety_enforces_esc_hold_idle_max_and_kill_shortcut() {
        let mut safety = CaptureSafetyState::default();
        let kill = KillShortcut::default();

        // Short Esc tap does NOT stop capture; holding Esc >= 2s stops it.
        safety.start(1000, kill);
        assert_eq!(safety.on_key(VK_ESCAPE, true, 1000), None);
        assert_eq!(safety.on_key(VK_ESCAPE, false, 1500), None);
        assert!(safety.active);

        // Esc down with OS repeats must measure from first down, not reset on repeats!
        assert_eq!(safety.on_key(VK_ESCAPE, true, 2000), None);
        assert_eq!(safety.on_key(VK_ESCAPE, true, 2500), None);
        assert_eq!(safety.check_timers(3999), None);
        assert_eq!(safety.check_timers(4000), Some(CaptureStopReason::EscHold));
        assert!(!safety.active);

        // Idle timeout after 60 s without keys.
        safety.start(0, kill);
        assert_eq!(safety.on_key(b'A' as u16, true, 10_000), None);
        assert_eq!(safety.check_timers(69_999), None);
        assert_eq!(safety.check_timers(70_000), Some(CaptureStopReason::IdleTimeout));

        // Max total duration after 5 min even with continuous activity.
        safety.start(0, kill);
        assert_eq!(safety.on_key(b'A' as u16, true, 280_000), None);
        assert_eq!(safety.check_timers(299_999), None);
        assert_eq!(safety.check_timers(300_000), Some(CaptureStopReason::MaxDuration));

        // Kill shortcut stops immediately.
        safety.start(0, kill);
        assert_eq!(safety.on_key(0xA2, true, 100), None);
        assert_eq!(safety.on_key(0xA4, true, 110), None);
        assert_eq!(safety.on_key(0x13, true, 120), Some(CaptureStopReason::KillShortcut));
        assert!(!safety.active);
    }

    #[test]
    fn capture_device_attribution_follows_single_last_or_unknown() {
        let single = CaptureAllConfig {
            enabled: true,
            selected_handle: Some("0x10".into()),
            selected_name: Some("Keychron".into()),
            selected_vid_pid: Some("3434:0100".into()),
            single_physical_keyboard: true,
            record_mouse: false,
        };
        assert_eq!(
            attribute_capture_device(&single, None),
            ("0x10".into(), "Keychron".into(), Some("3434:0100".into()))
        );

        let multi = CaptureAllConfig {
            single_physical_keyboard: false,
            ..single.clone()
        };
        let last = ("0x20".into(), "Secondary".into(), Some("1234:5678".into()));
        assert_eq!(attribute_capture_device(&multi, Some(&last)), last);
        assert_eq!(
            attribute_capture_device(&multi, None),
            ("unknown".into(), "Unknown".into(), None)
        );
    }
}
