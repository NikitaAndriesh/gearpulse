import { RnnoiseSession } from "../voice-lab/rnnoise.ts";

// Each stage has a neutral position. All time constants are independent of block size.
export const neutral = {
  gain: 0, low: 0, mid: 0, high: 0, highpass: 0,
  noise: 0, gate: -80, threshold: -18, ratio: 1, attack: 8, release: 140,
  pop: 0, ess: 0, limit: 0, fx: 0,
  // Append only. Saved profiles use positional arrays.
  nasalHz: 560, nasalGain: 0,
};
export type Voice = typeof neutral;
export const voiceKeys = Object.keys(neutral) as (keyof Voice)[];
type Parameter = [string, string, number, number, string];
export const params: Record<keyof Voice, Parameter> = {
  gain: ["Input gain","Усиление",-12,18,"dB"],
  low: ["Bass · 150 Hz","Низ · 150 Гц",-12,12,"dB"],
  mid: ["Presence · 1.8 kHz","Середина · 1,8 кГц",-12,12,"dB"],
  high: ["Air · 7 kHz","Верх · 7 кГц",-12,12,"dB"],
  highpass: ["Low cut","Срез низких частот",0,220,"Hz"],
  noise: ["Noise reduction","Шумоподавление",0,100,"%"],
  gate: ["Expander threshold","Порог экспандера",-80,-15,"dB"],
  threshold: ["Compressor threshold","Порог компрессора",-48,0,"dB"],
  ratio: ["Compression","Сжатие",1,12,":1"],
  attack: ["Attack","Атака",1,60,"ms"],
  release: ["Release","Восстановление",20,500,"ms"],
  pop: ["De-popper","Взрывные согласные",0,100,"%"],
  ess: ["De-esser","Свистящие согласные",0,100,"%"],
  limit: ["Limiter","Лимитер",-18,0,"dB"],
  fx: ["Voice effect","Эффект голоса",0,2,""],
  nasalHz: ["Nasal frequency","Частота гнусавости",400,1200,"Hz"],
  nasalGain: ["Nasal cut","Подавление гнусавости",-12,0,"dB"],
};

const legacyVoiceLength = voiceKeys.indexOf("nasalHz");

export function parseVoice(values: number[]): Voice | null {
  if (values.length !== legacyVoiceLength && values.length !== voiceKeys.length) return null;
  const result = {...neutral};
  for (const [index, key] of voiceKeys.entries()) {
    if (index === values.length) break;
    const v = values[index];
    const spec = params[key];
    if (v === undefined || !Number.isInteger(v) || v < spec[2] || v > spec[3]) return null;
    result[key] = v;
  }
  return result;
}

// Factory thresholds use the measured -59 dBFS room floor plus input gain
// and 9-10 dB of clearance. Auto-tune measures the current room instead.
export const speech: Voice = {
  ...neutral, gain: 5, highpass: 85, low: 1, nasalGain: -6, mid: 4, high: 2,
  noise: 60, gate: -44, threshold: -32, ratio: 3, attack: 10, release: 155,
  pop: 35, ess: 35, limit: -3,
};

export const voiceProfiles: ReadonlyArray<readonly [string, string, Voice]> = [
  ["Natural", "Чистый", {
    ...speech, gain: 2, highpass: 70, nasalGain: -4, mid: 2, high: 1, noise: 45,
    gate: -48, threshold: -32, ratio: 2, attack: 18, release: 200, pop: 20, ess: 15,
  }],
  ["Speech", "Речь", speech],
  ["Broadcast", "Эфир", {
    ...speech, gain: 7, highpass: 75, low: 4, nasalGain: -7, mid: 3, high: 3,
    noise: 55, gate: -42, threshold: -31, ratio: 4, attack: 6, release: 125, ess: 50,
  }],
  ["Noisy room", "Шумная комната", {
    ...speech, gain: 6, highpass: 120, low: -1, nasalGain: -5, mid: 5, high: 1,
    noise: 90, gate: -43, threshold: -30, attack: 8, release: 180, pop: 60,
  }],
];

/** Center frequency, linear Q and dB gain in signal order for all three render paths. */
export function voiceBands(p: Voice): ReadonlyArray<readonly [number, number, number]> {
  return [[150, 1, p.low], [p.nasalHz, 2.4, p.nasalGain], [1800, 1, p.mid], [7000, 1, p.high]];
}

const amplitude = (db: number): number => 10 ** (db / 20);

const EXPANDER_HOLD_SEC = 0.08;
const EXPANDER_RANGE_DB = -20;
const EXPANDER_FLOOR_LINEAR = amplitude(EXPANDER_RANGE_DB);
const EXPANDER_HYSTERESIS_POWER = 10 ** (-2 / 10);
const COMP_KNEE_DB = 3;
const NOISE_FALLBACK_FLOOR = 0.18;

export class VoiceFilter {
  private rate: number;
  private low = 0;
  private body = 0;
  private splitMid = 0;
  private gateSq = 0;
  private compSq = 0;
  private lowNoiseFloor = 0.002;
  private highNoiseFloor = 0.002;
  private fallbackNoiseGain = 1;
  private expander = 1;
  private gateHold = 0;
  private compression = 1;
  private limitEnv = 0;
  private limiterGain = 1;
  private blockMinGain = 1;
  private broadbandLevel = 0;
  private popLevel = 0;
  private essLevel = 0;
  private phase = 0;
  private radio = 0;
  private radioBass = 0;
  private rnnoise: RnnoiseSession | null = null;
  private rnnoiseTried = false;

  constructor(rate: number) { this.rate = rate > 0 ? rate : 48000; }

  // Expose actual dynamics instead of reconstructing them from sparse, dry meter blocks.
  get gateClosed(): boolean { return this.expander < 0.9; }
  get dynamicsGain(): number { return this.compression * this.limiterGain; }
  get minimumDynamicsGain(): number { return this.blockMinGain; }

  private ensureRnnoise(): RnnoiseSession | null {
    if (!this.rnnoiseTried) {
      this.rnnoiseTried = true;
      this.rnnoise = RnnoiseSession.create(this.rate);
    }
    return this.rnnoise;
  }

  dispose(): void {
    this.rnnoise?.dispose();
    this.rnnoise = null;
    this.rnnoiseTried = false;
  }

  process(input: Float32Array, output: Float32Array, p: Voice): void {
    const pole = (hz: number): number => 1 - Math.exp(-2 * Math.PI * hz / this.rate);
    const time = (ms: number): number => 1 - Math.exp(-1000 / (ms * this.rate));
    const bass = pole(150), treble = pole(4400), split = pole(1200), band = pole(3000), highPass = pole(320);
    const fast = time(1.5), slow = time(60);
    const compRmsAlpha = time(25);
    const gateRmsAlpha = time(4), expOpen = time(2), expClose = time(16);
    const rise = time(p.attack), fall = time(p.release);
    const limitRelease = time(45);
    const learn = time(1200), decay = time(50);
    const nrAttack = time(18), nrRelease = time(85);
    const holdSamples = Math.round(EXPANDER_HOLD_SEC * this.rate);

    const openSq = p.gate === -80 ? 0 : 10 ** (p.gate / 10);
    const closeSq = openSq * EXPANDER_HYSTERESIS_POWER;
    const thresholdDb = p.threshold;
    const ceiling = amplitude(p.limit);
    // An off stage must neither leak its release tail nor replay buffered audio on re-enable.
    if (p.noise === 0 && this.rnnoiseTried) {
      this.dispose();
      this.splitMid = 0;
      this.lowNoiseFloor = this.highNoiseFloor = 0.002;
      this.fallbackNoiseGain = 1;
    }
    if (p.gate === -80) this.expander = 1;
    if (p.ratio === 1) this.compression = 1;
    if (p.limit === 0) this.limitEnv = 0;
    if (!p.pop && !p.ess) {
      this.low = this.body = this.popLevel = this.essLevel = this.broadbandLevel = 0;
    }
    if (p.fx !== 1) this.radioBass = this.radio = 0;
    if (p.fx !== 2) this.phase = 0;
    this.blockMinGain = 1;
    const useRnnoise = p.noise > 0 ? this.ensureRnnoise() : null;

    for (let i = 0; i < input.length; i++) {
      let x = input[i] ?? 0;

      // 1. Dynamic de-popper (low <150 Hz) and de-esser (high >4.4 kHz).
      if (p.pop > 0 || p.ess > 0) {
        this.low += bass * (x - this.low);
        this.body += treble * (x - this.body);
        const hiss = x - this.body;
        // Detect band dominance relative to the voice, including on quiet microphones.
        // The floor keeps room noise alone from triggering either detector.
        this.broadbandLevel += (Math.abs(x) - this.broadbandLevel) * (Math.abs(x) > this.broadbandLevel ? fast : slow);
        const reference = Math.max(0.006, this.broadbandLevel);
        this.popLevel += (Math.abs(this.low) - this.popLevel) * (Math.abs(this.low) > this.popLevel ? fast : slow);
        this.essLevel += (Math.abs(hiss) - this.essLevel) * (Math.abs(hiss) > this.essLevel ? fast : slow);
        if (p.pop > 0) {
          const amount = Math.min(1, Math.max(0, (this.popLevel / reference - 0.42) * 2));
          x -= this.low * p.pop / 100 * amount;
        }
        if (p.ess > 0) {
          const amount = Math.min(1, Math.max(0, (this.essLevel / reference - 0.32) * 3));
          x -= hiss * p.ess / 100 * amount;
        }
      }

      // 2. Natural noise reduction: RNNoise WASM with wet/dry mix at 48 kHz,
      //    or smoothed dual-band spectral gain floor fallback otherwise.
      if (p.noise > 0) {
        if (useRnnoise) {
          x = useRnnoise.processSample(x, p.noise / 100);
        } else {
          this.splitMid += split * (x - this.splitMid);
          const lowBand = this.splitMid;
          const highBand = x - lowBand;
          const lowMag = Math.min(Math.abs(lowBand), 0.02);
          const highMag = Math.min(Math.abs(highBand), 0.02);
          this.lowNoiseFloor += (lowMag - this.lowNoiseFloor) * (lowMag > this.lowNoiseFloor ? learn : decay);
          this.highNoiseFloor += (highMag - this.highNoiseFloor) * (highMag > this.highNoiseFloor ? learn : decay);
          const estNoise = this.lowNoiseFloor + this.highNoiseFloor;
          const sigMag = Math.max(Math.abs(x), 1e-7);
          const minGain = 1 - (1 - NOISE_FALLBACK_FLOOR) * (p.noise / 100);
          const snrRatio = Math.min(1, (1.6 * estNoise) / sigMag);
          const targetNr = Math.max(minGain, 1 - (p.noise / 100) * snrRatio);
          this.fallbackNoiseGain += (targetNr - this.fallbackNoiseGain) * (targetNr < this.fallbackNoiseGain ? nrAttack : nrRelease);
          x *= this.fallbackNoiseGain;
        }
      }

      // 3. Short RMS detector follows the delayed RNNoise mix. Hysteresis and
      // hold protect word endings without a second long peak-envelope decay.
      this.gateSq += gateRmsAlpha * (x * x - this.gateSq);
      let expanderTarget = 1;
      if (openSq > 0) {
        if (this.gateSq >= (this.gateHold > 0 ? closeSq : openSq)) {
          this.gateHold = holdSamples;
        } else if (this.gateHold > 0) {
          this.gateHold -= 1;
        } else {
          // Squaring the power ratio yields a 5:1 downward expansion curve.
          const powerRatio = this.gateSq / openSq;
          expanderTarget = Math.max(EXPANDER_FLOOR_LINEAR, powerRatio * powerRatio);
        }
      } else {
        this.gateHold = 0;
      }
      this.expander += (expanderTarget - this.expander) * (expanderTarget > this.expander ? expOpen : expClose);

      // 4. Gentle soft-knee RMS compressor (3 dB knee, 25 ms RMS window).
      this.compSq += compRmsAlpha * (x * x - this.compSq);
      let compTarget = 1;
      if (p.ratio > 1) {
        const levelDb = 10 * Math.log10(Math.max(this.compSq, 1e-14));
        const halfKnee = COMP_KNEE_DB * 0.5;
        let compDb = 0;
        if (levelDb >= thresholdDb + halfKnee) {
          compDb = (thresholdDb - levelDb) * (1 - 1 / p.ratio);
        } else if (levelDb > thresholdDb - halfKnee) {
          const over = levelDb - thresholdDb + halfKnee;
          compDb = -(1 - 1 / p.ratio) * (over * over) / (2 * COMP_KNEE_DB);
        }
        if (compDb < 0) {
          compTarget = 10 ** (compDb / 20);
        }
      }
      this.compression += (compTarget - this.compression) * (compTarget < this.compression ? rise : fall);

      x *= this.expander * this.compression;

      // 5. Optional voice effects (never enabled by Auto-tune).
      if (p.fx === 1) {
        this.radioBass += highPass * (x - this.radioBass);
        this.radio += band * (x - this.radioBass - this.radio);
        x = Math.tanh(this.radio * 4) * 0.65;
      } else if (p.fx === 2) {
        this.phase = (this.phase + 44 / this.rate) % 1;
        x *= Math.cos(2 * Math.PI * this.phase);
      }

      // 6. Smooth safety peak limiter + hard ceiling guard.
      this.limiterGain = 1;
      if (p.limit < 0) {
        const absX = Math.abs(x);
        this.limitEnv = absX > this.limitEnv ? absX : this.limitEnv + limitRelease * (absX - this.limitEnv);
        this.limiterGain = this.limitEnv > ceiling ? ceiling / this.limitEnv : 1;
        x = Math.min(ceiling, Math.max(-ceiling, x * this.limiterGain));
      }
      this.blockMinGain = Math.min(this.blockMinGain, this.dynamicsGain);
      output[i] = x;
    }
  }
}
