/**
 * Typed Tauri IPC wrappers + pure UI helpers for vendor gamepad protocols.
 * GearPulse is licensed under AGPL-3.0-or-later.
 */

import { invoke } from "@tauri-apps/api/core";
import type {
  HidVendorConfig,
  HidVendorPatch,
  HidVendorWriteOutcome,
  KeyLinkerBleCandidate,
  KeyLinkerConfig,
  KeyLinkerPatch,
  KeyLinkerWriteOutcome,
  RgbColor,
  SafetyGuardStatus,
  VendorBrand,
  VendorScanSnapshot,
} from "./types";

export const CURVE_PRESETS: Readonly<Record<string, [number, number, number, number]>> = {
  linear: [85, 85, 170, 170],
  fast: [35, 35, 136, 204],
  slow: [35, 35, 219, 145],
  smooth: [142, 142, 220, 157],
  precise: [67, 67, 72, 106],
};

export const SLEEP_NEVER_MINUTES = 357913;

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

export function emptySafetyStatus(): SafetyGuardStatus {
  return {
    writesBlocked: false,
    receiverUpdateMode: false,
    dfuMode: false,
    jieliUbootMode: false,
    detectedDevices: [],
    reasons: [],
  };
}

export function emptyVendorScan(): VendorScanSnapshot {
  return {
    safety: emptySafetyStatus(),
    gamesir: [],
    eightbitdo: [],
    zkm: [],
    flydigi: [],
  };
}

export function rgbTupleToHex(rgb: readonly [number, number, number]): string {
  return (
    "#" +
    rgb
      .map((c) => Math.max(0, Math.min(255, Math.round(c))).toString(16).padStart(2, "0"))
      .join("")
  );
}

export function hexToRgbTuple(hex: string): [number, number, number] | null {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return null;
  return [
    Number.parseInt(m[1] ?? "ff", 16),
    Number.parseInt(m[2] ?? "ff", 16),
    Number.parseInt(m[3] ?? "ff", 16),
  ];
}

export function rgbObjToHex(c: RgbColor): string {
  return rgbTupleToHex([c.r, c.g, c.b]);
}

export function hexToRgbObj(hex: string): RgbColor | null {
  const t = hexToRgbTuple(hex);
  return t ? { r: t[0], g: t[1], b: t[2] } : null;
}

export function u32RgbToHex(val: number): string {
  const r = (val >> 16) & 0xff;
  const g = (val >> 8) & 0xff;
  const b = val & 0xff;
  return rgbTupleToHex([r, g, b]);
}

export function hexToU32Rgb(hex: string): number | null {
  const t = hexToRgbTuple(hex);
  if (!t) return null;
  return ((t[0] & 0xff) << 16) | ((t[1] & 0xff) << 8) | (t[2] & 0xff);
}

export function matchCurvePreset(curve: readonly [number, number, number, number]): string {
  for (const [name, pts] of Object.entries(CURVE_PRESETS)) {
    if (
      curve[0] === pts[0] &&
      curve[1] === pts[1] &&
      curve[2] === pts[2] &&
      curve[3] === pts[3]
    ) {
      return name;
    }
  }
  return "custom";
}

/** Piecewise-linear curve evaluation matching KeyLinker's SimplifyRockCircleView (0..255). */
export function evaluatePiecewiseCurve(
  input: number,
  curve: readonly [number, number, number, number],
): number {
  const x = Math.max(0, Math.min(255, input));
  const pts: Array<[number, number]> = [
    [0, 0],
    [curve[0], curve[1]],
    [curve[2], curve[3]],
    [255, 255],
  ];
  for (let i = 0; i < pts.length - 1; i++) {
    const [ax, ay] = pts[i]!;
    const [bx, by] = pts[i + 1]!;
    if (x <= bx) {
      if (bx === ax) return ay;
      return ay + ((by - ay) * (x - ax)) / (bx - ax);
    }
  }
  return 255;
}

/** Determine whether a VID:PID is a candidate for KeyLinker BLE companion config. */
/** The one BLE candidate that is clearly a KeyLinker pad, or null when none or ambiguous. */
export function pickKeyLinkerCandidate(found: readonly KeyLinkerBleCandidate[]): KeyLinkerBleCandidate | null {
  const strong = found.filter((dev) => dev.hasKeylinkerService || dev.isZhixuOui || dev.hasBlueMfrData);
  return strong.length === 1 ? strong[0] ?? null : null;
}

export function supportsKeyLinkerHint(vendorId: number, productId: number): boolean {
  return (
    (vendorId === 0x045e && productId === 0x028e) ||
    (vendorId === 0x057e && productId === 0x2009) ||
    vendorId === 0x2345 ||
    vendorId === 0x2f24
  );
}

/** Map a USB VID to its native HID vendor driver brand when present. */
export function inferHidBrandFromVid(vendorId: number): VendorBrand | null {
  switch (vendorId) {
    case 0x3537:
      return "gameSir";
    case 0x2dc8:
      return "eightBitDo";
    case 0x413d:
      return "bigBigWonZkm";
    case 0x04b4:
    case 0x37d7:
      return "flydigi";
    default:
      return null;
  }
}

export function shouldBlockWrites(safety: SafetyGuardStatus): boolean {
  return safety.writesBlocked || safety.receiverUpdateMode || safety.dfuMode || safety.jieliUbootMode;
}

export function errorMessage(err: unknown): string {
  if (err instanceof Error) return err.message;
  return typeof err === "string" ? err : String(err);
}

export async function getSafetyStatus(): Promise<SafetyGuardStatus> {
  if (!isTauriRuntime()) return emptySafetyStatus();
  return invoke<SafetyGuardStatus>("get_gamepad_vendor_safety_status");
}

export async function scanVendorGamepads(): Promise<VendorScanSnapshot> {
  if (!isTauriRuntime()) return emptyVendorScan();
  return invoke<VendorScanSnapshot>("scan_vendor_gamepads");
}

export async function scanKeyLinkerBle(timeoutMs = 4500): Promise<KeyLinkerBleCandidate[]> {
  if (!isTauriRuntime()) return [];
  return invoke<KeyLinkerBleCandidate[]>("scan_keylinker_ble", { timeoutMs });
}

export async function readKeyLinkerConfig(address: string): Promise<KeyLinkerConfig> {
  return invoke<KeyLinkerConfig>("read_keylinker_config", { address });
}

export async function applyKeyLinkerPatch(
  address: string,
  patch: KeyLinkerPatch,
): Promise<KeyLinkerWriteOutcome> {
  return invoke<KeyLinkerWriteOutcome>("apply_keylinker_patch", { address, patch });
}

export async function readHidVendorConfig(
  brand: VendorBrand,
  path: string,
): Promise<HidVendorConfig> {
  return invoke<HidVendorConfig>("read_hid_vendor_config", { brand, path });
}

export async function applyHidVendorPatch(
  path: string,
  payload: HidVendorPatch,
): Promise<HidVendorWriteOutcome> {
  return invoke<HidVendorWriteOutcome>("apply_hid_vendor_patch", { path, payload });
}

export async function testVendorRumble(
  brand: VendorBrand,
  path: string,
  left: number,
  right: number,
  durationMs = 280,
): Promise<void> {
  if (!isTauriRuntime()) return;
  return invoke<void>("test_vendor_rumble", { brand, path, left, right, durationMs });
}
