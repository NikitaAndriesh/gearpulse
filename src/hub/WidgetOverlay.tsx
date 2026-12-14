// Frameless floating battery widget. The Rust side opens a small transparent
// always-on-top window whose URL ends in `#widget`; `src/main.tsx` renders this
// component there instead of the hub. The whole pill is a Tauri drag region so
// it can be parked anywhere on the desktop, and it follows the same
// `hub-snapshot` event the hub window uses.

import { BatteryCharging, Headphones, Mouse } from "lucide-react";
import { useEffect, useMemo, useState, type ReactNode } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import {
  emptySnapshot,
  errorMessage,
  getHubSnapshot,
  mergeWirelessDevices,
  subscribeHubSnapshot,
} from "./api";
import { useHubT } from "./i18n";
import type { HubSnapshot, UnifiedWirelessDevice } from "./types";

function percentText(device: UnifiedWirelessDevice | undefined): string {
  if (!device || device.percent === null) return "—";
  return `${device.percent}%`;
}

export function WidgetOverlay(): ReactNode {
  const t = useHubT();
  const [snapshot, setSnapshot] = useState<HubSnapshot>(() => emptySnapshot());

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void subscribeHubSnapshot((next) => {
      if (!disposed) setSnapshot(next);
    })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch((error: unknown) => {
        if (!disposed) console.warn("Widget snapshot subscription failed:", errorMessage(error));
      });
    void getHubSnapshot()
      .then((next) => {
        if (!disposed) setSnapshot(next);
      })
      .catch((error: unknown) => {
        if (!disposed) console.warn("Widget snapshot read failed:", errorMessage(error));
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, []);

  const devices = useMemo(() => mergeWirelessDevices(snapshot), [snapshot]);
  const headset = devices.find((device) => device.kind.toLowerCase() === "headset");
  const mouse = devices.find((device) => device.kind.toLowerCase() === "mouse");
  const empty = headset === undefined && mouse === undefined;
  const text = empty
    ? t.widget.empty
    : `${t.widget.headset} ${percentText(headset)} · ${t.widget.mouse} ${percentText(mouse)}`;

  return (
    <div
      className={`hub-widget${empty ? " is-empty" : ""}`}
      data-tauri-drag-region
      role="status"
      aria-label={t.widget.aria(text)}
      title={text}
    >
      {empty ? (
        <span className="hub-widget-empty">{t.widget.empty}</span>
      ) : (
        <>
          <span className="hub-widget-group" data-tauri-drag-region>
            {headset?.charging ? (
              <BatteryCharging className="hub-widget-icon" size={15} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Headphones className="hub-widget-icon" size={15} strokeWidth={1.9} aria-hidden="true" />
            )}
            <span className="hub-widget-value">{percentText(headset)}</span>
          </span>
          <span className="hub-widget-sep" aria-hidden="true" />
          <span className="hub-widget-group" data-tauri-drag-region>
            {mouse?.charging ? (
              <BatteryCharging className="hub-widget-icon" size={15} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Mouse className="hub-widget-icon" size={15} strokeWidth={1.9} aria-hidden="true" />
            )}
            <span className="hub-widget-value">{percentText(mouse)}</span>
          </span>
        </>
      )}
    </div>
  );
}
