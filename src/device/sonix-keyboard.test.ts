import assert from "node:assert/strict";
import test from "node:test";
import {
  SONIX_CMD,
  SONIX_RF,
  SONIX_RF_USAGE_PAGE,
  SONIX_VENDOR_ID,
  SONIX_WIRED_CONFIG_USAGE_PAGE,
  decodeSonixCommitSum,
  decodeSonixRfBatteryReply,
  encodeSonixKeymapTable,
  encodeSonixLightingPacket,
  encodeSonixLiveFrame,
  encodeSonixMacroBlock,
  encodeSonixPerKeyTable,
  encodeSonixRfBatteryFrame,
  encodeSonixRfFrames,
  encodeSonixRfShort,
  encodeSonixSystemPacket,
  sonixControlPacket,
  sonixSum16,
  verifySonixDescriptor,
} from "./sonix-protocol.ts";
import { SonixKeyboardClient } from "./sonix-keyboard.ts";

function fakeSonixWiredDevice(): HIDDevice & {
  sentFeatures: Uint8Array[];
  lastDataSum: number;
} {
  const sentFeatures: Uint8Array[] = [];
  let inDataPhase = false;
  let dataCount = 0;
  let accumulatedSum = 0;
  let lastDataSum = 0;
  return {
    vendorId: SONIX_VENDOR_ID,
    productId: 0x8009,
    productName: "Ajazz AK820 Pro",
    opened: false,
    sentFeatures,
    get lastDataSum() { return lastDataSum; },
    collections: [{
      usagePage: SONIX_WIRED_CONFIG_USAGE_PAGE,
      usage: 1,
      inputReports: [],
      outputReports: [],
      featureReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 64 }] }],
      children: [],
    }],
    async open() { this.opened = true; },
    async close() { this.opened = false; },
    async sendFeatureReport(_reportId: number, data: BufferSource) {
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      const copy = bytes.slice();
      sentFeatures.push(copy);
      if (inDataPhase && dataCount > 0) {
        for (const b of copy) accumulatedSum = (accumulatedSum + b) & 0xffff;
        dataCount -= 1;
        if (dataCount === 0) {
          inDataPhase = false;
          lastDataSum = accumulatedSum;
        }
      } else if (copy[0] === 0x04) {
        const cmd = copy[1]!;
        const count = copy[8]! | (copy[9]! << 8);
        if (cmd === SONIX_CMD.keyColors || cmd === SONIX_CMD.keymap || cmd === SONIX_CMD.keymapFn || cmd === SONIX_CMD.system || cmd === SONIX_CMD.macroData) {
          inDataPhase = true;
          dataCount = count;
          accumulatedSum = 0;
        }
      }
    },
    async receiveFeatureReport(_reportId: number) {
      const reply = new Uint8Array(64);
      reply[4] = lastDataSum & 0xff;
      reply[5] = (lastDataSum >> 8) & 0xff;
      return new DataView(reply.buffer);
    },
  } as unknown as HIDDevice & { sentFeatures: Uint8Array[]; lastDataSum: number };
}

function fakeSonixReceiverDevice(batteryPct: number): HIDDevice & { sentReports: Uint8Array[] } {
  const sentReports: Uint8Array[] = [];
  const listeners = new Set<(event: HIDInputReportEvent) => void>();
  return {
    vendorId: SONIX_VENDOR_ID,
    productId: 0xfdfd,
    productName: "Ajazz 2.4G Receiver",
    opened: false,
    sentReports,
    collections: [{
      usagePage: SONIX_RF_USAGE_PAGE,
      usage: 1,
      inputReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 32 }] }],
      outputReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 32 }] }],
      featureReports: [],
      children: [],
    }],
    async open() { this.opened = true; },
    async close() { this.opened = false; },
    addEventListener(type: string, listener: (event: HIDInputReportEvent) => void) {
      if (type === "inputreport") listeners.add(listener);
    },
    removeEventListener(type: string, listener: (event: HIDInputReportEvent) => void) {
      if (type === "inputreport") listeners.delete(listener);
    },
    async sendReport(_reportId: number, data: BufferSource) {
      const bytes = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      const copy = bytes.slice();
      sentReports.push(copy);
      const reply = new Uint8Array(32);
      reply.set(copy.subarray(0, 3), 0);
      if (copy[0] === SONIX_RF.battery) reply[3] = batteryPct;
      queueMicrotask(() => {
        const event = {
          device: this,
          reportId: 0,
          data: new DataView(reply.buffer),
        } as unknown as HIDInputReportEvent;
        for (const listener of listeners) listener(event);
      });
    },
  } as unknown as HIDDevice & { sentReports: Uint8Array[] };
}

test("Sonix wired control, lighting, per-key, system, keymap, and macro encoders match ak820-rs bytes", () => {
  // ak820-rs control_layout test: control(SCREEN=0x72, 1, 0x0123)
  const ctrl = sonixControlPacket(SONIX_CMD.screen, 1, 0x0123);
  assert.deepEqual([...ctrl.slice(0, 3)], [0x04, 0x72, 0x01]);
  assert.deepEqual([...ctrl.slice(8, 10)], [0x23, 0x01]);
  assert.ok(ctrl.slice(10).every((b) => b === 0));

  // ak820-rs packet_layout test: Rolling, Rgb(0x11, 0x22, 0x33), rainbow=false, brightness=5, speed=3, Left (1)
  const light = encodeSonixLightingPacket({
    mode: 0x0b,
    r: 0x11,
    g: 0x22,
    b: 0x33,
    rainbow: false,
    brightness: 5,
    speed: 3,
    direction: 1,
  });
  assert.deepEqual([...light.slice(0, 4)], [0x0b, 0x11, 0x22, 0x33]);
  assert.deepEqual([...light.slice(8, 12)], [0, 5, 3, 1]);
  assert.deepEqual([...light.slice(14, 16)], [0xaa, 0x55]);

  // Static has speed 0; Off has 0..13 cleared
  assert.equal(encodeSonixLightingPacket({
    mode: 0x01, r: 255, g: 0, b: 0, rainbow: false, brightness: 5, speed: 4, direction: 0,
  })[10], 0);
  const off = encodeSonixLightingPacket({
    mode: 0x00, r: 255, g: 255, b: 255, rainbow: true, brightness: 5, speed: 3, direction: 0,
  });
  assert.ok(off.slice(0, 14).every((b) => b === 0));
  assert.deepEqual([...off.slice(14, 16)], [0xaa, 0x55]);

  // ak820-rs tables test: 576B table with AA 55 footer
  const tbl = encodeSonixPerKeyTable([{ slot: 1, r: 255, g: 0, b: 0 }, { slot: 121, r: 0, g: 0, b: 255 }]);
  assert.equal(tbl.length, 576);
  assert.deepEqual([...tbl.slice(4, 8)], [1, 255, 0, 0]);
  assert.deepEqual([...tbl.slice(484, 488)], [121, 0, 0, 255]);
  assert.deepEqual([...tbl.slice(574)], [0xaa, 0x55]);

  // Live frame 512B
  const live = encodeSonixLiveFrame([{ slot: 1, r: 1, g: 2, b: 3 }, { slot: 2, r: 4, g: 5, b: 6 }]);
  assert.equal(live.length, 512);
  assert.deepEqual([...live.slice(0, 8)], [1, 1, 2, 3, 2, 4, 5, 6]);

  // ak820-rs system_layout test
  const sys = encodeSonixSystemPacket({
    blockWin: false, blockAltF4: false, blockAltTab: false, fnToggle: false, sleep: 2, response: 2,
  });
  assert.deepEqual([...sys.slice(0, 9)], [0, 1, 0, 0, 0, 0, 2, 0, 2]);
  assert.deepEqual([...sys.slice(62)], [0xaa, 0x55]);

  // Keymap bindings
  const km = encodeSonixKeymapTable([
    { slot: 1, binding: { kind: "key", mods: 0x01, usage: 0x06 } },
    { slot: 2, binding: { kind: "consumer", usage: 0x00e9 } },
  ]);
  assert.deepEqual([...km.slice(4, 12)], [0x02, 0x01, 0x06, 0x00, 0x03, 0xe9, 0x00, 0x00]);

  // Macro block: index 0 = 400 (0x90, 0x01), count = 2, events [0,0,4,0xB0] + [20,0,0,0x50]
  const { block } = encodeSonixMacroBlock([[
    { kind: "keyDown", usage: 0x04 },
    { kind: "delay", ms: 20 },
  ]]);
  assert.equal(block.length % 64, 0);
  assert.deepEqual([...block.slice(0, 4)], [0x90, 0x01, 0x00, 0x00]);
  assert.deepEqual([...block.slice(400, 408)], [2, 0, 0, 0, 0, 0, 0, 0]);
  assert.deepEqual([...block.slice(408, 416)], [0, 0, 0x04, 0xb0, 20, 0, 0, 0x50]);
  assert.deepEqual([...block.slice(block.length - 2)], [0xaa, 0x55]);

  // Checksum helpers
  assert.equal(sonixSum16(new Uint8Array(300).fill(0xff)), (0xff * 300) & 0xffff);
  const r64 = new Uint8Array(64);
  r64[4] = 0x34;
  r64[5] = 0x12;
  assert.equal(decodeSonixCommitSum(r64), 0x1234);
});

test("Sonix 2.4 GHz RF framing and battery reply match ak820-rs bytes", () => {
  const short = encodeSonixRfShort(new Uint8Array(64).fill(1));
  assert.equal(short.length, 16);
  assert.deepEqual([...short.slice(14)], [0xaa, 0x55]);

  const f = encodeSonixRfFrames(SONIX_RF.lighting, new Uint8Array(16).fill(1));
  assert.equal(f.length, 1);
  assert.deepEqual([...f[0]!.slice(0, 3)], [0x05, 16, 0]);
  assert.equal(f[0]![31], (0x05 + 16 + 16) & 0xff);

  const m = encodeSonixRfFrames(SONIX_RF.macros, new Uint8Array(56), 5);
  assert.equal(m.length, 2);
  assert.equal(m[0]![1], 28);
  assert.equal(m[1]![1], 5);

  const batReq = encodeSonixRfBatteryFrame();
  assert.deepEqual([...batReq.slice(0, 4)], [0x20, 1, 0, 0]);
  assert.equal(decodeSonixRfBatteryReply(new Uint8Array([0x20, 1, 0, 87])), 87);
});

test("Sonix descriptor check rejects wrong usage pages and clients execute wired/RF flows cleanly", async () => {
  assert.equal(verifySonixDescriptor({
    vendorId: SONIX_VENDOR_ID,
    productId: 0x8009,
    collections: [{ usagePage: 0xff1c, usage: 1, inputReports: [], outputReports: [], featureReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 64 }] }], children: [] }],
  }), null);

  const wired = fakeSonixWiredDevice();
  const cWired = new SonixKeyboardClient(wired, async () => {});
  await cWired.readIdentity();
  assert.equal(wired.sentFeatures.length, 0);
  const res = await cWired.command({
    kind: "sonixPerKeyRgb",
    brightness: 5,
    colors: [{ slot: 1, r: 0xff, g: 0x00, b: 0x00 }],
  });
  assert.equal(res.sonix.lighting.mode, 0x80);
  assert.ok(wired.sentFeatures.some((p) => p[0] === 0x04 && p[1] === SONIX_CMD.keyColors));

  await cWired.command({
    kind: "sonixSystem",
    system: { blockWin: true, blockAltF4: false, blockAltTab: false, fnToggle: true, sleep: 2, response: 3 },
  });
  await cWired.command({
    kind: "sonixKeymap",
    normal: [{ slot: 1, binding: { kind: "key", mods: 0, usage: 0x29 } }],
    fnLayer: [{ slot: 2, binding: { kind: "consumer", usage: 0x00e9 } }],
    macros: [[{ kind: "keyDown", usage: 0x04 }, { kind: "delay", ms: 20 }, { kind: "keyUp", usage: 0x04 }]],
  });
  assert.ok(wired.sentFeatures.some((p) => p[0] === 0x04 && p[1] === SONIX_CMD.macroData));
  assert.ok(wired.sentFeatures.some((p) => p[0] === 0x04 && p[1] === SONIX_CMD.keymapFn));

  const rx = fakeSonixReceiverDevice(74);
  const cRx = new SonixKeyboardClient(rx, async () => {});
  await cRx.readIdentity();
  const bat = await cRx.command({ kind: "sonixReadBattery" });
  assert.equal(bat.sonix.batteryPercent, 74);
  await cRx.command({
    kind: "sonixLighting",
    lighting: { mode: 0x01, r: 255, g: 0, b: 0, rainbow: false, brightness: 5, speed: 0, direction: 0 },
  });
  assert.ok(rx.sentReports.some((r) => r[0] === SONIX_RF.lighting));
  await cRx.close();
});
