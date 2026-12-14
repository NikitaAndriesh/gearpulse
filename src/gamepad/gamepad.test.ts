import { strict as assert } from "node:assert";
import test from "node:test";
import { existsSync } from "node:fs";
import { applyStickCurve, mergeGamepads } from "./logic.ts";
import { GAMEPAD_LAYOUTS } from "./layouts.ts";
import type { GamepadInfo } from "./types.ts";
import type { UnifiedWirelessDevice } from "../hub/types.ts";

function makeGamepad(partial: Partial<GamepadInfo>): GamepadInfo {
  return {
    id: "xinput:045E:028E:slot0",
    name: "Manba One",
    detectedModel: "Third-Party XInput Controller",
    brand: "Manba",
    family: "manbaOne",
    transport: "dongle24G",
    via: "2.4 GHz / XInput 1",
    vendorId: 0x045e,
    productId: 0x028e,
    xinputSlot: 0,
    hidPath: null,
    containerId: null,
    batteryKey: null,
    batteryPercent: null,
    batteryLevel: null,
    charging: false,
    connected: true,
    cloneSuspected: true,
    modelOverride: "Manba One",
    suggestedModels: ["Manba One"],
    btFullReportUnlocked: false,
    pollingRateHz: 250,
    capabilities: {
      rumble: true,
      impulseTriggers: false,
      adaptiveTriggers: false,
      lightbarRgb: false,
      playerLeds: false,
      muteLed: false,
      gyro: false,
      touchpad: false,
      backPaddles: 4,
      onboardScreenConfig: true,
      btUnlockRequired: false,
      sdlMappingFound: true,
    },
    usbDescriptor: null,
    ...partial,
  };
}

test("mergeGamepads deduplicates Bluetooth DualSense battery card with native GamepadInfo", () => {
  const existing: UnifiedWirelessDevice[] = [
    {
      key: "ps:0CE6:12345",
      model: "DualSense",
      name: "DualSense",
      kind: "controller",
      via: "Bluetooth",
      percent: 75,
      charging: false,
      asleep: false,
      connected: true,
      timeToEmptyMin: null,
      headsetId: null,
    },
  ];
  const gp = makeGamepad({
    id: "hid:054C:0CE6:12345",
    name: "DualSense Wireless Controller",
    detectedModel: "DualSense Wireless Controller",
    brand: "Sony",
    family: "dualSense",
    transport: "bluetooth",
    via: "Bluetooth",
    vendorId: 0x054c,
    productId: 0x0ce6,
    batteryKey: "ps:0CE6:12345",
    batteryPercent: 75,
    modelOverride: null,
  });

  const merged = mergeGamepads(existing, [gp]);
  assert.equal(merged.length, 1);
  assert.equal(merged[0]?.gamepadId, gp.id);
  assert.equal(merged[0]?.percent, 75);
  assert.equal(merged[0]?.key, "ps:0CE6:12345");
});

test("mergeGamepads deduplicates Xbox BLE battery card by ContainerId", () => {
  const cid = "{AABBCCDD-0000-1111-2222-333344445555}";
  const existing: UnifiedWirelessDevice[] = [
    {
      key: `bt:${cid}`,
      model: "Xbox Wireless Controller",
      name: "Xbox Wireless Controller",
      kind: "controller",
      via: "Bluetooth",
      percent: 80,
      charging: false,
      asleep: false,
      connected: true,
      timeToEmptyMin: null,
      headsetId: null,
    },
  ];
  const gp = makeGamepad({
    id: `xinput:045E:0B13:${cid}`,
    name: "Xbox Wireless Controller",
    detectedModel: "Xbox Wireless Controller",
    brand: "Microsoft",
    family: "xboxSeries",
    transport: "bluetooth",
    via: "Bluetooth",
    vendorId: 0x045e,
    productId: 0x0b13,
    containerId: cid,
    modelOverride: null,
  });

  const merged = mergeGamepads(existing, [gp]);
  assert.equal(merged.length, 1);
  assert.equal(merged[0]?.gamepadId, gp.id);
  assert.equal(merged[0]?.percent, 80);
});

test("applyStickCurve enforces inner deadzone, outer cap, and non-linear curve", () => {
  const linear = {
    innerDeadzone: 0.1,
    outerDeadzone: 0.9,
    curve: "linear" as const,
    radialDeadzone: true,
  };
  assert.deepEqual(applyStickCurve([0.05, 0.05], linear), [0, 0]);
  const edge = applyStickCurve([0.9, 0], linear);
  assert.ok(Math.abs(edge[0] - 1.0) < 1e-6);

  const smooth = { ...linear, curve: "smooth" as const };
  const mid = applyStickCurve([0.5, 0], smooth);
  assert.ok(mid[0] > 0 && mid[0] < 0.5);
});

test("every gamepad front/back schematic PNG exists and has valid hotspot bounds", () => {
  for (const layout of GAMEPAD_LAYOUTS) {
    const ids = new Set<number>();
    assert.ok(existsSync(new URL(`../../public/devices/${layout.photo}.png`, import.meta.url)));
    assert.equal(layout.views.length, 2);
    for (const view of layout.views) {
      assert.ok(existsSync(new URL(`../../public/devices/${view.image}.png`, import.meta.url)));
      for (const point of view.points) {
        assert.ok(point.xy.every((p) => p >= 0 && p <= 100));
        assert.ok(!ids.has(point.id), `duplicate point id ${point.id} in ${layout.photo}`);
        ids.add(point.id);
      }
    }
  }
});
