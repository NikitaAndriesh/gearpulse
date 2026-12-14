/**
 * Experimental EVision (VID 0x320F, plus 0x3299 / 0x0C45 on 0xFF1C) protocol encoders & PID table.
 *
 * Clean-room TypeScript implementation ported from compatible open-source projects:
 * - OpenRGB (`CalcProgrammer1/OpenRGB`, SPDX-License-Identifier: GPL-2.0-or-later):
 *   EVisionKeyboardController, EVisionV2KeyboardController,
 *   EVisionKeyboardControllerDetect.cpp, EVisionV2KeyboardControllerDetect.cpp.
 * - evision-rgb (`HaritMT25/evision-rgb`, MIT):
 *   evision_rgb/protocol.py, evision_rgb/keyboard.py.
 * - ak820-rs (`deddroid/ak820-rs`, MIT):
 *   src/protocol.rs EVision AK820 (320F:505B) config, keymap & macro codecs.
 *
 * UNTESTED ON HARDWARE. Verify HID usage page (0xFF1C) and report 0x04 size
 * (63B WebHID payload / 64B hidapi buffer) before sending any packet.
 * Glorious 0x320F PIDs are explicitly excluded to avoid driver conflicts.
 */

export const EVISION_VENDOR_ID = 0x320f;
export const EVISION_SPCGEAR_VENDOR_ID = 0x3299;
export const EVISION_SONIX_VENDOR_ID = 0x0c45;
export const EVISION_USAGE_PAGE = 0xff1c;
export const EVISION_AK820_USAGE = 0x0092;
export const EVISION_REPORT_ID = 0x04;
export const EVISION_PACKET_BYTES = 64;
export const EVISION_PAYLOAD_BYTES = 63; // WebHID strips reportId 0x04
export const EVISION_MAX_CHUNK = 0x38; // 56 bytes
export const EVISION_V1_MAX_CHUNK = 0x36; // 54 bytes
export const EVISION_V2_SLOTS = 128;
export const EVISION_V2_TABLE_BYTES = EVISION_V2_SLOTS * 3; // 384
export const EVISION_V2_CONFIG_BYTES = 29; // 0x1D
export const EVISION_V2_MACRO_MAX_BYTES = 80 * 128;

/** 0x320F PIDs owned by `GloriousKeyboardClient` — never claimed by EVision. */
export const EVISION_GLORIOUS_EXCLUDED_PIDS: ReadonlySet<number> = new Set([
  0x5044, 0x5045, 0x5046, 0x504a, 0x504b, 0x505a, 0x5088, 0x5092, 0x5093,
]);

export type EvisionProtocolVersion = "v1" | "v2";

export interface EvisionProduct {
  readonly vendorId: number;
  readonly productId: number;
  readonly name: string;
  readonly brand: string;
  readonly protocol: EvisionProtocolVersion;
  readonly requiredUsage?: number;
  readonly ledSlots: number;
  readonly supportsPerKeyRgb: boolean;
  readonly supportsSystem: boolean;
  readonly supportsRemap: boolean;
  readonly supportsMacros: boolean;
}

export const EVISION_PRODUCTS: readonly EvisionProduct[] = [
  // EVision V2 (OpenRGB EVisionV2KeyboardControllerDetect.cpp + evision-rgb + ak820-rs)
  {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x505b,
    name: "Ajazz AK820 (EVision Wired RGB)",
    brand: "Ajazz",
    protocol: "v2",
    requiredUsage: EVISION_AK820_USAGE,
    ledSlots: 128,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: true,
    supportsMacros: true,
  },
  {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x5041,
    name: "EVision V2 Keyboard (BYGG CSB ICL01)",
    brand: "EVision",
    protocol: "v2",
    ledSlots: 128,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: false,
    supportsMacros: false,
  },
  {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x5055,
    name: "EVision V2 75% Keyboard (0xFF1C)",
    brand: "EVision",
    protocol: "v2",
    ledSlots: 128,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: false,
    supportsMacros: false,
  },
  {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x50f6,
    name: "KeebMonkey WK870",
    brand: "KeebMonkey",
    protocol: "v2",
    ledSlots: 128,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: false,
    supportsMacros: false,
  },
  {
    vendorId: EVISION_SPCGEAR_VENDOR_ID,
    productId: 0x0012,
    name: "Endorfy Omnis",
    brand: "Endorfy",
    protocol: "v2",
    ledSlots: 128,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: false,
    supportsMacros: false,
  },
  // EVision V1 (OpenRGB EVisionKeyboardControllerDetect.cpp)
  ...([0x5000, 0x502a, 0x5064, 0x5078, 0x5084] as const).map((pid): EvisionProduct => ({
    vendorId: EVISION_VENDOR_ID,
    productId: pid,
    name: `EVision V1 Keyboard (320F:${pid.toString(16).toUpperCase()})`,
    brand: "EVision",
    protocol: "v1",
    ledSlots: 126,
    supportsPerKeyRgb: true,
    supportsSystem: false,
    supportsRemap: false,
    supportsMacros: false,
  })),
  // Sonix VID boards running EVision V1 0xFF1C firmware (OpenRGB EVisionKeyboardControllerDetect.cpp)
  ...([0x5004, 0x5104, 0x5204, 0x652f, 0x7672, 0x7698, 0x8513, 0x8520] as const).map((pid): EvisionProduct => ({
    vendorId: EVISION_SONIX_VENDOR_ID,
    productId: pid,
    name: `EVision / Sonix V1 Keyboard (0C45:${pid.toString(16).toUpperCase()})`,
    brand: "EVision",
    protocol: "v1",
    ledSlots: 126,
    supportsPerKeyRgb: true,
    supportsSystem: false,
    supportsRemap: false,
    supportsMacros: false,
  })),
];

export const EVISION_V2_CMD = {
  begin: 0x01,
  end: 0x02,
  readCapabilities: 0x03,
  readConfig: 0x05,
  writeConfig: 0x06,
  readDefaultKeymap: 0x07,
  readKeymap: 0x08,
  writeKeymap: 0x09,
  readCustomColors: 0x0a,
  writeCustomColors: 0x0b,
  sendDynamicColors: 0x12,
  endDynamicColors: 0x13,
  writeMacros: 0x15,
} as const;

export const EVISION_V1_CMD = {
  begin: 0x01,
  end: 0x02,
  setParameter: 0x06,
  readCustomColor: 0x10,
  writeCustomColor: 0x11,
} as const;

export interface EvisionModeDef {
  readonly id: number;
  readonly name: string;
  readonly hasSpeed: boolean;
  readonly hasDirection: boolean;
  readonly hasColor: boolean;
}

export const EVISION_MODES: readonly EvisionModeDef[] = [
  { id: 0x01, name: "Color Wave (Short / Rolling)", hasSpeed: true, hasDirection: true, hasColor: true },
  { id: 0x02, name: "Color Wave (Long / Cloud)", hasSpeed: true, hasDirection: true, hasColor: true },
  { id: 0x03, name: "Color Wheel (Rotating)", hasSpeed: true, hasDirection: true, hasColor: true },
  { id: 0x04, name: "Spectrum Cycle", hasSpeed: true, hasDirection: false, hasColor: false },
  { id: 0x05, name: "Breathing", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x06, name: "Static (Normally On)", hasSpeed: false, hasDirection: false, hasColor: true },
  { id: 0x07, name: "Reactive (Single On)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x08, name: "Reactive Ripple", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x09, name: "Reactive Line (Launch)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x0a, name: "Starlight Fast", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x0b, name: "Blooming", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x0c, name: "Rainbow Wave Vertical", hasSpeed: true, hasDirection: true, hasColor: true },
  { id: 0x0d, name: "Hurricane (Flowing)", hasSpeed: true, hasDirection: true, hasColor: true },
  { id: 0x0e, name: "Accumulate (Single Off)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x0f, name: "Starlight Slow (Falling)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x10, name: "Visor (Shuttle)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x11, name: "Surmount (Outward)", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x12, name: "Rainbow Wave Circle", hasSpeed: true, hasDirection: false, hasColor: true },
  { id: 0x14, name: "Custom (Per-Key)", hasSpeed: false, hasDirection: false, hasColor: false },
  { id: 0x18, name: "Off (AK820)", hasSpeed: false, hasDirection: false, hasColor: false },
];

export const EVISION_POLLING_RATES: readonly number[] = [125, 250, 500, 1000];

export interface EvisionDescriptorMatch {
  readonly product: EvisionProduct;
  readonly usagePage: number;
  readonly usage: number;
  readonly payloadBytes: number;
}

function reportByteLength(reports: readonly HIDReportInfo[] | undefined, reportId: number): number | null {
  if (!reports) return null;
  const entry = reports.find((r) => (r.reportId ?? 0) === reportId);
  if (!entry || !entry.items || entry.items.length === 0) return null;
  const bits = entry.items.reduce((sum, item) => sum + (item.reportSize ?? 0) * (item.reportCount ?? 0), 0);
  return Math.ceil(bits / 8);
}

function flattenCollections(collections: readonly HIDCollectionInfo[] | undefined): HIDCollectionInfo[] {
  const out: HIDCollectionInfo[] = [];
  for (const col of collections ?? []) {
    out.push(col);
    if (col.children?.length) out.push(...flattenCollections(col.children));
  }
  return out;
}

export function evisionProductFor(vendorId: number, productId: number): EvisionProduct | undefined {
  if (vendorId === EVISION_VENDOR_ID && EVISION_GLORIOUS_EXCLUDED_PIDS.has(productId)) {
    return undefined;
  }
  return EVISION_PRODUCTS.find((entry) => entry.vendorId === vendorId && entry.productId === productId);
}

/**
 * Read-only HID descriptor verification: requires VID/PID match, usage page 0xFF1C
 * (and optional usage 0x0092), plus input/output report ID 0x04 sized at 63B (64B total).
 */
export function verifyEvisionDescriptor(device: Pick<HIDDevice, "vendorId" | "productId" | "collections">): EvisionDescriptorMatch | null {
  const product = evisionProductFor(device.vendorId, device.productId);
  if (!product) return null;

  for (const col of flattenCollections(device.collections)) {
    if (col.usagePage !== EVISION_USAGE_PAGE) continue;
    if (product.requiredUsage !== undefined && col.usage !== product.requiredUsage) continue;
    const outLen = reportByteLength(col.outputReports, EVISION_REPORT_ID);
    const inLen = reportByteLength(col.inputReports, EVISION_REPORT_ID);
    if ((outLen === EVISION_PAYLOAD_BYTES || outLen === EVISION_PACKET_BYTES)
      && (inLen === EVISION_PAYLOAD_BYTES || inLen === EVISION_PACKET_BYTES)) {
      return { product, usagePage: col.usagePage, usage: col.usage, payloadBytes: outLen };
    }
  }
  return null;
}

function assertByte(value: number, label: string): void {
  if (!Number.isInteger(value) || value < 0 || value > 255) {
    throw new RangeError(`${label} must be an integer 0..255.`);
  }
}

function assertRange(value: number, min: number, max: number, label: string): void {
  if (!Number.isInteger(value) || value < min || value > max) {
    throw new RangeError(`${label} must be an integer ${min}..${max}.`);
  }
}

/** 16-bit sum of bytes `[3..63]` of a 64-byte EVision packet. */
export function evisionChecksum(buf64: Uint8Array): number {
  let sum = 0;
  for (let i = 3; i < EVISION_PACKET_BYTES; i++) {
    sum = (sum + buf64[i]!) & 0xffff;
  }
  return sum;
}

/**
 * Builds a 64-byte EVision packet:
 * `[0]=0x04 [1..2]=checksum LE [3]=cmd [4]=size [5..6]=offset LE [7]=0 [8..]=payload`
 */
export function encodeEvisionPacket(
  cmd: number,
  size = 0,
  offset = 0,
  payload: Uint8Array = new Uint8Array(0),
): Uint8Array {
  assertByte(cmd, "EVision cmd");
  assertByte(size, "EVision size");
  assertRange(offset, 0, 0xffff, "EVision offset");
  if (payload.length > EVISION_MAX_CHUNK) {
    throw new RangeError(`EVision payload length ${payload.length} exceeds ${EVISION_MAX_CHUNK} bytes.`);
  }
  const buf = new Uint8Array(EVISION_PACKET_BYTES);
  buf[0] = EVISION_REPORT_ID;
  buf[3] = cmd;
  buf[4] = size;
  buf[5] = offset & 0xff;
  buf[6] = (offset >> 8) & 0xff;
  buf.set(payload, 8);
  const sum = evisionChecksum(buf);
  buf[1] = sum & 0xff;
  buf[2] = (sum >> 8) & 0xff;
  return buf;
}

export function toWebHidEvisionReport(packet64: Uint8Array): { reportId: number; payload: Uint8Array } {
  return { reportId: packet64[0]!, payload: packet64.subarray(1) };
}

export interface EvisionResponse {
  readonly checksum: number;
  readonly cmd: number;
  readonly size: number;
  readonly offset: number;
  readonly status: number;
  readonly data: Uint8Array;
}

/** Normalizes either a 63-byte (WebHID stripped) or 64-byte (full) EVision input report. */
export function decodeEvisionResponse(raw: Uint8Array): EvisionResponse {
  let buf: Uint8Array;
  if (raw.length === EVISION_PAYLOAD_BYTES) {
    buf = new Uint8Array(EVISION_PACKET_BYTES);
    buf[0] = EVISION_REPORT_ID;
    buf.set(raw, 1);
  } else if (raw.length === EVISION_PACKET_BYTES) {
    buf = raw;
  } else {
    throw new Error(`Unexpected EVision input report length (${raw.length} bytes).`);
  }
  const status = buf[7]!;
  const size = buf[4]!;
  if (size > EVISION_MAX_CHUNK) {
    throw new Error(`EVision response size ${size} exceeds ${EVISION_MAX_CHUNK} bytes.`);
  }
  return {
    checksum: buf[1]! | (buf[2]! << 8),
    cmd: buf[3]!,
    size,
    offset: buf[5]! | (buf[6]! << 8),
    status,
    data: buf.slice(8, 8 + size),
  };
}

export function encodeEvisionV2ReadRequests(
  cmd: number,
  baseOffset: number,
  totalLen: number,
): Array<{ packet: Uint8Array; chunkLen: number }> {
  const out: Array<{ packet: Uint8Array; chunkLen: number }> = [];
  let pos = 0;
  while (pos < totalLen) {
    const chunkLen = Math.min(EVISION_MAX_CHUNK, totalLen - pos);
    out.push({ packet: encodeEvisionPacket(cmd, chunkLen, baseOffset + pos), chunkLen });
    pos += chunkLen;
  }
  return out;
}

export function encodeEvisionV2WritePackets(cmd: number, baseOffset: number, data: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  for (let pos = 0; pos < data.length; pos += EVISION_MAX_CHUNK) {
    const chunk = data.subarray(pos, pos + EVISION_MAX_CHUNK);
    out.push(encodeEvisionPacket(cmd, chunk.length, baseOffset + pos, chunk));
  }
  return out;
}

export interface EvisionV2Capabilities {
  readonly mapSize: number;
  readonly macrosSize: number;
}

export function decodeEvisionV2Capabilities(bytes: Uint8Array): EvisionV2Capabilities {
  if (bytes.length < 7) {
    throw new Error(`EVision V2 capabilities too short (${bytes.length} bytes).`);
  }
  if (bytes[0] !== 0xaa || bytes[1] !== 0x55) {
    throw new Error(`Invalid EVision V2 capabilities magic (0x${bytes[0]!.toString(16)} 0x${bytes[1]!.toString(16)}).`);
  }
  return {
    mapSize: bytes[5]!,
    macrosSize: bytes[6]! * 0x80,
  };
}

export interface EvisionV2LightingSettings {
  mode: number;
  brightness: number; // 0..4
  /** UI speed: 0 slowest .. 4 fastest (wire stores 4 - speed). */
  speed: number;
  direction: number; // 0 or 1
  rainbow: boolean;
  r: number;
  g: number;
  b: number;
}

export interface EvisionV2SystemSettings {
  pollingRateHz: number; // 125 | 250 | 500 | 1000
  blockWin: boolean;
  nkro: boolean;
  swapWasd: boolean;
  fnToggle: boolean;
  /** Debounce level 1..4 */
  debounce: number;
}

export function evisionDefaultConfig29(): Uint8Array {
  const cfg = new Uint8Array(EVISION_V2_CONFIG_BYTES);
  cfg[0] = 0; // profile 0
  cfg[1] = 0x01; // rolling
  cfg[2] = 4; // max brightness 0..4
  cfg[3] = 1; // speed 3 -> 4 - 3 = 1
  cfg[4] = 0; // direction right
  cfg[5] = 1; // rainbow
  cfg[6] = 255;
  cfg[7] = 255;
  cfg[8] = 255;
  cfg[21] = 1; // NKRO on
  cfg[22] = 3; // 1000 Hz
  cfg[26] = 1; // debounce level 2 (index 1)
  return cfg;
}

export function encodeEvisionV2Config29(
  lighting: EvisionV2LightingSettings,
  system: EvisionV2SystemSettings,
  base?: Uint8Array,
): Uint8Array {
  assertRange(lighting.mode, 0, 0xff, "EVision mode");
  assertRange(lighting.brightness, 0, 4, "EVision brightness");
  assertRange(lighting.speed, 0, 4, "EVision speed");
  assertByte(lighting.direction, "EVision direction");
  assertByte(lighting.r, "Red");
  assertByte(lighting.g, "Green");
  assertByte(lighting.b, "Blue");
  const pollingIdx = EVISION_POLLING_RATES.indexOf(system.pollingRateHz);
  if (pollingIdx < 0) throw new RangeError(`Unsupported EVision polling rate ${system.pollingRateHz} Hz.`);
  assertRange(system.debounce, 1, 4, "EVision debounce");

  const cfg = base ? new Uint8Array(base) : evisionDefaultConfig29();
  if (cfg.length !== EVISION_V2_CONFIG_BYTES) {
    throw new RangeError(`EVision config must be ${EVISION_V2_CONFIG_BYTES} bytes.`);
  }
  cfg[1] = lighting.mode;
  cfg[2] = lighting.brightness;
  cfg[3] = 4 - lighting.speed;
  cfg[4] = lighting.direction;
  cfg[5] = lighting.rainbow ? 1 : 0;
  cfg[6] = lighting.r;
  cfg[7] = lighting.g;
  cfg[8] = lighting.b;
  cfg[19] = system.swapWasd ? 1 : 0;
  cfg[20] = system.blockWin ? 1 : 0;
  cfg[21] = system.nkro ? 1 : 0;
  cfg[22] = pollingIdx;
  cfg[25] = 0; // custom light group 0
  cfg[26] = system.debounce - 1;
  cfg[27] = system.fnToggle ? 1 : 0;
  return cfg;
}

export function decodeEvisionV2Config29(cfg: Uint8Array): {
  profile: number;
  lighting: EvisionV2LightingSettings;
  system: EvisionV2SystemSettings;
} {
  if (cfg.length < EVISION_V2_CONFIG_BYTES) {
    throw new Error(`EVision V2 config too short (${cfg.length} bytes).`);
  }
  const rawBrightness = Math.min(4, cfg[2]!);
  const rawSpeed = Math.min(4, cfg[3]!);
  const pollingIdx = Math.min(3, cfg[22]!);
  return {
    profile: cfg[0]!,
    lighting: {
      mode: cfg[1]!,
      brightness: rawBrightness,
      speed: 4 - rawSpeed,
      direction: cfg[4]!,
      rainbow: cfg[5]! !== 0,
      r: cfg[6]!,
      g: cfg[7]!,
      b: cfg[8]!,
    },
    system: {
      pollingRateHz: EVISION_POLLING_RATES[pollingIdx]!,
      blockWin: cfg[20]! !== 0,
      nkro: cfg[21]! !== 0,
      swapWasd: cfg[19]! !== 0,
      fnToggle: cfg[27]! !== 0,
      debounce: Math.min(3, cfg[26]!) + 1,
    },
  };
}

export interface EvisionPerKeyColor {
  slot: number;
  r: number;
  g: number;
  b: number;
}

export function encodeEvisionV2CustomColors(entries: readonly EvisionPerKeyColor[], slots = EVISION_V2_SLOTS): Uint8Array {
  const buf = new Uint8Array(slots * 3);
  for (const e of entries) {
    assertRange(e.slot, 0, slots - 1, "EVision LED slot");
    assertByte(e.r, "Red");
    assertByte(e.g, "Green");
    assertByte(e.b, "Blue");
    const off = e.slot * 3;
    buf[off] = e.r;
    buf[off + 1] = e.g;
    buf[off + 2] = e.b;
  }
  return buf;
}

export type EvisionKeyBinding =
  | { kind: "key"; mods: number; usage: number }
  | { kind: "consumer"; usage: number }
  | { kind: "mouse"; button: number; wheel: number }
  | { kind: "macro"; id: number; mode: number }
  | { kind: "fn" };

export function encodeEvisionKeyBinding(binding: EvisionKeyBinding): readonly [number, number, number] {
  switch (binding.kind) {
    case "key":
      assertByte(binding.mods, "Key mods");
      assertByte(binding.usage, "Key usage");
      return [0x20, binding.mods, binding.usage];
    case "consumer":
      assertRange(binding.usage, 0, 0xffff, "Consumer usage");
      return [0x30, binding.usage & 0xff, (binding.usage >> 8) & 0xff];
    case "mouse":
      assertByte(binding.button, "Mouse button");
      assertByte(binding.wheel, "Mouse wheel");
      return [0x40, binding.button, binding.wheel];
    case "macro":
      assertRange(binding.id, 0, 63, "Macro id");
      assertByte(binding.mode, "Macro mode");
      return [0x70, binding.id, binding.mode];
    case "fn":
      return [0xa0, 0x01, 0x00];
  }
}

export function encodeEvisionV2Keymap(
  entries: ReadonlyArray<{ slot: number; binding: EvisionKeyBinding }>,
  baseKeymap?: Uint8Array,
): Uint8Array {
  const buf = baseKeymap ? new Uint8Array(baseKeymap) : new Uint8Array(EVISION_V2_TABLE_BYTES);
  if (buf.length !== EVISION_V2_TABLE_BYTES) {
    throw new RangeError(`EVision keymap must be ${EVISION_V2_TABLE_BYTES} bytes.`);
  }
  for (const entry of entries) {
    assertRange(entry.slot, 0, EVISION_V2_SLOTS - 1, "EVision keymap slot");
    const b = encodeEvisionKeyBinding(entry.binding);
    const off = entry.slot * 3;
    buf[off] = b[0];
    buf[off + 1] = b[1];
    buf[off + 2] = b[2];
  }
  return buf;
}

export interface EvisionMacroStep {
  readonly down: boolean;
  readonly usage: number;
  /** Delay after edge in ms (clamped 5..0x7FFF per upstream ak820-rs). */
  readonly delayMs: number;
}

/**
 * Matches `ak820-rs` `evision_macro_block`:
 * - `[0..1] = 0x55AA`, `[2..3] = totalLen`, `[4..5] = count`
 * - `[16 + i*2 .. 18 + i*2] = LE offset of macro i`
 * - per macro: `[eventCountLo, eventCountHi, 0, 0, ...4B events]`
 * - each event: `[((ms >> 8) & 0x7F) | (down ? 0x80 : 0), ms & 0xFF, usage, 0]`
 */
export function encodeEvisionV2MacroBlock(macros: readonly (readonly EvisionMacroStep[])[]): Uint8Array {
  if (macros.length === 0) {
    const empty = new Uint8Array(16);
    empty[0] = 0xaa;
    empty[1] = 0x55;
    empty[2] = 16;
    return empty;
  }
  if (macros.length > 64) {
    throw new RangeError("EVision supports at most 64 macros.");
  }
  const headerLen = 16 + macros.length * 2;
  const bodyLen = macros.reduce((sum, m) => sum + 4 + m.length * 4, 0);
  const totalLen = headerLen + bodyLen;
  if (totalLen > EVISION_V2_MACRO_MAX_BYTES) {
    throw new RangeError(`EVision macro block (${totalLen} bytes) exceeds ${EVISION_V2_MACRO_MAX_BYTES} bytes.`);
  }
  const buf = new Uint8Array(totalLen);
  buf[0] = 0xaa;
  buf[1] = 0x55;
  buf[2] = totalLen & 0xff;
  buf[3] = (totalLen >> 8) & 0xff;
  buf[4] = macros.length & 0xff;
  buf[5] = (macros.length >> 8) & 0xff;

  let pos = headerLen;
  for (let i = 0; i < macros.length; i++) {
    const steps = macros[i]!;
    buf[16 + i * 2] = pos & 0xff;
    buf[17 + i * 2] = (pos >> 8) & 0xff;
    buf[pos] = steps.length & 0xff;
    buf[pos + 1] = (steps.length >> 8) & 0xff;
    pos += 4;
    for (const step of steps) {
      assertByte(step.usage, "EVision macro key usage");
      const ms = Math.max(5, Math.min(0x7fff, Math.round(step.delayMs)));
      buf[pos] = ((ms >> 8) & 0x7f) | (step.down ? 0x80 : 0x00);
      buf[pos + 1] = ms & 0xff;
      buf[pos + 2] = step.usage;
      buf[pos + 3] = 0;
      pos += 4;
    }
  }
  return buf;
}

// ---------------------------------------------------------------------------
// EVision V1 (OpenRGB EVisionKeyboardController.cpp)
// ---------------------------------------------------------------------------

export function encodeEvisionV1Begin(): Uint8Array {
  const buf = new Uint8Array(EVISION_PACKET_BYTES);
  buf[0] = EVISION_REPORT_ID;
  buf[1] = EVISION_V1_CMD.begin;
  buf[3] = EVISION_V1_CMD.begin;
  return buf;
}

export function encodeEvisionV1End(): Uint8Array {
  const buf = new Uint8Array(EVISION_PACKET_BYTES);
  buf[0] = EVISION_REPORT_ID;
  buf[1] = EVISION_V1_CMD.end;
  buf[3] = EVISION_V1_CMD.end;
  return buf;
}

export function encodeEvisionV1ModeEx(settings: EvisionV2LightingSettings): Uint8Array {
  assertByte(settings.mode, "EVision V1 mode");
  assertRange(settings.brightness, 0, 4, "EVision V1 brightness");
  assertRange(settings.speed, 0, 4, "EVision V1 speed");
  assertByte(settings.direction, "EVision V1 direction");
  assertByte(settings.r, "Red");
  assertByte(settings.g, "Green");
  assertByte(settings.b, "Blue");

  // EVision V1 speed on wire: 5 = slowest .. 0 = fastest (OpenRGB SendKeyboardModeEx)
  const wireSpeed = 5 - settings.speed;
  const param = new Uint8Array([
    settings.mode,
    settings.brightness,
    wireSpeed,
    settings.direction,
    settings.rainbow ? 1 : 0,
    settings.r,
    settings.g,
    settings.b,
  ]);
  return encodeEvisionPacket(EVISION_V1_CMD.setParameter, param.length, 0, param);
}

export function encodeEvisionV1CustomColorPackets(colorBytes: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  for (let offset = 0; offset < colorBytes.length; offset += EVISION_V1_MAX_CHUNK) {
    const chunk = colorBytes.subarray(offset, offset + EVISION_V1_MAX_CHUNK);
    out.push(encodeEvisionPacket(EVISION_V1_CMD.writeCustomColor, chunk.length, offset, chunk));
  }
  return out;
}
