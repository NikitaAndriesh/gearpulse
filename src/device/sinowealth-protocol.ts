/**
 * Experimental Sinowealth (VID 0x258A) keyboard protocol encoders & PID table.
 *
 * Clean-room TypeScript implementation ported from compatible open-source projects:
 * - OpenRGB (`CalcProgrammer1/OpenRGB`, SPDX-License-Identifier: GPL-2.0-or-later):
 *   SinowealthControllerDetect.cpp, SinowealthKeyboard10cController,
 *   SinowealthKeyboard90Controller, SinowealthKeyboard16Controller.
 * - Rangoli (`rnayabed/rangoli`, GPL-3.0-or-later):
 *   src/keyboardconfiguratorcontroller.cpp, src/modemodel.h, keyboards-list.md.
 * - sinowisp (`karstx/sinowisp`, MIT):
 *   src/device_spec.rs (shared VID/PID catalog & reuse caveats).
 *
 * UNTESTED ON HARDWARE. Verify HID usage page and feature report sizes before
 * sending any packet; shared PIDs (0x010C, 0x0049, 0x002A, 0x0016) exist across
 * multiple OEMs and incompatible MCUs.
 */

export const SINOWEALTH_VENDOR_ID = 0x258a;
export const SINOWEALTH_USAGE_PAGE = 0xff00;
export const SINOWEALTH_ALT_USAGE_PAGE = 0x0001;
export const SINOWEALTH_ALT_USAGE = 0x0080;

export type SinowealthProtocolVariant = "rk" | "kbd10c" | "thor300" | "kbd16";

export interface SinowealthProduct {
  readonly vendorId: number;
  readonly productId: number;
  readonly name: string;
  readonly brand: string;
  readonly variant: SinowealthProtocolVariant;
  /** True when multiple unrelated boards/MCUs share this VID:PID. */
  readonly ambiguousPid: boolean;
  readonly supportsModes: boolean;
  readonly supportsPerKeyRgb: boolean;
  readonly supportsRemap: boolean;
}

export interface Sinowealth10cModel {
  readonly modelId: number;
  readonly name: string;
  readonly brand: string;
  readonly maxLeds: number;
}

/** OpenRGB `SinowealthKeyboard10cDevices.cpp` model IDs returned at response[13]. */
export const SINOWEALTH_10C_MODELS: readonly Sinowealth10cModel[] = [
  { modelId: 0x0b, name: "AULA F87 Pro", brand: "AULA", maxLeds: 87 },
  { modelId: 0xa4, name: "AULA F99", brand: "AULA", maxLeds: 99 },
  { modelId: 0xcd, name: "AULA F75", brand: "AULA", maxLeds: 81 },
  { modelId: 0xa3, name: "LEOBOG Hi75C Pro", brand: "LEOBOG", maxLeds: 81 },
  { modelId: 0xbe, name: "Kreo Swarm", brand: "Kreo", maxLeds: 81 },
  { modelId: 0x20, name: "Redragon K686 Eisa Pro", brand: "Redragon", maxLeds: 98 },
  { modelId: 0x05, name: "Redragon K686 Eisa Pro (rev B)", brand: "Redragon", maxLeds: 98 },
];

const rk = (productId: number, name: string, ambiguousPid = false): SinowealthProduct => ({
  vendorId: SINOWEALTH_VENDOR_ID,
  productId,
  name,
  brand: "Royal Kludge",
  variant: "rk",
  ambiguousPid,
  supportsModes: true,
  supportsPerKeyRgb: true,
  supportsRemap: true,
});

/**
 * Known Sinowealth 0x258A keyboard PIDs from Rangoli (`keyboards-list.md`),
 * OpenRGB (`SinowealthControllerDetect.cpp`), and `sinowisp` (`device_spec.rs`).
 */
export const SINOWEALTH_PRODUCTS: readonly SinowealthProduct[] = [
  // OpenRGB SinowealthKeyboard10c (shared PID 0x010C — requires read-only 0x82 probe)
  {
    vendorId: SINOWEALTH_VENDOR_ID,
    productId: 0x010c,
    name: "Sinowealth 010C Keyboard (AULA / LEOBOG / Kreo / Redragon)",
    brand: "Sinowealth OEM",
    variant: "kbd10c",
    ambiguousPid: true,
    supportsModes: false,
    supportsPerKeyRgb: true,
    supportsRemap: false,
  },
  // OpenRGB SinowealthKeyboard90 (Genesis Thor 300 RGB)
  {
    vendorId: SINOWEALTH_VENDOR_ID,
    productId: 0x0090,
    name: "Genesis Thor 300 RGB",
    brand: "Genesis",
    variant: "thor300",
    ambiguousPid: true,
    supportsModes: true,
    supportsPerKeyRgb: true,
    supportsRemap: false,
  },
  // OpenRGB SinowealthKeyboard16 (ZUOYA X51 / CIY X77) — disabled by default in OpenRGB unless 1032B descriptor matches
  {
    vendorId: SINOWEALTH_VENDOR_ID,
    productId: 0x0016,
    name: "Sinowealth 0016 Keyboard (ZUOYA X51 / CIY X77)",
    brand: "Sinowealth OEM",
    variant: "kbd16",
    ambiguousPid: true,
    supportsModes: false,
    supportsPerKeyRgb: false,
    supportsRemap: false,
  },
  // Rangoli confirmed & supported Royal Kludge 0x258A PIDs
  rk(0x002a, "RK100 / E-Yooso Z11 (Sinowealth)", true),
  rk(0x0048, "RK68 Plus"),
  rk(0x0049, "RK-G68 / Shared 0049 (Sinowealth)", true),
  rk(0x004a, "RK61 RGB Wired"),
  rk(0x004b, "RK100 RGB Wireless"),
  rk(0x004c, "RK87 RGB"),
  rk(0x004d, "RK71 RGB Wired"),
  rk(0x004e, "RK71"),
  rk(0x004f, "G87 RGB Wired"),
  rk(0x0052, "RK837"),
  rk(0x0053, "RK960"),
  rk(0x0054, "RK987 Single Color"),
  rk(0x0055, "RK61 (rev B)"),
  rk(0x0056, "RK100 RGB"),
  rk(0x0058, "RK SINK104"),
  rk(0x005a, "RK71 RGB"),
  rk(0x005b, "RK987 RGB"),
  rk(0x005c, "RK-G68 RGB UK"),
  rk(0x005d, "RK857"),
  rk(0x005e, "RK68 RGB Dual Mode"),
  rk(0x0060, "RK61"),
  rk(0x0064, "RK68 RGB Wired"),
  rk(0x0066, "RK61 ISO"),
  rk(0x0067, "RK100 Pro"),
  rk(0x0068, "RK987 RGB Wired"),
  rk(0x0069, "RK71 RGB Wireless"),
  rk(0x006a, "RK71 Dual Mode"),
  rk(0x006b, "RK87 (882)"),
  rk(0x006f, "RK68 Plus (rev B)"),
  rk(0x0070, "RK98 RGB"),
  rk(0x0074, "RK87 (882) Wired"),
  rk(0x0075, "G68 RGB ISO"),
  rk(0x0078, "RK87"),
  rk(0x0079, "RK68 Pro"),
  rk(0x007a, "RK61 RGB Dual Mode"),
  rk(0x007b, "RK896"),
  rk(0x007c, "RK87T RGB Wired"),
  rk(0x007d, "G87 RGB Wired (rev B)"),
  rk(0x0089, "RK96 RGB"),
  rk(0x008b, "RK68 Dual Mode"),
  rk(0x008c, "RK61 RGB ISO Wired"),
  rk(0x008e, "RK68 Switch"),
  rk(0x008f, "RK920 RGB"),
  rk(0x009c, "RK89 RGB"),
  rk(0x009e, "RK92 RGB N"),
  rk(0x00a2, "RK68 RGB Wired"),
  rk(0x00a4, "RK96"),
  rk(0x00a5, "RK71 RGB N"),
  rk(0x00a6, "RK932"),
  rk(0x00aa, "RK750-100 RGB"),
  rk(0x00b3, "RK98 Wired 100K RGB"),
  rk(0x00b5, "RK71 RGB N BT"),
  rk(0x00b8, "RK61 Dual Mode"),
  rk(0x00c0, "RK857 Single"),
  rk(0x00c1, "RK98-100K RGB N"),
  rk(0x00c3, "K87 RGB N"),
  rk(0x00c4, "RK87 RGB N Wired"),
  rk(0x00c6, "RK858 (61)"),
  rk(0x00c7, "RK61 (SH68F90)", true),
  rk(0x00c8, "RK84 N RGB"),
  rk(0x00c9, "RK61 N RGB Dual Mode"),
  rk(0x00cd, "RK89"),
  rk(0x00d6, "RK838 RGB"),
  rk(0x00d8, "RK98 Wired 100K N RGB"),
  rk(0x00da, "RK61 Plus RGB N"),
  rk(0x00de, "RK883 RGB N Wired"),
  rk(0x00e0, "RK100 RGB N"),
  rk(0x00e1, "RK61 RGB N"),
  rk(0x00e7, "RKG68 RGB N"),
  rk(0x00ea, "RK71 RGB N Wired"),
  rk(0x00ec, "RK61 RGB N ISO"),
  rk(0x00ed, "RK61 N RGB Dual Mode (rev B)"),
  rk(0x00ef, "RK-H87 RGB"),
  rk(0x00f3, "RK84 Pro N RGB"),
  rk(0x00f4, "RK84 RGB ISO"),
  rk(0x00f6, "RK-R87 RGB Wired"),
  rk(0x00f7, "RK-R87 Wired"),
  rk(0x00f8, "RK61 Plus RGB"),
  rk(0x00f9, "RK987 RGB N"),
  rk(0x00ff, "RK68 RGB N Dual Mode"),
  rk(0x0103, "RK68 N ISO Bluetooth"),
  rk(0x010a, "RK68 RGB N Wired"),
  rk(0x010d, "RK84 RGB N Wired"),
  rk(0x01ff, "RK987 RGB 2.4G N"),
];

export interface SinowealthModeDef {
  readonly id: number;
  readonly name: string;
}

/** Rangoli `ModeModel::RGBModes` (1..21). */
export const RK_RGB_MODES: readonly SinowealthModeDef[] = [
  { id: 1, name: "Neon Stream" },
  { id: 2, name: "Ripples Shining" },
  { id: 3, name: "Rotating Windmill" },
  { id: 4, name: "Sine Wave" },
  { id: 5, name: "Rainbow Roulette" },
  { id: 6, name: "Stars Twinkle" },
  { id: 7, name: "Layer Upon Layer" },
  { id: 8, name: "Rich And Honored" },
  { id: 9, name: "Marquee Effect" },
  { id: 10, name: "Rotating Storm" },
  { id: 11, name: "Serpentine Horse Race" },
  { id: 12, name: "Retro Snake" },
  { id: 13, name: "Diagonal Transformation" },
  { id: 14, name: "Custom" },
  { id: 15, name: "Ambilight" },
  { id: 16, name: "Streamer" },
  { id: 17, name: "Steady" },
  { id: 18, name: "Breathing" },
  { id: 19, name: "Neon" },
  { id: 20, name: "Shadow Disappear" },
  { id: 21, name: "Flash Away" },
];

/** OpenRGB `SinowealthKeyboard90Controller.h` (`thor300`) modes (0x00..0x13). */
export const THOR300_MODES: readonly SinowealthModeDef[] = [
  { id: 0x00, name: "Prismo" },
  { id: 0x01, name: "Breathing" },
  { id: 0x02, name: "Wave 1" },
  { id: 0x03, name: "Flowers Blossom" },
  { id: 0x04, name: "Rainbow" },
  { id: 0x05, name: "Wave 2" },
  { id: 0x06, name: "CW Rotation" },
  { id: 0x07, name: "Wave 3" },
  { id: 0x08, name: "Response" },
  { id: 0x09, name: "CCW Rotation" },
  { id: 0x0a, name: "Snake" },
  { id: 0x0b, name: "Wave 4" },
  { id: 0x0c, name: "Tornado" },
  { id: 0x0d, name: "Neon" },
  { id: 0x0e, name: "Twinkling" },
  { id: 0x0f, name: "Response Single" },
  { id: 0x10, name: "Static" },
  { id: 0x11, name: "Raindrops" },
  { id: 0x12, name: "Wave 5" },
  { id: 0x13, name: "Custom" },
];

export const THOR300_COLORS: readonly SinowealthModeDef[] = [
  { id: 0x00, name: "Red" },
  { id: 0x01, name: "Green" },
  { id: 0x02, name: "Blue" },
  { id: 0x03, name: "Yellow" },
  { id: 0x04, name: "Violet" },
  { id: 0x05, name: "Cyan" },
  { id: 0x06, name: "White" },
  { id: 0x07, name: "Rainbow" },
];

export interface SinowealthDescriptorMatch {
  readonly product: SinowealthProduct;
  readonly usagePage: number;
  readonly usage: number;
  readonly reportId: number;
  readonly payloadBytes: number;
}

function reportByteLength(reports: readonly HIDReportInfo[] | undefined, reportId: number): number | null {
  if (!reports) return null;
  const entry = reports.find((r) => (r.reportId ?? 0) === reportId);
  if (!entry) return null;
  if (!entry.items || entry.items.length === 0) return null;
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

export function sinowealthProductFor(vendorId: number, productId: number): SinowealthProduct | undefined {
  if (vendorId !== SINOWEALTH_VENDOR_ID) return undefined;
  return SINOWEALTH_PRODUCTS.find((entry) => entry.vendorId === vendorId && entry.productId === productId);
}

/**
 * Read-only HID descriptor check: verifies VID/PID, usage page, feature report ID,
 * and declared payload byte length before any command is ever sent.
 */
export function verifySinowealthDescriptor(device: Pick<HIDDevice, "vendorId" | "productId" | "collections">): SinowealthDescriptorMatch | null {
  const product = sinowealthProductFor(device.vendorId, device.productId);
  if (!product) return null;

  const cols = flattenCollections(device.collections);
  for (const col of cols) {
    if (product.variant === "kbd10c") {
      if (col.usagePage === SINOWEALTH_USAGE_PAGE && col.usage === 1) {
        const len = reportByteLength(col.featureReports, 0x06);
        if (len === 519 || len === 520) {
          return { product, usagePage: col.usagePage, usage: col.usage, reportId: 0x06, payloadBytes: len };
        }
      }
    } else if (product.variant === "thor300") {
      if (col.usagePage === SINOWEALTH_USAGE_PAGE && col.usage === 1) {
        const len = reportByteLength(col.featureReports, 0x0a);
        if (len === 7 || len === 8) {
          return { product, usagePage: col.usagePage, usage: col.usage, reportId: 0x0a, payloadBytes: len };
        }
      }
    } else if (product.variant === "rk") {
      const isVendor = col.usagePage === SINOWEALTH_USAGE_PAGE;
      const isAlt = col.usagePage === SINOWEALTH_ALT_USAGE_PAGE && col.usage === SINOWEALTH_ALT_USAGE;
      if (isVendor || isAlt) {
        const len = reportByteLength(col.featureReports, 0x0a);
        if (len === 64 || len === 65) {
          return { product, usagePage: col.usagePage, usage: col.usage, reportId: 0x0a, payloadBytes: len };
        }
      }
    } else if (product.variant === "kbd16") {
      if (col.usagePage === SINOWEALTH_USAGE_PAGE) {
        const len6 = reportByteLength(col.featureReports, 0x06);
        const len5 = reportByteLength(col.featureReports, 0x05);
        if ((len6 === 1031 || len6 === 1032) && (len5 === 5 || len5 === 6)) {
          return { product, usagePage: col.usagePage, usage: col.usage, reportId: 0x06, payloadBytes: len6 };
        }
      }
    }
  }
  return null;
}

/** Splits an hidapi-style report `[reportId, ...payload]` for WebHID `sendFeatureReport`. */
export function toWebHidFeatureReport(report: Uint8Array): { reportId: number; payload: Uint8Array } {
  return { reportId: report[0]!, payload: report.subarray(1) };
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

// ---------------------------------------------------------------------------
// Rangoli (Royal Kludge 0x258A) — 65-byte Feature Reports (Report ID 0x0A)
// ---------------------------------------------------------------------------

export const RK_REPORT_ID = 0x0a;
export const RK_REPORT_BYTES = 65;
export const RK_CUSTOM_LIGHT_BUFFERS = 7;
export const RK_KEYMAP_BUFFERS = 9;

export interface RkLightingSettings {
  mode: number;
  brightness: number; // 0..5
  speed: number; // 1..5
  r: number;
  g: number;
  b: number;
  randomColors: boolean;
  sleep?: number; // 0..5 (default 5)
}

/**
 * Matches Rangoli `KeyboardConfiguratorController::getStandardLightBuffer()`:
 * `[0]=0x0a, [1]=0x01, [2]=0x01, [3]=0x02, [4]=0x29, [5]=mode, [7]=speed, [8]=brightness, [9..11]=RGB, [12]=random, [13]=sleep`
 */
export function encodeRkLightingReport(settings: RkLightingSettings): Uint8Array {
  assertRange(settings.mode, 1, 21, "RK mode");
  assertRange(settings.brightness, 0, 5, "RK brightness");
  assertRange(settings.speed, 1, 5, "RK speed");
  assertByte(settings.r, "Red");
  assertByte(settings.g, "Green");
  assertByte(settings.b, "Blue");
  const sleep = settings.sleep ?? 5;
  assertRange(sleep, 0, 5, "RK sleep");

  const buf = new Uint8Array(RK_REPORT_BYTES);
  buf[0] = RK_REPORT_ID;
  buf[1] = 0x01;
  buf[2] = 0x01;
  buf[3] = 0x02;
  buf[4] = 0x29;
  buf[5] = settings.mode;
  buf[7] = settings.speed;
  buf[8] = settings.brightness;
  if (!settings.randomColors) {
    buf[9] = settings.r;
    buf[10] = settings.g;
    buf[11] = settings.b;
  }
  buf[12] = settings.randomColors ? 0x01 : 0x00;
  buf[13] = sleep;
  return buf;
}

export interface RkPerKeyRgbEntry {
  bufferIndex: number;
  r: number;
  g: number;
  b: number;
}

/**
 * Matches Rangoli `KeyboardConfiguratorController::saveToKeyboard()` custom RGB loop:
 * 7 × 65-byte reports, header `[0x0a, 7, i+1]` plus `[0x03, 0x7e, 0x01]` on packet 0.
 */
export function encodeRkPerKeyReports(entries: readonly RkPerKeyRgbEntry[]): Uint8Array[] {
  const maxSlot = Math.floor((RK_CUSTOM_LIGHT_BUFFERS * RK_REPORT_BYTES - 3) / 3);
  const full = new Uint8Array(RK_CUSTOM_LIGHT_BUFFERS * RK_REPORT_BYTES);
  for (const e of entries) {
    assertRange(e.bufferIndex, 0, maxSlot, "RK bufferIndex");
    assertByte(e.r, "Red");
    assertByte(e.g, "Green");
    assertByte(e.b, "Blue");
    const lbi = e.bufferIndex * 3;
    full[lbi] = e.r;
    full[lbi + 1] = e.g;
    full[lbi + 2] = e.b;
  }

  const packets: Uint8Array[] = [];
  let cursor = 0;
  for (let i = 0; i < RK_CUSTOM_LIGHT_BUFFERS; i++) {
    const pkt = new Uint8Array(RK_REPORT_BYTES);
    pkt[0] = RK_REPORT_ID;
    pkt[1] = RK_CUSTOM_LIGHT_BUFFERS;
    pkt[2] = i + 1;
    let start = 3;
    if (i === 0) {
      pkt[3] = 0x03;
      pkt[4] = 0x7e;
      pkt[5] = 0x01;
      start = 6;
    }
    for (let b = start; b < RK_REPORT_BYTES; b++) {
      pkt[b] = full[cursor++]!;
    }
    packets.push(pkt);
  }
  return packets;
}

export interface RkKeymapEntry {
  bufferIndex: number;
  /** Rangoli KeyCode::Code value (e.g. `0x0400` for A, `0x010000` for LCtrl, OR'd combos). */
  keyCode: number;
}

/**
 * Matches Rangoli `setBufferKey` + `saveToKeyboard()` keymap loop:
 * 9 × 65-byte reports, header `[0x0a, 9, i+1]` plus `[0x01, 0xf8]` on packet 0.
 */
export function encodeRkKeymapReports(entries: readonly RkKeymapEntry[]): Uint8Array[] {
  const maxSlot = Math.floor((RK_KEYMAP_BUFFERS * RK_REPORT_BYTES - 4) / 4);
  const full = new Uint8Array(RK_KEYMAP_BUFFERS * RK_REPORT_BYTES);
  for (const e of entries) {
    assertRange(e.bufferIndex, 0, maxSlot, "RK keymap bufferIndex");
    if (!Number.isInteger(e.keyCode) || e.keyCode < 0 || e.keyCode > 0xffffffff) {
      throw new RangeError("RK keyCode must be a 32-bit unsigned integer.");
    }
    const off = e.bufferIndex * 4;
    full[off] = (e.keyCode >>> 24) & 0xff;
    full[off + 1] = (e.keyCode >>> 16) & 0xff;
    full[off + 2] = (e.keyCode >>> 8) & 0xff;
    full[off + 3] = e.keyCode & 0xff;
  }

  const packets: Uint8Array[] = [];
  let cursor = 0;
  for (let i = 0; i < RK_KEYMAP_BUFFERS; i++) {
    const pkt = new Uint8Array(RK_REPORT_BYTES);
    pkt[0] = RK_REPORT_ID;
    pkt[1] = RK_KEYMAP_BUFFERS;
    pkt[2] = i + 1;
    let start = 3;
    if (i === 0) {
      pkt[3] = 0x01;
      pkt[4] = 0xf8;
      start = 5;
    }
    for (let b = start; b < RK_REPORT_BYTES; b++) {
      pkt[b] = full[cursor++]!;
    }
    packets.push(pkt);
  }
  return packets;
}

// ---------------------------------------------------------------------------
// OpenRGB Sinowealth 0x010C (AULA F75 / F99 / F87, LEOBOG Hi75C Pro, Redragon K686)
// ---------------------------------------------------------------------------

export const SINOWEALTH_10C_REPORT_ID = 0x06;
export const SINOWEALTH_10C_REPORT_BYTES = 520;

/** Matches OpenRGB `DetectSinowealthKeyboard10c`: `{0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06}`. */
export function encode10cProbeReport(): Uint8Array {
  const buf = new Uint8Array(SINOWEALTH_10C_REPORT_BYTES);
  buf[0] = SINOWEALTH_10C_REPORT_ID;
  buf[1] = 0x82;
  buf[2] = 0x01;
  buf[3] = 0x00;
  buf[4] = 0x01;
  buf[5] = 0x00;
  buf[6] = 0x06;
  return buf;
}

export function decode10cProbeResponse(raw: Uint8Array): { modelId: number; model: Sinowealth10cModel | null } {
  const offset = raw.length === SINOWEALTH_10C_REPORT_BYTES ? 13
    : raw.length === SINOWEALTH_10C_REPORT_BYTES - 1 ? 12
    : -1;
  if (offset < 0 || offset >= raw.length) {
    throw new Error(`Unexpected Sinowealth 010C probe response length (${raw.length} bytes).`);
  }
  const modelId = raw[offset]!;
  const model = SINOWEALTH_10C_MODELS.find((m) => m.modelId === modelId) ?? null;
  return { modelId, model };
}

/** Matches OpenRGB `SinowealthKeyboard10cController::SetLEDsDirect`: 520B report 0x06. */
export function encode10cDirectRgbReport(colors: ReadonlyArray<{ r: number; g: number; b: number }>): Uint8Array {
  const maxColors = Math.floor((SINOWEALTH_10C_REPORT_BYTES - 8) / 3);
  if (colors.length > maxColors) {
    throw new RangeError(`Sinowealth 010C supports at most ${maxColors} RGB entries.`);
  }
  const buf = new Uint8Array(SINOWEALTH_10C_REPORT_BYTES);
  buf[0] = SINOWEALTH_10C_REPORT_ID;
  buf[1] = 0x08;
  buf[4] = 0x01;
  buf[6] = 0x7a;
  buf[7] = 0x01;
  for (let i = 0; i < colors.length; i++) {
    const c = colors[i]!;
    assertByte(c.r, "Red");
    assertByte(c.g, "Green");
    assertByte(c.b, "Blue");
    const base = 0x08 + i * 3;
    buf[base] = c.r;
    buf[base + 1] = c.g;
    buf[base + 2] = c.b;
  }
  return buf;
}

// ---------------------------------------------------------------------------
// OpenRGB Sinowealth 0x0090 (Genesis Thor 300 RGB) — 8-byte Feature Reports
// ---------------------------------------------------------------------------

export const THOR300_REPORT_ID = 0x0a;
export const THOR300_REPORT_BYTES = 8;

export interface Thor300LightingSettings {
  mode: number; // 0x00..0x13
  brightness: number; // 0..4
  speed: number; // 0..4
  colorPreset: number; // 0..7
}

export function encodeThor300ModeReports(settings: Thor300LightingSettings): [Uint8Array, Uint8Array] {
  assertRange(settings.mode, 0, 0x13, "Thor 300 mode");
  assertRange(settings.brightness, 0, 4, "Thor 300 brightness");
  assertRange(settings.speed, 0, 4, "Thor 300 speed");
  assertRange(settings.colorPreset, 0, 7, "Thor 300 colorPreset");

  const wake = new Uint8Array(THOR300_REPORT_BYTES);
  wake[0] = THOR300_REPORT_ID;
  wake[1] = 0x03;
  wake[2] = 0x01;

  const set = new Uint8Array(THOR300_REPORT_BYTES);
  set[0] = THOR300_REPORT_ID;
  set[1] = 0x0a;
  set[2] = settings.mode;
  set[3] = settings.brightness;
  set[4] = settings.speed;
  set[5] = settings.colorPreset;
  return [wake, set];
}

export function encodeThor300SingleLedReport(keyIndex: number, r: number, g: number, b: number): Uint8Array {
  assertByte(keyIndex, "Thor 300 key index");
  assertByte(r, "Red");
  assertByte(g, "Green");
  assertByte(b, "Blue");
  const buf = new Uint8Array(THOR300_REPORT_BYTES);
  buf[0] = THOR300_REPORT_ID;
  buf[1] = 0x0c;
  buf[2] = 0x01;
  buf[3] = keyIndex;
  buf[4] = r;
  buf[5] = g;
  buf[6] = b;
  return buf;
}

export function encodeThor300CommitReport(): Uint8Array {
  return encodeThor300SingleLedReport(0x89, 0, 0, 0);
}
