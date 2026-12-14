import { strict as assert } from "node:assert";
import test from "node:test";
import { neutral, voiceProfiles, VoiceFilter } from "../hub/voice.ts";
import { analyzeVoice } from "./analyzeVoice.ts";
import { VoiceMeter } from "./dspMetering.ts";

function rms(signal: Float32Array): number {
  return Math.sqrt(signal.reduce((sum, x) => sum + x * x, 0) / signal.length);
}

function roomAndSpeech(rate: number, floorDb: number): Float32Array {
  let state = 1234;
  const scale = Math.sqrt(3) * 10 ** (floorDb / 20);
  return Float32Array.from({ length: rate }, (_, i) => {
    state = (1664525 * state + 1013904223) >>> 0;
    const t = i / rate;
    const speech = t >= 0.25 && t < 0.7
      ? 0.023 * Math.sin(2 * Math.PI * 180 * t) + 0.01 * Math.sin(2 * Math.PI * 540 * t)
      : 0;
    return speech + scale * (2 * state / 0xffffffff - 1);
  });
}

test("expander alone cuts room noise by 15 dB, passes speech and protects short dips", () => {
  for (const rate of [44100, 48000]) {
    const input = roomAndSpeech(rate, -59);
    const output = new Float32Array(input.length);
    const filter = new VoiceFilter(rate);
    const settings = { ...neutral, gate: -51 };
    try {
      for (let i = 0; i < input.length; i += 128) {
        filter.process(input.subarray(i, i + 128), output.subarray(i, i + 128), settings);
      }
    } finally {
      filter.dispose();
    }
    const gainDb = (start: number, end: number): number => {
      const segment = (x: Float32Array): Float32Array => x.subarray(start * rate, end * rate);
      return 20 * Math.log10(rms(segment(output)) / rms(segment(input)));
    };
    assert.ok(gainDb(0.18, 0.25) <= -15, "room noise before speech");
    assert.ok(gainDb(0.26, 0.7) > -0.1, "voiced segment");
    assert.ok(gainDb(0.7, 0.78) > -0.1, "word ending");
    assert.ok(gainDb(0.88, 0.96) <= -15, "noise in the following pause");
  }
});

test("factory thresholds and Auto-tune account for input gain and the room floor", () => {
  for (const [name, , preset] of voiceProfiles) {
    const margin = preset.gate - preset.gain - (-59);
    assert.ok(margin >= 6 && margin <= 10, name);
  }
  for (const floor of [-77, -61, -55]) {
    const { recommended, metrics } = analyzeVoice(roomAndSpeech(48000, floor), 48000);
    const margin = recommended.gate - recommended.gain - metrics.noiseFloorDb;
    assert.ok(margin >= 6 && margin <= 10, `floor ${floor}, margin ${margin}`);
  }
});

test("meter follows the running gate through speech, hysteresis, hold and silence", () => {
  const filter = new VoiceFilter(48000);
  const meter = new VoiceMeter(filter);
  const settings = { ...neutral, gate: -51 };
  const input = new Float32Array(128);
  const output = new Float32Array(128);
  function reportAfter(db: number, intervals: number): boolean {
    input.fill(10 ** (db / 20));
    let closed = false;
    for (let i = 0; i < intervals; i++) {
      for (let block = 0; block < 12; block++) {
        filter.process(input, output, settings);
        meter.addBlock(input, output);
      }
      closed = meter.report().gateClosed;
    }
    return closed;
  }
  assert.equal(reportAfter(-35, 4), false);
  assert.equal(reportAfter(-52, 6), false, "within hysteresis after speech");
  assert.equal(reportAfter(-89, 2), false, "64 ms hold");
  assert.equal(reportAfter(-89, 3), true, "160 ms into silence");
  assert.equal(reportAfter(-52, 6), true, "below the reopening threshold");
  assert.equal(reportAfter(-35, 1), false);
});
