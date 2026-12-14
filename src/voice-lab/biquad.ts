/**
 * Pure TypeScript 2nd-order IIR biquad filters matching Web Audio API
 * BiquadFilterNode definitions (RBJ Audio EQ Cookbook).
 */

export interface BiquadCoeffs {
  readonly b0: number;
  readonly b1: number;
  readonly b2: number;
  readonly a1: number;
  readonly a2: number;
}

const IDENTITY_COEFFS: BiquadCoeffs = { b0: 1, b1: 0, b2: 0, a1: 0, a2: 0 };

function normalize(
  b0: number,
  b1: number,
  b2: number,
  a0: number,
  a1: number,
  a2: number,
): BiquadCoeffs {
  if (!Number.isFinite(a0) || Math.abs(a0) < 1e-12) return IDENTITY_COEFFS;
  return {
    b0: b0 / a0,
    b1: b1 / a0,
    b2: b2 / a0,
    a1: a1 / a0,
    a2: a2 / a0,
  };
}

function clampFrequency(sampleRate: number, hz: number): number {
  return Math.min(sampleRate / 2, Math.max(0, hz));
}

/** 2nd-order lowpass biquad with linear Q. */
export function lowpassCoeffs(sampleRate: number, hz: number, q = Math.SQRT1_2): BiquadCoeffs {
  if (sampleRate <= 0 || hz <= 0) return IDENTITY_COEFFS;
  const w0 = (2 * Math.PI * clampFrequency(sampleRate, hz)) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);
  const alpha = sin / (2 * Math.max(0.05, q));
  const oneMinusCos = 1 - cos;
  return normalize(
    oneMinusCos * 0.5,
    oneMinusCos,
    oneMinusCos * 0.5,
    1 + alpha,
    -2 * cos,
    1 - alpha,
  );
}

/** 2nd-order highpass biquad with linear Q. */
export function highpassCoeffs(sampleRate: number, hz: number, q = Math.SQRT1_2): BiquadCoeffs {
  if (sampleRate <= 0 || hz <= 0) return IDENTITY_COEFFS;
  const w0 = (2 * Math.PI * clampFrequency(sampleRate, hz)) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);
  const alpha = sin / (2 * Math.max(0.05, q));
  const onePlusCos = 1 + cos;
  return normalize(
    onePlusCos * 0.5,
    -onePlusCos,
    onePlusCos * 0.5,
    1 + alpha,
    -2 * cos,
    1 - alpha,
  );
}

/**
 * Web Audio highpass filter treats `Q` as dB (`10 ** (Q / 20)`).
 * Used to mirror `connectVoice` (`rolloff.Q.value = -3`) identically.
 */
export function webAudioHighpassCoeffs(sampleRate: number, hz: number, qDb: number): BiquadCoeffs {
  return highpassCoeffs(sampleRate, hz, 10 ** (qDb / 20));
}

/** 2nd-order peaking EQ biquad matching Web Audio `BiquadFilterNode` (`type = "peaking"`). */
export function peakingCoeffs(
  sampleRate: number,
  hz: number,
  q: number,
  gainDb: number,
): BiquadCoeffs {
  if (sampleRate <= 0 || hz <= 0 || Math.abs(gainDb) < 1e-4) return IDENTITY_COEFFS;
  const w0 = (2 * Math.PI * clampFrequency(sampleRate, hz)) / sampleRate;
  const cos = Math.cos(w0);
  const sin = Math.sin(w0);
  const amp = 10 ** (gainDb / 40);
  const alpha = sin / (2 * Math.max(0.05, q));
  return normalize(
    1 + alpha * amp,
    -2 * cos,
    1 - alpha * amp,
    1 + alpha / amp,
    -2 * cos,
    1 - alpha / amp,
  );
}

/** Applies a biquad filter in-place or into `output` using Direct Form II Transposed. */
export function filterBiquad(
  input: Float32Array,
  coeffs: BiquadCoeffs,
  output: Float32Array = new Float32Array(input.length),
): Float32Array {
  const { b0, b1, b2, a1, a2 } = coeffs;
  let z1 = 0;
  let z2 = 0;
  for (let i = 0; i < input.length; i++) {
    const x = input[i] ?? 0;
    const y = b0 * x + z1;
    z1 = b1 * x - a1 * y + z2;
    z2 = b2 * x - a2 * y;
    output[i] = y;
  }
  return output;
}

/** Bandpass via cascaded 2nd-order highpass + 2nd-order lowpass. */
export function filterBandpass(
  input: Float32Array,
  sampleRate: number,
  lowHz: number,
  highHz: number,
): Float32Array {
  const stage1 = lowHz > 0 ? filterBiquad(input, highpassCoeffs(sampleRate, lowHz)) : input;
  const maxAllowed = sampleRate * 0.46;
  if (highHz > 0 && highHz < maxAllowed) {
    return filterBiquad(stage1, lowpassCoeffs(sampleRate, highHz));
  }
  return stage1 === input ? new Float32Array(input) : stage1;
}
