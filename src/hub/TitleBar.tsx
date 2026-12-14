// Monolithic 38px frameless titlebar seamlessly merged into the GearPulse shell.
// Dragging and double-click maximize are handled natively through Tauri's window API;
// outside Tauri (browser preview) every window action degrades safely to a no-op.

import { Activity, PictureInPicture2, RefreshCw, Settings } from "lucide-react";
import { useCallback, useEffect, useState, type MouseEvent, type ReactNode } from "react";
import { getCurrentWindow } from "@tauri-apps/api/window";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "./api";
import { useHubT } from "./i18n";

export interface TitleBarProps {
  onlineCount: number;
  totalCount: number;
  lowestPercent: number | null;
  loading: boolean;
  refreshing: boolean;
  widgetVisible: boolean;
  widgetBusy: boolean;
  onRefresh: () => void;
  onSettings: () => void;
  settingsOpen: boolean;
  onToggleWidget: () => void;
}

function MinimizeGlyph(): ReactNode {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
      <path d="M1 5.5H9" stroke="currentColor" strokeWidth="1.15" strokeLinecap="round" />
    </svg>
  );
}

function MaximizeGlyph(): ReactNode {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
      <rect
        x="1.25"
        y="1.25"
        width="7.5"
        height="7.5"
        rx="1.2"
        stroke="currentColor"
        strokeWidth="1.15"
      />
    </svg>
  );
}

function RestoreGlyph(): ReactNode {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
      <path
        d="M3.25 3.25V1.85C3.25 1.52 3.52 1.25 3.85 1.25H8.15C8.48 1.25 8.75 1.52 8.75 1.85V6.15C8.75 6.48 8.48 6.75 8.15 6.75H6.75"
        stroke="currentColor"
        strokeWidth="1.1"
        strokeLinecap="round"
      />
      <rect
        x="1.25"
        y="3.25"
        width="5.5"
        height="5.5"
        rx="1"
        stroke="currentColor"
        strokeWidth="1.1"
      />
    </svg>
  );
}

function CloseGlyph(): ReactNode {
  return (
    <svg width="10" height="10" viewBox="0 0 10 10" fill="none" aria-hidden="true">
      <path
        d="M1.75 1.75L8.25 8.25M8.25 1.75L1.75 8.25"
        stroke="currentColor"
        strokeWidth="1.2"
        strokeLinecap="round"
      />
    </svg>
  );
}

export function TitleBar({
  onlineCount,
  totalCount,
  lowestPercent,
  loading,
  refreshing,
  widgetVisible,
  widgetBusy,
  onRefresh,
  onSettings,
  settingsOpen,
  onToggleWidget,
}: TitleBarProps): ReactNode {
  const t = useHubT();
  const [maximized, setMaximized] = useState(false);

  useEffect(() => {
    if (!isTauriRuntime()) return;
    let alive = true;
    let unlisten: UnlistenFn | null = null;
    const win = getCurrentWindow();

    const syncMaximized = (): void => {
      void win
        .isMaximized()
        .then((next) => {
          if (alive) setMaximized(next);
        })
        .catch(() => {});
    };

    syncMaximized();
    void win
      .onResized(() => {
        syncMaximized();
      })
      .then((off) => {
        if (alive) unlisten = off;
        else off();
      })
      .catch(() => {});

    return () => {
      alive = false;
      unlisten?.();
    };
  }, []);

  const handleMinimize = useCallback((): void => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow()
      .minimize()
      .catch(() => {});
  }, []);

  const handleToggleMaximize = useCallback((): void => {
    if (!isTauriRuntime()) return;
    const win = getCurrentWindow();
    void win
      .toggleMaximize()
      .then(() => win.isMaximized())
      .then((next) => setMaximized(next))
      .catch(() => {});
  }, []);

  const handleClose = useCallback((): void => {
    if (!isTauriRuntime()) return;
    void getCurrentWindow()
      .close()
      .catch(() => {});
  }, []);

  const handleDoubleClick = useCallback(
    (event: MouseEvent<HTMLElement>): void => {
      if ((event.target as HTMLElement | null)?.closest("button")) return;
      handleToggleMaximize();
    },
    [handleToggleMaximize],
  );

  const hasLowBattery = lowestPercent !== null && lowestPercent <= 20;
  const statusTone =
    onlineCount === 0 ? "is-idle" : hasLowBattery ? "is-warn" : "is-online";
  const statusText =
    loading && totalCount === 0
      ? t.titlebar.scanningStatus
      : onlineCount > 0
        ? t.titlebar.onlineCount(onlineCount)
        : t.titlebar.offlineStatus;

  return (
    <header
      className="hub-titlebar"
      data-tauri-drag-region
      onDblClick={handleDoubleClick}
    >
      <div className="hub-titlebar-brand" data-tauri-drag-region>
        <span className="hub-titlebar-mark" aria-hidden="true" data-tauri-drag-region>
          <Activity size={13} strokeWidth={2.3} />
        </span>
        <span className="hub-titlebar-wordmark" data-tauri-drag-region>
          {t.app.name}
        </span>
      </div>

      <div className="hub-titlebar-drag" data-tauri-drag-region />

      <div className="hub-titlebar-right">
        <div
          className={`hub-titlebar-status ${statusTone}`}
          data-tauri-drag-region
        >
          <span className="hub-titlebar-dot" aria-hidden="true" />
          <span className="hub-titlebar-status-text">{statusText}</span>
          {hasLowBattery ? (
            <span className="hub-titlebar-low">{t.titlebar.lowBattery(lowestPercent)}</span>
          ) : null}
        </div>

        <div className="hub-titlebar-actions">
          <button
            type="button"
            className="hub-titlebar-action"
            aria-label={t.common.refresh}
            title={t.common.refresh}
            disabled={refreshing}
            onClick={onRefresh}
          >
            <RefreshCw
              size={14}
              strokeWidth={2}
              className={refreshing ? "hub-spin" : undefined}
              aria-hidden="true"
            />
          </button>
          <button
            type="button"
            className={`hub-titlebar-action${widgetVisible ? " is-active" : ""}`}
            aria-pressed={widgetVisible}
            aria-label={widgetVisible ? t.nav.widgetHide : t.nav.widgetShow}
            title={widgetVisible ? t.nav.widgetHide : t.nav.widgetShow}
            disabled={widgetBusy}
            onClick={onToggleWidget}
          >
            <PictureInPicture2 size={14} strokeWidth={2} aria-hidden="true" />
          </button>
          <button type="button" className={"hub-titlebar-action" + (settingsOpen ? " is-active" : "")}
            title={t.dock.settings} aria-label={t.dock.settings} aria-pressed={settingsOpen} onClick={onSettings}>
            <Settings size={15} strokeWidth={2} aria-hidden="true" />
          </button>
        </div>

        <span className="hub-titlebar-sep" aria-hidden="true" />

        <div className="hub-win-controls" role="group" aria-label="Window controls">
          <button
            type="button"
            className="hub-win-btn"
            aria-label={t.titlebar.minimize}
            title={t.titlebar.minimize}
            onClick={handleMinimize}
          >
            <MinimizeGlyph />
          </button>
          <button
            type="button"
            className="hub-win-btn"
            aria-label={maximized ? t.titlebar.restore : t.titlebar.maximize}
            title={maximized ? t.titlebar.restore : t.titlebar.maximize}
            onClick={handleToggleMaximize}
          >
            {maximized ? <RestoreGlyph /> : <MaximizeGlyph />}
          </button>
          <button
            type="button"
            className="hub-win-btn is-close"
            aria-label={t.titlebar.close}
            title={t.titlebar.close}
            onClick={handleClose}
          >
            <CloseGlyph />
          </button>
        </div>
      </div>
    </header>
  );
}
