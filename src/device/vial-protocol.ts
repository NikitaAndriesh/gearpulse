/*
 * Clean-room TypeScript implementation of the Vial raw HID wire protocol,
 * dynamic entry codecs, Vial macro serialization, and XZ-compressed vial.json
 * layout decoding.
 *
 * Protocol specification references:
 * - vial-kb/vial-gui (https://github.com/vial-kb/vial-gui, GPL-2.0-or-later)
 * - vial-kb/vial-qmk (https://github.com/vial-kb/vial-qmk, GPL-2.0-or-later)
 * - XZ decompression via xz-decompress (MIT)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import {
  describeViaKeycode,
  parseViaDefinition,
  VIA_UNHANDLED,
  type ViaCustomKeycode,
  type ViaDefinition,
  type ViaKeycodeLabel,
  type ViaMacroAction,
} from "@openmouse/keyboard-protocol/via";
import { normalizeRawViaDefinition } from "./via-definition-file.ts";

export const VIAL_PREFIX = 0xfe;
export const VIAL_REPORT_LENGTH = 32;

export const VIAL_CMD = {
  getKeyboardId: 0x00,
  getSize: 0x01,
  getDefinition: 0x02,
  getEncoder: 0x03,
  setEncoder: 0x04,
  getUnlockStatus: 0x05,
  unlockStart: 0x06,
  unlockPoll: 0x07,
  lock: 0x08,
  qmkSettingsQuery: 0x09,
  qmkSettingsGet: 0x0a,
  qmkSettingsSet: 0x0b,
  qmkSettingsReset: 0x0c,
  dynamicEntryOp: 0x0d,
} as const;

export const VIAL_DYNAMIC = {
  getNumberOfEntries: 0x00,
  tapDanceGet: 0x01,
  tapDanceSet: 0x02,
  comboGet: 0x03,
  comboSet: 0x04,
  keyOverrideGet: 0x05,
  keyOverrideSet: 0x06,
  altRepeatKeyGet: 0x07,
  altRepeatKeySet: 0x08,
} as const;

export const VIAL_PROTOCOL_ADVANCED_MACROS = 2;
export const VIAL_PROTOCOL_MATRIX_TESTER = 3;
export const VIAL_PROTOCOL_DYNAMIC = 4;
export const VIAL_PROTOCOL_EXT_MACROS = 5;
export const VIAL_PROTOCOL_KEY_OVERRIDE = 5;
export const VIAL_MAX_KNOWN_PROTOCOL = 16;

export const VIAL_TAP_DANCE_BASE = 0x5700;
export const VIAL_TAP_DANCE_MAX = 0x57ff;
export const VIAL_USER_KEYCODE_BASE = 0x7e00;
export const VIAL_USER_KEYCODE_MAX = 0x7e3f;
export const VIAL_RESET_KEYCODES = new Set([0x5c00, 0x7c00]);

export const VIAL_KEY_OVERRIDE_FLAG = {
  activationTriggerDown: 1 << 0,
  activationRequiredModDown: 1 << 1,
  activationNegativeModUp: 1 << 2,
  oneMod: 1 << 3,
  noReregisterTrigger: 1 << 4,
  noUnregisterOnOtherKeyDown: 1 << 5,
  enabled: 1 << 7,
} as const;

export const VIAL_ALT_REPEAT_FLAG = {
  defaultToThisAltKey: 1 << 0,
  bidirectional: 1 << 1,
  ignoreModHandedness: 1 << 2,
  enabled: 1 << 3,
} as const;

const VIAL_MACRO_QMK_PREFIX = 0x01;
const VIAL_MACRO_TAP = 0x01;
const VIAL_MACRO_DOWN = 0x02;
const VIAL_MACRO_UP = 0x03;
const VIAL_MACRO_DELAY = 0x04;
const VIAL_MACRO_EXT_TAP = 0x05;
const VIAL_MACRO_EXT_DOWN = 0x06;
const VIAL_MACRO_EXT_UP = 0x07;
const VIAL_MACRO_MAX_DELAY_MS = 254 * 255 + 254;
const MAX_VIAL_DEFINITION_BYTES = 2_000_000;

export interface VialKeyboardIdentity {
  vialProtocol: number;
  uid: string;
  vialRgbSupported: boolean;
}

export interface VialMatrixCoord {
  row: number;
  col: number;
}

export interface VialUnlockStatus {
  unlocked: boolean;
  inProgress: boolean;
  unlockKeys: VialMatrixCoord[];
}

export interface VialUnlockPollResult {
  unlocked: boolean;
  inProgress: boolean;
  counter: number;
}

export interface VialDynamicCounts {
  tapDanceCount: number;
  comboCount: number;
  keyOverrideCount: number;
  altRepeatKeyCount: number;
  features: {
    capsWord: boolean;
    layerLock: boolean;
    persistentDefaultLayer: boolean;
    repeatKey: boolean;
  };
}

export interface VialTapDanceEntry {
  onTap: number;
  onHold: number;
  onDoubleTap: number;
  onTapHold: number;
  tappingTermMs: number;
}

export interface VialComboEntry {
  keys: [number, number, number, number];
  output: number;
}

export interface VialKeyOverrideEntry {
  trigger: number;
  replacement: number;
  layers: number;
  triggerMods: number;
  negativeModMask: number;
  suppressedMods: number;
  options: number;
}

export interface VialAltRepeatKeyEntry {
  keycode: number;
  altKeycode: number;
  allowedMods: number;
  options: number;
}

export interface VialRawDefinition {
  name?: string;
  lighting?: string;
  matrix: { rows: number; cols: number };
  layouts: { labels?: unknown[]; keymap: unknown[] };
  customKeycodes?: ViaCustomKeycode[];
  vial?: { vibl?: boolean; midi?: unknown };
  [key: string]: unknown;
}

export interface VialWorkspace {
  vialProtocol: number;
  uid: string;
  vialRgbSupported: boolean;
  unlocked: boolean;
  unlockInProgress: boolean;
  unlockKeys: readonly VialMatrixCoord[];
  unlockCounter: number | null;
  counts: VialDynamicCounts;
  tapDances: readonly VialTapDanceEntry[];
  combos: readonly VialComboEntry[];
  keyOverrides: readonly VialKeyOverrideEntry[];
  altRepeatKeys: readonly VialAltRepeatKeyEntry[];
}

function packet(bytes: readonly number[]): Uint8Array<ArrayBuffer> {
  const frame = new Uint8Array(new ArrayBuffer(VIAL_REPORT_LENGTH));
  frame.set(bytes.slice(0, VIAL_REPORT_LENGTH));
  return frame;
}

function uint16LE(value: number): [number, number] {
  const v = value & 0xffff;
  return [v & 0xff, (v >> 8) & 0xff];
}

function uint32LE(value: number): [number, number, number, number] {
  const v = value >>> 0;
  return [v & 0xff, (v >> 8) & 0xff, (v >> 16) & 0xff, (v >> 24) & 0xff];
}

function readUint16LE(bytes: Uint8Array, offset: number): number {
  return (bytes[offset]! | (bytes[offset + 1]! << 8)) >>> 0;
}

function readUint16BE(bytes: Uint8Array, offset: number): number {
  return ((bytes[offset]! << 8) | bytes[offset + 1]!) >>> 0;
}

function readUint32LE(bytes: Uint8Array, offset: number): number {
  return (
    (bytes[offset]! |
      (bytes[offset + 1]! << 8) |
      (bytes[offset + 2]! << 16) |
      (bytes[offset + 3]! << 24)) >>>
    0
  );
}

export function encodeVialGetKeyboardId(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.getKeyboardId]);
}

/**
 * Decodes the reply to `CMD_VIAL_GET_KEYBOARD_ID`.
 * Returns `null` when the keyboard replies with VIA's `0xFF` unhandled marker or an invalid protocol echo.
 */
export function decodeVialKeyboardId(reply: Uint8Array): VialKeyboardIdentity | null {
  if (reply.length < 13) return null;
  if (reply[0] === VIA_UNHANDLED) return null;
  const vialProtocol = readUint32LE(reply, 0);
  if (vialProtocol > VIAL_MAX_KNOWN_PROTOCOL) return null;
  const uid = Array.from(reply.slice(4, 12), (byte) => byte.toString(16).padStart(2, "0")).join("").toUpperCase();
  const vialRgbSupported = (reply[12]! & 0x01) !== 0;
  return { vialProtocol, uid, vialRgbSupported };
}

export function encodeVialGetSize(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.getSize]);
}

export function decodeVialSize(reply: Uint8Array): number {
  if (reply.length < 4) throw new Error("Vial size reply is truncated.");
  const size = readUint32LE(reply, 0);
  if (size === 0 || size > MAX_VIAL_DEFINITION_BYTES) {
    throw new RangeError(`Invalid Vial definition size: ${size} bytes.`);
  }
  return size;
}

export function encodeVialGetDefinition(block: number): Uint8Array<ArrayBuffer> {
  if (!Number.isInteger(block) || block < 0) throw new RangeError("Block index must be non-negative.");
  return packet([VIAL_PREFIX, VIAL_CMD.getDefinition, ...uint32LE(block)]);
}

export function encodeVialGetEncoder(layer: number, index: number): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.getEncoder, layer & 0xff, index & 0xff]);
}

export function decodeVialEncoder(reply: Uint8Array): [number, number] {
  if (reply.length < 4) throw new Error("Vial encoder reply is truncated.");
  return [readUint16BE(reply, 0), readUint16BE(reply, 2)];
}

export function encodeVialSetEncoder(
  layer: number,
  index: number,
  clockwise: boolean,
  keycode: number,
): Uint8Array<ArrayBuffer> {
  return packet([
    VIAL_PREFIX,
    VIAL_CMD.setEncoder,
    layer & 0xff,
    index & 0xff,
    clockwise ? 1 : 0,
    (keycode >> 8) & 0xff,
    keycode & 0xff,
  ]);
}

export function encodeVialGetUnlockStatus(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.getUnlockStatus]);
}

export function decodeVialUnlockStatus(reply: Uint8Array): VialUnlockStatus {
  if (reply.length < 32) throw new Error("Vial unlock status reply is truncated.");
  const unlockKeys: VialMatrixCoord[] = [];
  for (let index = 0; index < 15; index += 1) {
    const row = reply[2 + index * 2]!;
    const col = reply[3 + index * 2]!;
    if (row !== 0xff && col !== 0xff) {
      unlockKeys.push({ row, col });
    }
  }
  return {
    unlocked: reply[0] === 1,
    inProgress: reply[1] === 1,
    unlockKeys,
  };
}

export function encodeVialUnlockStart(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.unlockStart]);
}

export function encodeVialUnlockPoll(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.unlockPoll]);
}

export function decodeVialUnlockPoll(reply: Uint8Array): VialUnlockPollResult {
  if (reply.length < 3) throw new Error("Vial unlock poll reply is truncated.");
  return {
    unlocked: reply[0] === 1,
    inProgress: reply[1] === 1,
    counter: reply[2]!,
  };
}

export function encodeVialLock(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.lock]);
}

export function encodeVialGetDynamicCounts(): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.dynamicEntryOp, VIAL_DYNAMIC.getNumberOfEntries]);
}

export function decodeVialDynamicCounts(reply: Uint8Array, vialProtocol: number): VialDynamicCounts {
  if (reply.length < 4) throw new Error("Vial dynamic counts reply is truncated.");
  const flags = reply[reply.length - 1]!;
  const altRepeatKeyCount = reply[3]!;
  return {
    tapDanceCount: reply[0]!,
    comboCount: reply[1]!,
    keyOverrideCount: reply[2]!,
    altRepeatKeyCount,
    features: {
      capsWord: (flags & (1 << 0)) !== 0,
      layerLock: (flags & (1 << 1)) !== 0,
      persistentDefaultLayer: vialProtocol >= VIAL_PROTOCOL_KEY_OVERRIDE,
      repeatKey: altRepeatKeyCount > 0,
    },
  };
}

function assertDynamicSuccess(reply: Uint8Array, label: string): void {
  if (reply.length < 1 || reply[0] !== 0) {
    throw new Error(`Vial ${label} command failed (status ${reply[0] ?? "empty"}).`);
  }
}

export function encodeVialGetTapDance(index: number): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.dynamicEntryOp, VIAL_DYNAMIC.tapDanceGet, index & 0xff]);
}

export function decodeVialTapDance(reply: Uint8Array): VialTapDanceEntry {
  assertDynamicSuccess(reply, "tap dance get");
  if (reply.length < 11) throw new Error("Vial tap dance reply is truncated.");
  return {
    onTap: readUint16LE(reply, 1),
    onHold: readUint16LE(reply, 3),
    onDoubleTap: readUint16LE(reply, 5),
    onTapHold: readUint16LE(reply, 7),
    tappingTermMs: readUint16LE(reply, 9),
  };
}

export function encodeVialSetTapDance(index: number, entry: VialTapDanceEntry): Uint8Array<ArrayBuffer> {
  return packet([
    VIAL_PREFIX,
    VIAL_CMD.dynamicEntryOp,
    VIAL_DYNAMIC.tapDanceSet,
    index & 0xff,
    ...uint16LE(entry.onTap),
    ...uint16LE(entry.onHold),
    ...uint16LE(entry.onDoubleTap),
    ...uint16LE(entry.onTapHold),
    ...uint16LE(entry.tappingTermMs),
  ]);
}

export function encodeVialGetCombo(index: number): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.dynamicEntryOp, VIAL_DYNAMIC.comboGet, index & 0xff]);
}

export function decodeVialCombo(reply: Uint8Array): VialComboEntry {
  assertDynamicSuccess(reply, "combo get");
  if (reply.length < 11) throw new Error("Vial combo reply is truncated.");
  return {
    keys: [
      readUint16LE(reply, 1),
      readUint16LE(reply, 3),
      readUint16LE(reply, 5),
      readUint16LE(reply, 7),
    ],
    output: readUint16LE(reply, 9),
  };
}

export function encodeVialSetCombo(index: number, entry: VialComboEntry): Uint8Array<ArrayBuffer> {
  return packet([
    VIAL_PREFIX,
    VIAL_CMD.dynamicEntryOp,
    VIAL_DYNAMIC.comboSet,
    index & 0xff,
    ...uint16LE(entry.keys[0]),
    ...uint16LE(entry.keys[1]),
    ...uint16LE(entry.keys[2]),
    ...uint16LE(entry.keys[3]),
    ...uint16LE(entry.output),
  ]);
}

export function encodeVialGetKeyOverride(index: number): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.dynamicEntryOp, VIAL_DYNAMIC.keyOverrideGet, index & 0xff]);
}

export function decodeVialKeyOverride(reply: Uint8Array): VialKeyOverrideEntry {
  assertDynamicSuccess(reply, "key override get");
  if (reply.length < 11) throw new Error("Vial key override reply is truncated.");
  return {
    trigger: readUint16LE(reply, 1),
    replacement: readUint16LE(reply, 3),
    layers: readUint16LE(reply, 5),
    triggerMods: reply[7]!,
    negativeModMask: reply[8]!,
    suppressedMods: reply[9]!,
    options: reply[10]!,
  };
}

export function encodeVialSetKeyOverride(index: number, entry: VialKeyOverrideEntry): Uint8Array<ArrayBuffer> {
  return packet([
    VIAL_PREFIX,
    VIAL_CMD.dynamicEntryOp,
    VIAL_DYNAMIC.keyOverrideSet,
    index & 0xff,
    ...uint16LE(entry.trigger),
    ...uint16LE(entry.replacement),
    ...uint16LE(entry.layers),
    entry.triggerMods & 0xff,
    entry.negativeModMask & 0xff,
    entry.suppressedMods & 0xff,
    entry.options & 0xff,
  ]);
}

export function encodeVialGetAltRepeatKey(index: number): Uint8Array<ArrayBuffer> {
  return packet([VIAL_PREFIX, VIAL_CMD.dynamicEntryOp, VIAL_DYNAMIC.altRepeatKeyGet, index & 0xff]);
}

export function decodeVialAltRepeatKey(reply: Uint8Array): VialAltRepeatKeyEntry {
  assertDynamicSuccess(reply, "alt repeat key get");
  if (reply.length < 7) throw new Error("Vial alt repeat key reply is truncated.");
  return {
    keycode: readUint16LE(reply, 1),
    altKeycode: readUint16LE(reply, 3),
    allowedMods: reply[5]!,
    options: reply[6]!,
  };
}

export function encodeVialSetAltRepeatKey(index: number, entry: VialAltRepeatKeyEntry): Uint8Array<ArrayBuffer> {
  return packet([
    VIAL_PREFIX,
    VIAL_CMD.dynamicEntryOp,
    VIAL_DYNAMIC.altRepeatKeySet,
    index & 0xff,
    ...uint16LE(entry.keycode),
    ...uint16LE(entry.altKeycode),
    entry.allowedMods & 0xff,
    entry.options & 0xff,
  ]);
}

/**
 * Decompresses an XZ byte buffer using `xz-decompress` (MIT).
 * Resolves both ESM named exports (browser/Vite) and CJS default exports (Node.js native ESM).
 */
export async function decompressXz(compressed: Uint8Array): Promise<Uint8Array> {
  const mod = await import("xz-decompress");
  const XzStream =
    mod.XzReadableStream ?? (mod as unknown as { default?: { XzReadableStream?: typeof mod.XzReadableStream } }).default?.XzReadableStream;
  if (!XzStream) {
    throw new Error("xz-decompress XzReadableStream is unavailable.");
  }
  const source = new ReadableStream<Uint8Array>({
    start(controller) {
      controller.enqueue(compressed);
      controller.close();
    },
  });
  const decompressed = new Response(new XzStream(source));
  return new Uint8Array(await decompressed.arrayBuffer());
}

/**
 * Vial encodes rotary encoders in KLE with center-left label `e` (index 4 in standard alignment)
 * and top-left label `idx,dir` (index 0). GearPulse's VIA KLE normalizer expects `e<idx>` in
 * center-left and no matrix coordinates in top-left, so adapt those cells before normalizing.
 */
export function normalizeVialKleKeymap(keymap: readonly unknown[]): { keymap: unknown[]; encoderCount: number } {
  const ALIGNMENT_0_CENTER_LEFT = 4;
  const ALIGNMENT_TOP_LEFT = 0;
  let alignment = 0;
  let maxEncoder = -1;
  const seenEncoders = new Set<string>();

  const out = keymap.map((row) => {
    if (!Array.isArray(row)) return row;
    return row.map((entry) => {
      if (typeof entry === "object" && entry !== null && !Array.isArray(entry)) {
        const props = entry as Record<string, unknown>;
        if (typeof props.a === "number") alignment = props.a;
        return entry;
      }
      if (typeof entry !== "string") return entry;
      const lines = entry.split("\n");
      // Map KLE lines using the same alignment rules as via-definition-file.ts
      const positions = alignmentFor(alignment);
      let topLeft = "";
      let centerLeft = "";
      let group = "";
      let topLeftLine = -1;
      let centerLeftLine = -1;
      lines.forEach((line, idx) => {
        const pos = positions[idx];
        if (pos === ALIGNMENT_TOP_LEFT) {
          topLeft = line.trim();
          topLeftLine = idx;
        } else if (pos === ALIGNMENT_0_CENTER_LEFT) {
          centerLeft = line.trim();
          centerLeftLine = idx;
        } else if (pos === 8) {
          group = line.trim();
        }
      });

      if (centerLeft === "e" && /^\d+\s*,\s*\d+$/.test(topLeft)) {
        const [encIdxStr, dirStr] = topLeft.split(",");
        const encIdx = Number.parseInt(encIdxStr!.trim(), 10);
        const dir = Number.parseInt(dirStr!.trim(), 10);
        maxEncoder = Math.max(maxEncoder, encIdx);
        // Vial puts two KLE keys per encoder (0=CCW, 1=CW). Keep the first key as the encoder widget
        // and turn the duplicate direction key into a decal so VIA renders one encoder knob per index.
        const updated = [...lines];
        const keyId = `${encIdx}:${group}`;
        if (seenEncoders.has(keyId) || dir === 1) {
          if (topLeftLine >= 0) updated[topLeftLine] = "";
          if (centerLeftLine >= 0) updated[centerLeftLine] = "";
          return [{ d: true }, updated.join("\n")];
        }
        seenEncoders.add(keyId);
        if (topLeftLine >= 0) updated[topLeftLine] = "";
        if (centerLeftLine >= 0) updated[centerLeftLine] = `e${encIdx}`;
        return updated.join("\n");
      }
      return entry;
    });
  });

  // Flatten any [decalProp, label] tuples inserted above inside rows.
  const flattened = out.map((row) => {
    if (!Array.isArray(row)) return row;
    const flat: unknown[] = [];
    for (const item of row) {
      if (Array.isArray(item) && item.length === 2 && typeof item[1] === "string") {
        flat.push(item[0], item[1]);
      } else {
        flat.push(item);
      }
    }
    return flat;
  });

  return { keymap: flattened, encoderCount: maxEncoder + 1 };
}

function alignmentFor(alignment: number): readonly number[] {
  const table: readonly (readonly number[])[] = [
    [0, 6, 2, 8, 9, 11, 3, 5, 1, 4, 7, 10],
    [1, 7, -1, -1, 9, 11, 4, -1, -1, -1, -1, 10],
    [3, -1, 5, -1, 9, 11, -1, -1, 4, -1, -1, 10],
    [4, -1, -1, -1, 9, 11, -1, -1, -1, -1, -1, 10],
    [0, 6, 2, 8, 10, -1, 3, 5, 1, 4, 7, -1],
    [1, 7, -1, -1, 10, -1, 4, -1, -1, -1, -1, -1],
    [3, -1, 5, -1, 10, -1, -1, -1, 4, -1, -1, -1],
    [4, -1, -1, -1, 10, -1, -1, -1, -1, -1, -1, -1],
  ];
  return table[Math.min(Math.max(Math.trunc(alignment), 0), table.length - 1)]!;
}

/** Converts a parsed `vial.json` object into a normalized `ViaDefinition`. */
export function parseVialJsonDefinition(
  raw: unknown,
  device: { vendorId: number; productId: number; productName?: string },
): { definition: ViaDefinition; raw: VialRawDefinition; encoderCount: number } {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) {
    throw new Error("vial.json must be a JSON object.");
  }
  const src = raw as Record<string, unknown>;
  const layouts = src.layouts as Record<string, unknown> | undefined;
  let encoderCount = 0;
  let prepared: Record<string, unknown> = { ...src };
  if (!prepared.name && device.productName) {
    prepared.name = device.productName;
  } else if (!prepared.name) {
    prepared.name = "Vial keyboard";
  }
  if (prepared.vendorProductId === undefined && prepared.vendorId === undefined && prepared.productId === undefined) {
    prepared.vendorProductId = device.vendorId * 65536 + device.productId;
  }
  if (layouts && Array.isArray(layouts.keymap)) {
    const normalizedKle = normalizeVialKleKeymap(layouts.keymap);
    encoderCount = normalizedKle.encoderCount;
    prepared = {
      ...prepared,
      layouts: {
        ...layouts,
        keymap: normalizedKle.keymap,
      },
    };
  }
  const definition = parseViaDefinition(normalizeRawViaDefinition(prepared));
  return {
    definition,
    raw: src as VialRawDefinition,
    encoderCount,
  };
}

/** Decompresses XZ-packed `vial.json` bytes from firmware and converts them to a `ViaDefinition`. */
export async function decodeVialDefinition(
  compressed: Uint8Array,
  device: { vendorId: number; productId: number; productName?: string },
): Promise<{ definition: ViaDefinition; raw: VialRawDefinition; encoderCount: number }> {
  const bytes = await decompressXz(compressed);
  const text = new TextDecoder("utf-8").decode(bytes);
  let parsed: unknown;
  try {
    parsed = JSON.parse(text);
  } catch {
    throw new Error("Decompressed vial.json is not valid JSON.");
  }
  return parseVialJsonDefinition(parsed, device);
}

/**
 * Decodes a single Vial macro byte slice (NUL terminator excluded) into `ViaMacroAction`s.
 * Supports Vial protocol 1 (legacy unprefixed), protocol 2..4 (0x01 prefix + delays),
 * and protocol 5+ (2-byte extended keycodes with 0x05/0x06/0x07).
 */
export function decodeVialMacro(bytes: readonly number[], vialProtocol: number): ViaMacroAction[] {
  const actions: ViaMacroAction[] = [];
  const textDecoder = new TextDecoder("utf-8", { fatal: false });
  let textBytes: number[] = [];

  const flushText = (): void => {
    if (textBytes.length > 0) {
      actions.push({ type: "text", text: textDecoder.decode(new Uint8Array(textBytes)) });
      textBytes = [];
    }
  };

  let index = 0;
  if (vialProtocol < VIAL_PROTOCOL_ADVANCED_MACROS) {
    while (index < bytes.length) {
      const b = bytes[index]!;
      if (b === VIAL_MACRO_TAP || b === VIAL_MACRO_DOWN || b === VIAL_MACRO_UP) {
        if (index + 1 >= bytes.length) break;
        flushText();
        const type = b === VIAL_MACRO_TAP ? "tap" : b === VIAL_MACRO_DOWN ? "down" : "up";
        actions.push({ type, keycode: bytes[index + 1]! });
        index += 2;
      } else {
        textBytes.push(b);
        index += 1;
      }
    }
    flushText();
    return actions;
  }

  while (index < bytes.length) {
    const b = bytes[index]!;
    if (b === VIAL_MACRO_QMK_PREFIX) {
      if (index + 1 >= bytes.length) break;
      const op = bytes[index + 1]!;
      if (op === VIAL_MACRO_TAP || op === VIAL_MACRO_DOWN || op === VIAL_MACRO_UP) {
        if (index + 2 >= bytes.length) break;
        flushText();
        const type = op === VIAL_MACRO_TAP ? "tap" : op === VIAL_MACRO_DOWN ? "down" : "up";
        actions.push({ type, keycode: bytes[index + 2]! });
        index += 3;
      } else if (op === VIAL_MACRO_EXT_TAP || op === VIAL_MACRO_EXT_DOWN || op === VIAL_MACRO_EXT_UP) {
        if (index + 3 >= bytes.length) break;
        flushText();
        let kc = (bytes[index + 2]! | (bytes[index + 3]! << 8)) >>> 0;
        if (kc > 0xff00) kc = (kc & 0xff) << 8;
        const type = op === VIAL_MACRO_EXT_TAP ? "tap" : op === VIAL_MACRO_EXT_DOWN ? "down" : "up";
        actions.push({ type, keycode: kc });
        index += 4;
      } else if (op === VIAL_MACRO_DELAY) {
        if (index + 3 >= bytes.length) break;
        flushText();
        const ms = Math.max(0, bytes[index + 2]! - 1 + (bytes[index + 3]! - 1) * 255);
        actions.push({ type: "delay", ms });
        index += 4;
      } else {
        flushText();
        actions.push({ type: "raw", bytes: [b, op] });
        index += 2;
      }
    } else {
      textBytes.push(b);
      index += 1;
    }
  }
  flushText();
  return actions;
}

/** Encodes `ViaMacroAction`s into Vial's binary macro buffer format. */
export function encodeVialMacro(actions: readonly ViaMacroAction[], vialProtocol: number): number[] {
  const out: number[] = [];
  const textEncoder = new TextEncoder();

  for (const action of actions) {
    if (action.type === "raw") {
      if (action.bytes.includes(0)) throw new RangeError("Vial macro bytes cannot contain 0x00.");
      out.push(...action.bytes);
      continue;
    }
    if (action.type === "text") {
      const encoded = textEncoder.encode(action.text);
      for (const byte of encoded) {
        if (byte === 0 || byte === VIAL_MACRO_QMK_PREFIX) {
          throw new RangeError("Vial macro text cannot contain control bytes 0x00 or 0x01.");
        }
        out.push(byte);
      }
      continue;
    }
    if (action.type === "delay") {
      if (vialProtocol < VIAL_PROTOCOL_ADVANCED_MACROS) {
        throw new RangeError("Vial delays require Vial protocol 2 or newer.");
      }
      if (!Number.isInteger(action.ms) || action.ms < 0 || action.ms > VIAL_MACRO_MAX_DELAY_MS) {
        throw new RangeError(`Vial macro delay must be 0..${VIAL_MACRO_MAX_DELAY_MS} ms.`);
      }
      out.push(VIAL_MACRO_QMK_PREFIX, VIAL_MACRO_DELAY, (action.ms % 255) + 1, Math.floor(action.ms / 255) + 1);
      continue;
    }

    const kc = action.keycode;
    if (!Number.isInteger(kc) || kc < 0 || kc > 0xffff) {
      throw new RangeError(`Invalid keycode: ${kc}`);
    }
    if (kc <= 0xff) {
      if (kc === 0) throw new RangeError("KC_NO (0x0000) cannot be encoded in a Vial macro.");
      const op = action.type === "tap" ? VIAL_MACRO_TAP : action.type === "down" ? VIAL_MACRO_DOWN : VIAL_MACRO_UP;
      if (vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS) out.push(VIAL_MACRO_QMK_PREFIX);
      out.push(op, kc);
    } else {
      if (vialProtocol < VIAL_PROTOCOL_EXT_MACROS) {
        throw new RangeError("16-bit keycodes in Vial macros require Vial protocol 5 or newer.");
      }
      const op =
        action.type === "tap" ? VIAL_MACRO_EXT_TAP : action.type === "down" ? VIAL_MACRO_EXT_DOWN : VIAL_MACRO_EXT_UP;
      // Avoid a 0x00 low byte in the NUL-terminated buffer using QMK's 0xFF00 | hi encoding.
      const wireKc = kc % 256 === 0 ? 0xff00 | (kc >> 8) : kc;
      out.push(VIAL_MACRO_QMK_PREFIX, op, wireKc & 0xff, (wireKc >> 8) & 0xff);
    }
  }
  return out;
}

/** Formats a 16-bit keycode with Vial Tap Dance (`TD(n)`) and `USERxx` support on top of VIA keycodes. */
export function describeVialKeycode(
  code: number,
  viaProtocol: number,
  vialProtocol: number,
  custom?: readonly ViaCustomKeycode[],
): ViaKeycodeLabel {
  if (code >= VIAL_TAP_DANCE_BASE && code <= VIAL_TAP_DANCE_MAX) {
    const slot = code - VIAL_TAP_DANCE_BASE;
    return { label: `TD(${slot})`, title: `Tap Dance ${slot}` };
  }
  if (VIAL_RESET_KEYCODES.has(code)) {
    return { label: "RESET", title: "Bootloader / Reset (QK_BOOT)" };
  }
  if (code >= VIAL_USER_KEYCODE_BASE && code <= VIAL_USER_KEYCODE_MAX) {
    const idx = code - VIAL_USER_KEYCODE_BASE;
    const entry = custom?.[idx];
    if (entry) {
      return { label: entry.shortName || entry.name, title: entry.title || entry.name };
    }
    return { label: `USER${idx.toString().padStart(2, "0")}`, title: `User Keycode ${idx}` };
  }
  void vialProtocol;
  return describeViaKeycode(code, viaProtocol, custom);
}
