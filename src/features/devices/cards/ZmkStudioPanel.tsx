/*
 * ZMK Studio UI panel: transport connect (WebSerial / WebBluetooth),
 * studio unlock status, physical layout + layer selector, KLE-style key deck,
 * behavior/HID-usage key binding editor, and flash save/discard controls.
 *
 * Protocol references:
 * - zmkfirmware/zmk-studio (https://github.com/zmkfirmware/zmk-studio, Apache-2.0)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import { useEffect, useMemo, useState, type CSSProperties, type ReactNode } from "react";
import { describeViaKeycode, viaKeycodePicker, type ViaKey } from "@openmouse/keyboard-protocol/via";
import {
  describeZmkBinding,
  zmkHidUsageFromPageAndId,
  zmkHidUsageToLabel,
  zmkPhysicalLayoutToViaKeys,
  type ZmkBehaviorBinding,
  type ZmkBehaviorDetails,
} from "../../../device/zmk-protobuf";
import { ZmkStudioClient, type ZmkStudioWorkspace } from "../../../device/zmk-studio";
import {
  detectZmkTransports,
  WebBluetoothZmkTransport,
  WebSerialZmkTransport,
} from "../../../device/zmk-transport";
import { displayText, t, tp } from "../../../i18n/index";
import { OptionMenu, Segmented } from "../../../shared/ui";
import type { InterfaceLocale } from "../../settings/interface-preferences";

function boardStyle(width: number, height: number): CSSProperties {
  return {
    "--u": `clamp(30px, calc(100cqw / ${Math.max(1, width)}), 54px)`,
    position: "relative",
    width: `calc(${width} * var(--u))`,
    height: `calc(${height} * var(--u))`,
    marginInline: "auto",
  } as CSSProperties;
}

function keyStyle(key: ViaKey, longLegend: boolean): CSSProperties {
  return {
    position: "absolute",
    left: `calc(${key.x} * var(--u))`,
    top: `calc(${key.y} * var(--u))`,
    width: `calc(${key.w} * var(--u) - 4px)`,
    height: `calc(${key.h} * var(--u) - 4px)`,
    margin: "2px",
    minHeight: 0,
    padding: "2px",
    overflowWrap: "normal",
    lineHeight: 1.1,
    fontSize: `clamp(8px, calc(var(--u) * ${longLegend ? 0.21 : 0.26}), var(--fs-meta))`,
    ...(key.r
      ? {
          transform: `rotate(${key.r}deg)`,
          transformOrigin: `calc(${key.rx - key.x} * var(--u)) calc(${key.ry - key.y} * var(--u))`,
        }
      : {}),
  };
}

export function ZmkStudioPanel({
  client: externalClient,
  locale = "en",
}: {
  client?: ZmkStudioClient;
  locale?: InterfaceLocale;
}): ReactNode {
  const [client, setClient] = useState<ZmkStudioClient | null>(externalClient ?? null);
  const [workspace, setWorkspace] = useState<ZmkStudioWorkspace | null>(null);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [layerIdx, setLayerIdx] = useState(0);
  const [selectedPos, setSelectedPos] = useState<number | null>(null);
  const [draftBehaviorId, setDraftBehaviorId] = useState<number | null>(null);
  const [draftParam1, setDraftParam1] = useState<number>(0);
  const [draftParam2, setDraftParam2] = useState<number>(0);

  const transports = useMemo(() => detectZmkTransports(), []);

  const refresh = async (target: ZmkStudioClient): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const next = await target.loadWorkspace();
      setWorkspace(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  useEffect(() => {
    if (externalClient) {
      setClient(externalClient);
      void refresh(externalClient);
    }
  }, [externalClient]);

  useEffect(() => {
    if (!client) return;
    const unsub = client.onNotification((note) => {
      if (note.subsystem === "core" && note.kind === "lockStateChanged") {
        void refresh(client);
      } else if (note.subsystem === "keymap" && note.kind === "unsavedChangesStatusChanged") {
        setWorkspace((prev) => (prev ? { ...prev, hasUnsavedChanges: note.hasUnsavedChanges } : prev));
      }
    });
    return unsub;
  }, [client]);

  const behaviorMap = useMemo(() => {
    const map = new Map<number, ZmkBehaviorDetails>();
    for (const b of workspace?.behaviors ?? []) {
      map.set(b.id, b);
    }
    return map;
  }, [workspace?.behaviors]);

  const basicKeys = useMemo(
    () =>
      viaKeycodePicker(12, 0)
        .filter((g) => g.id === "letters" || g.id === "numbers" || g.id === "symbols" || g.id === "navigation" || g.id === "modifiers" || g.id === "function")
        .flatMap((g) => g.keycodes)
        .filter((code) => code > 0 && code <= 0xff),
    [],
  );

  const activeLayout = workspace?.physicalLayouts.layouts[workspace.physicalLayouts.activeLayoutIndex] ?? null;
  const geometry = useMemo(
    () => (activeLayout ? zmkPhysicalLayoutToViaKeys(activeLayout) : null),
    [activeLayout],
  );

  const activeLayer = workspace?.keymap.layers[Math.min(layerIdx, Math.max(0, (workspace?.keymap.layers.length ?? 1) - 1))] ?? null;
  const selectedBinding: ZmkBehaviorBinding | null =
    selectedPos !== null && activeLayer ? activeLayer.bindings[selectedPos] ?? null : null;

  useEffect(() => {
    if (!selectedBinding) return;
    setDraftBehaviorId(selectedBinding.behaviorId);
    setDraftParam1(selectedBinding.param1);
    setDraftParam2(selectedBinding.param2);
  }, [selectedPos, layerIdx, selectedBinding]);

  const connectSerial = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const transport = await WebSerialZmkTransport.requestPort();
      const next = new ZmkStudioClient(transport);
      setClient(next);
      await refresh(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setBusy(false);
    }
  };

  const connectBluetooth = async (): Promise<void> => {
    setBusy(true);
    setError(null);
    try {
      const transport = await WebBluetoothZmkTransport.requestDevice();
      const next = new ZmkStudioClient(transport);
      setClient(next);
      await refresh(next);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setBusy(false);
    }
  };

  const disconnect = async (): Promise<void> => {
    if (!client) return;
    setBusy(true);
    try {
      await client.close();
    } finally {
      setClient(null);
      setWorkspace(null);
      setSelectedPos(null);
      setBusy(false);
    }
  };

  const applyBinding = async (): Promise<void> => {
    if (!client || !activeLayer || selectedPos === null || draftBehaviorId === null) return;
    setBusy(true);
    setError(null);
    try {
      const nextBinding: ZmkBehaviorBinding = {
        behaviorId: draftBehaviorId,
        param1: draftParam1 >>> 0,
        param2: draftParam2 >>> 0,
      };
      await client.setLayerBinding(activeLayer.id, selectedPos, nextBinding);
      setWorkspace((prev) => {
        if (!prev) return prev;
        return {
          ...prev,
          hasUnsavedChanges: true,
          keymap: {
            ...prev.keymap,
            layers: prev.keymap.layers.map((layer) =>
              layer.id === activeLayer.id
                ? {
                    ...layer,
                    bindings: layer.bindings.map((b, idx) => (idx === selectedPos ? nextBinding : b)),
                  }
                : layer,
            ),
          },
        };
      });
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const saveToFlash = async (): Promise<void> => {
    if (!client) return;
    setBusy(true);
    setError(null);
    try {
      await client.saveChanges();
      setWorkspace((prev) => (prev ? { ...prev, hasUnsavedChanges: false } : prev));
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
    } finally {
      setBusy(false);
    }
  };

  const discardChanges = async (): Promise<void> => {
    if (!client) return;
    setBusy(true);
    setError(null);
    try {
      await client.discardChanges();
      await refresh(client);
    } catch (err) {
      setError(err instanceof Error ? err.message : String(err));
      setBusy(false);
    }
  };

  const editedBehavior = draftBehaviorId !== null ? behaviorMap.get(draftBehaviorId) ?? null : null;
  const p1Type = editedBehavior?.metadata[0]?.param1[0]?.valueType;
  const p2Type = editedBehavior?.metadata[0]?.param2[0]?.valueType;

  return (
    <section className="keyboard-panel" data-workspace-host>
      {error ? (
        <output className="keyboard-status" role="alert" style={{ color: "var(--bad)" }}>
          {displayText(locale, error)}
        </output>
      ) : null}

      {!client || !workspace ? (
        <article className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{t(locale, "kb.zmkTitle")}</h2>
              <small className="setting-note">
                {t(locale, "kb.zmkConnectNote")}
              </small>
            </div>
          </div>
          {!transports.tauriSerial ? (
            <p className="setting-note">
              {t(locale, "kb.zmkWebTransportNote")}
            </p>
          ) : null}
          <div className="keyboard-selection-actions">
            <button
              type="button"
              className="om-btn is-primary is-sm"
              disabled={busy || !transports.webSerial}
              onClick={() => void connectSerial()}
            >
              {t(locale, "kb.zmkConnectSerial")}
            </button>
            <button
              type="button"
              className="om-btn is-sm"
              disabled={busy || !transports.webBluetooth}
              onClick={() => void connectBluetooth()}
            >
              {t(locale, "kb.zmkConnectBle")}
            </button>
          </div>
        </article>
      ) : (
        <>
          <article className="setting-card keyboard-identity-card keyboard-workspace-card is-wide">
            <div className="setting-heading">
              <div>
                <h2>{workspace.deviceInfo.name || t(locale, "kb.zmkDefaultName")}</h2>
                <small className="setting-note">
                  {tp(locale, "kb.zmkIdentityMeta", {
                    transport: displayText(locale, client.transport.label),
                    serial: workspace.deviceInfo.serialNumberHex || t(locale, "kb.notReported"),
                  })}
                </small>
              </div>
              <div className="keyboard-selection-actions">
                <span className="keyboard-selection-count">
                  {t(locale, workspace.lockState === "unlocked" ? "kb.vialUnlocked" : "kb.vialLocked")}
                </span>
                <button type="button" className="om-btn is-sm" disabled={busy} onClick={() => void refresh(client)}>
                  {t(locale, "kb.zmkRefresh")}
                </button>
                {workspace.lockState === "unlocked" ? (
                  <button
                    type="button"
                    className="om-btn is-sm"
                    disabled={busy}
                    onClick={() => void client.lock().then(() => refresh(client))}
                  >
                    {t(locale, "kb.zmkLock")}
                  </button>
                ) : null}
                <button type="button" className="om-btn is-ghost is-sm" disabled={busy} onClick={() => void disconnect()}>
                  {t(locale, "kb.zmkDisconnect")}
                </button>
              </div>
            </div>

            {workspace.lockState === "locked" ? (
              <p className="setting-note">
                {t(locale, "kb.zmkLockedPrompt")}
              </p>
            ) : null}

            {workspace.hasUnsavedChanges ? (
              <div className="keyboard-selection-actions">
                <span className="setting-note">{t(locale, "kb.zmkUnsavedChanges")}</span>
                <button type="button" className="om-btn is-primary is-sm" disabled={busy} onClick={() => void saveToFlash()}>
                  {t(locale, "kb.zmkSaveFlash")}
                </button>
                <button type="button" className="om-btn is-sm" disabled={busy} onClick={() => void discardChanges()}>
                  {t(locale, "kb.zmkDiscard")}
                </button>
              </div>
            ) : null}
          </article>

          {workspace.lockState === "unlocked" && geometry && activeLayer ? (
            <article className="setting-card keyboard-workspace-card is-wide">
              <div className="setting-heading">
                <div>
                  <h2>{t(locale, "kb.zmkKeymapTitle")}</h2>
                  <small className="setting-note">
                    {activeLayout
                      ? tp(locale, "kb.zmkPhysicalLayoutValue", { name: activeLayout.name })
                      : t(locale, "kb.zmkSelectKeyPrompt")}
                  </small>
                </div>
              </div>

              {workspace.physicalLayouts.layouts.length > 1 ? (
                <OptionMenu
                  ariaLabel={t(locale, "kb.zmkPhysicalLayoutAria")}
                  value={workspace.physicalLayouts.activeLayoutIndex}
                  disabled={busy}
                  options={workspace.physicalLayouts.layouts.map((l, idx) => ({
                    value: idx,
                    label: l.name || tp(locale, "kb.zmkLayoutN", { n: idx + 1 }),
                  }))}
                  onChange={(idx) => {
                    setBusy(true);
                    void client
                      .setActivePhysicalLayout(idx)
                      .then((keymap) =>
                        setWorkspace((prev) =>
                          prev
                            ? {
                                ...prev,
                                physicalLayouts: { ...prev.physicalLayouts, activeLayoutIndex: idx },
                                keymap,
                              }
                            : prev,
                        ),
                      )
                      .catch((err) => setError(err instanceof Error ? err.message : String(err)))
                      .finally(() => setBusy(false));
                  }}
                />
              ) : null}

              {workspace.keymap.layers.length > 1 ? (
                <Segmented
                  ariaLabel={t(locale, "kb.zmkLayerAria")}
                  value={layerIdx}
                  disabled={busy}
                  options={workspace.keymap.layers.map((layer, idx) => ({
                    value: idx,
                    label: layer.name || tp(locale, "kb.zmkLayerN", { n: idx }),
                  }))}
                  onChange={(next) => {
                    setLayerIdx(next);
                    setSelectedPos(null);
                  }}
                />
              ) : null}

              <div className="keyboard-key-deck" style={{ containerType: "inline-size" } as CSSProperties}>
                <div className="keyboard-matrix">
                  <div style={boardStyle(geometry.width, geometry.height)}>
                    {geometry.keys.map((key, idx) => {
                      const binding = activeLayer.bindings[idx];
                      const described = binding ? describeZmkBinding(binding, behaviorMap) : { label: "—", title: "" };
                      const on = selectedPos === idx;
                      return (
                        <button
                          key={idx}
                          type="button"
                          style={keyStyle(key, described.label.length > 5)}
                          className={`keyboard-key${on ? " is-selected" : ""}`}
                          aria-pressed={on}
                          disabled={busy}
                          title={described.title}
                          onClick={() => setSelectedPos(idx)}
                        >
                          {described.label}
                        </button>
                      );
                    })}
                  </div>
                </div>
              </div>

              {selectedPos !== null && selectedBinding && draftBehaviorId !== null ? (
                <div className="keyboard-trigger-editor">
                  <div className="keyboard-editor-heading">
                    <div>
                      <h3>
                        {tp(locale, "kb.zmkKeyPosition", {
                          pos: selectedPos,
                          layer: activeLayer.name || tp(locale, "kb.zmkLayerN", { n: layerIdx }),
                        })}
                      </h3>
                      <p>{tp(locale, "kb.zmkCurrentBinding", { binding: describeZmkBinding(selectedBinding, behaviorMap).title })}</p>
                    </div>
                  </div>

                  <div className="keyboard-field">
                    <span>{t(locale, "kb.zmkBehavior")}</span>
                    <OptionMenu
                      ariaLabel={t(locale, "kb.zmkBehaviorAria")}
                      value={draftBehaviorId}
                      disabled={busy}
                      options={workspace.behaviors.map((b) => ({
                        value: b.id,
                        label: b.displayName || tp(locale, "kb.zmkBehaviorN", { id: b.id }),
                      }))}
                      onChange={(nextId) => {
                        setDraftBehaviorId(nextId);
                        setDraftParam1(0);
                        setDraftParam2(0);
                      }}
                    />
                  </div>

                  {p1Type?.kind === "hidUsage" || p2Type?.kind === "hidUsage" ? (
                    <div className="keyboard-field">
                      <span>{t(locale, p1Type?.kind === "hidUsage" ? "kb.zmkHidUsage" : "kb.zmkTapHidUsage")}</span>
                      <div className="keyboard-selection-actions">
                        {basicKeys.slice(0, 48).map((code) => {
                          const usage = zmkHidUsageFromPageAndId(0x07, code);
                          const isP1 = p1Type?.kind === "hidUsage";
                          const active = (isP1 ? draftParam1 : draftParam2) === usage;
                          return (
                            <button
                              key={code}
                              type="button"
                              className={`om-btn is-sm${active ? " is-primary" : ""}`}
                              disabled={busy}
                              onClick={() => (isP1 ? setDraftParam1(usage) : setDraftParam2(usage))}
                            >
                              {describeViaKeycode(code, 12).label}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                  ) : null}

                  {p1Type?.kind === "layerId" ? (
                    <div className="keyboard-field">
                      <span>{t(locale, "kb.zmkTargetLayer")}</span>
                      <OptionMenu
                        ariaLabel={t(locale, "kb.zmkTargetLayerAria")}
                        value={draftParam1}
                        disabled={busy}
                        options={workspace.keymap.layers.map((l) => ({
                          value: l.id,
                          label: l.name || tp(locale, "kb.zmkLayerN", { n: l.id }),
                        }))}
                        onChange={setDraftParam1}
                      />
                    </div>
                  ) : null}

                  <div className="keyboard-inline-form">
                    <label className="keyboard-field">
                      <span>{t(locale, "kb.zmkParam1")}</span>
                      <input
                        type="number"
                        value={draftParam1}
                        disabled={busy}
                        onInput={(e) => setDraftParam1(Number.parseInt(e.currentTarget.value, 10) || 0)}
                      />
                    </label>
                    <label className="keyboard-field">
                      <span>{t(locale, "kb.zmkParam2")}</span>
                      <input
                        type="number"
                        value={draftParam2}
                        disabled={busy}
                        onInput={(e) => setDraftParam2(Number.parseInt(e.currentTarget.value, 10) || 0)}
                      />
                    </label>
                    <span className="setting-note">
                      {p1Type?.kind === "hidUsage" ? zmkHidUsageToLabel(draftParam1).title : ""}
                    </span>
                    <button type="button" className="om-btn is-primary is-sm" disabled={busy} onClick={() => void applyBinding()}>
                      {t(locale, "kb.zmkApplyBinding")}
                    </button>
                  </div>
                </div>
              ) : (
                <p className="keyboard-empty">{t(locale, "kb.zmkSelectKeyHint")}</p>
              )}
            </article>
          ) : null}
        </>
      )}
    </section>
  );
}
