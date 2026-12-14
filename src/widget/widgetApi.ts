import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "../hub/api";
import type { HidppMouseInfo } from "../hub/types";

export const FLYOUT_SHOWN_EVENT = "taskbar-flyout-shown";
export const PANEL_SHOWN_EVENT = "taskbar-panel-shown";
export const WIDGET_SETTINGS_CHANGED_EVENT = "taskbar-widget-settings-changed";

const CANDIDATE_DPI_PRESETS = [400, 800, 1600, 3200, 6400] as const;

export interface TaskbarWidgetSettings {
  taskbarWidgetEnabled: boolean;
  taskbarWidgetBackground: boolean;
  taskbarWidgetFlyoutOnHover: boolean;
  taskbarWidgetCompact: boolean;
}

export type TaskbarWidgetSettingsPatch = Partial<TaskbarWidgetSettings>;

export const DEFAULT_TASKBAR_WIDGET_SETTINGS: TaskbarWidgetSettings = {
  taskbarWidgetEnabled: true,
  taskbarWidgetBackground: false,
  taskbarWidgetFlyoutOnHover: true,
  taskbarWidgetCompact: false,
};

let previewWidgetSettings: TaskbarWidgetSettings = { ...DEFAULT_TASKBAR_WIDGET_SETTINGS };

export async function openMainWindow(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("open_main_window");
}

export async function hideFlyout(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("hide_flyout");
}

export async function hidePanel(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("hide_panel");
}

export async function quitApp(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("quit_app");
}

export async function resizeFlyout(width: number, height: number): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("resize_flyout", { width, height });
}

export async function setFlyoutInteracting(interacting: boolean): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("set_flyout_interacting", { interacting });
}

export async function getBatteryWidgetVisible(): Promise<boolean> {
  if (!isTauriRuntime()) return previewWidgetSettings.taskbarWidgetEnabled;
  return invoke<boolean>("get_battery_widget_visible");
}

export async function getTaskbarWidgetSettings(): Promise<TaskbarWidgetSettings> {
  if (!isTauriRuntime()) return { ...previewWidgetSettings };
  return invoke<TaskbarWidgetSettings>("get_taskbar_widget_settings");
}

export async function updateTaskbarWidgetSettings(
  patch: TaskbarWidgetSettingsPatch,
): Promise<TaskbarWidgetSettings> {
  if (!isTauriRuntime()) {
    previewWidgetSettings = { ...previewWidgetSettings, ...patch };
    return { ...previewWidgetSettings };
  }
  return invoke<TaskbarWidgetSettings>("update_taskbar_widget_settings", { patch });
}

export async function subscribeTaskbarWidgetSettings(
  handler: (settings: TaskbarWidgetSettings) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<TaskbarWidgetSettings>(WIDGET_SETTINGS_CHANGED_EVENT, (event) =>
    handler(event.payload),
  );
}

export async function subscribePopupShown(
  eventName: typeof FLYOUT_SHOWN_EVENT | typeof PANEL_SHOWN_EVENT,
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<void>(eventName, () => handler());
}

/**
 * Returns real, hardware-valid DPI preset chips snapped onto the mouse's
 * reported `[dpiMin, dpiMax]` and `dpiStep` grid, or `[]` if DPI is unsupported.
 */
export function mouseDpiPresets(mouse: HidppMouseInfo): number[] {
  if (mouse.dpi === null || !mouse.connected) return [];
  const min = mouse.dpiMin > 0 ? mouse.dpiMin : 200;
  const max = mouse.dpiMax >= min ? mouse.dpiMax : min;
  const step = mouse.dpiStep > 0 ? mouse.dpiStep : 50;

  const presets: number[] = [];
  for (const target of CANDIDATE_DPI_PRESETS) {
    if (target < min || target > max) continue;
    const stepsFromMin = Math.round((target - min) / step);
    const snapped = Math.min(max, Math.max(min, min + stepsFromMin * step));
    if (Math.abs(snapped - target) <= target * 0.12 && !presets.includes(snapped)) {
      presets.push(snapped);
    }
  }
  return presets;
}
