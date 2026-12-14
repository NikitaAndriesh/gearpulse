import assert from "node:assert/strict";
import test, { describe } from "node:test";
import {
  decodeZmkStudioResponse,
  describeZmkBinding,
  encodeZmkStudioRequest,
  zmkHidUsageFromPageAndId,
  zmkHidUsageToLabel,
  zmkPhysicalLayoutToViaKeys,
  type ZmkBehaviorDetails,
} from "./zmk-protobuf.ts";
import { ZmkStudioClient, ZmkStudioRpcError } from "./zmk-studio.ts";
import {
  encodeZmkFrame,
  ZMK_FRAME_EOF,
  ZMK_FRAME_ESC,
  ZMK_FRAME_SOF,
  ZmkFrameDecoder,
  type ZmkTransport,
} from "./zmk-transport.ts";

describe("zmk-transport framing", () => {
  test("escapes SOF/ESC/EOF bytes and decodes split & multi-frame chunks", () => {
    const payload1 = new Uint8Array([0x01, ZMK_FRAME_SOF, 0x02, ZMK_FRAME_ESC, ZMK_FRAME_EOF, 0x99]);
    const payload2 = new Uint8Array([0x0a, 0x0b, 0x0c]);
    const frame1 = encodeZmkFrame(payload1);
    const frame2 = encodeZmkFrame(payload2);

    assert.equal(frame1[0], ZMK_FRAME_SOF);
    assert.equal(frame1[frame1.length - 1], ZMK_FRAME_EOF);

    const combined = new Uint8Array(3 + frame1.length + frame2.length);
    combined.set([0x00, 0x11, 0x22], 0); // noise before first SOF
    combined.set(frame1, 3);
    combined.set(frame2, 3 + frame1.length);

    const decoder = new ZmkFrameDecoder();
    const out: Uint8Array[] = [];
    // Feed in awkward 3-byte chunks across escapes and frame boundaries
    for (let i = 0; i < combined.length; i += 3) {
      out.push(...decoder.push(combined.subarray(i, i + 3)));
    }
    assert.equal(out.length, 2);
    assert.deepEqual(out[0], payload1);
    assert.deepEqual(out[1], payload2);
  });
});

describe("zmk-protobuf", () => {
  test("encodes ZMK Studio requests across core, behaviors, and keymap subsystems", () => {
    const req1 = encodeZmkStudioRequest({
      requestId: 7,
      subsystem: { subsystem: "core", core: { kind: "getDeviceInfo" } },
    });
    assert.ok(req1.length > 4);
    assert.equal(req1[0], 0x08); // field 1 varint (request_id)
    assert.equal(req1[1], 0x07);

    const req2 = encodeZmkStudioRequest({
      requestId: 8,
      subsystem: {
        subsystem: "keymap",
        keymap: {
          kind: "setLayerBinding",
          layerId: 1,
          keyPosition: 12,
          binding: { behaviorId: 3, param1: zmkHidUsageFromPageAndId(0x07, 0x04), param2: 0 },
        },
      },
    });
    assert.ok(req2.length > 8);
  });

  test("decodes physical layouts with signed negative centi-unit rotations and converts to ViaKeys", () => {
    // Helper to build a protobuf KeyPhysicalAttrs with negative rotation r = -3000 (-30 deg)
    // sint32 ZigZag(-3000) = 5999 = 0x176f -> varint [0xef, 0x2e]
    // width=100 -> zigZag(100)=200 -> [0xc8, 0x01], height=100 -> [0xc8, 0x01], x=150 -> zigZag(150)=300 -> [0xac, 0x02]
    const keyBytes = new Uint8Array([
      0x08, 0xc8, 0x01, // field 1 width=100
      0x10, 0xc8, 0x01, // field 2 height=100
      0x18, 0xac, 0x02, // field 3 x=150
      0x20, 0x64,       // field 4 y=50 (zigZag 50 = 100 = 0x64)
      0x28, 0xef, 0x2e, // field 5 r=-3000 (zigZag -3000 = 5999)
      0x30, 0xac, 0x02, // field 6 rx=150
      0x38, 0x64,       // field 7 ry=50
    ]);
    const layoutName = new TextEncoder().encode("Split");
    const layoutMsg = new Uint8Array([
      0x0a, layoutName.length, ...layoutName,
      0x12, keyBytes.length, ...keyBytes,
    ]);
    const physicalLayoutsMsg = new Uint8Array([
      0x08, 0x00, // active_layout_index = 0
      0x12, layoutMsg.length, ...layoutMsg,
    ]);
    const keymapRespMsg = new Uint8Array([0x32, physicalLayoutsMsg.length, ...physicalLayoutsMsg]); // field 6
    const reqRespMsg = new Uint8Array([
      0x08, 0x01, // request_id = 1
      0x2a, keymapRespMsg.length, ...keymapRespMsg, // field 5 keymap
    ]);
    const topResp = new Uint8Array([0x0a, reqRespMsg.length, ...reqRespMsg]);

    const decoded = decodeZmkStudioResponse(topResp);
    assert.equal(decoded.type, "requestResponse");
    assert.equal(decoded.requestId, 1);
    assert.equal(decoded.payload.subsystem, "keymap");
    if (decoded.payload.subsystem === "keymap" && decoded.payload.keymap.kind === "getPhysicalLayouts") {
      const layouts = decoded.payload.keymap.layouts;
      assert.equal(layouts.activeLayoutIndex, 0);
      assert.equal(layouts.layouts[0]?.name, "Split");
      const key = layouts.layouts[0]!.keys[0]!;
      assert.equal(key.width, 100);
      assert.equal(key.x, 150);
      assert.equal(key.r, -3000);

      const converted = zmkPhysicalLayoutToViaKeys(layouts.layouts[0]!);
      assert.equal(converted.keys[0]?.w, 1);
      assert.equal(converted.keys[0]?.r, -30);
      assert.equal(converted.keys[0]?.x, 0);
    } else {
      assert.fail("Expected getPhysicalLayouts response");
    }
  });

  test("formats HID usage labels and ZMK behavior bindings", () => {
    const usageA = zmkHidUsageFromPageAndId(0x07, 0x04);
    assert.equal(zmkHidUsageToLabel(usageA).label, "A");
    const volUp = zmkHidUsageFromPageAndId(0x0c, 0x00e9);
    assert.equal(zmkHidUsageToLabel(volUp).label, "Vol+");

    const behaviors = new Map<number, ZmkBehaviorDetails>([
      [
        1,
        {
          id: 1,
          displayName: "Key Press",
          metadata: [{ param1: [{ name: "key", valueType: { kind: "hidUsage", keyboardMax: 255, consumerMax: 65535 } }], param2: [] }],
        },
      ],
      [2, { id: 2, displayName: "Transparent", metadata: [] }],
    ]);
    assert.equal(describeZmkBinding({ behaviorId: 1, param1: usageA, param2: 0 }, behaviors).label, "A");
    assert.equal(describeZmkBinding({ behaviorId: 2, param1: 0, param2: 0 }, behaviors).label, "▽");
  });
});

describe("ZmkStudioClient RPC", () => {
  class MockZmkTransport implements ZmkTransport {
    readonly kind = "mock" as const;
    readonly label = "Mock ZMK";
    private frameListeners = new Set<(payload: Uint8Array) => void>();
    private disconnectListeners = new Set<() => void>();
    locked = false;
    saved = false;
    lastBinding: { layerId: number; pos: number; param1: number } | null = null;

    async open() {}
    async close() {}
    onFrame(listener: (payload: Uint8Array) => void) {
      this.frameListeners.add(listener);
      return () => this.frameListeners.delete(listener);
    }
    onDisconnect(listener: () => void) {
      this.disconnectListeners.add(listener);
      return () => this.disconnectListeners.delete(listener);
    }
    emitNotification(bytes: Uint8Array) {
      for (const l of this.frameListeners) l(bytes);
    }
    async send(payload: Uint8Array) {
      // Parse request_id from field 1 (varint) and subsystem tag from payload
      const reqId = payload[1]!;
      const subTag = payload[2]! >>> 3;
      let respBytes: Uint8Array;

      if (subTag === 3) {
        // core
        const innerTag = payload[4]! >>> 3;
        if (innerTag === 1) {
          // getDeviceInfo -> name="Corne"
          const name = new TextEncoder().encode("Corne");
          const info = new Uint8Array([0x0a, name.length, ...name, 0x12, 2, 0xab, 0xcd]);
          const core = new Uint8Array([0x0a, info.length, ...info]);
          const rr = new Uint8Array([0x08, reqId, 0x1a, core.length, ...core]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else {
          // getLockState
          const core = new Uint8Array([0x10, this.locked ? 0 : 1]);
          const rr = new Uint8Array([0x08, reqId, 0x1a, core.length, ...core]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        }
      } else if (subTag === 4) {
        // behaviors
        const innerTag = payload[4]! >>> 3;
        if (innerTag === 1) {
          // listAllBehaviors: [1]
          const list = new Uint8Array([0x0a, 1, 1]);
          const beh = new Uint8Array([0x0a, list.length, ...list]);
          const rr = new Uint8Array([0x08, reqId, 0x22, beh.length, ...beh]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else {
          const dn = new TextEncoder().encode("Key Press");
          const det = new Uint8Array([0x08, 1, 0x12, dn.length, ...dn]);
          const beh = new Uint8Array([0x12, det.length, ...det]);
          const rr = new Uint8Array([0x08, reqId, 0x22, beh.length, ...beh]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        }
      } else {
        // keymap
        const innerTag = payload[4]! >>> 3;
        if (this.locked && innerTag !== 6) {
          // Return meta UNLOCK_REQUIRED (2: { 2: 1 })
          const meta = new Uint8Array([0x10, 0x01]);
          const rr = new Uint8Array([0x08, reqId, 0x12, meta.length, ...meta]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else if (innerTag === 6) {
          // getPhysicalLayouts: 1 key 100x100
          const k = new Uint8Array([0x08, 0xc8, 0x01, 0x10, 0xc8, 0x01]);
          const lay = new Uint8Array([0x12, k.length, ...k]);
          const pls = new Uint8Array([0x08, 0x00, 0x12, lay.length, ...lay]);
          const km = new Uint8Array([0x32, pls.length, ...pls]);
          const rr = new Uint8Array([0x08, reqId, 0x2a, km.length, ...km]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else if (innerTag === 1) {
          // getKeymap: 1 layer with 1 binding (behaviorId=1, param1=0x070004)
          const b = new Uint8Array([0x08, 0x02, 0x10, 0x84, 0x80, 0x1c]);
          const layer = new Uint8Array([0x08, 0x00, 0x1a, b.length, ...b]);
          const keymap = new Uint8Array([0x0a, layer.length, ...layer, 0x10, 0x04]);
          const km = new Uint8Array([0x0a, keymap.length, ...keymap]);
          const rr = new Uint8Array([0x08, reqId, 0x2a, km.length, ...km]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else if (innerTag === 2) {
          this.lastBinding = { layerId: 0, pos: 0, param1: 0x070005 };
          const km = new Uint8Array([0x10, 0x00]); // SetLayerBindingResponse OK = 0
          const rr = new Uint8Array([0x08, reqId, 0x2a, km.length, ...km]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else if (innerTag === 3) {
          const km = new Uint8Array([0x18, this.lastBinding ? 1 : 0]);
          const rr = new Uint8Array([0x08, reqId, 0x2a, km.length, ...km]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        } else {
          // saveChanges OK
          this.saved = true;
          const sr = new Uint8Array([0x08, 0x01]);
          const km = new Uint8Array([0x22, sr.length, ...sr]);
          const rr = new Uint8Array([0x08, reqId, 0x2a, km.length, ...km]);
          respBytes = new Uint8Array([0x0a, rr.length, ...rr]);
        }
      }

      queueMicrotask(() => {
        for (const l of this.frameListeners) l(respBytes);
      });
    }
  }

  test("loads workspace, writes binding, saves changes, and surfaces UNLOCK_REQUIRED & notifications", async () => {
    const transport = new MockZmkTransport();
    const client = new ZmkStudioClient(transport);

    const ws = await client.loadWorkspace();
    assert.equal(ws.deviceInfo.name, "Corne");
    assert.equal(ws.deviceInfo.serialNumberHex, "ABCD");
    assert.equal(ws.lockState, "unlocked");
    assert.equal(ws.behaviors[0]?.displayName, "Key Press");
    assert.equal(ws.keymap.layers[0]?.bindings[0]?.behaviorId, 1);
    assert.equal(ws.keymap.layers[0]?.bindings[0]?.param1, zmkHidUsageFromPageAndId(0x07, 0x04));

    await client.setLayerBinding(0, 0, {
      behaviorId: 1,
      param1: zmkHidUsageFromPageAndId(0x07, 0x05),
      param2: 0,
    });
    assert.equal(await client.checkUnsavedChanges(), true);
    await client.saveChanges();
    assert.equal(transport.saved, true);

    // Locked keyboard surfaces ZmkStudioRpcError("UNLOCK_REQUIRED")
    transport.locked = true;
    await assert.rejects(
      client.getKeymap(),
      (err: unknown) => err instanceof ZmkStudioRpcError && err.code === "UNLOCK_REQUIRED",
    );

    // Notification handling
    const seen: string[] = [];
    client.onNotification((n) => {
      if (n.subsystem === "core") seen.push(n.state);
    });
    // Notification: field 2 -> core (field 2) -> lock_state_changed (field 1) = UNLOCKED (1)
    transport.emitNotification(new Uint8Array([0x12, 0x04, 0x12, 0x02, 0x08, 0x01]));
    assert.deepEqual(seen, ["unlocked"]);

    await client.close();
  });
});
