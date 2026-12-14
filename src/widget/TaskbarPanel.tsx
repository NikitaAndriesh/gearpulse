import {
  Activity,
  ExternalLink,
  EyeOff,
  Gamepad2,
  Headphones,
  Keyboard,
  Mic,
  MicOff,
  Mouse,
  Power,
  RefreshCw,
  Settings,
  Speaker,
  Volume2,
  VolumeX,
  Zap,
  MessageSquare,
} from "lucide-react";
import { useCallback, useEffect, useId, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { openFeedbackFromPanel } from "../feedback";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { SwitchButton } from "../shared/ui";
import {
  DEFAULT_HUB_SETTINGS,
  clampPercent,
  describeBatteryEstimate,
  emptySnapshot,
  formatTimeToEmpty,
  getAudioState,
  getAutostartEnabled,
  getBatteryEstimate,
  getBatteryHistory,
  getHubSettings,
  getHubSnapshot,
  mergeWirelessDevices,
  percentToVolume,
  refreshDevices,
  setAutostartEnabled,
  setMasterVolume,
  setMicVolume,
  subscribeHubSnapshot,
  subscribeWheelVolume,
  updateHubSettings,
  volumeToPercent,
} from "../hub/api";
import type {
  AudioSnapshot,
  BatteryEstimate,
  BatteryHistoryPoint,
  HubSettings,
  HubSnapshot,
  UnifiedWirelessDevice,
} from "../hub/types";
import {
  DEFAULT_TASKBAR_WIDGET_SETTINGS,
  PANEL_SHOWN_EVENT,
  getTaskbarWidgetSettings,
  hidePanel,
  openMainWindow,
  quitApp,
  subscribePopupShown,
  subscribeTaskbarWidgetSettings,
  updateTaskbarWidgetSettings,
  type TaskbarWidgetSettings,
  type TaskbarWidgetSettingsPatch,
} from "./widgetApi";
import { useWidgetPreferences } from "./widgetI18n";
import "./widget.css";

type PanelTab = "devices" | "audio" | "settings";

function DeviceKindGlyph({ kind }: { kind: string }): ReactNode {
  switch (kind.toLowerCase()) {
    case "headset":
      return <Headphones size={14} strokeWidth={1.9} aria-hidden="true" />;
    case "mouse":
      return <Mouse size={14} strokeWidth={1.9} aria-hidden="true" />;
    case "keyboard":
      return <Keyboard size={14} strokeWidth={1.9} aria-hidden="true" />;
    case "controller":
      return <Gamepad2 size={14} strokeWidth={1.9} aria-hidden="true" />;
    default:
      return <Activity size={14} strokeWidth={1.9} aria-hidden="true" />;
  }
}

function MiniSparkline({
  points,
  toneColor,
  rangeLabel,
}: {
  points: BatteryHistoryPoint[];
  toneColor: string;
  rangeLabel: (min: number, max: number) => string;
}): ReactNode {
  const gradId = `gp-spark-${useId().replace(/[^a-zA-Z0-9_-]/g, "")}`;
  if (points.length < 2) return null;

  const width = 300;
  const height = 40;
  const padX = 4;
  const padY = 5;
  const first = points[0];
  const last = points[points.length - 1];
  if (!first || !last) return null;

  const span = last.timestampMs - first.timestampMs;
  const coords = points.map((pt, idx) => {
    const ratio = span > 0 ? (pt.timestampMs - first.timestampMs) / span : idx / (points.length - 1);
    const x = padX + ratio * (width - 2 * padX);
    const y = height - padY - (clampPercent(pt.percent) / 100) * (height - 2 * padY);
    return { x, y };
  });

  const line = coords
    .map((c, idx) => `${idx === 0 ? "M" : "L"}${c.x.toFixed(1)} ${c.y.toFixed(1)}`)
    .join(" ");
  const start = coords[0];
  const end = coords[coords.length - 1];
  const area =
    start && end
      ? `${line} L${end.x.toFixed(1)} ${height - padY} L${start.x.toFixed(1)} ${height - padY} Z`
      : "";

  const percents = points.map((p) => clampPercent(p.percent));
  const minPct = Math.min(...percents);
  const maxPct = Math.max(...percents);

  return (
    <div className="gp-spark">
      <svg
        className="gp-spark-svg"
        viewBox={`0 0 ${width} ${height}`}
        preserveAspectRatio="none"
        aria-hidden="true"
      >
        <defs>
          <linearGradient id={gradId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0%" stopColor={toneColor} stopOpacity="0.28" />
            <stop offset="100%" stopColor={toneColor} stopOpacity="0" />
          </linearGradient>
        </defs>
        {area ? <path d={area} fill={`url(#${gradId})`} stroke="none" /> : null}
        <path d={line} fill="none" stroke={toneColor} strokeWidth="1.6" vectorEffect="non-scaling-stroke" />
        {end ? <circle cx={end.x} cy={end.y} r={2.5} fill={toneColor} /> : null}
      </svg>
      <div className="gp-spark-foot">
        <span>{rangeLabel(minPct, maxPct)}</span>
        <span>{points.length}</span>
      </div>
    </div>
  );
}

function deviceMetaText(
  device: UnifiedWirelessDevice,
  estimate: BatteryEstimate | undefined,
  copy: ReturnType<typeof useWidgetPreferences>["copy"],
): string {
  const parts: string[] = [];
  if (device.via) parts.push(device.via);
  if (!device.connected) parts.push(copy.panel.offline);
  else if (device.charging) parts.push(copy.flyout.charging);
  else if (device.asleep) parts.push(copy.flyout.asleep);
  else parts.push(copy.panel.connected);

  const direct = formatTimeToEmpty(device.timeToEmptyMin);
  if (direct !== null) parts.push(`~${direct}`);
  else {
    const projected = describeBatteryEstimate(estimate ?? null);
    if (projected !== null) parts.push(projected);
  }
  return parts.join(" · ");
}

export function TaskbarPanel(): ReactNode {
  const { copy, sync } = useWidgetPreferences();
  const [animKey, setAnimKey] = useState(0);
  const [tab, setTab] = useState<PanelTab>("devices");

  const [snapshot, setSnapshot] = useState<HubSnapshot>(() => emptySnapshot());
  const [refreshing, setRefreshing] = useState(false);
  const [histories, setHistories] = useState<Record<string, BatteryHistoryPoint[]>>({});
  const [estimates, setEstimates] = useState<Record<string, BatteryEstimate>>({});

  const [audio, setAudio] = useState<AudioSnapshot | null>(null);
  const [masterDraft, setMasterDraft] = useState(0);
  const [micDrafts, setMicDrafts] = useState<Record<string, number>>({});
  const [audioBusy, setAudioBusy] = useState(false);

  const [widgetSettings, setWidgetSettings] = useState<TaskbarWidgetSettings>(
    DEFAULT_TASKBAR_WIDGET_SETTINGS,
  );
  const [autostart, setAutostart] = useState(false);
  const [hubSettings, setHubSettings] = useState<HubSettings>(DEFAULT_HUB_SETTINGS);
  const [settingsBusy, setSettingsBusy] = useState(false);

  const adoptAudio = useCallback((next: AudioSnapshot): void => {
    setAudio(next);
    setMasterDraft(volumeToPercent(next.masterVolume));
    setMicDrafts(
      Object.fromEntries(next.microphones.map((m) => [m.id, volumeToPercent(m.volume)])),
    );
  }, []);

  const loadAllAuxiliary = useCallback((): void => {
    void getAudioState()
      .then(adoptAudio)
      .catch(() => {});
    void getTaskbarWidgetSettings()
      .then((next) => setWidgetSettings(next))
      .catch(() => {});
    void getAutostartEnabled()
      .then((enabled) => setAutostart(enabled))
      .catch(() => {});
    void getHubSettings()
      .then((settings) => setHubSettings(settings))
      .catch(() => {});
  }, [adoptAudio]);

  useEffect(() => {
    let disposed = false;
    let unlistenSnapshot: UnlistenFn | null = null;
    let unlistenShown: UnlistenFn | null = null;
    let unlistenWheel: UnlistenFn | null = null;
    let unlistenWidget: UnlistenFn | null = null;

    void subscribeHubSnapshot((next) => {
      if (!disposed) setSnapshot(next);
    }).then((off) => {
      if (disposed) off();
      else unlistenSnapshot = off;
    });

    void subscribePopupShown(PANEL_SHOWN_EVENT, () => {
      if (disposed) return;
      sync();
      setAnimKey((n) => n + 1);
      loadAllAuxiliary();
    }).then((off) => {
      if (disposed) off();
      else unlistenShown = off;
    });

    void subscribeWheelVolume((level) => {
      if (disposed) return;
      setMasterDraft(volumeToPercent(level));
      setAudio((prev) => (prev ? { ...prev, masterVolume: level } : prev));
    }).then((off) => {
      if (disposed) off();
      else unlistenWheel = off;
    });

    void subscribeTaskbarWidgetSettings((next) => {
      if (!disposed) setWidgetSettings(next);
    }).then((off) => {
      if (disposed) off();
      else unlistenWidget = off;
    });

    void getHubSnapshot()
      .then((next) => {
        if (!disposed) setSnapshot(next);
      })
      .catch(() => {});

    loadAllAuxiliary();

    return () => {
      disposed = true;
      unlistenSnapshot?.();
      unlistenShown?.();
      unlistenWheel?.();
      unlistenWidget?.();
    };
  }, [loadAllAuxiliary, sync]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === "Escape") {
        event.preventDefault();
        void hidePanel();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, []);

  const devices = useMemo(() => mergeWirelessDevices(snapshot), [snapshot]);

  useEffect(() => {
    let alive = true;
    const keys = devices.map((d) => d.key);
    if (keys.length === 0) {
      setHistories({});
      setEstimates({});
      return;
    }
    void Promise.all(
      keys.map(async (key) => {
        const [history, estimate] = await Promise.all([
          getBatteryHistory(key, 60).catch(() => [] as BatteryHistoryPoint[]),
          getBatteryEstimate(key).catch(() => null),
        ]);
        return { key, history, estimate };
      }),
    ).then((rows) => {
      if (!alive) return;
      const nextHistories: Record<string, BatteryHistoryPoint[]> = {};
      const nextEstimates: Record<string, BatteryEstimate> = {};
      for (const row of rows) {
        nextHistories[row.key] = row.history;
        if (row.estimate) nextEstimates[row.key] = row.estimate;
      }
      setHistories(nextHistories);
      setEstimates(nextEstimates);
    });
    return () => {
      alive = false;
    };
  }, [devices]);

  const handleRefresh = (): void => {
    if (refreshing) return;
    setRefreshing(true);
    void refreshDevices()
      .then((next) => setSnapshot(next))
      .catch(() => {})
      .finally(() => setRefreshing(false));
  };

  const commitMasterVolume = (): void => {
    if (!audio || audioBusy) return;
    setAudioBusy(true);
    void setMasterVolume(percentToVolume(masterDraft), audio.masterMuted)
      .then(adoptAudio)
      .catch(() => {})
      .finally(() => setAudioBusy(false));
  };

  const toggleMasterMute = (): void => {
    if (!audio || audioBusy) return;
    setAudioBusy(true);
    void setMasterVolume(audio.masterVolume, !audio.masterMuted)
      .then(adoptAudio)
      .catch(() => {})
      .finally(() => setAudioBusy(false));
  };

  const toggleMicMute = (deviceId: string, volume: number, muted: boolean): void => {
    if (audioBusy) return;
    setAudioBusy(true);
    void setMicVolume(deviceId, volume, !muted)
      .then(adoptAudio)
      .catch(() => {})
      .finally(() => setAudioBusy(false));
  };

  const commitMicVolume = (deviceId: string, muted: boolean): void => {
    if (audioBusy) return;
    const pct = micDrafts[deviceId];
    if (pct === undefined) return;
    setAudioBusy(true);
    void setMicVolume(deviceId, percentToVolume(pct), muted)
      .then(adoptAudio)
      .catch(() => {})
      .finally(() => setAudioBusy(false));
  };

  const handleUpdateWidgetSettings = (patch: TaskbarWidgetSettingsPatch): void => {
    if (settingsBusy) return;
    const prev = widgetSettings;
    setWidgetSettings({ ...prev, ...patch });
    setSettingsBusy(true);
    void updateTaskbarWidgetSettings(patch)
      .then((saved) => setWidgetSettings(saved))
      .catch(() => setWidgetSettings(prev))
      .finally(() => setSettingsBusy(false));
  };

  const handleToggleAutostart = (next: boolean): void => {
    if (settingsBusy) return;
    setAutostart(next);
    setSettingsBusy(true);
    void setAutostartEnabled(next)
      .then((result) => setAutostart(result))
      .catch(() => setAutostart(!next))
      .finally(() => setSettingsBusy(false));
  };

  const handleUpdateHubSetting = (patch: Partial<HubSettings>): void => {
    if (settingsBusy) return;
    const next: HubSettings = { ...hubSettings, ...patch };
    setHubSettings(next);
    setSettingsBusy(true);
    void updateHubSettings(next)
      .then((saved) => setHubSettings(saved))
      .catch(() => setHubSettings(hubSettings))
      .finally(() => setSettingsBusy(false));
  };

  const masterMuted = audio?.masterMuted ?? false;

  return (
    <div className="gp-panel-wrap">
      <div
        key={animKey}
        className="gp-popup-card gp-panel-card"
        role="dialog"
        aria-label={copy.panel.ariaLabel}
      >
        <header className="gp-head">
          <div className="gp-brand">
            <span className="gp-brand-mark" aria-hidden="true">
              <Zap size={12} strokeWidth={2.2} />
            </span>
            <span className="gp-brand-title">GearPulse</span>
          </div>
          <div className="gp-head-actions">
            <button
              type="button"
              className="gp-hide-btn"
              aria-label={copy.panel.hideWidget}
              title={copy.panel.hideWidget}
              disabled={settingsBusy}
              onClick={() => handleUpdateWidgetSettings({ taskbarWidgetEnabled: false })}
            >
              <EyeOff size={12} strokeWidth={2} aria-hidden="true" />
              <span>{copy.panel.hideWidget}</span>
            </button>
            <button
              type="button"
              className="gp-icon-btn"
              aria-label={copy.panel.refresh}
              title={copy.panel.refresh}
              disabled={refreshing}
              onClick={handleRefresh}
            >
              <RefreshCw size={13} strokeWidth={2} className={refreshing ? "hub-spin" : undefined} />
            </button>
          </div>
        </header>

        <nav className="gp-tabs" role="tablist" aria-label={copy.panel.ariaLabel}>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "devices"}
            className={`gp-tab${tab === "devices" ? " is-active" : ""}`}
            onClick={() => setTab("devices")}
          >
            <Activity size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.tabDevices}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "audio"}
            className={`gp-tab${tab === "audio" ? " is-active" : ""}`}
            onClick={() => setTab("audio")}
          >
            <Volume2 size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.tabAudio}
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={tab === "settings"}
            className={`gp-tab${tab === "settings" ? " is-active" : ""}`}
            onClick={() => setTab("settings")}
          >
            <Settings size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.tabSettings}
          </button>
        </nav>

        <div className="gp-panel-body">
          {tab === "devices" ? (
            devices.length === 0 ? (
              <div className="gp-empty">{copy.panel.noDevices}</div>
            ) : (
              devices.map((device) => {
                const pct = device.percent !== null ? clampPercent(device.percent) : null;
                const low = pct !== null && pct <= 20 && !device.charging;
                const toneClass = device.charging ? "is-charging" : low ? "is-low" : "";
                const toneColor = device.charging
                  ? "var(--ok)"
                  : low
                    ? "var(--warn)"
                    : "var(--accent)";
                const history = histories[device.key] ?? [];
                return (
                  <div key={device.key} className="gp-panel-device">
                    <div className="gp-panel-device-top">
                      <div className="gp-device-main">
                        <span className={`gp-device-icon ${toneClass}`}>
                          <DeviceKindGlyph kind={device.kind} />
                        </span>
                        <div className="gp-device-text">
                          <span className="gp-device-name">{device.name}</span>
                          <span className="gp-device-meta">
                            {deviceMetaText(device, estimates[device.key], copy)}
                          </span>
                        </div>
                      </div>
                      <span className={`gp-device-pct ${toneClass}`}>
                        {device.charging ? (
                          <Zap size={11} strokeWidth={2.2} aria-hidden="true" />
                        ) : null}
                        {pct !== null ? `${pct}%` : "—"}
                      </span>
                    </div>
                    <MiniSparkline
                      points={history}
                      toneColor={toneColor}
                      rangeLabel={copy.panel.historyRange}
                    />
                  </div>
                );
              })
            )
          ) : null}

          {tab === "audio" ? (
            audio === null ? (
              <div className="gp-empty">{copy.panel.audioUnavailable}</div>
            ) : (
              <>
                <div className="gp-audio-card">
                  <div className="gp-section-head">
                    <span className="gp-section-title">
                      <Speaker size={12} strokeWidth={2} aria-hidden="true" />
                      {copy.panel.outputDevice}
                    </span>
                    <span className="gp-section-value">{masterDraft}%</span>
                  </div>
                  <div className="gp-output-name">
                    {audio.outputName || copy.panel.outputUnavailable}
                  </div>
                  <div className="gp-slider-row">
                    <button
                      type="button"
                      className={`gp-icon-btn${masterMuted ? " is-muted" : ""}`}
                      aria-label={masterMuted ? copy.flyout.unmute : copy.flyout.mute}
                      disabled={audioBusy}
                      onClick={toggleMasterMute}
                    >
                      {masterMuted ? (
                        <VolumeX size={14} strokeWidth={2} aria-hidden="true" />
                      ) : (
                        <Volume2 size={14} strokeWidth={2} aria-hidden="true" />
                      )}
                    </button>
                    <input
                      className="gp-range"
                      type="range"
                      min={0}
                      max={100}
                      step={1}
                      value={masterDraft}
                      disabled={audioBusy}
                      aria-label={copy.panel.masterVolume}
                      style={{ "--fill": `${masterDraft}%` } as CSSProperties}
                      onChange={(e) => setMasterDraft(Number(e.currentTarget.value))}
                      onPointerUp={commitMasterVolume}
                      onKeyUp={commitMasterVolume}
                    />
                  </div>
                </div>

                <div className="gp-section">
                  <div className="gp-section-head">
                    <span className="gp-section-title">
                      <Mic size={12} strokeWidth={2} aria-hidden="true" />
                      {copy.panel.microphones}
                    </span>
                  </div>
                  {audio.microphones.length === 0 ? (
                    <div className="gp-empty">{copy.panel.noMicrophones}</div>
                  ) : (
                    audio.microphones.map((mic) => {
                      const draft = micDrafts[mic.id] ?? volumeToPercent(mic.volume);
                      return (
                        <div key={mic.id} className="gp-audio-card">
                          <div className="gp-section-head">
                            <span className="gp-device-name">
                              {mic.name}
                              {mic.isDefault ? ` · ${copy.panel.defaultMic}` : ""}
                            </span>
                            <span className="gp-section-value">{draft}%</span>
                          </div>
                          <div className="gp-slider-row">
                            <button
                              type="button"
                              className={`gp-icon-btn${mic.muted ? " is-muted" : ""}`}
                              aria-label={mic.name}
                              disabled={audioBusy}
                              onClick={() => toggleMicMute(mic.id, mic.volume, mic.muted)}
                            >
                              {mic.muted ? (
                                <MicOff size={14} strokeWidth={2} aria-hidden="true" />
                              ) : (
                                <Mic size={14} strokeWidth={2} aria-hidden="true" />
                              )}
                            </button>
                            <input
                              className="gp-range"
                              type="range"
                              min={0}
                              max={100}
                              step={1}
                              value={draft}
                              disabled={audioBusy}
                              aria-label={mic.name}
                              style={{ "--fill": `${draft}%` } as CSSProperties}
                              onChange={(e) => {
                                const val = Number(e.currentTarget.value);
                                setMicDrafts((prev) => ({ ...prev, [mic.id]: val }));
                              }}
                              onPointerUp={() => commitMicVolume(mic.id, mic.muted)}
                              onKeyUp={() => commitMicVolume(mic.id, mic.muted)}
                            />
                          </div>
                        </div>
                      );
                    })
                  )}
                </div>
              </>
            )
          ) : null}

          {tab === "settings" ? (
            <>
              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.widgetVisible}</span>
                  <span className="gp-setting-desc">{copy.panel.widgetVisibleDesc}</span>
                </div>
                <SwitchButton
                  value={widgetSettings.taskbarWidgetEnabled}
                  label={copy.panel.widgetVisible}
                  disabled={settingsBusy}
                  onChange={(next) =>
                    handleUpdateWidgetSettings({ taskbarWidgetEnabled: next })
                  }
                />
              </div>

              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.widgetBackground}</span>
                  <span className="gp-setting-desc">{copy.panel.widgetBackgroundDesc}</span>
                </div>
                <SwitchButton
                  value={widgetSettings.taskbarWidgetBackground}
                  label={copy.panel.widgetBackground}
                  disabled={settingsBusy}
                  onChange={(next) =>
                    handleUpdateWidgetSettings({ taskbarWidgetBackground: next })
                  }
                />
              </div>

              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.flyoutOnHover}</span>
                  <span className="gp-setting-desc">{copy.panel.flyoutOnHoverDesc}</span>
                </div>
                <SwitchButton
                  value={widgetSettings.taskbarWidgetFlyoutOnHover}
                  label={copy.panel.flyoutOnHover}
                  disabled={settingsBusy}
                  onChange={(next) =>
                    handleUpdateWidgetSettings({ taskbarWidgetFlyoutOnHover: next })
                  }
                />
              </div>

              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.compactMode}</span>
                  <span className="gp-setting-desc">{copy.panel.compactModeDesc}</span>
                </div>
                <SwitchButton
                  value={widgetSettings.taskbarWidgetCompact}
                  label={copy.panel.compactMode}
                  disabled={settingsBusy}
                  onChange={(next) =>
                    handleUpdateWidgetSettings({ taskbarWidgetCompact: next })
                  }
                />
              </div>

              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.autostart}</span>
                  <span className="gp-setting-desc">{copy.panel.autostartDesc}</span>
                </div>
                <SwitchButton
                  value={autostart}
                  label={copy.panel.autostart}
                  disabled={settingsBusy}
                  onChange={handleToggleAutostart}
                />
              </div>

              <div className="gp-setting-row">
                <div className="gp-setting-text">
                  <span className="gp-setting-title">{copy.panel.wheelVolume}</span>
                  <span className="gp-setting-desc">{copy.panel.wheelVolumeDesc}</span>
                </div>
                <SwitchButton
                  value={hubSettings.horizontalWheelVolume}
                  label={copy.panel.wheelVolume}
                  disabled={settingsBusy}
                  onChange={(next) => handleUpdateHubSetting({ horizontalWheelVolume: next })}
                />
              </div>

              {hubSettings.horizontalWheelVolume ? (
                <div className="gp-setting-row">
                  <div className="gp-setting-text">
                    <span className="gp-setting-title">{copy.panel.reverseWheel}</span>
                    <span className="gp-setting-desc">{copy.panel.reverseWheelDesc}</span>
                  </div>
                  <SwitchButton
                    value={hubSettings.reverseWheelVolume}
                    label={copy.panel.reverseWheel}
                    disabled={settingsBusy}
                    onChange={(next) => handleUpdateHubSetting({ reverseWheelVolume: next })}
                  />
                </div>
              ) : null}
            </>
          ) : null}
        </div>

        <footer className="gp-footer">
          <button
            type="button"
            className="gp-footer-btn is-primary"
            onClick={() => void openMainWindow()}
          >
            <ExternalLink size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.openApp}
          </button>
          <button
            type="button"
            className="gp-footer-btn"
            onClick={() => void openFeedbackFromPanel({ kind: "bug" })}
          >
            <MessageSquare size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.feedback}
          </button>
          <button
            type="button"
            className="gp-footer-btn is-danger"
            onClick={() => void quitApp()}
          >
            <Power size={13} strokeWidth={2} aria-hidden="true" />
            {copy.panel.quit}
          </button>
        </footer>
      </div>
    </div>
  );
}
