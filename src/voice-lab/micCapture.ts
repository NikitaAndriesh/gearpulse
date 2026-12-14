import type { AudioEndpoint } from "../hub/types";
import captureModuleUrl from "./captureProcessor.ts?worker&url";
import { encodeWavBlob } from "./offlineDsp";
import type { ClipData } from "./previewEngine";

export const MIN_RECORD_SEC = 3;
export const MAX_RECORD_SEC = 15;

export function canonicalDeviceName(name: string): string {
  return name
    .toLowerCase()
    .replace(/\s*\([a-f0-9]{4}:[a-f0-9]{4}\)$/i, "")
    .replace(/[^\p{L}\d]/gu, "");
}

/**
 * Opens a mono capture stream for the selected WASAPI `AudioEndpoint` with platform
 * `echoCancellation` enabled (free AEC in WebView2) while keeping `autoGainControl`
 * and `noiseSuppression` disabled so GearPulse's own RNNoise + clean gain chain runs uncolored.
 */
export async function openSelectedMicStream(
  mic: AudioEndpoint,
  signal: AbortSignal,
  unavailableMessage: string,
): Promise<{ stream: MediaStream; devices: MediaDeviceInfo[] }> {
  if (!navigator.mediaDevices?.getUserMedia) {
    throw new Error(unavailableMessage);
  }
  const capture = async (deviceId?: string): Promise<MediaStream> => {
    const stream = await navigator.mediaDevices.getUserMedia({
      audio: {
        deviceId: deviceId ? { exact: deviceId } : undefined,
        channelCount: 1,
        autoGainControl: false,
        echoCancellation: true,
        noiseSuppression: false,
      },
    });
    const close = (): void => {
      stream.getTracks().forEach((track) => track.stop());
    };
    if (signal.aborted) {
      close();
      throw new Error("Cancelled");
    }
    signal.addEventListener("abort", close, { once: true });
    return stream;
  };

  const wanted = canonicalDeviceName(mic.name);
  const known = await navigator.mediaDevices.enumerateDevices();
  if (signal.aborted) throw new Error("Cancelled");

  const initial = known.find(
    (d) => d.kind === "audioinput" && canonicalDeviceName(d.label) === wanted,
  );
  let stream = await capture(initial?.deviceId);
  const devices = await navigator.mediaDevices.enumerateDevices();
  if (signal.aborted) throw new Error("Cancelled");

  const chosen = devices.find(
    (d) => d.kind === "audioinput" && canonicalDeviceName(d.label) === wanted,
  );
  if (chosen && chosen.deviceId !== stream.getAudioTracks()[0]?.getSettings().deviceId) {
    stream.getTracks().forEach((t) => t.stop());
    stream = await capture(chosen.deviceId);
  } else if (!chosen && !mic.isDefault) {
    stream.getTracks().forEach((t) => t.stop());
    throw new Error(unavailableMessage);
  }

  return { stream, devices };
}

export interface RecordCallbacks {
  readonly onProgress: (elapsedSec: number, levelLinear: number, livePeaks: number[]) => void;
}

export interface ActiveRecording {
  readonly stop: () => void;
  readonly done: Promise<ClipData | null>;
}

/**
 * Records raw PCM samples from the selected microphone directly into memory
 * (`3–15 s`, auto-stopping at `15 s`). Never persists or uploads anything.
 */
export function startMicRecording(
  mic: AudioEndpoint,
  callbacks: RecordCallbacks,
  unavailableMessage: string,
  externalSignal: AbortSignal,
): ActiveRecording {
  const controller = new AbortController();
  const onAbort = (): void => controller.abort();
  externalSignal.addEventListener("abort", onAbort, { once: true });

  let finishEarly: (() => void) | null = null;
  let cancelled = false;

  const stop = (): void => {
    if (finishEarly) finishEarly();
    else {
      cancelled = true;
      controller.abort();
    }
  };

  const done = (async (): Promise<ClipData | null> => {
    if (externalSignal.aborted) return null;
    const context = new AudioContext();
    const signal = controller.signal;
    const chunks: Float32Array[] = [];
    let totalSamples = 0;
    const livePeaks: number[] = [];

    const cleanup = (): void => {
      externalSignal.removeEventListener("abort", onAbort);
      controller.abort();
      void context.close();
    };

    try {
      await context.audioWorklet.addModule(captureModuleUrl);
      if (signal.aborted || cancelled) return null;

      const { stream } = await openSelectedMicStream(mic, signal, unavailableMessage);
      if (signal.aborted || cancelled) return null;

      await context.resume();
      if (signal.aborted) return null;
      const source = context.createMediaStreamSource(stream);
      const captureNode = new AudioWorkletNode(context, "gear-voice-capture");
      const silentOut = context.createGain();
      silentOut.gain.value = 0;

      source.connect(captureNode);
      captureNode.connect(silentOut);
      silentOut.connect(context.destination);

      const maxSamples = Math.round(context.sampleRate * MAX_RECORD_SEC);
      const binSize = Math.max(256, Math.round(context.sampleRate * 0.08));
      const meterSamples = Math.round(context.sampleRate * 0.032);
      let meterPower = 0;
      let meterCount = 0;
      let currentBinPeak = 0;
      let currentBinCount = 0;

      return await new Promise<ClipData | null>((resolve) => {
        let settled = false;
        const complete = (discard: boolean): void => {
          if (settled) return;
          settled = true;
          captureNode.port.onmessage = null;
          stream.getTracks().forEach((t) => t.stop());
          if (discard || totalSamples === 0) {
            resolve(null);
            return;
          }
          const merged = new Float32Array(totalSamples);
          let offset = 0;
          for (const chunk of chunks) {
            merged.set(chunk, offset);
            offset += chunk.length;
          }
          resolve({
            samples: merged,
            sampleRate: context.sampleRate,
            durationSec: totalSamples / context.sampleRate,
          });
        };

        finishEarly = () => complete(false);
        signal.addEventListener("abort", () => complete(true), { once: true });
        stream.getAudioTracks().forEach((t) => {
          t.onended = () => complete(false);
        });

        captureNode.port.onmessage = (event: MessageEvent<Float32Array>) => {
          if (settled) return;
          const chunk = event.data;
          const remaining = maxSamples - totalSamples;
          if (remaining <= 0) {
            complete(false);
            return;
          }
          const slice = chunk.length > remaining ? chunk.subarray(0, remaining) : chunk;
          chunks.push(new Float32Array(slice));
          totalSamples += slice.length;

          for (let i = 0; i < slice.length; i++) {
            const abs = Math.abs(slice[i] ?? 0);
            meterPower += abs * abs;
            if (abs > currentBinPeak) currentBinPeak = abs;
            currentBinCount += 1;
            if (currentBinCount >= binSize) {
              livePeaks.push(Math.min(1, currentBinPeak));
              if (livePeaks.length > 160) livePeaks.shift();
              currentBinPeak = 0;
              currentBinCount = 0;
            }
          }

          // Match the worklets' RMS meter while retaining peaks in the waveform.
          meterCount += slice.length;
          if (meterCount >= meterSamples || totalSamples >= maxSamples) {
            callbacks.onProgress(totalSamples / context.sampleRate, Math.sqrt(meterPower / meterCount), livePeaks.slice());
            meterPower = meterCount = 0;
          }

          if (totalSamples >= maxSamples) {
            complete(false);
          }
        };
      });
    } catch (error: unknown) {
      if (signal.aborted) return null;
      throw error;
    } finally {
      cleanup();
    }
  })();

  return { stop, done };
}

interface SavePickerWindow extends Window {
  showSaveFilePicker?: (options: {
    suggestedName?: string;
    types?: Array<{ description: string; accept: Record<string, string[]> }>;
  }) => Promise<{
    createWritable: () => Promise<{
      write: (data: Blob) => Promise<void>;
      close: () => Promise<void>;
    }>;
  }>;
}

/** Saves the in-memory WAV clip to a user-chosen local file (never uploads). */
export async function saveWavClipLocally(
  samples: Float32Array,
  sampleRate: number,
  suggestedName: string,
): Promise<boolean> {
  const blob = encodeWavBlob(samples, sampleRate);
  const picker = (window as SavePickerWindow).showSaveFilePicker;
  if (typeof picker === "function") {
    try {
      const handle = await picker.call(window, {
        suggestedName,
        types: [{ description: "WAV audio", accept: { "audio/wav": [".wav"] } }],
      });
      const writable = await handle.createWritable();
      await writable.write(blob);
      await writable.close();
      return true;
    } catch (error: unknown) {
      if (error instanceof DOMException && error.name === "AbortError") {
        return false;
      }
      // Fall back to standard download anchor if picker is blocked in WebView2.
    }
  }

  const url = URL.createObjectURL(blob);
  const anchor = document.createElement("a");
  anchor.href = url;
  anchor.download = suggestedName;
  anchor.style.display = "none";
  document.body.appendChild(anchor);
  anchor.click();
  window.setTimeout(() => {
    anchor.remove();
    URL.revokeObjectURL(url);
  }, 1000);
  return true;
}
