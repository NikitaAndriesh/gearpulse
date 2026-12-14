/**
 * Type definitions for GearPulse vendor gamepad protocols
 * (KeyLinker BLE, GameSir, 8BitDo, BIGBIG WON ZKM, Flydigi).
 *
 * GearPulse is licensed under AGPL-3.0-or-later.
 */

export type VendorBrand = "gameSir" | "eightBitDo" | "bigBigWonZkm" | "flydigi";

export interface SafetyGuardStatus {
  readonly writesBlocked: boolean;
  readonly receiverUpdateMode: boolean;
  readonly dfuMode: boolean;
  readonly jieliUbootMode: boolean;
  readonly detectedDevices: readonly string[];
  readonly reasons: readonly string[];
}

export interface KeyLinkerBleCandidate {
  readonly address: string;
  readonly name: string;
  readonly rssi: number;
  readonly isZhixuOui: boolean;
  readonly hasKeylinkerService: boolean;
  readonly hasBlueMfrData: boolean;
}

export interface KeyLinkerStickConfig {
  inner: number;
  outer: number;
  curve: [number, number, number, number];
  invertX: boolean;
  invertY: boolean;
  swap: boolean;
}

export interface KeyLinkerSticksConfig {
  left: KeyLinkerStickConfig;
  right: KeyLinkerStickConfig;
  tag: number;
}

export interface KeyLinkerTriggerConfig {
  /** Internal 0..200 scale (0..100% * 2). */
  inner: number;
  outer: number;
  curve: [number, number, number, number];
  swap: boolean;
}

export interface KeyLinkerTriggersConfig {
  left: KeyLinkerTriggerConfig;
  right: KeyLinkerTriggerConfig;
  tag: number;
}

export interface KeyLinkerMotorsConfig {
  motors: [number, number, number, number];
  sleepMinutes: number;
  tag: number;
}

export interface KeyLinkerLightZone {
  color: [number, number, number];
  breathing: boolean;
  brightness: number;
  speed: number;
}

export interface KeyLinkerLightsConfig {
  zones: KeyLinkerLightZone[];
}

export interface KeyLinkerRemapConfig {
  buttons: number[];
  targets: number[];
  buttonNames: string[];
}

export interface KeyLinkerConfig {
  readonly address: string;
  readonly deviceInfoHex: string | null;
  readonly features: number[] | null;
  readonly macroV2: boolean;
  readonly sticks: KeyLinkerSticksConfig | null;
  readonly triggers: KeyLinkerTriggersConfig | null;
  readonly motors: KeyLinkerMotorsConfig | null;
  readonly lights: KeyLinkerLightsConfig | null;
  readonly remap: KeyLinkerRemapConfig | null;
  readonly warnings: readonly string[];
}

export interface KeyLinkerPatch {
  sticks?: KeyLinkerSticksConfig;
  triggers?: KeyLinkerTriggersConfig;
  motors?: KeyLinkerMotorsConfig;
  lights?: KeyLinkerLightsConfig;
  remap?: KeyLinkerRemapConfig;
}

export interface KeyLinkerWriteOutcome {
  readonly previous: KeyLinkerConfig;
  readonly applied: KeyLinkerConfig;
  readonly verified: boolean;
  readonly mismatches: readonly string[];
}

export interface GameSirDeviceInfo {
  readonly path: string;
  readonly product: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly profileWritable: boolean;
}

export interface EightBitDoDeviceInfo {
  readonly path: string;
  readonly product: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly generation: "ultimate2" | "ultimate1";
}

export interface ZkmDeviceInfo {
  readonly path: string;
  readonly product: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly idleDongle: boolean;
}

export interface FlydigiDeviceInfo {
  readonly path: string;
  readonly product: string;
  readonly vendorId: number;
  readonly productId: number;
  readonly generation: "v1" | "v2Gpa6";
}

export interface VendorScanSnapshot {
  readonly safety: SafetyGuardStatus;
  readonly gamesir: readonly GameSirDeviceInfo[];
  readonly eightbitdo: readonly EightBitDoDeviceInfo[];
  readonly zkm: readonly ZkmDeviceInfo[];
  readonly flydigi: readonly FlydigiDeviceInfo[];
}

export interface RgbColor {
  r: number;
  g: number;
  b: number;
}

export interface GameSirLightFrame {
  lowerLeft: RgbColor;
  lowerRight: RgbColor;
  upperLeft: RgbColor;
  home: RgbColor;
  upperRight: RgbColor;
}

export interface GameSirLightAnimation {
  keyframeCount: number;
  effectCount: number;
  speed: number;
  brightness: number;
  frames: GameSirLightFrame[];
}

export interface GameSirLightProfile {
  activeAnimation: number;
  animations: GameSirLightAnimation[];
  audioReactive: boolean;
  userEffectIndex: number;
  profileLed: RgbColor;
  raiseToWake: boolean;
  standbyMinutes: number;
  reserved: number[];
}

export interface GameSirDeadzone {
  enabled: boolean;
  start: number;
  end: number;
  antiStart: number;
  antiEnd: number;
}

export interface GameSirCurve {
  enabled: boolean;
  curveType: number;
  curvature: number;
  points: [number, number][];
}

export interface GameSirKeyMapping {
  turboEnabled: boolean;
  turboSpeed: number;
  mapEnabled: boolean;
  mapTo: [number, number, number];
  toggle: boolean;
}

export interface GameSirGameProfile {
  name: string;
  fun: {
    motors: {
      left: number;
      right: number;
      leftTrigger: number;
      rightTrigger: number;
    };
    audio: {
      enabled: boolean;
      volume: number;
      mixer: number;
      micMute: number;
      micSensitivity: number;
    };
    shift: {
      enabled: boolean;
      value: number;
    };
    dpadDiagonalLock: boolean;
    xinputAbxySwap: boolean;
    switchAbxySwap: boolean;
    reportRate: number;
    reserved: number[];
  };
  buttons: GameSirKeyMapping[];
  l4: { mapping: GameSirKeyMapping; macroCfg: unknown };
  r4: { mapping: GameSirKeyMapping; macroCfg: unknown };
  lt: {
    mapping: GameSirKeyMapping;
    deadzone: GameSirDeadzone;
    hairTrigger: { enabled: boolean; mode: number; start: number; end: number };
    curve: GameSirCurve;
  };
  rt: {
    mapping: GameSirKeyMapping;
    deadzone: GameSirDeadzone;
    hairTrigger: { enabled: boolean; mode: number; start: number; end: number };
    curve: GameSirCurve;
  };
  leftStick: {
    enabled: boolean;
    square: number;
    deadzone: GameSirDeadzone;
    curve: GameSirCurve;
    map: unknown;
  };
  rightStick: {
    enabled: boolean;
    square: number;
    deadzone: GameSirDeadzone;
    curve: GameSirCurve;
    map: unknown;
  };
  gyroAim: unknown;
  gyroTilt: unknown;
}

export interface GameSirConfig {
  readonly firmware: { controller: string; dongle: string } | null;
  activeProfile: number;
  readonly profileWritable: boolean;
  gameProfile: GameSirGameProfile | null;
  lightProfile: GameSirLightProfile | null;
}

export interface EightBitDoSlot {
  slot: number;
  enabled: boolean;
  name: string;
  rumbleEnabled: boolean;
  rumbleLeft: number;
  rumbleRight: number;
  sticksEnabled: boolean;
  leftStickInner: number;
  leftStickOuter: number;
  rightStickInner: number;
  rightStickOuter: number;
  triggersEnabled: boolean;
  leftTriggerStart: number;
  leftTriggerEnd: number;
  rightTriggerStart: number;
  rightTriggerEnd: number;
  specialEnabled: boolean;
  specialBits: number;
  mappingEnabled: boolean;
  mappings: number[];
  ledDynamicColor: number | null;
  ledDynamicBg: number | null;
  ledHotwheelSpeed: number | null;
}

export interface EightBitDoConfig {
  readonly generation: "ultimate2" | "ultimate1";
  readonly firmwareVersion: string | null;
  readonly batteryPercent: number | null;
  activeSlot: number;
  readonly gamepadMode: number;
  ledTheme: number | null;
  slots: EightBitDoSlot[];
  readonly buttonNames: readonly string[];
}

export interface ZkmStickCurve {
  deadzone: number;
  antiDeadzone: number;
  curve: [number, number, number, number];
  outer: number;
  maxOutput: number;
}

export interface ZkmProfile280 {
  hairTriggerLeft: boolean;
  hairTriggerRight: boolean;
  ltStart: number;
  ltFull: number;
  rtStart: number;
  rtFull: number;
  leftStick: ZkmStickCurve;
  rightStick: ZkmStickCurve;
  turboMask: number;
  turboSpeed: number;
  keyMappings: number[];
}

export interface ZkmConfig {
  readonly modelMarker: string;
  readonly zkmVersion: number | null;
  readonly profileSize: number;
  readonly profileWritable: boolean;
  readonly activeSlot: number;
  readonly wired: boolean;
  readonly batteryPercent: number | null;
  pollingRateHz: number | null;
  ledBrightness: number | null;
  logoColor: [number, number, number] | null;
  profile280: ZkmProfile280 | null;
}

export interface FlydigiConfig {
  readonly generation: "v1" | "v2Gpa6";
  readonly modelName: string;
  activeSlot: number | null;
  readonly versions: { global: number; mapping: number; lighting: number } | null;
  global: {
    displayName: string;
    sleepMinutes: number;
    quickSwitching: boolean;
    stickAutoAdjust: boolean;
    localMapping: boolean;
    usbReportRateHz: number;
    stickResolutionBits: number;
    allowThirdParty: boolean;
    xinputHome: boolean;
  } | null;
  readonly writable: boolean;
}

export type HidVendorConfig =
  | { brand: "gameSir"; config: GameSirConfig }
  | { brand: "eightBitDo"; config: EightBitDoConfig }
  | { brand: "bigBigWonZkm"; config: ZkmConfig }
  | { brand: "flydigi"; config: FlydigiConfig };

export type HidVendorPatch =
  | { brand: "gameSir"; patch: Partial<GameSirConfig> }
  | {
      brand: "eightBitDo";
      patch: { activeSlot?: number; ledTheme?: number; slot?: EightBitDoSlot };
    }
  | {
      brand: "bigBigWonZkm";
      patch: {
        pollingRateHz?: number;
        ledBrightness?: number;
        logoColor?: [number, number, number];
        stripLights?: Array<{
          zone: number;
          mode: number;
          speed: number;
          brightness: number;
          color: [number, number, number];
        }>;
        profile280?: ZkmProfile280;
      };
    }
  | {
      brand: "flydigi";
      patch: {
        activeSlot?: number;
        sleepMinutes?: number;
        usbReportRateHz?: number;
        stickAutoAdjust?: boolean;
        localMapping?: boolean;
        xinputHome?: boolean;
      };
    };

export interface HidVendorWriteOutcome {
  readonly previous: HidVendorConfig;
  readonly applied: HidVendorConfig;
  readonly verified: boolean;
  readonly mismatches: readonly string[];
}
