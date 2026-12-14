export type OutputTarget = "xbox360Wired" | "dualShock4Wired";

export type LogicalButton =
  | "south"
  | "east"
  | "west"
  | "north"
  | "l1"
  | "r1"
  | "l2Click"
  | "r2Click"
  | "select"
  | "start"
  | "l3"
  | "r3"
  | "home"
  | "dpadUp"
  | "dpadDown"
  | "dpadLeft"
  | "dpadRight"
  | "paddle1"
  | "paddle2"
  | "paddle3"
  | "paddle4"
  | "fnLeft"
  | "fnRight"
  | "touchpadClick"
  | "micMute";

export interface ButtonMapping {
  from: LogicalButton;
  to: LogicalButton;
}

export type DeadzoneShape = "radial" | "axial";
export type StickCurve = "linear" | "instant" | "aggressive" | "smooth" | "delayed" | "custom";

export interface StickSettings {
  innerDeadzone: number;
  outerDeadzone: number;
  antiDeadzone: number;
  shape: DeadzoneShape;
  curve: StickCurve;
  curveGamma: number;
  invertY: boolean;
}

export interface TriggerSettings {
  deadzone: number;
  maxThreshold: number;
  hairTrigger: boolean;
}

export type GyroMode = "off" | "rightStick" | "leftStick" | "mouse";

export interface GyroSettings {
  mode: GyroMode;
  sensitivity: number;
  deadzoneDegS: number;
  invertX: boolean;
  invertY: boolean;
  activationButton: LogicalButton | null;
}

export interface RemapProfile {
  id: string;
  name: string;
  target: OutputTarget;
  buttonMappings: ButtonMapping[];
  leftStick: StickSettings;
  rightStick: StickSettings;
  leftTrigger: TriggerSettings;
  rightTrigger: TriggerSettings;
  gyro: GyroSettings;
  pollRateHz: number;
}

export interface GamepadRemapConfig {
  enabled: boolean;
  startOnLaunch: boolean;
  activeProfileId: string;
  sourceDeviceId: string | null;
  useHidhide: boolean;
  cloakInstanceIds: string[];
  profiles: RemapProfile[];
}

export interface DriverPresence {
  id: string;
  name: string;
  installed: boolean;
  running: boolean;
  deviceAccessible: boolean;
  version: string | null;
  serviceState: string;
  imagePath: string | null;
  releasesUrl: string;
  uninstallHint: string;
}

export interface RemapDriversStatus {
  virtualBusReady: boolean;
  activeBusName: string | null;
  hidhideReady: boolean;
  vigembus: DriverPresence;
  luminalVgbus: DriverPresence;
  hidhide: DriverPresence;
  antiCheatWarning: string;
}

export interface RemapDeviceCandidate {
  id: string;
  name: string;
  transport: string;
  vendorId: number;
  productId: number;
  instanceId: string | null;
  hidPath: string | null;
  xinputSlot: number | null;
  familyHint: string;
  hasGyro: boolean;
  cloakable: boolean;
  cloakNote: string | null;
  isVirtualVigEm?: boolean;
}

export interface RemapStatusSnapshot {
  enabled: boolean;
  running: boolean;
  activeProfileId: string;
  activeDeviceName: string | null;
  framesSent: number;
  pollRateHz: number;
  cloakedInstances: string[];
  pendingJournalRevert: boolean;
  lastError: string | null;
}

export interface ResetHidHideResult {
  outcome: string;
  removedWhitelistCount: number;
  removedBlacklistCount: number;
  restoredActive: boolean | null;
  status: RemapStatusSnapshot;
}
