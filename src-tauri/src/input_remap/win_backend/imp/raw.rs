//! Read-only Windows keyboard inventory and Raw Input tester.
use super::*;
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::{
        SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
        SetupDiGetDeviceInstanceIdW, SetupDiGetDeviceRegistryPropertyW, DIGCF_ALLCLASSES,
        DIGCF_PRESENT, SPDRP_BASE_CONTAINERID, SPDRP_DEVICEDESC, SPDRP_FRIENDLYNAME,
        SP_DEVINFO_DATA,
    },
    Devices::HumanInterfaceDevice::{
        HidP_GetButtonCaps, HidP_GetCaps, HidP_Input, HIDP_BUTTON_CAPS, HIDP_CAPS,
        HIDP_STATUS_SUCCESS,
    },
    UI::Input::RIDI_PREPARSEDDATA,
};

// Use the OS-cached descriptor only. Array reports and broad ranges describe
// possible keycodes, not individual switches, so only consider variable bits.
fn keyboard_usages(handle: *mut c_void) -> Vec<u16> {
    let mut size = 0;
    unsafe {
        GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, ptr::null_mut(), &mut size);
        if size == 0 || size > 65536 {
            return Vec::new();
        }
        let mut buffer = vec![0usize; (size as usize).div_ceil(size_of::<usize>())];
        let data = buffer.as_mut_ptr();
        let expected = size;
        if GetRawInputDeviceInfoW(handle, RIDI_PREPARSEDDATA, data.cast(), &mut size) != expected {
            return Vec::new();
        }
        let mut caps = HIDP_CAPS::default();
        if HidP_GetCaps(data as isize, &mut caps) != HIDP_STATUS_SUCCESS {
            return Vec::new();
        }
        let mut count = caps.NumberInputButtonCaps;
        if count == 0 || count > 512 {
            return Vec::new();
        }
        let mut buttons = vec![HIDP_BUTTON_CAPS::default(); count.into()];
        if HidP_GetButtonCaps(HidP_Input, buttons.as_mut_ptr(), &mut count, data as isize)
            != HIDP_STATUS_SUCCESS
        {
            return Vec::new();
        }
        let mut usages = Vec::new();
        for cap in buttons.iter().take(count.into()) {
            if cap.UsagePage != 7 || cap.BitField & 3 != 2 {
                continue;
            }
            if cap.IsRange {
                let range = cap.Anonymous.Range;
                if range.UsageMin < 4 || range.UsageMax > 231 {
                    continue;
                }
                usages.extend(range.UsageMin..=range.UsageMax);
            } else {
                usages.push(cap.Anonymous.NotRange.Usage);
            }
        }
        usages.sort_unstable();
        usages.dedup();
        usages
    }
}

fn utf16_slice_to_string(units: &[u16]) -> String {
    let len = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    String::from_utf16_lossy(&units[..len])
}

/// Collects `(vid, pid) -> product_string` from hidapi metadata (non-exclusive, read-only).
fn hid_product_names() -> HashMap<(u16, u16), String> {
    let mut names = HashMap::new();
    if let Ok(api) = crate::drivers::hid_context::current() {
        for info in api.device_list() {
            if let Some(prod) = info.product_string() {
                let trimmed = prod.trim();
                if !trimmed.is_empty() {
                    names
                        .entry((info.vendor_id(), info.product_id()))
                        .or_insert_with(|| trimmed.to_string());
                }
            }
        }
    }
    names
}

/// Maps normalized PnP instance IDs (`HID\VID_...`) to friendly names and physical containers.
fn setupapi_device_names() -> HashMap<String, (String, Option<String>)> {
    let mut map = HashMap::new();
    unsafe {
        let set = SetupDiGetClassDevsW(
            ptr::null(),
            ptr::null(),
            ptr::null_mut(),
            DIGCF_ALLCLASSES | DIGCF_PRESENT,
        );
        if set == 0 || set == -1 {
            return map;
        }
        let mut idx = 0u32;
        loop {
            let mut data: SP_DEVINFO_DATA = zeroed();
            data.cbSize = size_of::<SP_DEVINFO_DATA>() as u32;
            if SetupDiEnumDeviceInfo(set, idx, &mut data) == 0 {
                break;
            }
            idx += 1;

            let mut inst_buf = [0u16; 512];
            if SetupDiGetDeviceInstanceIdW(
                set,
                &mut data,
                inst_buf.as_mut_ptr(),
                inst_buf.len() as u32,
                ptr::null_mut(),
            ) == 0
            {
                continue;
            }
            let instance = utf16_slice_to_string(&inst_buf).to_ascii_uppercase();
            let mut prop_buf = [0u16; 256];
            let friendly = if SetupDiGetDeviceRegistryPropertyW(
                set,
                &data,
                SPDRP_FRIENDLYNAME,
                ptr::null_mut(),
                prop_buf.as_mut_ptr() as *mut u8,
                (prop_buf.len() * 2) as u32,
                ptr::null_mut(),
            ) != 0
            {
                utf16_slice_to_string(&prop_buf)
            } else if SetupDiGetDeviceRegistryPropertyW(
                set,
                &data,
                SPDRP_DEVICEDESC,
                ptr::null_mut(),
                prop_buf.as_mut_ptr() as *mut u8,
                (prop_buf.len() * 2) as u32,
                ptr::null_mut(),
            ) != 0
            {
                utf16_slice_to_string(&prop_buf)
            } else {
                String::new()
            };
            let container = if SetupDiGetDeviceRegistryPropertyW(
                set,
                &data,
                SPDRP_BASE_CONTAINERID,
                ptr::null_mut(),
                prop_buf.as_mut_ptr().cast(),
                (prop_buf.len() * 2) as u32,
                ptr::null_mut(),
            ) != 0
            {
                Some(utf16_slice_to_string(&prop_buf)).filter(|id| !id.is_empty())
            } else {
                None
            };
            map.insert(instance, (friendly, container));
        }
        SetupDiDestroyDeviceInfoList(set);
    }
    map
}

fn instance_from_raw_path(path: &str) -> String {
    let stripped = path
        .trim_start_matches("\\\\?\\")
        .trim_start_matches("\\??\\");
    let mut parts = stripped.split('#');
    let p1 = parts.next().unwrap_or("");
    let p2 = parts.next().unwrap_or("");
    let p3 = parts.next().unwrap_or("");
    if p1.is_empty() || p2.is_empty() || p3.is_empty() {
        String::new()
    } else {
        format!("{p1}\\{p2}\\{p3}").to_ascii_uppercase()
    }
}

fn raw_device_name(handle: *mut c_void) -> Option<String> {
    let mut chars = 0u32;
    unsafe {
        GetRawInputDeviceInfoW(handle, RIDI_DEVICENAME, ptr::null_mut(), &mut chars);
    }
    if chars == 0 || chars > 2048 {
        return None;
    }
    let mut buf = vec![0u16; chars as usize];
    let written = unsafe {
        GetRawInputDeviceInfoW(
            handle,
            RIDI_DEVICENAME,
            buf.as_mut_ptr() as *mut c_void,
            &mut chars,
        )
    };
    if written == u32::MAX {
        return None;
    }
    let path = utf16_slice_to_string(&buf);
    (!path.is_empty()).then_some(path)
}

/// Enumerates all keyboards visible to Windows Raw Input (`RIM_TYPEKEYBOARD`).
pub fn enumerate_raw_keyboards() -> Vec<RawKeyboardInfo> {
    enumerate_raw_devices(RIM_TYPEKEYBOARD)
        .into_iter()
        .map(|(hdev, info)| RawKeyboardInfo {
            handle: info.handle,
            name: info.name,
            vid: info.vid,
            pid: info.pid,
            vid_pid: info.vid_pid,
            transport: info.transport,
            interface_path: info.interface_path,
            container_id: info.container_id,
            key_usages: keyboard_usages(hdev),
        })
        .collect()
}

/// Enumerates all mice visible to Windows Raw Input (`RIM_TYPEMOUSE`).
pub fn enumerate_raw_mice() -> Vec<RawMouseInfo> {
    enumerate_raw_devices(RIM_TYPEMOUSE)
        .into_iter()
        .map(|(_, info)| info)
        .collect()
}

fn enumerate_raw_devices(target_type: u32) -> Vec<(*mut c_void, RawMouseInfo)> {
    let mut count = 0u32;
    let list_size = size_of::<RAWINPUTDEVICELIST>() as u32;
    unsafe {
        if GetRawInputDeviceList(ptr::null_mut(), &mut count, list_size) != 0 || count == 0 {
            return Vec::new();
        }
    }
    let mut list = vec![
        RAWINPUTDEVICELIST {
            hDevice: ptr::null_mut(),
            dwType: 0,
        };
        count as usize
    ];
    let actual = unsafe { GetRawInputDeviceList(list.as_mut_ptr(), &mut count, list_size) };
    if actual == u32::MAX {
        return Vec::new();
    }
    list.truncate(actual as usize);

    let hid_names = hid_product_names();
    let setup_names = setupapi_device_names();
    let is_keyboard = target_type == RIM_TYPEKEYBOARD;

    let mut out = Vec::new();
    for entry in list {
        if entry.dwType != target_type {
            continue;
        }
        let Some(path) = raw_device_name(entry.hDevice) else {
            continue;
        };
        let (vid, pid, transport) = parse_raw_device_identity(&path);
        let vid_pid = format_vid_pid(vid, pid);
        let instance = instance_from_raw_path(&path);
        let (friendly, container_id) = setup_names.get(&instance).cloned().unwrap_or_default();
        let setup_name = (!friendly.is_empty()).then_some(friendly);
        let hid_name = vid.zip(pid).and_then(|pair| hid_names.get(&pair).cloned());
        let name = hid_name
            .or_else(|| {
                setup_name.clone().filter(|s| {
                    !s.eq_ignore_ascii_case("HID Keyboard Device")
                        && !s.eq_ignore_ascii_case("Клавиатура HID")
                        && !s.eq_ignore_ascii_case("HID-compliant mouse")
                        && !s.eq_ignore_ascii_case("HID-совместимая мышь")
                })
            })
            .or(setup_name)
            .unwrap_or_else(|| match (&vid_pid, is_keyboard) {
                (Some(vp), true) => format!("Keyboard ({vp})"),
                (Some(vp), false) => format!("Mouse ({vp})"),
                (None, true) => "Standard Keyboard".to_string(),
                (None, false) => "Standard Mouse".to_string(),
            });

        out.push((
            entry.hDevice,
            RawMouseInfo {
                handle: format!("0x{:X}", entry.hDevice as usize),
                name,
                vid,
                pid,
                vid_pid,
                transport: transport.to_string(),
                interface_path: path,
                container_id,
            },
        ));
    }
    out.sort_by(|a, b| a.1.name.cmp(&b.1.name).then_with(|| a.1.handle.cmp(&b.1.handle)));
    out
}

fn resolve_key_name(vk: u16, scan_code: u16, extended: bool) -> String {
    let fallback = vk_name(vk);
    if !fallback.starts_with("VK_") {
        return fallback;
    }
    if scan_code != 0 {
        let mut lparam = (i32::from(scan_code) & 0xFF) << 16;
        if extended {
            lparam |= 1 << 24;
        }
        let mut buf = [0u16; 64];
        let len = unsafe { GetKeyNameTextW(lparam, buf.as_mut_ptr(), buf.len() as i32) };
        if len > 0 {
            let text = String::from_utf16_lossy(&buf[..len as usize]);
            if !text.trim().is_empty() {
                return text;
            }
        }
    }
    fallback
}

// -------------------------------------------------------------------------
// Read-Only Raw Input Key Tester + Optional Capture-All Learning Hook
// -------------------------------------------------------------------------

static CAPTURE_ALL_ACTIVE: AtomicBool = AtomicBool::new(false);

pub(super) fn is_capture_all_active() -> bool {
    CAPTURE_ALL_ACTIVE.load(Ordering::Relaxed)
}

type PendingCapturePayload = Option<(Option<CaptureAllConfig>, KillShortcut)>;

struct TesterContext {
    app: AppHandle,
    hwnd: HWND,
    started: Instant,
    seq: u64,
    devices: HashMap<usize, RawKeyboardInfo>,
    pressed: HashSet<(usize, u16, u16, bool)>,
    last_seen_device: Option<(String, String, Option<String>)>,
    capture_cfg: CaptureAllConfig,
    safety: CaptureSafetyState,
    ll_kb_hook: HHOOK,
    ll_mouse_hook: HHOOK,
    timer_armed: bool,
}

thread_local! {
    static TESTER_CTX: std::cell::Cell<*mut TesterContext> = const { std::cell::Cell::new(ptr::null_mut()) };
}

pub struct KeyTesterWorker {
    thread_id: u32,
    pending_capture: Arc<Mutex<PendingCapturePayload>>,
    handle: Option<JoinHandle<()>>,
}

impl KeyTesterWorker {
    pub fn start(app: AppHandle) -> Result<Self, String> {
        let pending_capture = Arc::new(Mutex::new(None));
        let pending_clone = Arc::clone(&pending_capture);
        let (ready_tx, ready_rx) = mpsc::sync_channel(1);
        let handle = thread::Builder::new()
            .name("gearpulse-key-tester".to_string())
            .spawn(move || tester_loop(app, pending_clone, ready_tx))
            .map_err(|err| format!("Could not spawn key tester thread: {err}"))?;

        match ready_rx.recv() {
            Ok(Ok(thread_id)) => Ok(Self {
                thread_id,
                pending_capture,
                handle: Some(handle),
            }),
            Ok(Err(err)) => {
                let _ = handle.join();
                Err(err)
            }
            Err(_) => {
                let _ = handle.join();
                Err("Key tester thread stopped unexpectedly.".to_string())
            }
        }
    }

    pub fn set_capture_all(
        &self,
        config: Option<CaptureAllConfig>,
        kill_shortcut: KillShortcut,
    ) -> Result<(), String> {
        if let Ok(mut slot) = self.pending_capture.lock() {
            *slot = Some((config, kill_shortcut));
        }
        unsafe {
            PostThreadMessageW(self.thread_id, WM_TESTER_CAPTURE_SYNC, 0, 0);
        }
        Ok(())
    }

    pub fn stop(&mut self) {
        CAPTURE_ALL_ACTIVE.store(false, Ordering::SeqCst);
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for KeyTesterWorker {
    fn drop(&mut self) {
        self.stop();
    }
}

fn stop_capture_hooks(ctx: &mut TesterContext, reason: Option<CaptureStopReason>) {
    CAPTURE_ALL_ACTIVE.store(false, Ordering::SeqCst);
    ctx.safety.stop();
    ctx.capture_cfg.enabled = false;
    ctx.capture_cfg.record_mouse = false;
    unsafe {
        if !ctx.ll_kb_hook.is_null() {
            UnhookWindowsHookEx(ctx.ll_kb_hook);
            ctx.ll_kb_hook = ptr::null_mut();
        }
        if !ctx.ll_mouse_hook.is_null() {
            UnhookWindowsHookEx(ctx.ll_mouse_hook);
            ctx.ll_mouse_hook = ptr::null_mut();
        }
        if ctx.timer_armed {
            KillTimer(ctx.hwnd, TESTER_TIMER_ID);
            ctx.timer_armed = false;
        }
    }
    if let Some(reason) = reason {
        let _ = ctx
            .app
            .emit("keyboard-tester-capture-stopped", CaptureStoppedPayload { reason });
    }
}

fn apply_capture_config(
    ctx: &mut TesterContext,
    config: Option<CaptureAllConfig>,
    kill_shortcut: KillShortcut,
) {
    let Some(cfg) = config.filter(|c| c.enabled) else {
        if ctx.safety.active {
            stop_capture_hooks(ctx, None);
        }
        return;
    };

    ctx.capture_cfg = cfg;
    ctx.pressed.clear();
    let now_ms = ctx.started.elapsed().as_millis() as u64;
    ctx.safety.start(now_ms, kill_shortcut);
    CAPTURE_ALL_ACTIVE.store(true, Ordering::SeqCst);

    unsafe {
        if ctx.ll_kb_hook.is_null() {
            ctx.ll_kb_hook =
                SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_tester_keyboard_ll), ptr::null_mut(), 0);
        }
        if ctx.capture_cfg.record_mouse && ctx.ll_mouse_hook.is_null() {
            ctx.ll_mouse_hook =
                SetWindowsHookExW(WH_MOUSE_LL, Some(on_tester_mouse_ll), ptr::null_mut(), 0);
        } else if !ctx.capture_cfg.record_mouse && !ctx.ll_mouse_hook.is_null() {
            UnhookWindowsHookEx(ctx.ll_mouse_hook);
            ctx.ll_mouse_hook = ptr::null_mut();
        }
        if ctx.ll_kb_hook.is_null() {
            stop_capture_hooks(ctx, Some(CaptureStopReason::WindowClosed));
            return;
        }
        if !ctx.timer_armed {
            SetTimer(ctx.hwnd, TESTER_TIMER_ID, 200, None);
            ctx.timer_armed = true;
        }
    }
}

unsafe extern "system" fn on_tester_keyboard_ll(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code != HC_ACTION as i32 || lparam == 0 {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
    if should_ignore_injected(kb.dwExtraInfo) {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }

    let ptr = TESTER_CTX.with(|cell| cell.get());
    if ptr.is_null() {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let ctx = unsafe { &mut *ptr };
    if !ctx.safety.active {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }

    let vk = kb.vkCode as u16;
    if vk == 0 || vk == 0xFF {
        return 1;
    }
    let scan_code = kb.scanCode as u16;
    let extended = (kb.flags & LLKHF_EXTENDED) != 0;
    let msg_id = wparam as u32;
    let is_down =
        (kb.flags & LLKHF_UP) == 0 && (msg_id == WM_KEYDOWN || msg_id == WM_SYSKEYDOWN);
    let now_ms = ctx.started.elapsed().as_millis() as u64;

    if let Some(reason) = ctx.safety.on_key(vk, is_down, now_ms) {
        stop_capture_hooks(ctx, Some(reason));
        return 1;
    }

    let full_scan_code = if extended {
        0xE000 | u32::from(scan_code)
    } else {
        u32::from(scan_code)
    };
    let (dev_handle, dev_name, vid_pid) =
        attribute_capture_device(&ctx.capture_cfg, ctx.last_seen_device.as_ref());

    let key_tuple = (0usize, vk, scan_code, extended);
    let is_repeat = if is_down {
        !ctx.pressed.insert(key_tuple)
    } else {
        ctx.pressed.remove(&key_tuple);
        false
    };
    ctx.seq += 1;
    let payload = RawKeyEventPayload {
        seq: ctx.seq,
        timestamp_us: ctx.started.elapsed().as_micros() as u64,
        vk,
        scan_code,
        full_scan_code,
        extended,
        is_down,
        is_repeat,
        key_name: resolve_key_name(vk, scan_code, extended),
        device_handle: dev_handle,
        device_name: dev_name,
        vid_pid,
    };
    let _ = ctx.app.emit("keyboard-tester-event", payload);
    // Swallow ALL keys while capture-all learning/recording is active.
    1
}

unsafe extern "system" fn on_tester_mouse_ll(
    code: i32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    if code != HC_ACTION as i32 || lparam == 0 {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let ms = unsafe { &*(lparam as *const MSLLHOOKSTRUCT) };
    if should_ignore_injected(ms.dwExtraInfo) {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let Some(decoded) = decode_mouse_message(wparam as u32, ms.mouseData) else {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    };
    let ptr = TESTER_CTX.with(|cell| cell.get());
    if ptr.is_null() {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }
    let ctx = unsafe { &mut *ptr };
    if !ctx.safety.active || !ctx.capture_cfg.record_mouse {
        return unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) };
    }

    ctx.safety.last_activity_ms = ctx.started.elapsed().as_millis() as u64;
    ctx.seq += 1;
    let payload = RawKeyEventPayload {
        seq: ctx.seq,
        timestamp_us: ctx.started.elapsed().as_micros() as u64,
        vk: decoded.vk,
        scan_code: 0,
        full_scan_code: 0,
        extended: false,
        is_down: decoded.is_down,
        is_repeat: false,
        key_name: mouse_vk_name(decoded.vk).unwrap_or("Mouse").to_string(),
        device_handle: "mouse".to_string(),
        device_name: "Mouse".to_string(),
        vid_pid: recent_mouse_device(),
    };
    let _ = ctx.app.emit("keyboard-tester-event", payload);
    // Never swallow mouse clicks while recording so the user can always click Stop.
    unsafe { CallNextHookEx(ptr::null_mut(), code, wparam, lparam) }
}

fn refresh_raw_device_map() -> HashMap<usize, RawKeyboardInfo> {
    let mut map = HashMap::new();
    for info in enumerate_raw_keyboards() {
        if let Ok(addr) = usize::from_str_radix(info.handle.trim_start_matches("0x"), 16) {
            map.insert(addr, info);
        }
    }
    map
}

unsafe extern "system" fn tester_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowLongPtrW(
        hwnd,
        windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
    ) as *mut TesterContext;

    if !ptr.is_null() {
        let ctx = unsafe { &mut *ptr };
        match msg {
            WM_INPUT_DEVICE_CHANGE => {
                ctx.devices = refresh_raw_device_map();
                return 0;
            }
            WM_TIMER if wparam == TESTER_TIMER_ID => {
                let now_ms = ctx.started.elapsed().as_millis() as u64;
                if let Some(reason) = ctx.safety.check_timers(now_ms) {
                    stop_capture_hooks(ctx, Some(reason));
                }
                return 0;
            }
            WM_INPUT => {
                handle_tester_wm_input(ctx, lparam as HRAWINPUT);
                return 0;
            }
            _ => {}
        }
    }
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

fn handle_tester_wm_input(ctx: &mut TesterContext, hraw: HRAWINPUT) {
    let mut size = 0u32;
    let header_size = size_of::<RAWINPUTHEADER>() as u32;
    unsafe {
        if GetRawInputData(hraw, RID_INPUT, ptr::null_mut(), &mut size, header_size) != 0
            || size == 0
            || size > 4096
        {
            return;
        }
    }
    let mut buf = keyboard_packet_buffer(size);
    let copied = unsafe {
        GetRawInputData(
            hraw,
            RID_INPUT,
            buf.as_mut_ptr() as *mut c_void,
            &mut size,
            header_size,
        )
    };
    if copied == u32::MAX || (copied as usize) < MIN_KEYBOARD_PACKET {
        return;
    }
    let raw = unsafe { &*(buf.as_ptr() as *const RAWINPUT) };
    if raw.header.dwType != RIM_TYPEKEYBOARD {
        return;
    }
    let kb = unsafe { raw.data.keyboard };
    // Windows sends sentinel VKey 0xFF for certain E0/E1 prefix packets; skip noise.
    if kb.VKey == 0xFF || kb.VKey == 0 {
        return;
    }

    let dev_addr = raw.header.hDevice as usize;
    if dev_addr != 0 && !ctx.devices.contains_key(&dev_addr) {
        ctx.devices = refresh_raw_device_map();
    }
    let (dev_handle, dev_name, vid_pid) = match ctx.devices.get(&dev_addr) {
        Some(info) => (info.handle.clone(), info.name.clone(), info.vid_pid.clone()),
        None => (format!("0x{dev_addr:X}"), "Keyboard".to_string(), None),
    };

    ctx.last_seen_device = Some((dev_handle.clone(), dev_name.clone(), vid_pid.clone()));
    remember_device(kb.VKey, vid_pid.clone());
    let is_down =
        (kb.Flags & RI_KEY_BREAK) == 0 && kb.Message != WM_KEYUP && kb.Message != WM_SYSKEYUP;
    let (scan_code, extended, full_scan_code) = compute_full_scan_code(kb.MakeCode, kb.Flags);
    let key_tuple = (dev_addr, kb.VKey, scan_code, extended);
    let is_repeat = if is_down {
        !ctx.pressed.insert(key_tuple)
    } else {
        ctx.pressed.remove(&key_tuple);
        false
    };
    ctx.seq += 1;
    let payload = RawKeyEventPayload {
        seq: ctx.seq,
        timestamp_us: ctx.started.elapsed().as_micros() as u64,
        vk: kb.VKey,
        scan_code,
        full_scan_code,
        extended,
        is_down,
        is_repeat,
        key_name: resolve_key_name(kb.VKey, scan_code, extended),
        device_handle: dev_handle,
        device_name: dev_name,
        vid_pid,
    };
    let _ = ctx.app.emit("keyboard-tester-event", payload);
}

// A keyboard packet is header + RAWKEYBOARD (40 bytes on x64), shorter than RAWINPUT,
// whose union is sized for RAWMOUSE; requiring size_of::<RAWINPUT>() dropped every key.
pub(super) const MIN_KEYBOARD_PACKET: usize =
    size_of::<RAWINPUTHEADER>() + size_of::<windows_sys::Win32::UI::Input::RAWKEYBOARD>();

/// Zeroed buffer at least as large as RAWINPUT, so casting it to &RAWINPUT stays in bounds.
pub(super) fn keyboard_packet_buffer(size: u32) -> Vec<u8> {
    vec![0u8; (size as usize).max(size_of::<RAWINPUT>())]
}

// Windows has one Raw Input destination per process and usage. While
// testing, the tester also supplies the source identity for remap matching.
#[derive(Default, Clone, Copy)]
struct KeyboardSinks {
    tester: usize,
    remap: usize,
}

impl KeyboardSinks {
    fn target(self) -> usize {
        if self.tester != 0 {
            self.tester
        } else {
            self.remap
        }
    }
}

pub(super) enum Sink {
    Tester,
    Remap,
}

pub(super) fn set_sink(which: Sink, hwnd: HWND) -> bool {
    static SINKS: Mutex<KeyboardSinks> = Mutex::new(KeyboardSinks {
        tester: 0,
        remap: 0,
    });
    let mut sinks = SINKS.lock().unwrap_or_else(|err| err.into_inner());
    let mut next = *sinks;
    match which {
        Sink::Tester => next.tester = hwnd as usize,
        Sink::Remap => next.remap = hwnd as usize,
    }
    let target = next.target();
    if target != sinks.target() {
        let flags = if target == 0 {
            RIDEV_REMOVE
        } else {
            RIDEV_INPUTSINK | RIDEV_DEVNOTIFY
        };
        let kb_device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 6,
            dwFlags: flags,
            hwndTarget: target as HWND,
        };
        if unsafe { RegisterRawInputDevices(&kb_device, 1, size_of::<RAWINPUTDEVICE>() as u32) } == 0
        {
            if hwnd.is_null() {
                *sinks = next;
            }
            return false;
        }
        let mouse_device = RAWINPUTDEVICE {
            usUsagePage: 1,
            usUsage: 2,
            dwFlags: flags,
            hwndTarget: target as HWND,
        };
        let _ = unsafe { RegisterRawInputDevices(&mouse_device, 1, size_of::<RAWINPUTDEVICE>() as u32) };
    }
    *sinks = next;
    true
}

type Source = (u16, Option<String>, Instant);
static LAST_SOURCE: Mutex<Option<Source>> = Mutex::new(None);
static LAST_MOUSE_SOURCE: Mutex<Option<(Option<String>, Instant)>> = Mutex::new(None);

pub(super) fn remember_device(vk: u16, id: Option<String>) {
    if let Ok(mut source) = LAST_SOURCE.lock() {
        *source = Some((vk, id, Instant::now()));
    }
}

pub(super) fn recent_device(vk: u16) -> Option<String> {
    let source = LAST_SOURCE.try_lock().ok()?;
    let (raw_vk, id, at) = source.as_ref()?;
    if at.elapsed() <= Duration::from_millis(40) && (*raw_vk == vk || *raw_vk == 0xFF) {
        id.clone()
    } else {
        None
    }
}

pub(super) fn remember_mouse_device(id: Option<String>) {
    if let Ok(mut source) = LAST_MOUSE_SOURCE.lock() {
        *source = Some((id, Instant::now()));
    }
}

pub(super) fn recent_mouse_device() -> Option<String> {
    let source = LAST_MOUSE_SOURCE.try_lock().ok()?;
    let (id, at) = source.as_ref()?;
    if at.elapsed() <= Duration::from_millis(40) {
        id.clone()
    } else {
        None
    }
}

fn tester_loop(
    app: AppHandle,
    pending_capture: Arc<Mutex<PendingCapturePayload>>,
    ready: mpsc::SyncSender<Result<u32, String>>,
) {
    unsafe {
        let mut msg: MSG = zeroed();
        PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);

        let class_name = wide_str("GearPulseKeyTesterSink");
        let hinst = GetModuleHandleW(ptr::null());
        let wc = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: 0,
            lpfnWndProc: Some(tester_wnd_proc),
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
            let _ = ready.send(Err("Failed to create Raw Input message window.".to_string()));
            return;
        }

        let mut ctx = Box::new(TesterContext {
            app,
            hwnd,
            started: Instant::now(),
            seq: 0,
            devices: refresh_raw_device_map(),
            pressed: HashSet::new(),
            last_seen_device: None,
            capture_cfg: CaptureAllConfig::default(),
            safety: CaptureSafetyState::default(),
            ll_kb_hook: ptr::null_mut(),
            ll_mouse_hook: ptr::null_mut(),
            timer_armed: false,
        });
        TESTER_CTX.with(|cell| cell.set((&mut *ctx) as *mut TesterContext));
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            (&mut *ctx) as *mut TesterContext as _, // i32 on 32-bit Windows, isize on 64-bit
        );

        if !set_sink(Sink::Tester, hwnd) {
            TESTER_CTX.with(|cell| cell.set(ptr::null_mut()));
            DestroyWindow(hwnd);
            let _ = ready.send(Err(
                "RegisterRawInputDevices failed for key tester.".to_string()
            ));
            return;
        }

        if ready.send(Ok(GetCurrentThreadId())).is_ok() {
            while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
                if msg.message == WM_TESTER_CAPTURE_SYNC {
                    let next = pending_capture.lock().ok().and_then(|mut g| g.take());
                    if let Some((cfg, kill)) = next {
                        apply_capture_config(&mut ctx, cfg, kill);
                    }
                    continue;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        stop_capture_hooks(&mut ctx, None);
        set_sink(Sink::Tester, ptr::null_mut());
        TESTER_CTX.with(|cell| cell.set(ptr::null_mut()));
        windows_sys::Win32::UI::WindowsAndMessaging::SetWindowLongPtrW(
            hwnd,
            windows_sys::Win32::UI::WindowsAndMessaging::GWLP_USERDATA,
            0,
        );
        DestroyWindow(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn keyboard_packets_shorter_than_rawinput_are_accepted() {
        assert!(MIN_KEYBOARD_PACKET < size_of::<RAWINPUT>());
        assert!(keyboard_packet_buffer(MIN_KEYBOARD_PACKET as u32).len() >= size_of::<RAWINPUT>());
    }

    #[test]
    fn preserves_device_routing_when_either_listener_closes() {
        let mut sinks = KeyboardSinks::default();
        sinks.remap = 2;
        assert_eq!(sinks.target(), 2);
        sinks.tester = 1;
        assert_eq!(sinks.target(), 1);
        sinks.remap = 0;
        assert_eq!(sinks.target(), 1);
        sinks.remap = 2;
        sinks.tester = 0;
        assert_eq!(sinks.target(), 2);
        sinks.remap = 0;
        assert_eq!(sinks.target(), 0);
    }
}
