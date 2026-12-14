import { strict as assert } from "node:assert";
import test from "node:test";
import { headsetProfile, fitCurve, stockEqualizer } from "./headsetProfiles.ts";

test("driver-specific EQ limits preserve fractional preset gains", () => {
  const g522 = headsetProfile("0x046d:0x0B18");
  assert.deepEqual(fitCurve([1.75, 2.5, -7], g522).slice(0, 3), [1.75, 2.5, -6]);
  const nova3 = headsetProfile("0x1038:0x12ec");
  assert.deepEqual(fitCurve([4, 2.5, -1.5, 0], nova3), [4, 2.5, -1.5, 0, 0, 0]);
  assert.equal(headsetProfile("0x1038:0x2232").limit, 10);
});

test("empty preset collections and hardware readback are independent", () => {
  assert.equal(headsetProfile("0x03f0:0x02cc").bands, 10);
  const maxwell = headsetProfile("0x3329:0x4b19");
  assert.equal(maxwell.bands, 10);
  assert.equal(maxwell.slots, 10);
  assert.equal(headsetProfile("0x03f0:0x08be").slots, 3);
  assert.equal(headsetProfile("0x046d:0x0af7", [80,240,750,2200,6600]).bands, 5);
  assert.equal(headsetProfile("unknown").bands, 0);
  assert.equal(headsetProfile("unknown", [], 6).bands, 6);
});

test("only supported sleep times are offered", () => {
  assert.deepEqual(headsetProfile("0x054c:0x0fa8").sleep, [0,5,15,30,60,180]);
  assert.ok(headsetProfile("0x3329:0x4b19").sleep?.includes(240));
});

test("hardware-only presets and time limits match the native families", () => {
  const nova = headsetProfile("0x1038:0x12e0");
  assert.equal(nova.slots, 4);
  assert.deepEqual(nova.sleep, [0,1,5,10,15,30,60]);
  assert.equal(headsetProfile("0x0951:0x1718").sleepMax, 30);
  assert.equal(headsetProfile("0x1e7d:0x3a37").sleepMax, 60);
  assert.deepEqual(headsetProfile("0x046d:0x0ac4").sleep, [0,1,2,5,10,15,30]);
});

test("G522 stock curves keep their hardware index and frequency grid", () => {
  const names = ["Default", "Bass Boost", "Gaming", "Gaming - FPS", "Media"];
  assert.equal(stockEqualizer("0x046d:0x0b18", names, 1)?.equalizerPreset, 0);
  assert.equal(stockEqualizer("0x046d:0x0b18", names, 2)?.frequencies?.[5], 1500);
  assert.equal(stockEqualizer("0x046d:0x0b18", names, 3)?.frequencies?.[5], 1250);
  assert.equal(stockEqualizer("0x046d:0x0b18", ["gaming - fps"], 0)?.frequencies?.[5], 1250);
  assert.equal(stockEqualizer("0x046d:0x0b18", names, -1), undefined);
  assert.equal(stockEqualizer("0x046d:0x0af7", names, 2), undefined);
});

test("parametric EQ and ported device profiles expose accurate device bounds", () => {
  const lenovo = headsetProfile("0x17ef:0xa07d");
  assert.deepEqual(lenovo.sleep, [0, 60, 120, 240]);
  assert.equal(lenovo.micLedMax, 1);

  const epos = headsetProfile("0x1395:0x0303");
  assert.equal(epos.noiseMax, 1);

  const a50g4 = headsetProfile("0x9886:0x002c");
  assert.equal(a50g4.parametricEq?.bands, 5);
  assert.equal(a50g4.parametricEq?.edgeShelves, true);

  const nova5 = headsetProfile("0x1038:0x2232");
  assert.equal(nova5.parametricEq?.bands, 10);
  assert.ok(!nova5.parametricEq?.filterTypes.includes("notch"));
});
