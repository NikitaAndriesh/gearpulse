import assert from "node:assert/strict";
import test from "node:test";
import {
  EVISION_AK820_USAGE,
  EVISION_REPORT_ID,
  EVISION_USAGE_PAGE,
  EVISION_V2_CMD,
  EVISION_V2_CONFIG_BYTES,
  EVISION_V2_TABLE_BYTES,
  EVISION_VENDOR_ID,
  decodeEvisionResponse,
  decodeEvisionV2Capabilities,
  decodeEvisionV2Config29,
  encodeEvisionPacket,
  encodeEvisionV1Begin,
  encodeEvisionV1CustomColorPackets,
  encodeEvisionV1End,
  encodeEvisionV1ModeEx,
  encodeEvisionV2Config29,
  encodeEvisionV2CustomColors,
  encodeEvisionV2Keymap,
  encodeEvisionV2MacroBlock,
  encodeEvisionV2ReadRequests,
  evisionDefaultConfig29,
  evisionProductFor,
  toWebHidEvisionReport,
  verifyEvisionDescriptor,
} from "./evision-protocol.ts";
import { EvisionKeyboardClient } from "./evision-keyboard.ts";

function fakeEvisionV2Device(options?: { badCaps?: boolean }): HIDDevice & { sentCmds: number[] } {
  const sentCmds: number[] = [];
  const listeners = new Set<(event: HIDInputReportEvent) => void>();
  let cfg = evisionDefaultConfig29();
  const custom = new Uint8Array(EVISION_V2_TABLE_BYTES);
  const keymap = new Uint8Array(EVISION_V2_TABLE_BYTES);

  const emitEcho = (cmd: number, offset: number, data: Uint8Array, status = 0) => {
    const pkt = encodeEvisionPacket(cmd, data.length, offset, data);
    pkt[7] = status;
    const payload = pkt.subarray(1); // 63B WebHID payload
    queueMicrotask(() => {
      const event = {
        device: dev,
        reportId: EVISION_REPORT_ID,
        data: new DataView(payload.buffer, payload.byteOffset, payload.byteLength),
      } as unknown as HIDInputReportEvent;
      for (const listener of listeners) listener(event);
    });
  };

  const dev = {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x505b,
    productName: "Ajazz AK820",
    opened: false,
    sentCmds,
    collections: [{
      usagePage: EVISION_USAGE_PAGE,
      usage: EVISION_AK820_USAGE,
      inputReports: [{ reportId: EVISION_REPORT_ID, items: [{ reportSize: 8, reportCount: 63 }] }],
      outputReports: [{ reportId: EVISION_REPORT_ID, items: [{ reportSize: 8, reportCount: 63 }] }],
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
    async sendReport(reportId: number, data: BufferSource) {
      assert.equal(reportId, EVISION_REPORT_ID);
      const raw = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      const req = decodeEvisionResponse(raw);
      sentCmds.push(req.cmd);
      if (req.cmd === EVISION_V2_CMD.readCapabilities) {
        const caps = options?.badCaps
          ? new Uint8Array([0x00, 0x00, 0, 0, 0, 128, 1])
          : new Uint8Array([0xaa, 0x55, 0, 0, 0, 128, 8]);
        return emitEcho(req.cmd, req.offset, caps);
      }
      if (req.cmd === EVISION_V2_CMD.readConfig) {
        return emitEcho(req.cmd, req.offset, cfg.subarray(req.offset, req.offset + req.size));
      }
      if (req.cmd === EVISION_V2_CMD.writeConfig) {
        cfg.set(req.data, req.offset);
        return emitEcho(req.cmd, req.offset, req.data);
      }
      if (req.cmd === EVISION_V2_CMD.writeCustomColors) {
        custom.set(req.data, req.offset);
        return emitEcho(req.cmd, req.offset, req.data);
      }
      if (req.cmd === EVISION_V2_CMD.readDefaultKeymap) {
        return emitEcho(req.cmd, req.offset, keymap.subarray(req.offset, req.offset + req.size));
      }
      if (req.cmd === EVISION_V2_CMD.writeKeymap || req.cmd === EVISION_V2_CMD.writeMacros || req.cmd === EVISION_V2_CMD.begin || req.cmd === EVISION_V2_CMD.end) {
        return emitEcho(req.cmd, req.offset, req.data);
      }
      emitEcho(req.cmd, req.offset, new Uint8Array(0));
    },
  } as unknown as HIDDevice & { sentCmds: number[] };

  return dev;
}

test("EVision packet framing, checksum, and V2 config/keymap/macro codecs match OpenRGB & ak820-rs bytes", () => {
  // ak820-rs evision_framing test
  const begin = encodeEvisionPacket(EVISION_V2_CMD.begin);
  assert.deepEqual([...begin.slice(0, 8)], [0x04, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00]);
  assert.equal(toWebHidEvisionReport(begin).payload.length, 63);

  const reqs = encodeEvisionV2ReadRequests(EVISION_V2_CMD.readKeymap, 0, EVISION_V2_TABLE_BYTES);
  assert.equal(reqs.length, 7);
  assert.equal(reqs[0]!.chunkLen, 56);
  assert.equal(reqs[6]!.chunkLen, 48);

  // V2 config roundtrip
  const lighting = { mode: 0x06, brightness: 4, speed: 3, direction: 0, rainbow: false, r: 0x12, g: 0x34, b: 0x56 };
  const system = { pollingRateHz: 500, blockWin: true, nkro: false, swapWasd: true, fnToggle: true, debounce: 3 };
  const cfg = encodeEvisionV2Config29(lighting, system);
  assert.equal(cfg.length, EVISION_V2_CONFIG_BYTES);
  const decoded = decodeEvisionV2Config29(cfg);
  assert.deepEqual(decoded.lighting, lighting);
  assert.deepEqual(decoded.system, system);

  // Custom colors 384B
  const colors = encodeEvisionV2CustomColors([{ slot: 2, r: 0xaa, g: 0xbb, b: 0xcc }]);
  assert.equal(colors.length, 384);
  assert.deepEqual([...colors.slice(6, 9)], [0xaa, 0xbb, 0xcc]);

  // Keymap 384B
  const km = encodeEvisionV2Keymap([
    { slot: 0, binding: { kind: "key", mods: 0x00, usage: 0x29 } },
    { slot: 1, binding: { kind: "consumer", usage: 0x00e9 } },
    { slot: 2, binding: { kind: "fn" } },
  ]);
  assert.deepEqual([...km.slice(0, 9)], [0x20, 0x00, 0x29, 0x30, 0xe9, 0x00, 0xa0, 0x01, 0x00]);

  // Macros block
  const mac = encodeEvisionV2MacroBlock([[
    { down: true, usage: 0x04, delayMs: 25 },
    { down: false, usage: 0x04, delayMs: 15 },
  ]]);
  assert.deepEqual([...mac.slice(0, 6)], [0xaa, 0x55, 30, 0, 1, 0]); // header 16 + 2 + 4 + 8 = 30
  assert.deepEqual([...mac.slice(16, 18)], [18, 0]);
  assert.deepEqual([...mac.slice(18, 22)], [2, 0, 0, 0]);
  assert.deepEqual([...mac.slice(22, 30)], [0x80, 25, 0x04, 0, 0x00, 15, 0x04, 0]);

  // Capabilities
  assert.deepEqual(decodeEvisionV2Capabilities(new Uint8Array([0xaa, 0x55, 0, 0, 0, 128, 8])), {
    mapSize: 128,
    macrosSize: 1024,
  });

  // EVision V1 packets (OpenRGB EVisionKeyboardController.cpp)
  const v1Begin = encodeEvisionV1Begin();
  assert.deepEqual([...v1Begin.slice(0, 4)], [0x04, 0x01, 0x00, 0x01]);
  const v1End = encodeEvisionV1End();
  assert.deepEqual([...v1End.slice(0, 4)], [0x04, 0x02, 0x00, 0x02]);
  const v1Mode = encodeEvisionV1ModeEx({ mode: 0x06, brightness: 4, speed: 3, direction: 0, rainbow: false, r: 0x11, g: 0x22, b: 0x33 });
  assert.equal(v1Mode[3], 0x06);
  assert.equal(v1Mode[4], 8);
  assert.equal(v1Mode[5], 0);
  assert.deepEqual([...v1Mode.slice(8, 16)], [0x06, 4, 2, 0, 0, 0x11, 0x22, 0x33]);
  const v1Pkts = encodeEvisionV1CustomColorPackets(new Uint8Array(100));
  assert.equal(v1Pkts.length, 2);
  assert.equal(v1Pkts[0]![4], 54);
  assert.equal(v1Pkts[1]![4], 46);
});

test("EVision excludes Glorious PIDs, rejects VIA 0xFF60 on 320F:5055, and verifies V2 caps before writing", async () => {
  // Glorious PIDs never claimed
  for (const pid of [0x5044, 0x5045, 0x5046, 0x504a, 0x504b, 0x505a, 0x5088, 0x5092, 0x5093]) {
    assert.equal(evisionProductFor(EVISION_VENDOR_ID, pid), undefined);
  }

  // IQUNIX Magi65 VIA interface (0x320F:0x5055 on 0xFF60:0x0061) must NOT match EVision
  assert.equal(verifyEvisionDescriptor({
    vendorId: EVISION_VENDOR_ID,
    productId: 0x5055,
    collections: [{ usagePage: 0xff60, usage: 0x0061, inputReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 32 }] }], outputReports: [{ reportId: 0, items: [{ reportSize: 8, reportCount: 32 }] }], featureReports: [], children: [] }],
  }), null);

  // Bad capabilities blocks writes
  const badDev = fakeEvisionV2Device({ badCaps: true });
  const cBad = new EvisionKeyboardClient(badDev, async () => {});
  await cBad.readIdentity();
  assert.deepEqual(badDev.sentCmds, [EVISION_V2_CMD.readCapabilities]);
  await assert.rejects(
    () => cBad.command({ kind: "evisionLighting", lighting: { mode: 6, brightness: 4, speed: 2, direction: 0, rainbow: false, r: 255, g: 0, b: 0 } }),
    /identification failed/i,
  );

  // Good AK820 reads caps+config and updates lighting + system + per-key RGB
  const goodDev = fakeEvisionV2Device();
  const cGood = new EvisionKeyboardClient(goodDev, async () => {});
  const id = await cGood.readIdentity();
  assert.equal(id.boardId, 128);
  const res = await cGood.command({
    kind: "evisionPerKeyRgb",
    entries: [{ slot: 5, r: 0, g: 255, b: 128 }],
  });
  assert.equal(res.evision.lighting.mode, 0x14);
  assert.ok(goodDev.sentCmds.includes(EVISION_V2_CMD.writeCustomColors));

  await cGood.command({
    kind: "evisionSystem",
    system: { pollingRateHz: 500, blockWin: true, nkro: true, swapWasd: false, fnToggle: false, debounce: 2 },
  });
  await cGood.command({
    kind: "evisionKeymap",
    entries: [{ slot: 0, binding: { kind: "key", mods: 0, usage: 0x29 } }],
  });
  await cGood.command({
    kind: "evisionMacros",
    macros: [[{ down: true, usage: 0x04, delayMs: 20 }, { down: false, usage: 0x04, delayMs: 15 }]],
  });
  assert.ok(goodDev.sentCmds.includes(EVISION_V2_CMD.writeKeymap));
  assert.ok(goodDev.sentCmds.includes(EVISION_V2_CMD.writeMacros));
  await cGood.close();
});

test("EVisionKeyboardClient V1 sends BEGIN, parameter/color packets, and END", async () => {
  const sentCmds: number[] = [];
  const listeners = new Set<(event: HIDInputReportEvent) => void>();
  const v1Dev = {
    vendorId: EVISION_VENDOR_ID,
    productId: 0x5000,
    productName: "EVision V1",
    opened: false,
    collections: [{
      usagePage: EVISION_USAGE_PAGE,
      usage: 1,
      inputReports: [{ reportId: EVISION_REPORT_ID, items: [{ reportSize: 8, reportCount: 63 }] }],
      outputReports: [{ reportId: EVISION_REPORT_ID, items: [{ reportSize: 8, reportCount: 63 }] }],
      featureReports: [],
      children: [],
    }],
    async open() { this.opened = true; },
    async close() { this.opened = false; },
    addEventListener(type: string, l: (e: HIDInputReportEvent) => void) { if (type === "inputreport") listeners.add(l); },
    removeEventListener(type: string, l: (e: HIDInputReportEvent) => void) { if (type === "inputreport") listeners.delete(l); },
    async sendReport(_id: number, data: BufferSource) {
      const raw = data instanceof ArrayBuffer ? new Uint8Array(data) : new Uint8Array(data.buffer, data.byteOffset, data.byteLength);
      const req = decodeEvisionResponse(raw);
      sentCmds.push(req.cmd);
      const echo = encodeEvisionPacket(req.cmd, 0, req.offset).subarray(1);
      queueMicrotask(() => {
        const ev = { device: v1Dev, reportId: EVISION_REPORT_ID, data: new DataView(echo.buffer, echo.byteOffset, echo.byteLength) } as unknown as HIDInputReportEvent;
        for (const l of listeners) l(ev);
      });
    },
  } as unknown as HIDDevice;

  const c = new EvisionKeyboardClient(v1Dev, async () => {});
  await c.readIdentity();
  await c.command({ kind: "evisionLighting", lighting: { mode: 6, brightness: 4, speed: 2, direction: 0, rainbow: false, r: 255, g: 0, b: 0 } });
  await c.command({ kind: "evisionPerKeyRgb", entries: [{ slot: 0, r: 10, g: 20, b: 30 }] });
  assert.deepEqual(sentCmds, [0x01, 0x06, 0x02, 0x01, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x11, 0x02]);
  await c.close();
});
