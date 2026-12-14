import { strict as assert } from "node:assert";
import test from "node:test";
import { VoiceFilter, neutral, parseVoice, voiceKeys, type Voice } from "./voice.ts";

const rate = 48000;
function level(hz: number, peak: number, settings: Partial<Voice>): number {
  const processor = new VoiceFilter(rate);
  const input = Float32Array.from({ length: rate }, (_, i) => peak * Math.sin((i * 2 * Math.PI * hz) / rate));
  const out = new Float32Array(rate);
  try {
    processor.process(input, out, { ...neutral, ...settings });
  } finally {
    processor.dispose();
  }
  return Math.sqrt(out.slice(rate / 2).reduce((sum, v) => sum + v * v, 0) / (rate / 2));
}

test("bypass preserves samples and soft downward expander attenuates quiet input without chopping", () => {
  assert.ok(Math.abs(level(500, 0.2, {}) - 0.2 / Math.SQRT2) < 0.00001);

  // Quiet tone (-60 dBFS) below -40 dB expander threshold should attenuate toward -18 dB floor, not mute to 0.
  const quietOut = level(500, 0.001, { gate: -40 });
  const quietIn = 0.001 / Math.SQRT2;
  assert.ok(quietOut < quietIn * 0.25 && quietOut > quietIn * 0.08, `quietOut=${quietOut}, quietIn=${quietIn}`);

  // Speech above threshold passes untouched.
  assert.ok(level(500, 0.2, { gate: -40 }) > 0.13);

  // 150 ms hold prevents chopping brief dips (100 ms dip after speech stays open).
  const processor = new VoiceFilter(rate);
  const seg = new Float32Array(Math.round(rate * 0.35));
  for (let i = 0; i < seg.length; i++) {
    const t = i / rate;
    const amp = t < 0.15 || t >= 0.25 ? 0.2 : 0.001;
    seg[i] = amp * Math.sin(2 * Math.PI * 300 * t);
  }
  const out = new Float32Array(seg.length);
  try {
    processor.process(seg, out, { ...neutral, gate: -40 });
  } finally {
    processor.dispose();
  }
  // Midpoint of the 100 ms dip (~0.20s) is well inside 150 ms hold, so it is not chopped.
  const dipSample = Math.max(...Array.from(out.subarray(Math.round(rate * 0.19), Math.round(rate * 0.21)), Math.abs));
  assert.ok(dipSample > 0.0008, `expected 150ms hold to keep dip unchopped, got ${dipSample}`);
});

test("voice dynamics reduce loud peaks and RNNoise suppresses broadband noise", () => {
  assert.ok(level(500, 0.7, { ratio: 6, threshold: -20 }) < 0.2);

  // Broadband noise at -46 dBFS RMS (RNNoise preserves pitched voice tones and suppresses noise).
  const processor = new VoiceFilter(rate);
  let state = 1337;
  const noise = Float32Array.from({ length: rate }, () => {
    state = (1664525 * state + 1013904223) >>> 0;
    return ((state / 0xffffffff) * 2 - 1) * 0.00866;
  });
  const out = new Float32Array(rate);
  try {
    processor.process(noise, out, { ...neutral, noise: 90 });
  } finally {
    processor.dispose();
  }
  const outRms = Math.sqrt(out.slice(rate / 2).reduce((sum, v) => sum + v * v, 0) / (rate / 2));
  assert.ok(outRms < 0.0015, `expected broadband noise RMS < 0.0015, got ${outRms}`);

  assert.ok(level(500, 0.8, { limit: -12 }) <= 0.252);
});

test("sibilance and plosive attenuation target different bands", () => {
  assert.ok(level(9000, 0.5, { ess: 90 }) < level(9000, 0.5, {}) * 0.74);
  assert.ok(level(75, 0.6, { pop: 90 }) < level(75, 0.6, {}) * 0.7);
  assert.ok(level(1000, 0.3, { pop: 90 }) > 0.18);
});

test("radio and robot effects change the output and parseVoice accepts +18 dB gain", () => {
  for (const fx of [1, 2]) {
    assert.ok(Math.abs(level(300, 0.3, { fx }) - level(300, 0.3, {})) > 0.01);
  }
  const vals = voiceKeys.map((k) => (k === "gain" ? 15 : neutral[k]));
  const parsed = parseVoice(vals);
  assert.ok(parsed !== null && parsed.gain === 15);
});

test("parseVoice retains legacy preset values and validates the appended nasal controls", () => {
  const legacy = [6, 2, 3, -1, 90, 25, -48, -26, 2, 10, 150, 15, 20, -3, 0];
  const parsed = parseVoice(legacy);
  assert.deepEqual(parsed, {
    ...neutral, gain: 6, low: 2, mid: 3, high: -1, highpass: 90, noise: 25,
    gate: -48, threshold: -26, ratio: 2, attack: 10, release: 150, pop: 15, ess: 20, limit: -3,
  });
  assert.equal(parsed?.nasalGain, 0);
  assert.equal(parseVoice([...legacy, 750, -6])?.nasalHz, 750);
  assert.equal(parseVoice([...legacy, 750, -6])?.nasalGain, -6);
  assert.equal(parseVoice([...legacy, 750, 1]), null);
  assert.equal(parseVoice([...legacy, 2000, -6]), null);
  assert.equal(parseVoice([...legacy, 750]), null);
});
