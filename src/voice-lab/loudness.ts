import { filterBiquad, highpassCoeffs } from "./biquad.ts";

interface ClipLevel {
  readonly lufs: number;
  readonly peak: number;
}

export interface PreviewLevels {
  readonly dry: number;
  readonly wet: number;
}

// Mono BS.1770 K-weighting. The RLB stage uses an unscaled [1, -2, 1] numerator.
function kWeight(samples: Float32Array, rate: number): Float32Array {
  const k = Math.tan(Math.PI * 1681.974450955533 / rate);
  const q = 0.7071752369554196;
  const high = 10 ** (3.999843853973347 / 20);
  const middle = high ** 0.4996667741545416;
  const a0 = 1 + k / q + k * k;
  const weighted = filterBiquad(samples, {
    b0: (high + middle * k / q + k * k) / a0,
    b1: 2 * (k * k - high) / a0,
    b2: (high - middle * k / q + k * k) / a0,
    a1: 2 * (k * k - 1) / a0,
    a2: (1 - k / q + k * k) / a0,
  });
  const rlb = highpassCoeffs(rate, 38.13547087602444, 0.5003270373238773);
  return filterBiquad(weighted, { ...rlb, b0: 1, b1: -2, b2: 1 }, weighted);
}

/** Integrated mono loudness in 400 ms windows with 75% overlap and two stages of gating. */
export function measureLoudness(samples: Float32Array, rate: number): ClipLevel {
  const weighted = kWeight(samples, rate);
  const step = Math.max(1, Math.round(rate * 0.1));
  const size = Math.min(4 * step, samples.length);
  const absolute = 10 ** ((-70 + 0.691) / 10);
  const blocks: number[] = [];
  let peak = 0;
  let sum = 0;
  for (let i = 0; i < samples.length; i++) {
    peak = Math.max(peak, Math.abs(samples[i] ?? 0));
    sum += (weighted[i] ?? 0) ** 2;
    if (i >= size) sum -= (weighted[i - size] ?? 0) ** 2;
    if (i + 1 >= size && (i + 1 - size) % step === 0 && sum / size > absolute) {
      blocks.push(sum / size);
    }
  }
  if (!blocks.length) return { lufs: -Infinity, peak };
  const mean = (values: number[]): number => values.reduce((a, b) => a + b, 0) / values.length;
  const relative = mean(blocks) / 10;
  const power = mean(blocks.filter((value) => value >= relative));
  return { lufs: -0.691 + 10 * Math.log10(power), peak };
}

/** Match the original at playback only. Lower both branches if the wet signal would clip. */
export function matchPreviewLevels(original: ClipLevel, processed: ClipLevel): PreviewLevels {
  if (!Number.isFinite(original.lufs) || !Number.isFinite(processed.lufs)) return { dry: 1, wet: 1 };
  const ratio = 10 ** ((original.lufs - processed.lufs) / 20);
  const dry = 1 / Math.max(1, original.peak, processed.peak * ratio);
  return { dry, wet: dry * ratio };
}
