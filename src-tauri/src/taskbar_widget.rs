//! Native Windows 10/11 taskbar battery strip.
//!
//! Draws device battery levels directly on the primary Windows taskbar (any
//! edge: bottom, top, left, right), just beside the notification tray, as a
//! layered, topmost tool window. Supports transparent mode and a themed rounded
//! pill backdrop for custom/translucent taskbars, auto-hide slide tracking via
//! WinEvent hooks, Explorer restart recovery (`TaskbarCreated`), DPI changes,
//! and fullscreen app hiding.

#![allow(dead_code)]

use std::sync::atomic::Ordering;
use std::sync::{Mutex, MutexGuard};

use crate::taskbar_dock::StripAnchor;

#[derive(Clone)]
pub struct TaskbarWidgetHandlers {
    pub on_click: std::sync::Arc<dyn Fn() + Send + Sync>,
    pub on_enter: std::sync::Arc<dyn Fn() + Send + Sync>,
    pub on_hover: std::sync::Arc<dyn Fn(StripAnchor) + Send + Sync>,
    pub on_leave: std::sync::Arc<dyn Fn() + Send + Sync>,
    pub on_right_click: std::sync::Arc<dyn Fn(StripAnchor) + Send + Sync>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TaskbarBatteryItem {
    /// "headset" | "mouse" | "keyboard" | "controller" | "other"
    pub kind: String,
    /// 0..=100
    pub percent: i32,
    pub charging: bool,
    pub low: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct TaskbarWidgetOptions {
    pub background: bool,
    pub compact: bool,
}

#[cfg(windows)]
pub struct TaskbarWidget {
    shared: std::sync::Arc<imp::Shared>,
    thread: Mutex<Option<std::thread::JoinHandle<()>>>,
}

#[cfg(not(windows))]
pub struct TaskbarWidget {
    visible: std::sync::atomic::AtomicBool,
    options: Mutex<TaskbarWidgetOptions>,
}

impl Default for TaskbarWidget {
    fn default() -> Self {
        Self::new()
    }
}

fn lock_mutex<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(windows)]
impl TaskbarWidget {
    pub fn new() -> Self {
        Self {
            shared: std::sync::Arc::new(imp::Shared::new()),
            thread: Mutex::new(None),
        }
    }

    pub fn start<F>(&self, on_click: F) -> Result<(), String>
    where
        F: Fn() + Send + Sync + 'static,
    {
        let noop = std::sync::Arc::new(|| {});
        let noop_anchor = std::sync::Arc::new(|_: StripAnchor| {});
        self.start_with_handlers(TaskbarWidgetHandlers {
            on_click: std::sync::Arc::new(on_click),
            on_enter: noop.clone(),
            on_hover: noop_anchor.clone(),
            on_leave: noop,
            on_right_click: noop_anchor,
        })
    }

    pub fn start_with_handlers(&self, handlers: TaskbarWidgetHandlers) -> Result<(), String> {
        let mut slot = lock_mutex(&self.thread);
        *lock_mutex(&self.shared.click) = Some(handlers.on_click);
        *lock_mutex(&self.shared.enter) = Some(handlers.on_enter);
        *lock_mutex(&self.shared.hover) = Some(handlers.on_hover);
        *lock_mutex(&self.shared.leave) = Some(handlers.on_leave);
        *lock_mutex(&self.shared.right_click) = Some(handlers.on_right_click);
        if slot.is_some() {
            return Ok(());
        }

        let shared = std::sync::Arc::clone(&self.shared);
        let (ready_tx, ready_rx) = std::sync::mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("gearpulse-taskbar-widget".to_owned())
            .spawn(move || imp::run(shared, ready_tx))
            .map_err(|error| format!("failed to spawn taskbar widget thread: {error}"))?;

        match ready_rx.recv() {
            Ok(Ok(())) => {
                *slot = Some(handle);
                Ok(())
            }
            Ok(Err(error)) => {
                let _ = handle.join();
                Err(error)
            }
            Err(_) => {
                let _ = handle.join();
                Err("taskbar widget thread exited during start".to_owned())
            }
        }
    }

    pub fn update(&self, items: Vec<TaskbarBatteryItem>) {
        *lock_mutex(&self.shared.items) = items;
        self.shared.post(imp::WM_APP_UPDATE);
    }

    pub fn set_visible(&self, visible: bool) {
        self.shared.visible.store(visible, Ordering::Release);
        self.shared.post(imp::WM_APP_UPDATE);
    }

    pub fn set_options(&self, options: TaskbarWidgetOptions) {
        *lock_mutex(&self.shared.options) = options;
        self.shared.post(imp::WM_APP_UPDATE);
    }

    pub fn options(&self) -> TaskbarWidgetOptions {
        *lock_mutex(&self.shared.options)
    }

    pub fn is_visible(&self) -> bool {
        self.shared.shown.load(Ordering::Acquire)
    }

    pub fn is_enabled(&self) -> bool {
        self.shared.visible.load(Ordering::Acquire)
    }

    pub fn hwnd(&self) -> isize {
        self.shared.hwnd.load(Ordering::Acquire)
    }

    pub fn stop(&self) {
        let handle = lock_mutex(&self.thread).take();
        if let Some(handle) = handle {
            self.shared.post(imp::WM_CLOSE);
            let _ = handle.join();
        }
        self.shared.shown.store(false, Ordering::Release);
    }
}

#[cfg(windows)]
impl Drop for TaskbarWidget {
    fn drop(&mut self) {
        self.stop();
    }
}

#[cfg(not(windows))]
impl TaskbarWidget {
    pub fn new() -> Self {
        Self {
            visible: std::sync::atomic::AtomicBool::new(false),
            options: Mutex::new(TaskbarWidgetOptions::default()),
        }
    }

    pub fn start<F>(&self, _on_click: F) -> Result<(), String>
    where
        F: Fn() + Send + Sync + 'static,
    {
        Ok(())
    }

    pub fn start_with_handlers(&self, _handlers: TaskbarWidgetHandlers) -> Result<(), String> {
        Ok(())
    }

    pub fn update(&self, _items: Vec<TaskbarBatteryItem>) {}

    pub fn set_visible(&self, visible: bool) {
        self.visible.store(visible, Ordering::Relaxed);
    }

    pub fn set_options(&self, options: TaskbarWidgetOptions) {
        *lock_mutex(&self.options) = options;
    }

    pub fn options(&self) -> TaskbarWidgetOptions {
        *lock_mutex(&self.options)
    }

    pub fn is_visible(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    pub fn is_enabled(&self) -> bool {
        self.visible.load(Ordering::Relaxed)
    }

    pub fn hwnd(&self) -> isize {
        0
    }

    pub fn stop(&self) {
        self.visible.store(false, Ordering::Relaxed);
    }
}

// ---------------------------------------------------------------------------
// Windows implementation
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod imp {
    #![allow(non_snake_case, non_camel_case_types)]

    use std::cell::{Cell, RefCell};
    use std::ffi::c_void;
    use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU16, AtomicU32, Ordering};
    use std::sync::{mpsc, Arc, Mutex, Once};

    use crate::taskbar_dock::{
        compute_strip_placement, vertical_strip_height, win as dock_win, ScreenRect, StripAnchor,
        StripMetrics, StripOrientation,
    };
    use crate::taskbar_flyout::HOVER_DELAY_MS;
    use crate::taskbar_render::gdi::{horizontal_width, PaintContext};

    use super::{lock_mutex, TaskbarBatteryItem, TaskbarWidgetOptions};

    pub const WM_CLOSE: u32 = 0x0010;
    pub const WM_APP_UPDATE: u32 = 0x8001;
    const WM_APP_REFRESH_GEOM: u32 = 0x8002;

    const WM_DESTROY: u32 = 0x0002;
    const WM_SETTINGCHANGE: u32 = 0x001A;
    const WM_ERASEBKGND: u32 = 0x0014;
    const WM_DISPLAYCHANGE: u32 = 0x007E;
    const WM_CONTEXTMENU: u32 = 0x007B;
    const WM_TIMER: u32 = 0x0113;
    const WM_MOUSEMOVE: u32 = 0x0200;
    const WM_LBUTTONUP: u32 = 0x0202;
    const WM_RBUTTONUP: u32 = 0x0205;
    const WM_MOUSEHOVER: u32 = 0x02A1;
    const WM_MOUSELEAVE: u32 = 0x02A3;
    const WM_DPICHANGED: u32 = 0x02E0;

    const TME_HOVER: u32 = 0x0000_0001;
    const TME_LEAVE: u32 = 0x0000_0002;

    const WS_POPUP: u32 = 0x8000_0000;
    const WS_EX_LAYERED: u32 = 0x0008_0000;
    const WS_EX_TOOLWINDOW: u32 = 0x0000_0080;
    const WS_EX_TOPMOST: u32 = 0x0000_0008;
    const WS_EX_NOACTIVATE: u32 = 0x0800_0000;
    const GWLP_USERDATA: i32 = -21;

    const HWND_TOPMOST: HWND = -1;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const SWP_SHOWWINDOW: u32 = 0x0040;
    const SWP_NOOWNERZORDER: u32 = 0x0200;
    const SW_SHOWNOACTIVATE: i32 = 4;
    const SW_HIDE: i32 = 0;

    const TIMER_ID: usize = 1;
    const FALLBACK_TIMER_MS: u32 = 350;

    type HWND = isize;
    type HCURSOR = isize;
    type HRGN = isize;
    type WPARAM = usize;
    type LPARAM = isize;
    type LRESULT = isize;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[repr(C)]
    struct MSG {
        hwnd: HWND,
        message: u32,
        w_param: WPARAM,
        l_param: LPARAM,
        time: u32,
        pt: POINT,
        l_private: u32,
    }

    #[repr(C)]
    struct WNDCLASSEXW {
        cb_size: u32,
        style: u32,
        lpfn_wnd_proc: Option<unsafe extern "system" fn(HWND, u32, WPARAM, LPARAM) -> LRESULT>,
        cb_cls_extra: i32,
        cb_wnd_extra: i32,
        h_instance: isize,
        h_icon: isize,
        h_cursor: HCURSOR,
        hbr_background: isize,
        lpsz_menu_name: *const u16,
        lpsz_class_name: *const u16,
        h_icon_sm: isize,
    }

    #[repr(C)]
    struct TRACKMOUSEEVENT {
        cb_size: u32,
        dw_flags: u32,
        hwnd_track: HWND,
        dw_hover_time: u32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn RegisterClassExW(class: *const WNDCLASSEXW) -> u16;
        fn CreateWindowExW(
            ex_style: u32,
            class_name: *const u16,
            window_name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            width: i32,
            height: i32,
            parent: HWND,
            menu: isize,
            instance: isize,
            param: *mut c_void,
        ) -> HWND;
        fn DefWindowProcW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT;
        fn DestroyWindow(hwnd: HWND) -> i32;
        fn GetMessageW(msg: *mut MSG, hwnd: HWND, min: u32, max: u32) -> i32;
        fn TranslateMessage(msg: *const MSG) -> i32;
        fn DispatchMessageW(msg: *const MSG) -> LRESULT;
        fn PostMessageW(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> i32;
        fn PostQuitMessage(code: i32);
        fn SetTimer(hwnd: HWND, id: usize, elapse: u32, proc: *const c_void) -> usize;
        fn KillTimer(hwnd: HWND, id: usize) -> i32;
        fn SetWindowPos(
            hwnd: HWND,
            after: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn ShowWindow(hwnd: HWND, cmd: i32) -> i32;
        fn GetWindowRect(hwnd: HWND, rect: *mut dock_win::RECT) -> i32;
        fn GetDpiForWindow(hwnd: HWND) -> u32;
        fn SetWindowRgn(hwnd: HWND, rgn: HRGN, redraw: i32) -> i32;
        fn LoadCursorW(instance: isize, name: *const u16) -> HCURSOR;
        fn TrackMouseEvent(event_track: *mut TRACKMOUSEEVENT) -> i32;
        #[cfg(target_pointer_width = "64")]
        fn GetWindowLongPtrW(hwnd: HWND, index: i32) -> isize;
        #[cfg(target_pointer_width = "64")]
        fn SetWindowLongPtrW(hwnd: HWND, index: i32, value: isize) -> isize;
        #[cfg(target_pointer_width = "32")]
        fn GetWindowLongW(hwnd: HWND, index: i32) -> i32;
        #[cfg(target_pointer_width = "32")]
        fn SetWindowLongW(hwnd: HWND, index: i32, value: i32) -> i32;
    }

    #[link(name = "gdi32")]
    extern "system" {
        fn CreateRectRgn(x1: i32, y1: i32, x2: i32, y2: i32) -> HRGN;
        fn DeleteObject(object: isize) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    #[derive(Clone, PartialEq, Eq)]
    struct RenderKey {
        items: Vec<TaskbarBatteryItem>,
        light: bool,
        dpi: u32,
        width: i32,
        height: i32,
        orientation: StripOrientation,
        options: TaskbarWidgetOptions,
    }

    pub struct Shared {
        pub(super) hwnd: AtomicIsize,
        pub(super) items: Mutex<Vec<TaskbarBatteryItem>>,
        pub(super) options: Mutex<TaskbarWidgetOptions>,
        pub(super) visible: AtomicBool,
        pub(super) shown: AtomicBool,
        pub(super) mouse_inside: AtomicBool,
        pub(super) geom_pending: AtomicBool,
        pub(super) taskbar_created_msg: AtomicU32,
        last_render: Mutex<Option<RenderKey>>,
        was_clipped: AtomicBool,
        pub(super) click: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
        pub(super) enter: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
        pub(super) hover: Mutex<Option<Arc<dyn Fn(StripAnchor) + Send + Sync>>>,
        pub(super) leave: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
        pub(super) right_click: Mutex<Option<Arc<dyn Fn(StripAnchor) + Send + Sync>>>,
    }

    impl Shared {
        pub fn new() -> Self {
            Self {
                hwnd: AtomicIsize::new(0),
                items: Mutex::new(Vec::new()),
                options: Mutex::new(TaskbarWidgetOptions::default()),
                visible: AtomicBool::new(true),
                shown: AtomicBool::new(false),
                mouse_inside: AtomicBool::new(false),
                geom_pending: AtomicBool::new(false),
                taskbar_created_msg: AtomicU32::new(0),
                last_render: Mutex::new(None),
                was_clipped: AtomicBool::new(false),
                click: Mutex::new(None),
                enter: Mutex::new(None),
                hover: Mutex::new(None),
                leave: Mutex::new(None),
                right_click: Mutex::new(None),
            }
        }

        pub(super) fn post(&self, msg: u32) {
            let hwnd = self.hwnd.load(Ordering::Acquire);
            if hwnd != 0 {
                unsafe {
                    PostMessageW(hwnd, msg, 0, 0);
                }
            }
        }
    }

    thread_local! {
        static TL_HWND: Cell<HWND> = const { Cell::new(0) };
        static TL_TASKBAR_HWND: Cell<HWND> = const { Cell::new(0) };
        static TL_WATCHER: RefCell<Option<dock_win::WinEventWatcher>> = const { RefCell::new(None) };
    }

    unsafe extern "system" fn win_event_proc(
        _hook: dock_win::HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        _id_child: i32,
        _id_event_thread: u32,
        _dwms_event_time: u32,
    ) {
        let widget_hwnd = TL_HWND.with(|c| c.get());
        if widget_hwnd == 0 {
            return;
        }
        let relevant = if event == dock_win::EVENT_SYSTEM_FOREGROUND {
            true
        } else {
            id_object == dock_win::OBJID_WINDOW
                && (hwnd == TL_TASKBAR_HWND.with(|c| c.get()) || hwnd == 0)
        };
        if !relevant {
            return;
        }
        if let Some(shared) = borrow_shared(widget_hwnd) {
            if !shared.geom_pending.swap(true, Ordering::AcqRel) {
                PostMessageW(widget_hwnd, WM_APP_REFRESH_GEOM, 0, 0);
            }
        }
    }

    pub fn run(shared: Arc<Shared>, ready: mpsc::Sender<Result<(), String>>) {
        let created_msg = unsafe { dock_win::register_taskbar_created_msg() };
        shared.taskbar_created_msg.store(created_msg, Ordering::Release);

        let hwnd = match unsafe { create_window(&shared) } {
            Ok(hwnd) => hwnd,
            Err(error) => {
                let _ = ready.send(Err(error));
                return;
            }
        };
        shared.hwnd.store(hwnd, Ordering::Release);
        TL_HWND.with(|c| c.set(hwnd));
        TL_WATCHER
            .with(|w| *w.borrow_mut() = Some(unsafe { dock_win::WinEventWatcher::new(win_event_proc) }));

        unsafe {
            refresh(&shared, hwnd, true);
        }
        let _ = ready.send(Ok(()));

        unsafe {
            let mut msg = std::mem::zeroed::<MSG>();
            loop {
                let result = GetMessageW(&mut msg, 0, 0, 0);
                if result <= 0 {
                    break;
                }
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        TL_WATCHER.with(|w| *w.borrow_mut() = None);
        TL_HWND.with(|c| c.set(0));
        TL_TASKBAR_HWND.with(|c| c.set(0));
        shared.hwnd.store(0, Ordering::Release);
        shared.shown.store(false, Ordering::Release);
    }

    unsafe fn create_window(shared: &Arc<Shared>) -> Result<HWND, String> {
        static REGISTER: Once = Once::new();
        static ATOM: AtomicU16 = AtomicU16::new(0);

        let instance = GetModuleHandleW(std::ptr::null());
        if instance == 0 {
            return Err("GetModuleHandleW returned NULL".to_owned());
        }
        let class = dock_win::wstr("GearPulseTaskbarWidget");
        REGISTER.call_once(|| {
            let wc = WNDCLASSEXW {
                cb_size: std::mem::size_of::<WNDCLASSEXW>() as u32,
                style: 0,
                lpfn_wnd_proc: Some(wnd_proc),
                cb_cls_extra: 0,
                cb_wnd_extra: 0,
                h_instance: instance,
                h_icon: 0,
                h_cursor: LoadCursorW(0, 32512 as *const u16),
                hbr_background: 0,
                lpsz_menu_name: std::ptr::null(),
                lpsz_class_name: class.as_ptr(),
                h_icon_sm: 0,
            };
            ATOM.store(RegisterClassExW(&wc), Ordering::Release);
        });
        if ATOM.load(Ordering::Acquire) == 0 {
            return Err("RegisterClassExW failed".to_owned());
        }

        let title = dock_win::wstr("GearPulse battery");
        let ex_style = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
        let hwnd = CreateWindowExW(
            ex_style,
            class.as_ptr(),
            title.as_ptr(),
            WS_POPUP,
            0,
            0,
            1,
            1,
            0,
            0,
            instance,
            std::ptr::null_mut(),
        );
        if hwnd == 0 {
            return Err("CreateWindowExW failed".to_owned());
        }

        let raw = Arc::into_raw(Arc::clone(shared));
        set_user_data(hwnd, raw as isize);
        SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, 0x0002 | 0x0001 | SWP_NOACTIVATE);
        SetTimer(hwnd, TIMER_ID, FALLBACK_TIMER_MS, std::ptr::null());
        Ok(hwnd)
    }

    unsafe extern "system" fn wnd_proc(
        hwnd: HWND,
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    ) -> LRESULT {
        if let Some(shared) = borrow_shared(hwnd) {
            let created_msg = shared.taskbar_created_msg.load(Ordering::Relaxed);
            if created_msg != 0 && msg == created_msg {
                *lock_mutex(&shared.last_render) = None;
                refresh(shared, hwnd, true);
                return 0;
            }
        }
        match msg {
            WM_CLOSE => {
                DestroyWindow(hwnd);
                0
            }
            WM_DESTROY => {
                KillTimer(hwnd, TIMER_ID);
                let raw = get_user_data(hwnd);
                if raw != 0 {
                    set_user_data(hwnd, 0);
                    drop(Arc::from_raw(raw as *const Shared));
                }
                PostQuitMessage(0);
                0
            }
            WM_TIMER if wparam == TIMER_ID => {
                if let Some(shared) = borrow_shared(hwnd) {
                    refresh(shared, hwnd, false);
                }
                0
            }
            WM_APP_UPDATE => {
                if let Some(shared) = borrow_shared(hwnd) {
                    refresh(shared, hwnd, false);
                }
                0
            }
            WM_APP_REFRESH_GEOM => {
                if let Some(shared) = borrow_shared(hwnd) {
                    shared.geom_pending.store(false, Ordering::Release);
                    refresh(shared, hwnd, false);
                }
                0
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE | WM_SETTINGCHANGE => {
                if let Some(shared) = borrow_shared(hwnd) {
                    *lock_mutex(&shared.last_render) = None;
                    refresh(shared, hwnd, true);
                }
                0
            }
            WM_MOUSEMOVE => {
                if let Some(shared) = borrow_shared(hwnd) {
                    if !shared.mouse_inside.swap(true, Ordering::Relaxed) {
                        let mut tme = TRACKMOUSEEVENT {
                            cb_size: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dw_flags: TME_HOVER | TME_LEAVE,
                            hwnd_track: hwnd,
                            dw_hover_time: HOVER_DELAY_MS,
                        };
                        TrackMouseEvent(&mut tme);
                        if let Some(callback) = lock_mutex(&shared.enter).clone() {
                            callback();
                        }
                    }
                }
                0
            }
            WM_MOUSEHOVER => {
                if let Some(shared) = borrow_shared(hwnd) {
                    if shared.mouse_inside.load(Ordering::Relaxed) {
                        if let Some(anchor) = current_anchor(hwnd) {
                            if let Some(callback) = lock_mutex(&shared.hover).clone() {
                                callback(anchor);
                            }
                        }
                    }
                }
                0
            }
            WM_MOUSELEAVE => {
                if let Some(shared) = borrow_shared(hwnd) {
                    shared.mouse_inside.store(false, Ordering::Relaxed);
                    if let Some(callback) = lock_mutex(&shared.leave).clone() {
                        callback();
                    }
                }
                0
            }
            WM_LBUTTONUP => {
                if let Some(shared) = borrow_shared(hwnd) {
                    if let Some(callback) = lock_mutex(&shared.click).clone() {
                        callback();
                    }
                }
                0
            }
            WM_RBUTTONUP => {
                if let Some(shared) = borrow_shared(hwnd) {
                    if let Some(anchor) = current_anchor(hwnd) {
                        if let Some(callback) = lock_mutex(&shared.right_click).clone() {
                            callback(anchor);
                        }
                    }
                }
                0
            }
            WM_CONTEXTMENU if lparam == -1 => {
                if let Some(shared) = borrow_shared(hwnd) {
                    if let Some(anchor) = current_anchor(hwnd) {
                        if let Some(callback) = lock_mutex(&shared.right_click).clone() {
                            callback(anchor);
                        }
                    }
                }
                0
            }
            WM_ERASEBKGND => 1,
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }

    unsafe fn current_anchor(hwnd: HWND) -> Option<StripAnchor> {
        let mut rect = dock_win::RECT::default();
        if GetWindowRect(hwnd, &mut rect) == 0 {
            return None;
        }
        let mut dpi = GetDpiForWindow(hwnd);
        if dpi == 0 {
            dpi = 96;
        }
        Some(StripAnchor {
            rect: ScreenRect::from(rect),
            dpi,
        })
    }

    unsafe fn refresh(shared: &Shared, hwnd: HWND, force_repaint: bool) {
        let items = lock_mutex(&shared.items).clone();
        let options = *lock_mutex(&shared.options);
        let requested = shared.visible.load(Ordering::Acquire);
        if !requested || items.is_empty() {
            hide(hwnd, shared);
            return;
        }
        let Some(info) = dock_win::inspect_primary_taskbar() else {
            hide(hwnd, shared);
            return;
        };
        TL_TASKBAR_HWND.with(|c| c.set(info.hwnd));
        TL_WATCHER.with(|w| {
            if let Some(watcher) = w.borrow_mut().as_mut() {
                watcher.ensure_taskbar_pid(info.pid);
            }
        });

        if !info.shown || dock_win::is_foreground_fullscreen_for_taskbar(&info) {
            hide(hwnd, shared);
            return;
        }
        if paint_or_move(shared, hwnd, &info, &items, options, force_repaint).is_err() {
            hide(hwnd, shared);
        }
    }

    unsafe fn hide(hwnd: HWND, shared: &Shared) {
        if shared.shown.swap(false, Ordering::Release) {
            ShowWindow(hwnd, SW_HIDE);
        }
        if shared.mouse_inside.swap(false, Ordering::Relaxed) {
            if let Some(callback) = lock_mutex(&shared.leave).clone() {
                callback();
            }
        }
    }

    unsafe fn apply_clip_region(hwnd: HWND, shared: &Shared, clip: Option<ScreenRect>) {
        match clip {
            Some(r) => {
                let rgn = CreateRectRgn(r.left, r.top, r.right, r.bottom);
                if rgn != 0 {
                    if SetWindowRgn(hwnd, rgn, 1) == 0 {
                        DeleteObject(rgn);
                    } else {
                        shared.was_clipped.store(true, Ordering::Relaxed);
                    }
                }
            }
            None => {
                if shared.was_clipped.swap(false, Ordering::Relaxed) {
                    SetWindowRgn(hwnd, 0, 1);
                }
            }
        }
    }

    unsafe fn paint_or_move(
        shared: &Shared,
        hwnd: HWND,
        info: &dock_win::TaskbarInfo,
        items: &[TaskbarBatteryItem],
        options: TaskbarWidgetOptions,
        force_repaint: bool,
    ) -> Result<(), String> {
        let light = dock_win::taskbar_is_light();
        let metrics = StripMetrics::for_dpi(info.dpi, options.compact);
        let ctx = PaintContext::new(metrics.font_px)?;
        let measured = ctx.measure(items, light, metrics.font_px);

        let horizontal = info.edge.is_horizontal();
        let max_text_h = measured
            .iter()
            .map(|i| i.text_height)
            .max()
            .unwrap_or(metrics.font_px);
        let row_h = metrics.icon_px.max(max_text_h);
        let stacked_narrow = !horizontal
            && measured.iter().any(|i| {
                metrics.icon_px + metrics.icon_text_gap + i.text_width + 4 > info.bar_rect.width()
            });
        let vertical_row_h = if stacked_narrow {
            metrics.icon_px + 2 + max_text_h
        } else {
            row_h
        };

        let content_w = if horizontal {
            horizontal_width(&measured, metrics)
        } else {
            info.bar_rect.width()
        };
        let content_h = if horizontal {
            info.bar_rect.height()
        } else {
            vertical_strip_height(measured.len(), vertical_row_h, metrics.item_gap, metrics.pad_y)
        };

        let placement = compute_strip_placement(
            info.bar_rect,
            info.monitor_rect,
            info.tray_rect,
            info.edge,
            info.rtl,
            content_w,
            content_h,
            metrics,
        )
        .ok_or_else(|| "not enough room for the taskbar strip".to_owned())?;

        let key = RenderKey {
            items: items.to_vec(),
            light,
            dpi: info.dpi,
            width: placement.width,
            height: placement.height,
            orientation: placement.orientation,
            options,
        };

        let already_rendered = !force_repaint
            && shared.shown.load(Ordering::Acquire)
            && lock_mutex(&shared.last_render).as_ref() == Some(&key);

        if already_rendered {
            apply_clip_region(hwnd, shared, placement.local_clip);
            SetWindowPos(
                hwnd,
                HWND_TOPMOST,
                placement.x,
                placement.y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
            );
            return Ok(());
        }

        ctx.render_and_upload(
            hwnd,
            items,
            &measured,
            placement,
            metrics,
            light,
            options,
            vertical_row_h,
            stacked_narrow,
        )?;
        apply_clip_region(hwnd, shared, placement.local_clip);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetWindowPos(
            hwnd,
            HWND_TOPMOST,
            placement.x,
            placement.y,
            placement.width,
            placement.height,
            SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW,
        );
        *lock_mutex(&shared.last_render) = Some(key);
        shared.shown.store(true, Ordering::Release);
        Ok(())
    }

    unsafe fn set_user_data(hwnd: HWND, value: isize) {
        #[cfg(target_pointer_width = "64")]
        {
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, value);
        }
        #[cfg(target_pointer_width = "32")]
        {
            SetWindowLongW(hwnd, GWLP_USERDATA, value as i32);
        }
    }

    unsafe fn get_user_data(hwnd: HWND) -> isize {
        #[cfg(target_pointer_width = "64")]
        {
            return GetWindowLongPtrW(hwnd, GWLP_USERDATA);
        }
        #[cfg(target_pointer_width = "32")]
        {
            return GetWindowLongW(hwnd, GWLP_USERDATA) as isize;
        }
    }

    unsafe fn borrow_shared(hwnd: HWND) -> Option<&'static Shared> {
        let raw = get_user_data(hwnd);
        if raw == 0 {
            None
        } else {
            Some(&*(raw as *const Shared))
        }
    }
}
