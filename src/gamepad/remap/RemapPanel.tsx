import {
  AlertTriangle,
  CheckCircle2,
  ExternalLink,
  Gamepad2,
  Plus,
  RefreshCw,
  RotateCcw,
  Save,
  ShieldAlert,
  ShieldCheck,
  Sliders,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import { useHubLocale } from "../../hub/i18n";
import type { Notify } from "../../hub/types";
import { SwitchButton } from "../../shared/ui";
import {
  emptyDriversStatus,
  emptyStatusSnapshot,
  getGamepadRemapConfig,
  getGamepadRemapDrivers,
  getGamepadRemapStatus,
  listGamepadRemapDevices,
  openDriverReleasesPage,
  resetHidhideChanges,
  saveGamepadRemapConfig,
  setGamepadRemapEnabled,
} from "./api";
import { getRemapMessages } from "./i18n";
import {
  ALL_GYRO_MODES,
  ALL_LOGICAL_BUTTONS,
  ALL_STICK_CURVES,
  canEnableRemap,
  createDefaultConfig,
  sampleStickResponseCurve,
  toggleCloakInstance,
  updateProfileInConfig,
} from "./model";
import type {
  DeadzoneShape,
  DriverPresence,
  GamepadRemapConfig,
  GyroMode,
  LogicalButton,
  OutputTarget,
  RemapDeviceCandidate,
  RemapDriversStatus,
  RemapProfile,
  RemapStatusSnapshot,
  StickCurve,
  StickSettings,
} from "./types";

export interface RemapPanelProps {
  readonly notify?: Notify;
}

function CurvePreviewSvg({ stick }: { stick: StickSettings }): ReactNode {
  const pts = useMemo(() => sampleStickResponseCurve(stick, 24), [stick]);
  const path = pts
    .map((p, i) => {
      const sx = (p.x * 88 + 6).toFixed(1);
      const sy = (94 - p.y * 88).toFixed(1);
      return `${i === 0 ? "M" : "L"}${sx},${sy}`;
    })
    .join(" ");

  return (
    <svg
      width="100"
      height="100"
      viewBox="0 0 100 100"
      aria-hidden="true"
      style={{
        background: "var(--well)",
        borderRadius: "8px",
        border: "1px solid var(--line-1)",
        flexShrink: 0,
      }}
    >
      <line x1="6" y1="94" x2="94" y2="6" stroke="var(--line-2)" strokeDasharray="3 3" strokeWidth="1" />
      <path d={path} fill="none" stroke="var(--accent)" strokeWidth="2.2" strokeLinecap="round" />
    </svg>
  );
}

function DriverRow({
  driver,
  t,
  onOpenUrl,
}: {
  driver: DriverPresence;
  t: ReturnType<typeof getRemapMessages>;
  onOpenUrl: (url: string) => void;
}): ReactNode {
  const ready = driver.installed && driver.deviceAccessible;
  const badgeText = ready
    ? t.drivers.ready
    : driver.installed
      ? t.drivers.installedStopped
      : t.drivers.missing;

  return (
    <div className="hub-control-row">
      <div className="hub-control-head">
        <span className="hub-control-title">
          {ready ? (
            <CheckCircle2 size={14} strokeWidth={2} aria-hidden="true" />
          ) : (
            <AlertTriangle size={14} strokeWidth={2} aria-hidden="true" />
          )}
          <span>{driver.name}</span>
          {driver.version ? (
            <span className="hub-control-hint">{t.drivers.versionLabel(driver.version)}</span>
          ) : null}
        </span>
        <span className="hub-control-value">{badgeText}</span>
      </div>
      <div className="hub-control-foot">
        <span className="hub-control-hint">{driver.uninstallHint}</span>
        <button
          type="button"
          className="hub-btn hub-btn-ghost"
          onClick={() => onOpenUrl(driver.releasesUrl)}
        >
          <ExternalLink size={13} strokeWidth={1.9} aria-hidden="true" />
          <span>{t.drivers.openReleases}</span>
        </button>
      </div>
    </div>
  );
}

export function RemapPanel({ notify }: RemapPanelProps): ReactNode {
  const locale = useHubLocale();
  const t = useMemo(() => getRemapMessages(locale), [locale]);

  const [config, setConfig] = useState<GamepadRemapConfig>(() => createDefaultConfig());
  const [status, setStatus] = useState<RemapStatusSnapshot>(() => emptyStatusSnapshot());
  const [drivers, setDrivers] = useState<RemapDriversStatus>(() => emptyDriversStatus());
  const [devices, setDevices] = useState<RemapDeviceCandidate[]>([]);
  const [busy, setBusy] = useState(false);
  const [saving, setSaving] = useState(false);
  const [errorMsg, setErrorMsg] = useState<string | null>(null);

  const emitToast = useCallback(
    (kind: "info" | "success" | "error", msg: string) => {
      notify?.(kind, msg);
    },
    [notify],
  );

  const refreshAll = useCallback(async () => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const [cfg, st, drv, devs] = await Promise.all([
        getGamepadRemapConfig(),
        getGamepadRemapStatus(),
        getGamepadRemapDrivers(),
        listGamepadRemapDevices(),
      ]);
      setConfig(cfg);
      setStatus(st);
      setDrivers(drv);
      setDevices(devs);
    } catch (error: unknown) {
      const msg = error instanceof Error ? error.message : String(error);
      setErrorMsg(msg);
    } finally {
      setBusy(false);
    }
  }, []);

  useEffect(() => {
    void refreshAll();
  }, [refreshAll]);

  const activeProfile: RemapProfile = useMemo(
    () =>
      config.profiles.find((p) => p.id === config.activeProfileId) ??
      config.profiles[0] ??
      createDefaultConfig().profiles[0],
    [config],
  );

  const handleToggleMaster = async (next: boolean): Promise<void> => {
    setErrorMsg(null);
    if (next && !canEnableRemap(drivers)) {
      const freshDrivers = await getGamepadRemapDrivers();
      setDrivers(freshDrivers);
      if (!canEnableRemap(freshDrivers)) {
        setErrorMsg(t.drivers.busRequiredError);
        emitToast("error", t.drivers.busRequiredError);
        return;
      }
    }
    setBusy(true);
    try {
      await saveGamepadRemapConfig(config);
      const nextStatus = await setGamepadRemapEnabled(next);
      setStatus(nextStatus);
      setConfig((prev) => ({ ...prev, enabled: nextStatus.enabled }));
    } catch (error: unknown) {
      const msg = error instanceof Error ? error.message : String(error);
      setErrorMsg(msg);
      emitToast("error", msg);
    } finally {
      setBusy(false);
    }
  };

  const handleSave = async (nextConfig: GamepadRemapConfig = config): Promise<void> => {
    setSaving(true);
    setErrorMsg(null);
    try {
      const saved = await saveGamepadRemapConfig(nextConfig);
      setConfig(saved);
      emitToast("success", t.profile.saved);
    } catch (error: unknown) {
      const msg = error instanceof Error ? error.message : String(error);
      setErrorMsg(msg);
      emitToast("error", msg);
    } finally {
      setSaving(false);
    }
  };

  const handleResetHidHide = async (forceClear: boolean = false): Promise<void> => {
    setBusy(true);
    setErrorMsg(null);
    try {
      const res = await resetHidhideChanges(forceClear);
      setStatus(res.status);
      setConfig((prev) => ({ ...prev, enabled: res.status.enabled }));
      const msg =
        res.outcome === "nothing_to_revert"
          ? t.devices.resetNothing
          : t.devices.resetDone(res.removedWhitelistCount, res.removedBlacklistCount);
      emitToast("success", msg);
    } catch (error: unknown) {
      const msg = error instanceof Error ? error.message : String(error);
      setErrorMsg(msg);
      emitToast("error", msg);
    } finally {
      setBusy(false);
    }
  };

  const handleOpenReleases = async (url: string): Promise<void> => {
    try {
      await openDriverReleasesPage(url);
    } catch (error: unknown) {
      const msg = error instanceof Error ? error.message : String(error);
      emitToast("error", msg);
    }
  };

  const updateActiveProfile = (updater: (profile: RemapProfile) => RemapProfile): void => {
    setConfig((prev) => updateProfileInConfig(prev, activeProfile.id, updater));
  };

  const updateStick = (
    side: "leftStick" | "rightStick",
    patch: Partial<StickSettings>,
  ): void => {
    updateActiveProfile((p) => ({
      ...p,
      [side]: { ...p[side], ...patch },
    }));
  };

  return (
    <div className="hub-stack" style={{ display: "grid", gap: "16px" }}>
      {/* Master Opt-In & Runtime Status */}
      <section className="hub-card">
        <div className="hub-toggle-row">
          <div className="hub-toggle-text">
            <span className="hub-control-title">
              <Gamepad2 size={15} strokeWidth={1.9} aria-hidden="true" />
              <span>{t.header.title}</span>
              <span className="hub-control-value">
                {status.running ? t.header.statusActive : t.header.statusOff}
              </span>
            </span>
            <span className="hub-control-hint">{t.header.subtitle}</span>
          </div>
          <SwitchButton
            id="gamepad-remap-master-switch"
            label={t.header.masterLabel}
            value={status.running}
            disabled={busy}
            onChange={(next) => void handleToggleMaster(next)}
          />
        </div>

        <div className="hub-toggle-row">
          <div className="hub-toggle-text">
            <span className="hub-control-title">{t.header.startOnLaunchLabel}</span>
            <span className="hub-control-hint">{t.header.startOnLaunchDesc}</span>
          </div>
          <SwitchButton
            id="gamepad-remap-autostart"
            label={t.header.startOnLaunchLabel}
            value={config.startOnLaunch}
            onChange={(next) => {
              const updated = { ...config, startOnLaunch: next };
              setConfig(updated);
              void handleSave(updated);
            }}
          />
        </div>

        {status.running ? (
          <div className="hub-control-row">
            <div className="hub-control-head">
              <span className="hub-control-hint">
                {status.activeDeviceName ? t.header.activeDevice(status.activeDeviceName) : ""}
                {status.cloakedInstances.length > 0
                  ? ` · ${t.header.cloakedCount(status.cloakedInstances.length)}`
                  : ""}
              </span>
              <span className="hub-control-value">
                {t.header.framesSent(status.framesSent, status.pollRateHz)}
              </span>
            </div>
          </div>
        ) : null}

        {status.pendingJournalRevert ? (
          <div className="hub-control-row" role="alert">
            <div className="hub-control-head">
              <span className="hub-control-title">
                <ShieldAlert size={14} strokeWidth={2} aria-hidden="true" />
                <span>{t.header.pendingRevertBanner}</span>
              </span>
              <button
                type="button"
                className="hub-btn"
                onClick={() => void handleResetHidHide(false)}
                disabled={busy}
              >
                <RotateCcw size={13} aria-hidden="true" />
                <span>{t.devices.resetHidhide}</span>
              </button>
            </div>
          </div>
        ) : null}

        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <ShieldAlert size={14} strokeWidth={1.9} aria-hidden="true" />
              <span>{t.header.antiCheatTitle}</span>
            </span>
          </div>
          <span className="hub-control-hint">{drivers.antiCheatWarning}</span>
        </div>

        {errorMsg || status.lastError ? (
          <div className="hub-control-row" role="alert">
            <span className="hub-control-hint" style={{ color: "var(--danger, #f87171)" }}>
              {errorMsg ?? status.lastError}
            </span>
          </div>
        ) : null}
      </section>

      {/* Optional Kernel Drivers */}
      <section className="hub-card">
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <ShieldCheck size={15} strokeWidth={1.9} aria-hidden="true" />
              <span>{t.drivers.title}</span>
            </span>
            <button
              type="button"
              className="hub-btn hub-btn-ghost"
              onClick={() => void refreshAll()}
              disabled={busy}
            >
              <RefreshCw size={13} aria-hidden="true" />
              <span>{t.drivers.refresh}</span>
            </button>
          </div>
          <span className="hub-control-hint">{t.drivers.noBundlingNote}</span>
        </div>

        <DriverRow driver={drivers.vigembus} t={t} onOpenUrl={(u) => void handleOpenReleases(u)} />
        <DriverRow driver={drivers.luminalVgbus} t={t} onOpenUrl={(u) => void handleOpenReleases(u)} />
        <DriverRow driver={drivers.hidhide} t={t} onOpenUrl={(u) => void handleOpenReleases(u)} />

        <div className="hub-control-row">
          <span className="hub-control-title">{t.drivers.uninstallTitle}</span>
          <span className="hub-control-hint">{t.drivers.uninstallIntro}</span>
        </div>
      </section>

      {/* Device Source & HidHide Cloaking */}
      <section className="hub-card">
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">{t.devices.title}</span>
            <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
              <button
                type="button"
                className="hub-btn hub-btn-ghost"
                onClick={() => void refreshAll()}
                disabled={busy}
              >
                <RefreshCw size={13} aria-hidden="true" />
                <span>{t.devices.refresh}</span>
              </button>
              <button
                type="button"
                className="hub-btn"
                onClick={() => void handleResetHidHide(false)}
                disabled={busy}
              >
                <RotateCcw size={13} aria-hidden="true" />
                <span>{t.devices.resetHidhide}</span>
              </button>
              {status.pendingJournalRevert ? (
                <button
                  type="button"
                  className="hub-btn hub-btn-ghost"
                  onClick={() => void handleResetHidHide(true)}
                  disabled={busy}
                >
                  <span>{t.devices.forceClearJournal}</span>
                </button>
              ) : null}
            </div>
          </div>
        </div>

        <div className="hub-control-row">
          <label className="hub-control-head">
            <span className="hub-control-title">{t.devices.sourceLabel}</span>
            <select
              value={config.sourceDeviceId ?? ""}
              onChange={(e) => {
                const val = (e.target as HTMLSelectElement).value;
                setConfig((prev) => ({
                  ...prev,
                  sourceDeviceId: val ? val : null,
                }));
              }}
            >
              <option value="">{t.devices.sourceAuto}</option>
              {devices.map((d) => (
                <option key={d.id} value={d.id}>
                  {`${d.name} (${d.transport} · ${d.vendorId.toString(16).padStart(4, "0")}:${d.productId.toString(16).padStart(4, "0")})`}
                </option>
              ))}
            </select>
          </label>
        </div>

        <div className="hub-toggle-row">
          <div className="hub-toggle-text">
            <span className="hub-control-title">{t.devices.useHidhideLabel}</span>
            <span className="hub-control-hint">{t.devices.useHidhideDesc}</span>
          </div>
          <SwitchButton
            id="gamepad-remap-use-hidhide"
            label={t.devices.useHidhideLabel}
            value={config.useHidhide}
            onChange={(next) => setConfig((prev) => ({ ...prev, useHidhide: next }))}
          />
        </div>

        <div className="hub-control-row">
          <span className="hub-control-title">{t.devices.cloakHeading}</span>
          {devices.length === 0 ? (
            <span className="hub-control-hint">{t.devices.empty}</span>
          ) : (
            <div style={{ display: "grid", gap: "8px" }}>
              {devices.map((dev) => {
                const inst = dev.instanceId;
                const checked =
                  inst !== null &&
                  config.cloakInstanceIds.some((c) => c.toUpperCase() === inst.toUpperCase());
                return (
                  <label
                    key={dev.id}
                    style={{
                      display: "flex",
                      alignItems: "flex-start",
                      gap: "10px",
                      opacity: dev.cloakable ? 1 : 0.65,
                    }}
                  >
                    <input
                      type="checkbox"
                      checked={checked}
                      disabled={!dev.cloakable || !config.useHidhide}
                      onChange={() => {
                        if (inst) {
                          setConfig((prev) => toggleCloakInstance(prev, inst));
                        }
                      }}
                    />
                    <span style={{ display: "grid", gap: "2px" }}>
                      <span className="hub-control-title">
                        {dev.name} ({dev.transport})
                      </span>
                      <span className="hub-control-hint">
                        {inst ?? t.devices.noInstanceId}
                        {dev.cloakNote ? ` — ${dev.cloakNote}` : ""}
                      </span>
                    </span>
                  </label>
                );
              })}
            </div>
          )}
        </div>
      </section>

      {/* Profile Editor */}
      <section className="hub-card">
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Sliders size={15} strokeWidth={1.9} aria-hidden="true" />
              <span>{t.profile.title}</span>
            </span>
            <button
              type="button"
              className="hub-btn"
              onClick={() => void handleSave()}
              disabled={saving}
            >
              <Save size={13} aria-hidden="true" />
              <span>{saving ? t.profile.saving : t.profile.save}</span>
            </button>
          </div>
        </div>

        <div className="hub-control-row">
          <label className="hub-control-head">
            <span>{t.profile.selectLabel}</span>
            <select
              value={activeProfile.id}
              onChange={(e) =>
                setConfig((prev) => ({
                  ...prev,
                  activeProfileId: (e.target as HTMLSelectElement).value,
                }))
              }
            >
              {config.profiles.map((p) => (
                <option key={p.id} value={p.id}>
                  {p.name}
                </option>
              ))}
            </select>
          </label>

          <label className="hub-control-head">
            <span>{t.profile.targetLabel}</span>
            <select
              value={activeProfile.target}
              onChange={(e) =>
                updateActiveProfile((p) => ({
                  ...p,
                  target: (e.target as HTMLSelectElement).value as OutputTarget,
                }))
              }
            >
              <option value="xbox360Wired">{t.profile.targetXbox360}</option>
              <option value="dualShock4Wired">{t.profile.targetDs4}</option>
            </select>
          </label>

          <label className="hub-control-head">
            <span>{t.profile.pollRateLabel}</span>
            <select
              value={String(activeProfile.pollRateHz)}
              onChange={(e) =>
                updateActiveProfile((p) => ({
                  ...p,
                  pollRateHz: Number((e.target as HTMLSelectElement).value),
                }))
              }
            >
              <option value="125">125 Hz</option>
              <option value="250">250 Hz</option>
              <option value="500">500 Hz</option>
            </select>
          </label>
        </div>

        {/* Button & Paddle Mapping */}
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">{t.profile.buttonsTitle}</span>
            <button
              type="button"
              className="hub-btn hub-btn-ghost"
              onClick={() =>
                updateActiveProfile((p) => ({
                  ...p,
                  buttonMappings: [...p.buttonMappings, { from: "paddle1", to: "south" }],
                }))
              }
            >
              <Plus size={13} aria-hidden="true" />
              <span>{t.profile.addMapping}</span>
            </button>
          </div>
          <div style={{ display: "grid", gap: "8px" }}>
            {activeProfile.buttonMappings.map((m, idx) => (
              <div
                key={`${m.from}-${m.to}-${idx}`}
                style={{ display: "flex", gap: "8px", alignItems: "center", flexWrap: "wrap" }}
              >
                <select
                  aria-label={t.profile.fromLabel}
                  value={m.from}
                  onChange={(e) => {
                    const nextFrom = (e.target as HTMLSelectElement).value as LogicalButton;
                    updateActiveProfile((p) => ({
                      ...p,
                      buttonMappings: p.buttonMappings.map((item, i) =>
                        i === idx ? { ...item, from: nextFrom } : item,
                      ),
                    }));
                  }}
                >
                  {ALL_LOGICAL_BUTTONS.map((btn) => (
                    <option key={btn} value={btn}>
                      {t.buttons[btn]}
                    </option>
                  ))}
                </select>
                <span>→</span>
                <select
                  aria-label={t.profile.toLabel}
                  value={m.to}
                  onChange={(e) => {
                    const nextTo = (e.target as HTMLSelectElement).value as LogicalButton;
                    updateActiveProfile((p) => ({
                      ...p,
                      buttonMappings: p.buttonMappings.map((item, i) =>
                        i === idx ? { ...item, to: nextTo } : item,
                      ),
                    }));
                  }}
                >
                  {ALL_LOGICAL_BUTTONS.map((btn) => (
                    <option key={btn} value={btn}>
                      {t.buttons[btn]}
                    </option>
                  ))}
                </select>
                <button
                  type="button"
                  className="hub-btn hub-btn-ghost"
                  aria-label={t.profile.removeMapping}
                  onClick={() =>
                    updateActiveProfile((p) => ({
                      ...p,
                      buttonMappings: p.buttonMappings.filter((_, i) => i !== idx),
                    }))
                  }
                >
                  <Trash2 size={13} aria-hidden="true" />
                </button>
              </div>
            ))}
          </div>
        </div>

        {/* Sticks Deadzones & Curves */}
        <div className="hub-control-row">
          <span className="hub-control-title">{t.profile.sticksTitle}</span>
          {(["leftStick", "rightStick"] as const).map((side) => {
            const stick = activeProfile[side];
            return (
              <div
                key={side}
                style={{
                  display: "flex",
                  gap: "16px",
                  alignItems: "center",
                  padding: "10px",
                  borderRadius: "10px",
                  border: "1px solid var(--line-1)",
                }}
              >
                <CurvePreviewSvg stick={stick} />
                <div style={{ display: "grid", gap: "8px", flex: 1, minWidth: 0 }}>
                  <strong>{side === "leftStick" ? t.profile.leftStick : t.profile.rightStick}</strong>
                  <div style={{ display: "flex", gap: "8px", flexWrap: "wrap" }}>
                    <select
                      aria-label={t.profile.shapeLabel}
                      value={stick.shape}
                      onChange={(e) =>
                        updateStick(side, {
                          shape: (e.target as HTMLSelectElement).value as DeadzoneShape,
                        })
                      }
                    >
                      <option value="radial">{t.profile.shapeRadial}</option>
                      <option value="axial">{t.profile.shapeAxial}</option>
                    </select>
                    <select
                      aria-label={t.profile.curveLabel}
                      value={stick.curve}
                      onChange={(e) =>
                        updateStick(side, {
                          curve: (e.target as HTMLSelectElement).value as StickCurve,
                        })
                      }
                    >
                      {ALL_STICK_CURVES.map((c) => (
                        <option key={c} value={c}>
                          {t.curves[c]}
                        </option>
                      ))}
                    </select>
                  </div>
                  <label className="hub-control-head">
                    <span className="hub-control-hint">
                      {t.profile.innerDz}: {Math.round(stick.innerDeadzone * 100)}%
                    </span>
                    <input
                      type="range"
                      min="0"
                      max="0.4"
                      step="0.01"
                      value={stick.innerDeadzone}
                      onInput={(e) =>
                        updateStick(side, {
                          innerDeadzone: Number((e.target as HTMLInputElement).value),
                        })
                      }
                    />
                  </label>
                  <label className="hub-control-head">
                    <span className="hub-control-hint">
                      {t.profile.outerDz}: {Math.round(stick.outerDeadzone * 100)}%
                    </span>
                    <input
                      type="range"
                      min="0.6"
                      max="1"
                      step="0.01"
                      value={stick.outerDeadzone}
                      onInput={(e) =>
                        updateStick(side, {
                          outerDeadzone: Number((e.target as HTMLInputElement).value),
                        })
                      }
                    />
                  </label>
                </div>
              </div>
            );
          })}
        </div>

        {/* Triggers */}
        <div className="hub-control-row">
          <span className="hub-control-title">{t.profile.triggersTitle}</span>
          {(["leftTrigger", "rightTrigger"] as const).map((side) => {
            const trig = activeProfile[side];
            return (
              <div key={side} className="hub-control-head" style={{ flexWrap: "wrap" }}>
                <span>{side === "leftTrigger" ? t.profile.leftTrigger : t.profile.rightTrigger}</span>
                <label style={{ display: "inline-flex", alignItems: "center", gap: "6px" }}>
                  <input
                    type="checkbox"
                    checked={trig.hairTrigger}
                    onChange={(e) =>
                      updateActiveProfile((p) => ({
                        ...p,
                        [side]: { ...p[side], hairTrigger: (e.target as HTMLInputElement).checked },
                      }))
                    }
                  />
                  <span className="hub-control-hint">{t.profile.hairTrigger}</span>
                </label>
              </div>
            );
          })}
        </div>

        {/* Gyro */}
        <div className="hub-control-row">
          <span className="hub-control-title">{t.profile.gyroTitle}</span>
          <label className="hub-control-head">
            <span>{t.profile.gyroModeLabel}</span>
            <select
              value={activeProfile.gyro.mode}
              onChange={(e) =>
                updateActiveProfile((p) => ({
                  ...p,
                  gyro: { ...p.gyro, mode: (e.target as HTMLSelectElement).value as GyroMode },
                }))
              }
            >
              {ALL_GYRO_MODES.map((m) => (
                <option key={m} value={m}>
                  {t.gyroModes[m]}
                </option>
              ))}
            </select>
          </label>
          {activeProfile.gyro.mode !== "off" ? (
            <>
              <label className="hub-control-head">
                <span className="hub-control-hint">
                  {t.profile.gyroSensitivity}: {activeProfile.gyro.sensitivity.toFixed(1)}×
                </span>
                <input
                  type="range"
                  min="0.2"
                  max="10"
                  step="0.2"
                  value={activeProfile.gyro.sensitivity}
                  onInput={(e) =>
                    updateActiveProfile((p) => ({
                      ...p,
                      gyro: {
                        ...p.gyro,
                        sensitivity: Number((e.target as HTMLInputElement).value),
                      },
                    }))
                  }
                />
              </label>
              <label className="hub-control-head">
                <span className="hub-control-hint">{t.profile.gyroActivation}</span>
                <select
                  value={activeProfile.gyro.activationButton ?? ""}
                  onChange={(e) => {
                    const val = (e.target as HTMLSelectElement).value;
                    updateActiveProfile((p) => ({
                      ...p,
                      gyro: {
                        ...p.gyro,
                        activationButton: val ? (val as LogicalButton) : null,
                      },
                    }));
                  }}
                >
                  <option value="">{t.profile.gyroAlwaysOn}</option>
                  {ALL_LOGICAL_BUTTONS.map((btn) => (
                    <option key={btn} value={btn}>
                      {t.buttons[btn]}
                    </option>
                  ))}
                </select>
              </label>
            </>
          ) : null}
        </div>
      </section>
    </div>
  );
}
