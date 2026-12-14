import { strict as assert } from "node:assert";
import test from "node:test";
import {
  CURVE_PRESETS,
  evaluatePiecewiseCurve,
  hexToRgbTuple,
  hexToU32Rgb,
  inferHidBrandFromVid,
  matchCurvePreset,
  pickKeyLinkerCandidate,
  rgbTupleToHex,
  shouldBlockWrites,
  supportsKeyLinkerHint,
  u32RgbToHex,
} from "./api.ts";
import { getVendorMessages } from "./i18n.ts";

function collectLeafStrings(obj: Record<string, unknown>, prefix = ""): string[] {
  const keys: string[] = [];
  for (const [k, v] of Object.entries(obj)) {
    const path = prefix ? `${prefix}.${k}` : k;
    if (typeof v === "string" || typeof v === "function") {
      keys.push(path);
    } else if (v && typeof v === "object") {
      keys.push(...collectLeafStrings(v as Record<string, unknown>, path));
    }
  }
  return keys;
}

test("EN and RU vendor i18n dictionaries have matching keys and non-empty text", () => {
  const en = getVendorMessages("en");
  const ru = getVendorMessages("ru");
  const enKeys = collectLeafStrings(en as unknown as Record<string, unknown>).sort();
  const ruKeys = collectLeafStrings(ru as unknown as Record<string, unknown>).sort();
  assert.deepEqual(enKeys, ruKeys);
  assert.ok(en.ble.connectedTo("98:B6:ED:DA:01:79").includes("98:B6:ED:DA:01:79"));
  assert.ok(ru.ble.connectedTo("98:B6:ED:DA:01:79").includes("98:B6:ED:DA:01:79"));
  assert.equal(en.power.sleepMinutes(10), "10 min");
  assert.equal(ru.power.sleepMinutes(10), "10 мин");
});

test("RGB hex/tuple/u32 conversions roundtrip cleanly", () => {
  assert.equal(rgbTupleToHex([255, 0, 16]), "#ff0010");
  assert.deepEqual(hexToRgbTuple("#FF0010"), [255, 0, 16]);
  assert.equal(hexToRgbTuple("invalid"), null);

  assert.equal(u32RgbToHex(0x0011aa55), "#11aa55");
  assert.equal(hexToU32Rgb("#11AA55"), 0x0011aa55);
});

test("Curve presets match and piecewise evaluation is monotonic", () => {
  assert.equal(matchCurvePreset(CURVE_PRESETS.linear!), "linear");
  assert.equal(matchCurvePreset(CURVE_PRESETS.fast!), "fast");
  assert.equal(matchCurvePreset([10, 20, 30, 40]), "custom");
  assert.equal(evaluatePiecewiseCurve(0, CURVE_PRESETS.linear!), 0);
  assert.equal(evaluatePiecewiseCurve(255, CURVE_PRESETS.linear!), 255);
  assert.ok(evaluatePiecewiseCurve(128, CURVE_PRESETS.fast!) > 128);
});

test("Vendor VID routing and safety guard block logic", () => {
  assert.equal(inferHidBrandFromVid(0x3537), "gameSir");
  assert.equal(inferHidBrandFromVid(0x2dc8), "eightBitDo");
  assert.equal(inferHidBrandFromVid(0x413d), "bigBigWonZkm");
  assert.equal(inferHidBrandFromVid(0x37d7), "flydigi");
  assert.equal(inferHidBrandFromVid(0x045e), null);

  assert.equal(supportsKeyLinkerHint(0x045e, 0x028e), true);
  assert.equal(supportsKeyLinkerHint(0x057e, 0x2009), true);
  assert.equal(supportsKeyLinkerHint(0x054c, 0x0ce6), false);

  assert.equal(
    shouldBlockWrites({
      writesBlocked: false,
      receiverUpdateMode: true,
      dfuMode: false,
      jieliUbootMode: false,
      detectedDevices: ["1A34:F517"],
      reasons: ["Manba Receiver Update mode (1A34:F517)"],
    }),
    true,
  );
  assert.equal(
    shouldBlockWrites({
      writesBlocked: false,
      receiverUpdateMode: false,
      dfuMode: false,
      jieliUbootMode: false,
      detectedDevices: [],
      reasons: [],
    }),
    false,
  );
});

test("pickKeyLinkerCandidate auto-connects only one clear KeyLinker pad", () => {
  const dev = (address: string, strong: boolean) => ({
    address,
    name: "",
    rssi: -50,
    isZhixuOui: strong,
    hasKeylinkerService: false,
    hasBlueMfrData: false,
  });
  assert.equal(pickKeyLinkerCandidate([dev("a", false), dev("b", true)])?.address, "b");
  assert.equal(pickKeyLinkerCandidate([dev("a", true), dev("b", true)]), null);
  assert.equal(pickKeyLinkerCandidate([dev("a", false)]), null);
});
