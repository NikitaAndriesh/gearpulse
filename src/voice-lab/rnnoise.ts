import "./rnnoiseWorkletShim.ts";
import createRNNWasmModuleSync, {
  type RnnoiseWasmModule,
} from "@jitsi/rnnoise-wasm/dist/rnnoise-sync.js";

export const RNNOISE_SAMPLE_RATE = 48000;
export const RNNOISE_FRAME_SIZE = 480;
// 480-sample framing buffer + 960-sample RNNoise v0.2 overlap-add/lookahead latency.
const RNNOISE_TOTAL_DELAY_SAMPLES = RNNOISE_FRAME_SIZE * 3;
const PCM16_SCALE = 32768;
const INV_PCM16_SCALE = 1 / 32768;

let cachedModule: RnnoiseWasmModule | null | undefined;

function loadRnnoiseModule(): RnnoiseWasmModule | null {
  if (cachedModule !== undefined) return cachedModule;
  try {
    cachedModule = createRNNWasmModuleSync();
  } catch {
    cachedModule = null;
  }
  return cachedModule;
}

/**
 * Streaming 48 kHz / 480-sample RNNoise WASM wrapper with latency-aligned
 * dry delay so wet/dry blending never causes comb filtering.
 */
export class RnnoiseSession {
  private readonly mod: RnnoiseWasmModule;
  private statePtr: number;
  private bufPtr: number;
  private readonly inFrame = new Float32Array(RNNOISE_FRAME_SIZE);
  private readonly outFrame = new Float32Array(RNNOISE_FRAME_SIZE);
  private readonly dryDelay = new Float32Array(RNNOISE_TOTAL_DELAY_SAMPLES);
  private pos = 0;
  private dryPos = 0;
  private disposed = false;

  private constructor(mod: RnnoiseWasmModule, statePtr: number, bufPtr: number) {
    this.mod = mod;
    this.statePtr = statePtr;
    this.bufPtr = bufPtr;
  }

  static create(sampleRate: number): RnnoiseSession | null {
    if (sampleRate !== RNNOISE_SAMPLE_RATE) return null;
    const mod = loadRnnoiseModule();
    if (!mod) return null;
    try {
      const statePtr = mod._rnnoise_create(0);
      if (!statePtr) return null;
      const bufPtr = mod._malloc(RNNOISE_FRAME_SIZE * 4);
      if (!bufPtr) {
        mod._rnnoise_destroy(statePtr);
        return null;
      }
      return new RnnoiseSession(mod, statePtr, bufPtr);
    } catch {
      return null;
    }
  }

  /** Processes one 48 kHz sample and blends RNNoise output with the time-aligned dry sample. */
  processSample(sample: number, wetMix: number): number {
    if (this.disposed) return sample;

    const i = this.pos;
    const di = this.dryPos;
    const dry = this.dryDelay[di] ?? 0;
    const wet = this.outFrame[i] ?? 0;

    this.dryDelay[di] = sample;
    this.dryPos = di + 1 === RNNOISE_TOTAL_DELAY_SAMPLES ? 0 : di + 1;
    this.inFrame[i] = sample;
    this.pos = i + 1;

    if (this.pos === RNNOISE_FRAME_SIZE) {
      const base = this.bufPtr >> 2;
      const heap = this.mod.HEAPF32;
      for (let k = 0; k < RNNOISE_FRAME_SIZE; k++) {
        heap[base + k] = (this.inFrame[k] ?? 0) * PCM16_SCALE;
      }
      this.mod._rnnoise_process_frame(this.statePtr, this.bufPtr, this.bufPtr);
      const outHeap = this.mod.HEAPF32;
      for (let k = 0; k < RNNOISE_FRAME_SIZE; k++) {
        this.outFrame[k] = (outHeap[base + k] ?? 0) * INV_PCM16_SCALE;
      }
      this.pos = 0;
    }

    const clampedMix = wetMix <= 0 ? 0 : wetMix >= 1 ? 1 : wetMix;
    return dry + clampedMix * (wet - dry);
  }

  reset(): void {
    this.inFrame.fill(0);
    this.outFrame.fill(0);
    this.dryDelay.fill(0);
    this.pos = 0;
    this.dryPos = 0;
  }

  dispose(): void {
    if (this.disposed) return;
    this.disposed = true;
    if (this.bufPtr) {
      this.mod._free(this.bufPtr);
      this.bufPtr = 0;
    }
    if (this.statePtr) {
      this.mod._rnnoise_destroy(this.statePtr);
      this.statePtr = 0;
    }
  }
}
