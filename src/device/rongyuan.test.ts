import assert from "node:assert/strict";
import test from "node:test";
import { RONGYUAN_CONFIG_USAGE, RONGYUAN_CONFIG_USAGE_PAGE } from "./rongyuan-devices.ts";
import { RONGYUAN_DRIVER_STATUS, RongyuanKeyboardClient } from "./rongyuan.ts";
import { RONGYUAN_COMMAND, RONGYUAN_MAG_SUBOP } from "./rongyuan-protocol.ts";

function fakeRongyuanDevice(options?: {
  vendorId?: number;
  productId?: number;
  devId?: number;
  failOnOp?: number;
}): HIDDevice {
  const vendorId = options?.vendorId ?? 0x3151;
  const productId = options?.productId ?? 0x5030;
  const devId = options?.devId ?? 2307; // MonsGeek FUN60 Ultra

  let activeProfile = 0;
  let pollingCode = 0; // 8000 Hz
  let debounce = 5;
  let kbOptions = [0, 0, 0, 0];
  let sleep = [5, 0, 60, 0, 132, 3, 44, 1, 16, 14];
  let ledPower = [1, 1];
  let mainLed = [4, 2, 4, 0x08, 0xff, 0xff, 0xff];
  let sideLed = [1, 2, 3, 0x07, 0x10, 0x20, 0x30];
  const userPic = new Uint8Array(126 * 3);
  const keymap = new Uint8Array(128 * 4);
  keymap[2] = 0x29; // Slot 0 = Esc
  const macros = new Map<number, Uint8Array>();
  const magPress = new Uint16Array(128).fill(400);
  const magLift = new Uint16Array(128).fill(300);
  const magRtPress = new Uint16Array(128).fill(100);
  const magRtLift = new Uint16Array(128).fill(100);
  const magKeyMode = new Uint8Array(128).fill(0);
  let globalMagMode = 0;
  let busyPolls = 0;
  let lastReply = new Uint8Array(64);

  const makeReply = (bytes: readonly number[]) => {
    const out = new Uint8Array(64);
    out.set(bytes);
    return out;
  };

  return {
    vendorId,
    productId,
    productName: "FUN60 Ultra",
    opened: false,
    collections: [
      {
        usagePage: RONGYUAN_CONFIG_USAGE_PAGE,
        usage: RONGYUAN_CONFIG_USAGE,
        inputReports: [],
        outputReports: [],
        featureReports: [],
        children: [],
      },
    ],
    async open() {
      this.opened = true;
    },
    async close() {
      this.opened = false;
    },
    async sendFeatureReport(_reportId: number, data: BufferSource) {
      const req = new Uint8Array(data as ArrayBuffer);
      const op = req[0]!;
      if (options?.failOnOp === op) {
        throw new Error(`Injected failure on opcode 0x${op.toString(16)}`);
      }
      switch (op) {
        case RONGYUAN_COMMAND.getInfor:
          lastReply = makeReply([op, devId & 0xff, devId >>> 8, 0, 0, 0, 0, 0x03, 0x06]);
          return;
        case RONGYUAN_COMMAND.getRev:
          lastReply = makeReply([op, 0x06, 0x03]);
          return;
        case RONGYUAN_COMMAND.getFeatureList:
          lastReply = makeReply([op, 1, 1, 1, 1]);
          return;
        case RONGYUAN_COMMAND.getProfile:
          lastReply = makeReply([op, activeProfile]);
          return;
        case RONGYUAN_COMMAND.setProfile:
          activeProfile = req[1]!;
          lastReply = makeReply([op, activeProfile]);
          return;
        case RONGYUAN_COMMAND.getReport:
          lastReply = makeReply([op, 0, pollingCode]);
          return;
        case RONGYUAN_COMMAND.setReport:
          pollingCode = req[2]!;
          lastReply = makeReply([op, 0, pollingCode]);
          return;
        case RONGYUAN_COMMAND.getDebounce:
          lastReply = makeReply([op, debounce]);
          return;
        case RONGYUAN_COMMAND.setDebounce:
          debounce = req[1]!;
          lastReply = makeReply([op, debounce]);
          return;
        case RONGYUAN_COMMAND.getKbOption:
          lastReply = makeReply([op, ...kbOptions]);
          return;
        case RONGYUAN_COMMAND.setKbOption:
          kbOptions = [req[1]!, req[2]!, req[3]!, req[4]!];
          lastReply = makeReply([op, ...kbOptions]);
          return;
        case RONGYUAN_COMMAND.getSleepTime: {
          const out = new Uint8Array(64);
          out[0] = op;
          out[1] = sleep[0]!;
          out[2] = sleep[1]!;
          out.set(sleep.slice(2, 10), 7);
          lastReply = out;
          return;
        }
        case RONGYUAN_COMMAND.setSleepTime:
          sleep = [req[1]!, req[2]!, ...Array.from(req.subarray(8, 16))];
          lastReply = makeReply([op]);
          return;
        case RONGYUAN_COMMAND.getLedOnOff:
          lastReply = makeReply([op, ...ledPower]);
          return;
        case RONGYUAN_COMMAND.setLedOnOff:
          ledPower = [req[1]!, req[2]!];
          lastReply = makeReply([op, ...ledPower]);
          return;
        case RONGYUAN_COMMAND.getLedParam:
          lastReply = makeReply([op, ...mainLed]);
          return;
        case RONGYUAN_COMMAND.setLedParam:
          mainLed = Array.from(req.subarray(1, 8));
          lastReply = makeReply([op, ...mainLed]);
          return;
        case RONGYUAN_COMMAND.getSledParam:
          lastReply = makeReply([op, ...sideLed]);
          return;
        case RONGYUAN_COMMAND.setSledParam:
          sideLed = Array.from(req.subarray(1, 8));
          lastReply = makeReply([op, ...sideLed]);
          return;
        case RONGYUAN_COMMAND.queryBusy: {
          busyPolls += 1;
          // Report busy on the very first poll, then ready to test retry loop.
          const ready = busyPolls === 1 ? 0 : 1;
          lastReply = makeReply([op, 0, 0, 0, 0, ready]);
          return;
        }
        case RONGYUAN_COMMAND.setUserPic: {
          const chunk = req[3]!;
          const len = req[4]!;
          const offset = chunk * 56;
          userPic.set(req.subarray(8, 8 + len), offset);
          lastReply = makeReply([op]);
          return;
        }
        case RONGYUAN_COMMAND.getUserPic: {
          const page = req[3]!;
          const out = new Uint8Array(64);
          out[0] = op;
          const base = page * 18 * 3;
          out.set(userPic.subarray(base, Math.min(userPic.length, base + 54)), 8);
          lastReply = out;
          return;
        }
        case RONGYUAN_COMMAND.getKeyMatrix: {
          const page = req[3]!;
          const out = new Uint8Array(64);
          out.set(keymap.subarray(page * 64, (page + 1) * 64));
          lastReply = out;
          return;
        }
        case RONGYUAN_COMMAND.setKeyMatrix: {
          const chunk = req[2]!;
          const len = req[3]!;
          keymap.set(req.subarray(8, 8 + len), chunk * 56);
          lastReply = makeReply([op]);
          return;
        }
        case RONGYUAN_COMMAND.setMacro:
        case RONGYUAN_COMMAND.setMacroSimple: {
          const slot = req[1]!;
          const chunk = req[2]!;
          const buf = macros.get(slot) ?? new Uint8Array(256);
          buf.set(req.subarray(8, 64), chunk * 56);
          macros.set(slot, buf);
          lastReply = makeReply([op]);
          return;
        }
        case RONGYUAN_COMMAND.getMacro: {
          const slot = req[1]!;
          const page = req[2]!;
          const buf = macros.get(slot) ?? new Uint8Array(256);
          lastReply = buf.slice(page * 64, (page + 1) * 64);
          return;
        }
        case RONGYUAN_COMMAND.getKeyMagMode:
          lastReply = makeReply([op, globalMagMode]);
          return;
        case RONGYUAN_COMMAND.setKeyMagMode:
          globalMagMode = req[1]!;
          lastReply = makeReply([op, globalMagMode]);
          return;
        case RONGYUAN_COMMAND.getMultiMag: {
          const sub = req[1]!;
          const page = req[3]!;
          const out = new Uint8Array(64);
          if (sub === RONGYUAN_MAG_SUBOP.keyMode) {
            out.set(magKeyMode.subarray(page * 64, (page + 1) * 64));
          } else {
            const arr =
              sub === RONGYUAN_MAG_SUBOP.pressTravel
                ? magPress
                : sub === RONGYUAN_MAG_SUBOP.liftTravel
                  ? magLift
                  : sub === RONGYUAN_MAG_SUBOP.rtPress
                    ? magRtPress
                    : magRtLift;
            for (let i = 0; i < 32; i += 1) {
              const v = arr[page * 32 + i] ?? 0;
              out[i * 2] = v & 0xff;
              out[i * 2 + 1] = v >>> 8;
            }
          }
          lastReply = out;
          return;
        }
        case RONGYUAN_COMMAND.setMultiMag: {
          const sub = req[1]!;
          const bulk = req[2]!;
          const kp = req[3]!;
          if (sub === RONGYUAN_MAG_SUBOP.keyMode) {
            magKeyMode[kp] = req[8]!;
          } else {
            const arr =
              sub === RONGYUAN_MAG_SUBOP.pressTravel
                ? magPress
                : sub === RONGYUAN_MAG_SUBOP.liftTravel
                  ? magLift
                  : sub === RONGYUAN_MAG_SUBOP.rtPress
                    ? magRtPress
                    : magRtLift;
            if (bulk === 0) {
              arr[kp] = req[8]! | (req[9]! << 8);
            } else {
              const base = kp * 28;
              for (let i = 0; i < 28 && base + i < 128; i += 1) {
                arr[base + i] = req[8 + i * 2]! | (req[9 + i * 2]! << 8);
              }
            }
          }
          lastReply = makeReply([op]);
          return;
        }
        default:
          lastReply = makeReply([op]);
      }
    },
    async receiveFeatureReport(_reportId: number) {
      return new DataView(lastReply.buffer, lastReply.byteOffset, lastReply.byteLength);
    },
  } as unknown as HIDDevice;
}

test("RongyuanKeyboardClient identifies dev_id and round-trips all workspace commands", async () => {
  const device = fakeRongyuanDevice({ devId: 2307 });
  assert.equal(RongyuanKeyboardClient.isSupported(device), true);

  const client = new RongyuanKeyboardClient(device);
  assert.equal(client.family, "rongyuan");
  assert.equal(client.experimental, true);
  assert.equal(client.experimentalStatus, RONGYUAN_DRIVER_STATUS);

  const id = await client.readIdentity();
  assert.equal(id.brand, "MonsGeek");
  assert.equal(id.name, "FUN60 Ultra");
  assert.equal(id.boardId, 2307);
  assert.equal(id.firmwareVersion, "v603");

  const init = await client.command({ kind: "refresh" });
  assert.equal(init.rongyuan?.pollingRateHz, 8000);
  assert.equal(init.rongyuan?.debounceMs, 5);
  assert.equal(init.rongyuan?.sleepTimers?.wirelessSleepSec, 60);
  assert.equal(init.rongyuan?.keymap?.[0]?.usage, 0x29);

  const poll = await client.command({ kind: "rongyuanPolling", hz: 1000 });
  assert.equal(poll.rongyuan?.pollingRateHz, 1000);

  const deb = await client.command({ kind: "rongyuanDebounce", ms: 3 });
  assert.equal(deb.rongyuan?.debounceMs, 3);

  const prof = await client.command({ kind: "rongyuanProfile", profile: 2 });
  assert.equal(prof.rongyuan?.activeProfile, 2);

  const opt = await client.command({
    kind: "rongyuanKbOptions",
    options: { osMode: 1, winLock: true, extra0: 0, extra1: 0 },
  });
  assert.equal(opt.rongyuan?.kbOptions?.osMode, 1);
  assert.equal(opt.rongyuan?.kbOptions?.winLock, true);

  const sleep = await client.command({
    kind: "rongyuanSleep",
    timers: {
      idleSec: 10,
      wirelessSleepSec: 120,
      deepWirelessSleepSec: 600,
      bluetoothSleepSec: 240,
      deepBluetoothSleepSec: 1800,
    },
  });
  assert.equal(sleep.rongyuan?.sleepTimers?.wirelessSleepSec, 120);

  const pwr = await client.command({
    kind: "rongyuanLedPower",
    power: { mainOn: true, sideOn: false },
  });
  assert.equal(pwr.rongyuan?.ledPower?.sideOn, false);

  const lit = await client.command({
    kind: "rongyuanLighting",
    zone: "main",
    params: { mode: 1, speed: 3, brightness: 4, direction: 0, dazzle: false, r: 255, g: 128, b: 0 },
  });
  assert.equal(lit.rongyuan?.mainLighting?.mode, 1);
  assert.equal(lit.rongyuan?.mainLighting?.r, 255);

  const leds = Array.from({ length: 126 }, (_, idx) =>
    idx === 9 ? { r: 255, g: 0, b: 128 } : { r: 0, g: 0, b: 0 },
  );
  const up = await client.command({ kind: "rongyuanUserPicWrite", leds, layer: 0 });
  assert.equal(up.rongyuan?.mainLighting?.mode, 0x0d);
  const upRead = await client.command({ kind: "rongyuanUserPicRead", layer: 0 });
  assert.deepEqual(upRead.rongyuan?.userPic?.[9], { r: 255, g: 0, b: 128 });

  const nextKm = init.rongyuan!.keymap!.map((entry, idx) =>
    idx === 1 ? { kind: 0, modifier: 0, usage: 0x04, extra: 0 } : entry,
  );
  const km = await client.command({ kind: "rongyuanKeymapWrite", entries: nextKm, osLayer: 0 });
  assert.equal(km.rongyuan?.keymap?.[1]?.usage, 0x04);

  const macro = await client.command({
    kind: "rongyuanMacroWrite",
    slot: 1,
    events: [
      { action: "down", hidUsage: 0x04, delayMs: 20 },
      { action: "up", hidUsage: 0x04, delayMs: 35 },
    ],
  });
  assert.equal(macro.rongyuan?.macroEvents?.length, 2);
  const macroRead = await client.command({ kind: "rongyuanMacroRead", slot: 1 });
  assert.equal(macroRead.rongyuan?.macroEvents?.[1]?.delayMs, 35);

  const magSlot = await client.command({
    kind: "rongyuanMagSlotWrite",
    subop: RONGYUAN_MAG_SUBOP.pressTravel,
    slot: 5,
    value: 250,
  });
  assert.equal(magSlot.rongyuan?.magnetism.pressTravel?.[5], 250);

  const keyMode = await client.command({ kind: "rongyuanMagKeyModeSlot", slot: 5, mode: 7 });
  assert.equal(keyMode.rongyuan?.magnetism.keyModes?.[5], 7);

  const gMode = await client.command({ kind: "rongyuanMagGlobalMode", mode: 2 });
  assert.equal(gMode.rongyuan?.magnetism.globalMode, 2);

  await client.close();
});

test("RongyuanKeyboardClient rejects DFU bootloader and marks session faulted on I/O error", async () => {
  const dfu = fakeRongyuanDevice({ vendorId: 0x3151, productId: 0x502a });
  assert.equal(RongyuanKeyboardClient.isSupported(dfu), false);

  const failing = fakeRongyuanDevice({ failOnOp: RONGYUAN_COMMAND.setDebounce });
  const client = new RongyuanKeyboardClient(failing);
  await client.readIdentity();
  await client.command({ kind: "refresh" });
  await assert.rejects(() => client.command({ kind: "rongyuanDebounce", ms: 4 }));
  assert.equal(client.faulted, true);
});
