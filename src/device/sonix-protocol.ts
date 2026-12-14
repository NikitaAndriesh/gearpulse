/**
 * Experimental Sonix (VID 0x0C45) keyboard protocol encoders & PID table.
 *
 * Clean-room TypeScript implementation ported from compatible open-source projects:
 * - ak820-rs (`deddroid/ak820-rs`, MIT):
 *   src/protocol.rs, src/lighting.rs, src/macros.rs, src/device.rs, docs/PROTOCOL.md.
 * - ajazz-ak820-pro (`fpb/ajazz-ak820-pro`, GPL-2.0-or-later):
 *   protocol documentation reference for 0x0C45:0x8009 / 0x800A.
 *
 * UNTESTED ON HARDWARE. Verify HID usage page (0xFF13 wired / 0xFF60 RF) and
 * report sizes (64B feature wired / 32B IO RF) before writing anything.
 * Note: Sonix PIDs running EVision 0xFF1C firmware (e.g. 0C45:5004..8520) are
 * handled by `evision-protocol.ts` and excluded here.
 */

export const SONIX_VENDOR_ID = 0x0c45;
export const SONIX_WIRED_CONFIG_USAGE_PAGE = 0xff13;
export const SONIX_WIRED_DATA_USAGE_PAGE = 0xff68;
export const SONIX_RF_USAGE_PAGE = 0xff60;
export const SONIX_REPORT_ID = 0x00;

export const SONIX_PACKET_BYTES = 64;
export const SONIX_TABLE_BYTES = 576;
export const SONIX_TABLE_SLOTS = 144;
export const SONIX_LIVE_BYTES = 512;
export const SONIX_MACRO_MAX_BYTES = 0x0e00; // 3584
export const SONIX_RF_FRAME_BYTES = 32;
export const SONIX_RF_CHUNK_BYTES = 28;

export type SonixTransportKind = "wired" | "receiver";

export interface SonixProduct {
  readonly vendorId: number;
  readonly productId: number;
  readonly name: string;
  readonly brand: string;
  readonly transport: SonixTransportKind;
  readonly supportsLighting: boolean;
  readonly supportsPerKeyRgb: boolean;
  readonly supportsSystem: boolean;
  readonly supportsRemap: boolean;
  readonly supportsMacros: boolean;
  readonly supportsBattery: boolean;
}

export const SONIX_PRODUCTS: readonly SonixProduct[] = [
  {
    vendorId: SONIX_VENDOR_ID,
    productId: 0x8009,
    name: "Ajazz AK820 Pro (Wired)",
    brand: "Ajazz",
    transport: "wired",
    supportsLighting: true,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: true,
    supportsMacros: true,
    supportsBattery: false,
  },
  {
    vendorId: SONIX_VENDOR_ID,
    productId: 0x800a,
    name: "Ajazz AK820 Pro rev B (Wired)",
    brand: "Ajazz",
    transport: "wired",
    supportsLighting: true,
    supportsPerKeyRgb: true,
    supportsSystem: true,
    supportsRemap: true,
    supportsMacros: true,
    supportsBattery: false,
  },
  {
    vendorId: SONIX_VENDOR_ID,
    productId: 0xfdfd,
    name: "Ajazz AK820 Pro (2.4 GHz Receiver)",
    brand: "Ajazz",
    transport: "receiver",
    supportsLighting: true,
    supportsPerKeyRgb: false,
    supportsSystem: true,
    supportsRemap: true,
    supportsMacros: true,
    supportsBattery: true,
  },
];

export const SONIX_CMD = {
  begin: 0x18,
  commit: 0x02,
  save: 0xf0,
  lighting: 0x13,
  keymap: 0x11,
  keymapFn: 0x27,
  macroErase: 0x19,
  macroData: 0x15,
  system: 0x17,
  keyColors: 0x23,
  liveColors: 0x20,
  clock: 0x28,
  screen: 0x72,
} as const;

export const SONIX_RF = {
  lighting: 0x05,
  system: 0x07,
  macros: 0x09,
  music: 0x0b,
  clock: 0x0c,
  keymap: 0x10,
  keymapFn: 0x12,
  battery: 0x20,
} as const;

export interface SonixModeDef {
  readonly id: number;
  readonly name: string;
  readonly hasBrightness: boolean;
  readonly hasSpeed: boolean;
  readonly hasColor: boolean;
  readonly directionAxis: "horizontal" | "vertical" | null;
}

export const SONIX_MODES: readonly SonixModeDef[] = [
  { id: 0x00, name: "Off", hasBrightness: false, hasSpeed: false, hasColor: false, directionAxis: null },
  { id: 0x01, name: "Static", hasBrightness: true, hasSpeed: false, hasColor: true, directionAxis: null },
  { id: 0x02, name: "Single On", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x03, name: "Single Off", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x04, name: "Glittering", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x05, name: "Falling", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x06, name: "Colourful", hasBrightness: true, hasSpeed: true, hasColor: false, directionAxis: null },
  { id: 0x07, name: "Breath", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x08, name: "Spectrum", hasBrightness: true, hasSpeed: true, hasColor: false, directionAxis: null },
  { id: 0x09, name: "Outward", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x0a, name: "Scrolling", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: "vertical" },
  { id: 0x0b, name: "Rolling", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: "horizontal" },
  { id: 0x0c, name: "Rotating", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: "horizontal" },
  { id: 0x0d, name: "Explode", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x0e, name: "Launch", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x0f, name: "Ripples", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x10, name: "Flowing", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: "horizontal" },
  { id: 0x11, name: "Pulsating", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x12, name: "Tilt", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: "horizontal" },
  { id: 0x13, name: "Shuttle", hasBrightness: true, hasSpeed: true, hasColor: true, directionAxis: null },
  { id: 0x80, name: "Custom (Per-Key)", hasBrightness: true, hasSpeed: false, hasColor: false, directionAxis: null },
];

export interface SonixDescriptorMatch {
  readonly product: SonixProduct;
  readonly usagePage: number;
  readonly usage: number;
  readonly reportBytes: number;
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

export function sonixProductFor(vendorId: number, productId: number): SonixProduct | undefined {
  if (vendorId !== SONIX_VENDOR_ID) return undefined;
  return SONIX_PRODUCTS.find((entry) => entry.vendorId === vendorId && entry.productId === productId);
}

/**
 * Read-only HID descriptor check: verifies VID/PID, usage page (0xFF13 wired or
 * 0xFF60 2.4G RF), and declared report lengths (64B feature or 32B I/O).
 */
export function verifySonixDescriptor(device: Pick<HIDDevice, "vendorId" | "productId" | "collections">): SonixDescriptorMatch | null {
  const product = sonixProductFor(device.vendorId, device.productId);
  if (!product) return null;

  for (const col of flattenCollections(device.collections)) {
    if (product.transport === "wired" && col.usagePage === SONIX_WIRED_CONFIG_USAGE_PAGE) {
      const featLen = reportByteLength(col.featureReports, SONIX_REPORT_ID);
      if (featLen === SONIX_PACKET_BYTES) {
        return { product, usagePage: col.usagePage, usage: col.usage, reportBytes: featLen };
      }
    }
    if (product.transport === "receiver" && col.usagePage === SONIX_RF_USAGE_PAGE) {
      const outLen = reportByteLength(col.outputReports, SONIX_REPORT_ID);
      const inLen = reportByteLength(col.inputReports, SONIX_REPORT_ID);
      if (outLen === SONIX_RF_FRAME_BYTES && inLen === SONIX_RF_FRAME_BYTES) {
        return { product, usagePage: col.usagePage, usage: col.usage, reportBytes: outLen };
      }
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

export function sonixControlPacket(command: number, arg = 0, count = 0): Uint8Array {
  assertByte(command, "Sonix command");
  assertByte(arg, "Sonix arg");
  assertRange(count, 0, 0xffff, "Sonix count");
  const pkt = new Uint8Array(SONIX_PACKET_BYTES);
  pkt[0] = 0x04;
  pkt[1] = command;
  pkt[2] = arg;
  pkt[8] = count & 0xff;
  pkt[9] = (count >> 8) & 0xff;
  return pkt;
}

export function sonixSum16(data: Uint8Array): number {
  let sum = 0;
  for (let i = 0; i < data.length; i++) {
    sum = (sum + data[i]!) & 0xffff;
  }
  return sum;
}

/**
 * Extracts the 16-bit LE checksum from a COMMIT reply.
 * Handles both 65-byte hidapi-prefixed replies (`[4]`..`[5]` after report ID -> indices `[5]`..`[6]`)
 * and 64-byte WebHID-stripped replies (`[4]`..`[5]`).
 */
export function decodeSonixCommitSum(reply: Uint8Array): number | null {
  if (reply.length === SONIX_PACKET_BYTES + 1) {
    return reply[5]! | (reply[6]! << 8);
  }
  if (reply.length === SONIX_PACKET_BYTES) {
    return reply[4]! | (reply[5]! << 8);
  }
  return null;
}

export function splitSonixPackets(data: Uint8Array): Uint8Array[] {
  const out: Uint8Array[] = [];
  for (let i = 0; i < data.length; i += SONIX_PACKET_BYTES) {
    const pkt = new Uint8Array(SONIX_PACKET_BYTES);
    pkt.set(data.subarray(i, i + SONIX_PACKET_BYTES));
    out.push(pkt);
  }
  return out;
}

export interface SonixLightingSettings {
  mode: number;
  r: number;
  g: number;
  b: number;
  rainbow: boolean;
  brightness: number; // 0..5
  speed: number; // 0..5
  /** 0 = right/down, 1 = left/up */
  direction: 0 | 1;
}

export function encodeSonixLightingPacket(settings: SonixLightingSettings): Uint8Array {
  const modeDef = SONIX_MODES.find((m) => m.id === settings.mode);
  if (!modeDef) throw new RangeError(`Unsupported Sonix lighting mode 0x${settings.mode.toString(16)}.`);
  assertByte(settings.r, "Red");
  assertByte(settings.g, "Green");
  assertByte(settings.b, "Blue");
  assertRange(settings.brightness, 0, 5, "Sonix brightness");
  assertRange(settings.speed, 0, 5, "Sonix speed");

  const pkt = new Uint8Array(SONIX_PACKET_BYTES);
  pkt[0] = settings.mode;
  if (settings.mode !== 0x00) {
    pkt[1] = settings.r;
    pkt[2] = settings.g;
    pkt[3] = settings.b;
    pkt[8] = settings.rainbow ? 1 : 0;
    pkt[9] = settings.brightness;
    pkt[10] = modeDef.hasSpeed ? settings.speed : 0;
    pkt[11] = modeDef.directionAxis ? settings.direction : 0;
  }
  pkt[14] = 0xaa;
  pkt[15] = 0x55;
  return pkt;
}

export interface SonixSystemSettings {
  blockWin: boolean;
  blockAltF4: boolean;
  blockAltTab: boolean;
  fnToggle: boolean;
  /** 0 = never, 1 = 1 min, 2 = 5 min, 3 = 30 min */
  sleep: number;
  /** Debounce level 1 (fast) .. 5 (slow) */
  response: number;
}

export function encodeSonixSystemPacket(settings: SonixSystemSettings): Uint8Array {
  assertRange(settings.sleep, 0, 3, "Sonix sleep preset");
  assertRange(settings.response, 1, 5, "Sonix debounce response");
  const pkt = new Uint8Array(SONIX_PACKET_BYTES);
  pkt[1] = 0x01;
  pkt[2] = settings.blockWin ? 1 : 0;
  pkt[3] = settings.blockAltF4 ? 1 : 0;
  pkt[4] = settings.blockAltTab ? 1 : 0;
  pkt[5] = settings.fnToggle ? 1 : 0;
  pkt[6] = settings.sleep;
  pkt[8] = settings.response;
  pkt[62] = 0xaa;
  pkt[63] = 0x55;
  return pkt;
}

export function encodeSonixTable(entries: ReadonlyArray<{ slot: number; bytes: readonly [number, number, number, number] }>): Uint8Array {
  const table = new Uint8Array(SONIX_TABLE_BYTES);
  for (const entry of entries) {
    assertRange(entry.slot, 0, SONIX_TABLE_SLOTS - 1, "Sonix table slot");
    const i = entry.slot * 4;
    if (i + 4 <= SONIX_TABLE_BYTES - 2) {
      table[i] = entry.bytes[0] & 0xff;
      table[i + 1] = entry.bytes[1] & 0xff;
      table[i + 2] = entry.bytes[2] & 0xff;
      table[i + 3] = entry.bytes[3] & 0xff;
    }
  }
  table[SONIX_TABLE_BYTES - 2] = 0xaa;
  table[SONIX_TABLE_BYTES - 1] = 0x55;
  return table;
}

export interface SonixPerKeyColor {
  slot: number;
  r: number;
  g: number;
  b: number;
}

export function encodeSonixPerKeyTable(colors: readonly SonixPerKeyColor[]): Uint8Array {
  return encodeSonixTable(colors.map((c) => {
    assertByte(c.r, "Red");
    assertByte(c.g, "Green");
    assertByte(c.b, "Blue");
    return { slot: c.slot, bytes: [c.slot, c.r, c.g, c.b] as const };
  }));
}

export function encodeSonixLiveFrame(colors: readonly SonixPerKeyColor[]): Uint8Array {
  const frame = new Uint8Array(SONIX_LIVE_BYTES);
  const count = Math.min(colors.length, 128);
  for (let i = 0; i < count; i++) {
    const c = colors[i]!;
    assertRange(c.slot, 0, 255, "Live color slot");
    assertByte(c.r, "Red");
    assertByte(c.g, "Green");
    assertByte(c.b, "Blue");
    const off = i * 4;
    frame[off] = c.slot;
    frame[off + 1] = c.r;
    frame[off + 2] = c.g;
    frame[off + 3] = c.b;
  }
  return frame;
}

export type SonixKeyBinding =
  | { kind: "default" }
  | { kind: "key"; mods: number; usage: number }
  | { kind: "consumer"; usage: number }
  | { kind: "mouse"; button: number }
  | { kind: "wheel"; direction: "up" | "down" }
  | { kind: "macro"; id: number; mode: 0 | 1 | 2 | 3 | 4; count: number };

export function encodeSonixKeyBinding(binding: SonixKeyBinding): readonly [number, number, number, number] {
  switch (binding.kind) {
    case "default":
      return [0x00, 0x00, 0x00, 0x00];
    case "key":
      assertByte(binding.mods, "Key mods");
      assertByte(binding.usage, "Key usage");
      return [0x02, binding.mods, binding.usage, 0x00];
    case "consumer":
      assertRange(binding.usage, 0, 0xffff, "Consumer usage");
      return [0x03, binding.usage & 0xff, (binding.usage >> 8) & 0xff, 0x00];
    case "mouse":
      assertByte(binding.button, "Mouse button");
      return [0x01, 0x01, binding.button, 0x00];
    case "wheel":
      return [0x01, 0x03, binding.direction === "up" ? 0x01 : 0xff, 0x00];
    case "macro":
      assertRange(binding.id, 0, 99, "Macro id");
      assertByte(binding.count, "Macro count");
      return [0x06, binding.id, binding.mode, binding.count];
  }
}

export function encodeSonixKeymapTable(entries: ReadonlyArray<{ slot: number; binding: SonixKeyBinding }>): Uint8Array {
  return encodeSonixTable(entries.map((e) => ({
    slot: e.slot,
    bytes: encodeSonixKeyBinding(e.binding),
  })));
}

export type SonixMacroEvent =
  | { kind: "keyDown"; usage: number }
  | { kind: "keyUp"; usage: number }
  | { kind: "delay"; ms: number }
  | { kind: "mouseDown"; button: number }
  | { kind: "mouseUp"; button: number };

export function encodeSonixMacroEvent(event: SonixMacroEvent): readonly [number, number, number, number] {
  switch (event.kind) {
    case "keyDown":
      assertByte(event.usage, "Macro key usage");
      return [0x00, 0x00, event.usage, 0xb0];
    case "keyUp":
      assertByte(event.usage, "Macro key usage");
      return [0x00, 0x00, event.usage, 0x30];
    case "delay":
      assertRange(event.ms, 0, 0xffff, "Macro delay ms");
      return [event.ms & 0xff, (event.ms >> 8) & 0xff, 0x00, 0x50];
    case "mouseDown":
      assertByte(event.button, "Macro mouse button");
      return [0x00, 0x00, event.button, 0x90];
    case "mouseUp":
      assertByte(event.button, "Macro mouse button");
      return [0x00, 0x00, event.button, 0x10];
  }
}

/**
 * Encodes Sonix macro block matching `ak820-rs/src/macros.rs` & `docs/PROTOCOL.md`:
 * - `0..399`: 100 entries × 4B (LE offset of macro i in bytes 0..1)
 * - `400..`: per macro `[countLo, countHi, 0,0,0,0,0,0, ...4B events]`
 * - padded to multiple of `align` (64 wired / 28 RF), ending with `AA 55`
 */
export function encodeSonixMacroBlock(
  macros: readonly (readonly SonixMacroEvent[])[],
  align = SONIX_PACKET_BYTES,
): { block: Uint8Array; dataLength: number } {
  if (macros.length > 100) {
    throw new RangeError("Sonix supports at most 100 macros.");
  }
  const INDEX_BYTES = 400;
  let dataLen = INDEX_BYTES;
  for (const m of macros) {
    dataLen += 8 + m.length * 4;
  }
  const minTotal = dataLen + 2;
  const paddedLen = Math.ceil(minTotal / align) * align;
  if (paddedLen > SONIX_MACRO_MAX_BYTES) {
    throw new RangeError(`Sonix macro block (${paddedLen} bytes) exceeds 3584-byte limit.`);
  }
  const block = new Uint8Array(paddedLen);
  let cursor = INDEX_BYTES;
  for (let i = 0; i < macros.length; i++) {
    const events = macros[i]!;
    if (events.length === 0) continue;
    const idxOff = i * 4;
    block[idxOff] = cursor & 0xff;
    block[idxOff + 1] = (cursor >> 8) & 0xff;
    block[cursor] = events.length & 0xff;
    block[cursor + 1] = (events.length >> 8) & 0xff;
    cursor += 8;
    for (const ev of events) {
      const encoded = encodeSonixMacroEvent(ev);
      block[cursor] = encoded[0];
      block[cursor + 1] = encoded[1];
      block[cursor + 2] = encoded[2];
      block[cursor + 3] = encoded[3];
      cursor += 4;
    }
  }
  block[paddedLen - 2] = 0xaa;
  block[paddedLen - 1] = 0x55;
  return { block, dataLength: dataLen };
}

// ---------------------------------------------------------------------------
// 2.4 GHz Receiver framing (0x0C45:0xFDFD, 32-byte frames on 0xFF60)
// ---------------------------------------------------------------------------

export function encodeSonixRfShort(packet64: Uint8Array): Uint8Array {
  if (packet64.length < 14) throw new RangeError("Expected at least 14 bytes for rf_short.");
  const out = new Uint8Array(16);
  out.set(packet64.subarray(0, 14), 0);
  out[14] = 0xaa;
  out[15] = 0x55;
  return out;
}

export function encodeSonixRfFrames(order: number, data: Uint8Array, lastLenOverride?: number): Uint8Array[] {
  assertByte(order, "RF order");
  const frames: Uint8Array[] = [];
  const totalChunks = Math.max(1, Math.ceil(data.length / SONIX_RF_CHUNK_BYTES));
  for (let i = 0; i < totalChunks; i++) {
    const start = i * SONIX_RF_CHUNK_BYTES;
    const chunk = data.subarray(start, start + SONIX_RF_CHUNK_BYTES);
    const frame = new Uint8Array(SONIX_RF_FRAME_BYTES);
    frame[0] = order;
    frame[1] = (i === totalChunks - 1 && lastLenOverride !== undefined) ? (lastLenOverride & 0xff) : chunk.length;
    frame[2] = i & 0xff;
    frame.set(chunk, 3);
    let sum = 0;
    for (let j = 0; j < SONIX_RF_FRAME_BYTES - 1; j++) {
      sum = (sum + frame[j]!) & 0xff;
    }
    frame[SONIX_RF_FRAME_BYTES - 1] = sum;
    frames.push(frame);
  }
  return frames;
}

export function encodeSonixRfBatteryFrame(): Uint8Array {
  return encodeSonixRfFrames(SONIX_RF.battery, new Uint8Array([0]))[0]!;
}

export function decodeSonixRfBatteryReply(reply: Uint8Array): number | null {
  if (reply.length < 4) return null;
  if (reply[0] !== SONIX_RF.battery) return null;
  const pct = reply[3]!;
  return pct >= 1 && pct <= 100 ? pct : null;
}
