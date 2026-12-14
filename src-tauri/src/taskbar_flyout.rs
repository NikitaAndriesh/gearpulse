//! Native coordination, DPI-aware positioning, hover state machine, and Tauri
//! window lifecycle for the taskbar battery widget's `#flyout` and `#panel` routes.

#![allow(dead_code)]

use std::sync::{
    atomic::{AtomicBool, Ordering},
    Mutex, MutexGuard,
};
use std::time::{Duration, Instant};

use tauri::{
    AppHandle, Emitter, Manager, PhysicalPosition, PhysicalSize, WebviewUrl, WebviewWindow,
    WebviewWindowBuilder,
};

use crate::settings::{self, TaskbarWidgetSettings, TaskbarWidgetSettingsPatch};
pub use crate::taskbar_dock::{ScreenRect, StripAnchor};
use crate::taskbar_widget::TaskbarWidgetOptions;
use crate::AppState;

fn lock_or_recover<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

pub const FLYOUT_WINDOW_LABEL: &str = "flyout";
pub const PANEL_WINDOW_LABEL: &str = "panel";

pub const FLYOUT_SHOWN_EVENT: &str = "taskbar-flyout-shown";
pub const PANEL_SHOWN_EVENT: &str = "taskbar-panel-shown";
pub const WIDGET_SETTINGS_CHANGED_EVENT: &str = "taskbar-widget-settings-changed";

pub const FLYOUT_LOGICAL_WIDTH: f64 = 336.0;
pub const FLYOUT_INITIAL_LOGICAL_HEIGHT: f64 = 260.0;
pub const FLYOUT_MIN_LOGICAL_HEIGHT: f64 = 120.0;
pub const FLYOUT_MAX_LOGICAL_HEIGHT: f64 = 520.0;

pub const PANEL_LOGICAL_WIDTH: f64 = 376.0;
pub const PANEL_LOGICAL_HEIGHT: f64 = 496.0;

const POPUP_GAP_LOGICAL: i32 = 8;
const WORK_AREA_MARGIN_LOGICAL: i32 = 8;

pub const HOVER_DELAY_MS: u32 = 300;
pub const LEAVE_HIDE_DELAY_MS: u64 = 400;
const HOVER_POLL_INTERVAL_MS: u64 = 80;
const PANEL_FOCUS_GRACE_MS: u128 = 250;

// ---------------------------------------------------------------------------
// Geometry & positioning (pure, unit-tested)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PopupPlacement {
    pub x: i32,
    pub y: i32,
    pub width: i32,
    pub height: i32,
}

fn scale_logical_i32(logical: i32, dpi: u32, minimum: i32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    let scaled = (logical as f64 * dpi as f64 / 96.0).round() as i32;
    scaled.max(minimum)
}

fn scale_logical_f64(logical: f64, dpi: u32) -> i32 {
    let dpi = if dpi == 0 { 96 } else { dpi };
    (logical * dpi as f64 / 96.0).round() as i32
}

/// Computes physical screen coordinates for a popup anchored to the taskbar
/// strip, clamped inside the monitor's work area. Supports bottom, top, left,
/// and right taskbar edges.
pub fn compute_popup_rect(
    anchor: StripAnchor,
    work_area: ScreenRect,
    logical_width: f64,
    logical_height: f64,
    gap_logical: i32,
    margin_logical: i32,
) -> PopupPlacement {
    let dpi = if anchor.dpi == 0 { 96 } else { anchor.dpi };
    let gap = scale_logical_i32(gap_logical, dpi, 1);
    let margin = scale_logical_i32(margin_logical, dpi, 0);

    let desired_w = scale_logical_f64(logical_width, dpi).max(1);
    let desired_h = scale_logical_f64(logical_height, dpi).max(1);

    if work_area.width() <= 0 || work_area.height() <= 0 {
        let strip_center = (anchor.rect.left + anchor.rect.right) / 2;
        return PopupPlacement {
            x: strip_center - desired_w / 2,
            y: anchor.rect.top - gap - desired_h,
            width: desired_w,
            height: desired_h,
        };
    }

    let avail_w = (work_area.width() - margin * 2).max(1);
    let avail_h = (work_area.height() - margin * 2).max(1);
    let width = desired_w.min(avail_w);
    let height = desired_h.min(avail_h);

    let min_x = work_area.left + margin;
    let max_x = (work_area.right - margin - width).max(min_x);
    let min_y = work_area.top + margin;
    let max_y = (work_area.bottom - margin - height).max(min_y);

    let is_left_edge = anchor.rect.right <= work_area.left + 2;
    let is_right_edge = anchor.rect.left >= work_area.right - 2;
    let is_vertical_autohide = anchor.rect.height() > anchor.rect.width() * 2
        && (anchor.rect.left - work_area.left).abs()
            .min((work_area.right - anchor.rect.right).abs())
            < (anchor.rect.top - work_area.top).abs()
                .min((work_area.bottom - anchor.rect.bottom).abs());

    if is_left_edge || is_right_edge || is_vertical_autohide {
        let on_left = is_left_edge
            || (!is_right_edge
                && (anchor.rect.left + anchor.rect.right) / 2
                    < (work_area.left + work_area.right) / 2);
        let x = if on_left {
            (anchor.rect.right + gap).clamp(min_x, max_x)
        } else {
            (anchor.rect.left - gap - width).clamp(min_x, max_x)
        };
        let strip_mid_y = (anchor.rect.top + anchor.rect.bottom) / 2;
        let y = (strip_mid_y - height / 2).clamp(min_y, max_y);
        return PopupPlacement {
            x,
            y,
            width,
            height,
        };
    }

    let strip_center = (anchor.rect.left + anchor.rect.right) / 2;
    let x = (strip_center - width / 2).clamp(min_x, max_x);

    let above_y = anchor.rect.top - gap - height;
    let below_y = anchor.rect.bottom + gap;
    let y = if above_y >= min_y {
        above_y.clamp(min_y, max_y)
    } else if below_y + height <= work_area.bottom - margin {
        below_y.clamp(min_y, max_y)
    } else {
        above_y.clamp(min_y, max_y)
    };

    PopupPlacement {
        x,
        y,
        width,
        height,
    }
}

// ---------------------------------------------------------------------------
// Hover state machine (pure, unit-tested)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverState {
    Hidden,
    HoverPending { entered_at_ms: u64 },
    Visible,
    LeaveGrace { left_at_ms: u64 },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HoverAction {
    None,
    ShowFlyout,
    HideFlyout,
}

#[derive(Debug, Clone)]
pub struct HoverStateMachine {
    state: HoverState,
    hide_delay_ms: u64,
}

impl HoverStateMachine {
    pub fn new(hide_delay_ms: u64) -> Self {
        Self {
            state: HoverState::Hidden,
            hide_delay_ms,
        }
    }

    pub fn state(&self) -> HoverState {
        self.state
    }

    pub fn is_flyout_active(&self) -> bool {
        matches!(self.state, HoverState::Visible | HoverState::LeaveGrace { .. })
    }

    pub fn on_strip_enter(&mut self, now_ms: u64, panel_open: bool) -> HoverAction {
        if panel_open {
            self.state = HoverState::Hidden;
            return HoverAction::None;
        }
        match self.state {
            HoverState::Hidden => {
                self.state = HoverState::HoverPending {
                    entered_at_ms: now_ms,
                };
                HoverAction::None
            }
            HoverState::LeaveGrace { .. } => {
                self.state = HoverState::Visible;
                HoverAction::None
            }
            HoverState::HoverPending { .. } | HoverState::Visible => HoverAction::None,
        }
    }

    pub fn on_strip_hover(&mut self, panel_open: bool) -> HoverAction {
        if panel_open {
            return self.on_force_hide();
        }
        match self.state {
            HoverState::Hidden | HoverState::HoverPending { .. } => {
                self.state = HoverState::Visible;
                HoverAction::ShowFlyout
            }
            HoverState::LeaveGrace { .. } | HoverState::Visible => {
                self.state = HoverState::Visible;
                HoverAction::None
            }
        }
    }

    pub fn on_strip_leave(&mut self, now_ms: u64) -> HoverAction {
        match self.state {
            HoverState::HoverPending { .. } => {
                self.state = HoverState::Hidden;
                HoverAction::None
            }
            HoverState::Visible => {
                self.state = HoverState::LeaveGrace {
                    left_at_ms: now_ms,
                };
                HoverAction::None
            }
            HoverState::Hidden | HoverState::LeaveGrace { .. } => HoverAction::None,
        }
    }

    pub fn on_tick(
        &mut self,
        now_ms: u64,
        pointer_in_strip: bool,
        pointer_in_flyout: bool,
        interacting: bool,
        panel_open: bool,
    ) -> HoverAction {
        if panel_open {
            return self.on_force_hide();
        }
        match self.state {
            HoverState::Hidden => HoverAction::None,
            HoverState::HoverPending { .. } => {
                if !pointer_in_strip {
                    self.state = HoverState::Hidden;
                }
                HoverAction::None
            }
            HoverState::Visible => {
                if !pointer_in_strip && !pointer_in_flyout && !interacting {
                    self.state = HoverState::LeaveGrace {
                        left_at_ms: now_ms,
                    };
                }
                HoverAction::None
            }
            HoverState::LeaveGrace { left_at_ms } => {
                if pointer_in_strip || pointer_in_flyout || interacting {
                    self.state = HoverState::Visible;
                    HoverAction::None
                } else if now_ms.saturating_sub(left_at_ms) >= self.hide_delay_ms {
                    self.state = HoverState::Hidden;
                    HoverAction::HideFlyout
                } else {
                    HoverAction::None
                }
            }
        }
    }

    pub fn on_force_hide(&mut self) -> HoverAction {
        let was_visible = self.is_flyout_active();
        self.state = HoverState::Hidden;
        if was_visible {
            HoverAction::HideFlyout
        } else {
            HoverAction::None
        }
    }
}

// ---------------------------------------------------------------------------
// Controller state & Tauri lifecycle
// ---------------------------------------------------------------------------

pub struct FlyoutController {
    hover: Mutex<HoverStateMachine>,
    anchor: Mutex<Option<StripAnchor>>,
    flyout_size: Mutex<(f64, f64)>,
    flyout_on_hover: AtomicBool,
    js_interacting: AtomicBool,
    ticker_running: AtomicBool,
    panel_open: AtomicBool,
    panel_had_focus: AtomicBool,
    panel_opened_at: Mutex<Option<Instant>>,
    started_at: Instant,
}

impl Default for FlyoutController {
    fn default() -> Self {
        Self::new()
    }
}

impl FlyoutController {
    pub fn new() -> Self {
        Self {
            hover: Mutex::new(HoverStateMachine::new(LEAVE_HIDE_DELAY_MS)),
            anchor: Mutex::new(None),
            flyout_size: Mutex::new((FLYOUT_LOGICAL_WIDTH, FLYOUT_INITIAL_LOGICAL_HEIGHT)),
            flyout_on_hover: AtomicBool::new(true),
            js_interacting: AtomicBool::new(false),
            ticker_running: AtomicBool::new(false),
            panel_open: AtomicBool::new(false),
            panel_had_focus: AtomicBool::new(false),
            panel_opened_at: Mutex::new(None),
            started_at: Instant::now(),
        }
    }

    pub fn set_flyout_on_hover(&self, enabled: bool) {
        self.flyout_on_hover.store(enabled, Ordering::Release);
    }

    fn now_ms(&self) -> u64 {
        self.started_at.elapsed().as_millis() as u64
    }
}

pub fn init_windows(app: &AppHandle) {
    if let Err(error) = ensure_flyout_window(app) {
        eprintln!("Could not pre-create taskbar flyout window: {error}");
    }
    if let Err(error) = ensure_panel_window(app) {
        eprintln!("Could not pre-create taskbar panel window: {error}");
    }
}

fn ensure_flyout_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        return Ok(existing);
    }
    WebviewWindowBuilder::new(
        app,
        FLYOUT_WINDOW_LABEL,
        WebviewUrl::App("index.html#flyout".into()),
    )
    .title("GearPulse Flyout")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focusable(false)
    .focused(false)
    .visible(false)
    .inner_size(FLYOUT_LOGICAL_WIDTH, FLYOUT_INITIAL_LOGICAL_HEIGHT)
    .build()
}

fn ensure_panel_window(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    if let Some(existing) = app.get_webview_window(PANEL_WINDOW_LABEL) {
        return Ok(existing);
    }
    WebviewWindowBuilder::new(
        app,
        PANEL_WINDOW_LABEL,
        WebviewUrl::App("index.html#panel".into()),
    )
    .title("GearPulse Control Panel")
    .decorations(false)
    .transparent(true)
    .shadow(false)
    .always_on_top(true)
    .skip_taskbar(true)
    .resizable(false)
    .focusable(true)
    .focused(false)
    .visible(false)
    .inner_size(PANEL_LOGICAL_WIDTH, PANEL_LOGICAL_HEIGHT)
    .build()
}

fn position_window_at_anchor(
    window: &WebviewWindow,
    anchor: StripAnchor,
    logical_width: f64,
    logical_height: f64,
) {
    let work_area = platform::monitor_work_area(anchor).unwrap_or(ScreenRect {
        left: 0,
        top: 0,
        right: 1920,
        bottom: anchor.rect.top.max(100),
    });
    let placement = compute_popup_rect(
        anchor,
        work_area,
        logical_width,
        logical_height,
        POPUP_GAP_LOGICAL,
        WORK_AREA_MARGIN_LOGICAL,
    );
    let _ = window.set_size(PhysicalSize::new(
        placement.width as u32,
        placement.height as u32,
    ));
    let _ = window.set_position(PhysicalPosition::new(placement.x, placement.y));
}

pub fn handle_strip_enter(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !state.flyout.flyout_on_hover.load(Ordering::Acquire) {
        return;
    }
    let panel_open = state.flyout.panel_open.load(Ordering::Acquire);
    let now_ms = state.flyout.now_ms();
    let _ = lock_or_recover(&state.flyout.hover).on_strip_enter(now_ms, panel_open);
}

pub fn handle_strip_hover(app: &AppHandle, anchor: StripAnchor) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    *lock_or_recover(&state.flyout.anchor) = Some(anchor);
    if !state.flyout.flyout_on_hover.load(Ordering::Acquire) {
        return;
    }
    let panel_open = state.flyout.panel_open.load(Ordering::Acquire);
    let action = {
        let mut machine = lock_or_recover(&state.flyout.hover);
        machine.on_strip_hover(panel_open)
    };
    if action == HoverAction::ShowFlyout {
        show_flyout_window(app, anchor);
        ensure_hover_ticker(app);
    }
}

pub fn handle_strip_leave(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let now_ms = state.flyout.now_ms();
    let action = {
        let mut machine = lock_or_recover(&state.flyout.hover);
        machine.on_strip_leave(now_ms)
    };
    if action == HoverAction::HideFlyout {
        hide_flyout_window(app);
    } else if lock_or_recover(&state.flyout.hover).is_flyout_active() {
        ensure_hover_ticker(app);
    }
}

pub fn handle_strip_left_click(app: &AppHandle) {
    force_hide_flyout(app);
    hide_panel_window(app);
    open_main_window_inner(app);
}

pub fn handle_strip_right_click(app: &AppHandle, anchor: StripAnchor) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    force_hide_flyout(app);
    *lock_or_recover(&state.flyout.anchor) = Some(anchor);

    let toggle_off = state.flyout.panel_open.load(Ordering::Acquire)
        && app
            .get_webview_window(PANEL_WINDOW_LABEL)
            .and_then(|w| w.is_visible().ok())
            .unwrap_or(false);
    if toggle_off {
        hide_panel_window(app);
        return;
    }

    show_panel_window(app, anchor);
}

pub fn force_hide_flyout(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.flyout.js_interacting.store(false, Ordering::Relaxed);
        let action = lock_or_recover(&state.flyout.hover).on_force_hide();
        if action == HoverAction::HideFlyout {
            hide_flyout_window(app);
        } else if let Some(window) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
            let _ = window.hide();
        }
    }
}

pub fn on_panel_focus_change(app: &AppHandle, focused: bool) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if !state.flyout.panel_open.load(Ordering::Acquire) {
        return;
    }
    if focused {
        state.flyout.panel_had_focus.store(true, Ordering::Release);
        return;
    }
    let had_focus = state.flyout.panel_had_focus.load(Ordering::Acquire);
    let elapsed_ms = lock_or_recover(&state.flyout.panel_opened_at)
        .map(|at| at.elapsed().as_millis())
        .unwrap_or(PANEL_FOCUS_GRACE_MS);
    if had_focus || elapsed_ms >= PANEL_FOCUS_GRACE_MS {
        hide_panel_window(app);
    }
}

pub fn close_popups(app: &AppHandle) {
    force_hide_flyout(app);
    hide_panel_window(app);
}

pub fn destroy_popups(app: &AppHandle) {
    for label in [FLYOUT_WINDOW_LABEL, PANEL_WINDOW_LABEL] {
        if let Some(window) = app.get_webview_window(label) {
            let _ = window.destroy();
        }
    }
}

fn show_flyout_window(app: &AppHandle, anchor: StripAnchor) {
    let Ok(window) = ensure_flyout_window(app) else {
        return;
    };
    let (w, h) = app
        .try_state::<AppState>()
        .map(|s| *lock_or_recover(&s.flyout.flyout_size))
        .unwrap_or((FLYOUT_LOGICAL_WIDTH, FLYOUT_INITIAL_LOGICAL_HEIGHT));
    position_window_at_anchor(&window, anchor, w, h);
    let _ = window.emit(FLYOUT_SHOWN_EVENT, ());
    let _ = window.show();
    platform::raise_no_activate(&window);
}

fn hide_flyout_window(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(FLYOUT_WINDOW_LABEL) {
        let _ = window.hide();
    }
}

fn show_panel_window(app: &AppHandle, anchor: StripAnchor) {
    let Ok(window) = ensure_panel_window(app) else {
        return;
    };
    if let Some(state) = app.try_state::<AppState>() {
        state.flyout.panel_open.store(true, Ordering::Release);
        state.flyout.panel_had_focus.store(false, Ordering::Release);
        *lock_or_recover(&state.flyout.panel_opened_at) = Some(Instant::now());
    }
    position_window_at_anchor(&window, anchor, PANEL_LOGICAL_WIDTH, PANEL_LOGICAL_HEIGHT);
    let _ = window.emit(PANEL_SHOWN_EVENT, ());
    let _ = window.show();
    let _ = window.set_focus();
    platform::focus_window(&window);
}

fn hide_panel_window(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.flyout.panel_open.store(false, Ordering::Release);
        state.flyout.panel_had_focus.store(false, Ordering::Release);
        *lock_or_recover(&state.flyout.panel_opened_at) = None;
    }
    if let Some(window) = app.get_webview_window(PANEL_WINDOW_LABEL) {
        let _ = window.hide();
    }
}

pub fn open_main_window_inner(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

fn ensure_hover_ticker(app: &AppHandle) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    if state
        .flyout
        .ticker_running
        .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
        .is_err()
    {
        return;
    }
    let handle = app.clone();
    tauri::async_runtime::spawn(async move {
        loop {
            tokio::time::sleep(Duration::from_millis(HOVER_POLL_INTERVAL_MS)).await;
            let Some(state) = handle.try_state::<AppState>() else {
                break;
            };
            let active = lock_or_recover(&state.flyout.hover).is_flyout_active();
            if !active {
                state.flyout.ticker_running.store(false, Ordering::Release);
                break;
            }
            let (in_strip, in_flyout, interacting) = sample_pointer_state(&handle, &state);
            let panel_open = state.flyout.panel_open.load(Ordering::Acquire);
            let now_ms = state.flyout.now_ms();
            let action = {
                let mut machine = lock_or_recover(&state.flyout.hover);
                machine.on_tick(now_ms, in_strip, in_flyout, interacting, panel_open)
            };
            if action == HoverAction::HideFlyout {
                hide_flyout_window(&handle);
                state.flyout.ticker_running.store(false, Ordering::Release);
                break;
            }
        }
    });
}

fn sample_pointer_state(app: &AppHandle, state: &AppState) -> (bool, bool, bool) {
    let js_interacting = state.flyout.js_interacting.load(Ordering::Relaxed);
    let Some((cx, cy)) = platform::cursor_pos() else {
        return (false, js_interacting, js_interacting);
    };

    let strip_hwnd = state.taskbar_widget.hwnd();
    let in_strip = if strip_hwnd != 0 {
        platform::window_rect(strip_hwnd)
            .map(|r| r.contains(cx, cy))
            .unwrap_or(false)
    } else {
        false
    };

    let in_flyout = app
        .get_webview_window(FLYOUT_WINDOW_LABEL)
        .and_then(|w| platform::webview_hwnd(&w))
        .and_then(platform::window_rect)
        .map(|r| r.contains(cx, cy))
        .unwrap_or(false);

    let dragging = js_interacting && platform::is_left_button_down();
    (in_strip, in_flyout, js_interacting || dragging)
}

pub fn apply_widget_settings(
    app: &AppHandle,
    next: TaskbarWidgetSettings,
) -> Result<TaskbarWidgetSettings, String> {
    let state = app.state::<AppState>();
    let hub = state.settings();
    settings::save_all(&state.app_data_dir, &hub, &next)?;
    *lock_or_recover(&state.widget_settings) = next;

    state.taskbar_widget.set_options(TaskbarWidgetOptions {
        background: next.taskbar_widget_background,
        compact: next.taskbar_widget_compact,
    });
    state.taskbar_widget.set_visible(next.taskbar_widget_enabled);
    state
        .flyout
        .set_flyout_on_hover(next.taskbar_widget_flyout_on_hover);

    if !next.taskbar_widget_enabled {
        close_popups(app);
    } else if !next.taskbar_widget_flyout_on_hover {
        force_hide_flyout(app);
    }
    crate::tray::set_widget_checked(app, next.taskbar_widget_enabled);
    let _ = app.emit(WIDGET_SETTINGS_CHANGED_EVENT, next);
    Ok(next)
}

pub fn set_widget_enabled(app: &AppHandle, enabled: bool) -> Result<TaskbarWidgetSettings, String> {
    let current = *lock_or_recover(&app.state::<AppState>().widget_settings);
    let next = TaskbarWidgetSettings {
        taskbar_widget_enabled: enabled,
        ..current
    };
    apply_widget_settings(app, next)
}

// ---------------------------------------------------------------------------
// Tauri commands
// ---------------------------------------------------------------------------

#[tauri::command]
pub fn open_main_window(app: AppHandle) {
    close_popups(&app);
    open_main_window_inner(&app);
}

#[tauri::command]
pub fn hide_flyout(app: AppHandle) {
    force_hide_flyout(&app);
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    hide_panel_window(&app);
}

#[tauri::command]
pub fn quit_app(app: AppHandle) {
    close_popups(&app);
    app.exit(0);
}

#[tauri::command]
pub fn resize_flyout(app: AppHandle, width: f64, height: f64) {
    let Some(state) = app.try_state::<AppState>() else {
        return;
    };
    let clamped_w = if width.is_finite() {
        width.clamp(240.0, 440.0)
    } else {
        FLYOUT_LOGICAL_WIDTH
    };
    let clamped_h = if height.is_finite() {
        height.clamp(FLYOUT_MIN_LOGICAL_HEIGHT, FLYOUT_MAX_LOGICAL_HEIGHT)
    } else {
        FLYOUT_INITIAL_LOGICAL_HEIGHT
    };
    *lock_or_recover(&state.flyout.flyout_size) = (clamped_w, clamped_h);
    let anchor = *lock_or_recover(&state.flyout.anchor);
    if let (Some(anchor), Some(window)) = (anchor, app.get_webview_window(FLYOUT_WINDOW_LABEL)) {
        position_window_at_anchor(&window, anchor, clamped_w, clamped_h);
    }
}

#[tauri::command]
pub fn set_flyout_interacting(app: AppHandle, interacting: bool) {
    if let Some(state) = app.try_state::<AppState>() {
        state
            .flyout
            .js_interacting
            .store(interacting, Ordering::Relaxed);
    }
}

#[tauri::command]
pub fn get_battery_widget_visible(state: tauri::State<'_, AppState>) -> Result<bool, String> {
    Ok(state.taskbar_widget.is_enabled())
}

#[tauri::command]
pub fn get_taskbar_widget_settings(
    state: tauri::State<'_, AppState>,
) -> Result<TaskbarWidgetSettings, String> {
    Ok(*lock_or_recover(&state.widget_settings))
}

#[tauri::command]
pub fn update_taskbar_widget_settings(
    app: AppHandle,
    state: tauri::State<'_, AppState>,
    patch: TaskbarWidgetSettingsPatch,
) -> Result<TaskbarWidgetSettings, String> {
    let current = *lock_or_recover(&state.widget_settings);
    let next = current.apply_patch(patch);
    apply_widget_settings(&app, next)
}

// ---------------------------------------------------------------------------
// Platform helpers
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod platform {
    #![allow(non_snake_case, non_camel_case_types)]

    use crate::taskbar_dock::win as dock_win;
    use super::{ScreenRect, StripAnchor};
    use tauri::WebviewWindow;

    type HWND = isize;
    const SWP_NOSIZE: u32 = 0x0001;
    const SWP_NOMOVE: u32 = 0x0002;
    const SWP_NOACTIVATE: u32 = 0x0010;
    const HWND_TOPMOST: HWND = -1;
    const VK_LBUTTON: i32 = 0x01;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    struct POINT {
        x: i32,
        y: i32,
    }

    #[link(name = "user32")]
    extern "system" {
        fn GetCursorPos(point: *mut POINT) -> i32;
        fn SetWindowPos(
            hwnd: HWND,
            after: HWND,
            x: i32,
            y: i32,
            cx: i32,
            cy: i32,
            flags: u32,
        ) -> i32;
        fn SetForegroundWindow(hwnd: HWND) -> i32;
        fn GetAsyncKeyState(vkey: i32) -> i16;
    }

    pub fn cursor_pos() -> Option<(i32, i32)> {
        let mut pt = POINT::default();
        if unsafe { GetCursorPos(&mut pt) } != 0 {
            Some((pt.x, pt.y))
        } else {
            None
        }
    }

    pub fn is_left_button_down() -> bool {
        (unsafe { GetAsyncKeyState(VK_LBUTTON) } as u16 & 0x8000) != 0
    }

    pub fn window_rect(hwnd: HWND) -> Option<ScreenRect> {
        dock_win::window_rect(hwnd)
    }

    pub fn monitor_work_area(anchor: StripAnchor) -> Option<ScreenRect> {
        dock_win::monitor_work_area(anchor)
    }

    pub fn webview_hwnd(window: &WebviewWindow) -> Option<HWND> {
        window.hwnd().ok().map(|h| h.0 as isize)
    }

    pub fn raise_no_activate(window: &WebviewWindow) {
        if let Some(hwnd) = webview_hwnd(window) {
            unsafe {
                SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                );
            }
        }
    }

    pub fn focus_window(window: &WebviewWindow) {
        if let Some(hwnd) = webview_hwnd(window) {
            unsafe {
                SetForegroundWindow(hwnd);
            }
        }
    }
}

#[cfg(not(windows))]
mod platform {
    use super::{ScreenRect, StripAnchor};
    use tauri::WebviewWindow;

    pub fn cursor_pos() -> Option<(i32, i32)> {
        None
    }

    pub fn is_left_button_down() -> bool {
        false
    }

    pub fn window_rect(_hwnd: isize) -> Option<ScreenRect> {
        None
    }

    pub fn monitor_work_area(_anchor: StripAnchor) -> Option<ScreenRect> {
        None
    }

    pub fn webview_hwnd(_window: &WebviewWindow) -> Option<isize> {
        None
    }

    pub fn raise_no_activate(_window: &WebviewWindow) {}

    pub fn focus_window(_window: &WebviewWindow) {}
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
    fn flyout_centers_above_strip_at_96_dpi() {
        let work = rect(0, 0, 1920, 1032);
        let anchor = StripAnchor {
            rect: rect(1500, 1032, 1620, 1080),
            dpi: 96,
        };
        let p = compute_popup_rect(anchor, work, 320.0, 240.0, 8, 8);
        assert_eq!(p.width, 320);
        assert_eq!(p.height, 240);
        assert_eq!(p.x, 1400);
        assert_eq!(p.y, 1032 - 8 - 240);
    }

    #[test]
    fn flyout_clamps_to_right_and_left_work_area_edges() {
        let work = rect(0, 0, 1920, 1032);
        let right_anchor = StripAnchor {
            rect: rect(1840, 1032, 1912, 1080),
            dpi: 96,
        };
        let p_right = compute_popup_rect(right_anchor, work, 320.0, 240.0, 8, 8);
        assert_eq!(p_right.x, 1920 - 8 - 320);

        let left_anchor = StripAnchor {
            rect: rect(4, 1032, 80, 1080),
            dpi: 96,
        };
        let p_left = compute_popup_rect(left_anchor, work, 320.0, 240.0, 8, 8);
        assert_eq!(p_left.x, 8);
    }

    #[test]
    fn flyout_scales_by_dpi_and_respects_secondary_monitor_offset() {
        let work = rect(1920, 0, 3840, 1020);
        let anchor = StripAnchor {
            rect: rect(3720, 1020, 3820, 1080),
            dpi: 144,
        };
        let p = compute_popup_rect(anchor, work, 320.0, 200.0, 8, 8);
        assert_eq!(p.width, 480);
        assert_eq!(p.height, 300);
        assert_eq!(p.x, 3348);
        assert_eq!(p.y, 1020 - 12 - 300);
    }

    #[test]
    fn flyout_flips_below_when_taskbar_is_at_top() {
        let work = rect(0, 48, 1920, 1080);
        let anchor = StripAnchor {
            rect: rect(1500, 0, 1620, 48),
            dpi: 96,
        };
        let p = compute_popup_rect(anchor, work, 320.0, 240.0, 8, 8);
        assert_eq!(p.y, 48 + 8);
        assert_eq!(p.x, 1400);
    }

    #[test]
    fn flyout_places_beside_left_and_right_vertical_taskbars() {
        let left_work = rect(64, 0, 1920, 1080);
        let left_anchor = StripAnchor {
            rect: rect(0, 860, 64, 920),
            dpi: 96,
        };
        let p_left = compute_popup_rect(left_anchor, left_work, 320.0, 240.0, 8, 8);
        assert_eq!(p_left.x, 64 + 8);
        assert_eq!(p_left.y, 890 - 120);

        let right_work = rect(0, 0, 1856, 1080);
        let right_anchor = StripAnchor {
            rect: rect(1856, 980, 1920, 1040),
            dpi: 96,
        };
        let p_right = compute_popup_rect(right_anchor, right_work, 320.0, 240.0, 8, 8);
        assert_eq!(p_right.x, 1856 - 8 - 320);
        assert_eq!(p_right.y, 1080 - 8 - 240);
    }

    #[test]
    fn flyout_clamps_size_on_small_work_area() {
        let work = rect(0, 0, 300, 220);
        let anchor = StripAnchor {
            rect: rect(100, 180, 200, 220),
            dpi: 96,
        };
        let p = compute_popup_rect(anchor, work, 360.0, 480.0, 8, 8);
        assert_eq!(p.width, 284);
        assert_eq!(p.height, 204);
        assert_eq!(p.x, 8);
        assert_eq!(p.y, 8);
    }

    #[test]
    fn hover_state_machine_ignores_brief_pass_under_delay() {
        let mut sm = HoverStateMachine::new(400);
        assert_eq!(sm.on_strip_enter(100, false), HoverAction::None);
        assert_eq!(
            sm.state(),
            HoverState::HoverPending { entered_at_ms: 100 }
        );
        assert_eq!(sm.on_strip_leave(250), HoverAction::None);
        assert_eq!(sm.state(), HoverState::Hidden);
    }

    #[test]
    fn hover_state_machine_shows_on_hover_and_keeps_open_inside_flyout() {
        let mut sm = HoverStateMachine::new(400);
        assert_eq!(sm.on_strip_enter(100, false), HoverAction::None);
        assert_eq!(sm.on_strip_hover(false), HoverAction::ShowFlyout);
        assert_eq!(sm.state(), HoverState::Visible);

        assert_eq!(sm.on_strip_leave(500), HoverAction::None);
        assert_eq!(sm.state(), HoverState::LeaveGrace { left_at_ms: 500 });

        assert_eq!(sm.on_tick(650, false, true, false, false), HoverAction::None);
        assert_eq!(sm.state(), HoverState::Visible);

        assert_eq!(sm.on_tick(1000, false, false, false, false), HoverAction::None);
        assert_eq!(sm.on_tick(1399, false, false, false, false), HoverAction::None);
        assert_eq!(
            sm.on_tick(1400, false, false, false, false),
            HoverAction::HideFlyout
        );
        assert_eq!(sm.state(), HoverState::Hidden);
    }

    #[test]
    fn hover_state_machine_stays_open_while_interacting_and_suppresses_when_panel_open() {
        let mut sm = HoverStateMachine::new(400);
        assert_eq!(sm.on_strip_hover(true), HoverAction::None);
        assert_eq!(sm.state(), HoverState::Hidden);

        assert_eq!(sm.on_strip_hover(false), HoverAction::ShowFlyout);
        assert_eq!(sm.on_strip_leave(100), HoverAction::None);
        assert_eq!(sm.on_tick(700, false, false, true, false), HoverAction::None);
        assert_eq!(sm.state(), HoverState::Visible);

        assert_eq!(
            sm.on_tick(800, false, true, false, true),
            HoverAction::HideFlyout
        );
        assert_eq!(sm.state(), HoverState::Hidden);
    }
}
