import assert from "node:assert/strict";
import test from "node:test";
import {
  RK_CUSTOM_LIGHT_BUFFERS,
  RK_KEYMAP_BUFFERS,
  RK_REPORT_BYTES,
  SINOWEALTH_ALT_USAGE,
  SINOWEALTH_ALT_USAGE_PAGE,
  SINOWEALTH_USAGE_PAGE,
  SINOWEALTH_VENDOR_ID,
  decode10cProbeResponse,
  encode10cDirectRgbReport,
  encode10cProbeReport,
  encodeRkKeymapReports,
  encodeRkLightingReport,
  encodeRkPerKeyReports,
  encodeThor300CommitReport,
  encodeThor300ModeReports,
  encodeThor300SingleLedReport,
  toWebHidFeatureReport,
  verifySinowealthDescriptor,
} from "./sinowealth-protocol.ts";
import { SinowealthKeyboardClient } from "./sinowealth-keyboard.ts";

function fakeSinowealthDevice(options: {
  productId: number;
  usagePage?: number;
  usage?: number;
  reportId?: number;
  payloadBytes?: number;
  probeResponseModelId?: number;
  failProbe?: boolean;
}): HIDDevice & { sentFeatures: Array<{ reportId: number; data: Uint8Array }> } {
  const sentFeatures: Array<{ reportId: number; data: Uint8Array }> = [];
  const reportId = options.reportId ?? 0x0a;
  const payloadBytes = options.payloadBytes ?? 64;
  return {
    vendorId: SINOWEALTH_VENDOR_ID,
    productId: options.productId,
    productName: "Fake Sinowealth",
    opened: false,
    sentFeatures,
    collections: [{
      usagePage: options.usagePage ?? SINOWEALTH_USAGE_PAGE,
      usage: options.usage ?? 1,
      inputReports: [],
      outputReports: [],
      featureReports: [{ reportId, items: [{ reportSize: 8, reportCount: payloadBytes }] }],
      children: [],
    }],
    async open() { this.opened = true; },
    async close() { this.opened = false; },
    async sendFeatureReport(id: number, data: BufferSource) {
      const view = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      sentFeatures.push({ reportId: id, data: view.slice() });
    },
    async receiveFeatureReport(_id: number) {
      if (options.failProbe) throw new Error("probe timeout");
      const buf = new Uint8Array(519);
      buf[12] = options.probeResponseModelId ?? 0xcd; // AULA F75
      return new DataView(buf.buffer);
    },
  } as unknown as HIDDevice & { sentFeatures: Array<{ reportId: number; data: Uint8Array }> };
}

test("Sinowealth Rangoli lighting, per-key RGB, and keymap encoders match upstream Rangoli bytes", () => {
  // Matches Rangoli KeyboardConfiguratorController::getStandardLightBuffer()
  const light = encodeRkLightingReport({
    mode: 17, // Steady
    brightness: 5,
    speed: 3,
    r: 0x12,
    g: 0x34,
    b: 0x56,
    randomColors: false,
    sleep: 5,
  });
  assert.equal(light.length, RK_REPORT_BYTES);
  assert.deepEqual([...light.slice(0, 14)], [0x0a, 0x01, 0x01, 0x02, 0x29, 17, 0x00, 3, 5, 0x12, 0x34, 0x56, 0x00, 5]);
  assert.ok(light.slice(14).every((b) => b === 0));

  // Random color flag clears RGB bytes and sets byte 12 = 1
  const randomLight = encodeRkLightingReport({
    mode: 1,
    brightness: 4,
    speed: 2,
    r: 255,
    g: 255,
    b: 255,
    randomColors: true,
  });
  assert.deepEqual([...randomLight.slice(9, 14)], [0, 0, 0, 1, 5]);

  // Per-key RGB: 7 packets of 65B, packet 0 has [0x0a, 7, 1, 0x03, 0x7e, 0x01], slot 1 at lbi=3
  const perKey = encodeRkPerKeyReports([{ bufferIndex: 1, r: 0xaa, g: 0xbb, b: 0xcc }]);
  assert.equal(perKey.length, RK_CUSTOM_LIGHT_BUFFERS);
  assert.equal(perKey[0]!.length, RK_REPORT_BYTES);
  assert.deepEqual([...perKey[0]!.slice(0, 12)], [0x0a, 7, 1, 0x03, 0x7e, 0x01, 0, 0, 0, 0xaa, 0xbb, 0xcc]);
  assert.deepEqual([...perKey[1]!.slice(0, 3)], [0x0a, 7, 2]);

  // Keymap: 9 packets of 65B, packet 0 has [0x0a, 9, 1, 0x01, 0xf8], big-endian 32-bit keyCode at slot*4
  // bufferIndex 1 -> offset 4 -> packet 0 byte 5 + 4 = index 9; Key_A = 0x0400 + LCtrl = 0x010000 -> 0x00, 0x01, 0x04, 0x00
  const keymap = encodeRkKeymapReports([{ bufferIndex: 1, keyCode: 0x010400 }]);
  assert.equal(keymap.length, RK_KEYMAP_BUFFERS);
  assert.deepEqual([...keymap[0]!.slice(0, 13)], [0x0a, 9, 1, 0x01, 0xf8, 0, 0, 0, 0, 0x00, 0x01, 0x04, 0x00]);
  assert.deepEqual([...keymap[8]!.slice(0, 3)], [0x0a, 9, 9]);
});

test("Sinowealth 010C probe and direct RGB match OpenRGB SinowealthKeyboard10cController", () => {
  const probe = encode10cProbeReport();
  assert.equal(probe.length, 520);
  assert.deepEqual([...probe.slice(0, 8)], [0x06, 0x82, 0x01, 0x00, 0x01, 0x00, 0x06, 0x00]);

  const raw520 = new Uint8Array(520);
  raw520[13] = 0xa3; // LEOBOG Hi75C Pro
  assert.equal(decode10cProbeResponse(raw520).model?.name, "LEOBOG Hi75C Pro");

  const raw519 = new Uint8Array(519);
  raw519[12] = 0xcd; // AULA F75
  assert.equal(decode10cProbeResponse(raw519).model?.name, "AULA F75");

  const rgb = encode10cDirectRgbReport([{ r: 10, g: 20, b: 30 }, { r: 40, g: 50, b: 60 }]);
  assert.equal(rgb.length, 520);
  assert.deepEqual([...rgb.slice(0, 14)], [0x06, 0x08, 0x00, 0x00, 0x01, 0x00, 0x7a, 0x01, 10, 20, 30, 40, 50, 60]);
  assert.equal(toWebHidFeatureReport(rgb).reportId, 0x06);
  assert.equal(toWebHidFeatureReport(rgb).payload.length, 519);
});

test("Sinowealth 0090 Thor 300 encoders match OpenRGB SinowealthKeyboard90Controller", () => {
  const [wake, set] = encodeThor300ModeReports({ mode: 0x10, brightness: 4, speed: 2, colorPreset: 7 });
  assert.deepEqual([...wake], [0x0a, 0x03, 0x01, 0, 0, 0, 0, 0]);
  assert.deepEqual([...set], [0x0a, 0x0a, 0x10, 4, 2, 7, 0, 0]);
  const led = encodeThor300SingleLedReport(0x18, 0xff, 0x80, 0x01);
  assert.deepEqual([...led], [0x0a, 0x0c, 0x01, 0x18, 0xff, 0x80, 0x01, 0]);
  assert.deepEqual([...encodeThor300CommitReport()], [0x0a, 0x0c, 0x01, 0x89, 0, 0, 0, 0]);
});

test("Sinowealth read-only descriptor verification rejects mismatched usage pages, sizes, and 1A2C:4FE8", () => {
  // Never match unrelated keyboard (e.g. 1A2C:4FE8)
  assert.equal(verifySinowealthDescriptor({
    vendorId: 0x1a2c,
    productId: 0x4fe8,
    collections: [{ usagePage: 0xff00, usage: 1, inputReports: [], outputReports: [], featureReports: [{ reportId: 0x0a, items: [{ reportSize: 8, reportCount: 64 }] }], children: [] }],
  }), null);

  // RK accepts 0xFF00 with 64B report 0x0A, or 0x0001:0x0080 with 64B report 0x0A, rejects 7B Thor300 size
  assert.ok(verifySinowealthDescriptor(fakeSinowealthDevice({ productId: 0x004a, reportId: 0x0a, payloadBytes: 64 })));
  assert.ok(verifySinowealthDescriptor(fakeSinowealthDevice({
    productId: 0x004a,
    usagePage: SINOWEALTH_ALT_USAGE_PAGE,
    usage: SINOWEALTH_ALT_USAGE,
    reportId: 0x0a,
    payloadBytes: 64,
  })));
  assert.equal(verifySinowealthDescriptor(fakeSinowealthDevice({ productId: 0x004a, reportId: 0x0a, payloadBytes: 7 })), null);

  // 0x010C rejects 64B size (must be 519/520B report 0x06)
  assert.equal(verifySinowealthDescriptor(fakeSinowealthDevice({ productId: 0x010c, reportId: 0x06, payloadBytes: 64 })), null);
  assert.ok(verifySinowealthDescriptor(fakeSinowealthDevice({ productId: 0x010c, reportId: 0x06, payloadBytes: 519 })));
});

test("SinowealthKeyboardClient runs read-only 010C probe and blocks writes when model ID is unknown", async () => {
  const unknownDev = fakeSinowealthDevice({
    productId: 0x010c,
    reportId: 0x06,
    payloadBytes: 519,
    probeResponseModelId: 0xfe, // unknown clone
  });
  const c1 = new SinowealthKeyboardClient(unknownDev, async () => {});
  await c1.readIdentity();
  // Only the read-only 0x82 probe was sent
  assert.equal(unknownDev.sentFeatures.length, 1);
  assert.equal(unknownDev.sentFeatures[0]!.data[0], 0x82);
  await assert.rejects(
    () => c1.command({ kind: "sinowealth10cDirectRgb", colors: [{ r: 255, g: 0, b: 0 }] }),
    /Unknown Sinowealth 010C model ID/i,
  );
  assert.equal(unknownDev.sentFeatures.length, 1);

  const knownDev = fakeSinowealthDevice({
    productId: 0x010c,
    reportId: 0x06,
    payloadBytes: 519,
    probeResponseModelId: 0xcd, // AULA F75
  });
  const c2 = new SinowealthKeyboardClient(knownDev, async () => {});
  const id = await c2.readIdentity();
  assert.equal(id.name, "AULA F75");
  await c2.command({ kind: "sinowealth10cDirectRgb", colors: [{ r: 1, g: 2, b: 3 }] });
  assert.equal(knownDev.sentFeatures.length, 2);
  assert.equal(knownDev.sentFeatures[1]!.data[0], 0x08);
  await assert.rejects(
    () => c2.command({ kind: "sinowealthRkLighting", lighting: { mode: 1, brightness: 5, speed: 3, r: 255, g: 0, b: 0, randomColors: false } }),
    /only supported on Sinowealth RK/i,
  );
});

test("SinowealthKeyboardClient dispatches RK lighting/per-key/keymap and Thor 300 writes", async () => {
  const rkDev = fakeSinowealthDevice({ productId: 0x004a, reportId: 0x0a, payloadBytes: 64 });
  const rk = new SinowealthKeyboardClient(rkDev, async () => {});
  await rk.readIdentity();
  await rk.command({ kind: "sinowealthRkLighting", lighting: { mode: 17, brightness: 5, speed: 3, r: 255, g: 0, b: 0, randomColors: false } });
  await rk.command({ kind: "sinowealthRkPerKeyRgb", entries: [{ bufferIndex: 1, r: 10, g: 20, b: 30 }] });
  await rk.command({ kind: "sinowealthRkKeymap", entries: [{ bufferIndex: 1, keyCode: 0x0400 }] });
  assert.equal(rkDev.sentFeatures.length, 1 + 7 + 9);

  const thorDev = fakeSinowealthDevice({ productId: 0x0090, reportId: 0x0a, payloadBytes: 7 });
  const thor = new SinowealthKeyboardClient(thorDev, async () => {});
  await thor.readIdentity();
  await thor.command({ kind: "sinowealthThor300Lighting", lighting: { mode: 0x10, brightness: 4, speed: 2, colorPreset: 7 } });
  await thor.command({ kind: "sinowealthThor300PerKeyRgb", entries: [{ keyIndex: 1, r: 255, g: 0, b: 0 }] });
  assert.equal(thorDev.sentFeatures.length, 2 + 2);
});
