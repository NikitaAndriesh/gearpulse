import { strict as assert } from "node:assert";
import test from "node:test";
import { readFileSync } from "node:fs";
import type { DeviceDb, HidppMouseInfo } from "./types.ts";
import { headsetControls, mouseControls } from "./automaticMap.ts";

test("every catalog headset has audio routes and only supported device actions", () => {
  const db: DeviceDb = JSON.parse(readFileSync("src-tauri/data/devices-db.json", "utf8"));
  const headsets = db.devices.filter(d => d.kind === "headset");
  assert.ok(headsets.length > 100);
  for (const device of headsets) {
    const controls = headsetControls(device.capabilities);
    assert.equal(new Set(controls.map(p => p.id)).size, controls.length);
    assert.ok(controls.some(p => p.section === "voice"));
    assert.ok(controls.some(p => p.section === "audio"));
    assert.equal(controls.some(p => p.target === "CAP_EQUALIZER"), device.capabilities.includes("CAP_EQUALIZER"));
    assert.ok(controls.every(p => !p.target || device.capabilities.includes(p.target)));
  }
});

test("a mouse map uses the detected features and includes additional controls", () => {
  const mouse = {buttons: [{cid: 251, allowed: [251], target: 251}], thumbWheelInvert: null,
    dpi: 800, smartShiftSupported: false, hiResScroll: null, invertScroll: null, hostCount: 0} as HidppMouseInfo;
  assert.deepEqual(mouseControls(mouse).map(p => p.id), [251, -3]);
  assert.deepEqual(mouseControls({...mouse, thumbWheelInvert: false, hostCount: 3}).map(p => p.id), [-1,251,-3,-6,-2]);
});
