import {
  Activity,
  ChevronUp,
  Gamepad2,
  Headphones,
  Keyboard,
  Layers,
  Minimize2,
  Monitor,
  Mouse,
  MousePointerClick,
  Moon,
  Sun,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useState, type ReactNode } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  clampPercent,
  emptySnapshot,
  errorMessage,
  getHubSnapshot,
  mergeWirelessDevices,
  subscribeHubSnapshot,
} from "../hub/api";
import { useHubLocale } from "../hub/i18n";
import type { HubSnapshot, Notify } from "../hub/types";
import { SwitchButton } from "../shared/ui";
import {
  DEFAULT_TASKBAR_WIDGET_SETTINGS,
  getTaskbarWidgetSettings,
  subscribeTaskbarWidgetSettings,
  updateTaskbarWidgetSettings,
  type TaskbarWidgetSettings,
  type TaskbarWidgetSettingsPatch,
} from "./widgetApi";
import { widgetCopy } from "./widgetI18n";
import "./widget.css";

interface PreviewItem {
  key: string;
  kind: string;
  percent: number;
  charging: boolean;
  low: boolean;
}

const SAMPLE_PREVIEW_ITEMS: readonly PreviewItem[] = [
  { key: "sample-headset", kind: "headset", percent: 84, charging: false, low: false },
  { key: "sample-mouse", kind: "mouse", percent: 18, charging: false, low: true },
];

function PreviewGlyph({ kind, size }: { kind: string; size: number }): ReactNode {
  switch (kind.toLowerCase()) {
    case "headset":
      return <Headphones size={size} strokeWidth={1.9} aria-hidden="true" />;
    case "mouse":
      return <Mouse size={size} strokeWidth={1.9} aria-hidden="true" />;
    case "keyboard":
      return <Keyboard size={size} strokeWidth={1.9} aria-hidden="true" />;
    case "controller":
      return <Gamepad2 size={size} strokeWidth={1.9} aria-hidden="true" />;
    default:
      return <Activity size={size} strokeWidth={1.9} aria-hidden="true" />;
  }
}

export function TaskbarWidgetSettingsCard({ notify }: { notify: Notify }): ReactNode {
  const locale = useHubLocale();
  const copy = widgetCopy(locale).settingsCard;

  const [settings, setSettings] = useState<TaskbarWidgetSettings>(DEFAULT_TASKBAR_WIDGET_SETTINGS);
  const [snapshot, setSnapshot] = useState<HubSnapshot>(() => emptySnapshot());
  const [busy, setBusy] = useState(false);
  const [previewLight, setPreviewLight] = useState(false);

  useEffect(() => {
    let alive = true;
    let unlistenSettings: UnlistenFn | null = null;
    let unlistenSnapshot: UnlistenFn | null = null;

    void getTaskbarWidgetSettings()
      .then((next) => {
        if (alive) setSettings(next);
      })
      .catch(() => {});

    void getHubSnapshot()
      .then((next) => {
        if (alive) setSnapshot(next);
      })
      .catch(() => {});

    void subscribeTaskbarWidgetSettings((next) => {
      if (alive) setSettings(next);
    }).then((off) => {
      if (alive) unlistenSettings = off;
      else off();
    });

    void subscribeHubSnapshot((next) => {
      if (alive) setSnapshot(next);
    }).then((off) => {
      if (alive) unlistenSnapshot = off;
      else off();
    });

    return () => {
      alive = false;
      unlistenSettings?.();
      unlistenSnapshot?.();
    };
  }, []);

  const applyPatch = useCallback(
    (patch: TaskbarWidgetSettingsPatch): void => {
      if (busy) return;
      const previous = settings;
      const optimistic: TaskbarWidgetSettings = { ...previous, ...patch };
      setSettings(optimistic);
      setBusy(true);
      void updateTaskbarWidgetSettings(patch)
        .then((saved) => {
          setSettings(saved);
          if (patch.taskbarWidgetEnabled !== undefined) {
            notify("success", saved.taskbarWidgetEnabled ? copy.enabledToast : copy.disabledToast);
          }
        })
        .catch((error: unknown) => {
          setSettings(previous);
          notify("error", copy.saveFailed(errorMessage(error)));
        })
        .finally(() => setBusy(false));
    },
    [busy, copy, notify, settings],
  );

  const liveItems = useMemo<PreviewItem[]>(() => {
    return mergeWirelessDevices(snapshot)
      .filter((d) => d.connected && d.percent !== null)
      .slice(0, 4)
      .map((d) => {
        const pct = clampPercent(d.percent);
        return {
          key: d.key,
          kind: d.kind,
          percent: pct,
          charging: d.charging,
          low: pct <= 20 && !d.charging,
        };
      });
  }, [snapshot]);

  const usingSample = liveItems.length === 0;
  const previewItems = usingSample ? SAMPLE_PREVIEW_ITEMS : liveItems;
  const iconSize = settings.taskbarWidgetCompact ? 13 : 15;

  return (
    <section className="om-panel" aria-labelledby="hub-settings-taskbar-widget">
      <header className="om-panel-head hub-panel-head-icon">
        <span className="hub-panel-badge" aria-hidden="true">
          <Monitor size={15} strokeWidth={2} />
        </span>
        <div className="hub-panel-head-text">
          <h2 id="hub-settings-taskbar-widget">{copy.title}</h2>
          <span className="om-meta">{copy.meta}</span>
        </div>
        <span className={`hub-pill ${settings.taskbarWidgetEnabled ? "is-on" : "is-off"}`}>
          <span className="hub-pill-dot" aria-hidden="true" />
          {settings.taskbarWidgetEnabled ? copy.statusOn : copy.statusOff}
        </span>
      </header>

      <div className="om-settings-rows">
        <div className="setting-row">
          <span className="setting-label">
            <span className="setting-title">
              <Monitor size={14} strokeWidth={1.9} aria-hidden="true" />
              {copy.enabled}
            </span>
            <span className="setting-description">{copy.enabledDesc}</span>
          </span>
          <span className="setting-control">
            <SwitchButton
              value={settings.taskbarWidgetEnabled}
              label={copy.enabled}
              disabled={busy}
              onChange={(next) => applyPatch({ taskbarWidgetEnabled: next })}
            />
          </span>
        </div>
      </div>

      <div className="gp-preview-box">
        <div className="gp-preview-head">
          <span className="gp-preview-label">
            {copy.previewLabel}
            {usingSample ? ` · ${copy.previewSample}` : ""}
          </span>
          <button
            type="button"
            className="gp-preview-theme-btn"
            onClick={() => setPreviewLight((v) => !v)}
          >
            {previewLight ? (
              <Moon size={12} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Sun size={12} strokeWidth={2} aria-hidden="true" />
            )}
            <span>{previewLight ? copy.previewDark : copy.previewLight}</span>
          </button>
        </div>

        <div
          className={`gp-preview-taskbar ${previewLight ? "is-light" : "is-dark"}${
            settings.taskbarWidgetEnabled ? "" : " is-hidden"
          }`}
          aria-hidden="true"
        >
          <div
            className={`gp-preview-strip${
              settings.taskbarWidgetBackground ? " is-pill" : ""
            }${settings.taskbarWidgetCompact ? " is-compact" : ""}`}
          >
            {previewItems.map((item) => {
              const tone = item.charging ? "is-charging" : item.low ? "is-low" : "";
              return (
                <span key={item.key} className={`gp-preview-item ${tone}`}>
                  <PreviewGlyph kind={item.kind} size={iconSize} />
                  <span>{`${item.percent}%`}</span>
                </span>
              );
            })}
          </div>
          <span className="gp-preview-tray-chev">
            <ChevronUp size={13} strokeWidth={2} />
          </span>
          <span className="gp-preview-clock">
            <span>13:07</span>
          </span>
        </div>

        {!settings.taskbarWidgetEnabled ? (
          <p className="gp-preview-note">{copy.previewHidden}</p>
        ) : null}
      </div>

      <div className="om-settings-rows">
        <div className="setting-row">
          <span className="setting-label">
            <span className="setting-title">
              <Layers size={14} strokeWidth={1.9} aria-hidden="true" />
              {copy.background}
            </span>
            <span className="setting-description">{copy.backgroundDesc}</span>
          </span>
          <span className="setting-control">
            <SwitchButton
              value={settings.taskbarWidgetBackground}
              label={copy.background}
              disabled={busy}
              onChange={(next) => applyPatch({ taskbarWidgetBackground: next })}
            />
          </span>
        </div>

        <div className="setting-row">
          <span className="setting-label">
            <span className="setting-title">
              <MousePointerClick size={14} strokeWidth={1.9} aria-hidden="true" />
              {copy.flyoutOnHover}
            </span>
            <span className="setting-description">{copy.flyoutOnHoverDesc}</span>
          </span>
          <span className="setting-control">
            <SwitchButton
              value={settings.taskbarWidgetFlyoutOnHover}
              label={copy.flyoutOnHover}
              disabled={busy}
              onChange={(next) => applyPatch({ taskbarWidgetFlyoutOnHover: next })}
            />
          </span>
        </div>

        <div className="setting-row">
          <span className="setting-label">
            <span className="setting-title">
              <Minimize2 size={14} strokeWidth={1.9} aria-hidden="true" />
              {copy.compact}
            </span>
            <span className="setting-description">{copy.compactDesc}</span>
          </span>
          <span className="setting-control">
            <SwitchButton
              value={settings.taskbarWidgetCompact}
              label={copy.compact}
              disabled={busy}
              onChange={(next) => applyPatch({ taskbarWidgetCompact: next })}
            />
          </span>
        </div>
      </div>
    </section>
  );
}
