import { strict as assert } from "node:assert";
import test from "node:test";
import { headsetProfile } from "./headsetProfiles.ts";
import {
  SOUND_PRESETS,
  computePresetCurve,
  curvesMatch,
  resolveBandFrequencies,
} from "./headsetSoundPresets.ts";

test("all 8 sound presets compute valid band gains for PRO X 2 LIGHTSPEED", () => {
  const proX2 = headsetProfile("0x046d:0x0af7");
  assert.equal(proX2.bands, 5);
  assert.deepEqual(proX2.frequencies, [80, 240, 750, 2200, 6600]);
  assert.equal(SOUND_PRESETS.length, 8);

  for (const preset of SOUND_PRESETS) {
    const gains = computePresetCurve(preset.id, proX2);
    assert.equal(gains.length, 5, `${preset.id} band count`);
    for (const gain of gains) {
      assert.ok(Number.isFinite(gain), `${preset.id} finite`);
      assert.ok(gain >= -proX2.limit && gain <= proX2.limit, `${preset.id} within ±${proX2.limit}`);
      assert.ok(Math.abs(gain - Math.round(gain / proX2.step) * proX2.step) < 1e-9, `${preset.id} aligned to step`);
      assert.ok(!Object.is(gain, -0), `${preset.id} avoids -0`);
    }
  }

  assert.deepEqual(computePresetCurve("flat", proX2), [0, 0, 0, 0, 0]);
  assert.deepEqual(computePresetCurve("bass_boost", proX2), [4, 2, 0, 0, 0]);

  const fps = computePresetCurve("fps_footsteps", proX2);
  assert.ok(fps[0]! < 0, "FPS footsteps trims sub-bass");
  assert.ok(fps[3]! > fps[0]!, "FPS footsteps emphasizes presence over bass");

  const treble = computePresetCurve("treble_boost", proX2);
  assert.ok(treble[4]! > treble[0]!, "Treble boost raises high frequencies");

  const night = computePresetCurve("night_soft", proX2);
  assert.ok(night[0]! < 0 && night[4]! < 0, "Night softens both extremes");
});

test("preset band mapping is device-agnostic across 10-band, 6-band, and tight-limit headsets", () => {
  const g522 = headsetProfile("0x046d:0x0b18"); // 10 bands, ±6 dB, step 0.25
  const nova3 = headsetProfile("0x1038:0x12ec"); // 6 bands, ±6 dB, step 0.5, no frequency table

  assert.deepEqual(resolveBandFrequencies(6, []), [32, 111, 384, 1332, 4617, 16000]);

  for (const preset of SOUND_PRESETS) {
    const g522Gains = computePresetCurve(preset.id, g522);
    assert.equal(g522Gains.length, 10);
    for (const gain of g522Gains) {
      assert.ok(gain >= -6 && gain <= 6);
      assert.equal(Math.round(gain / 0.25) * 0.25, gain);
    }

    const nova3Gains = computePresetCurve(preset.id, nova3);
    assert.equal(nova3Gains.length, 6);
    for (const gain of nova3Gains) {
      assert.ok(gain >= -6 && gain <= 6);
      assert.equal(Math.round(gain / 0.5) * 0.5, gain);
    }
  }
});

test("curvesMatch handles exact and rounded step comparisons", () => {
  assert.equal(curvesMatch([4, 2, 0, 0, 0], [4, 2, 0, 0, 0]), true);
  assert.equal(curvesMatch([4, 2, 0, 0, 0], [4, 1, 0, 0, 0]), false);
  assert.equal(curvesMatch([4, 2, 0], [4, 2, 0, 0, 0]), false);
  assert.equal(curvesMatch([], []), false);
});
