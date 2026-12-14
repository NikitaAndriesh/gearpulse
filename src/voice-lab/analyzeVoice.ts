import { neutral, type Voice } from "../hub/voice.ts";
import { filterBandpass } from "./biquad.ts";

export interface VoiceMetrics {
  readonly durationSec: number;
  readonly noiseFloorDb: number;
  readonly speechRmsDb: number;
  readonly speechPeakDb: number;
  readonly overallPeakDb: number;
  readonly crestFactorDb: number;
  readonly sibilanceDb: number;
  readonly sibilanceExcessDb: number;
  readonly plosiveDb: number;
  readonly plosiveExcessDb: number;
  readonly clippedSamples: number;
  readonly isClipping: boolean;
  readonly hasSpeech: boolean;
  readonly suggestedInputGainDb: number;
  readonly makeupGainDb: number;
}

export interface VoiceAnalysis {
  readonly metrics: VoiceMetrics;
  readonly recommended: Voice;
}

const MIN_DB = -90;
const CLIP_THRESHOLD = 0.985;

/**
 * Target active speech loudness: -20 dBFS RMS on voiced segments.
 *
 * Under ITU-R BS.1770 / EBU R128 K-weighting, conversational speech typically reads
 * ~1.5-2 dB higher in short-term LUFS than unweighted RMS, placing -20 dBFS RMS
 * right around -18 LUFS short-term — clear and medium-loud for Telegram/Discord
 * calls without listener fatigue, heavy compression, or brickwall limiting.
 */
const TARGET_VOICED_RMS_DB = -20;

function clampInt(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function clampDb(value: number): number {
  if (!Number.isFinite(value)) return MIN_DB;
  return Math.min(0, Math.max(MIN_DB, value));
}

function toDb(linear: number): number {
  if (!Number.isFinite(linear) || linear <= 1e-5) return MIN_DB;
  return clampDb(20 * Math.log10(linear));
}

function percentile(sorted: readonly number[], p: number): number {
  if (sorted.length === 0) return MIN_DB;
  const clamped = Math.min(1, Math.max(0, p));
  const idx = (sorted.length - 1) * clamped;
  const lo = Math.floor(idx);
  const hi = Math.min(sorted.length - 1, Math.ceil(idx));
  const frac = idx - lo;
  const a = sorted[lo] ?? MIN_DB;
  const b = sorted[hi] ?? MIN_DB;
  return a + (b - a) * frac;
}

interface FrameStats {
  readonly rmsDb: number;
  readonly peakDb: number;
  readonly meanSq: number;
}

type ToneSettings = Pick<Voice, "nasalGain" | "nasalHz" | "low" | "mid">;

/** Sum Hann-windowed 20 ms speech frames at 50 Hz spacing using Goertzel bins. */
function analyzeTone(
  samples: Float32Array,
  frameSize: number,
  activeIndices: readonly number[],
  presenceDb: number,
  sibilanceDb: number,
): ToneSettings {
  const tone = { nasalGain: 0, nasalHz: neutral.nasalHz, low: 0, mid: 0 };
  if (activeIndices.length < 5) return tone;
  const power = new Float64Array(32);
  const window = Float64Array.from({ length: frameSize }, (_, i) => 0.5 - 0.5 * Math.cos(2 * Math.PI * i / frameSize));
  const frame = new Float64Array(frameSize);
  let total = 0;
  for (const index of activeIndices) {
    for (let i = 0; i < frameSize; i++) {
      const x = (samples[index * frameSize + i] ?? 0) * (window[i] ?? 0);
      frame[i] = x;
      total += x * x;
    }
    for (let bin = 1; bin < power.length; bin++) {
      const coeff = 2 * Math.cos(2 * Math.PI * bin / frameSize);
      let a = 0, b = 0;
      for (let i = 0; i < frameSize; i++) {
        const next = (frame[i] ?? 0) + coeff * a - b;
        b = a;
        a = next;
      }
      power[bin] = (power[bin] ?? 0) + a * a + b * b - coeff * a * b;
    }
  }
  if (total <= 0) return tone;
  const fraction = (i: number): number => 2 * (power[i] ?? 0) / (total * frameSize);
  // Smooth neighboring harmonics so a single FFT bin cannot steer the cut between vowels.
  let strongest = 0, center = 0;
  for (let i = 8; i <= 24; i++) {
    const band = fraction(i) + (2 * (fraction(i - 1) + fraction(i + 1)) + fraction(i - 2) + fraction(i + 2)) / 3;
    if (band > strongest) {
      strongest = band;
      center = i;
    }
  }
  const sum = (start: number, count: number): number => {
    let result = 0;
    for (let i = start; i < start + count; i++) result += fraction(i);
    return result;
  };
  const shoulders = (sum(center - 7, 5) + sum(center + 3, 5)) / 2;
  const prominence = 10 * Math.log10(sum(center - 2, 5) / Math.max(1e-9, shoulders));
  if (strongest >= 0.18 && prominence >= 2) {
    tone.nasalHz = center * 50;
    tone.nasalGain = -clampInt(prominence, 3, 8);
    // Restore body only on voices with little 100–250 Hz energy.
    tone.low = clampInt((0.22 - sum(2, 4)) * 15, 0, 3);
    if (sibilanceDb < 0) tone.mid = clampInt((-presenceDb - 3) * 0.85, 0, 5);
  } else if (presenceDb <= -15 && presenceDb > -24 && sibilanceDb < -14) {
    tone.mid = 2;
  }
  return tone;
}

function computeFrames(samples: Float32Array, frameSize: number): FrameStats[] {
  const frames: FrameStats[] = [];
  for (let start = 0; start + frameSize <= samples.length; start += frameSize) {
    let sumSq = 0;
    let peak = 0;
    for (let i = start; i < start + frameSize; i++) {
      const x = samples[i] ?? 0;
      sumSq += x * x;
      const abs = Math.abs(x);
      if (abs > peak) peak = abs;
    }
    const meanSq = sumSq / frameSize;
    frames.push({
      rmsDb: toDb(Math.sqrt(meanSq)),
      peakDb: toDb(peak),
      meanSq,
    });
  }
  if (frames.length === 0 && samples.length > 0) {
    let sumSq = 0;
    let peak = 0;
    for (let i = 0; i < samples.length; i++) {
      const x = samples[i] ?? 0;
      sumSq += x * x;
      const abs = Math.abs(x);
      if (abs > peak) peak = abs;
    }
    const meanSq = sumSq / samples.length;
    frames.push({ rmsDb: toDb(Math.sqrt(meanSq)), peakDb: toDb(peak), meanSq });
  }
  return frames;
}

/**
 * Pure DSP analysis of a recorded mono speech clip (`Float32Array` in `-1..1`).
 * Extracts noise floor, active speech RMS/peak, crest factor, 5-9 kHz sibilance,
 * 20-140 Hz plosives, clipping, and computes natural `Voice` recommendations.
 */
export function analyzeVoice(samples: Float32Array, sampleRate: number): VoiceAnalysis {
  const rate = sampleRate > 0 ? sampleRate : 48000;
  const durationSec = samples.length / rate;

  if (samples.length < 64) {
    return {
      metrics: {
        durationSec,
        noiseFloorDb: MIN_DB,
        speechRmsDb: MIN_DB,
        speechPeakDb: MIN_DB,
        overallPeakDb: MIN_DB,
        crestFactorDb: 0,
        sibilanceDb: MIN_DB,
        sibilanceExcessDb: 0,
        plosiveDb: MIN_DB,
        plosiveExcessDb: 0,
        clippedSamples: 0,
        isClipping: false,
        hasSpeech: false,
        suggestedInputGainDb: 0,
        makeupGainDb: 0,
      },
      recommended: { ...neutral },
    };
  }

  let clippedSamples = 0;
  let overallPeak = 0;
  let mean = 0;
  for (let i = 0; i < samples.length; i++) {
    const raw = samples[i] ?? 0;
    mean += raw;
    const abs = Math.abs(raw);
    if (abs > overallPeak) overallPeak = abs;
    if (abs >= CLIP_THRESHOLD) clippedSamples += 1;
  }
  mean /= samples.length;

  const ac = new Float32Array(samples.length);
  for (let i = 0; i < samples.length; i++) {
    ac[i] = (samples[i] ?? 0) - mean;
  }

  const frameSize = Math.max(64, Math.round(rate * 0.02));
  const frames = computeFrames(ac, frameSize);
  const nonZeroRms = frames.map((f) => f.rmsDb).filter((db) => db > -88).sort((a, b) => a - b);

  const rawNoiseFloor = nonZeroRms.length > 0 ? percentile(nonZeroRms, 0.15) : MIN_DB;
  const upperSpeechHint = nonZeroRms.length > 0 ? percentile(nonZeroRms, 0.85) : MIN_DB;

  // Distinguish quiet background noise from continuous speech.
  const hasDistinctPauses = upperSpeechHint - rawNoiseFloor >= 6;
  const noiseFloorDb = hasDistinctPauses ? rawNoiseFloor : Math.min(rawNoiseFloor, -70);

  const activeThreshold = hasDistinctPauses
    ? Math.max(-56, noiseFloorDb + 7, upperSpeechHint - 16)
    : Math.max(-56, noiseFloorDb + 7);
  let activeFrames = frames.filter((f) => f.rmsDb >= activeThreshold);
  if (activeFrames.length === 0) {
    const topCutoff = percentile(frames.map((f) => f.rmsDb).sort((a, b) => a - b), 0.7);
    activeFrames = frames.filter((f) => f.rmsDb >= topCutoff && f.rmsDb > -60);
  }

  const hasSpeech = activeFrames.length > 0 && upperSpeechHint > -58;
  const speechRmsDb = hasSpeech
    ? toDb(Math.sqrt(activeFrames.reduce((s, f) => s + f.meanSq, 0) / activeFrames.length))
    : MIN_DB;
  const activePeaks = activeFrames.map((f) => f.peakDb).sort((a, b) => a - b);
  const overallPeakDb = toDb(overallPeak);
  const speechPeakDb = hasSpeech ? Math.max(percentile(activePeaks, 0.98), overallPeakDb) : overallPeakDb;
  const crestFactorDb = hasSpeech ? Math.max(0, speechPeakDb - speechRmsDb) : 0;

  // Band energy analysis: 5-9 kHz sibilance, 20-140 Hz plosives, 200-4000 Hz voice body,
  // and 2-5 kHz presence relative to the voice body.
  const bodyBand = filterBandpass(ac, rate, 200, Math.min(4000, rate * 0.42));
  const presenceBand =
    rate >= 12000 ? filterBandpass(ac, rate, 2000, Math.min(5000, rate * 0.42)) : new Float32Array(ac.length);
  const sibilantBand =
    rate >= 12000 ? filterBandpass(ac, rate, 5000, Math.min(9000, rate * 0.46)) : new Float32Array(ac.length);
  const plosiveBand = filterBandpass(ac, rate, 20, 140);

  const bodyFrames = computeFrames(bodyBand, frameSize);
  const presenceFrames = computeFrames(presenceBand, frameSize);
  const sibilantFrames = computeFrames(sibilantBand, frameSize);
  const plosiveFrames = computeFrames(plosiveBand, frameSize);

  const activeIndices = frames
    .map((f, i) => (f.rmsDb >= activeThreshold ? i : -1))
    .filter((i) => i >= 0);

  const pickActive = (list: FrameStats[]): FrameStats[] =>
    activeIndices.length > 0 ? activeIndices.map((i) => list[i]).filter((f): f is FrameStats => f !== undefined) : list;

  const activeBody = pickActive(bodyFrames);
  const activePresence = pickActive(presenceFrames);
  const activeSibilance = pickActive(sibilantFrames);
  const activePlosive = pickActive(plosiveFrames);

  const bodyRmsDb =
    activeBody.length > 0
      ? toDb(Math.sqrt(activeBody.reduce((s, f) => s + f.meanSq, 0) / activeBody.length))
      : MIN_DB;
  const presenceRmsDb =
    activePresence.length > 0
      ? toDb(Math.sqrt(activePresence.reduce((s, f) => s + f.meanSq, 0) / activePresence.length))
      : MIN_DB;

  const sibilancePeakBurstDb =
    activeSibilance.length > 0
      ? percentile(activeSibilance.map((f) => f.rmsDb).sort((a, b) => a - b), 0.95)
      : MIN_DB;
  const plosivePeakBurstDb =
    activePlosive.length > 0
      ? percentile(activePlosive.map((f) => f.rmsDb).sort((a, b) => a - b), 0.97)
      : MIN_DB;

  const sibilanceExcessDb =
    hasSpeech && rate >= 12000 ? Math.max(-24, sibilancePeakBurstDb - Math.max(bodyRmsDb, speechRmsDb)) : -24;
  const plosiveExcessDb =
    hasSpeech ? Math.max(-24, plosivePeakBurstDb - Math.max(bodyRmsDb, speechRmsDb)) : -24;
  const isClipping = clippedSamples >= 3 || overallPeakDb >= -0.15;

  const metrics: VoiceMetrics = {
    durationSec: Math.round(durationSec * 10) / 10,
    noiseFloorDb: Math.round(noiseFloorDb),
    speechRmsDb: Math.round(speechRmsDb),
    speechPeakDb: Math.round(speechPeakDb),
    overallPeakDb: Math.round(overallPeakDb),
    crestFactorDb: Math.round(crestFactorDb * 10) / 10,
    sibilanceDb: Math.round(sibilancePeakBurstDb),
    sibilanceExcessDb: Math.round(sibilanceExcessDb * 10) / 10,
    plosiveDb: Math.round(plosivePeakBurstDb),
    plosiveExcessDb: Math.round(plosiveExcessDb * 10) / 10,
    clippedSamples,
    isClipping,
    hasSpeech,
    suggestedInputGainDb: 0,
    makeupGainDb: 0,
  };

  const presenceDeficiencyDb =
    hasSpeech &&
    rate >= 12000 &&
    presenceRmsDb > noiseFloorDb + 8 &&
    bodyRmsDb > -75
      ? presenceRmsDb - bodyRmsDb
      : 0;

  const tone = hasSpeech ? analyzeTone(ac, frameSize, activeIndices, presenceDeficiencyDb, sibilanceExcessDb) : neutral;
  return buildRecommendation(metrics, hasDistinctPauses, tone);
}

function buildRecommendation(
  metrics: VoiceMetrics,
  hasDistinctPauses: boolean,
  tone: ToneSettings,
): VoiceAnalysis {
  if (!metrics.hasSpeech) {
    return { metrics, recommended: { ...neutral } };
  }

  // 1. Reach -20 dBFS voiced speech RMS (~ -18 LUFS short-term) primarily with clean gain.
  let suggestedInputGainDb = 0;
  if (metrics.isClipping) {
    const overshoot = Math.min(10, Math.max(3, Math.ceil(metrics.clippedSamples > 50 ? 6 : 4)));
    suggestedInputGainDb = -overshoot;
  } else {
    const rawBoost = TARGET_VOICED_RMS_DB - metrics.speechRmsDb;
    suggestedInputGainDb = clampInt(rawBoost, -12, 18);
  }

  const postInputRms = metrics.speechRmsDb + suggestedInputGainDb;
  const postInputPeak = metrics.speechPeakDb + suggestedInputGainDb;

  // 2. Gentle compression only when crest factor / dynamics need peak taming (ratio <= 2:1).
  const needsGentleComp = metrics.crestFactorDb >= 13 || postInputPeak > -3;
  const ratio = needsGentleComp ? 2 : 1;
  const threshold = clampInt(Math.round(postInputRms + 4), -36, -6);
  const attack = metrics.crestFactorDb >= 18 ? 12 : 16;
  const release = 200;

  // 3. Natural noise suppression scaled gently from the measured noise floor.
  //    Quiet room (-68..-58 dB) -> light wet/dry blend (19..41%); noisy room -> stronger up to 85%.
  const noise =
    metrics.noiseFloorDb > -70
      ? clampInt(Math.round(15 + ((metrics.noiseFloorDb + 70) / 32) * 70), 15, 85)
      : 0;

  // 4. Translate the measured room floor to the post-gain detector domain.
  // Preserve headroom for soft syllables when speech and noise are close.
  let gate = -80;
  if (hasDistinctPauses) {
    const postNoiseFloorDb = metrics.noiseFloorDb + suggestedInputGainDb;
    const maxSafeGate = clampInt(postInputRms - 12, -79, -15);
    gate = clampInt(postNoiseFloorDb + 10, -79, maxSafeGate);
  }

  // 5. Vocal high-pass strictly in 70-90 Hz to remove sub-bass rumble without thinning voice.
  const highpass =
    metrics.plosiveExcessDb > 0 ? 90 : metrics.noiseFloorDb > -52 ? 85 : 80;

  // 6. De-popper & de-esser only when measured burst excess > 0 dB.
  const pop =
    metrics.plosiveExcessDb > 0
      ? clampInt(Math.round(20 + metrics.plosiveExcessDb * 5), 20, 80)
      : 0;
  const ess =
    metrics.sibilanceExcessDb > 0
      ? clampInt(Math.round(20 + metrics.sibilanceExcessDb * 5), 20, 80)
      : 0;

  // 7. Safety limiter at -3 dBFS (keeps true peaks <= -3 dBFS without audible squashing).
  const limit = -3;

  // 8. Apply measured tonal corrections without enabling voice effects.
  const recommended: Voice = {
    ...neutral,
    ...tone,
    gain: suggestedInputGainDb,
    highpass,
    noise,
    gate,
    threshold,
    ratio,
    attack,
    release,
    pop,
    ess,
    limit,
    fx: 0,
  };

  return {
    metrics: {
      ...metrics,
      suggestedInputGainDb,
      makeupGainDb: 0,
    },
    recommended,
  };
}

/** Formats a short human-readable diagnostic summary of the Auto-tune choices. */
export function formatAutoTuneSummary(analysis: VoiceAnalysis, locale: "en" | "ru"): string {
  const { metrics: m, recommended: r } = analysis;
  if (!m.hasSpeech) {
    return locale === "ru"
      ? "Речь не распознана — проверьте микрофон и запишите 3–15 с."
      : "No clear speech detected — check your mic and record 3–15 s.";
  }

  const expStr =
    r.gate === -80
      ? locale === "ru"
        ? "экспандер выкл"
        : "expander off"
      : locale === "ru"
        ? `экспандер ${r.gate} дБ`
        : `expander ${r.gate} dB`;

  const compStr =
    r.ratio <= 1
      ? locale === "ru"
        ? "компр. выкл"
        : "comp off"
      : locale === "ru"
        ? `компр. ${r.threshold} дБ (${r.ratio}:1)`
        : `comp ${r.threshold} dB (${r.ratio}:1)`;

  const gainPrefix = r.gain > 0 ? `+${r.gain}` : `${r.gain}`;
  const tone = r.nasalGain === 0 ? "" : locale === "ru"
    ? `гнусавость ${r.nasalGain} дБ на ${r.nasalHz} Гц, низ +${r.low} дБ, середина +${r.mid} дБ, `
    : `nasal cut ${r.nasalGain} dB at ${r.nasalHz} Hz, bass +${r.low} dB, presence +${r.mid} dB, `;
  const clipNote = m.isClipping
    ? locale === "ru"
      ? ` (клиппинг: ${m.clippedSamples} семпл.)`
      : ` (clipping: ${m.clippedSamples} samples)`
    : "";

  if (locale === "ru") {
    return (
      `Фоновый шум ${m.noiseFloorDb} дБ, речь ${m.speechRmsDb} дБ, пики ${m.speechPeakDb} дБ${clipNote}: ` +
      `${tone}шумопод. ${r.noise}%, ${expStr}, ${compStr}, ` +
      `срез ${r.highpass} Гц, лимитер ${r.limit} дБ, усиление ${gainPrefix} дБ.`
    );
  }
  return (
    `Background noise ${m.noiseFloorDb} dB, speech ${m.speechRmsDb} dB, peaks ${m.speechPeakDb} dB${clipNote}: ` +
    `${tone}NR ${r.noise}%, ${expStr}, ${compStr}, ` +
    `HP ${r.highpass} Hz, limiter ${r.limit} dB, gain ${gainPrefix} dB.`
  );
}
