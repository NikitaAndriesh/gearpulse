import type {
  AtkAdvancedKey,
  AtkAdvancedKeyWrite,
  AtkDeadZone,
  AtkFeature,
  AtkFlag,
  AtkKeyboardProduct,
  AtkLightConfig,
  AtkLightZone,
  AtkRapidTrigger,
  AtkRgb,
  AtkZoneLight,
} from "@openmouse/keyboard-protocol/atk";
import type { KeyboardStatus } from "@openmouse/keyboard-protocol/drivers";
import type { AtkKeyboardState } from "@openmouse/keyboard-protocol/drivers/atk/hid";

/** Capabilities detected from the catalog entry, firmware version, and status reply. */
export interface AtkKeyboardCapabilities {
  readonly isMagneticHe: true;
  readonly hasMatrix: boolean;
  readonly rows: number | null;
  readonly cols: number | null;
  readonly hasTravelLimits: boolean;
  readonly isWireless: boolean;
  readonly isFirmwareV2: boolean;
  readonly supportsKeymapRead: boolean;
  readonly supportsPerKeyLighting: boolean;
  readonly supportsPerKeyTravel: boolean;
  readonly supportsAdvancedKeys: boolean;
  readonly supportsZoneLighting: boolean;
  /** The ATK HID protocol does not expose keymap writes, layer switching, macros, or HID battery. */
  readonly supportsKeymapWrite: false;
  readonly supportsLayers: false;
  readonly supportsMacros: false;
  readonly supportsBatteryHid: false;
}

export interface AtkKeyTravelEntry {
  readonly travelMm: number;
  readonly rapidTrigger: AtkRapidTrigger;
}

export interface AtkKeyboardWorkspace {
  readonly product: AtkKeyboardProduct;
  readonly capabilities: AtkKeyboardCapabilities;
  readonly status: KeyboardStatus;
  readonly state: AtkKeyboardState;
  /** Row-major flat keymap (rows * cols 16-bit VIA keycodes), or null when unavailable. */
  readonly keymap: readonly number[] | null;
  /** Cached per-key travel and rapid trigger keyed by `${row}:${col}`. */
  readonly keyTravel: Readonly<Record<string, AtkKeyTravelEntry>>;
  /** Cached zone lighting keyed by AtkLightZone (`240..243`). */
  readonly zoneLights: Readonly<Record<number, AtkZoneLight | null>>;
  /** Cached per-key RGB keyed by flat key index (`row * cols + col`). */
  readonly keyLights: Readonly<Record<number, AtkRgb>>;
  /** Cached advanced key slots (`0..19`). */
  readonly advancedKeys: Readonly<Record<number, AtkAdvancedKey>>;
  /** Summary of the most recent acknowledge-only MT/TGL/DKS write. */
  readonly lastTapDanceNote: string | null;
}

export type AtkKeyboardCommand =
  | { kind: "atkPolling"; hz: number }
  | { kind: "atkSleep"; seconds: number }
  | { kind: "atkDeadZone"; zone: AtkDeadZone }
  | { kind: "atkFeature"; change: Partial<Omit<AtkFeature, "keyMode">> }
  | { kind: "atkFlag"; flag: AtkFlag; enabled: boolean }
  | { kind: "atkLight"; config: AtkLightConfig }
  | { kind: "atkReadZoneLight"; zone: AtkLightZone }
  | { kind: "atkZoneLight"; zone: AtkLightZone; light: AtkZoneLight }
  | { kind: "atkReadKeyLight"; key: number }
  | { kind: "atkKeyLight"; keys: readonly number[]; color: AtkRgb }
  | { kind: "atkReadKey"; row: number; col: number }
  | { kind: "atkReadAllKeys" }
  | {
    kind: "atkSetTravel";
    keys: readonly { row: number; col: number }[];
    travelMm?: number;
    rapidTrigger?: AtkRapidTrigger;
  }
  | { kind: "atkReadAdvanced"; index: number }
  | { kind: "atkReadAllAdvanced" }
  | { kind: "atkSetAdvanced"; index: number; write: AtkAdvancedKeyWrite }
  | { kind: "atkClearAdvanced"; index: number }
  | { kind: "atkSetMt"; index: number; tap: number; hold: number; delayMs: number }
  | { kind: "atkSetTgl"; index: number; key: number; delayMs: number }
  | { kind: "atkSetDks"; index: number; codes: readonly number[]; top: number; bottom: number };
