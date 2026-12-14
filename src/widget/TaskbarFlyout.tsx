import {
  Activity,
  AudioLines,
  ExternalLink,
  Gamepad2,
  Headphones,
  Keyboard,
  Mic,
  Mouse,
  Volume2,
  VolumeX,
  Zap,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  applyHeadsetSetting,
  applyHidppMousePatch,
  clampPercent,
  describeBatteryEstimate,
  emptySnapshot,
  formatTimeToEmpty,
  getAudioState,
  getBatteryEstimate,
  getHeadsetStates,
  getHubSnapshot,
  mergeWirelessDevices,
  percentToVolume,
  scanHidppMice,
  setMasterVolume,
  subscribeHubSnapshot,
  subscribeWheelVolume,
  volumeToPercent,
} from "../hub/api";
import { fitCurve, headsetProfile, stockEqualizer } from "../hub/headsetProfiles";
import type {
  AudioSnapshot,
  BatteryEstimate,
  HeadsetDevice,
  HidppMouseInfo,
  HubSnapshot,
  SavedHeadsetState,
  UnifiedWirelessDevice,
} from "../hub/types";
import {
  FLYOUT_SHOWN_EVENT,
  mouseDpiPresets,
  openMainWindow,
  resizeFlyout,
  setFlyoutInteracting,
  subscribePopupShown,
} from "./widgetApi";
import { useWidgetPreferences } from "./widgetI18n";
import "./widget.css";

const FLYOUT_WINDOW_WIDTH = 336;
const FLYOUT_OUTER_PADDING = 16;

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

function formatDeviceEstimate(
  device: UnifiedWirelessDevice,
  estimate: BatteryEstimate | undefined,
  chargingLabel: string,
  asleepLabel: string,
): string | null {
  const parts: string[] = [];
  if (device.charging) parts.push(chargingLabel);
  else if (device.asleep) parts.push(asleepLabel);

  const direct = formatTimeToEmpty(device.timeToEmptyMin);
  if (direct !== null) {
    parts.push(`~${direct}`);
  } else {
    const projected = describeBatteryEstimate(estimate ?? null);
    if (projected !== null) parts.push(projected);
  }
  return parts.length > 0 ? parts.join(" · ") : null;
}

export function TaskbarFlyout(): ReactNode {
  const { locale, copy, sync } = useWidgetPreferences();
  const ru = locale === "ru";
  const [animKey, setAnimKey] = useState(0);
  const [snapshot, setSnapshot] = useState<HubSnapshot>(() => emptySnapshot());
  const [estimates, setEstimates] = useState<Record<string, BatteryEstimate>>({});
  const [headsetStates, setHeadsetStates] = useState<Record<string, SavedHeadsetState>>({});
  const [audio, setAudio] = useState<AudioSnapshot | null>(null);
  const [masterDraft, setMasterDraft] = useState(0);
  const [mice, setMice] = useState<HidppMouseInfo[]>([]);
  const [sidetoneDraft, setSidetoneDraft] = useState<number | null>(null);
  const [busy, setBusy] = useState(false);

  const cardRef = useRef<HTMLDivElement | null>(null);

  const refreshAuxiliary = useCallback((): void => {
    void getAudioState()
      .then((next) => {
        setAudio(next);
        setMasterDraft(volumeToPercent(next.masterVolume));
      })
      .catch(() => {});
    void getHeadsetStates()
      .then((states) => setHeadsetStates(states))
      .catch(() => {});
    void scanHidppMice()
      .then((found) => setMice(found))
      .catch(() => {});
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlistenSnapshot: UnlistenFn | null = null;
    let unlistenShown: UnlistenFn | null = null;
    let unlistenWheel: UnlistenFn | null = null;

    void subscribeHubSnapshot((next) => {
      if (!disposed) setSnapshot(next);
    }).then((off) => {
      if (disposed) off();
      else unlistenSnapshot = off;
    });

    void subscribePopupShown(FLYOUT_SHOWN_EVENT, () => {
      if (disposed) return;
      sync();
      setAnimKey((n) => n + 1);
      refreshAuxiliary();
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

    void getHubSnapshot()
      .then((next) => {
        if (!disposed) setSnapshot(next);
      })
      .catch(() => {});

    refreshAuxiliary();

    return () => {
      disposed = true;
      unlistenSnapshot?.();
      unlistenShown?.();
      unlistenWheel?.();
    };
  }, [refreshAuxiliary, sync]);

  useEffect(() => {
    const endDrag = (): void => {
      void setFlyoutInteracting(false);
    };
    window.addEventListener("pointerup", endDrag);
    window.addEventListener("pointercancel", endDrag);
    return () => {
      window.removeEventListener("pointerup", endDrag);
      window.removeEventListener("pointercancel", endDrag);
    };
  }, []);

  const connectedDevices = useMemo(
    () => mergeWirelessDevices(snapshot).filter((d) => d.connected),
    [snapshot],
  );

  useEffect(() => {
    let alive = true;
    const keys = connectedDevices.map((d) => d.key);
    if (keys.length === 0) {
      setEstimates({});
      return;
    }
    void Promise.all(
      keys.map(async (key) => {
        try {
          const est = await getBatteryEstimate(key);
          return [key, est] as const;
        } catch {
          return null;
        }
      }),
    ).then((entries) => {
      if (!alive) return;
      const map: Record<string, BatteryEstimate> = {};
      for (const entry of entries) {
        if (entry) map[entry[0]] = entry[1];
      }
      setEstimates(map);
    });
    return () => {
      alive = false;
    };
  }, [connectedDevices]);

  const headset: HeadsetDevice | undefined = useMemo(
    () => snapshot.headsets.find((h) => h.status === "success"),
    [snapshot.headsets],
  );
  const headsetControls = headset ? snapshot.headsetControls?.[headset.id] : undefined;
  const savedHeadset = headset ? headsetStates[headset.id] : undefined;
  const headsetCaps = useMemo(
    () => (headset && Array.isArray(headset.capabilities) ? headset.capabilities : []),
    [headset],
  );
  const supportsSidetone = headset !== undefined && headsetCaps.includes("CAP_SIDETONE");
  const supportsEqPreset =
    headset !== undefined &&
    (headsetCaps.includes("CAP_EQUALIZER_PRESET") || headsetCaps.includes("CAP_EQUALIZER"));

  const headsetPresetData = useMemo(() => {
    if (!headset || !supportsEqPreset) return null;
    const presets = headset.equalizerPresets ?? {};
    const profile = headsetProfile(
      headset.id,
      headsetControls?.frequencies,
      Object.values(presets)[0]?.length,
    );
    const names = profile.slots
      ? Array.from({ length: profile.slots }, (_, i) =>
          profile.slots === 10 && i >= 6 ? (ru ? "Свой " : "Custom ") + (i - 5) : String(i + 1),
        )
      : Object.keys(presets);
    if (names.length === 0) return null;

    let activeIndex = -1;
    if (headsetControls?.gains.length) {
      activeIndex = names.findIndex((name) => {
        const vals = presets[name];
        return (
          vals !== undefined &&
          vals.length === headsetControls.gains.length &&
          vals.every((g, i) => headsetControls.gains[i] === g)
        );
      });
    }
    if (activeIndex < 0 && typeof savedHeadset?.equalizerPreset === "number") {
      activeIndex = savedHeadset.equalizerPreset;
    }
    return { names, presets, profile, activeIndex };
  }, [headset, headsetControls, ru, savedHeadset, supportsEqPreset]);

  useEffect(() => {
    if (!supportsSidetone) {
      setSidetoneDraft(null);
      return;
    }
    const next = headsetControls?.sidetone ?? savedHeadset?.sidetone ?? 0;
    setSidetoneDraft(next);
  }, [headsetControls?.sidetone, savedHeadset?.sidetone, supportsSidetone]);

  const dpiMice = useMemo(
    () =>
      mice
        .filter((m) => m.connected && m.dpi !== null)
        .map((mouse) => ({ mouse, presets: mouseDpiPresets(mouse) }))
        .filter((entry) => entry.presets.length > 0),
    [mice],
  );

  // Keep the native transparent window tightly sized around the rendered card.
  useEffect(() => {
    const el = cardRef.current;
    if (!el) return;
    const syncSize = (): void => {
      const rect = el.getBoundingClientRect();
      if (rect.height > 0) {
        void resizeFlyout(FLYOUT_WINDOW_WIDTH, Math.ceil(rect.height) + FLYOUT_OUTER_PADDING);
      }
    };
    syncSize();
    const observer = new ResizeObserver(syncSize);
    observer.observe(el);
    return () => observer.disconnect();
  }, [connectedDevices.length, headsetPresetData, supportsSidetone, dpiMice.length, audio]);

  const applyEqPreset = (index: number, name: string): void => {
    if (!headset || !headsetPresetData || busy) return;
    const stock = stockEqualizer(headset.id, headsetPresetData.names, index);
    const presetCurve = headsetPresetData.presets[name];
    const req = stock
      ? { deviceId: headset.id, equalizerPreset: stock.equalizerPreset }
      : headsetCaps.includes("CAP_EQUALIZER_PRESET")
        ? { deviceId: headset.id, equalizerPreset: index }
        : presetCurve
          ? {
              deviceId: headset.id,
              equalizerCurve: fitCurve(presetCurve, headsetPresetData.profile),
            }
          : { deviceId: headset.id, equalizerPreset: index };

    setBusy(true);
    void applyHeadsetSetting(req)
      .then((next) => {
        if (next) setSnapshot(next);
        setHeadsetStates((prev) => ({
          ...prev,
          [headset.id]: { ...prev[headset.id], equalizerPreset: index },
        }));
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };

  const commitSidetone = (): void => {
    if (!headset || sidetoneDraft === null || busy) return;
    const value = Math.min(128, Math.max(0, Math.round(sidetoneDraft)));
    setBusy(true);
    void applyHeadsetSetting({ deviceId: headset.id, sidetone: value })
      .then((next) => {
        if (next) setSnapshot(next);
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };

  const commitMasterVolume = (): void => {
    if (!audio || busy) return;
    const target = percentToVolume(masterDraft);
    setBusy(true);
    void setMasterVolume(target, audio.masterMuted)
      .then((next) => {
        setAudio(next);
        setMasterDraft(volumeToPercent(next.masterVolume));
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };

  const toggleMasterMute = (): void => {
    if (!audio || busy) return;
    setBusy(true);
    void setMasterVolume(audio.masterVolume, !audio.masterMuted)
      .then((next) => {
        setAudio(next);
        setMasterDraft(volumeToPercent(next.masterVolume));
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };

  const applyMouseDpi = (mouse: HidppMouseInfo, dpi: number): void => {
    if (busy) return;
    setBusy(true);
    void applyHidppMousePatch({ deviceId: mouse.id, dpi })
      .then((updated) => {
        if (updated) {
          setMice((prev) => prev.map((m) => (m.id === updated.id ? updated : m)));
        }
      })
      .catch(() => {})
      .finally(() => setBusy(false));
  };

  const masterMuted = audio?.masterMuted ?? false;

  return (
    <div className="gp-flyout-wrap">
      <div
        key={animKey}
        ref={cardRef}
        className="gp-popup-card gp-flyout-card"
        role="region"
        aria-label={copy.flyout.ariaLabel}
      >
        <div className="gp-flyout-body">
          <div className="gp-section">
            {connectedDevices.length === 0 ? (
              <div className="gp-empty">{copy.flyout.noDevices}</div>
            ) : (
              <div className="gp-device-list">
                {connectedDevices.map((device) => {
                  const pct = device.percent !== null ? clampPercent(device.percent) : null;
                  const low = pct !== null && pct <= 20 && !device.charging;
                  const toneClass = device.charging
                    ? "is-charging"
                    : low
                      ? "is-low"
                      : "";
                  const meta = formatDeviceEstimate(
                    device,
                    estimates[device.key],
                    copy.flyout.charging,
                    copy.flyout.asleep,
                  );
                  return (
                    <div key={device.key} className="gp-device-row">
                      <div className="gp-device-main">
                        <span className={`gp-device-icon ${toneClass}`}>
                          <DeviceKindGlyph kind={device.kind} />
                        </span>
                        <div className="gp-device-text">
                          <span className="gp-device-name">{device.name}</span>
                          {meta !== null ? <span className="gp-device-meta">{meta}</span> : null}
                        </div>
                      </div>
                      <span className={`gp-device-pct ${toneClass}`}>
                        {device.charging ? <Zap size={11} strokeWidth={2.2} aria-hidden="true" /> : null}
                        {pct !== null ? `${pct}%` : "—"}
                      </span>
                    </div>
                  );
                })}
              </div>
            )}
          </div>

          {headsetPresetData !== null ? (
            <div className="gp-section">
              <div className="gp-section-head">
                <span className="gp-section-title">
                  <AudioLines size={12} strokeWidth={2} aria-hidden="true" />
                  {copy.flyout.eqPreset}
                </span>
              </div>
              <div className="gp-chips">
                {headsetPresetData.names.map((presetName, index) => (
                  <button
                    key={presetName}
                    type="button"
                    disabled={busy}
                    className={`gp-chip${headsetPresetData.activeIndex === index ? " is-active" : ""}`}
                    aria-pressed={headsetPresetData.activeIndex === index}
                    onClick={() => applyEqPreset(index, presetName)}
                  >
                    {presetName}
                  </button>
                ))}
              </div>
            </div>
          ) : null}

          {supportsSidetone && sidetoneDraft !== null ? (
            <div className="gp-section">
              <div className="gp-section-head">
                <span className="gp-section-title">
                  <Mic size={12} strokeWidth={2} aria-hidden="true" />
                  {copy.flyout.sidetone}
                </span>
                <span className="gp-section-value">{sidetoneDraft}</span>
              </div>
              <div className="gp-slider-row">
                <input
                  className="gp-range"
                  type="range"
                  min={0}
                  max={128}
                  step={1}
                  value={sidetoneDraft}
                  disabled={busy}
                  aria-label={copy.flyout.sidetone}
                  style={{ "--fill": `${(sidetoneDraft / 128) * 100}%` } as CSSProperties}
                  onPointerDown={() => void setFlyoutInteracting(true)}
                  onChange={(e) => setSidetoneDraft(Number(e.currentTarget.value))}
                  onPointerUp={() => {
                    void setFlyoutInteracting(false);
                    commitSidetone();
                  }}
                  onKeyUp={commitSidetone}
                />
              </div>
            </div>
          ) : null}

          {dpiMice.map(({ mouse, presets }) => (
            <div key={mouse.id} className="gp-section">
              <div className="gp-section-head">
                <span className="gp-section-title">
                  <Mouse size={12} strokeWidth={2} aria-hidden="true" />
                  {dpiMice.length > 1 ? mouse.name : copy.flyout.mouseDpi}
                </span>
                <span className="gp-section-value">{mouse.dpi} DPI</span>
              </div>
              <div className="gp-chips">
                {presets.map((dpi) => (
                  <button
                    key={dpi}
                    type="button"
                    disabled={busy}
                    className={`gp-chip${mouse.dpi === dpi ? " is-active" : ""}`}
                    aria-pressed={mouse.dpi === dpi}
                    onClick={() => applyMouseDpi(mouse, dpi)}
                  >
                    {dpi}
                  </button>
                ))}
              </div>
            </div>
          ))}

          {audio !== null ? (
            <div className="gp-section">
              <div className="gp-section-head">
                <span className="gp-section-title">
                  {masterMuted ? (
                    <VolumeX size={12} strokeWidth={2} aria-hidden="true" />
                  ) : (
                    <Volume2 size={12} strokeWidth={2} aria-hidden="true" />
                  )}
                  {copy.flyout.masterVolume}
                </span>
                <span className="gp-section-value">{masterDraft}%</span>
              </div>
              <div className="gp-slider-row">
                <button
                  type="button"
                  className={`gp-icon-btn${masterMuted ? " is-muted" : ""}`}
                  aria-label={masterMuted ? copy.flyout.unmute : copy.flyout.mute}
                  disabled={busy}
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
                  disabled={busy}
                  aria-label={copy.flyout.masterVolume}
                  style={{ "--fill": `${masterDraft}%` } as CSSProperties}
                  onPointerDown={() => void setFlyoutInteracting(true)}
                  onChange={(e) => setMasterDraft(Number(e.currentTarget.value))}
                  onPointerUp={() => {
                    void setFlyoutInteracting(false);
                    commitMasterVolume();
                  }}
                  onKeyUp={commitMasterVolume}
                />
              </div>
            </div>
          ) : null}
        </div>

        <footer className="gp-footer">
          <button
            type="button"
            className="gp-footer-btn is-primary"
            onClick={() => void openMainWindow()}
          >
            <ExternalLink size={13} strokeWidth={2} aria-hidden="true" />
            {copy.flyout.openApp}
          </button>
        </footer>
      </div>
    </div>
  );
}
