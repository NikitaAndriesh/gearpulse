import { pointerModel } from "./discovery";
import type { PointerState } from "./usePointers";
import { MouseAssignments } from "./MouseAssignments";
import type { MapSelection } from "./DeviceMap";
// Logitech HID++ 2.0 configurator: DPI, SmartShift, scroll behaviour, thumb
// wheel and Easy-Switch, as reported by the native `scan_hidpp_mice` command.
// Logitech receivers mux several devices on one HID interface, so this panel
// never touches the embedded workspace's own HID sessions: it asks Rust for a
// fresh state and applies one patch at a time. Sliders apply on release; only the EQ curve
// keeps an explicit Apply button.

import {
  Activity,
  Gauge,
  Info,
  Laptop,
  Mouse,
  RefreshCw,
  RotateCcw,
  ScrollText,
  Settings2,
  Waves,
  type LucideIcon,
} from "lucide-react";
import { lazy, Suspense, useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import type { ControlSnapshot } from "../device/types";
import { tp } from "../i18n/index";
import { SwitchButton } from "../shared/ui";
import "../features/devices/devices-home.css";
import {
  applyConfirmedHidppHostSwitch,
  applyHidppMousePatch,
  errorMessage,
  isTauriRuntime,
} from "./api";
import { useHubT } from "./i18n";
import type {
  HidppMouseInfo,
  HidppMousePatch,
  HidppWheelMode,
  Notify,
} from "./types";

const HardwareTestPage = lazy(() =>
  import("../features/hardware-test/HardwareTestPage").then((m) => ({ default: m.HardwareTestPage })),
);
const MacrosHotkeysView = lazy(() =>
  import("../features/keyboard-tools/MacrosHotkeysView").then((m) => ({ default: m.MacrosHotkeysView })),
);

const MX_DPI_PRESETS = [400, 800, 1000, 1600, 2400, 4000, 8000] as const;

type ButtonSlotKey = "left" | "middle" | "right" | "back" | "forward" | "scroll" | "thumb";

const INITIAL_COUNTS: Record<ButtonSlotKey, number> = {
  left: 0,
  middle: 0,
  right: 0,
  back: 0,
  forward: 0,
  scroll: 0,
  thumb: 0,
};

function buttonKeyForEvent(button: number): ButtonSlotKey | null {
  switch (button) {
    case 0: return "left";
    case 1: return "middle";
    case 2: return "right";
    case 3: return "back";
    case 4: return "forward";
    default: return null;
  }
}

function LiveButtonWheelTester(): ReactNode {
  const t = useHubT();
  const [counts, setCounts] = useState<Record<ButtonSlotKey, number>>(INITIAL_COUNTS);
  const [pressed, setPressed] = useState<ReadonlySet<ButtonSlotKey>>(() => new Set());
  const wheelTimers = useRef<Partial<Record<"scroll" | "thumb", number>>>({});

  useEffect(() => {
    const timers = wheelTimers.current;
    return () => {
      if (timers.scroll) window.clearTimeout(timers.scroll);
      if (timers.thumb) window.clearTimeout(timers.thumb);
    };
  }, []);

  const bump = (key: ButtonSlotKey): void => {
    setCounts((prev) => ({ ...prev, [key]: prev[key] + 1 }));
  };

  const flashWheel = (key: "scroll" | "thumb"): void => {
    bump(key);
    setPressed((prev) => new Set(prev).add(key));
    const existing = wheelTimers.current[key];
    if (existing) window.clearTimeout(existing);
    wheelTimers.current[key] = window.setTimeout(() => {
      setPressed((prev) => {
        const next = new Set(prev);
        next.delete(key);
        return next;
      });
    }, 180);
  };

  const slots: Array<{ key: ButtonSlotKey; label: string }> = [
    { key: "left", label: t.mx.btnLeft },
    { key: "middle", label: t.mx.btnMiddle },
    { key: "right", label: t.mx.btnRight },
    { key: "back", label: t.mx.btnBack },
    { key: "forward", label: t.mx.btnForward },
    { key: "scroll", label: t.mx.wheelVertical },
    { key: "thumb", label: t.mx.wheelThumb },
  ];

  return (
    <div
      className="hub-mx-pad"
      tabIndex={0}
      role="region"
      aria-label={t.mx.buttonTestTitle}
      onContextMenu={(event) => event.preventDefault()}
      onPointerDown={(event) => {
        if ((event.target as HTMLElement).closest("button")) return;
        const key = buttonKeyForEvent(event.button);
        if (!key) return;
        event.preventDefault();
        bump(key);
        setPressed((prev) => new Set(prev).add(key));
      }}
      onPointerUp={(event) => {
        const key = buttonKeyForEvent(event.button);
        if (!key) return;
        setPressed((prev) => {
          if (!prev.has(key)) return prev;
          const next = new Set(prev);
          next.delete(key);
          return next;
        });
      }}
      onPointerLeave={() => {
        setPressed((prev) => (prev.size === 0 ? prev : new Set()));
      }}
      onWheel={(event) => {
        if (Math.abs(event.deltaY) >= Math.abs(event.deltaX) && event.deltaY !== 0) {
          flashWheel("scroll");
        } else if (event.deltaX !== 0) {
          flashWheel("thumb");
        }
      }}
    >
      <div className="hub-mx-pad-head">
        <div>
          <span className="hub-control-title">
            <Activity size={14} strokeWidth={1.9} aria-hidden="true" />
            {t.mx.buttonTestTitle}
          </span>
          <p className="hub-control-hint">{t.mx.buttonTestHint}</p>
        </div>
        <button
          type="button"
          className="om-btn is-sm is-ghost"
          onClick={() => {
            setCounts(INITIAL_COUNTS);
            setPressed(new Set());
          }}
        >
          {t.mx.buttonTestReset}
        </button>
      </div>
      <div className="hub-mx-pad-grid">
        {slots.map(({ key, label }) => (
          <div key={key} className={`hub-mx-pad-cell${pressed.has(key) ? " is-active" : ""}`}>
            <span>{label}</span>
            <strong>{counts[key]}</strong>
          </div>
        ))}
      </div>
    </div>
  );
}

function clampThreshold(value: number, max: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(max, Math.max(0, Math.round(value)));
}

function MxToggle({
  icon: Icon,
  title,
  description,
  value,
  disabled,
  onChange,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  value: boolean | null;
  disabled: boolean;
  onChange: (next: boolean) => void;
}): ReactNode {
  return (
    value === null ? null : <div className="hub-toggle-row" title={description}>
      <span className="hub-toggle-text">
        <span className="hub-control-title">
          <Icon size={14} strokeWidth={1.9} aria-hidden="true" />
          {title}
        </span>
      </span>
      <SwitchButton value={value} label={title} disabled={disabled} onChange={onChange} />
    </div>
  );
}

function MxMouseCard({
  selection,
  activeTab,
  mouse,
  controlSnapshot,
  batteryPercent,
  notify,
  onUpdated,
}: {
  mouse: HidppMouseInfo;
  selection: MapSelection;
  activeTab: "buttons" | "tracking" | "macros" | "test";
  controlSnapshot: ControlSnapshot;
  batteryPercent: number | null;
  notify: Notify;
  onUpdated: (next: HidppMouseInfo) => void;
}): ReactNode {
  const t = useHubT();
  const [dpi, setDpi] = useState<number>(mouse.dpi ?? mouse.dpiMin);
  const [threshold, setThreshold] = useState<number>(mouse.smartShiftThreshold ?? 0);
  const [busy, setBusy] = useState<string | null>(null);

  const wheelModes: ReadonlyArray<{ value: HidppWheelMode; label: string }> = [
    { value: "ratchet", label: t.mx.ratchet },
    { value: "freespin", label: t.mx.freeSpin },
  ];

  // A patch or a refresh returns the device's own values; keep the drafts in
  // step with them without discarding what the user has not applied yet.
  useEffect(() => {
    setDpi(mouse.dpi ?? mouse.dpiMin);
    setThreshold(mouse.smartShiftThreshold ?? 0);
  }, [mouse]);

  const dpiStep = mouse.dpiStep > 0 ? mouse.dpiStep : 50;
  const dpiMin = mouse.dpiMin > 0 ? mouse.dpiMin : dpiStep;
  const dpiMax = mouse.dpiMax > dpiMin ? mouse.dpiMax : dpiMin + dpiStep;
  const thresholdMax = mouse.smartShiftThresholdMax > 0 ? mouse.smartShiftThresholdMax : 50;
  const hostCount = Math.min(3, Math.max(1, mouse.hostCount || 3));

  const disabled = busy !== null || !mouse.connected;

  const dpiFill = dpiMax > dpiMin ? ((dpi - dpiMin) / (dpiMax - dpiMin)) * 100 : 0;
  const thresholdFill = (threshold / thresholdMax) * 100;
  const dpiDirty = mouse.dpi === null || dpi !== mouse.dpi;
  const thresholdDirty = threshold !== mouse.smartShiftThreshold;
  const dpiPresets = useMemo(
    () => MX_DPI_PRESETS.filter((value) => value >= dpiMin && value <= dpiMax && (value - dpiMin) % dpiStep === 0),
    [dpiMin, dpiMax, dpiStep],
  );

  const applyChange = (
    apply: () => Promise<HidppMouseInfo | null>,
    label: string,
    message: string,
  ): void => {
    if (!isTauriRuntime()) {
      notify("info", t.mx.previewOnly);
      return;
    }
    setBusy(label);
    void apply()
      .then((updated) => {
        if (updated) onUpdated(updated);
        notify("success", message);
      })
      .catch((error: unknown) =>
        notify("error", t.common.failed(label, errorMessage(error))),
      )
      .finally(() => setBusy(null));
  };

  const patch = (change: Omit<HidppMousePatch, "deviceId">, label: string, message: string): void =>
    applyChange(() => applyHidppMousePatch({ deviceId: mouse.id, ...change }), label, message);

  const switchHost = (host: number): void => {
    if (disabled || host === mouse.activeHost) return;
    if (!isTauriRuntime()) {
      notify("info", t.mx.previewOnly);
      return;
    }
    const locale = controlSnapshot.preferences.locale;
    if (!window.confirm(tp(locale, "mx.switchConfirm", { n: host }))) return;
    applyChange(
      () => applyConfirmedHidppHostSwitch(mouse.id, host),
      t.mx.easySwitch,
      tp(locale, "ctl.switchingHost", { n: host }),
    );
  };

  // Auto-apply: the slider drafts stay local while dragging and commit once on
  // release, so no Apply click is needed after every adjustment.
  const commitDpi = (): void => {
    if (disabled || !dpiDirty) return;
    patch({ dpi }, t.mx.pointerSpeed, t.mx.dpiApplied(dpi));
  };
  const commitThreshold = (): void => {
    if (disabled || !mouse.smartShiftSupported || !thresholdDirty) return;
    patch({ smartShiftThreshold: threshold }, t.mx.smartShift, t.mx.thresholdApplied(threshold));
  };

  return (
    <article className="om-panel hub-mx-card">
      {activeTab === "buttons" ? (
        <MouseAssignments mouse={mouse} selection={selection} notify={notify} disabled={disabled}
          assign={(cid, target, message) => patch({ assignment: [cid, target] }, mouse.name, message)} />
      ) : activeTab === "macros" ? (
        <Suspense fallback={null}>
          <MacrosHotkeysView notify={notify} />
        </Suspense>
      ) : activeTab === "test" ? (
        <div className="hub-mx-test-stack">
          <LiveButtonWheelTester />
          <Suspense fallback={null}>
            <HardwareTestPage
              snapshot={controlSnapshot}
              embeddedInDevice
              nativeMouse={mouse}
              nativeBatteryPercent={batteryPercent}
              onNativeMouseUpdated={onUpdated}
            />
          </Suspense>
        </div>
      ) : <div className="hub-controls">
        <div className="gear-switches" data-feature="scroll">
          <MxToggle
            icon={ScrollText}
            title={t.mx.hiRes}
            description={t.mx.hiResDescription}
            value={mouse.hiResScroll}
            disabled={disabled}
            onChange={(next) =>
              patch(
                { hiResScroll: next },
                t.mx.hiRes,
                next ? t.mx.hiResOn : t.mx.hiResOff,
              )
            }
          />

          <MxToggle
            icon={Waves}
            title={t.mx.invertScroll}
            description={t.mx.invertScrollDescription}
            value={mouse.invertScroll}
            disabled={disabled}
            onChange={(next) =>
              patch(
                { invertScroll: next },
                t.mx.invertScroll,
                next ? t.mx.invertScrollOn : t.mx.invertScrollOff,
              )
            }
          />

          <MxToggle
            icon={RotateCcw}
            title={t.mx.thumbWheel}
            description={t.mx.thumbWheelDescription}
            value={mouse.thumbWheelInvert}
            disabled={disabled}
            onChange={(next) =>
              patch(
                { thumbWheelInvert: next },
                t.mx.thumbWheel,
                next ? t.mx.thumbWheelOn : t.mx.thumbWheelOff,
              )
            }
          />
        </div>
        {mouse.dpi !== null && <div data-feature="dpi" className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Gauge size={14} strokeWidth={1.9} aria-hidden="true" />
              {t.mx.pointerSpeed}
            </span>
            <span className="hub-control-value">{t.mx.dpiValue(dpi)}</span>
          </div>
          <input
            type="range"
            min={dpiMin}
            max={dpiMax}
            step={dpiStep}
            value={dpi}
            disabled={disabled}
            aria-label={t.mx.dpiAria}
            style={{ "--fill": `${dpiFill}%` } as CSSProperties}
            onChange={(event) => setDpi(Number(event.currentTarget.value))}
            onPointerUp={commitDpi}
            onKeyUp={commitDpi}
          />
          <div className="hub-control-foot">
            <span className="hub-control-hint">{t.mx.dpiRange(dpiMin, dpiMax, dpiStep)}</span>
            <span className="hub-control-hint">{t.mx.autoApplied}</span>
          </div>
          {dpiPresets.length > 0 ? (
            <div className="hub-mx-presets" role="group" aria-label={t.mx.presets}>
              {dpiPresets.map((preset) => (
                <button
                  key={preset}
                  type="button"
                  className={`hub-choice${mouse.dpi === preset ? " is-active" : ""}`}
                  aria-pressed={mouse.dpi === preset}
                  disabled={disabled}
                  onClick={() => {
                    setDpi(preset);
                    if (preset !== mouse.dpi) patch({ dpi: preset }, t.mx.pointerSpeed, t.mx.dpiApplied(preset));
                  }}
                >
                  {preset}
                </button>
              ))}
            </div>
          ) : null}
        </div>}

        {mouse.smartShiftSupported && <div data-feature="smartshift" className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Settings2 size={14} strokeWidth={1.9} aria-hidden="true" />
              {t.mx.smartShift}
            </span>
          </div>
          <div className="hub-mx-segment" role="group" aria-label={t.mx.smartShiftAria}>
            {wheelModes.map((option) => (
              <button
                key={option.value}
                type="button"
                className={`hub-choice${mouse.smartShiftMode === option.value ? " is-active" : ""}`}
                aria-pressed={mouse.smartShiftMode === option.value}
                disabled={disabled || !mouse.smartShiftSupported}
                onClick={() =>
                  patch(
                    { smartShiftMode: option.value },
                    t.mx.smartShift,
                    t.mx.modeApplied(option.label),
                  )
                }
              >
                {option.label}
              </button>
            ))}
          </div>
          <input
            type="range"
            min={0}
            max={thresholdMax}
            step={1}
            value={threshold}
            disabled={disabled || !mouse.smartShiftSupported}
            aria-label={t.mx.thresholdAria}
            style={{ "--fill": `${thresholdFill}%` } as CSSProperties}
            onChange={(event) => setThreshold(clampThreshold(Number(event.currentTarget.value), thresholdMax))}
            onPointerUp={commitThreshold}
            onKeyUp={commitThreshold}
          />
          <div className="hub-control-foot">
            <span className="hub-control-hint">{t.mx.thresholdHint(thresholdMax)}</span>
            <span className="hub-control-hint">{t.mx.autoApplied}</span>
          </div>
        </div>}

        {mouse.hostCount > 0 && <div data-feature="hosts" className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Laptop size={14} strokeWidth={1.9} aria-hidden="true" />
              {t.mx.easySwitch}
            </span>
            <span className="hub-control-value">{t.mx.hostValue(mouse.activeHost)}</span>
          </div>
          <div className="hub-mx-hosts">
            {Array.from({ length: hostCount }, (_, index) => index + 1).map((host) => {
              const active = mouse.activeHost === host;
              return (
                <button
                  key={host}
                  type="button"
                  className={`hub-mx-host${active ? " is-active" : ""}`}
                  aria-pressed={active}
                  disabled={disabled || active}
                  onClick={() => switchHost(host)}
                >
                  <span className="hub-mx-host-num">{host}</span>
                  <span className="hub-mx-host-label">{active ? t.mx.active : t.mx.host}</span>
                </button>
              );
            })}
          </div>
          <span className="hub-control-hint">{t.mx.hostPaired(mouse.activeHost, hostCount)}</span>
        </div>}

        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Info size={14} strokeWidth={1.9} aria-hidden="true" />
              {t.mx.deviceInfo}
            </span>
          </div>
          <div className="hub-mx-info-grid">
            <div className="hub-mx-info-item">
              <small>{t.devices.hidppProtocol}</small>
              <span>{mouse.connection}</span>
            </div>
            <div className="hub-mx-info-item">
              <small>{t.mx.pointerSpeed}</small>
              <span>{t.mx.dpiRange(dpiMin, dpiMax, dpiStep)}</span>
            </div>
          </div>
          <span className="hub-control-hint">{t.mx.pollingNote}</span>
        </div>
      </div>}
    </article>
  );
}

export function MxMousePanel({
  selection,
  editingButtons,
  activeTab,
  controlSnapshot,
  batteryPercent = null,
  notify,
  pointers,
  pointerId,
  selectedName,
}: {
  selection: MapSelection;
  editingButtons: boolean;
  activeTab?: "buttons" | "tracking" | "macros" | "test";
  controlSnapshot: ControlSnapshot;
  batteryPercent?: number | null;
  notify: Notify;
  pointers: PointerState;
  pointerId?: string;
  selectedName?: string | null;
}): ReactNode {
  const t = useHubT();
  const { mice, loading, error, refresh, updated } = pointers;
  const visibleMice = mice?.filter(mouse => pointerId ? mouse.id === pointerId
    : selectedName && pointerModel(mouse.name) === pointerModel(selectedName)) ?? null;
  const detected = isTauriRuntime();
  const count = visibleMice?.length ?? 0;
  const resolvedTab = activeTab ?? (editingButtons ? "buttons" : "tracking");

  return (
    <section className="hub-page is-detail" aria-label={t.mx.title}>
      {error !== null ? (
        <div className="hub-error-strip" role="alert">
          <Mouse size={15} strokeWidth={2} aria-hidden="true" />
          <ul>
            <li>{t.mx.scanFailed(error)}</li>
          </ul>
        </div>
      ) : null}

      {visibleMice === null ? (
        <div className="hub-empty">
          <RefreshCw size={24} strokeWidth={1.8} className="hub-spin" aria-hidden="true" />
          <strong>{t.mx.metaScanning}</strong>
        </div>
      ) : null}

      {visibleMice !== null && count > 0 ? (
        <div className="hub-mx-list">
          {visibleMice.map((mouse) => (
            <MxMouseCard
              key={mouse.id}
              selection={selection}
              activeTab={resolvedTab}
              mouse={mouse}
              controlSnapshot={controlSnapshot}
              batteryPercent={batteryPercent}
              notify={notify}
              onUpdated={updated}
            />
          ))}
        </div>
      ) : null}

      {visibleMice !== null && count === 0 ? (
        <div className="hub-empty">
          <Mouse size={26} strokeWidth={1.6} aria-hidden="true" />
          <strong>{detected ? t.mx.emptyTitle : t.mx.emptyDesktopTitle}</strong>
          <p>{detected ? t.mx.emptyBody : t.mx.emptyBodyPreview}</p>
          <button type="button" className="om-btn is-sm" disabled={loading} onClick={refresh}>
            <RefreshCw
              size={14}
              strokeWidth={2}
              className={loading ? "hub-spin" : undefined}
              aria-hidden="true"
            />
            {t.common.refreshNow}
          </button>
        </div>
      ) : null}
    </section>
  );
}
