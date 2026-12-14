// Typed wrapper around every Tauri command and event the hub needs. Outside
// the desktop shell (`vite dev` in a plain browser) each call degrades to an
// empty result so the UI renders instead of crashing.

import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AudioSnapshot,
  BatteryEstimate,
  BatteryHistoryPoint,
  BatteryDevice,
  DeviceDb,
  HeadsetDevice,
  HeadsetSettingRequest,
  HidppMouseInfo,
  HidppMousePatch,
  HubSettings,
  HubSnapshot,
  SavedHeadsetState,
  UnifiedWirelessDevice,
} from "./types";

export const HUB_SNAPSHOT_EVENT = "hub-snapshot";
export const HUB_HISTORY_LIMIT = 120;

export const DEFAULT_HUB_SETTINGS: HubSettings = {
  horizontalWheelVolume: false,
  reverseWheelVolume: false,
  pollIntervalSec: 30,
  lowBatteryThreshold: 20,
  notificationsEnabled: true,
  minimizeToTray: true,
};

/** True when the page runs inside the Tauri webview (not a browser preview). */
export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function emptySnapshot(): HubSnapshot {
  return {
    updatedAtMs: 0,
    batteryDevices: [],
    headsets: [],
    batteryHubAvailable: false,
    headsetcontrolAvailable: false,
    errors: isTauriRuntime() ? [] : ["Desktop bridge unavailable. Run the Tauri app to read device data."],
  };
}

export function errorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" ? error : String(error);
}

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error: unknown) {
    throw new Error(errorMessage(error));
  }
}

export async function getHubSnapshot(): Promise<HubSnapshot> {
  if (!isTauriRuntime()) return emptySnapshot();
  return call<HubSnapshot>("get_hub_snapshot");
}

export async function refreshDevices(): Promise<HubSnapshot> {
  if (!isTauriRuntime()) return emptySnapshot();
  return call<HubSnapshot>("refresh_devices");
}

export async function getBatteryHistory(
  deviceKey: string,
  limit: number = HUB_HISTORY_LIMIT,
): Promise<BatteryHistoryPoint[]> {
  if (!isTauriRuntime()) return [];
  return call<BatteryHistoryPoint[]>("get_battery_history", { deviceKey, limit });
}

/** Null in a browser preview: there is no backend to answer with a snapshot. */
export async function applyHeadsetSetting(req: HeadsetSettingRequest): Promise<HubSnapshot | null> {
  if (!isTauriRuntime()) return null;
  return call<HubSnapshot>("apply_headset_setting", { req });
}

export async function getHubSettings(): Promise<HubSettings> {
  if (!isTauriRuntime()) return { ...DEFAULT_HUB_SETTINGS };
  return call<HubSettings>("get_hub_settings");
}

export async function updateHubSettings(settings: HubSettings): Promise<HubSettings> {
  if (!isTauriRuntime()) return { ...settings };
  return call<HubSettings>("update_hub_settings", { settings });
}

/** Subscribe to background poll snapshots; resolves to an unlisten function. */
export async function subscribeHubSnapshot(
  handler: (snapshot: HubSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<HubSnapshot>(HUB_SNAPSHOT_EVENT, (event) => handler(event.payload));
}

// ---------------------------------------------------------------------------
// Native capabilities: battery forecast, aliases, autostart, devices db, HID++
// ---------------------------------------------------------------------------

/** "Nothing known yet": every estimate empty, no history sampled. */
export function emptyBatteryEstimate(): BatteryEstimate {
  return {
    drainRatePctPerHour: null,
    estimatedRuntimeMin: null,
    estimatedChargeMin: null,
    sampleCount: 0,
  };
}

/** "No overlay loaded": an empty document the UI can render without a backend. */
export function emptyDeviceDb(): DeviceDb {
  return { version: 0, updatedAt: "", devices: [] };
}

/** Runtime, charge and drain forecast projected from the recorded history. */
export async function getBatteryEstimate(deviceKey: string): Promise<BatteryEstimate> {
  if (!isTauriRuntime()) return emptyBatteryEstimate();
  return call<BatteryEstimate>("get_battery_estimate", { deviceKey });
}

/** Rename a device; an empty alias removes the custom name. */
export async function setDeviceAlias(deviceKey: string, alias: string): Promise<void> {
  if (!isTauriRuntime()) return;
  await call<void>("set_device_alias", { deviceKey, alias });
}

/** Whether the hub starts with the Windows session. */
export async function getAutostartEnabled(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return call<boolean>("get_autostart_enabled");
}

/** Enables or disables the Windows autostart entry; returns the final state. */
export async function setAutostartEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return enabled;
  return call<boolean>("set_autostart_enabled", { enabled });
}

/**
 * Rendered HID support report with serial numbers masked. Collecting it walks
 * every HID interface, so call it on demand only.
 */
export async function collectHidDump(): Promise<string> {
  if (!isTauriRuntime()) return "";
  return call<string>("collect_hid_dump");
}

/** Embedded device database merged with the user's overlay file. */
export async function getDeviceDb(): Promise<DeviceDb> {
  if (!isTauriRuntime()) return emptyDeviceDb();
  return call<DeviceDb>("get_device_db");
}

/** Validates and persists a `devices-db.json` document, then returns the result. */
export async function updateDeviceDbJson(jsonStr: string): Promise<DeviceDb> {
  if (!isTauriRuntime()) {
    throw new Error("Updating the device database needs the desktop app.");
  }
  return call<DeviceDb>("update_device_db_json", { jsonStr });
}

/** Saved headset settings keyed by headset id. */
export async function getHeadsetStates(): Promise<Record<string, SavedHeadsetState>> {
  if (!isTauriRuntime()) return {};
  return call<Record<string, SavedHeadsetState>>("get_headset_states");
}

/** Turns auto-restore for one headset on or off; returns its new saved state. */
export async function setHeadsetAutoRestore(
  deviceId: string,
  enabled: boolean,
): Promise<SavedHeadsetState> {
  if (!isTauriRuntime()) return { deviceId, autoRestore: enabled };
  return call<SavedHeadsetState>("set_headset_auto_restore", { deviceId, enabled });
}

interface RustHidppMouseInfo {
  buttons?: HidppMouseInfo["buttons"];
  key: string;
  name: string;
  productId: number;
  slot: number;
  dpi?: number | null;
  dpiMin?: number | null;
  dpiMax?: number | null;
  dpiStep?: number | null;
  smartshiftSupported?: boolean;
  smartshiftWheelMode?: string | null;
  smartshiftAutoDisengage?: number | null;
  hiresSupported?: boolean;
  hiresEnabled?: boolean | null;
  hiresInverted?: boolean | null;
  thumbWheelSupported?: boolean;
  thumbWheelInverted?: boolean | null;
  easySwitchHosts?: number | null;
  easySwitchCurrent?: number | null;
}

interface RustHidppMousePatch {
  assignment?: [number, number];
  key: string;
  dpi?: number;
  smartshiftWheelMode?: "ratchet" | "freespin";
  smartshiftAutoDisengage?: number;
  hiresEnabled?: boolean;
  hiresInverted?: boolean;
  thumbWheelInverted?: boolean;
}

/** Every Logitech HID++ 2.0 mouse reachable over receiver or Bluetooth. */
export async function scanHidppMice(): Promise<HidppMouseInfo[]> {
  if (!isTauriRuntime()) return [];
  const found = await call<RustHidppMouseInfo[]>("scan_hidpp_mice");
  return Array.isArray(found) ? found.map(normalizeHidppMouse) : [];
}

/**
 * Applies one change to a HID++ mouse and returns its refreshed state. Null in
 * a browser preview, where no device can be reached.
 */
export async function applyHidppMousePatch(
  patch: HidppMousePatch,
): Promise<HidppMouseInfo | null> {
  if (!isTauriRuntime()) return null;
  const wirePatch: RustHidppMousePatch = {
    key: patch.deviceId,
    assignment: patch.assignment,
    ...(patch.dpi != null ? { dpi: patch.dpi } : {}),
    ...(patch.smartShiftMode != null ? { smartshiftWheelMode: patch.smartShiftMode } : {}),
    ...(patch.smartShiftThreshold != null
      ? { smartshiftAutoDisengage: patch.smartShiftThreshold }
      : {}),
    ...(patch.hiResScroll != null ? { hiresEnabled: patch.hiResScroll } : {}),
    ...(patch.invertScroll != null ? { hiresInverted: patch.invertScroll } : {}),
    ...(patch.thumbWheelInvert != null ? { thumbWheelInverted: patch.thumbWheelInvert } : {}),
  };
  return applyHidppMouseRequest(wirePatch);
}

/** Submit a host selection after confirmation in the Easy-Switch panel. */
export async function applyConfirmedHidppHostSwitch(
  deviceKey: string,
  host: number,
): Promise<HidppMouseInfo | null> {
  if (!isTauriRuntime()) return null;
  return applyHidppMouseRequest({ key: { deviceKey, hostIndex: host - 1 } });
}

async function applyHidppMouseRequest(
  patch: RustHidppMousePatch | { key: { deviceKey: string; hostIndex: number } },
): Promise<HidppMouseInfo | null> {
  const updated = await call<RustHidppMouseInfo>("apply_hidpp_mouse_patch", { patch });
  return updated ? normalizeHidppMouse(updated) : null;
}

/**
 * Maps the Rust HID++ wire object into the UI view model, converting 0-based
 * Easy-Switch host indices to 1-based UI labels and filling safe defaults.
 */
function normalizeHidppMouse(raw: RustHidppMouseInfo): HidppMouseInfo {
  const dpiMin = typeof raw.dpiMin === "number" && raw.dpiMin > 0 ? raw.dpiMin : 200;
  const dpiMax = typeof raw.dpiMax === "number" && raw.dpiMax > dpiMin ? raw.dpiMax : 8000;
  const dpiStep = typeof raw.dpiStep === "number" && raw.dpiStep > 0 ? raw.dpiStep : 50;
  const hostCount =
    typeof raw.easySwitchHosts === "number" && raw.easySwitchHosts >= 1
      ? raw.easySwitchHosts
      : 0;
  const activeHost =
    typeof raw.easySwitchCurrent === "number" && raw.easySwitchCurrent >= 0
      ? raw.easySwitchCurrent + 1
      : 1;
  return {
    id: raw.key,
    name: raw.name || "Logitech HID++ mouse",
    vendor: "Logitech",
    connection: raw.slot === 0xff ? "Direct / Bluetooth" : `Logitech Receiver (Slot ${raw.slot})`,
    connected: true,
    batteryPercent: null,
    charging: false,
    dpi: typeof raw.dpi === "number" ? raw.dpi : null,
    dpiMin,
    dpiMax,
    dpiStep,
    smartShiftSupported: raw.smartshiftSupported ?? false,
    smartShiftMode: raw.smartshiftWheelMode === "freespin" ? "freespin" : "ratchet",
    smartShiftThreshold:
      typeof raw.smartshiftAutoDisengage === "number" ? raw.smartshiftAutoDisengage : null,
    smartShiftThresholdMax: 50,
    hiResScroll: raw.hiresSupported ? (raw.hiresEnabled ?? false) : null,
    invertScroll: raw.hiresSupported ? (raw.hiresInverted ?? false) : null,
    thumbWheelInvert: raw.thumbWheelSupported ? (raw.thumbWheelInverted ?? false) : null,
    buttons: raw.buttons ?? [],
    activeHost,
    hostCount,
  };
}

// ---------------------------------------------------------------------------
// View-model helpers
// ---------------------------------------------------------------------------

function normalizeName(value: string): string {
  return value.toLowerCase().replace(/[^a-z0-9]+/g, "");
}

function namesMatch(a: string, b: string): boolean {
  const left = normalizeName(a);
  const right = normalizeName(b);
  if (left.length < 3 || right.length < 3) return false;
  if (left === right) return true;
  const [shorter, longer] = left.length <= right.length ? [left, right] : [right, left];
  return shorter.length >= 6 && longer.includes(shorter);
}

function headsetName(headset: HeadsetDevice): string {
  return headset.device || headset.product || headset.id;
}

function headsetSearchNames(headset: HeadsetDevice): string[] {
  const names = [headset.device, headset.product, `${headset.vendor} ${headset.product}`];
  return names.filter((name) => name.trim().length > 0);
}

function fromBatteryDevice(device: BatteryDevice, model: string): UnifiedWirelessDevice {
  return {
    model,
    key: device.key,
    name: device.name,
    kind: device.kind,
    via: device.via,
    percent: device.percent >= 0 ? device.percent : null,
    charging: device.charging,
    asleep: device.asleep,
    connected: device.connected,
    timeToEmptyMin: null,
    headsetId: null,
  };
}

function fromHeadset(headset: HeadsetDevice): UnifiedWirelessDevice {
  return {
    model: headsetName(headset),
    key: headset.id,
    name: headsetName(headset),
    kind: "headset",
    via: headset.vendor,
    percent: headset.batteryLevel ?? null,
    charging: headset.batteryStatus === "BATTERY_CHARGING",
    asleep: false,
    connected: true,
    timeToEmptyMin: headset.timeToEmptyMin ?? null,
    headsetId: headset.id,
  };
}

/**
 * Merge BatteryHub and HeadsetControl into one list, so a headset that both
 * sidecars see becomes a single card instead of two.
 */
export function mergeWirelessDevices(snapshot: HubSnapshot): UnifiedWirelessDevice[] {
  const batteryDevices = Array.isArray(snapshot.batteryDevices) ? snapshot.batteryDevices : [];
  const headsets = Array.isArray(snapshot.headsets) ? snapshot.headsets : [];
  const devices = batteryDevices.map((device) =>
    fromBatteryDevice(device, snapshot.deviceModels?.[device.key] ?? device.name),
  );

  for (const headset of headsets) {
    const names = headsetSearchNames(headset);
    const existing = devices.find(
      (device) =>
        device.headsetId === null &&
        (device.kind === "headset" || device.kind === "other") &&
        names.some((name) => namesMatch(device.model, name)),
    );
    if (!existing) {
      devices.push(fromHeadset(headset));
      continue;
    }
    existing.headsetId = headset.id;
    if (headset.status === "success") {
      existing.connected = true;
      existing.asleep = false;
    }
    existing.percent = existing.percent ?? headset.batteryLevel ?? null;
    existing.charging = existing.charging || headset.batteryStatus === "BATTERY_CHARGING";
    existing.timeToEmptyMin = headset.timeToEmptyMin ?? null;
    existing.via = existing.via || headset.vendor;
  }

  devices.sort((a, b) => {
    if (a.connected !== b.connected) return a.connected ? -1 : 1;
    const percentA = a.percent ?? -1;
    const percentB = b.percent ?? -1;
    if (percentA !== percentB) return percentB - percentA;
    return a.name.localeCompare(b.name);
  });
  return devices;
}

/** "11h 30m", "45m", "2h"; null when the estimate is missing. */
export function formatTimeToEmpty(minutes: number | null | undefined): string | null {
  if (minutes === null || minutes === undefined || minutes <= 0) return null;
  const hours = Math.floor(minutes / 60);
  const rest = Math.round(minutes % 60);
  if (hours === 0) return `${rest}m`;
  return rest === 0 ? `${hours}h` : `${hours}h ${rest}m`;
}

/** Local clock time of the last snapshot; "Never" before the first poll. */
export function formatUpdatedAt(timestampMs: number): string {
  if (!timestampMs) return "Never";
  return new Date(timestampMs).toLocaleTimeString(undefined, {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
  });
}

/**
 * One line describing a forecast: "~14h 20m remaining · 2.1%/h" while
 * discharging, "~45m to full" while charging, null without enough history.
 */
export function describeBatteryEstimate(estimate: BatteryEstimate | null): string | null {
  if (!estimate) return null;
  if (estimate.estimatedChargeMin !== null) {
    const charge = formatTimeToEmpty(estimate.estimatedChargeMin);
    return charge === null ? "Almost full" : `~${charge} to full`;
  }
  const runtime = formatTimeToEmpty(estimate.estimatedRuntimeMin);
  if (runtime === null) return null;
  const rate = estimate.drainRatePctPerHour;
  if (rate === null || !Number.isFinite(rate) || rate <= 0) return `~${runtime} remaining`;
  return `~${runtime} remaining · ${rate.toFixed(1)}%/h`;
}

/** "Available" / "Charging" / "Unavailable" from HeadsetControl's enum. */
export function batteryStatusLabel(status: string | null | undefined): string {
  switch (status) {
    case "BATTERY_AVAILABLE":
      return "Available";
    case "BATTERY_CHARGING":
      return "Charging";
    case "BATTERY_UNAVAILABLE":
      return "Unavailable";
    default:
      return "Unknown";
  }
}

export function clampPercent(percent: number | null): number {
  if (percent === null) return 0;
  return Math.min(100, Math.max(0, Math.round(percent)));
}

// ---------------------------------------------------------------------------
// Audio & microphones (WASAPI), floating battery widget, global hotkeys
// ---------------------------------------------------------------------------

/** "Nothing playing": an empty mixer the Audio panel can render without a backend. */
export function emptyAudioSnapshot(): AudioSnapshot {
  return { masterVolume: 0, masterMuted: false, microphones: [], sessions: [] };
}

/** Wire volume (0.0..1.0) to the 0..100 integer the UI displays. */
export function volumeToPercent(volume: number): number {
  if (!Number.isFinite(volume)) return 0;
  return Math.min(100, Math.max(0, Math.round(volume * 100)));
}

/** 0..100 UI percentage back to the 0.0..1.0 float the backend expects. */
export function percentToVolume(percent: number): number {
  if (!Number.isFinite(percent)) return 0;
  return Math.min(1, Math.max(0, Math.round(percent) / 100));
}

export async function subscribeWheelVolume(handler: (level: number) => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<number>("wheel-volume", (event) => handler(event.payload));
}

/** Master output volume and mute state plus every microphone and app session. */
export async function getAudioState(): Promise<AudioSnapshot> {
  if (!isTauriRuntime()) return emptyAudioSnapshot();
  return call<AudioSnapshot>("get_audio_state");
}

/** Set one channel of the default stereo output. */
export function setStereoLevel(index: number, level: number): Promise<AudioSnapshot> {
  return call<AudioSnapshot>("set_stereo_level", { index, level });
}

export async function setMasterVolume(volume: number, muted: boolean): Promise<AudioSnapshot> {
  if (!isTauriRuntime()) return emptyAudioSnapshot();
  return call<AudioSnapshot>("set_master_volume", { volume, muted });
}

/** Sets one microphone's volume; returns the refreshed mixer. */
export async function setMicVolume(
  deviceId: string,
  volume: number,
  muted: boolean,
): Promise<AudioSnapshot> {
  if (!isTauriRuntime()) return emptyAudioSnapshot();
  return call<AudioSnapshot>("set_mic_volume", { deviceId, volume, muted });
}

/** Sets one application's volume; returns the refreshed mixer. */
export async function setAppVolume(
  pid: number,
  volume: number,
  muted: boolean,
): Promise<AudioSnapshot> {
  if (!isTauriRuntime()) return emptyAudioSnapshot();
  return call<AudioSnapshot>("set_app_volume", { pid, volume, muted });
}

// A browser preview has no native window to show, so the toggle keeps a local
// flag: the button still reflects what it would do in the desktop app.
let previewWidgetVisible = false;

/** Shows or hides the frameless floating battery widget; returns its new state. */
export async function toggleBatteryWidget(): Promise<boolean> {
  if (!isTauriRuntime()) {
    previewWidgetVisible = !previewWidgetVisible;
    return previewWidgetVisible;
  }
  return call<boolean>("toggle_battery_widget");
}

/** Whether the global hotkeys are registered with Windows right now. */
export async function getHotkeysEnabled(): Promise<boolean> {
  if (!isTauriRuntime()) return false;
  return call<boolean>("get_hotkeys_enabled");
}

/** Registers or unregisters the global hotkeys; returns the final state. */
export async function setHotkeysEnabled(enabled: boolean): Promise<boolean> {
  if (!isTauriRuntime()) return enabled;
  return call<boolean>("set_hotkeys_enabled", { enabled });
}
