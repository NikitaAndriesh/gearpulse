use std::sync::Mutex;

use tauri::{
    menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem},
    tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent},
    AppHandle, Manager, WebviewWindow, Window, WindowEvent, Wry,
};

use crate::{battery_hub::BatteryReading, refresh_devices_inner, AppState};

const TRAY_ID: &str = "gearpulse";
const APP_NAME: &str = "GearPulse";
const MAIN_WINDOW: &str = "main";
const OPEN: &str = "hub-open";
const REFRESH: &str = "hub-refresh";
const WIDGET_TOGGLE: &str = "hub-widget-toggle";
const QUIT: &str = "hub-quit";

struct TrayWidgetMenu(Mutex<Option<CheckMenuItem<Wry>>>);

pub(crate) fn install(app: &AppHandle) -> tauri::Result<()> {
    let initial_widget = app.state::<AppState>().taskbar_widget.is_enabled();
    let open = MenuItem::with_id(app, OPEN, "Open GearPulse", true, None::<&str>)?;
    let refresh = MenuItem::with_id(app, REFRESH, "Refresh Devices", true, None::<&str>)?;
    let sep1 = PredefinedMenuItem::separator(app)?;
    let widget_toggle = CheckMenuItem::with_id(
        app,
        WIDGET_TOGGLE,
        "Taskbar widget",
        true,
        initial_widget,
        None::<&str>,
    )?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let quit = MenuItem::with_id(app, QUIT, "Quit", true, None::<&str>)?;
    let menu = Menu::with_items(app, &[&open, &refresh, &sep1, &widget_toggle, &sep2, &quit])?;
    app.manage(TrayWidgetMenu(Mutex::new(Some(widget_toggle))));

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .show_menu_on_left_click(false)
        .tooltip(APP_NAME)
        .on_menu_event(|app, event| match event.id().as_ref() {
            OPEN => {
                if let Some(window) = app.get_webview_window(MAIN_WINDOW) {
                    if let Err(error) = show_window(&window) {
                        eprintln!("Could not open Mouse-Head Hub: {error}");
                    }
                }
            }
            REFRESH => {
                let app = app.clone();
                tauri::async_runtime::spawn(async move {
                    refresh_devices_inner(&app).await;
                });
            }
            WIDGET_TOGGLE => {
                let next = !app.state::<AppState>().taskbar_widget.is_enabled();
                if let Err(error) = crate::taskbar_flyout::set_widget_enabled(app, next) {
                    eprintln!("Could not toggle taskbar widget from tray: {error}");
                }
            }
            QUIT => app.exit(0),
            _ => (),
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                if let Some(window) = tray.app_handle().get_webview_window(MAIN_WINDOW) {
                    if let Err(error) = toggle_window(&window) {
                        eprintln!("Could not toggle Mouse-Head Hub: {error}");
                    }
                }
            }
        });
    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }
    builder.build(app)?;
    Ok(())
}

pub(crate) fn set_widget_checked(app: &AppHandle, checked: bool) {
    if let Some(state) = app.try_state::<TrayWidgetMenu>() {
        let guard = state.0.lock().unwrap_or_else(|p| p.into_inner());
        if let Some(item) = guard.as_ref() {
            let _ = item.set_checked(checked);
        }
    }
}

fn show_window(window: &WebviewWindow) -> tauri::Result<()> {
    window.show()?;
    window.unminimize()?;
    window.set_focus()
}

fn toggle_window(window: &WebviewWindow) -> tauri::Result<()> {
    if window.is_visible()? && !window.is_minimized()? {
        window.hide()
    } else {
        show_window(window)
    }
}

pub(crate) fn on_window_event(window: &Window, event: &WindowEvent) {
    let label = window.label();
    if label == crate::taskbar_flyout::FLYOUT_WINDOW_LABEL {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            crate::taskbar_flyout::force_hide_flyout(window.app_handle());
        }
        return;
    }
    if label == crate::taskbar_flyout::PANEL_WINDOW_LABEL {
        match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                crate::taskbar_flyout::hide_panel(window.app_handle().clone());
            }
            WindowEvent::Focused(focused) => {
                crate::taskbar_flyout::on_panel_focus_change(window.app_handle(), *focused);
            }
            _ => (),
        }
        return;
    }
    if label != MAIN_WINDOW {
        return;
    }
    if let WindowEvent::CloseRequested { api, .. } = event {
        window.state::<AppState>().key_tester.stop_capture_all();
        if window.state::<AppState>().settings().minimize_to_tray {
            api.prevent_close();
            if let Err(error) = window.hide() {
                eprintln!("Could not minimize Mouse-Head Hub to the tray: {error}");
            }
        } else {
            crate::taskbar_flyout::destroy_popups(window.app_handle());
        }
    } else if let WindowEvent::Destroyed = event {
        window.state::<AppState>().key_tester.stop_capture_all();
    }
}

pub(crate) fn update_tooltip(
    app: &AppHandle,
    readings: &[BatteryReading<'_>],
) -> tauri::Result<()> {
    let Some(tray) = app.tray_by_id(TRAY_ID) else {
        return Ok(());
    };
    let mut tooltip = APP_NAME.to_owned();
    // The Windows tooltip buffer holds 128 UTF-16 units including its terminator.
    let mut remaining = 127 - APP_NAME.len();
    for reading in readings {
        let name = reading.name.replace(['\0', '\r', '\n'], " ");
        let line = format!("\n{name}: {}%", reading.percent);
        let length = line.encode_utf16().count();
        if length > remaining {
            break;
        }
        tooltip.push_str(&line);
        remaining -= length;
    }
    tray.set_tooltip(Some(tooltip))
}
