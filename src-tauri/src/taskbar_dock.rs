//! Pure taskbar geometry, edge/multi-monitor docking, auto-hide & fullscreen
//! detection, and Win32 shell/WinEvent inspection helpers.

#![allow(dead_code)]

// ---------------------------------------------------------------------------
// Pure geometry & layout types
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl ScreenRect {
    pub fn width(self) -> i32 {
        (self.right - self.left).max(0)
    }

    pub fn height(self) -> i32 {
        (self.bottom - self.top).max(0)
    }

    pub fn contains(self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    pub fn intersect(self, other: Self) -> Self {
        Self {
            left: self.left.max(other.left),
            top: self.top.max(other.top),
            right: self.right.min(other.right),
            bottom: self.bottom.min(other.bottom),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripAnchor {
    pub rect: ScreenRect,
    pub dpi: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskbarEdge {
    Left,
    Top,
    Right,
    Bottom,
}

impl TaskbarEdge {
    pub fn is_horizontal(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }

    pub fn is_vertical(self) -> bool {
        matches!(self, Self::Left | Self::Right)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StripOrientation {
    Horizontal,
    Vertical,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripMetrics {
    pub icon_px: i32,
    pub icon_text_gap: i32,
    pub item_gap: i32,
    pub pad_x: i32,
    pub pad_y: i32,
    pub font_px: i32,
    pub gap_to_tray: i32,
    pub pill_inset: i32,
    pub pill_radius: i32,
}

impl StripMetrics {
    pub fn for_dpi(dpi: u32, compact: bool) -> Self {
        if compact {
            Self {
                icon_px: scale_px(13, dpi, 10),
                icon_text_gap: scale_px(3, dpi, 2),
                item_gap: scale_px(6, dpi, 3),
                pad_x: scale_px(6, dpi, 3),
                pad_y: scale_px(5, dpi, 3),
                font_px: scale_px(11, dpi, 9),
                gap_to_tray: scale_px(2, dpi, 1),
                pill_inset: scale_px(4, dpi, 2),
                pill_radius: scale_px(8, dpi, 5),
            }
        } else {
            Self {
                icon_px: scale_px(16, dpi, 12),
                icon_text_gap: scale_px(4, dpi, 2),
                item_gap: scale_px(8, dpi, 4),
                pad_x: scale_px(8, dpi, 4),
                pad_y: scale_px(6, dpi, 4),
                font_px: scale_px(13, dpi, 11),
                gap_to_tray: scale_px(2, dpi, 1),
                pill_inset: scale_px(5, dpi, 2),
                pill_radius: scale_px(9, dpi, 6),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StripPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
    pub orientation: StripOrientation,
    /// Window-local clip rect when an auto-hide taskbar partially slides off the
    /// monitor edge (prevents bleeding onto an adjacent monitor).
    pub local_clip: Option<ScreenRect>,
}

/// DPI-scaled integer pixel size with a hard lower bound.
pub fn scale_px(base: i32, dpi: u32, minimum: i32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    let scaled = (base as f64 * dpi as f64 / 96.0).round() as i32;
    scaled.max(minimum)
}

/// Width of a horizontal strip for the given measured label widths.
pub fn horizontal_strip_width(
    text_widths: &[i32],
    icon_px: i32,
    icon_text_gap: i32,
    item_gap: i32,
    pad_x: i32,
) -> i32 {
    let count = text_widths.len() as i32;
    if count == 0 {
        return 0;
    }
    let text: i32 = text_widths.iter().copied().sum();
    pad_x * 2 + icon_px * count + icon_text_gap * count + text + item_gap * (count - 1)
}

/// Height of a vertical strip for `count` items stacked vertically.
pub fn vertical_strip_height(
    count: usize,
    row_height: i32,
    item_gap: i32,
    pad_y: i32,
) -> i32 {
    let count = count as i32;
    if count == 0 {
        return 0;
    }
    pad_y * 2 + row_height * count + item_gap * (count - 1)
}

/// Detects which monitor edge the primary taskbar sits on.
/// Uses `SHAppBarMessage(ABM_GETTASKBARPOS).uEdge` when consistent with the
/// taskbar aspect ratio, and falls back to geometry against `monitor`.
pub fn detect_taskbar_edge(
    bar: ScreenRect,
    monitor: ScreenRect,
    abm_edge: Option<u32>,
) -> TaskbarEdge {
    let horizontal = bar.width() >= bar.height();
    if let Some(edge) = abm_edge {
        match edge {
            0 if !horizontal => return TaskbarEdge::Left,
            1 if horizontal => return TaskbarEdge::Top,
            2 if !horizontal => return TaskbarEdge::Right,
            3 if horizontal => return TaskbarEdge::Bottom,
            _ => {}
        }
    }
    if horizontal {
        let dist_top = (bar.top - monitor.top).abs();
        let dist_bottom = (monitor.bottom - bar.bottom).abs();
        if dist_top < dist_bottom {
            TaskbarEdge::Top
        } else {
            TaskbarEdge::Bottom
        }
    } else {
        let dist_left = (bar.left - monitor.left).abs();
        let dist_right = (monitor.right - bar.right).abs();
        if dist_left <= dist_right {
            TaskbarEdge::Left
        } else {
            TaskbarEdge::Right
        }
    }
}

/// Returns true when enough of the taskbar is visible on `monitor` to show the
/// strip. For auto-hide taskbars, a hidden 2px trigger sliver returns `false`,
/// while sliding in past ~12px (scaled) returns `true` so the strip slides
/// together with the taskbar.
pub fn is_taskbar_visible_on_monitor(
    bar: ScreenRect,
    monitor: ScreenRect,
    edge: TaskbarEdge,
    auto_hide: bool,
    dpi: u32,
) -> bool {
    let bw = bar.width();
    let bh = bar.height();
    if bw < 8 || bh < 8 {
        return false;
    }
    let overlap = bar.intersect(monitor);
    if overlap.width() <= 0 || overlap.height() <= 0 {
        return false;
    }
    if auto_hide {
        let min_exposed = scale_px(12, dpi, 8);
        let (exposed, thickness) = if edge.is_horizontal() {
            (overlap.height(), bh)
        } else {
            (overlap.width(), bw)
        };
        let min_span = if edge.is_horizontal() {
            overlap.width() * 2 >= bw
        } else {
            overlap.height() * 2 >= bh
        };
        exposed >= min_exposed && exposed * 2 >= thickness && min_span
    } else {
        let visible_area = overlap.width() as i64 * overlap.height() as i64;
        let total_area = bw as i64 * bh as i64;
        visible_area * 2 >= total_area
    }
}

/// Pure fullscreen check for the foreground window relative to the taskbar's
/// monitor. Maximized desktop windows when auto-hide is enabled are NOT treated
/// as fullscreen so the strip stays visible when the user reveals the taskbar.
pub fn is_foreground_fullscreen(
    fg_rect: ScreenRect,
    monitor: ScreenRect,
    fg_is_zoomed: bool,
    fg_has_caption: bool,
    auto_hide: bool,
    quns_fullscreen: bool,
) -> bool {
    if fg_rect.width() < 8 || fg_rect.height() < 8 {
        return false;
    }
    let covers_monitor = fg_rect.left <= monitor.left + 1
        && fg_rect.top <= monitor.top + 1
        && fg_rect.right >= monitor.right - 1
        && fg_rect.bottom >= monitor.bottom - 1;
    if !covers_monitor {
        return false;
    }
    if quns_fullscreen {
        return true;
    }
    // A maximized window with a standard titlebar or on an auto-hide taskbar
    // (where rc_work == rc_monitor) is a regular maximized app, not fullscreen.
    if fg_is_zoomed && (fg_has_caption || auto_hide) {
        return false;
    }
    true
}

/// Computes the exact screen placement for the battery strip on any taskbar edge.
pub fn compute_strip_placement(
    bar: ScreenRect,
    monitor: ScreenRect,
    tray_rect: Option<ScreenRect>,
    edge: TaskbarEdge,
    rtl: bool,
    content_width: i32,
    content_height: i32,
    metrics: StripMetrics,
) -> Option<StripPlacement> {
    if bar.width() < 8 || bar.height() < 8 {
        return None;
    }

    let (x, y, width, height, orientation) = if edge.is_horizontal() {
        let width = content_width.max(1);
        let height = bar.height();
        let x = match (tray_rect, rtl) {
            (Some(tray), true) => tray.right + metrics.gap_to_tray,
            (Some(tray), false) => tray.left - width - metrics.gap_to_tray,
            (None, true) => bar.left + metrics.pad_x,
            (None, false) => bar.right - width - metrics.pad_x,
        };
        if x < bar.left || x + width > bar.right {
            return None;
        }
        (x, bar.top, width, height, StripOrientation::Horizontal)
    } else {
        let width = bar.width();
        let height = content_height.max(1);
        let y = match tray_rect {
            Some(tray) => tray.top - height - metrics.gap_to_tray,
            None => bar.bottom - height - metrics.pad_y,
        };
        if y < bar.top || y + height > bar.bottom {
            return None;
        }
        (bar.left, y, width, height, StripOrientation::Vertical)
    };

    let strip_rect = ScreenRect {
        left: x,
        top: y,
        right: x + width,
        bottom: y + height,
    };
    let overlap = strip_rect.intersect(monitor);
    if overlap.width() <= 0 || overlap.height() <= 0 {
        return None;
    }
    let local_clip = if overlap != strip_rect {
        Some(ScreenRect {
            left: overlap.left - x,
            top: overlap.top - y,
            right: overlap.right - x,
            bottom: overlap.bottom - y,
        })
    } else {
        None
    };

    Some(StripPlacement {
        x,
        y,
        width,
        height,
        orientation,
        local_clip,
    })
}

// ---------------------------------------------------------------------------
// Win32 shell & WinEvent inspection
// ---------------------------------------------------------------------------

#[cfg(windows)]
pub mod win {
    #![allow(non_snake_case, non_camel_case_types)]

    use std::ffi::c_void;

    use super::{
        detect_taskbar_edge, is_foreground_fullscreen, is_taskbar_visible_on_monitor, ScreenRect,
        StripAnchor, TaskbarEdge,
    };

    pub type HWND = isize;
    pub type HMONITOR = isize;
    pub type HWINEVENTHOOK = isize;
    type HKEY = isize;

    const MONITOR_DEFAULTTONEAREST: u32 = 2;
    const ABM_GETSTATE: u32 = 0x0000_0004;
    const ABM_GETTASKBARPOS: u32 = 0x0000_0005;
    const ABS_AUTOHIDE: usize = 0x0000_0001;

    const GWL_STYLE: i32 = -16;
    const GWL_EXSTYLE: i32 = -20;
    const WS_CAPTION: u32 = 0x00C0_0000;
    const WS_EX_LAYOUTRTL: u32 = 0x0040_0000;

    const RRF_RT_REG_DWORD: u32 = 0x0000_0010;
    const HKEY_CURRENT_USER: HKEY = 0x8000_0001u32 as isize;
    const ERROR_SUCCESS: i32 = 0;

    pub const EVENT_SYSTEM_FOREGROUND: u32 = 0x0003;
    pub const EVENT_OBJECT_SHOW: u32 = 0x8002;
    pub const EVENT_OBJECT_HIDE: u32 = 0x8003;
    pub const EVENT_OBJECT_LOCATIONCHANGE: u32 = 0x800B;
    pub const OBJID_WINDOW: i32 = 0;
    const WINEVENT_OUTOFCONTEXT: u32 = 0x0000;
    const WINEVENT_SKIPOWNPROCESS: u32 = 0x0002;

    const QUNS_BUSY: i32 = 2;
    const QUNS_RUNNING_D3D_FULL_SCREEN: i32 = 3;
    const QUNS_PRESENTATION_MODE: i32 = 4;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct RECT {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    impl From<RECT> for ScreenRect {
        fn from(r: RECT) -> Self {
            Self {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            }
        }
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct MONITORINFO {
        cb_size: u32,
        rc_monitor: RECT,
        rc_work: RECT,
        dw_flags: u32,
    }

    #[repr(C)]
    #[derive(Default)]
    struct APPBARDATA {
        cb_size: u32,
        hwnd: HWND,
        u_callback_message: u32,
        u_edge: u32,
        rc: RECT,
        l_param: isize,
    }

    type WinEventProc = unsafe extern "system" fn(
        hook: HWINEVENTHOOK,
        event: u32,
        hwnd: HWND,
        id_object: i32,
        id_child: i32,
        id_event_thread: u32,
        dwms_event_time: u32,
    );

    #[link(name = "user32")]
    extern "system" {
        fn FindWindowW(class: *const u16, name: *const u16) -> HWND;
        fn FindWindowExW(parent: HWND, after: HWND, class: *const u16, name: *const u16) -> HWND;
        fn EnumChildWindows(
            parent: HWND,
            lp_enum_func: unsafe extern "system" fn(HWND, isize) -> i32,
            l_param: isize,
        ) -> i32;
        fn GetWindowRect(hwnd: HWND, rect: *mut RECT) -> i32;
        fn IsWindowVisible(hwnd: HWND) -> i32;
        fn IsZoomed(hwnd: HWND) -> i32;
        fn GetWindowLongW(hwnd: HWND, index: i32) -> i32;
        fn GetForegroundWindow() -> HWND;
        fn GetWindowThreadProcessId(hwnd: HWND, pid: *mut u32) -> u32;
        fn GetClassNameW(hwnd: HWND, buffer: *mut u16, max: i32) -> i32;
        fn MonitorFromWindow(hwnd: HWND, flags: u32) -> HMONITOR;
        fn MonitorFromRect(rect: *const RECT, flags: u32) -> HMONITOR;
        fn GetMonitorInfoW(monitor: HMONITOR, info: *mut MONITORINFO) -> i32;
        fn GetDpiForWindow(hwnd: HWND) -> u32;
        fn RegisterWindowMessageW(string: *const u16) -> u32;
        fn SetWinEventHook(
            event_min: u32,
            event_max: u32,
            hmod_win_event_proc: isize,
            pfn_win_event_proc: WinEventProc,
            id_process: u32,
            id_thread: u32,
            dw_flags: u32,
        ) -> HWINEVENTHOOK;
        fn UnhookWinEvent(hook: HWINEVENTHOOK) -> i32;
    }

    #[link(name = "shell32")]
    extern "system" {
        fn SHAppBarMessage(message: u32, data: *mut APPBARDATA) -> usize;
        fn SHQueryUserNotificationState(state: *mut i32) -> i32;
    }

    #[link(name = "advapi32")]
    extern "system" {
        fn RegGetValueW(
            key: HKEY,
            sub_key: *const u16,
            value: *const u16,
            flags: u32,
            kind: *mut u32,
            data: *mut c_void,
            data_size: *mut u32,
        ) -> i32;
    }

    pub fn wstr(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    #[derive(Debug, Clone, Copy)]
    pub struct TaskbarInfo {
        pub hwnd: HWND,
        pub pid: u32,
        pub bar_rect: ScreenRect,
        pub tray_rect: Option<ScreenRect>,
        pub monitor: HMONITOR,
        pub monitor_rect: ScreenRect,
        pub edge: TaskbarEdge,
        pub auto_hide: bool,
        pub dpi: u32,
        pub rtl: bool,
        pub shown: bool,
    }

    pub unsafe fn register_taskbar_created_msg() -> u32 {
        let name = wstr("TaskbarCreated");
        RegisterWindowMessageW(name.as_ptr())
    }

    unsafe fn find_descendant_by_class(parent: HWND, target_class: &str) -> HWND {
        let target_wide = wstr(target_class);
        let direct = FindWindowExW(parent, 0, target_wide.as_ptr(), std::ptr::null());
        if direct != 0 {
            return direct;
        }
        struct Search {
            target: Vec<u16>,
            found: HWND,
        }
        unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: isize) -> i32 {
            let search = &mut *(lparam as *mut Search);
            let mut buf = [0u16; 64];
            let len = GetClassNameW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
            if len > 0 && &buf[..len as usize] == &search.target[..search.target.len() - 1] {
                search.found = hwnd;
                return 0;
            }
            1
        }
        let mut search = Search {
            target: target_wide,
            found: 0,
        };
        EnumChildWindows(parent, enum_proc, &mut search as *mut Search as isize);
        search.found
    }

    /// Locates the primary Windows taskbar (`Shell_TrayWnd`), preferring one
    /// that hosts `TrayNotifyWnd` (handles custom taskbar mods).
    unsafe fn find_taskbar_hwnd() -> Option<HWND> {
        let class = wstr("Shell_TrayWnd");
        let first = FindWindowW(class.as_ptr(), std::ptr::null());
        if first != 0 && find_descendant_by_class(first, "TrayNotifyWnd") != 0 {
            return Some(first);
        }
        let mut current = FindWindowExW(0, 0, class.as_ptr(), std::ptr::null());
        while current != 0 {
            if find_descendant_by_class(current, "TrayNotifyWnd") != 0 {
                return Some(current);
            }
            current = FindWindowExW(0, current, class.as_ptr(), std::ptr::null());
        }
        if first != 0 {
            Some(first)
        } else {
            None
        }
    }

    pub unsafe fn query_auto_hide(taskbar: HWND) -> bool {
        let mut abd = APPBARDATA {
            cb_size: std::mem::size_of::<APPBARDATA>() as u32,
            hwnd: taskbar,
            ..Default::default()
        };
        (SHAppBarMessage(ABM_GETSTATE, &mut abd) & ABS_AUTOHIDE) != 0
    }

    unsafe fn query_appbar_edge(taskbar: HWND) -> Option<u32> {
        let mut abd = APPBARDATA {
            cb_size: std::mem::size_of::<APPBARDATA>() as u32,
            hwnd: taskbar,
            ..Default::default()
        };
        if SHAppBarMessage(ABM_GETTASKBARPOS, &mut abd) != 0 {
            Some(abd.u_edge)
        } else {
            None
        }
    }

    pub unsafe fn inspect_primary_taskbar() -> Option<TaskbarInfo> {
        let taskbar = find_taskbar_hwnd()?;
        let mut pid = 0u32;
        GetWindowThreadProcessId(taskbar, &mut pid);

        let mut bar = RECT::default();
        if GetWindowRect(taskbar, &mut bar) == 0 {
            return None;
        }
        let bar_rect = ScreenRect::from(bar);

        let monitor = MonitorFromWindow(taskbar, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(monitor, &mut info) == 0 {
            return None;
        }
        let monitor_rect = ScreenRect::from(info.rc_monitor);

        let mut dpi = GetDpiForWindow(taskbar);
        if dpi == 0 {
            dpi = 96;
        }
        let auto_hide = query_auto_hide(taskbar);
        let abm_edge = query_appbar_edge(taskbar);
        let edge = detect_taskbar_edge(bar_rect, monitor_rect, abm_edge);

        let visible_flag = IsWindowVisible(taskbar) != 0;
        let shown =
            visible_flag && is_taskbar_visible_on_monitor(bar_rect, monitor_rect, edge, auto_hide, dpi);

        let tray_hwnd = find_descendant_by_class(taskbar, "TrayNotifyWnd");
        let tray_rect = if tray_hwnd != 0 {
            let mut tr = RECT::default();
            if GetWindowRect(tray_hwnd, &mut tr) != 0 && tr.right > tr.left && tr.bottom > tr.top
            {
                Some(ScreenRect::from(tr))
            } else {
                None
            }
        } else {
            None
        };

        let rtl = (GetWindowLongW(taskbar, GWL_EXSTYLE) as u32 & WS_EX_LAYOUTRTL) != 0;

        Some(TaskbarInfo {
            hwnd: taskbar,
            pid,
            bar_rect,
            tray_rect,
            monitor,
            monitor_rect,
            edge,
            auto_hide,
            dpi,
            rtl,
            shown,
        })
    }

    pub unsafe fn is_foreground_fullscreen_for_taskbar(info: &TaskbarInfo) -> bool {
        let foreground = GetForegroundWindow();
        if foreground == 0 {
            return false;
        }
        let mut pid = 0u32;
        GetWindowThreadProcessId(foreground, &mut pid);
        if pid == std::process::id() {
            return false;
        }
        let mut class = [0u16; 64];
        let length = GetClassNameW(foreground, class.as_mut_ptr(), class.len() as i32);
        if length > 0 {
            let name = String::from_utf16_lossy(&class[..length as usize]);
            if matches!(
                name.as_str(),
                "Shell_TrayWnd"
                    | "Shell_SecondaryTrayWnd"
                    | "Progman"
                    | "WorkerW"
                    | "NotifyIconOverflowWindow"
                    | "TopLevelWindowForOverflowXamlIsland"
                    | "Windows.UI.Core.CoreWindow"
            ) {
                return false;
            }
        }
        let mut rect = RECT::default();
        if GetWindowRect(foreground, &mut rect) == 0 {
            return false;
        }
        let fg_monitor = MonitorFromWindow(foreground, MONITOR_DEFAULTTONEAREST);
        if fg_monitor != info.monitor {
            return false;
        }

        let mut quns = 0i32;
        let quns_fullscreen = SHQueryUserNotificationState(&mut quns) == 0
            && matches!(
                quns,
                QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE
            );
        let fg_is_zoomed = IsZoomed(foreground) != 0;
        let fg_has_caption = (GetWindowLongW(foreground, GWL_STYLE) as u32 & WS_CAPTION) == WS_CAPTION;

        is_foreground_fullscreen(
            ScreenRect::from(rect),
            info.monitor_rect,
            fg_is_zoomed,
            fg_has_caption,
            info.auto_hide,
            quns_fullscreen,
        )
    }

    /// `HKCU\...\Themes\Personalize\SystemUsesLightTheme`
    pub unsafe fn taskbar_is_light() -> bool {
        let sub_key = wstr("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
        let value = wstr("SystemUsesLightTheme");
        let mut data = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let mut kind = 0u32;
        let result = RegGetValueW(
            HKEY_CURRENT_USER,
            sub_key.as_ptr(),
            value.as_ptr(),
            RRF_RT_REG_DWORD,
            &mut kind,
            &mut data as *mut u32 as *mut c_void,
            &mut size,
        );
        result == ERROR_SUCCESS && data != 0
    }

    pub fn window_rect(hwnd: HWND) -> Option<ScreenRect> {
        if hwnd == 0 {
            return None;
        }
        let mut r = RECT::default();
        if unsafe { GetWindowRect(hwnd, &mut r) } != 0 {
            Some(ScreenRect::from(r))
        } else {
            None
        }
    }

    pub fn monitor_work_area(anchor: StripAnchor) -> Option<ScreenRect> {
        let rect = RECT {
            left: anchor.rect.left,
            top: anchor.rect.top,
            right: anchor.rect.right,
            bottom: anchor.rect.bottom,
        };
        let monitor = unsafe { MonitorFromRect(&rect, MONITOR_DEFAULTTONEAREST) };
        if monitor == 0 {
            return None;
        }
        let mut info = MONITORINFO {
            cb_size: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if unsafe { GetMonitorInfoW(monitor, &mut info) } != 0 {
            Some(ScreenRect::from(info.rc_work))
        } else {
            None
        }
    }

    pub struct WinEventWatcher {
        fg_hook: HWINEVENTHOOK,
        taskbar_hook: HWINEVENTHOOK,
        location_hook: HWINEVENTHOOK,
        hooked_pid: u32,
        proc_fn: WinEventProc,
    }

    impl WinEventWatcher {
        pub unsafe fn new(proc_fn: WinEventProc) -> Self {
            let fg_hook = SetWinEventHook(
                EVENT_SYSTEM_FOREGROUND,
                EVENT_SYSTEM_FOREGROUND,
                0,
                proc_fn,
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            Self {
                fg_hook,
                taskbar_hook: 0,
                location_hook: 0,
                hooked_pid: 0,
                proc_fn,
            }
        }

        pub unsafe fn ensure_taskbar_pid(&mut self, pid: u32) {
            if pid == 0 || pid == self.hooked_pid {
                return;
            }
            self.unhook_taskbar();
            self.taskbar_hook = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_HIDE,
                0,
                self.proc_fn,
                pid,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            self.location_hook = SetWinEventHook(
                EVENT_OBJECT_LOCATIONCHANGE,
                EVENT_OBJECT_LOCATIONCHANGE,
                0,
                self.proc_fn,
                pid,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );
            self.hooked_pid = pid;
        }

        unsafe fn unhook_taskbar(&mut self) {
            if self.taskbar_hook != 0 {
                UnhookWinEvent(self.taskbar_hook);
                self.taskbar_hook = 0;
            }
            if self.location_hook != 0 {
                UnhookWinEvent(self.location_hook);
                self.location_hook = 0;
            }
            self.hooked_pid = 0;
        }
    }

    impl Drop for WinEventWatcher {
        fn drop(&mut self) {
            unsafe {
                self.unhook_taskbar();
                if self.fg_hook != 0 {
                    UnhookWinEvent(self.fg_hook);
                    self.fg_hook = 0;
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Unit tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(left: i32, top: i32, right: i32, bottom: i32) -> ScreenRect {
        ScreenRect {
            left,
            top,
            right,
            bottom,
        }
    }

    #[test]
    fn detects_all_four_taskbar_edges() {
        let mon = rect(0, 0, 1920, 1080);
        assert_eq!(
            detect_taskbar_edge(rect(0, 1032, 1920, 1080), mon, Some(3)),
            TaskbarEdge::Bottom
        );
        assert_eq!(
            detect_taskbar_edge(rect(0, 0, 1920, 48), mon, Some(1)),
            TaskbarEdge::Top
        );
        assert_eq!(
            detect_taskbar_edge(rect(0, 0, 64, 1080), mon, Some(0)),
            TaskbarEdge::Left
        );
        assert_eq!(
            detect_taskbar_edge(rect(1856, 0, 1920, 1080), mon, Some(2)),
            TaskbarEdge::Right
        );
        // Fallback when ABM_GETTASKBARPOS is unavailable.
        assert_eq!(
            detect_taskbar_edge(rect(0, 0, 1920, 48), mon, None),
            TaskbarEdge::Top
        );
        assert_eq!(
            detect_taskbar_edge(rect(1856, 0, 1920, 1080), mon, None),
            TaskbarEdge::Right
        );
    }

    #[test]
    fn auto_hide_hides_sliver_and_tracks_slide_in() {
        let mon = rect(0, 0, 1920, 1080);
        // 2px sliver when auto-hidden at bottom -> hidden
        assert!(!is_taskbar_visible_on_monitor(
            rect(0, 1078, 1920, 1126),
            mon,
            TaskbarEdge::Bottom,
            true,
            96,
        ));
        // Slid 28px into monitor (past half of 48px) -> visible so strip slides with it
        assert!(is_taskbar_visible_on_monitor(
            rect(0, 1052, 1920, 1100),
            mon,
            TaskbarEdge::Bottom,
            true,
            96,
        ));
        // Auto-hidden at left edge (2px sliver) -> hidden
        assert!(!is_taskbar_visible_on_monitor(
            rect(-62, 0, 2, 1080),
            mon,
            TaskbarEdge::Left,
            true,
            96,
        ));
        // Slid 36px in at left edge (past half of 64px) -> visible
        assert!(is_taskbar_visible_on_monitor(
            rect(-28, 0, 36, 1080),
            mon,
            TaskbarEdge::Left,
            true,
            96,
        ));
    }

    #[test]
    fn fullscreen_allows_maximized_window_on_autohide_but_hides_true_fullscreen() {
        let mon = rect(0, 0, 1920, 1080);
        // Maximized custom-chrome window with auto-hide ON (covers rc_monitor) -> NOT fullscreen
        assert!(!is_foreground_fullscreen(
            rect(0, 0, 1920, 1080),
            mon,
            true,
            false,
            true,
            false,
        ));
        // Maximized standard window with auto-hide OFF (stops above taskbar) -> NOT fullscreen
        assert!(!is_foreground_fullscreen(
            rect(-8, -8, 1928, 1040),
            mon,
            true,
            true,
            false,
            false,
        ));
        // Borderless fullscreen video / F11 browser -> fullscreen
        assert!(is_foreground_fullscreen(
            rect(0, 0, 1920, 1080),
            mon,
            false,
            false,
            true,
            false,
        ));
        // D3D fullscreen game -> fullscreen even if zoomed
        assert!(is_foreground_fullscreen(
            rect(0, 0, 1920, 1080),
            mon,
            true,
            true,
            true,
            true,
        ));
    }

    #[test]
    fn placement_supports_all_edges_and_negative_secondary_monitor() {
        let m = StripMetrics::for_dpi(96, false);

        // Secondary monitor to the left: [-1920, 0, 0, 1080], top taskbar
        let mon_left = rect(-1920, 0, 0, 1080);
        let top_bar = rect(-1920, 0, 0, 48);
        let top_tray = rect(-220, 0, 0, 48);
        let p_top = compute_strip_placement(
            top_bar,
            mon_left,
            Some(top_tray),
            TaskbarEdge::Top,
            false,
            110,
            48,
            m,
        )
        .unwrap();
        assert_eq!(p_top.x, -220 - 110 - m.gap_to_tray);
        assert_eq!(p_top.y, 0);
        assert_eq!(p_top.orientation, StripOrientation::Horizontal);
        assert_eq!(p_top.local_clip, None);

        // Left-edge vertical taskbar
        let mon = rect(0, 0, 1920, 1080);
        let left_bar = rect(0, 0, 64, 1080);
        let left_tray = rect(0, 920, 64, 1080);
        let p_left = compute_strip_placement(
            left_bar,
            mon,
            Some(left_tray),
            TaskbarEdge::Left,
            false,
            64,
            56,
            m,
        )
        .unwrap();
        assert_eq!(p_left.x, 0);
        assert_eq!(p_left.y, 920 - 56 - m.gap_to_tray);
        assert_eq!(p_left.width, 64);
        assert_eq!(p_left.orientation, StripOrientation::Vertical);

        // Auto-hide sliding off bottom edge sets local_clip so it won't bleed below
        let sliding_bar = rect(0, 1050, 1920, 1098);
        let sliding_tray = rect(1700, 1050, 1920, 1098);
        let p_slide = compute_strip_placement(
            sliding_bar,
            mon,
            Some(sliding_tray),
            TaskbarEdge::Bottom,
            false,
            110,
            48,
            m,
        )
        .unwrap();
        assert_eq!(p_slide.y, 1050);
        assert_eq!(p_slide.local_clip, Some(rect(0, 0, 110, 30)));
    }
}
