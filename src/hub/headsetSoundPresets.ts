import { fitCurve } from "./headsetProfiles.ts";

export type SoundPresetId =
  | "flat"
  | "bass_boost"
  | "fps_footsteps"
  | "music"
  | "movie"
  | "voice_podcast"
  | "treble_boost"
  | "night_soft";

export interface SoundPresetSpec {
  id: SoundPresetId;
  label: readonly [string, string];
  /** Target gain curve as `[frequencyHz, gainDb]` anchor points sorted by frequency. */
  anchors: ReadonlyArray<readonly [number, number]>;
}

export const SOUND_PRESETS: ReadonlyArray<SoundPresetSpec> = [
  {
    id: "flat",
    label: ["Flat", "Ровный"],
    anchors: [
      [32, 0],
      [16000, 0],
    ],
  },
  {
    id: "bass_boost",
    label: ["Bass boost", "Бас"],
    anchors: [
      [32, 5],
      [80, 4],
      [240, 2],
      [600, 0],
      [16000, 0],
    ],
  },
  {
    id: "fps_footsteps",
    label: ["FPS footsteps", "Шаги в FPS"],
    anchors: [
      [32, -3],
      [80, -2],
      [240, -1],
      [750, 2],
      [2200, 4],
      [4000, 4],
      [6600, 3],
      [16000, 1],
    ],
  },
  {
    id: "music",
    label: ["Music", "Музыка"],
    anchors: [
      [32, 3],
      [80, 3],
      [240, 1],
      [750, 0],
      [1500, 1],
      [2200, 2],
      [6600, 3],
      [16000, 2],
    ],
  },
  {
    id: "movie",
    label: ["Movie", "Кино"],
    anchors: [
      [32, 5],
      [80, 4],
      [240, 1],
      [750, 1],
      [2200, 3],
      [6600, 2],
      [16000, 1],
    ],
  },
  {
    id: "voice_podcast",
    label: ["Voice/Podcast", "Голос / Подкаст"],
    anchors: [
      [32, -4],
      [80, -3],
      [240, -1],
      [750, 2],
      [2200, 4],
      [4000, 3],
      [6600, 1],
      [16000, -1],
    ],
  },
  {
    id: "treble_boost",
    label: ["Treble boost", "Верха"],
    anchors: [
      [32, 0],
      [500, 0],
      [1000, 1],
      [2200, 3],
      [6600, 5],
      [16000, 5],
    ],
  },
  {
    id: "night_soft",
    label: ["Night (soft)", "Ночной (мягкий)"],
    anchors: [
      [32, -5],
      [80, -4],
      [240, -1],
      [750, 1],
      [2200, 1],
      [6600, -2],
      [16000, -4],
    ],
  },
];

/**
 * Resolve band center frequencies for any EQ-capable headset.
 * Uses the hardware-reported or profile frequencies when available, and falls
 * back to log-spaced frequencies across 32 Hz..16 kHz when a driver only
 * exposes the band count.
 */
export function resolveBandFrequencies(
  bandCount: number,
  frequencies: readonly number[] = [],
): number[] {
  if (bandCount <= 0) return [];
  if (
    frequencies.length === bandCount &&
    frequencies.every((hz) => Number.isFinite(hz) && hz > 0)
  ) {
    return frequencies.slice();
  }
  if (bandCount === 1) return [1000];
  const minLog = Math.log2(32);
  const maxLog = Math.log2(16000);
  return Array.from({ length: bandCount }, (_, index) => {
    const t = index / (bandCount - 1);
    return Math.round(2 ** (minLog + t * (maxLog - minLog)));
  });
}

function interpolateAnchorGain(
  freqHz: number,
  anchors: ReadonlyArray<readonly [number, number]>,
): number {
  if (anchors.length === 0) return 0;
  const first = anchors[0]!;
  if (freqHz <= first[0]) return first[1];
  const last = anchors[anchors.length - 1]!;
  if (freqHz >= last[0]) return last[1];

  const logF = Math.log2(freqHz);
  for (let i = 0; i < anchors.length - 1; i++) {
    const [f0, g0] = anchors[i]!;
    const [f1, g1] = anchors[i + 1]!;
    if (freqHz >= f0 && freqHz <= f1) {
      const span = Math.log2(f1) - Math.log2(f0);
      if (span <= 0) return g0;
      const ratio = (logF - Math.log2(f0)) / span;
      return g0 + ratio * (g1 - g0);
    }
  }
  return 0;
}

/**
 * Compute device-agnostic EQ band gains for a sound preset from the device's
 * band center frequencies, band count, dB limit, and step resolution.
 */
export function computePresetCurve(
  presetId: SoundPresetId,
  options: {
    bands: number;
    frequencies?: readonly number[];
    limit: number;
    step: number;
  },
): number[] {
  const { bands, frequencies = [], limit, step } = options;
  if (bands <= 0) return [];
  const spec = SOUND_PRESETS.find((entry) => entry.id === presetId);
  if (!spec) return Array.from({ length: bands }, () => 0);

  const centerFreqs = resolveBandFrequencies(bands, frequencies);
  const raw = centerFreqs.map((hz) => interpolateAnchorGain(hz, spec.anchors));
  return fitCurve(raw, { bands, limit, step }).map((value) =>
    Object.is(value, -0) ? 0 : value,
  );
}

/** Compare two EQ curves within floating-point tolerance. */
export function curvesMatch(
  a: readonly number[],
  b: readonly number[],
  tolerance = 0.01,
): boolean {
  if (a.length === 0 || a.length !== b.length) return false;
  return a.every((value, index) => Math.abs(value - (b[index] ?? 0)) <= tolerance);
}

export function formatEqFrequency(hz: number, ru = false): string {
  if (!Number.isFinite(hz) || hz <= 0) return "";
  if (hz >= 1000) {
    const khz = hz / 1000;
    const formatted = Number.isInteger(khz) ? String(khz) : String(Number(khz.toFixed(1)));
    return ru ? `${formatted} кГц` : `${formatted} kHz`;
  }
  return ru ? `${Math.round(hz)} Гц` : `${Math.round(hz)} Hz`;
}

export function formatSignedDb(value: number): string {
  const clean = Object.is(value, -0) ? 0 : value;
  return clean > 0 ? `+${clean}` : String(clean);
}
