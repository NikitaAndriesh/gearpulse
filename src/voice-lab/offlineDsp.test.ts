import { strict as assert } from "node:assert";
import test from "node:test";
import { neutral, parseVoice, voiceKeys, voiceProfiles, VoiceFilter } from "../hub/voice.ts";
import { matchPreviewLevels, measureLoudness } from "./loudness.ts";
import { VoiceMeter } from "./dspMetering.ts";
import {
  computeWaveformPeaks,
  encodeWavBytes,
  processVoiceBuffer,
  renderPresetPreview,
} from "./offlineDsp.ts";

const RATE = 48000;

test("all four factory voices round-trip with active nasal EQ, dynamics and noise reduction", () => {
  assert.equal(voiceProfiles.length, 4);
  const settings = new Set<string>();
  for (const [, , voice] of voiceProfiles) {
    const values = voiceKeys.map((key) => voice[key]);
    assert.deepEqual(parseVoice(values), voice);
    assert.ok(voice.nasalGain < 0 && voice.mid > 0 && voice.ratio > 1 && voice.noise > 0);
    settings.add(values.join(","));
  }
  assert.equal(settings.size, 4);
});

test("A/B matches gated speech loudness across level changes, preserving headroom and silence", () => {
  for (const rate of [44100, RATE]) {
    const dry = Float32Array.from({ length: rate * 2 }, (_, i) =>
      i < rate ? 0.1 * Math.sin(2 * Math.PI * 1000 * i / rate) : 0);
    const original = measureLoudness(dry, rate);
    const boosted = measureLoudness(dry.map((x) => x * 5), rate);
    const gains = matchPreviewLevels(original, boosted);
    assert.equal(gains.dry, 1);
    assert.ok(Math.abs(gains.wet - 0.2) < 0.001);
    const quiet = matchPreviewLevels(boosted, { ...original, peak: 0.9 });
    assert.ok(quiet.wet * 0.9 <= 1 && Math.abs(quiet.dry * 5 - quiet.wet) < 0.001);
    assert.deepEqual(matchPreviewLevels(original, measureLoudness(new Float32Array(rate), rate)), {dry: 1, wet: 1});
  }
});

test("processVoiceBuffer mirrors gain, highpass, EQ, gate, and limiter", () => {
  const sine = Float32Array.from({ length: RATE }, (_, i) => 0.3 * Math.sin((2 * Math.PI * 500 * i) / RATE));
  const bypass = processVoiceBuffer(sine, RATE, neutral);
  let maxDiff = 0;
  for (let i = 0; i < sine.length; i++) {
    maxDiff = Math.max(maxDiff, Math.abs(sine[i]! - bypass[i]!));
  }
  assert.ok(maxDiff < 1e-6, `neutral chain should preserve signal, maxDiff=${maxDiff}`);

  const limited = processVoiceBuffer(sine, RATE, { ...neutral, gain: 12, limit: -12 });
  const peak = Math.max(...limited.subarray(RATE / 2));
  assert.ok(peak <= 0.252 && peak > 0.22, `expected limiter ceiling ~0.251, got ${peak}`);

  const subBass = Float32Array.from({ length: RATE }, (_, i) => 0.4 * Math.sin((2 * Math.PI * 40 * i) / RATE));
  const cut = processVoiceBuffer(subBass, RATE, { ...neutral, highpass: 180 });
  const cutPeak = Math.max(...cut.subarray(RATE / 2));
  assert.ok(cutPeak < 0.08, `highpass 180 Hz should strongly attenuate 40 Hz, got ${cutPeak}`);
});

test("nasal EQ applies the requested depth at the selected center and leaves presence intact", () => {
  function response(hz: number, nasalHz: number): number {
    const input = Float32Array.from({ length: RATE }, (_, i) => 0.2 * Math.sin((2 * Math.PI * hz * i) / RATE));
    const output = processVoiceBuffer(input, RATE, { ...neutral, nasalHz, nasalGain: -8 });
    return 20 * Math.log10(Math.max(...output.subarray(RATE / 2)) / Math.max(...input.subarray(RATE / 2)));
  }
  assert.ok(Math.abs(response(560, 560) + 8) < 0.1);
  assert.ok(Math.abs(response(920, 920) + 8) < 0.1);
  assert.ok(response(560, 920) > -1.7);
  assert.ok(response(2800, 560) > -0.2);
});

test("renderPresetPreview differentiates preset silhouettes and computeWaveformPeaks clamps bins", () => {
  const clip = new Float32Array(RATE);
  for (let i = 0; i < RATE; i++) {
    clip[i] = i < RATE / 2 ? 0.005 * Math.sin((2 * Math.PI * 200 * i) / RATE) : 0.4 * Math.sin((2 * Math.PI * 400 * i) / RATE);
  }
  const peaks = computeWaveformPeaks(clip, 32);
  assert.equal(peaks.length, 32);
  assert.ok(peaks[0]! < 0.02);
  assert.ok(peaks[20]! > 0.35);

  const noisyRoom = renderPresetPreview(clip, RATE, { ...neutral, gate: -35, noise: 80, gain: 3 }, 24);
  const natural = renderPresetPreview(clip, RATE, neutral, 24);
  assert.equal(noisyRoom.peaks.length, 24);
  assert.ok(noisyRoom.peaks[2]! < natural.peaks[2]!, "gated preset should silence quiet intro");
});

test("encodeWavBytes writes valid 16-bit mono PCM RIFF/WAVE header", () => {
  const samples = new Float32Array([0, 0.5, -0.5, 1.5, -1.5]);
  const wav = encodeWavBytes(samples, 48000);
  assert.equal(wav.byteLength, 44 + samples.length * 2);
  const ascii = (start: number, len: number): string =>
    String.fromCharCode(...wav.subarray(start, start + len));
  assert.equal(ascii(0, 4), "RIFF");
  assert.equal(ascii(8, 4), "WAVE");
  assert.equal(ascii(12, 4), "fmt ");
  assert.equal(ascii(36, 4), "data");

  const view = new DataView(wav.buffer);
  assert.equal(view.getUint32(24, true), 48000);
  assert.equal(view.getUint16(22, true), 1);
  assert.equal(view.getUint16(34, true), 16);
  assert.equal(view.getInt16(44 + 6, true), 32767);
  assert.equal(view.getInt16(44 + 8, true), -32768);
});

test("VoiceMeter reports gate closure and compressor gain reduction", () => {
  const filter = new VoiceFilter(RATE);
  const meter = new VoiceMeter(filter);
  const quiet = Float32Array.from({ length: 2048 }, () => 0.0005);
  const quietOut = new Float32Array(quiet.length);
  filter.process(quiet, quietOut, { ...neutral, gate: -40 });
  meter.addBlock(quiet, quietOut);
  const quietStats = meter.report();
  assert.equal(quietStats.gateClosed, true);

  const loud = Float32Array.from({ length: 4096 }, (_, i) => 0.7 * Math.sin((2 * Math.PI * 440 * i) / RATE));
  const compSettings = { ...neutral, threshold: -24, ratio: 4 };
  const loudOut = new Float32Array(loud.length);
  filter.process(loud, loudOut, compSettings);
  meter.addBlock(loud, loudOut);
  const loudStats = meter.report();
  assert.equal(loudStats.gateClosed, false);
  assert.ok(loudStats.gainReductionDb < -3, `expected gain reduction < -3 dB, got ${loudStats.gainReductionDb}`);
});
