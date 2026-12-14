import { connectVoiceChain } from "../hub/audioGraph";
import type { PreviewLevels } from "./loudness";
import { neutral, type Voice } from "../hub/voice";
import type { VoiceTelemetry } from "./dspMetering";
import labModuleUrl from "./voiceLabProcessor.ts?worker&url";

export type AbMode = "original" | "processed";

export interface ClipData {
  readonly samples: Float32Array;
  readonly sampleRate: number;
  readonly durationSec: number;
}

export interface PlaybackCallbacks {
  readonly onTelemetry: (telemetry: VoiceTelemetry) => void;
  readonly onPosition: (positionSec: number) => void;
  readonly onEnded: () => void;
  readonly onError: (error: unknown) => void;
}

/**
 * Click-free dual-branch A/B loop player reusing the exact `connectVoice` DSP chain
 * (`inputGain -> highpass -> 4-band peaking EQ -> VoiceFilter` in `voiceLabProcessor`).
 */
export class VoicePreviewEngine {
  private context: AudioContext | null = null;
  private source: AudioBufferSourceNode | null = null;
  private voice: Voice = neutral;
  private dryGain: GainNode | null = null;
  private wetGain: GainNode | null = null;
  private updateChain: ((voice: Voice) => void) | null = null;
  private ab: AbMode = "processed";
  private levels: PreviewLevels = { dry: 1, wet: 1 };
  private rafId: number | null = null;
  private startedAtCtx = 0;
  private startOffsetSec = 0;
  private loop = true;
  private playing = false;
  private disposed = false;
  private callbacks: PlaybackCallbacks;

  constructor(callbacks: PlaybackCallbacks) {
    this.callbacks = callbacks;
  }

  async start(
    clip: ClipData,
    voice: Voice,
    levels: PreviewLevels,
    ab: AbMode,
    loop: boolean,
    offsetSec = 0,
  ): Promise<void> {
    if (this.disposed) return;
    // Each start/seek gets clean delay lines, detector history and meter state.
    this.stop();
    this.voice = voice;
    this.levels = levels;
    this.ab = ab;
    this.loop = loop;
    const context = new AudioContext({ sampleRate: clip.sampleRate });
    this.context = context;
    try {
      await context.audioWorklet.addModule(labModuleUrl);
      if (context !== this.context) return;
      await context.resume();
      if (context !== this.context) return;
      this.startSource(context, clip, offsetSec);
    } catch (error: unknown) {
      if (context !== this.context) return;
      this.stop();
      this.callbacks.onError(error);
    }
  }

  private startSource(context: AudioContext, clip: ClipData, offsetSec: number): void {
    const buffer = context.createBuffer(1, clip.samples.length, clip.sampleRate);
    buffer.copyToChannel(new Float32Array(clip.samples), 0);
    const inputGain = context.createGain();
    const masterGain = context.createGain();
    this.dryGain = context.createGain();
    this.wetGain = context.createGain();
    const worklet = new AudioWorkletNode(context, "gear-voice-lab", {
      numberOfInputs: 2, outputChannelCount: [1],
    });
    worklet.port.onmessage = (event: MessageEvent<VoiceTelemetry>) => {
      if (this.context === context && this.playing) this.callbacks.onTelemetry(event.data);
    };
    this.updateChain = connectVoiceChain(inputGain, worklet, this.voice);
    worklet.connect(this.wetGain);
    this.dryGain.connect(masterGain);
    this.wetGain.connect(masterGain);
    masterGain.connect(context.destination);

    const clampedOffset = Math.max(0, Math.min(Math.max(0, clip.durationSec - 0.02), offsetSec));
    const source = context.createBufferSource();
    source.buffer = buffer;
    source.loop = this.loop;
    source.connect(this.dryGain);
    source.connect(inputGain);
    source.connect(worklet, 0, 1);
    source.onended = () => {
      if (this.source !== source || this.disposed) return;
      this.stop();
      this.callbacks.onPosition(0);
      this.callbacks.onEnded();
    };

    const now = context.currentTime;
    this.dryGain.gain.value = this.ab === "original" ? this.levels.dry : 0;
    this.wetGain.gain.value = this.ab === "processed" ? this.levels.wet : 0;
    masterGain.gain.setValueAtTime(0, now);
    masterGain.gain.setTargetAtTime(1, now, 0.005);

    this.source = source;
    this.startOffsetSec = clampedOffset;
    this.startedAtCtx = now;
    this.playing = true;
    source.start(now, clampedOffset);
    this.startRaf(clip.durationSec);
  }

  setAbMode(ab: AbMode): void {
    this.ab = ab;
    const ctx = this.context;
    if (!ctx || !this.dryGain || !this.wetGain) return;
    const now = ctx.currentTime;
    this.dryGain.gain.setTargetAtTime(ab === "original" ? this.levels.dry : 0, now, 0.008);
    this.wetGain.gain.setTargetAtTime(ab === "processed" ? this.levels.wet : 0, now, 0.008);
  }

  setLoop(loop: boolean): void {
    if (this.loop && !loop && this.context && this.source?.buffer) {
      const now = this.context.currentTime;
      this.startOffsetSec = (this.startOffsetSec + now - this.startedAtCtx) % this.source.buffer.duration;
      this.startedAtCtx = now;
    }
    this.loop = loop;
    if (this.source) {
      this.source.loop = this.loop;
    }
  }

  applyVoice(p: Voice, levels: PreviewLevels): void {
    this.voice = p;
    this.updateChain?.(p);
    this.levels = levels;
    this.setAbMode(this.ab);
  }

  stop(): void {
    this.playing = false;
    this.stopRaf();
    const ctx = this.context;
    this.context = null;
    this.dryGain = this.wetGain = null;
    this.updateChain = null;
    if (ctx) void ctx.close();
    if (this.source) {
      const prev = this.source;
      this.source = null;
      prev.onended = null;
      try {
        prev.stop();
      } catch {
        // Ignore already-stopped BufferSource.
      }
      prev.disconnect();
    }
  }

  private startRaf(durationSec: number): void {
    this.stopRaf();
    const tick = (): void => {
      if (!this.playing || !this.context || this.disposed) return;
      const elapsed = Math.max(0, this.context.currentTime - this.startedAtCtx);
      const pos = this.loop && durationSec > 0
        ? (this.startOffsetSec + elapsed) % durationSec
        : Math.min(durationSec, this.startOffsetSec + elapsed);
      this.callbacks.onPosition(pos);
      this.rafId = window.requestAnimationFrame(tick);
    };
    this.rafId = window.requestAnimationFrame(tick);
  }

  private stopRaf(): void {
    if (this.rafId !== null) {
      window.cancelAnimationFrame(this.rafId);
      this.rafId = null;
    }
  }

  dispose(): void {
    this.disposed = true;
    this.stop();
  }
}
