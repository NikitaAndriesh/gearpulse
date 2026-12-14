// JSON shapes shared with the Rust side. Every interface mirrors
// tmp-dev/mouse-head-hub/CONTRACT.md exactly; Rust serializes them with
// `#[serde(rename_all = "camelCase")]`.

/** A wireless device reported by BatteryHub (`BatteryHub.exe --json`). */
export interface BatteryDevice {
  key: string;
  name: string;
  via: string;
  kind: string;
  /** -1 when BatteryHub has no percentage for the device. */
  percent: number;
  level: string;
  detail: string;
  charging: boolean;
  asleep: boolean;
  connected: boolean;
  millivolts: number;
  graceSec: number;
}

/** A headset reported by HeadsetControl (`headsetcontrol.exe -o json`). */
export interface HeadsetDevice {
  id: string;
  status: string;
  device: string;
  vendor: string;
  product: string;
  idVendor: string;
  idProduct: string;
  /** e.g. "CAP_SIDETONE", "CAP_BATTERY_STATUS", "CAP_EQUALIZER". */
  capabilities: string[];
  capabilitiesStr: string[];
  /** "BATTERY_AVAILABLE" | "BATTERY_CHARGING" | "BATTERY_UNAVAILABLE" | null. */
  batteryStatus: string | null;
  batteryLevel: number | null;
  timeToEmptyMin: number | null;
  chatmix: number | null;
  /** Preset name -> per-band gain in dB, ordered by HeadsetControl's index. */
  equalizerPresets: Record<string, number[]>;
}

export type ParametricEqFilterType =
  | "peaking"
  | "lowShelf"
  | "highShelf"
  | "lowPass"
  | "highPass"
  | "notch";

export interface ParametricEqBand {
  frequency: number;
  gain: number;
  qFactor: number;
  filterType: ParametricEqFilterType;
}

export interface LightColor {
  r: number;
  g: number;
  b: number;
}

export interface AncButtonModes {
  off: boolean;
  anc: boolean;
  ambient: boolean;
}

/** Frontend -> `apply_headset_setting`. Only the fields to change are set. */
export interface HeadsetSettingRequest {
  deviceId?: string | null;
  /** 0..=128 */
  sidetone?: number | null;
  /** Minutes (0 disables inactivity power-off; range depends on device, usually 0..=90 or discrete up to 255). */
  inactiveTime?: number | null;
  lights?: boolean | null;
  lightColor?: LightColor | null;
  voicePrompts?: boolean | null;
  rotateToMute?: boolean | null;
  /** 0-based index into the device's preset list. */
  equalizerPreset?: number | null;
  /** Raw per-band gains in dB. */
  equalizerCurve?: number[] | null;
  parametricEqualizer?: ParametricEqBand[] | null;
  microphoneMuteLedBrightness?: number | null;
  /** 0..=128 */
  microphoneVolume?: number | null;
  volumeLimiter?: boolean | null;
  btWhenPoweredOn?: boolean | null;
  /** 0..=2 (SteelSeries Nova 7 call ducking mode). */
  btCallVolume?: number | null;
  /** 0..=2 (or 0..=1 on EPOS H3PRO Hybrid). */
  noiseFilter?: number | null;
  /** 0..=128 */
  headsetVolume?: number | null;
  /** 0 or 1 */
  notificationSound?: number | null;
  /** 0 = off, 1 = ANC, 2 = ambient */
  ancMode?: number | null;
  /** 0 = off, 1 = ANC, 2 = ambient, 3 = last */
  ancStartupMode?: number | null;
  ancButtonModes?: AncButtonModes | null;
}

export interface BatteryHistoryPoint {
  timestampMs: number;
  percent: number;
  charging: boolean;
}

/** Runtime and charge forecast for one device (`get_battery_estimate`). */
export interface BatteryEstimate {
  /** Percentage points the device loses per hour while discharging. */
  drainRatePctPerHour: number | null;
  /** Minutes until the battery is empty at the observed drain rate. */
  estimatedRuntimeMin: number | null;
  /** Minutes until the battery is full while charging. */
  estimatedChargeMin: number | null;
  /** Readings the estimate was computed from; 0 means "not enough history". */
  sampleCount: number;
}

/** One device row of `devices-db.json`; both IDs are hexadecimal text. */
export interface DeviceDbEntry {
  vid: string;
  pid: string;
  name: string;
  brand: string;
  /** "headset" | "mouse" | "keyboard" | "controller". */
  kind: string;
  protocol: string;
  capabilities: string[];
}

/** The effective device database: the embedded copy merged with an overlay. */
export interface DeviceDb {
  version: number;
  /** ISO-8601 timestamp of the document that produced this database. */
  updatedAt: string;
  devices: DeviceDbEntry[];
}

/**
 * Settings kept for one headset so they survive a reconnect. Every field is
 * optional: only what the headset actually reported is stored, and a file
 * written by an older build may predate a field.
 */
export interface SavedHeadsetState {
  deviceId?: string;
  sidetone?: number | null;
  inactiveTime?: number | null;
  lights?: boolean | null;
  lightColor?: LightColor | null;
  voicePrompts?: boolean | null;
  rotateToMute?: boolean | null;
  equalizerPreset?: number | null;
  equalizerCurve?: number[] | null;
  parametricEqualizer?: ParametricEqBand[] | null;
  microphoneMuteLedBrightness?: number | null;
  microphoneVolume?: number | null;
  volumeLimiter?: boolean | null;
  btWhenPoweredOn?: boolean | null;
  btCallVolume?: number | null;
  noiseFilter?: number | null;
  headsetVolume?: number | null;
  ancMode?: number | null;
  ancStartupMode?: number | null;
  ancButtonModes?: AncButtonModes | null;
  /** Reapply the saved values automatically when the headset connects. */
  autoRestore?: boolean;
  updatedAtMs?: number;
}

/** SmartShift wheel behaviour: clicky ratchet or free-spinning wheel. */
export type HidppWheelMode = "ratchet" | "freespin";

/** A Logitech HID++ 2.0 mouse as reported by `scan_hidpp_mice`. */
export interface HidppMouseInfo {
  buttons: { cid: number; target: number; allowed: number[] }[];
  /** Stable identity of the device across reconnects. */
  id: string;
  name: string;
  vendor: string;
  /** Connection route, e.g. "Logitech Bolt receiver". */
  connection: string;
  connected: boolean;
  batteryPercent: number | null;
  charging: boolean;
  dpi: number | null;
  dpiMin: number;
  dpiMax: number;
  dpiStep: number;
  smartShiftSupported: boolean;
  smartShiftMode: HidppWheelMode;
  /** Auto-disengage threshold while in free-spin, in percent of wheel force. */
  smartShiftThreshold: number | null;
  smartShiftThresholdMax: number;
  hiResScroll: boolean | null;
  invertScroll: boolean | null;
  thumbWheelInvert: boolean | null;
  /** Easy-Switch channel currently paired to the host, 1-based. */
  activeHost: number;
  /** Easy-Switch channels the device exposes (normally 3). */
  hostCount: number;
}

/**
 * Fields to change with `apply_hidpp_mouse_patch`. Anything left undefined or
 * null keeps the value the mouse currently reports.
 */
export interface HidppMousePatch {
  assignment?: [number, number];
  deviceId: string;
  dpi?: number | null;
  smartShiftMode?: HidppWheelMode | null;
  smartShiftThreshold?: number | null;
  hiResScroll?: boolean | null;
  invertScroll?: boolean | null;
  thumbWheelInvert?: boolean | null;
}

export interface HubSettings {
  horizontalWheelVolume: boolean;
  reverseWheelVolume: boolean;
  pollIntervalSec: number;
  lowBatteryThreshold: number;
  notificationsEnabled: boolean;
  minimizeToTray: boolean;
}

/** One Windows recording endpoint reported by WASAPI. */
export interface AudioEndpoint {
  id: string;
  name: string;
  /** 0.0..1.0 in the wire JSON; the UI shows it as 0..100%. */
  volume: number;
  muted: boolean;
  isDefault: boolean;
}

/** One application playing audio, identified by process id. */
export interface AppAudioSession {
  pid: number;
  name: string;
  /** 0.0..1.0 in the wire JSON; the UI shows it as 0..100%. */
  volume: number;
  muted: boolean;
}

/** Full WASAPI mixer state returned by `get_audio_state`. */
export interface AudioSnapshot {
  outputName?: string | null;
  stereoLevels?: [number, number] | null;
  /** 0.0..1.0 in the wire JSON; the UI shows it as 0..100%. */
  masterVolume: number;
  masterMuted: boolean;
  microphones: AudioEndpoint[];
  sessions: AppAudioSession[];
}

export interface HeadsetControls {
  readableCaps?: string[];
  inactiveTime: number | null;
  sidetone: number | null;
  lights?: boolean | null;
  lightColor?: LightColor | null;
  voicePrompts?: boolean | null;
  equalizerPreset?: number | null;
  frequencies: number[];
  gains: number[];
  microphoneVolume?: number | null;
  volumeLimiter?: boolean | null;
  noiseFilter?: number | null;
  headsetVolume?: number | null;
  ancMode?: number | null;
  micMuted?: boolean | null;
  micAttached?: boolean | null;
}

export interface HubSnapshot {
  deviceModels?: Record<string, string>;
  headsetControls?: Record<string, HeadsetControls>;
  updatedAtMs: number;
  batteryDevices: BatteryDevice[];
  headsets: HeadsetDevice[];
  batteryHubAvailable: boolean;
  headsetcontrolAvailable: boolean;
  errors: string[];
}

/** Toast severities the hub shell can surface. */
export type NotifyKind = "success" | "error" | "info";

/** Panels report the outcome of a command through this callback. */
export type Notify = (kind: NotifyKind, message: string) => void;

import type { GamepadInfo } from "../gamepad/types";

/** One wireless card on the Overview: BatteryHub and HeadsetControl merged. */
export interface UnifiedWirelessDevice {
  pointerId?: string;
  gamepadId?: string;
  gamepad?: GamepadInfo;
  model: string;
  /** BatteryHub key when known, otherwise the HeadsetControl id. */
  key: string;
  name: string;
  kind: string;
  /** Connection route, e.g. "Logitech receiver" or the headset vendor. */
  via: string;
  percent: number | null;
  charging: boolean;
  asleep: boolean;
  connected: boolean;
  timeToEmptyMin: number | null;
  /** Set when HeadsetControl also knows this device. */
  headsetId: string | null;
}
