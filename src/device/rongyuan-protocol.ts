/**
 * Rongyuan RY5088 (VID 0x3151 and rebrands) HID Feature Report protocol codec.
 *
 * Pure, zero-I/O packet encoders/decoders ported for interoperability from:
 * - dot-agi/ry5088-flasher (MIT License, Copyright (c) 2026 Pratyush Shukla)
 *   docs/firmware.md, docs/protocol.md, firmware/common/vendor_proto.{c,h},
 *   firmware/common/led_layout.h, flasher/src/proto.rs
 * - Lightning-13/monsgeek-rgb (MIT License)
 *   docs/protocol.md, monsgeek_rgb/{checksum,protocol}.py
 * - OpenRGB RoyuanKeyboardController (SPDX-License-Identifier: GPL-2.0-or-later)
 *   Controllers/RoyuanKeyboardController/RoyuanKeyboardController.{h,cpp}
 * - PashOK7/HallJoy (AGPL-3.0) & @openmouse/keyboard-protocol (AGPL-3.0-or-later)
 *   RY5088 gen2 0x8A keymap & 0x65/0xE5 magnetic travel framing
 *
 * Status: experimental - untested on physical hardware in GearPulse.
 */

import { RONGYUAN_FEATURE_REPORT_SIZE } from "./rongyuan-devices.ts";

export const RONGYUAN_COMMAND = {
  setReset: 0x01,
  setKbValue: 0x02,
  setReport: 0x03,
  setProfile: 0x04,
  setLedOnOff: 0x05,
  setDebounce: 0x06,
  setLedParam: 0x07,
  setSledParam: 0x08,
  setKbOption: 0x09,
  setKeyMatrix: 0x0a,
  setMacro: 0x0b,
  setUserPic: 0x0c,
  setDirectColor: 0x0e,
  setFn: 0x10,
  setSleepTime: 0x11,
  setMacroSimple: 0x16,
  setMagReport: 0x1b,
  setMagCal: 0x1c,
  setKeyMagMode: 0x1d,
  setMagMaxCal: 0x1e,
  setMultiMag: 0x65,
  getRev: 0x80,
  getKbValue: 0x82,
  getReport: 0x83,
  getProfile: 0x84,
  getLedOnOff: 0x85,
  getDebounce: 0x86,
  getLedParam: 0x87,
  getSledParam: 0x88,
  getKbOption: 0x89,
  getKeyMatrix: 0x8a,
  getMacro: 0x8b,
  getUserPic: 0x8c,
  getInfor: 0x8f,
  getFn: 0x90,
  getSleepTime: 0x91,
  getMagCal: 0x9c,
  getKeyMagMode: 0x9d,
  getMultiMag: 0xe5,
  getFeatureList: 0xe6,
  queryBusy: 0xf7,
} as const;

export const RONGYUAN_PROFILE_COUNT = 4;
export const RONGYUAN_KEYMAP_SLOT_COUNT = 128;
export const RONGYUAN_KEYMAP_PAGE_COUNT = 8;
export const RONGYUAN_KEYMAP_ENTRIES_PER_PAGE = 16;
export const RONGYUAN_KEYMAP_CHUNK_SIZE = 56;
export const RONGYUAN_KEYMAP_WRITE_CHUNK_COUNT = 10; // ceil(512 / 56)

export const RONGYUAN_USERPIC_LED_SLOTS = 126;
export const RONGYUAN_USERPIC_BYTES = RONGYUAN_USERPIC_LED_SLOTS * 3; // 378
export const RONGYUAN_USERPIC_WRITE_CHUNKS = 7; // 6 * 56 + 42 = 378
export const RONGYUAN_USERPIC_READ_PAGES = 7; // 7 * 18 LEDs = 126
export const RONGYUAN_USERPIC_LEDS_PER_READ_PAGE = 18;

export const RONGYUAN_MACRO_SLOT_COUNT = 16;
export const RONGYUAN_MACRO_BUFFER_SIZE = 256;
export const RONGYUAN_MACRO_READ_PAGES = 4;
export const RONGYUAN_MACRO_CHUNK_SIZE = 56;
export const RONGYUAN_MACRO_MAX_EVENTS = 63; // 4 bytes/event + header/terminator

export const RONGYUAN_MAG_SLOT_COUNT = 128;
export const RONGYUAN_MAG_READ_PAGES = 4;
export const RONGYUAN_MAG_WRITE_PAGES = 5;
export const RONGYUAN_MAG_VALUES_PER_READ_PAGE = 32;
export const RONGYUAN_MAG_VALUES_PER_WRITE_PAGE = 28;
export const RONGYUAN_MAG_MIN_COUNT_V5 = 20;   // 0.100 mm @ 0.005 mm/count
export const RONGYUAN_MAG_MAX_COUNT_V5 = 660;  // 3.300 mm @ 0.005 mm/count

export const RONGYUAN_LED_SPEED_MAX = 4;
export const RONGYUAN_LED_BRIGHTNESS_MAX = 4;
export const RONGYUAN_LED_OPT_NORMAL = 0x07;
export const RONGYUAN_LED_OPT_DAZZLE = 0x08;

export const RONGYUAN_MAG_SUBOP = {
  pressTravel: 0x00,
  liftTravel: 0x01,
  rtPress: 0x02,
  rtLift: 0x03,
  keyMode: 0x07,
} as const;

export type RongyuanMagSubop = (typeof RONGYUAN_MAG_SUBOP)[keyof typeof RONGYUAN_MAG_SUBOP];

export const RONGYUAN_MAG_KEY_MODE = {
  normal: 0,
  dks: 2,
  modTap: 3,
  toggleHold: 4,
  toggleDots: 5,
  snapTap: 7,
} as const;

export const RONGYUAN_LED_EFFECTS: ReadonlyArray<{ readonly id: number; readonly label: string }> = [
  { id: 0x00, label: "Off" },
  { id: 0x01, label: "Static" },
  { id: 0x02, label: "Breathing" },
  { id: 0x03, label: "Neon" },
  { id: 0x04, label: "Wave" },
  { id: 0x05, label: "Ripple" },
  { id: 0x06, label: "Raindrop" },
  { id: 0x07, label: "Snake" },
  { id: 0x08, label: "Reactive" },
  { id: 0x09, label: "Converge" },
  { id: 0x0a, label: "Sine Wave" },
  { id: 0x0b, label: "Kaleidoscope" },
  { id: 0x0c, label: "Line Wave" },
  { id: 0x0d, label: "User Picture (Per-Key)" },
  { id: 0x0e, label: "Laser" },
  { id: 0x0f, label: "Circle Wave" },
  { id: 0x10, label: "Rainbow / Dazzle" },
  { id: 0x11, label: "Rain Down" },
  { id: 0x12, label: "Meteor" },
  { id: 0x13, label: "Reactive Off" },
  { id: 0x17, label: "Train" },
  { id: 0x18, label: "Fireworks" },
  { id: 0x19, label: "Per-Key / GIF" },
];

/** Polling rate code table: `0 => 8000 Hz` confirmed in ry5088-flasher/vendor_proto.c. */
export const RONGYUAN_POLLING_RATES: ReadonlyArray<{ readonly code: number; readonly hz: number }> = [
  { code: 0, hz: 8000 },
  { code: 1, hz: 4000 },
  { code: 2, hz: 2000 },
  { code: 3, hz: 1000 },
  { code: 4, hz: 500 },
  { code: 5, hz: 250 },
  { code: 6, hz: 125 },
];

export type RongyuanLightingZone = "main" | "side";

export interface RongyuanDeviceInfo {
  readonly devId: number;
  readonly versionMajor: number;
  readonly versionMinor: number;
  readonly versionString: string;
  readonly rawVersionBytes: readonly [number, number];
}

export interface RongyuanLedParams {
  readonly mode: number;
  /** UI speed: 0 (slowest) .. 4 (fastest). Wire stores `4 - speed`. */
  readonly speed: number;
  readonly brightness: number;
  readonly direction: number;
  readonly dazzle: boolean;
  readonly r: number;
  readonly g: number;
  readonly b: number;
}

export interface RongyuanRgbColor {
  readonly r: number;
  readonly g: number;
  readonly b: number;
}

export interface RongyuanLedPowerState {
  readonly mainOn: boolean;
  readonly sideOn: boolean;
}

export interface RongyuanKbOptions {
  readonly osMode: number;
  readonly winLock: boolean;
  readonly extra0: number;
  readonly extra1: number;
}

export interface RongyuanSleepTimers {
  readonly idleSec: number;
  readonly wirelessSleepSec: number;
  readonly deepWirelessSleepSec: number;
  readonly bluetoothSleepSec: number;
  readonly deepBluetoothSleepSec: number;
}

export interface RongyuanKeymapEntry {
  readonly kind: number;
  readonly modifier: number;
  readonly usage: number;
  readonly extra: number;
}

export interface RongyuanMacroEvent {
  readonly action: "down" | "up";
  readonly hidUsage: number;
  readonly delayMs: number;
}

function assertIntRange(value: number, min: number, max: number, label: string): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new RangeError(`Rongyuan ${label} must be an integer between ${min} and ${max} (got ${value}).`);
  }
}

function sumBytes(frame: Uint8Array, count: number): number {
  let sum = 0;
  for (let i = 0; i < count; i += 1) {
    sum += frame[i] ?? 0;
  }
  return sum & 0xff;
}

/** Bit7 header checksum: bytes 0..7 sum to 0xFF mod 256. Used by all commands except 0x07/0x08. */
export function rongyuanChecksumBit7(frame: Uint8Array): void {
  frame[7] = (0xff - sumBytes(frame, 7)) & 0xff;
}

/** Bit8 header checksum: bytes 0..8 sum to 0xFF mod 256. Used by LED SET commands 0x07 and 0x08. */
export function rongyuanChecksumBit8(frame: Uint8Array): void {
  frame[8] = (0xff - sumBytes(frame, 8)) & 0xff;
}

export function rongyuanVerifyChecksumBit7(frame: Uint8Array): boolean {
  return frame.length >= 8 && sumBytes(frame, 8) === 0xff;
}

export function rongyuanVerifyChecksumBit8(frame: Uint8Array): boolean {
  return frame.length >= 9 && sumBytes(frame, 9) === 0xff;
}

function createBit7Frame(opcode: number, args: readonly number[] = []): Uint8Array {
  const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
  frame[0] = opcode & 0xff;
  for (let i = 0; i < Math.min(6, args.length); i += 1) {
    frame[1 + i] = (args[i] ?? 0) & 0xff;
  }
  rongyuanChecksumBit7(frame);
  return frame;
}

function assertReply(frame: Uint8Array, opcode: number, label: string): void {
  if (frame.length < 8 || frame[0] !== opcode) {
    throw new Error(`Rongyuan keyboard returned an invalid ${label} reply (expected 0x${opcode.toString(16)}, got 0x${(frame[0] ?? 0).toString(16)}).`);
  }
}

// ---- Identity, Reset & Capabilities -----------------------------------------

export function buildGetInfo(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getInfor);
}

export function decodeGetInfo(frame: Uint8Array): RongyuanDeviceInfo {
  if (frame.length < 9 || frame[0] !== RONGYUAN_COMMAND.getInfor) {
    throw new Error("Rongyuan keyboard returned an invalid GET_INFOR reply.");
  }
  const devId = (frame[1] ?? 0) | ((frame[2] ?? 0) << 8);
  const versionMinor = frame[7] ?? 0;
  const versionMajor = frame[8] ?? 0;
  return {
    devId,
    versionMajor,
    versionMinor,
    versionString: `v${versionMajor}${String(versionMinor).padStart(2, "0")}`,
    rawVersionBytes: [versionMinor, versionMajor],
  };
}

export function buildGetRevision(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getRev);
}

export function decodeRevision(frame: Uint8Array): { major: number; minor: number; raw: number } {
  assertReply(frame, RONGYUAN_COMMAND.getRev, "revision");
  const major = frame[1] ?? 0;
  const minor = frame[2] ?? 0;
  return { major, minor, raw: (major << 8) | minor };
}

export function buildGetFeatureList(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getFeatureList);
}

export function decodeFeatureList(frame: Uint8Array): readonly [number, number, number, number] {
  assertReply(frame, RONGYUAN_COMMAND.getFeatureList, "feature list");
  return [frame[1] ?? 0, frame[2] ?? 0, frame[3] ?? 0, frame[4] ?? 0];
}

export function buildFactoryReset(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.setReset);
}

// ---- Profile, Polling, Debounce, Options, Sleep -----------------------------

export function buildGetProfile(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getProfile);
}

export function decodeProfile(frame: Uint8Array): number {
  assertReply(frame, RONGYUAN_COMMAND.getProfile, "profile");
  const profile = frame[1] ?? 0xff;
  if (profile >= RONGYUAN_PROFILE_COUNT) {
    throw new Error(`Rongyuan keyboard returned unsupported profile ${profile}.`);
  }
  return profile;
}

export function buildSetProfile(profile: number): Uint8Array {
  assertIntRange(profile, 0, RONGYUAN_PROFILE_COUNT - 1, "profile");
  return createBit7Frame(RONGYUAN_COMMAND.setProfile, [profile]);
}

export function buildGetPollingRate(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getReport);
}

export function decodePollingRate(frame: Uint8Array): { code: number; hz: number | null } {
  assertReply(frame, RONGYUAN_COMMAND.getReport, "polling rate");
  const code = frame[2] ?? 0xff;
  const match = RONGYUAN_POLLING_RATES.find((entry) => entry.code === code);
  return { code, hz: match?.hz ?? null };
}

export function buildSetPollingRate(hz: number): Uint8Array {
  const entry = RONGYUAN_POLLING_RATES.find((item) => item.hz === hz);
  if (!entry) {
    throw new RangeError(`Unsupported Rongyuan polling rate: ${hz} Hz.`);
  }
  return createBit7Frame(RONGYUAN_COMMAND.setReport, [0x00, entry.code]);
}

export function buildGetDebounce(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getDebounce);
}

export function decodeDebounce(frame: Uint8Array): number {
  assertReply(frame, RONGYUAN_COMMAND.getDebounce, "debounce");
  return frame[1] ?? 0;
}

export function buildSetDebounce(ms: number): Uint8Array {
  assertIntRange(ms, 0, 50, "debounce (ms)");
  return createBit7Frame(RONGYUAN_COMMAND.setDebounce, [ms]);
}

export function buildGetKbOption(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getKbOption);
}

export function decodeKbOption(frame: Uint8Array): RongyuanKbOptions {
  assertReply(frame, RONGYUAN_COMMAND.getKbOption, "keyboard options");
  return {
    osMode: (frame[1] ?? 0) & 0x03,
    winLock: ((frame[2] ?? 0) & 0x01) !== 0,
    extra0: frame[3] ?? 0,
    extra1: frame[4] ?? 0,
  };
}

export function buildSetKbOption(options: RongyuanKbOptions): Uint8Array {
  assertIntRange(options.osMode, 0, 3, "OS mode");
  assertIntRange(options.extra0, 0, 255, "option extra0");
  assertIntRange(options.extra1, 0, 255, "option extra1");
  return createBit7Frame(RONGYUAN_COMMAND.setKbOption, [
    options.osMode,
    options.winLock ? 1 : 0,
    options.extra0,
    options.extra1,
  ]);
}

export function buildGetSleepTime(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getSleepTime);
}

export function decodeSleepTime(frame: Uint8Array): RongyuanSleepTimers {
  if (frame.length < 15 || frame[0] !== RONGYUAN_COMMAND.getSleepTime) {
    throw new Error("Rongyuan keyboard returned an invalid sleep timer reply.");
  }
  const u16 = (offset: number): number => (frame[offset] ?? 0) | ((frame[offset + 1] ?? 0) << 8);
  return {
    idleSec: u16(1),
    wirelessSleepSec: u16(7),
    deepWirelessSleepSec: u16(9),
    bluetoothSleepSec: u16(11),
    deepBluetoothSleepSec: u16(13),
  };
}

export function buildSetSleepTime(timers: RongyuanSleepTimers): Uint8Array {
  const fields: Array<[number, string]> = [
    [timers.idleSec, "idleSec"],
    [timers.wirelessSleepSec, "wirelessSleepSec"],
    [timers.deepWirelessSleepSec, "deepWirelessSleepSec"],
    [timers.bluetoothSleepSec, "bluetoothSleepSec"],
    [timers.deepBluetoothSleepSec, "deepBluetoothSleepSec"],
  ];
  for (const [val, label] of fields) {
    assertIntRange(val, 0, 0xffff, label);
  }
  const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
  frame[0] = RONGYUAN_COMMAND.setSleepTime;
  frame[1] = timers.idleSec & 0xff;
  frame[2] = timers.idleSec >>> 8;
  rongyuanChecksumBit7(frame);
  frame[8] = timers.wirelessSleepSec & 0xff;
  frame[9] = timers.wirelessSleepSec >>> 8;
  frame[10] = timers.deepWirelessSleepSec & 0xff;
  frame[11] = timers.deepWirelessSleepSec >>> 8;
  frame[12] = timers.bluetoothSleepSec & 0xff;
  frame[13] = timers.bluetoothSleepSec >>> 8;
  frame[14] = timers.deepBluetoothSleepSec & 0xff;
  frame[15] = timers.deepBluetoothSleepSec >>> 8;
  return frame;
}

// ---- Lighting (0x05/0x85, 0x07/0x87, 0x08/0x88, 0x0E) ----------------------

export function buildGetLedOnOff(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getLedOnOff);
}

export function decodeLedOnOff(frame: Uint8Array): RongyuanLedPowerState {
  assertReply(frame, RONGYUAN_COMMAND.getLedOnOff, "LED power");
  return {
    mainOn: ((frame[1] ?? 0) & 0x01) !== 0,
    sideOn: ((frame[2] ?? 0) & 0x01) !== 0,
  };
}

export function buildSetLedOnOff(state: RongyuanLedPowerState): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.setLedOnOff, [
    state.mainOn ? 1 : 0,
    state.sideOn ? 1 : 0,
  ]);
}

export function buildGetLedParams(zone: RongyuanLightingZone = "main"): Uint8Array {
  return createBit7Frame(zone === "main" ? RONGYUAN_COMMAND.getLedParam : RONGYUAN_COMMAND.getSledParam);
}

export function decodeLedParams(frame: Uint8Array, zone: RongyuanLightingZone = "main"): RongyuanLedParams {
  const expected = zone === "main" ? RONGYUAN_COMMAND.getLedParam : RONGYUAN_COMMAND.getSledParam;
  assertReply(frame, expected, `${zone} LED parameters`);
  const rawSpeed = Math.min(RONGYUAN_LED_SPEED_MAX, frame[2] ?? 0);
  const options = frame[4] ?? RONGYUAN_LED_OPT_NORMAL;
  return {
    mode: frame[1] ?? 0,
    speed: RONGYUAN_LED_SPEED_MAX - rawSpeed,
    brightness: Math.min(RONGYUAN_LED_BRIGHTNESS_MAX, frame[3] ?? 0),
    direction: (options >> 4) & 0x0f,
    dazzle: (options & 0x0f) === RONGYUAN_LED_OPT_DAZZLE,
    r: frame[5] ?? 0,
    g: frame[6] ?? 0,
    b: frame[7] ?? 0,
  };
}

export function buildSetLedParams(zone: RongyuanLightingZone, params: RongyuanLedParams): Uint8Array {
  assertIntRange(params.mode, 0, 255, "LED mode");
  assertIntRange(params.speed, 0, RONGYUAN_LED_SPEED_MAX, "LED speed");
  assertIntRange(params.brightness, 0, RONGYUAN_LED_BRIGHTNESS_MAX, "LED brightness");
  assertIntRange(params.direction, 0, 15, "LED direction");
  assertIntRange(params.r, 0, 255, "red");
  assertIntRange(params.g, 0, 255, "green");
  assertIntRange(params.b, 0, 255, "blue");

  const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
  frame[0] = zone === "main" ? RONGYUAN_COMMAND.setLedParam : RONGYUAN_COMMAND.setSledParam;
  frame[1] = params.mode;
  frame[2] = RONGYUAN_LED_SPEED_MAX - params.speed;
  frame[3] = params.brightness;
  frame[4] = ((params.direction & 0x0f) << 4) | (params.dazzle ? RONGYUAN_LED_OPT_DAZZLE : RONGYUAN_LED_OPT_NORMAL);
  frame[5] = params.r;
  frame[6] = params.g;
  frame[7] = params.b;
  rongyuanChecksumBit8(frame);
  return frame;
}

/**
 * Exact mode-switch packet verified in Lightning-13/monsgeek-rgb before writing
 * the 0x0C User Picture per-key framebuffer: `07 0D 04 04 00 00 C8 C8 53`.
 */
export function buildSetCustomPictureMode(): Uint8Array {
  const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
  frame[0] = RONGYUAN_COMMAND.setLedParam;
  frame[1] = 0x0d;
  frame[2] = 0x04;
  frame[3] = 0x04;
  frame[4] = 0x00;
  frame[5] = 0x00;
  frame[6] = 0xc8;
  frame[7] = 0xc8;
  rongyuanChecksumBit8(frame);
  return frame;
}

/** Direct whole-board RGB command (`0x0E`, documented in OpenRGB RoyuanKeyboardController). */
export function buildSetDirectColor(r: number, g: number, b: number): Uint8Array {
  assertIntRange(r, 0, 255, "red");
  assertIntRange(g, 0, 255, "green");
  assertIntRange(b, 0, 255, "blue");
  return createBit7Frame(RONGYUAN_COMMAND.setDirectColor, [r, g, b]);
}

// ---- Per-Key RGB (USERPIC 0x0C / 0x8C + 0xF7 busy handshake) ----------------

export function buildQueryBusy(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.queryBusy);
}

/** True when the device reports Ready (`payload[5] === 0x01`) per monsgeek-rgb. */
export function decodeBusyReady(frame: Uint8Array): boolean {
  return frame.length >= 6 && frame[5] === 0x01;
}

/**
 * Build the 7-chunk (6 x 56B + 1 x 42B = 378B) USERPIC framebuffer write sequence
 * documented in Lightning-13/monsgeek-rgb.
 */
export function buildUserPicWriteChunks(
  leds: readonly RongyuanRgbColor[],
  layer = 0,
): Uint8Array[] {
  assertIntRange(layer, 0, 3, "userpic layer");
  if (leds.length > RONGYUAN_USERPIC_LED_SLOTS) {
    throw new RangeError(`Rongyuan USERPIC supports at most ${RONGYUAN_USERPIC_LED_SLOTS} LED slots.`);
  }
  const fb = new Uint8Array(RONGYUAN_USERPIC_BYTES);
  for (let i = 0; i < leds.length; i += 1) {
    const color = leds[i]!;
    assertIntRange(color.r, 0, 255, `led[${i}].r`);
    assertIntRange(color.g, 0, 255, `led[${i}].g`);
    assertIntRange(color.b, 0, 255, `led[${i}].b`);
    const offset = i * 3;
    fb[offset] = color.r;
    fb[offset + 1] = color.g;
    fb[offset + 2] = color.b;
  }

  const chunks: Uint8Array[] = [];
  let offset = 0;
  for (let chunk = 0; chunk < RONGYUAN_USERPIC_WRITE_CHUNKS; chunk += 1) {
    const isLast = chunk === RONGYUAN_USERPIC_WRITE_CHUNKS - 1;
    const len = isLast ? 42 : 56;
    const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
    frame[0] = RONGYUAN_COMMAND.setUserPic;
    frame[1] = layer;
    frame[2] = 0xff;
    frame[3] = chunk;
    frame[4] = len;
    frame[5] = isLast ? 1 : 0;
    frame[6] = 0x00;
    rongyuanChecksumBit7(frame);
    frame.set(fb.subarray(offset, offset + len), 8);
    offset += len;
    chunks.push(frame);
  }
  return chunks;
}

/** Single-LED USERPIC write (`[0x0C, ledIndex, r, g, b]` from ry5088-flasher/vendor_proto.c). */
export function buildUserPicWriteSingle(ledIndex: number, color: RongyuanRgbColor): Uint8Array {
  assertIntRange(ledIndex, 0, RONGYUAN_USERPIC_LED_SLOTS - 1, "LED index");
  assertIntRange(color.r, 0, 255, "red");
  assertIntRange(color.g, 0, 255, "green");
  assertIntRange(color.b, 0, 255, "blue");
  return createBit7Frame(RONGYUAN_COMMAND.setUserPic, [ledIndex, color.r, color.g, color.b]);
}

export function buildUserPicReadPage(page: number, layer = 0): Uint8Array {
  assertIntRange(layer, 0, 3, "userpic layer");
  assertIntRange(page, 0, RONGYUAN_USERPIC_READ_PAGES - 1, "userpic read page");
  return createBit7Frame(RONGYUAN_COMMAND.getUserPic, [layer, 0xff, page]);
}

export function decodeUserPicReadPage(frame: Uint8Array): RongyuanRgbColor[] {
  if (frame.length < RONGYUAN_FEATURE_REPORT_SIZE) {
    throw new Error("Rongyuan keyboard returned a short USERPIC page.");
  }
  return Array.from({ length: RONGYUAN_USERPIC_LEDS_PER_READ_PAGE }, (_, index) => {
    const off = 8 + index * 3;
    return {
      r: frame[off] ?? 0,
      g: frame[off + 1] ?? 0,
      b: frame[off + 2] ?? 0,
    };
  });
}

// ---- Keymap & Fn Layer (0x8A/0x0A, 0x90/0x10) -------------------------------

export function buildKeymapReadPage(profile: number, page: number, osLayer = 0): Uint8Array {
  assertIntRange(profile, 0, RONGYUAN_PROFILE_COUNT - 1, "profile");
  assertIntRange(page, 0, RONGYUAN_KEYMAP_PAGE_COUNT - 1, "keymap page");
  assertIntRange(osLayer, 0, 3, "OS layer");
  return createBit7Frame(RONGYUAN_COMMAND.getKeyMatrix, [profile, 0xff, page, osLayer]);
}

export function decodeKeymapReadPage(frame: Uint8Array): RongyuanKeymapEntry[] {
  if (frame.length < RONGYUAN_FEATURE_REPORT_SIZE) {
    throw new Error("Rongyuan keyboard returned a short keymap page.");
  }
  return Array.from({ length: RONGYUAN_KEYMAP_ENTRIES_PER_PAGE }, (_, index) => {
    const offset = index * 4;
    return {
      kind: frame[offset] ?? 0,
      modifier: frame[offset + 1] ?? 0,
      usage: frame[offset + 2] ?? 0,
      extra: frame[offset + 3] ?? 0,
    };
  });
}

/**
 * Chunked keymatrix write (`0x0A`) following ry5088-flasher/vendor_proto.c:
 * `[0x0A, layer, chunk, len, commit, osLayer, 0, Bit7Chk, ...56B payload]`.
 */
export function buildKeymapWriteChunks(
  layer: number,
  entries: readonly RongyuanKeymapEntry[],
  osLayer = 0,
): Uint8Array[] {
  assertIntRange(layer, 0, RONGYUAN_PROFILE_COUNT - 1, "keymap profile/layer");
  assertIntRange(osLayer, 0, 3, "OS layer");
  if (entries.length !== RONGYUAN_KEYMAP_SLOT_COUNT) {
    throw new RangeError(`Rongyuan keymap must contain ${RONGYUAN_KEYMAP_SLOT_COUNT} entries.`);
  }
  const flat = new Uint8Array(RONGYUAN_KEYMAP_SLOT_COUNT * 4);
  for (let i = 0; i < entries.length; i += 1) {
    const entry = entries[i]!;
    assertIntRange(entry.kind, 0, 255, `keymap[${i}].kind`);
    assertIntRange(entry.modifier, 0, 255, `keymap[${i}].modifier`);
    assertIntRange(entry.usage, 0, 255, `keymap[${i}].usage`);
    assertIntRange(entry.extra, 0, 255, `keymap[${i}].extra`);
    const off = i * 4;
    flat[off] = entry.kind;
    flat[off + 1] = entry.modifier;
    flat[off + 2] = entry.usage;
    flat[off + 3] = entry.extra;
  }

  const frames: Uint8Array[] = [];
  for (let chunk = 0; chunk < RONGYUAN_KEYMAP_WRITE_CHUNK_COUNT; chunk += 1) {
    const start = chunk * RONGYUAN_KEYMAP_CHUNK_SIZE;
    const slice = flat.subarray(start, Math.min(flat.length, start + RONGYUAN_KEYMAP_CHUNK_SIZE));
    const isLast = chunk === RONGYUAN_KEYMAP_WRITE_CHUNK_COUNT - 1;
    const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
    frame[0] = RONGYUAN_COMMAND.setKeyMatrix;
    frame[1] = layer;
    frame[2] = chunk;
    frame[3] = slice.length;
    frame[4] = isLast ? 1 : 0;
    frame[5] = osLayer;
    rongyuanChecksumBit7(frame);
    frame.set(slice, 8);
    frames.push(frame);
  }
  return frames;
}

export function buildFnReadPage(profile: number, page: number): Uint8Array {
  assertIntRange(profile, 0, RONGYUAN_PROFILE_COUNT - 1, "profile");
  assertIntRange(page, 0, RONGYUAN_KEYMAP_PAGE_COUNT - 1, "Fn page");
  return createBit7Frame(RONGYUAN_COMMAND.getFn, [profile, 0xff, page]);
}

// ---- Macros (0x8B / 0x0B / 0x16) --------------------------------------------

export function buildMacroReadPage(slot: number, page: number): Uint8Array {
  assertIntRange(slot, 0, RONGYUAN_MACRO_SLOT_COUNT - 1, "macro slot");
  assertIntRange(page, 0, RONGYUAN_MACRO_READ_PAGES - 1, "macro page");
  return createBit7Frame(RONGYUAN_COMMAND.getMacro, [slot, page]);
}

export function encodeMacroEvents(events: readonly RongyuanMacroEvent[]): Uint8Array {
  if (events.length > RONGYUAN_MACRO_MAX_EVENTS) {
    throw new RangeError(`Rongyuan macro supports at most ${RONGYUAN_MACRO_MAX_EVENTS} events.`);
  }
  const buf = new Uint8Array(RONGYUAN_MACRO_BUFFER_SIZE);
  buf[0] = events.length;
  for (let i = 0; i < events.length; i += 1) {
    const ev = events[i]!;
    assertIntRange(ev.hidUsage, 0, 255, `macro[${i}].hidUsage`);
    assertIntRange(ev.delayMs, 0, 0xffff, `macro[${i}].delayMs`);
    const off = 4 + i * 4;
    buf[off] = ev.action === "down" ? 0x01 : 0x00;
    buf[off + 1] = ev.hidUsage;
    buf[off + 2] = ev.delayMs & 0xff;
    buf[off + 3] = ev.delayMs >>> 8;
  }
  return buf;
}

export function decodeMacroEvents(buffer: Uint8Array): RongyuanMacroEvent[] {
  if (buffer.length < 4) return [];
  const count = Math.min(RONGYUAN_MACRO_MAX_EVENTS, buffer[0] ?? 0);
  const events: RongyuanMacroEvent[] = [];
  for (let i = 0; i < count; i += 1) {
    const off = 4 + i * 4;
    if (off + 3 >= buffer.length) break;
    const actionByte = buffer[off] ?? 0;
    const hidUsage = buffer[off + 1] ?? 0;
    const delayMs = (buffer[off + 2] ?? 0) | ((buffer[off + 3] ?? 0) << 8);
    if (hidUsage === 0 && delayMs === 0) break;
    events.push({
      action: (actionByte & 0x01) !== 0 ? "down" : "up",
      hidUsage,
      delayMs,
    });
  }
  return events;
}

export function buildMacroWriteChunks(
  slot: number,
  buffer: Uint8Array,
  opcode: number = RONGYUAN_COMMAND.setMacro,
): Uint8Array[] {
  assertIntRange(slot, 0, RONGYUAN_MACRO_SLOT_COUNT - 1, "macro slot");
  if (buffer.length > RONGYUAN_MACRO_BUFFER_SIZE) {
    throw new RangeError(`Rongyuan macro buffer must be at most ${RONGYUAN_MACRO_BUFFER_SIZE} bytes.`);
  }
  const padded = new Uint8Array(RONGYUAN_MACRO_BUFFER_SIZE);
  padded.set(buffer);
  let activeChunks = 1;
  for (let chunk = 0; chunk < 5; chunk += 1) {
    const slice = padded.subarray(chunk * RONGYUAN_MACRO_CHUNK_SIZE, (chunk + 1) * RONGYUAN_MACRO_CHUNK_SIZE);
    if (slice.some((b) => b !== 0)) activeChunks = chunk + 1;
  }
  const frames: Uint8Array[] = [];
  for (let chunk = 0; chunk < activeChunks; chunk += 1) {
    const isLast = chunk === activeChunks - 1;
    const frame = new Uint8Array(RONGYUAN_FEATURE_REPORT_SIZE);
    frame[0] = opcode & 0xff;
    frame[1] = slot;
    frame[2] = chunk;
    frame[3] = RONGYUAN_MACRO_CHUNK_SIZE;
    frame[4] = isLast ? 1 : 0;
    rongyuanChecksumBit7(frame);
    frame.set(
      padded.subarray(chunk * RONGYUAN_MACRO_CHUNK_SIZE, (chunk + 1) * RONGYUAN_MACRO_CHUNK_SIZE),
      8,
    );
    frames.push(frame);
  }
  return frames;
}

// ---- Magnetism / Hall Effect (0x65/0xE5, 0x1D/0x9D, 0x1C/0x9C/0x1E) ----------

export function buildMagneticReadPage(subop: RongyuanMagSubop, page: number): Uint8Array {
  const maxPage = subop === RONGYUAN_MAG_SUBOP.keyMode ? 1 : RONGYUAN_MAG_READ_PAGES - 1;
  assertIntRange(page, 0, maxPage, "magnetic read page");
  return createBit7Frame(RONGYUAN_COMMAND.getMultiMag, [subop, 1, page]);
}

export function decodeMagneticReadPageU16(frame: Uint8Array): number[] {
  if (frame.length < RONGYUAN_FEATURE_REPORT_SIZE) {
    throw new Error("Rongyuan keyboard returned a short magnetic u16 page.");
  }
  return Array.from({ length: RONGYUAN_MAG_VALUES_PER_READ_PAGE }, (_, index) => {
    const offset = index * 2;
    return (frame[offset] ?? 0) | ((frame[offset + 1] ?? 0) << 8);
  });
}

export function decodeMagneticReadPageU8(frame: Uint8Array): number[] {
  if (frame.length < RONGYUAN_FEATURE_REPORT_SIZE) {
    throw new Error("Rongyuan keyboard returned a short magnetic u8 page.");
  }
  return Array.from(frame.subarray(0, RONGYUAN_FEATURE_REPORT_SIZE));
}

export function buildMagneticWriteSlotU16(
  subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
  slot: number,
  value: number,
  commit = true,
): Uint8Array {
  assertIntRange(slot, 0, RONGYUAN_MAG_SLOT_COUNT - 1, "magnetic slot");
  assertIntRange(value, 0, 0xffff, "magnetic value");
  const frame = createBit7Frame(RONGYUAN_COMMAND.setMultiMag, [subop, 0, slot, commit ? 1 : 0]);
  frame[8] = value & 0xff;
  frame[9] = value >>> 8;
  return frame;
}

export function buildMagneticWriteSlotU8(slot: number, mode: number, commit = true): Uint8Array {
  assertIntRange(slot, 0, RONGYUAN_MAG_SLOT_COUNT - 1, "magnetic slot");
  assertIntRange(mode, 0, 255, "per-key magnetic mode");
  const frame = createBit7Frame(RONGYUAN_COMMAND.setMultiMag, [
    RONGYUAN_MAG_SUBOP.keyMode,
    0,
    slot,
    commit ? 1 : 0,
  ]);
  frame[8] = mode;
  return frame;
}

export function buildMagneticWritePageU16(
  subop: Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>,
  page: number,
  values: readonly number[],
  commit = false,
): Uint8Array {
  assertIntRange(page, 0, RONGYUAN_MAG_WRITE_PAGES - 1, "magnetic write page");
  if (values.length !== RONGYUAN_MAG_SLOT_COUNT) {
    throw new RangeError(`Rongyuan magnetic column must contain ${RONGYUAN_MAG_SLOT_COUNT} values.`);
  }
  const frame = createBit7Frame(RONGYUAN_COMMAND.setMultiMag, [subop, 1, page, commit ? 1 : 0]);
  const first = page * RONGYUAN_MAG_VALUES_PER_WRITE_PAGE;
  const count = Math.min(RONGYUAN_MAG_VALUES_PER_WRITE_PAGE, RONGYUAN_MAG_SLOT_COUNT - first);
  for (let i = 0; i < count; i += 1) {
    const value = values[first + i]!;
    assertIntRange(value, 0, 0xffff, `values[${first + i}]`);
    const offset = 8 + i * 2;
    frame[offset] = value & 0xff;
    frame[offset + 1] = value >>> 8;
  }
  return frame;
}

export function buildGetKeyMagMode(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getKeyMagMode);
}

export function decodeKeyMagMode(frame: Uint8Array): number {
  assertReply(frame, RONGYUAN_COMMAND.getKeyMagMode, "global magnetism mode");
  return frame[1] ?? 0;
}

export function buildSetKeyMagMode(mode: number): Uint8Array {
  assertIntRange(mode, 0, 255, "global magnetism mode");
  return createBit7Frame(RONGYUAN_COMMAND.setKeyMagMode, [mode]);
}

export function buildGetMagCalibration(): Uint8Array {
  return createBit7Frame(RONGYUAN_COMMAND.getMagCal);
}

export function buildSetMagCalibration(enable: boolean, maxCalibration = false): Uint8Array {
  return createBit7Frame(
    maxCalibration ? RONGYUAN_COMMAND.setMagMaxCal : RONGYUAN_COMMAND.setMagCal,
    [enable ? 1 : 0],
  );
}
