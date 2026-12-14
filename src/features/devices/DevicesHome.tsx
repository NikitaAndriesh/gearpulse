import { t, tp } from "../../i18n/index";
import {
  EyeOff,
  Gamepad2,
  Headphones,
  Keyboard,
  Mouse,
  Plus,
  RefreshCw,
  Usb,
} from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as control from "../../device/controller";
import type { ControlSnapshot, UnrecognizedDevice } from "../../device/types";
import type { UnrecognizedDeviceKind } from "../../device/unrecognized-devices";
import { scanGamepads } from "../../gamepad/api";
import type { GamepadInfo } from "../../gamepad/types";
import { hubLocaleFromInterface, hubMessages } from "../../hub/i18n";
import { isHubManagedUnrecognizedDevice, useHubManagedContext } from "./hub-managed";
import { getHubDevPreview } from "./hub-dev-preview";
import "./devices-home.css";

const ZmkStudioPanel = lazy(() =>
  import("./cards/ZmkStudioPanel").then(({ ZmkStudioPanel }) => ({ default: ZmkStudioPanel })));

function useConnect(
  snapshot: ControlSnapshot,
  onConnected?: () => void,
): { busy: boolean; disabled: boolean; run: () => void } {
  const [busy, setBusy] = useState(false);
  return {
    busy,
    disabled: busy || snapshot.connectDisabled,
    run: () => {
      if (busy) return;
      setBusy(true);
      void control
        .connect()
        .then((connected) => {
          if (connected) onConnected?.();
        })
        .finally(() => setBusy(false));
    },
  };
}

function formatVidPid(vendorId: number, productId: number): string {
  const v = vendorId.toString(16).toUpperCase().padStart(4, "0");
  const p = productId.toString(16).toUpperCase().padStart(4, "0");
  return `0x${v}:0x${p}`;
}

function kindLabel(locale: ControlSnapshot["preferences"]["locale"], kind: UnrecognizedDeviceKind): string {
  if (kind === "mouse") return t(locale, "unrec.mouse");
  if (kind === "keyboard") return t(locale, "unrec.keyboard");
  return t(locale, "unrec.headset");
}

function UnrecognizedDevicesSection({
  snapshot,
  devices,
}: {
  snapshot: ControlSnapshot;
  devices: readonly UnrecognizedDevice[];
}): ReactNode {
  const locale = snapshot.preferences.locale;
  const [showIgnored, setShowIgnored] = useState(false);

  const active = devices.filter((entry) => entry.classification !== "ignore");
  const ignored = devices.filter((entry) => entry.classification === "ignore");
  if (active.length === 0 && ignored.length === 0) return null;

  const visible = showIgnored ? [...active, ...ignored] : active;

  return (
    <section className="om-unrec" aria-labelledby="om-unrec-title">
      <header className="om-unrec-head">
        <h2 id="om-unrec-title" className="om-unrec-title">{t(locale, "unrec.title")}</h2>
        {ignored.length > 0 ? (
          <button
            type="button"
            className="om-unrec-toggle"
            onClick={() => setShowIgnored((current) => !current)}
          >
            {showIgnored
              ? t(locale, "unrec.hideIgnored")
              : `${t(locale, "unrec.showIgnored")} (${tp(locale, "unrec.ignoredCount", { n: ignored.length })})`}
          </button>
        ) : null}
      </header>

      {visible.length > 0 ? (
        <ul className="om-unrec-list">
          {visible.map((entry) => {
            const classified = entry.classification === "mouse"
              || entry.classification === "keyboard"
              || entry.classification === "headset";
            const isIgnored = entry.classification === "ignore";
            return (
              <li key={entry.key} className={`om-unrec-row${isIgnored ? " is-ignored" : ""}`}>
                <div className="om-unrec-info">
                  <div className="om-unrec-name-line">
                    <span className="om-unrec-name">{entry.name}</span>
                    <span className="om-unrec-ids">{formatVidPid(entry.vendorId, entry.productId)}</span>
                    {classified && entry.classification ? (
                      <span className="om-badge">{kindLabel(locale, entry.classification as UnrecognizedDeviceKind)}</span>
                    ) : null}
                  </div>
                  {classified && entry.classification ? (
                    <span className="om-unrec-note">
                      {tp(locale, "unrec.notedEmpty", { kind: kindLabel(locale, entry.classification as UnrecognizedDeviceKind) })}
                    </span>
                  ) : null}
                </div>
                <div className="om-unrec-actions">
                  {entry.classification === null ? (
                    <>
                      <button
                        type="button"
                        className="om-unrec-pill"
                        onClick={() => control.setUnrecognizedDeviceChoice(entry.key, "mouse")}
                      >
                        <Mouse size={13} strokeWidth={1.9} aria-hidden="true" />
                        {t(locale, "unrec.mouse")}
                      </button>
                      <button
                        type="button"
                        className="om-unrec-pill"
                        onClick={() => control.setUnrecognizedDeviceChoice(entry.key, "keyboard")}
                      >
                        <Keyboard size={13} strokeWidth={1.9} aria-hidden="true" />
                        {t(locale, "unrec.keyboard")}
                      </button>
                      <button
                        type="button"
                        className="om-unrec-pill"
                        onClick={() => control.setUnrecognizedDeviceChoice(entry.key, "headset")}
                      >
                        <Headphones size={13} strokeWidth={1.9} aria-hidden="true" />
                        {t(locale, "unrec.headset")}
                      </button>
                      <button
                        type="button"
                        className="om-unrec-pill is-ignore"
                        onClick={() => control.setUnrecognizedDeviceChoice(entry.key, "ignore")}
                      >
                        <EyeOff size={13} strokeWidth={1.9} aria-hidden="true" />
                        {t(locale, "unrec.ignore")}
                      </button>
                    </>
                  ) : (
                    <button
                      type="button"
                      className="om-unrec-pill"
                      onClick={() => control.setUnrecognizedDeviceChoice(entry.key, null)}
                    >
                      {t(locale, "unrec.reset")}
                    </button>
                  )}
                </div>
              </li>
            );
          })}
        </ul>
      ) : null}
    </section>
  );
}

function ZmkStudioDialog({
  open,
  onClose,
  locale,
}: {
  open: boolean;
  onClose: () => void;
  locale: ControlSnapshot["preferences"]["locale"];
}): ReactNode {
  const dialog = useRef<HTMLDialogElement>(null);

  useEffect(() => {
    const element = dialog.current;
    if (!element) return;
    if (open) {
      if (typeof element.showModal === "function") {
        if (!element.open) element.showModal();
      } else {
        element.setAttribute("open", "");
      }
    } else if (typeof element.close === "function") {
      if (element.open) element.close();
    } else {
      element.removeAttribute("open");
    }
  }, [open]);

  return (
    <dialog
      ref={dialog}
      className="om-zmk-dialog"
      aria-labelledby="om-zmk-dialog-title"
      onClose={onClose}
      onClick={(event) => { if (event.target === dialog.current) onClose(); }}
    >
      <header className="om-dialog-head">
        <h2 id="om-zmk-dialog-title">{t(locale, "kb.zmkTitle")}</h2>
        <button type="button" className="om-icon-btn" onClick={onClose} aria-label={t(locale, "common.close")}>
          ×
        </button>
      </header>
      <div className="om-dialog-body">
        <Suspense fallback={null}>
          <ZmkStudioPanel locale={locale} />
        </Suspense>
      </div>
    </dialog>
  );
}

/** Connect-only workspace screen: pairs a WebHID device and classifies unrecognized hardware. */
export function DevicesHome({
  snapshot,
  onConnected,
}: {
  snapshot: ControlSnapshot;
  onConnected?: () => void;
}): ReactNode {
  const locale = snapshot.preferences.locale;
  const connect = useConnect(snapshot, onConnected);
  const [zmkOpen, setZmkOpen] = useState(false);
  const [gamepads, setGamepads] = useState<GamepadInfo[]>([]);
  const [scanningGamepads, setScanningGamepads] = useState(false);
  const hubT = hubMessages(hubLocaleFromInterface(locale));
  const hubContext = useHubManagedContext();
  const devPreview = import.meta.env.DEV ? getHubDevPreview() : null;
  const rawUnrecognized = devPreview && (snapshot.unrecognizedDevices?.length ?? 0) === 0
    ? devPreview.unrecognizedDevices
    : (snapshot.unrecognizedDevices ?? []);
  const visibleUnrecognized = useMemo(
    () => rawUnrecognized.filter((device) => !isHubManagedUnrecognizedDevice(device, hubContext)),
    [rawUnrecognized, hubContext],
  );

  const refreshGamepads = useCallback(() => {
    if (devPreview) {
      setGamepads(devPreview.gamepads);
      return;
    }
    setScanningGamepads(true);
    void scanGamepads()
      .then((found) => setGamepads(found))
      .catch(() => setGamepads([]))
      .finally(() => setScanningGamepads(false));
  }, [devPreview]);

  useEffect(() => {
    refreshGamepads();
  }, [refreshGamepads]);

  return (
    <div className="om-page om-connect-page">
      <section className="om-connect-card" aria-labelledby="om-connect-title">
        <span className="om-add-icon-well" aria-hidden="true">
          <Usb size={28} strokeWidth={1.7} />
        </span>
        <div className="om-connect-copy">
          <h1 id="om-connect-title" className="om-connect-title">{t(locale, "hw.connect")}</h1>
          <p className="om-connect-body">{t(locale, "empty.body")}</p>
        </div>
        <button
          type="button"
          className="om-btn is-primary om-connect-cta"
          disabled={connect.disabled}
          onClick={connect.run}
        >
          <Plus size={18} strokeWidth={2.2} aria-hidden="true" />
          {connect.busy ? t(locale, "conn.connecting") : t(locale, "hw.connect")}
        </button>
        <button
          type="button"
          className="om-btn is-ghost is-sm"
          onClick={() => setZmkOpen(true)}
        >
          <Keyboard size={14} strokeWidth={1.9} aria-hidden="true" />
          {t(locale, "kb.zmkConnectEntry")}
        </button>
      </section>
      <section className="om-unrec" aria-labelledby="om-gamepads-title">
        <header className="om-unrec-head">
          <h2 id="om-gamepads-title" className="om-unrec-title">{hubT.gamepad.connectSectionTitle}</h2>
          <button
            type="button"
            className="om-unrec-toggle"
            style={{ display: "inline-flex", alignItems: "center" }}
            disabled={scanningGamepads}
            onClick={refreshGamepads}
          >
            <RefreshCw size={12} strokeWidth={2} aria-hidden="true" style={{ marginRight: 5 }} />
            {hubT.common.refresh}
          </button>
        </header>
        <p className="om-unrec-note">{hubT.gamepad.connectSectionBody}</p>
        {gamepads.length > 0 ? (
          <ul className="om-unrec-list">
            {gamepads.map((gp) => (
              <li key={gp.id} className="om-unrec-row">
                <div className="om-unrec-info">
                  <div className="om-unrec-name-line">
                    <span className="om-unrec-name">{gp.name}</span>
                    <span className="om-unrec-ids">{formatVidPid(gp.vendorId, gp.productId)}</span>
                    <span className="om-badge">{gp.via}</span>
                  </div>
                </div>
                <div className="om-unrec-actions">
                  <button
                    type="button"
                    className="om-unrec-pill"
                    onClick={() =>
                      window.dispatchEvent(new CustomEvent("gearpulse:open-gamepad", { detail: gp }))
                    }
                  >
                    <Gamepad2 size={13} strokeWidth={1.9} aria-hidden="true" />
                    {hubT.gamepad.connectOpen}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        ) : (
          <p className="om-unrec-note">{hubT.gamepad.connectEmpty}</p>
        )}
      </section>
      <UnrecognizedDevicesSection snapshot={snapshot} devices={visibleUnrecognized} />
      {zmkOpen ? <ZmkStudioDialog open onClose={() => setZmkOpen(false)} locale={locale} /> : null}
    </div>
  );
}
