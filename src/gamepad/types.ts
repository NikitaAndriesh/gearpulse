export type GamepadFamily =
  | "xbox360"
  | "xboxSeries"
  | "xboxElite2"
  | "dualShock4"
  | "dualSense"
  | "dualSenseEdge"
  | "switchPro"
  | "manbaOne"
  | "gameSir"
  | "eightBitDo"
  | "flydigi"
  | "bigBigWon"
  | "genericXInput"
  | "genericDInput";

export type GamepadTransport = "usb" | "dongle24G" | "bluetooth" | "xInput";

export type GamepadTab = "overview" | "lighting" | "triggers" | "sticks" | "mapping" | "vendor";

export interface GamepadCapabilities {
  rumble: boolean;
  impulseTriggers: boolean;
  adaptiveTriggers: boolean;
  lightbarRgb: boolean;
  playerLeds: boolean;
  muteLed: boolean;
  gyro: boolean;
  touchpad: boolean;
  backPaddles: number;
  onboardScreenConfig: boolean;
  btUnlockRequired: boolean;
  sdlMappingFound: boolean;
}

export interface UsbDescriptorSummary {
  bcdDevice: number;
  manufacturer: string | null;
  product: string | null;
  serial: string | null;
  interfaceCount: number;
  configTotalLength: number;
  bIntervalIn: number | null;
}

export interface GamepadInfo {
  id: string;
  name: string;
  detectedModel: string;
  brand: string;
  family: GamepadFamily;
  transport: GamepadTransport;
  via: string;
  vendorId: number;
  productId: number;
  xinputSlot: number | null;
  hidPath: string | null;
  containerId: string | null;
  batteryKey: string | null;
  batteryPercent: number | null;
  batteryLevel: string | null;
  charging: boolean;
  connected: boolean;
  cloneSuspected: boolean;
  modelOverride: string | null;
  suggestedModels: string[];
  btFullReportUnlocked: boolean;
  pollingRateHz: number | null;
  capabilities: GamepadCapabilities;
  usbDescriptor: UsbDescriptorSummary | null;
}

export interface TouchPoint {
  active: boolean;
  id: number;
  x: number;
  y: number;
}

export interface GamepadInputFrame {
  deviceId: string;
  timestampMs: number;
  pollingRateHz: number;
  buttons: number;
  leftStick: [number, number];
  rightStick: [number, number];
  leftTrigger: number;
  rightTrigger: number;
  gyro: [number, number, number] | null;
  accel: [number, number, number] | null;
  touchpad: [TouchPoint, TouchPoint] | null;
  rawSource: string;
}

export type AdaptiveTriggerMode =
  | "off"
  | "feedback"
  | "weapon"
  | "vibration"
  | "bow"
  | "gallop";

export interface AdaptiveTriggerEffect {
  mode: AdaptiveTriggerMode;
  startPosition: number;
  endPosition: number;
  strength: number;
  frequency: number;
}

export interface GamepadPatch {
  deviceId: string;
  lightbarRgb?: [number, number, number];
  lightbarBrightness?: number;
  ds4Flash?: [number, number];
  playerLeds?: number;
  muteLed?: number;
  leftTrigger?: AdaptiveTriggerEffect;
  rightTrigger?: AdaptiveTriggerEffect;
  unlockBtFullReport?: boolean;
}

export interface RumbleRequest {
  deviceId: string;
  leftMotor: number;
  rightMotor: number;
  leftTrigger?: number;
  rightTrigger?: number;
  durationMs?: number;
}

export type StickCurvePreset = "linear" | "instant" | "aggressive" | "smooth" | "delayed";

export interface StickPreviewSettings {
  innerDeadzone: number;
  outerDeadzone: number;
  curve: StickCurvePreset;
  radialDeadzone: boolean;
}

export const BUTTON_FLAGS = {
  A: 1 << 0,
  B: 1 << 1,
  X: 1 << 2,
  Y: 1 << 3,
  LB: 1 << 4,
  RB: 1 << 5,
  BACK: 1 << 6,
  START: 1 << 7,
  GUIDE: 1 << 8,
  LS: 1 << 9,
  RS: 1 << 10,
  DPAD_UP: 1 << 11,
  DPAD_DOWN: 1 << 12,
  DPAD_LEFT: 1 << 13,
  DPAD_RIGHT: 1 << 14,
  TOUCHPAD: 1 << 15,
  MUTE: 1 << 16,
  PADDLE_1: 1 << 17,
  PADDLE_2: 1 << 18,
  PADDLE_3: 1 << 19,
  PADDLE_4: 1 << 20,
  FN_L: 1 << 21,
  FN_R: 1 << 22,
} as const;
