import { VoiceFilter, voiceBands, type Voice } from "../hub/voice.ts";
import { filterBiquad, peakingCoeffs, webAudioHighpassCoeffs } from "./biquad.ts";

/**
 * Runs the exact same DSP chain as `connectVoice` (`src/hub/audioGraph.ts`):
 * input gain -> highpass (Q = -3 dB) -> bass, nasal cut, presence and air
 * -> `VoiceFilter` (`src/hub/voice.ts`).
 */
export function processVoiceBuffer(
  samples: Float32Array,
  sampleRate: number,
  voice: Voice,
): Float32Array {
  const n = samples.length;
  if (n === 0) return new Float32Array(0);
  const rate = sampleRate > 0 ? sampleRate : 48000;
  const inputGain = 10 ** (voice.gain / 20);
  const work = new Float32Array(n);
  for (let i = 0; i < n; i++) {
    work[i] = (samples[i] ?? 0) * inputGain;
  }

  if (voice.highpass > 0) {
    filterBiquad(work, webAudioHighpassCoeffs(rate, voice.highpass, -3), work);
  }
  for (const [hz, q, gainDb] of voiceBands(voice)) {
    if (Math.abs(gainDb) >= 1e-4) {
      filterBiquad(work, peakingCoeffs(rate, hz, q, gainDb), work);
    }
  }

  const output = new Float32Array(n);
  const filter = new VoiceFilter(rate);
  try {
    filter.process(work, output, voice);
  } finally {
    filter.dispose();
  }
  return output;
}

/** Downsamples a mono PCM buffer into peak-magnitude bins in `0..1` for waveform drawing. */
export function computeWaveformPeaks(samples: Float32Array, bins: number): number[] {
  const count = Math.max(1, Math.floor(bins));
  const peaks = new Array<number>(count).fill(0);
  if (samples.length === 0) return peaks;

  const step = samples.length / count;
  for (let b = 0; b < count; b++) {
    const start = Math.floor(b * step);
    const end = Math.min(samples.length, Math.max(start + 1, Math.floor((b + 1) * step)));
    let maxAbs = 0;
    for (let i = start; i < end; i++) {
      const v = Math.abs(samples[i] ?? 0);
      if (v > maxAbs) maxAbs = v;
    }
    peaks[b] = Math.min(1, maxAbs);
  }
  return peaks;
}

export interface PresetPreview {
  readonly peaks: number[];
  readonly outputRmsDb: number;
  readonly outputPeakDb: number;
}

/** Computes a compact processed silhouette and output metrics for one preset chip. */
export function renderPresetPreview(
  samples: Float32Array,
  sampleRate: number,
  voice: Voice,
  bins = 28,
): PresetPreview {
  const processed = processVoiceBuffer(samples, sampleRate, voice);
  const peaks = computeWaveformPeaks(processed, bins);
  let sumSq = 0;
  let peak = 0;
  for (let i = 0; i < processed.length; i++) {
    const x = processed[i] ?? 0;
    sumSq += x * x;
    const abs = Math.abs(x);
    if (abs > peak) peak = abs;
  }
  const rms = processed.length > 0 ? Math.sqrt(sumSq / processed.length) : 0;
  const toDb = (v: number): number => (v <= 1e-5 ? -96 : Math.round(20 * Math.log10(v)));
  return {
    peaks,
    outputRmsDb: toDb(rms),
    outputPeakDb: toDb(peak),
  };
}

function writeAscii(view: DataView, offset: number, text: string): void {
  for (let i = 0; i < text.length; i++) {
    view.setUint8(offset + i, text.charCodeAt(i));
  }
}

/** Encodes a mono `Float32Array` buffer as a standard 16-bit PCM RIFF/WAV `Uint8Array`. */
export function encodeWavBytes(samples: Float32Array, sampleRate: number): Uint8Array {
  const rate = Math.max(8000, Math.round(sampleRate));
  const dataBytes = samples.length * 2;
  const buffer = new ArrayBuffer(44 + dataBytes);
  const view = new DataView(buffer);

  writeAscii(view, 0, "RIFF");
  view.setUint32(4, 36 + dataBytes, true);
  writeAscii(view, 8, "WAVE");
  writeAscii(view, 12, "fmt ");
  view.setUint32(16, 16, true); // PCM chunk size
  view.setUint16(20, 1, true); // Linear PCM
  view.setUint16(22, 1, true); // Mono
  view.setUint32(24, rate, true);
  view.setUint32(28, rate * 2, true); // Byte rate
  view.setUint16(32, 2, true); // Block align
  view.setUint16(34, 16, true); // Bits per sample
  writeAscii(view, 36, "data");
  view.setUint32(40, dataBytes, true);

  let offset = 44;
  for (let i = 0; i < samples.length; i++) {
    const clamped = Math.max(-1, Math.min(1, samples[i] ?? 0));
    const int16 = clamped < 0 ? Math.round(clamped * 32768) : Math.round(clamped * 32767);
    view.setInt16(offset, int16, true);
    offset += 2;
  }

  return new Uint8Array(buffer);
}

/** Wraps `encodeWavBytes` as a `Blob` ready for local save. */
export function encodeWavBlob(samples: Float32Array, sampleRate: number): Blob {
  const bytes = encodeWavBytes(samples, sampleRate);
  const copy = new Uint8Array(bytes.byteLength);
  copy.set(bytes);
  return new Blob([copy], { type: "audio/wav" });
}
