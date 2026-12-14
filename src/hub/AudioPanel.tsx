import { VoiceStudio } from "./VoiceStudio";
// Windows audio mixer: master playback volume, every recording endpoint
// (the default microphone plus USB mics such as a Blue Yeti), and one row per
// app currently playing audio. Volumes travel as 0.0..1.0 floats and are shown
// as 0..100%; a slider commits on release so dragging stays responsive.

import {
  AudioLines,
  Info,
  Mic,
  MicOff,
  Speaker,
  Volume1,
  VolumeX,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useState, type CSSProperties, type ReactNode } from "react";
import { SwitchButton } from "../shared/ui";
import {
  errorMessage,
  getAudioState,
  isTauriRuntime,
  percentToVolume,
  setAppVolume,
  setMasterVolume,
  setStereoLevel,
  setMicVolume,
  subscribeWheelVolume,
  volumeToPercent,
} from "./api";
import { useHubLocale, useHubT } from "./i18n";
import type { AudioSnapshot, Notify, UnifiedWirelessDevice } from "./types";

function clampPercent(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(100, Math.max(0, Math.round(value)));
}

function AudioRowHead({
  icon: Icon,
  title,
  detail,
  value,
}: {
  icon: LucideIcon;
  title: string;
  detail?: string;
  value: string;
}): ReactNode {
  return (
    <div className="hub-control-head">
      <span className="hub-control-title">
        <Icon size={14} strokeWidth={1.9} aria-hidden="true" />
        {title}
        {detail !== undefined ? <span className="hub-audio-badge">{detail}</span> : null}
      </span>
      <span className="hub-control-value">{value}</span>
    </div>
  );
}

export function AudioPanel({
  notify,
  refresh,
  voiceDevice,
}: {
  notify: Notify;
  refresh: number;
  voiceDevice?: UnifiedWirelessDevice | null;
}): ReactNode {
  const t = useHubT();
  const ru = useHubLocale() === "ru";
  const native = isTauriRuntime();

  const [audio, setAudio] = useState<AudioSnapshot | null>(null);
  const [loading, setLoading] = useState(native);
  const [busy, setBusy] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);
  const [channels, setChannels] = useState<number[]>([]);
  const [masterDraft, setMasterDraft] = useState(0);
  const [micDrafts, setMicDrafts] = useState<Record<string, number>>({});
  const [sessionDrafts, setSessionDrafts] = useState<Record<string, number>>({});

  const adopt = useCallback((next: AudioSnapshot): void => {
    setAudio(next);
    setMasterDraft(volumeToPercent(next.masterVolume));
    setChannels(next.stereoLevels?.map(volumeToPercent) ?? []);
    setMicDrafts(
      Object.fromEntries(next.microphones.map((mic) => [mic.id, volumeToPercent(mic.volume)])),
    );
    setSessionDrafts(
      Object.fromEntries(next.sessions.map((session) => [String(session.pid), volumeToPercent(session.volume)])),
    );
  }, []);

  const load = useCallback(
    (announce: boolean): void => {
      if (!native) {
        setLoading(false);
        setAudio(null);
        return;
      }
      setLoading(true);
      void getAudioState()
        .then((next) => {
          adopt(next);
          setLoadError(null);
          if (announce) notify("success", t.audio.refreshed);
        })
        .catch((error: unknown) => {
          setLoadError(t.audio.loadFailed(errorMessage(error)));
        })
        .finally(() => setLoading(false));
    },
    [adopt, native, notify, t],
  );

  useEffect(() => {
    load(false);
  }, [load, refresh]);

  useEffect(() => {
    let timer: number | undefined;
    const subscription = subscribeWheelVolume((level) => {
      setAudio((current) => current && { ...current, masterVolume: level });
      setMasterDraft(volumeToPercent(level));
      window.clearTimeout(timer);
      timer = window.setTimeout(() => load(false), 220);
    }).catch((error: unknown) => {
      notify("error", t.audio.loadFailed(errorMessage(error)));
    });
    return () => { window.clearTimeout(timer); void subscription.then((stop) => stop?.()); };
  }, [notify, t, load]);

  const run = useCallback(
    (change: () => Promise<AudioSnapshot>): void => {
      if (!native) {
        notify("info", t.audio.previewOnly);
        return;
      }
      setBusy(true);
      void change()
        .then((next) => {
          adopt(next);
          setLoadError(null);
        })
        .catch((error: unknown) => notify("error", t.audio.changeFailed(errorMessage(error))))
        .finally(() => setBusy(false));
    },
    [adopt, native, notify, t],
  );

  const commitMaster = useCallback((): void => {
    if (!audio || !native || busy) return;
    if (masterDraft === volumeToPercent(audio.masterVolume)) return;
    run(() => setMasterVolume(percentToVolume(masterDraft), audio.masterMuted));
  }, [audio, busy, masterDraft, native, run]);

  const toggleMasterMute = useCallback(
    (muted: boolean): void => {
      if (!audio) return;
      const volume = volumeToPercent(audio.masterVolume);
      run(() => setMasterVolume(percentToVolume(volume), muted));
    },
    [audio, run],
  );

  const microphones = audio?.microphones ?? [];
  const sessions = audio?.sessions ?? [];
  const muted = audio?.masterMuted ?? false;

  return (
    <section className="hub-page is-detail" aria-label={t.audio.title}>
      {!native ? (
        <div className="hub-error-strip" role="alert">
          <Info size={15} strokeWidth={2} aria-hidden="true" />
          <ul>
            <li>{t.audio.previewOnly}</li>
          </ul>
        </div>
      ) : null}

      {loadError !== null ? (
        <div className="hub-error-strip" role="alert">
          <Info size={15} strokeWidth={2} aria-hidden="true" />
          <ul>
            <li>{loadError}</li>
          </ul>
        </div>
      ) : null}

      {native && audio === null ? (
        <div className="hub-empty">
          <AudioLines size={26} strokeWidth={1.6} aria-hidden="true" />
          <strong>{loading ? t.audio.loading : t.audio.noSessions}</strong>
        </div>
      ) : null}

      {audio !== null ? (
        <div className="hub-audio-stack">
          {voiceDevice === undefined && <section className="om-panel hub-audio-master" aria-labelledby="hub-audio-master">
            <header className="om-panel-head hub-panel-head-icon">
              <span className={`hub-panel-badge${muted ? " is-muted" : ""}`} aria-hidden="true">
                {muted ? (
                  <VolumeX size={16} strokeWidth={2} />
                ) : (
                  <Speaker size={16} strokeWidth={2} />
                )}
              </span>
              <div className="hub-panel-head-text">
                <h2 id="hub-audio-master">{muted ? t.audio.masterMuted : t.audio.master}</h2>
                <span className="om-meta">{audio.outputName || t.audio.masterHint}</span>
              </div>
              <span className={`hub-audio-master-fig${muted ? " is-muted" : ""}`}>
                {clampPercent(masterDraft)}
                <small>%</small>
              </span>
            </header>
            <div className="hub-controls">
              <div className="hub-control-row">
                <input
                  type="range"
                  min={0}
                  max={100}
                  step={1}
                  value={masterDraft}
                  disabled={busy}
                  aria-label={t.audio.masterAria}
                  style={{ "--fill": `${clampPercent(masterDraft)}%` } as CSSProperties}
                  onChange={(event) => setMasterDraft(clampPercent(Number(event.currentTarget.value)))}
                  onPointerUp={commitMaster}
                  onKeyUp={commitMaster}
                />
                <div className="hub-control-foot">
                  <span className="hub-control-hint">
                    {muted ? t.audio.masterMuted : t.audio.mute}
                  </span>
                  <SwitchButton
                    value={muted}
                    label={t.audio.mute}
                    disabled={busy}
                    onChange={toggleMasterMute}
                  />
                </div>
              </div>
            </div>
            {channels.length === 2 && <div className="channel-editor">
              {channels.map((value,index) => {
                const commit = (): void => {
                  const actual = audio.stereoLevels?.[index];
                  if (!busy && actual !== undefined && volumeToPercent(actual) !== value)
                    run(() => setStereoLevel(index, percentToVolume(value)));
                };
                const channel = (ru ? ["Левый","Правый"] : ["Left","Right"])[index];
                return <label key={index}><span>{channel} · {value}%</span>
                  <input type="range" min={0} max={100} step={1} disabled={busy} aria-label={channel}
                    value={value} style={{"--fill": value+"%"} as CSSProperties}
                    onChange={e => {const n = Number(e.currentTarget.value); setChannels(v => v.map((x,i) => i === index ? n : x));}}
                    onPointerUp={commit} onKeyUp={commit} />
                </label>;
              })}
            </div>}
          </section>}

          {voiceDevice !== undefined && <section className="om-panel" aria-labelledby="hub-audio-mics">
            <header className="om-panel-head hub-panel-head-icon">
              <span className="hub-panel-badge" aria-hidden="true">
                <Mic size={16} strokeWidth={2} />
              </span>
              <div className="hub-panel-head-text">
                <h2 id="hub-audio-mics">{t.audio.microphones}</h2>
                <span className="om-meta">{t.audio.microphonesMeta}</span>
              </div>
            </header>
            {microphones.length === 0 ? (
              <div className="hub-audio-empty">
                <MicOff size={20} strokeWidth={1.7} aria-hidden="true" />
                <strong>{t.audio.noMicrophones}</strong>
                <p>{t.audio.noMicrophonesBody}</p>
              </div>
            ) : (
              <div className="hub-controls">
                {microphones.map((mic) => {
                  const draft = micDrafts[mic.id] ?? volumeToPercent(mic.volume);
                  return (
                    <div key={mic.id} className="hub-control-row">
                      <AudioRowHead
                        icon={mic.muted ? MicOff : Mic}
                        title={mic.name}
                        detail={mic.isDefault ? t.audio.defaultMic : undefined}
                        value={`${draft}%`}
                      />
                      <div className="hub-audio-row-actions">
                        <input
                          type="range"
                          min={0}
                          max={100}
                          step={1}
                          value={draft}
                          disabled={busy}
                          aria-label={t.audio.microphoneVolume(mic.name)}
                          style={{ "--fill": `${draft}%` } as CSSProperties}
                          onChange={(event) =>
                            setMicDrafts((current) => ({
                              ...current,
                              [mic.id]: clampPercent(Number(event.currentTarget.value)),
                            }))
                          }
                          onPointerUp={() => {
                            if (busy || draft === volumeToPercent(mic.volume)) return;
                            run(() => setMicVolume(mic.id, percentToVolume(draft), mic.muted));
                          }}
                          onKeyUp={() => {
                            if (busy || draft === volumeToPercent(mic.volume)) return;
                            run(() => setMicVolume(mic.id, percentToVolume(draft), mic.muted));
                          }}
                        />
                        <button
                          type="button"
                          className={`om-btn is-icon is-sm hub-audio-mute${mic.muted ? " is-active" : ""}`}
                          aria-pressed={mic.muted}
                          disabled={busy}
                          aria-label={mic.muted ? t.audio.unmute : t.audio.mute}
                          title={mic.muted ? t.audio.unmute : t.audio.mute}
                          onClick={() =>
                            run(() => setMicVolume(mic.id, percentToVolume(draft), !mic.muted))
                          }
                        >
                          {mic.muted ? (
                            <MicOff size={14} strokeWidth={2} aria-hidden="true" />
                          ) : (
                            <Mic size={14} strokeWidth={2} aria-hidden="true" />
                          )}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>}

          {voiceDevice !== undefined ? <VoiceStudio device={voiceDevice} microphones={microphones} notify={notify} />
            : <section className="om-panel" aria-labelledby="hub-audio-sessions">
            <header className="om-panel-head hub-panel-head-icon">
              <span className="hub-panel-badge" aria-hidden="true">
                <AudioLines size={16} strokeWidth={2} />
              </span>
              <div className="hub-panel-head-text">
                <h2 id="hub-audio-sessions">{t.audio.sessions}</h2>
                <span className="om-meta">{t.audio.sessionsMeta}</span>
              </div>
            </header>
            {sessions.length === 0 ? (
              <div className="hub-audio-empty">
                <Volume1 size={20} strokeWidth={1.7} aria-hidden="true" />
                <strong>{t.audio.noSessions}</strong>
              </div>
            ) : (
              <div className="hub-controls">
                {sessions.map((session) => {
                  const key = String(session.pid);
                  const draft = sessionDrafts[key] ?? volumeToPercent(session.volume);
                  const commit = (): void => {
                    if (busy || draft === volumeToPercent(session.volume)) return;
                    run(() => setAppVolume(session.pid, percentToVolume(draft), session.muted));
                  };
                  return (
                    <div key={key} className="hub-control-row">
                      <AudioRowHead
                        icon={session.muted ? VolumeX : Volume1}
                        title={session.name}
                        value={`${draft}%`}
                      />
                      <div className="hub-audio-row-actions">
                        <input
                          type="range"
                          min={0}
                          max={100}
                          step={1}
                          value={draft}
                          disabled={busy}
                          aria-label={session.name}
                          style={{ "--fill": `${draft}%` } as CSSProperties}
                          onChange={(event) =>
                            setSessionDrafts((current) => ({
                              ...current,
                              [key]: clampPercent(Number(event.currentTarget.value)),
                            }))
                          }
                          onPointerUp={commit}
                          onKeyUp={commit}
                        />
                        <button
                          type="button"
                          className={`om-btn is-icon is-sm hub-audio-mute${session.muted ? " is-active" : ""}`}
                          aria-pressed={session.muted}
                          disabled={busy}
                          aria-label={session.muted ? t.audio.unmute : t.audio.mute}
                          title={session.muted ? t.audio.unmute : t.audio.mute}
                          onClick={() =>
                            run(() => setAppVolume(session.pid, percentToVolume(draft), !session.muted))
                          }
                        >
                          {session.muted ? (
                            <VolumeX size={14} strokeWidth={2} aria-hidden="true" />
                          ) : (
                            <Volume1 size={14} strokeWidth={2} aria-hidden="true" />
                          )}
                        </button>
                      </div>
                    </div>
                  );
                })}
              </div>
            )}
          </section>}
        </div>
      ) : null}
    </section>
  );
}
