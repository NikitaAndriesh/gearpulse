import assert from "node:assert/strict";
import test from "node:test";
import { ATK_ADVANCED_MODE, ATK_LIGHT_ZONE, ATK_SLEEP_NEVER, atkKeyboardProduct } from "@openmouse/keyboard-protocol/atk";
import { AtkKeyboardClient, atkCapabilities, atkKeycodeLegend } from "./atk-keyboard.ts";
import { FakeAtkBoard } from "./preview/atk-preview.ts";

function hidDevice(vendorId: number, productId: number, usagePage = 0xff60, usage = 0x61): HIDDevice {
  return {
    vendorId,
    productId,
    productName: "ATK Keyboard",
    opened: false,
    collections: [{ usagePage, usage, inputReports: [], outputReports: [], featureReports: [], children: [] }],
  } as unknown as HIDDevice;
}

test("AtkKeyboardClient.isSupported claims catalogued 0x373b boards on 0xFF60:0x61 only", () => {
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x373b, 0x105c)), true);
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x373b, 0x1044)), true);
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x373b, 0x1254)), true);
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x373b, 0x105c, 0x0001, 0x0006)), false);
  // Uncatalogued 0x373b PID (e.g. QMK-based Hex80) is left for generic VIA.
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x373b, 0xffff)), false);
  assert.equal(AtkKeyboardClient.isSupported(hidDevice(0x3434, 0x105c)), false);
});

test("atkCapabilities maps matrix, travel limits, wireless mode, and firmware version", () => {
  const mad68 = atkKeyboardProduct(0x105c)!;
  const rs8Neo = atkKeyboardProduct(0x1254)!;
  const a87Wireless = atkKeyboardProduct(0x1242)!;

  const baseState = {
    productId: 0x105c,
    protocolVersion: 9,
    travelLimits: null,
    deadZone: { top: 0.016, bottom: 0.016 },
    feature: null,
    gameMode: false,
    aiMatch: false,
    bottomOptimize: false,
    reportRate: 8000,
    sleepSeconds: 300,
    light: null,
  };

  const madCaps = atkCapabilities(mad68, baseState, "1.06");
  assert.equal(madCaps.hasMatrix, true);
  assert.equal(madCaps.rows, 5);
  assert.equal(madCaps.cols, 15);
  assert.equal(madCaps.hasTravelLimits, false);
  assert.equal(madCaps.isWireless, false);
  assert.equal(madCaps.isFirmwareV2, false);
  assert.equal(madCaps.supportsKeymapRead, true);
  assert.equal(madCaps.supportsKeymapWrite, false);
  assert.equal(madCaps.supportsLayers, false);
  assert.equal(madCaps.supportsMacros, false);
  assert.equal(madCaps.supportsBatteryHid, false);

  const neoCaps = atkCapabilities(rs8Neo, { ...baseState, productId: 0x1254, travelLimits: { travelMax: 4, travelMin: 0.1, travelStep: 0.01, rtMax: 2, rtMin: 0.05, rtStep: 0.01 } }, "2.10");
  assert.equal(neoCaps.hasMatrix, false);
  assert.equal(neoCaps.supportsKeymapRead, false);
  assert.equal(neoCaps.supportsPerKeyLighting, false);
  assert.equal(neoCaps.hasTravelLimits, true);
  assert.equal(neoCaps.isFirmwareV2, true);

  const wirelessCaps = atkCapabilities(a87Wireless, { ...baseState, productId: 0x1242 }, "2.10");
  assert.equal(wirelessCaps.isWireless, true);
  assert.equal(wirelessCaps.hasMatrix, true);
});

test("atkKeycodeLegend decodes basic and layer QMK keycodes", () => {
  assert.equal(atkKeycodeLegend(0x0004).label, "A");
  assert.equal(atkKeycodeLegend(0x5221).label, "MO(1)");
  assert.equal(atkKeycodeLegend(0).label, "—");
});

test("AtkKeyboardClient reads and updates settings, travel, lighting, and advanced keys", async () => {
  const board = new FakeAtkBoard(0);
  const client = new AtkKeyboardClient(board as unknown as HIDDevice);

  const identity = await client.readIdentity();
  assert.equal(identity.brand, "ATK");
  assert.equal(identity.name, "MADLIONS MAD68 HE");
  assert.equal(identity.firmwareVersion, "2.10");

  const initial = (await client.command({ kind: "refresh" })).atk!;
  assert.equal(initial.capabilities.hasMatrix, true);
  assert.equal(initial.capabilities.isFirmwareV2, true);
  assert.equal(initial.keymap?.length, 75);
  assert.equal(initial.keymap?.[16], 0x0014); // Q at (1, 1)

  const polling = (await client.command({ kind: "atkPolling", hz: 4000 })).atk!;
  assert.equal(polling.state.reportRate, 4000);

  const sleep = (await client.command({ kind: "atkSleep", seconds: ATK_SLEEP_NEVER })).atk!;
  assert.equal(sleep.state.sleepSeconds, ATK_SLEEP_NEVER);

  const dz = (await client.command({ kind: "atkDeadZone", zone: { top: 0.05, bottom: 0.08 } })).atk!;
  assert.deepEqual(dz.state.deadZone, { top: 0.05, bottom: 0.08 });

  const feature = (await client.command({ kind: "atkFeature", change: { winLock: 1, nkro: 1 } })).atk!;
  assert.equal(feature.state.feature?.winLock, 1);
  assert.equal(feature.state.feature?.nkro, 1);

  const flag = (await client.command({ kind: "atkFlag", flag: "aiMatch", enabled: true })).atk!;
  assert.equal(flag.state.aiMatch, true);

  const light = (await client.command({ kind: "atkLight", config: { effect: 3, speed: 100, brightness: 200, colorful: false, color: [10, 20, 30] } })).atk!;
  assert.deepEqual(light.state.light?.color, [10, 20, 30]);

  const zone = (await client.command({ kind: "atkZoneLight", zone: ATK_LIGHT_ZONE.logo, light: { effect: 2, colorful: false, brightness: 150, speed: 64, color: [255, 0, 128] } })).atk!;
  assert.deepEqual(zone.zoneLights[ATK_LIGHT_ZONE.logo]?.color, [255, 0, 128]);

  const keyLight = (await client.command({ kind: "atkKeyLight", keys: [16], color: [12, 34, 56] })).atk!;
  assert.deepEqual(keyLight.keyLights[16], [12, 34, 56]);

  const travel = (await client.command({
    kind: "atkSetTravel",
    keys: [{ row: 1, col: 1 }],
    travelMm: 0.45,
    rapidTrigger: { enabled: true, press: 0.15, release: 0.2 },
  })).atk!;
  assert.equal(travel.keyTravel["1:1"]?.travelMm, 0.45);
  assert.deepEqual(travel.keyTravel["1:1"]?.rapidTrigger, { enabled: true, press: 0.15, release: 0.2 });

  const adv = (await client.command({
    kind: "atkSetAdvanced",
    index: 1,
    write: { mode: ATK_ADVANCED_MODE.socdNeutral, point: 0.8, rt: true, key1: [2, 1], key2: [2, 3], layer: 0 },
  })).atk!;
  assert.equal(adv.advancedKeys[1]?.mode, ATK_ADVANCED_MODE.socdNeutral);

  const cleared = (await client.command({ kind: "atkClearAdvanced", index: 1 })).atk!;
  assert.equal(cleared.advancedKeys[1]?.mode, ATK_ADVANCED_MODE.none);

  const mt = (await client.command({ kind: "atkSetMt", index: 0, tap: 0x04, hold: 0xe0, delayMs: 180 })).atk!;
  assert.equal(mt.lastTapDanceNote, "MT slot 1");

  const tgl = (await client.command({ kind: "atkSetTgl", index: 2, key: 0x05, delayMs: 250 })).atk!;
  assert.equal(tgl.lastTapDanceNote, "TGL slot 3");

  const dks = (await client.command({ kind: "atkSetDks", index: 3, codes: [0x04, 0x05], top: 0.4, bottom: 3.0 })).atk!;
  assert.equal(dks.lastTapDanceNote, "DKS slot 4");

  await assert.rejects(() => client.command({ kind: "atkPolling", hz: 125 }), RangeError);
  await assert.rejects(() => client.command({ kind: "atkSetTravel", keys: [], travelMm: 1.0 }), RangeError);
  await assert.rejects(() => client.command({ kind: "atkSetTravel", keys: [{ row: 99, col: 0 }], travelMm: 1.0 }), RangeError);
  await assert.rejects(() => client.command({ kind: "atkSetAdvanced", index: 25, write: { mode: 1 } }), RangeError);
  await assert.rejects(() => client.command({ kind: "system", value: 0 }), /different keyboard brand/);

  await client.close();
});
