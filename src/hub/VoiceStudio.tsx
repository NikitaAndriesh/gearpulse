import {
  ChevronDown,
  Download,
  Mic,
  MicOff,
  Play,
  Radio,
  Repeat,
  RotateCcw,
  Sparkles,
  Square,
  Trash2,
} from "lucide-react";
import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type ReactNode,
} from "react";
import { errorMessage } from "./api";
import { connectVoice, verifyVoiceGraph, virtualInputs } from "./audioGraph";
import { useHubLocale, useHubT } from "./i18n";
import { PresetBar } from "./PresetBar";
import type { AudioEndpoint, Notify, UnifiedWirelessDevice } from "./types";
import { neutral, params, parseVoice, speech, voiceKeys, voiceProfiles as profiles, type Voice } from "./voice";
import { matchPreviewLevels, measureLoudness } from "../voice-lab/loudness";
import { analyzeVoice, formatAutoTuneSummary } from "../voice-lab/analyzeVoice";
import { dbToBarPercent, EMPTY_TELEMETRY, linearToDb, type VoiceTelemetry } from "../voice-lab/dspMetering";
import {
  canonicalDeviceName,
  MAX_RECORD_SEC,
  MIN_RECORD_SEC,
  openSelectedMicStream,
  saveWavClipLocally,
  startMicRecording,
  type ActiveRecording,
} from "../voice-lab/micCapture";
import {
  computeWaveformPeaks,
  processVoiceBuffer,
  renderPresetPreview,
  type PresetPreview,
} from "../voice-lab/offlineDsp";
import { VoicePreviewEngine, type AbMode, type ClipData } from "../voice-lab/previewEngine";
import { VoiceWaveform } from "../voice-lab/VoiceWaveform";
import "../voice-lab/voice-lab.css";

const SIMPLE_KEYS = ["noise", "nasalGain", "mid", "gain"] as const;
const TONE_KEYS: ReadonlyArray<keyof Voice> = ["low", "mid", "high", "highpass", "nasalHz", "nasalGain"];
const CLEANUP_KEYS: ReadonlyArray<keyof Voice> = ["noise", "gate", "pop", "ess"];
const DYNAMICS_KEYS: ReadonlyArray<keyof Voice> = ["threshold", "ratio", "attack", "release", "limit"];

const SIGNED_DB_KEYS = new Set<keyof Voice>(["gain", "low", "mid", "high"]);

const OFF_WHEN_NEUTRAL = new Set<keyof Voice>([
  "highpass",
  "nasalGain",
  "noise",
  "pop",
  "ess",
  "gate",
  "ratio",
  "limit",
]);

const SECTION_STORAGE_KEY = "gear.voiceLab.sections.v1";
type SectionId = "tone" | "cleanup" | "dynamics" | "effect";
const DEFAULT_SECTIONS: Record<SectionId, boolean> = {
  tone: false,
  cleanup: false,
  dynamics: false,
  effect: false,
};

function readSectionsState(): Record<SectionId, boolean> {
  try {
    const saved = localStorage.getItem(SECTION_STORAGE_KEY);
    if (!saved) return { ...DEFAULT_SECTIONS };
    const raw: unknown = JSON.parse(saved);
    if (typeof raw !== "object" || raw === null) return { ...DEFAULT_SECTIONS };
    const record = raw as Record<string, unknown>;
    return {
      tone: record.tone === true,
      cleanup: record.cleanup === true,
      dynamics: record.dynamics === true,
      effect: record.effect === true,
    };
  } catch {
    return { ...DEFAULT_SECTIONS };
  }
}

function writeSectionsState(state: Record<SectionId, boolean>): void {
  try {
    localStorage.setItem(SECTION_STORAGE_KEY, JSON.stringify(state));
  } catch {
    // Ignore storage quota or private-mode failures.
  }
}

const WAVEFORM_BINS = 140;
const CHIP_PREVIEW_BINS = 16;

function readProfile(key: string): Voice {
  try {
    const saved = localStorage.getItem(key);
    if (saved === null) return speech;
    const raw: unknown = JSON.parse(saved);
    if (Array.isArray(raw)) return parseVoice(raw) ?? neutral;
  } catch {
    // Start neutral if local data is unreadable.
  }
  return neutral;
}

export function VoiceStudio({
  device,
  microphones,
  notify,
}: {
  device: UnifiedWirelessDevice | null;
  microphones: AudioEndpoint[];
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const model = canonicalDeviceName(device?.model ?? "").replace(/^logitechg?/, "");
  const best =
    microphones.find((m) => model.length >= 4 && canonicalDeviceName(m.name).includes(model)) ??
    microphones.find((m) => m.isDefault) ??
    microphones[0];
  const [selectedId, setSelectedId] = useState("");
  const mic = microphones.find((m) => m.id === selectedId) ?? best;

  if (!mic) {
    return (
      <section className="om-panel voice-studio voice-lab" aria-label={t.voiceLab.title}>
        <div className="vl-empty-mic" role="status">
          <MicOff size={22} strokeWidth={1.7} aria-hidden="true" />
          <strong>{t.voiceLab.noMicTitle}</strong>
          <p>{t.voiceLab.noMicBody}</p>
        </div>
      </section>
    );
  }

  const storage = `voice.${device?.key ?? "system"}.${mic.id}`;
  return (
    <VoiceLabSession
      key={storage}
      storage={storage}
      mic={mic}
      microphones={microphones}
      onSelectMic={setSelectedId}
      notify={notify}
    />
  );
}

function VoiceLabSession({
  storage,
  mic,
  microphones,
  onSelectMic,
  notify,
}: {
  storage: string;
  mic: AudioEndpoint;
  microphones: AudioEndpoint[];
  onSelectMic: (id: string) => void;
  notify: Notify;
}): ReactNode {
  const locale = useHubLocale();
  const lang = locale === "ru" ? 1 : 0;
  const t = useHubT();
  const vl = t.voiceLab;

  const [v, setV] = useState<Voice>(() => readProfile(`gear.active.${storage}`));
  const [ready, setReady] = useState(false);
  const [sinks, setSinks] = useState<MediaDeviceInfo[]>([]);

  const [clip, setClip] = useState<ClipData | null>(null);
  const [recording, setRecording] = useState(false);
  const [recordSec, setRecordSec] = useState(0);
  const [recordLevel, setRecordLevel] = useState(0);
  const [livePeaks, setLivePeaks] = useState<number[]>([]);

  const [playing, setPlaying] = useState(false);
  const [loop, setLoop] = useState(true);
  const [abMode, setAbMode] = useState<AbMode>("processed");
  const [playheadSec, setPlayheadSec] = useState(0);
  const [telemetry, setTelemetry] = useState<VoiceTelemetry>(EMPTY_TELEMETRY);

  const [liveSinkId, setLiveSinkId] = useState<string | null>(null);
  const [autoTuneBackup, setAutoTuneBackup] = useState<Voice | null>(null);
  const [tunedSummaryVisible, setTunedSummaryVisible] = useState(false);
  const [openSections, setOpenSections] = useState<Record<SectionId, boolean>>(readSectionsState);

  const handleSectionToggle = useCallback((id: SectionId, isOpen: boolean): void => {
    setOpenSections((prev) => {
      if (prev[id] === isOpen) return prev;
      const next = { ...prev, [id]: isOpen };
      writeSectionsState(next);
      return next;
    });
  }, []);

  const voiceRef = useRef(v);
  const recordingHandleRef = useRef<ActiveRecording | null>(null);
  const recordAbortRef = useRef<AbortController | null>(null);
  const liveAbortRef = useRef<AbortController | null>(null);
  const liveUpdateRef = useRef<((value: Voice) => void) | null>(null);
  const previewEngineRef = useRef<VoicePreviewEngine | null>(null);

  const originalLevel = useMemo(
    () => clip ? measureLoudness(clip.samples, clip.sampleRate) : null,
    [clip],
  );
  const { processedPeaks, levels } = useMemo(() => {
    if (!clip || !originalLevel) return { processedPeaks: [], levels: { dry: 1, wet: 1 } };
    const processed = processVoiceBuffer(clip.samples, clip.sampleRate, v);
    return {
      processedPeaks: computeWaveformPeaks(processed, WAVEFORM_BINS),
      levels: matchPreviewLevels(originalLevel, measureLoudness(processed, clip.sampleRate)),
    };
  }, [clip, originalLevel, v]);

  useEffect(() => {
    voiceRef.current = v;
    liveUpdateRef.current?.(v);
    try {
      localStorage.setItem(`gear.active.${storage}`, JSON.stringify(voiceKeys.map((k) => v[k])));
    } catch {
      notify("error", vl.saveFailed);
    }
  }, [v, storage, notify, vl.saveFailed]);

  useEffect(() => {
    previewEngineRef.current?.applyVoice(v, levels);
  }, [v, levels]);

  useEffect(() => {
    let active = true;
    void verifyVoiceGraph()
      .then(() => {
        if (active) setReady(true);
      })
      .catch((error: unknown) => {
        if (active) notify("error", errorMessage(error));
      });

    const refreshOutputs = (): void => {
      if (!navigator.mediaDevices) return;
      void navigator.mediaDevices
        .enumerateDevices()
        .then((devices) => {
          if (active) setSinks(virtualInputs(devices));
        })
        .catch(() => {
          if (active) setSinks([]);
        });
    };
    refreshOutputs();
    navigator.mediaDevices?.addEventListener("devicechange", refreshOutputs);
    return () => {
      active = false;
      navigator.mediaDevices?.removeEventListener("devicechange", refreshOutputs);
    };
  }, [notify]);

  useEffect(() => {
    const engine = new VoicePreviewEngine({
      onTelemetry: (next) => setTelemetry(next),
      onPosition: (pos) => setPlayheadSec(pos),
      onEnded: () => {
        setPlaying(false);
        setPlayheadSec(0);
        setTelemetry(EMPTY_TELEMETRY);
      },
      onError: (error) => {
        setPlaying(false);
        notify("error", errorMessage(error));
      },
    });
    previewEngineRef.current = engine;
    return () => {
      engine.dispose();
      previewEngineRef.current = null;
      recordAbortRef.current?.abort();
      liveAbortRef.current?.abort();
    };
  }, [notify]);

  const stopPlayback = useCallback((): void => {
    previewEngineRef.current?.stop();
    setPlaying(false);
    setPlayheadSec(0);
    setTelemetry(EMPTY_TELEMETRY);
  }, []);

  const stopLiveCable = useCallback((): void => {
    liveAbortRef.current?.abort();
    liveAbortRef.current = null;
    liveUpdateRef.current = null;
    setLiveSinkId(null);
  }, []);

  const stopRecording = useCallback((): void => {
    if (recordingHandleRef.current) {
      recordingHandleRef.current.stop();
    } else {
      recordAbortRef.current?.abort();
    }
  }, []);

  const handleToggleRecord = async (): Promise<void> => {
    if (recording) {
      stopRecording();
      return;
    }
    stopPlayback();
    stopLiveCable();

    const controller = new AbortController();
    recordAbortRef.current = controller;
    setRecording(true);
    setRecordSec(0);
    setRecordLevel(0);
    setLivePeaks([]);

    try {
      const handle = startMicRecording(
        mic,
        {
          onProgress: (elapsed, level, peaks) => {
            setRecordSec(elapsed);
            setRecordLevel(level);
            setLivePeaks(peaks);
          },
        },
        vl.micUnavailable,
        controller.signal,
      );
      recordingHandleRef.current = handle;
      const recorded = await handle.done;
      if (!recorded || controller.signal.aborted) return;

      if (recorded.durationSec < 0.5) {
        notify("info", vl.recordTooShort);
        return;
      }
      if (recorded.durationSec < MIN_RECORD_SEC) {
        notify("info", vl.recordAimHint);
      }

      setClip(recorded);
      setPlayheadSec(0);
      setAutoTuneBackup(null);
      setTunedSummaryVisible(false);
    } catch (error: unknown) {
      if (!controller.signal.aborted) {
        notify("error", `${vl.recordingFailed}: ${errorMessage(error)}`);
      }
    } finally {
      recordingHandleRef.current = null;
      if (recordAbortRef.current === controller) {
        recordAbortRef.current = null;
      }
      setRecording(false);
      setRecordLevel(0);
    }
  };

  const handleTogglePlay = async (seekSec?: number): Promise<void> => {
    if (!clip || recording) return;
    if (playing && seekSec === undefined) {
      stopPlayback();
      return;
    }
    stopLiveCable();
    const engine = previewEngineRef.current;
    if (!engine) return;
    try {
      setPlaying(true);
      await engine.start(clip, v, levels, abMode, loop, seekSec ?? playheadSec);
    } catch (error: unknown) {
      setPlaying(false);
      notify("error", errorMessage(error));
    }
  };

  const handleAbChange = (nextMode: AbMode): void => {
    setAbMode(nextMode);
    previewEngineRef.current?.setAbMode(nextMode);
  };

  const handleToggleLoop = (): void => {
    const next = !loop;
    setLoop(next);
    previewEngineRef.current?.setLoop(next);
  };

  const handleSeek = (ratio: number): void => {
    if (!clip) return;
    const targetSec = Math.max(0, Math.min(clip.durationSec, ratio * clip.durationSec));
    setPlayheadSec(targetSec);
    if (playing) {
      void handleTogglePlay(targetSec);
    }
  };

  const handleDeleteClip = (): void => {
    stopPlayback();
    setClip(null);
    setPlayheadSec(0);
    setLivePeaks([]);
    setAutoTuneBackup(null);
    setTunedSummaryVisible(false);
  };

  const handleSaveClip = async (): Promise<void> => {
    if (!clip) return;
    const exportSamples =
      abMode === "processed"
        ? processVoiceBuffer(clip.samples, clip.sampleRate, v)
        : clip.samples;
    const fileName = `gearpulse-voice-${abMode}.wav`;
    try {
      const saved = await saveWavClipLocally(exportSamples, clip.sampleRate, fileName);
      if (saved) notify("success", vl.clipSaved);
    } catch (error: unknown) {
      notify("error", errorMessage(error));
    }
  };

  const handleToggleLiveSink = async (sink: MediaDeviceInfo): Promise<void> => {
    if (liveSinkId === sink.deviceId) {
      stopLiveCable();
      return;
    }
    stopPlayback();
    stopLiveCable();
    if (recording) stopRecording();

    const controller = new AbortController();
    liveAbortRef.current = controller;
    const signal = controller.signal;
    setLiveSinkId(sink.deviceId);

    try {
      const context = new AudioContext();
      signal.addEventListener(
        "abort",
        () => {
          liveUpdateRef.current = null;
          setTelemetry(EMPTY_TELEMETRY);
          void context.close();
        },
        { once: true },
      );

      await context.resume();
      if (signal.aborted) return;

      const { stream, devices } = await openSelectedMicStream(mic, signal, vl.micUnavailable);
      const outputs = virtualInputs(devices);
      setSinks(outputs);
      if (!outputs.some((d) => d.deviceId === sink.deviceId) || !("setSinkId" in context)) {
        throw new Error(vl.virtualUnavailable);
      }

      await (context as AudioContext & { setSinkId(id: string): Promise<void> }).setSinkId(
        sink.deviceId,
      );
      if (signal.aborted) return;

      const source = context.createMediaStreamSource(stream);
      const apply = await connectVoice(context, source, voiceRef.current, (report) => {
        if (!signal.aborted) setTelemetry(report);
      });
      if (signal.aborted) return;
      liveUpdateRef.current = apply;
      apply(voiceRef.current);
    } catch (error: unknown) {
      if (!signal.aborted) {
        stopLiveCable();
        notify("error", errorMessage(error));
      }
    }
  };

  const originalPeaks = useMemo(
    () => (clip ? computeWaveformPeaks(clip.samples, WAVEFORM_BINS) : []),
    [clip],
  );

  const analysis = useMemo(
    () => (clip ? analyzeVoice(clip.samples, clip.sampleRate) : null),
    [clip],
  );

  const presetPreviews = useMemo<ReadonlyArray<PresetPreview | null>>(() => {
    if (!clip) return profiles.map(() => null);
    return profiles.map(([, , preset]) =>
      renderPresetPreview(clip.samples, clip.sampleRate, preset, CHIP_PREVIEW_BINS),
    );
  }, [clip]);

  const handleAutoTune = (): void => {
    if (!analysis) return;
    if (!analysis.metrics.hasSpeech) {
      notify("info", formatAutoTuneSummary(analysis, locale));
      return;
    }
    setAutoTuneBackup((prev) => prev ?? v);
    setV(analysis.recommended);
    setTunedSummaryVisible(true);
    if (abMode !== "processed") {
      handleAbChange("processed");
    }
    notify("success", vl.tunedToast);
  };

  const handleUndoAutoTune = (): void => {
    if (!autoTuneBackup) return;
    setV(autoTuneBackup);
    handleAbChange("processed");
    setAutoTuneBackup(null);
    setTunedSummaryVisible(false);
    notify("info", vl.undoneToast);
  };

  const values = voiceKeys.map((k) => v[k]);
  const playheadRatio =
    clip && clip.durationSec > 0 ? Math.min(1, Math.max(0, playheadSec / clip.durationSec)) : 0;

  const processing = liveSinkId !== null || (playing && abMode === "processed");
  const activeLevelDb = recording ? linearToDb(recordLevel)
    : processing ? telemetry.outputDb : playing ? telemetry.inputDb : -96;
  const activeLevelPct = dbToBarPercent(activeLevelDb);
  const reduction = processing ? telemetry.gainReductionDb : 0;
  const grPct = Math.min(100, Math.max(0, (-reduction / 24) * 100));
  const showGate = processing && v.gate !== -80;
  const summaryText =
    analysis && tunedSummaryVisible ? formatAutoTuneSummary(analysis, locale) : null;

  const renderSlider = (
    key: keyof Voice,
    options?: { label?: string; hint?: string; className?: string },
  ): ReactNode => {
    const spec = params[key];
    const isNasalCut = key === "nasalGain";
    const min = isNasalCut ? 0 : spec[2];
    const max = isNasalCut ? -spec[2] : spec[3];
    const uiVal = isNasalCut ? -v.nasalGain : v[key];
    const isOff = uiVal === neutral[key] && OFF_WHEN_NEUTRAL.has(key);
    const signedPrefix = !isNasalCut && SIGNED_DB_KEYS.has(key) && uiVal > 0 ? "+" : "";
    const display = isOff ? vl.off : key === "ratio" ? `${uiVal}:1` : `${signedPrefix}${uiVal} ${spec[4]}`;
    const fill = `${((uiVal - min) / (max - min)) * 100}%`;
    const label = options?.label ?? spec[lang];
    return (
      <label key={key} className={options?.className ?? "vl-slider"} title={`${label}: ${display}`}>
        <span className="vl-slider-head">
          <span className="vl-slider-name">{label}</span>
          <strong className="vl-slider-val">{display}</strong>
        </span>
        <input
          type="range"
          min={min}
          max={max}
          value={uiVal}
          aria-label={label}
          style={{ "--fill": fill } as CSSProperties}
          onChange={(e) => {
            const raw = Number(e.currentTarget.value);
            setV((previous) => ({ ...previous, [key]: isNasalCut ? -raw : raw }));
            setTunedSummaryVisible(false);
          }}
        />
        {options?.hint && <span className="vl-slider-hint">{options.hint}</span>}
      </label>
    );
  };

  return (
    <section className="om-panel voice-studio voice-lab" aria-label={vl.title}>
      <div className="vl-topbar">
        <div className="vl-title-group">
          <strong>{vl.title}</strong>
          {ready && (
            <span className="vl-dsp-pill">
              <span className="vl-dsp-dot" aria-hidden="true" />
              {vl.dspReady}
            </span>
          )}
          {microphones.length > 1 && (
            <select
              className="source-picker"
              value={mic.id}
              aria-label="WASAPI"
              disabled={recording}
              onChange={(e) => onSelectMic(e.currentTarget.value)}
            >
              {microphones.map((m) => (
                <option key={m.id} value={m.id}>
                  {m.name}
                </option>
              ))}
            </select>
          )}
        </div>

        <div className="vl-transport">
          <button
            type="button"
            className={`vl-record-btn${recording ? " is-recording" : ""}`}
            disabled={!recording && mic.muted}
            onClick={() => void handleToggleRecord()}
          >
            {recording ? <Square size={12} fill="currentColor" /> : <Mic size={13} />}
            {recording ? vl.stopRecord(recordSec.toFixed(1)) : vl.record}
          </button>

          <button
            type="button"
            className={`vl-icon-btn${playing ? " is-active" : ""}`}
            disabled={!clip || recording}
            aria-label={playing ? vl.pause : vl.play}
            title={playing ? vl.pause : vl.play}
            onClick={() => void handleTogglePlay()}
          >
            {playing ? <Square size={13} /> : <Play size={13} />}
          </button>

          <button
            type="button"
            className={`vl-icon-btn${loop ? " is-active" : ""}`}
            disabled={!clip || recording}
            aria-pressed={loop}
            aria-label={vl.loop}
            title={vl.loop}
            onClick={handleToggleLoop}
          >
            <Repeat size={13} />
          </button>

          <div className="vl-ab-group" role="group" aria-label="A/B"
            title={locale === "ru" ? "Громкость выровнена только при прослушивании" : "Loudness matched during preview only"}>
            <button
              type="button"
              className={`vl-ab-btn${abMode === "original" ? " is-active" : ""}`}
              aria-pressed={abMode === "original"}
              disabled={!clip || recording}
              onClick={() => handleAbChange("original")}
            >
              {vl.original}
            </button>
            <button
              type="button"
              className={`vl-ab-btn${abMode === "processed" ? " is-active" : ""}`}
              aria-pressed={abMode === "processed"}
              disabled={!clip || recording}
              onClick={() => handleAbChange("processed")}
            >
              {vl.processed}
            </button>
          </div>

          <button
            type="button"
            className="vl-icon-btn"
            disabled={!clip || recording}
            aria-label={vl.saveClip}
            title={vl.saveClip}
            onClick={() => void handleSaveClip()}
          >
            <Download size={13} />
          </button>

          <button
            type="button"
            className="vl-icon-btn is-danger"
            disabled={!clip || recording}
            aria-label={vl.deleteClip}
            title={vl.deleteClip}
            onClick={handleDeleteClip}
          >
            <Trash2 size={13} />
          </button>
        </div>
      </div>

      {mic.muted && (
        <div className="vl-muted-banner" role="status">
          <MicOff size={13} aria-hidden="true" />
          <span>{vl.micMutedHint}</span>
        </div>
      )}

      {recording && (
        <div className="vl-rec-bar" role="status">
          <span>
            {recordSec.toFixed(1)} / {MAX_RECORD_SEC} s
          </span>
          <div className="vl-rec-track">
            <div
              className="vl-rec-fill"
              style={{ width: `${Math.min(100, (recordSec / MAX_RECORD_SEC) * 100)}%` }}
            />
            <span className="vl-rec-target" title="3 s" />
          </div>
          <span>{activeLevelDb > -90 ? `${Math.round(activeLevelDb)} dB` : "--"}</span>
        </div>
      )}

      <div className="vl-stage">
        <VoiceWaveform
          originalPeaks={originalPeaks}
          processedPeaks={processedPeaks}
          livePeaks={livePeaks}
          recording={recording}
          playing={playing}
          playheadRatio={playheadRatio}
          abMode={abMode}
          gateDb={v.gate}
          isClipping={analysis?.metrics.isClipping ?? false}
          emptyText={vl.emptyWave}
          ariaLabel={vl.waveformAria}
          originalLabel={vl.originalLegend}
          processedLabel={vl.processedLegend}
          durationSec={clip ? clip.durationSec : null}
          onSeek={handleSeek}
        />

        <div className="vl-meters" aria-live="off">
          <div className="vl-meter-row">
            <span className="vl-meter-label">{vl.meterOut}</span>
            <div className="vl-meter-bar">
              <div
                className={`vl-meter-fill${activeLevelDb >= -1 ? " is-clip" : ""}`}
                style={{ width: `${activeLevelPct}%` }}
              />
            </div>
            <span className="vl-meter-val">
              {activeLevelDb > -90 ? `${Math.round(activeLevelDb)}` : "--"}
            </span>
          </div>

          <div className="vl-meter-row">
            <span className="vl-meter-label">{vl.meterGr}</span>
            <div className="vl-meter-bar">
              <div className="vl-meter-fill is-gr" style={{ width: `${grPct}%` }} />
            </div>
            <span className="vl-meter-val">
              {reduction < -0.05 ? reduction.toFixed(1) : "0.0"}
            </span>
          </div>

          <span className={`vl-gate-pill${showGate ? telemetry.gateClosed ? " is-closed" : " is-open" : ""}`}>
            {showGate
              ? telemetry.gateClosed ? vl.gateClosed : vl.gateOpen
              : v.gate === -80 || playing || recording ? `${params.gate[lang]}: ${vl.off}` : `${v.gate} dB`}
          </span>
        </div>
      </div>

      <div className="vl-presets-row">
        {profiles.map((profile, idx) => {
          const active = voiceKeys.every((k) => v[k] === profile[2][k]);
          const preview = presetPreviews[idx];
          return (
            <button
              key={profile[0]}
              type="button"
              className={`vl-preset-chip${active ? " is-active" : ""}`}
              aria-pressed={active}
              onClick={() => {
                setV(profile[2]);
                setTunedSummaryVisible(false);
                handleAbChange("processed");
              }}
            >
              <span>{profile[lang]}</span>
              {preview && (
                <>
                  <span className="vl-chip-spark" aria-hidden="true">
                    {preview.peaks.map((amp, barIdx) => (
                      <i
                        key={barIdx}
                        style={{ height: `${Math.max(2, Math.round(amp * 12))}px` }}
                      />
                    ))}
                  </span>
                  <span className="vl-chip-db">{preview.outputRmsDb}dB</span>
                </>
              )}
            </button>
          );
        })}

        <div className="vl-autotune-actions">
          <button
            type="button"
            className="vl-autotune-btn"
            disabled={!analysis || recording}
            onClick={handleAutoTune}
          >
            <Sparkles size={12} aria-hidden="true" />
            {vl.autoTune}
          </button>
          {autoTuneBackup && (
            <button
              type="button"
              className="vl-preset-chip"
              onClick={handleUndoAutoTune}
            >
              <RotateCcw size={11} aria-hidden="true" />
              {vl.undoTune}
            </button>
          )}
        </div>
      </div>

      {summaryText && (
        <div className="vl-summary" role="status" title={summaryText}>
          <Sparkles size={12} aria-hidden="true" />
          <span>{summaryText}</span>
        </div>
      )}

      <div className="vl-simple">
        <div className="vl-simple-head">
          <span className="vl-simple-title">{vl.simpleTitle}</span>
          <span className="vl-simple-hint">{vl.simpleHint}</span>
        </div>
        <div className="vl-simple-grid">
          {SIMPLE_KEYS.map((key) =>
            renderSlider(key, {
              label: vl.simpleControls[key].label,
              hint: vl.simpleControls[key].hint,
              className: "vl-slider is-simple",
            }),
          )}
        </div>
      </div>

      <div className="vl-sections">
        <VoiceSection
          id="tone"
          title={vl.sections.tone}
          summary={vl.summary.tone(v)}
          open={openSections.tone}
          onToggle={handleSectionToggle}
        >
          <div className="vl-section-grid">{TONE_KEYS.map((key) => renderSlider(key))}</div>
        </VoiceSection>

        <VoiceSection
          id="cleanup"
          title={vl.sections.cleanup}
          summary={vl.summary.cleanup(v)}
          open={openSections.cleanup}
          onToggle={handleSectionToggle}
        >
          <div className="vl-section-grid">{CLEANUP_KEYS.map((key) => renderSlider(key))}</div>
        </VoiceSection>

        <VoiceSection
          id="dynamics"
          title={vl.sections.dynamics}
          summary={vl.summary.dynamics(v)}
          open={openSections.dynamics}
          onToggle={handleSectionToggle}
        >
          <div className="vl-section-grid">{DYNAMICS_KEYS.map((key) => renderSlider(key))}</div>
        </VoiceSection>

        <VoiceSection
          id="effect"
          title={vl.sections.effect}
          summary={vl.fxLabels[v.fx] ?? vl.off}
          open={openSections.effect}
          onToggle={handleSectionToggle}
        >
          <div className="vl-fx-cell">
            <div className="vl-fx-pills" role="group" aria-label={vl.sections.effect}>
              {vl.fxLabels.map((label, fxIdx) => (
                <button
                  key={fxIdx}
                  type="button"
                  aria-pressed={v.fx === fxIdx}
                  className={`vl-fx-pill${v.fx === fxIdx ? " is-active" : ""}`}
                  onClick={() => {
                    setV((previous) => ({ ...previous, fx: fxIdx }));
                    setTunedSummaryVisible(false);
                  }}
                >
                  {label}
                </button>
              ))}
            </div>
          </div>
        </VoiceSection>
      </div>

      <div className="vl-footer">
        <PresetBar
          storage={storage}
          values={values}
          change={(vals) => {
            const next = parseVoice(vals);
            if (next) {
              setV(next);
              setTunedSummaryVisible(false);
              handleAbChange("processed");
            }
          }}
          valid={(vals) => parseVoice(vals) !== null}
          notify={notify}
        />
        {sinks.map((sink) => {
          const active = liveSinkId === sink.deviceId;
          return (
            <button
              key={sink.deviceId}
              type="button"
              className={`vl-preset-chip${active ? " is-active" : ""}`}
              disabled={!ready || mic.muted || recording}
              onClick={() => void handleToggleLiveSink(sink)}
            >
              <Radio size={11} aria-hidden="true" />
              {sink.label}
            </button>
          );
        })}
        <span className="vl-footer-hint">
          {liveSinkId !== null ? vl.liveSending : vl.memoryHint}
        </span>
      </div>

      <p className="vl-help-note">
        {liveSinkId !== null
          ? locale === "ru"
            ? "Живой поток отправляется в виртуальный микрофон — выберите его входом в Telegram или Discord. Подавление эха платформы включено; эхо возникает в основном от колонок — с гарнитурой оно минимально."
            : "Live audio is routed to the virtual microphone — select it as your input in Telegram or Discord. Platform echo cancellation is enabled; echo comes mainly from speakers and is minimal with a headset."
          : sinks.length > 0
            ? locale === "ru"
              ? "Обработка работает внутри GearPulse; нажмите на виртуальный вход выше, чтобы передавать звук в Telegram или Discord. Подавление эха платформы включено; эхо возникает в основном от колонок — с гарнитурой оно минимально."
              : "Applies inside GearPulse; click a virtual input above to route processed audio to Telegram or Discord. Platform echo cancellation is enabled; echo comes mainly from speakers and is minimal with a headset."
            : locale === "ru"
              ? "Обработка работает внутри GearPulse; чтобы передавать голос в Telegram или Discord, нужен опциональный виртуальный микрофон (аудиокабель). Подавление эха платформы включено; эхо возникает в основном от колонок — с гарнитурой оно минимально."
              : "Applies inside GearPulse; to send processed audio to Telegram or Discord you need an optional virtual microphone driver. Platform echo cancellation is enabled; echo comes mainly from speakers and is minimal with a headset."}
      </p>
    </section>
  );
}

function VoiceSection({ id, title, summary, open, onToggle, children }: {
  id: SectionId;
  title: string;
  summary: string;
  open: boolean;
  onToggle: (id: SectionId, isOpen: boolean) => void;
  children: ReactNode;
}): ReactNode {
  return (
    <details
      className="vl-section"
      data-section={id}
      open={open}
      onToggle={(e) => onToggle(id, e.currentTarget.open)}
    >
      <summary className="vl-section-head">
        <span className="vl-section-title">{title}</span>
        <span className="vl-section-summary" title={summary}>
          {summary}
        </span>
        <ChevronDown size={14} className="vl-section-chevron" aria-hidden="true" />
      </summary>
      <div className="vl-section-body">{children}</div>
    </details>
  );
}
