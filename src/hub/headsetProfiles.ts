import type { ParametricEqBand, ParametricEqFilterType } from "./types";

export interface ParametricEqSpec {
  bands: number;
  minBands: number;
  freqMin: number;
  freqMax: number;
  gainMin: number;
  gainMax: number;
  gainStep: number;
  qMin: number;
  qMax: number;
  filterTypes: ParametricEqFilterType[];
  defaultFrequencies: number[];
  /** When true (ASTRO A50 Gen 4), bands 0 and 4 are fixed lowShelf / highShelf. */
  edgeShelves?: boolean;
}

// Limits for native headset drivers that cannot read a live EQ descriptor.
// Capabilities still decide which sections are available.
interface HeadsetProfile {
  bands: number;
  limit: number;
  step: number;
  frequencies: number[];
  slots: number;
  sleep?: number[];
  sleepMax?: number;
  micLedMax?: number;
  noiseMax?: number;
  parametricEq?: ParametricEqSpec;
}

const octaveBands = [32, 64, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
const proX2Freqs = [80, 240, 750, 2200, 6600];
const a50Gen5Freqs = [20, 50, 125, 250, 500, 1000, 2500, 5000, 10000, 20000];
const a50Gen4Freqs = [80, 250, 1000, 4000, 15000];

export function defaultParametricBands(spec: ParametricEqSpec): ParametricEqBand[] {
  return Array.from({ length: spec.bands }, (_, index) => {
    let filterType: ParametricEqFilterType = spec.filterTypes[0] ?? "peaking";
    if (spec.edgeShelves && index === 0) filterType = "lowShelf";
    if (spec.edgeShelves && index === spec.bands - 1) filterType = "highShelf";
    return {
      frequency: spec.defaultFrequencies[index] ?? 1000,
      gain: 0,
      qFactor: Math.min(spec.qMax, Math.max(spec.qMin, 1)),
      filterType,
    };
  });
}

export function headsetProfile(deviceId: string, frequencies: number[] = [], presetBands = 0): HeadsetProfile {
  const id = deviceId.toLowerCase();
  const base: HeadsetProfile = {bands: frequencies.length || presetBands, limit: 12, step: 1, frequencies, slots: 0, micLedMax: 3, noiseMax: 2};
  if (/^0x3329:0x4b(19|18|1e|29|28|a9)$/.test(id)) {
    return {...base, slots: 10, bands: 10, frequencies: octaveBands, sleep: [0,5,10,15,30,45,60,90,120,240]};
  }
  switch (id) {
    case "0x046d:0x0af7":
      return {
        ...base,
        bands: frequencies.length || presetBands || proX2Freqs.length,
        frequencies: frequencies.length ? frequencies : proX2Freqs,
      };
    case "0x046d:0x0ac4": return {...base, sleep: [0,1,2,5,10,15,30]};
    case "0x1e7d:0x3a37": return {...base, sleepMax: 60};
    case "0x0951:0x1718": return {...base, sleepMax: 30};
    case "0x1038:0x1290": return {...base, sleep: [0,10,20,30,40,50,60,70,80,90]};
    case "0x054c:0x0fa8": return {...base, sleep: [0,5,15,30,60,180]};
    case "0x17ef:0xa07d": return {...base, sleep: [0,60,120,240], micLedMax: 1};
    case "0x1395:0x0303": case "0x1395:0x0101": return {...base, noiseMax: 1};
    case "0x03f0:0x02cc": return {...base, bands: 10, step: 0.5};
    case "0x03f0:0x08be": return {...base, slots: 3};
    case "0x9886:0x002c":
      return {
        ...base,
        slots: 3,
        bands: 5,
        limit: 7,
        frequencies: a50Gen4Freqs,
        parametricEq: {
          bands: 5,
          minBands: 5,
          freqMin: 80,
          freqMax: 15000,
          gainMin: -7,
          gainMax: 7,
          gainStep: 1,
          qMin: 0.34,
          qMax: 10,
          filterTypes: ["lowShelf", "peaking", "highShelf"],
          defaultFrequencies: a50Gen4Freqs,
          edgeShelves: true,
        },
      };
    case "0x046d:0x0b18":
      return {
        ...base,
        bands: 10,
        limit: 6,
        step: 0.25,
        micLedMax: 1,
        frequencies: a50Gen5Freqs,
        parametricEq: {
          bands: 10,
          minBands: 1,
          freqMin: 20,
          freqMax: 20000,
          gainMin: -6,
          gainMax: 6,
          gainStep: 0.25,
          qMin: 0.031,
          qMax: 7.969,
          filterTypes: ["peaking"],
          defaultFrequencies: a50Gen5Freqs,
        },
      };
    case "0x046d:0x0b1c":
      return {
        ...base,
        bands: 10,
        limit: 6,
        step: 0.05,
        frequencies: a50Gen5Freqs,
        parametricEq: {
          bands: 10,
          minBands: 10,
          freqMin: 20,
          freqMax: 20000,
          gainMin: -6,
          gainMax: 6,
          gainStep: 0.05,
          qMin: 0.031,
          qMax: 7.969,
          filterTypes: ["peaking"],
          defaultFrequencies: a50Gen5Freqs,
        },
      };
    case "0x1038:0x12ec": return {...base, bands: 6, limit: 6, step: 0.5};
    case "0x1038:0x2269": case "0x1038:0x226d":
      return {
        ...base,
        bands: 10,
        step: 0.5,
        frequencies: octaveBands,
        sleep: [0,1,5,10,15,30,45,60,75,90],
        parametricEq: {
          bands: 10,
          minBands: 1,
          freqMin: 20,
          freqMax: 20000,
          gainMin: -12,
          gainMax: 12,
          gainStep: 0.1,
          qMin: 0.2,
          qMax: 10,
          filterTypes: ["peaking", "lowPass", "highPass", "lowShelf", "highShelf", "notch"],
          defaultFrequencies: octaveBands,
        },
      };
    case "0x1038:0x2232": case "0x1038:0x2253":
      return {
        ...base,
        bands: 10,
        limit: 10,
        step: 0.5,
        frequencies: octaveBands,
        parametricEq: {
          bands: 10,
          minBands: 1,
          freqMin: 20,
          freqMax: 20000,
          gainMin: -10,
          gainMax: 10,
          gainStep: 0.5,
          qMin: 0.2,
          qMax: 10,
          filterTypes: ["peaking", "lowPass", "highPass", "lowShelf", "highShelf"],
          defaultFrequencies: octaveBands,
        },
      };
    case "0x1038:0x12e0": case "0x1038:0x12e5":
      return {...base, bands: 10, limit: 10, slots: 4, sleep: [0,1,5,10,15,30,60]};
    case "0x1038:0x220e": case "0x1038:0x2212": case "0x1038:0x2216": case "0x1038:0x2236":
      return {...base, bands: 10, step: 0.5};
    default:
      return id.startsWith("0x1038:") && base.bands === 10 ? {...base, limit: 10} : base;
  }
}

/** Fit a saved curve to the current limits and the resolution of the device. */
export function fitCurve(
  bands: number[],
  profile: Pick<HeadsetProfile, "bands" | "limit" | "step">,
): number[] {
  const {step, limit} = profile;
  return Array.from({length: profile.bands}, (_, index) => {
    const value = bands[index] ?? 0;
    if (!Number.isFinite(value)) return 0;
    return Math.max(-limit, Math.min(limit, Math.round(value / step) * step));
  });
}

// The G522 firmware stores center frequencies and Q values with each stock
// preset. Custom curves use the fixed manual frequency grid.
export function stockEqualizer(deviceId: string, names: string[], index: number): {
  frequencies?: number[];
  equalizerPreset: number;
} | undefined {
  const name = names[index];
  if (deviceId.toLowerCase() !== "0x046d:0x0b18" || !name) return;
  // The native driver indexes the serialized BTreeMap by name.
  const equalizerPreset = [...names].sort().indexOf(name);
  switch (name.toLowerCase()) {
    case "gaming": return { equalizerPreset, frequencies: [20,50,250,400,800,1500,2500,5000,10000,19000] };
    case "gaming - fps": return { equalizerPreset, frequencies: [20,50,125,400,800,1250,2500,5000,10000,19000] };
    default: return { equalizerPreset };
  }
}
