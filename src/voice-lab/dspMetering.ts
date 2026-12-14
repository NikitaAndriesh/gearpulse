import type { VoiceFilter } from "../hub/voice.ts";

export interface VoiceTelemetry {
  readonly inputDb: number;
  readonly outputDb: number;
  readonly gainReductionDb: number;
  readonly gateClosed: boolean;
}

const MIN_DB = -96;

export function linearToDb(value: number): number {
  if (!Number.isFinite(value) || value <= 1e-6) return MIN_DB;
  return Math.max(MIN_DB, 20 * Math.log10(value));
}

/** Accumulate the entire reporting interval and read dynamics directly from the DSP. */
export class VoiceMeter {
  private readonly filter: VoiceFilter;
  private inputPower = 0;
  private outputPower = 0;
  private samples = 0;
  private minGain = 1;

  constructor(filter: VoiceFilter) { this.filter = filter; }

  addBlock(input: Float32Array, output: Float32Array): void {
    const count = Math.min(input.length, output.length);
    for (let i = 0; i < count; i++) {
      const x = input[i] ?? 0;
      const y = output[i] ?? 0;
      this.inputPower += x * x;
      this.outputPower += y * y;
    }
    this.samples += count;
    this.minGain = Math.min(this.minGain, this.filter.minimumDynamicsGain);
  }

  report(): VoiceTelemetry {
    const count = Math.max(1, this.samples);
    const telemetry = {
      inputDb: linearToDb(Math.sqrt(this.inputPower / count)),
      outputDb: linearToDb(Math.sqrt(this.outputPower / count)),
      gainReductionDb: linearToDb(this.minGain),
      gateClosed: this.filter.gateClosed,
    };
    this.inputPower = this.outputPower = this.samples = 0;
    this.minGain = 1;
    return telemetry;
  }
}

export const EMPTY_TELEMETRY: VoiceTelemetry = {
  inputDb: -96,
  outputDb: -96,
  gainReductionDb: 0,
  gateClosed: false,
};

export function dbToBarPercent(db: number, minDb = -60, maxDb = 0): number {
  if (!Number.isFinite(db) || db <= minDb) return 0;
  return Math.min(100, Math.max(0, ((db - minDb) / (maxDb - minDb)) * 100));
}
