import { strict as assert } from "node:assert";
import { existsSync, readFileSync } from "node:fs";
import test from "node:test";
import { parseVoice, voiceKeys } from "../hub/voice.ts";
import { analyzeVoice, formatAutoTuneSummary } from "./analyzeVoice.ts";
import { processVoiceBuffer } from "./offlineDsp.ts";

const RATE = 48000;

function lcg(seed: number): () => number {
  let state = seed >>> 0;
  return () => {
    state = (1664525 * state + 1013904223) >>> 0;
    return state / 0xffffffff;
  };
}

function makeSineWithNoise(
  durationSec: number,
  speechAmp: number,
  noiseAmp: number,
  speechStartSec = 1.0,
  speechEndSec = 3.0,
): Float32Array {
  const total = Math.round(durationSec * RATE);
  const out = new Float32Array(total);
  const rand = lcg(42);
  for (let i = 0; i < total; i++) {
    const t = i / RATE;
    const white = (rand() * 2 - 1) * noiseAmp;
    const voice =
      t >= speechStartSec && t < speechEndSec
        ? speechAmp * (0.7 * Math.sin(2 * Math.PI * 220 * t) + 0.3 * Math.sin(2 * Math.PI * 550 * t))
        : 0;
    out[i] = voice + white;
  }
  return out;
}

test("analyzeVoice targets -20 dBFS RMS with clean gain, gentle/off compression, HP 70-90 Hz, and expander relative to post-gain noise", () => {
  // Quiet speech (~ -32 dBFS RMS) with quiet room floor (~ -60 dBFS)
  const signal = makeSineWithNoise(4.0, 0.036, 0.0018, 1.0, 3.2);
  const res = analyzeVoice(signal, RATE);
  assert.equal(res.metrics.hasSpeech, true);
  assert.equal(res.metrics.isClipping, false);
  assert.ok(res.metrics.noiseFloorDb <= -52 && res.metrics.noiseFloorDb >= -66, `noiseFloor=${res.metrics.noiseFloorDb}`);
  assert.ok(res.metrics.speechRmsDb >= -36 && res.metrics.speechRmsDb <= -28, `speechRms=${res.metrics.speechRmsDb}`);

  // Clean gain brings speech to ~ -20 dBFS without heavy compression or EQ/FX
  const postSpeech = res.metrics.speechRmsDb + res.recommended.gain;
  assert.ok(postSpeech >= -22 && postSpeech <= -18, `expected post-gain speech near -20 dBFS, got ${postSpeech}`);
  assert.ok(res.recommended.ratio <= 2, `ratio must be <= 2:1, got ${res.recommended.ratio}`);
  assert.equal(res.recommended.ratio, 1, "low-crest steady voice should not enable compressor");
  assert.ok(res.recommended.highpass >= 70 && res.recommended.highpass <= 90);
  assert.equal(res.recommended.pop, 0);
  assert.equal(res.recommended.ess, 0);
  assert.equal(res.recommended.low, 0);
  assert.equal(res.recommended.nasalGain, 0);
  assert.equal(res.recommended.mid, 0);
  assert.equal(res.recommended.high, 0);
  assert.equal(res.recommended.fx, 0);
  assert.ok(res.recommended.limit <= -3);

  // Expander threshold sits above post-gain noise floor and well below post-gain speech
  const postNoise = res.metrics.noiseFloorDb + res.recommended.gain;
  assert.ok(
    res.recommended.gate > postNoise && res.recommended.gate < postSpeech - 10,
    `expander ${res.recommended.gate} should sit between postNoise ${postNoise} and postSpeech ${postSpeech}`,
  );
  // Light NR in quiet room
  assert.ok(res.recommended.noise > 0 && res.recommended.noise <= 50, `expected light NR, got ${res.recommended.noise}`);
  assert.ok(parseVoice(voiceKeys.map((k) => res.recommended[k])) !== null);

  const enSummary = formatAutoTuneSummary(res, "en");
  const ruSummary = formatAutoTuneSummary(res, "ru");
  assert.match(enSummary, /Background noise -\d+ dB/);
  assert.match(ruSummary, /Фоновый шум -\d+ дБ/);
});

test("analyzeVoice uses gentle <=2:1 compression with slow attack/release only for high-crest dynamics", () => {
  const total = Math.round(4.0 * RATE);
  const signal = new Float32Array(total);
  const rand = lcg(7);
  for (let i = 0; i < total; i++) {
    const t = i / RATE;
    const noise = (rand() * 2 - 1) * 0.001;
    // Steady -30 dBFS speech with brief -8 dBFS bursts every 0.6s -> high crest factor (> 16 dB)
    const inBurst = t >= 0.8 && t < 3.4 && (t % 0.6) < 0.05;
    const amp = t >= 0.8 && t < 3.4 ? (inBurst ? 0.38 : 0.04) : 0;
    signal[i] = noise + amp * Math.sin(2 * Math.PI * 300 * t);
  }
  const res = analyzeVoice(signal, RATE);
  assert.equal(res.metrics.hasSpeech, true);
  assert.ok(res.metrics.crestFactorDb >= 13, `crest=${res.metrics.crestFactorDb}`);
  assert.equal(res.recommended.ratio, 2);
  assert.ok(res.recommended.attack >= 10 && res.recommended.attack <= 20, `attack=${res.recommended.attack}`);
  assert.ok(res.recommended.release >= 150 && res.recommended.release <= 250, `release=${res.recommended.release}`);
  const postSpeech = res.metrics.speechRmsDb + res.recommended.gain;
  assert.ok(res.recommended.threshold >= postSpeech, `threshold ${res.recommended.threshold} should sit above postSpeech ${postSpeech}`);
});

test("analyzeVoice detects clipping and suggests negative input gain and protective limiter", () => {
  const signal = makeSineWithNoise(3.0, 1.35, 0.001, 0.5, 2.5);
  for (let i = 0; i < signal.length; i++) {
    signal[i] = Math.max(-1, Math.min(1, signal[i]!));
  }
  const res = analyzeVoice(signal, RATE);
  assert.equal(res.metrics.hasSpeech, true);
  assert.equal(res.metrics.isClipping, true);
  assert.ok(res.metrics.clippedSamples > 100);
  assert.ok(res.recommended.gain < 0, `expected negative gain for clipped signal, got ${res.recommended.gain}`);
  assert.ok(res.recommended.limit <= -3);
  assert.ok(parseVoice(voiceKeys.map((k) => res.recommended[k])) !== null);
  assert.match(formatAutoTuneSummary(res, "en"), /clipping/i);
});

test("analyzeVoice enables de-esser and de-popper only when measured excess > 0 dB", () => {
  const total = 3 * RATE;
  const sibSignal = new Float32Array(total);
  for (let i = 0; i < total; i++) {
    const t = i / RATE;
    const vowel = 0.12 * Math.sin(2 * Math.PI * 340 * t);
    const inBurst = (t % 0.5) < 0.05 && t >= 0.4;
    const sibilant = inBurst ? 0.55 * Math.sin(2 * Math.PI * 7000 * t) : 0;
    sibSignal[i] = t >= 0.3 ? vowel + sibilant : 0.001 * Math.sin(2 * Math.PI * 100 * t);
  }
  const sibRes = analyzeVoice(sibSignal, RATE);
  assert.equal(sibRes.metrics.hasSpeech, true);
  assert.ok(sibRes.metrics.sibilanceExcessDb > 0, `expected >0 dB sibilance excess, got ${sibRes.metrics.sibilanceExcessDb}`);
  assert.ok(sibRes.recommended.ess >= 40, `expected ess >= 40, got ${sibRes.recommended.ess}`);
  assert.equal(sibRes.recommended.pop, 0);

  const popSignal = new Float32Array(total);
  for (let i = 0; i < total; i++) {
    const t = i / RATE;
    const vowel = 0.12 * Math.sin(2 * Math.PI * 420 * t);
    const inPlosive = (t % 0.5) < 0.07 && t >= 0.5;
    const plosive = inPlosive ? 0.42 * Math.sin(2 * Math.PI * 75 * t) : 0;
    popSignal[i] = t >= 0.3 ? vowel + plosive : 0.001;
  }
  const popRes = analyzeVoice(popSignal, RATE);
  assert.equal(popRes.metrics.hasSpeech, true);
  assert.ok(popRes.metrics.plosiveExcessDb > 0, `expected >0 dB plosive excess, got ${popRes.metrics.plosiveExcessDb}`);
  assert.ok(popRes.recommended.pop >= 45, `expected pop >= 45, got ${popRes.recommended.pop}`);
  assert.ok(popRes.recommended.highpass >= 70 && popRes.recommended.highpass <= 90);
});

test("analyzeVoice handles pure silence safely without NaN", () => {
  const silence = new Float32Array(RATE);
  const res = analyzeVoice(silence, RATE);
  assert.equal(res.metrics.hasSpeech, false);
  assert.equal(res.metrics.isClipping, false);
  for (const key of voiceKeys) {
    assert.ok(Number.isFinite(res.recommended[key]));
  }
  assert.ok(parseVoice(voiceKeys.map((k) => res.recommended[k])) !== null);
  assert.match(formatAutoTuneSummary(res, "en"), /No clear speech/);
});

test("Auto-tune follows a dominant nasal resonance at different frequencies", () => {
  for (const center of [560, 920]) {
    const signal = Float32Array.from({ length: 2 * RATE }, (_, i) => {
      const phase = (2 * Math.PI * i) / RATE;
      return 0.04 * Math.sin(220 * phase) + 0.08 * Math.sin(center * phase) + 0.009 * Math.sin(2400 * phase);
    });
    const { recommended } = analyzeVoice(signal, RATE);
    assert.ok(Math.abs(recommended.nasalHz - center) <= 60, `center=${center}, selected=${recommended.nasalHz}`);
    assert.ok(recommended.nasalGain <= -4);
    assert.ok(recommended.mid > 0);
  }
});

test("analyzeVoice + processVoiceBuffer reaches target loudness and peak ceiling on owner voice-raw.wav", () => {
  const wavUrl = new URL("../../tmp-dev/voice-samples/voice-raw.wav", import.meta.url);
  if (!existsSync(wavUrl)) return;
  const wav = readFileSync(wavUrl);
  let off = 12, dataOff = -1, dataLen = 0, rate = 48000;
  while (off < wav.length - 8) {
    const id = wav.toString("ascii", off, off + 4);
    const len = wav.readUInt32LE(off + 4);
    if (id === "fmt ") rate = wav.readUInt32LE(off + 12);
    if (id === "data") { dataOff = off + 8; dataLen = len; break; }
    off += 8 + len + (len % 2);
  }
  const n = Math.floor(Math.min(dataLen, wav.length - dataOff) / 2);
  const raw = new Float32Array(n);
  for (let i = 0; i < n; i++) raw[i] = wav.readInt16LE(dataOff + i * 2) / 32768;

  const analysis = analyzeVoice(raw, rate);
  assert.equal(analysis.metrics.noiseFloorDb, -59);
  assert.equal(analysis.metrics.speechRmsDb, -35);
  assert.equal(analysis.recommended.gain, 15);
  assert.ok(analysis.recommended.nasalHz >= 500 && analysis.recommended.nasalHz <= 610);
  assert.ok(analysis.recommended.nasalGain <= -4 && analysis.recommended.mid >= 2);
  assert.ok(analysis.recommended.low > 0);
  assert.equal(analysis.recommended.ratio, 2);
  assert.equal(analysis.recommended.pop, 0);
  assert.equal(analysis.recommended.ess, 0);
  assert.equal(analysis.recommended.fx, 0);
  assert.equal(analysis.recommended.limit, -3);
  assert.ok(analysis.recommended.highpass >= 70 && analysis.recommended.highpass <= 90);
  assert.ok(analysis.recommended.noise > 0 && analysis.recommended.noise <= 50);

  const processed = processVoiceBuffer(raw, rate, analysis.recommended);
  let peak = 0;
  for (let i = 0; i < processed.length; i++) {
    peak = Math.max(peak, Math.abs(processed[i] ?? 0));
  }
  const peakDb = 20 * Math.log10(Math.max(1e-6, peak));
  assert.ok(peakDb <= -2.99, `expected output peaks <= -3 dBFS, got ${peakDb.toFixed(2)}`);

  const outAnalysis = analyzeVoice(processed, rate);
  assert.ok(
    outAnalysis.metrics.speechRmsDb >= -23 && outAnalysis.metrics.speechRmsDb <= -18,
    `expected clean speech RMS around -20 dBFS, got ${outAnalysis.metrics.speechRmsDb}`,
  );
});
