import { strict as assert } from "node:assert";
import test from "node:test";
import { neutral, parseVoice, voiceKeys, VoiceFilter, type Voice } from "../hub/voice.ts";
import { analyzeVoice } from "./analyzeVoice.ts";
import { VoiceMeter } from "./dspMetering.ts";
import { processVoiceBuffer } from "./offlineDsp.ts";

const rate = 48000;
const db = (x: number): number => 20 * Math.log10(x);
const rms = (x: Float32Array): number => Math.sqrt(x.reduce((s, v) => s + v * v, 0) / x.length);
const sine = (hz: number, peak = 0.05, seconds = 1): Float32Array =>
  Float32Array.from({ length: rate * seconds }, (_, i) => peak * Math.sin(2 * Math.PI * hz * i / rate));

function render(x: Float32Array, changes: Partial<Voice>, sampleRate = rate): Float32Array {
  const settings = { ...neutral, ...changes };
  const stored = parseVoice(voiceKeys.map(key => settings[key]));
  assert.deepEqual(stored, settings);
  return processVoiceBuffer(x, sampleRate, stored);
}

function near(value: number, expected: number, tolerance = 0.05): void {
  assert.ok(Math.abs(value - expected) <= tolerance, `${value} vs ${expected} +/- ${tolerance}`);
}

function response(x: Float32Array, changes: Partial<Voice>, start = 0.5, end = 1): number {
  const part = (s: Float32Array): number => rms(s.subarray(start * rate, end * rate));
  return db(part(render(x, changes)) / part(x));
}

test("gain scales RMS across the full input range, including float headroom", () => {
  for (const gain of [-12, 6, 18]) near(response(sine(700, 0.25), { gain }), gain);
});

test("low cut attenuates rumble, preserves speech and accepts single-digit cutoffs", () => {
  near(response(sine(40), { highpass: 160 }), -24.1);
  near(response(sine(1000), { highpass: 160 }), 0);
  near(response(sine(5, 0.05, 3), { highpass: 5 }, 1, 3), -3);
});

for (const [key, hz] of [["low", 150], ["mid", 1800], ["high", 7000]] as const) {
  test(`${key} applies boost and cut at ${hz} Hz`, () => {
    for (const amount of [-12, 6]) near(response(sine(hz), { [key]: amount }), amount);
    near(response(sine(hz === 150 ? 7000 : 100), { [key]: 6 }), 0, 0.1);
  });
}

test("nasal frequency moves the notch, leaving other frequencies intact", () => {
  const x = sine(950);
  near(response(x, { nasalHz: 950, nasalGain: -9 }), -9);
  assert.ok(response(x, { nasalHz: 400, nasalGain: -9 }) > -0.6);
  assert.ok(render(x, { nasalHz: 1200 }).every((v, i) => v === x[i]));
});

test("nasal cut stores attenuation and rejects positive boost", () => {
  near(response(sine(560), { nasalGain: -12 }), -12);
  assert.equal(parseVoice(voiceKeys.map(k => k === "nasalGain" ? 3 : neutral[k])), null);
});

test("NR lowers pink noise progressively at 48 kHz and fallback rates", () => {
  let seed = 57;
  const octaves = new Float32Array(12);
  const x = Float32Array.from({ length: rate }, (_, i) => {
    const band = Math.min(11, 31 - Math.clz32((i + 1) & -(i + 1)));
    seed = (1664525 * seed + 1013904223) >>> 0;
    octaves[band] = 0.001 * (seed / 2147483648 - 1);
    return octaves.reduce((sum, v) => sum + v, 0);
  });
  for (const sr of [48000, 44100]) {
    const tail = (noise: number): number => rms(render(x, { noise }, sr).subarray(24000));
    assert.ok(tail(90) < tail(45) && tail(45) < 0.85 * tail(0));
  }
});

test("NR re-enable cannot replay buffered speech from before bypass", () => {
  const filter = new VoiceFilter(rate);
  const out = new Float32Array(2400);
  const silence = new Float32Array(out.length);
  const on = { ...neutral, noise: 50 };
  try {
    filter.process(sine(500, 0.4, 0.05), out, on);
    filter.process(silence, out, neutral);
    filter.process(silence, out, on);
    assert.equal(rms(out), 0);
  } finally { filter.dispose(); }
});

test("expander threshold changes pauses without gating speech", () => {
  const x = sine(600, 0.002);
  near(response(x, { gate: -40 }), -20);
  near(response(x, { gate: -65 }), 0);
  near(response(sine(600), { gate: -40 }), 0);
});

const compressor = { threshold: -30, ratio: 4, attack: 1, release: 20 };
const steady = (level: number): Float32Array => sine(1000, Math.SQRT2 * 10 ** (level / 20));

test("compressor threshold moves the gain reduction onset in RMS dB", () => {
  near(response(steady(-18), compressor), -9);
  near(response(steady(-18), { ...compressor, threshold: -12 }), 0);
});

test("compressor ratio scales above-threshold dynamic range", () => {
  for (const ratio of [1, 2, 4, 12]) {
    const output = (level: number): number => level + response(steady(level), { ...compressor, ratio });
    near(output(-8) - output(-20), 12 / ratio);
  }
});

test("attack determines transient reduction", () => {
  const x = steady(-8);
  const initial = (attack: number): number => response(x, { ...compressor, attack }, 0.01, 0.02);
  assert.ok(initial(1) < initial(60) - 7);
});

test("release determines post-burst recovery", () => {
  const x = steady(-42);
  x.set(steady(-8).subarray(0, rate / 2));
  const recovered = (release: number): number => response(x, { ...compressor, release }, 0.75, 0.8);
  assert.ok(recovered(20) > recovered(500) + 4);
});

for (const [key, frequencies] of [["pop", [75]], ["ess", [5000, 7000, 9000]]] as const) {
  test(`${key} attenuates quiet and loud bursts selectively`, () => {
    for (const hz of frequencies) {
      for (const peak of [0.025, 0.5]) {
        const x = new Float32Array(rate);
        x.set(sine(hz, peak, 0.1), rate / 4);
        const amount = (v: number): number => response(x, { [key]: v }, 0.27, 0.34);
        assert.ok(amount(100) < -2 && amount(100) < amount(50) && amount(50) < 0, `${hz} Hz, peak ${peak}, ${amount(100)} dB`);
      }
    }
    near(response(sine(1000, 0.2), { [key]: 100 }), 0, 0.2);
  });
}

test("limiter caps both polarities and meter remembers the deepest reduction within a block", () => {
  const x = new Float32Array(128);
  x[0] = 1;
  x[1] = -1;
  const y = new Float32Array(x.length);
  const filter = new VoiceFilter(rate);
  const meter = new VoiceMeter(filter);
  filter.process(x, y, { ...neutral, limit: -18 });
  meter.addBlock(x, y);
  const report = meter.report();
  near(db(Math.max(...y)), -18);
  near(db(-Math.min(...y)), -18);
  near(report.outputDb, db(rms(y)));
  near(report.gainReductionDb, -18);
});

test("Radio emphasizes the voice band over bass and high treble", () => {
  const gain = (hz: number): number => response(sine(hz), { fx: 1 });
  assert.ok(gain(900) > gain(50) + 10 && gain(900) > gain(12000) + 8);
});

test("Robot modulates the carrier into 44 Hz sidebands", () => {
  const y = render(sine(1000, 0.4), { fx: 2 });
  const amp = (hz: number): number =>
    2 * y.reduce((s, v, i) => s + v * Math.sin(2 * Math.PI * hz * i / rate), 0) / rate;
  near(amp(956), 0.2, 0.001);
  near(amp(1044), 0.2, 0.001);
  near(amp(1000), 0, 0.001);
});

test("neutral, FX off and disabled dynamics null against a sweep, including after an active block", () => {
  const x = Float32Array.from({ length: rate }, (_, i) => 1.3 * Math.sin(Math.PI * 16000 * (i / rate) ** 2));
  assert.ok(render(x, { fx: 0, threshold: -48, attack: 60, release: 500 }).every((v, i) => v === x[i]));
  const y = new Float32Array(rate);
  for (const previous of [{ ...compressor }, { gate: -15 }, { fx: 1, limit: -12 }]) {
    const filter = new VoiceFilter(rate);
    filter.process(previous.gate ? new Float32Array(rate) : x, y, { ...neutral, ...previous });
    filter.process(x, y, neutral);
    assert.ok(y.every((v, i) => v === x[i]));
  }
});

test("Auto-tune produces a reloadable profile without special effects", () => {
  const { recommended } = analyzeVoice(sine(550), rate);
  assert.deepEqual(parseVoice(voiceKeys.map(k => recommended[k])), recommended);
  assert.equal(recommended.fx, 0);
});
