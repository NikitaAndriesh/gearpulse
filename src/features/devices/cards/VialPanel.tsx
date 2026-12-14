/*
 * Vial UI components: security unlock prompt with matrix key highlight,
 * Tap Dance, Combos, Key Overrides, and Vial Macro editor.
 *
 * Protocol references:
 * - vial-kb/vial-gui (https://github.com/vial-kb/vial-gui, GPL-2.0-or-later)
 * - GearPulse host license: AGPL-3.0-or-later
 */

import { useEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode } from "react";
import {
  describeViaKeycode,
  parseViaMacroExpression,
  viaActiveKeys,
  viaKeycodeFromName,
  viaMacroToExpression,
  type ViaDefinition,
  type ViaKey,
  type ViaMacroAction,
} from "@openmouse/keyboard-protocol/via";
import * as control from "../../../device/controller";
import type { ControlSnapshot } from "../../../device/types";
import {
  decodeVialMacro,
  describeVialKeycode,
  encodeVialMacro,
  VIAL_KEY_OVERRIDE_FLAG,
  VIAL_PROTOCOL_ADVANCED_MACROS,
  VIAL_TAP_DANCE_BASE,
  type VialComboEntry,
  type VialKeyOverrideEntry,
  type VialMatrixCoord,
  type VialTapDanceEntry,
} from "../../../device/vial-protocol";
import { displayText, t, tp } from "../../../i18n/index";
import { OptionMenu, Segmented, SwitchRow } from "../../../shared/ui";
import type { InterfaceLocale } from "../../settings/interface-preferences";

type VialSection = "tapDance" | "combos" | "keyOverrides";

const MOD_BITS: readonly { bit: number; label: string }[] = [
  { bit: 1 << 0, label: "LCtrl" },
  { bit: 1 << 1, label: "LShift" },
  { bit: 1 << 2, label: "LAlt" },
  { bit: 1 << 3, label: "LGui" },
  { bit: 1 << 4, label: "RCtrl" },
  { bit: 1 << 5, label: "RShift" },
  { bit: 1 << 6, label: "RAlt" },
  { bit: 1 << 7, label: "RGui" },
];

const ERROR_COLOR: CSSProperties = { color: "var(--bad)" };

function formatKeycodeHex(code: number): string {
  return `0x${(code & 0xffff).toString(16).toUpperCase().padStart(4, "0")}`;
}

function parseKeycodeInput(text: string): number | null {
  const trimmed = text.trim();
  if (!trimmed) return null;
  const hex = /^(?:0x)?([0-9a-f]{1,4})$/i.exec(trimmed);
  if (hex) return Number.parseInt(hex[1]!, 16);
  const td = /^TD\((\d+)\)$/i.exec(trimmed);
  if (td) {
    const slot = Number.parseInt(td[1]!, 10);
    if (slot >= 0 && slot <= 255) return VIAL_TAP_DANCE_BASE + slot;
  }
  const normalized = /^KC_/i.test(trimmed) ? trimmed.toUpperCase() : `KC_${trimmed.toUpperCase()}`;
  return viaKeycodeFromName(normalized);
}

function UnlockMiniBoard({
  locale,
  definition,
  layoutChoices,
  unlockKeys,
}: {
  locale: InterfaceLocale;
  definition: ViaDefinition;
  layoutChoices: readonly number[];
  unlockKeys: readonly VialMatrixCoord[];
}): ReactNode {
  const keys = useMemo(
    () => viaActiveKeys(definition, layoutChoices).filter((k) => k.row >= 0),
    [definition, layoutChoices],
  );
  const unlockSet = useMemo(
    () => new Set(unlockKeys.map((k) => `${k.row}:${k.col}`)),
    [unlockKeys],
  );
  const style: CSSProperties = {
    "--u": `clamp(16px, calc(100cqw / ${Math.max(1, definition.width)}), 28px)`,
    position: "relative",
    width: `calc(${definition.width} * var(--u))`,
    height: `calc(${definition.height} * var(--u))`,
    marginInline: "auto",
  } as CSSProperties;

  return (
    <div className="keyboard-key-deck" style={{ containerType: "inline-size" } as CSSProperties}>
      <div className="keyboard-matrix">
        <div style={style}>
          {keys.map((key: ViaKey, idx: number) => {
            const highlighted = unlockSet.has(`${key.row}:${key.col}`);
            const kStyle: CSSProperties = {
              position: "absolute",
              left: `calc(${key.x} * var(--u))`,
              top: `calc(${key.y} * var(--u))`,
              width: `calc(${key.w} * var(--u) - 3px)`,
              height: `calc(${key.h} * var(--u) - 3px)`,
              margin: "1.5px",
              minHeight: 0,
              padding: 0,
              fontSize: "9px",
              ...(key.r
                ? {
                    transform: `rotate(${key.r}deg)`,
                    transformOrigin: `calc(${key.rx - key.x} * var(--u)) calc(${key.ry - key.y} * var(--u))`,
                  }
                : {}),
            };
            return (
              <div
                key={`${key.row}:${key.col}:${idx}`}
                className={`keyboard-key${highlighted ? " is-selected" : ""}`}
                style={kStyle}
                aria-label={highlighted ? tp(locale, "kb.vialHoldKeyAria", { row: key.row, col: key.col }) : undefined}
              >
                {highlighted ? t(locale, "kb.vialHoldBadge") : ""}
              </div>
            );
          })}
        </div>
      </div>
    </div>
  );
}

function KeycodeInputRow({
  locale,
  label,
  value,
  viaProtocol,
  vialProtocol,
  disabled,
  onChange,
}: {
  locale: InterfaceLocale;
  label: string;
  value: number;
  viaProtocol: number;
  vialProtocol: number;
  disabled: boolean;
  onChange: (next: number) => void;
}): ReactNode {
  const [draft, setDraft] = useState<string | null>(null);
  const described = describeVialKeycode(value, viaProtocol, vialProtocol);
  const shown = draft ?? formatKeycodeHex(value);
  const parsed = draft === null ? value : parseKeycodeInput(draft);

  return (
    <div className="keyboard-inline-form" style={{ alignItems: "center" }}>
      <label className="keyboard-field">
        <span>{label}</span>
        <input
          type="text"
          autoComplete="off"
          spellcheck={false}
          value={shown}
          disabled={disabled}
          placeholder={t(locale, "kb.vialKeycodePlaceholder")}
          onInput={(event) => {
            const text = event.currentTarget.value;
            setDraft(text);
            const next = parseKeycodeInput(text);
            if (next !== null) onChange(next);
          }}
          onBlur={() => setDraft(null)}
        />
      </label>
      <span className="setting-note" title={described.title}>
        {described.label}
        {parsed === null && draft !== null ? ` (${t(locale, "kb.vialInvalid")})` : ""}
      </span>
    </div>
  );
}

export function VialUnlockCard({
  snapshot,
  alwaysVisible = false,
}: {
  snapshot: ControlSnapshot;
  alwaysVisible?: boolean;
}): ReactNode {
  const keyboard = snapshot.keyboard;
  const via = keyboard?.workspace.via ?? null;
  const vial = via?.vial ?? null;
  const [polling, setPolling] = useState(false);
  const pollTimer = useRef<ReturnType<typeof setInterval> | undefined>(undefined);

  useEffect(() => {
    if (!polling) {
      if (pollTimer.current) clearInterval(pollTimer.current);
      pollTimer.current = undefined;
      return;
    }
    pollTimer.current = setInterval(() => {
      void control.applyKeyboardCommand({ kind: "vialUnlockPoll" });
    }, 250);
    return () => {
      if (pollTimer.current) clearInterval(pollTimer.current);
      pollTimer.current = undefined;
    };
  }, [polling]);

  useEffect(() => {
    if (vial?.unlocked && polling) {
      setPolling(false);
    }
  }, [vial?.unlocked, polling]);

  if (!keyboard || !vial) return null;

  const locale = snapshot.preferences.locale;
  const busy = keyboard.trigger.busy;
  const visible =
    alwaysVisible ||
    snapshot.workspaceTab === "overview" ||
    (!vial.unlocked && (snapshot.workspaceTab === "buttons" || snapshot.workspaceTab === "macro"));

  const startUnlock = async (): Promise<void> => {
    await control.applyKeyboardCommand({ kind: "vialUnlockStart" });
    setPolling(true);
  };

  const cancelUnlock = (): void => {
    setPolling(false);
  };

  const lock = (): void => {
    setPolling(false);
    void control.applyKeyboardCommand({ kind: "vialLock" });
  };

  const counter = vial.unlockCounter ?? 50;
  const progress = vial.unlocked ? 50 : Math.max(0, Math.min(50, 50 - counter));
  const unlockKeysText = vial.unlockKeys.length > 0
    ? vial.unlockKeys.map((k) => `(${k.row},${k.col})`).join(", ")
    : t(locale, "kb.vialDefaultUnlockCombo");

  return (
    <article className="setting-card keyboard-workspace-card is-wide" hidden={!visible}>
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.vialLockTitle")}</h2>
          <small className="setting-note">
            {vial.unlocked
              ? t(locale, "kb.vialUnlockedNote")
              : t(locale, "kb.vialLockedNote")}
          </small>
        </div>
        <div className="keyboard-selection-actions">
          <span className="keyboard-selection-count">{vial.unlocked ? t(locale, "kb.vialUnlocked") : t(locale, "kb.vialLocked")}</span>
          {vial.unlocked ? (
            <button type="button" className="om-btn is-sm" disabled={busy} onClick={lock}>
              {t(locale, "kb.vialLockAction")}
            </button>
          ) : polling ? (
            <button type="button" className="om-btn is-ghost is-sm" onClick={cancelUnlock}>
              {t(locale, "kb.vialCancelUnlock")}
            </button>
          ) : (
            <button type="button" className="om-btn is-primary is-sm" disabled={busy} onClick={() => void startUnlock()}>
              {t(locale, "kb.vialUnlockAction")}
            </button>
          )}
        </div>
      </div>

      {!vial.unlocked && polling ? (
        <div className="keyboard-fields">
          <p className="setting-note">
            {tp(locale, vial.unlockKeys.length === 1 ? "kb.vialUnlockPromptSingle" : "kb.vialUnlockPromptMulti", {
              keys: unlockKeysText,
            })}
          </p>
          {via?.definition ? (
            <UnlockMiniBoard
              locale={locale}
              definition={via.definition}
              layoutChoices={via.layoutChoices}
              unlockKeys={vial.unlockKeys}
            />
          ) : null}
          <progress max={50} value={progress} style={{ width: "100%" }} />
          <small className="setting-note">{tp(locale, "kb.vialUnlockProgress", { progress, total: 50 })}</small>
        </div>
      ) : null}
    </article>
  );
}

function VialMacroEditorCard({
  snapshot,
  alwaysVisible = false,
}: {
  snapshot: ControlSnapshot;
  alwaysVisible?: boolean;
}): ReactNode {
  const keyboard = snapshot.keyboard;
  const via = keyboard?.workspace.via ?? null;
  const vial = via?.vial ?? null;
  const macros = via?.macros ?? null;
  const [slot, setSlot] = useState(0);
  const [drafts, setDrafts] = useState<Readonly<Record<number, readonly ViaMacroAction[]>>>({});
  const [codeText, setCodeText] = useState<string | null>(null);
  const [codeError, setCodeError] = useState<string | null>(null);

  useEffect(() => {
    setDrafts({});
    setCodeText(null);
    setCodeError(null);
  }, [macros]);

  if (!keyboard || !vial) return null;
  const locale = snapshot.preferences.locale;
  const busy = keyboard.trigger.busy;
  const activeSlot = macros ? Math.min(slot, Math.max(macros.macros.length - 1, 0)) : 0;
  const actions: readonly ViaMacroAction[] = macros
    ? drafts[activeSlot] ?? decodeVialMacro(macros.macros[activeSlot] ?? [], vial.vialProtocol)
    : [];

  const encoded =
    macros?.macros.map((bytes, index) => {
      const draft = drafts[index];
      if (!draft) return bytes;
      try {
        return encodeVialMacro(draft, vial.vialProtocol);
      } catch {
        return null;
      }
    }) ?? [];
  const invalid = encoded.some((b) => b === null);
  const used = encoded.reduce((sum, b) => sum + (b ? b.length + 1 : 0), 0);
  const fits = macros ? used <= macros.bufferSize : true;
  const dirty = Object.keys(drafts).length > 0;

  const save = (): void => {
    if (!macros || invalid || !fits) return;
    const allActions = macros.macros.map(
      (bytes, index) => drafts[index] ?? decodeVialMacro(bytes, vial.vialProtocol),
    );
    void control.applyKeyboardCommand({ kind: "vialWriteMacros", macros: allActions });
  };

  return (
    <article
      className="setting-card keyboard-workspace-card is-wide"
      hidden={!alwaysVisible && snapshot.workspaceTab !== "macro"}
    >
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.vialMacrosTitle")}</h2>
          <small className="setting-note">
            {tp(locale, vial.vialProtocol >= VIAL_PROTOCOL_ADVANCED_MACROS ? "kb.vialMacrosNoteAdv" : "kb.vialMacrosNote", {
              v: vial.vialProtocol,
            })}
          </small>
        </div>
      </div>

      {macros ? (
        <>
          <Segmented
            ariaLabel={t(locale, "kb.vialMacroSlotAria")}
            value={activeSlot}
            disabled={busy}
            options={macros.macros.map((_, index) => ({
              value: index,
              label: drafts[index] ? `${index}•` : String(index),
            }))}
            onChange={(next) => {
              setSlot(next);
              setCodeText(null);
              setCodeError(null);
            }}
          />
          <div className="keyboard-fields">
            <textarea
              rows={6}
              spellcheck={false}
              aria-label={t(locale, "kb.vialMacroExprAria")}
              value={codeText ?? viaMacroToExpression(actions, via?.protocolVersion ?? 11)}
              disabled={busy}
              style={{ width: "100%", fontFamily: "var(--font-mono)" }}
              onInput={(event) => {
                const text = event.currentTarget.value;
                setCodeText(text);
                try {
                  const parsed = parseViaMacroExpression(text, via?.protocolVersion ?? 11);
                  setDrafts((prev) => ({ ...prev, [activeSlot]: parsed }));
                  setCodeError(null);
                } catch (err) {
                  setCodeError(err instanceof Error ? err.message : String(err));
                }
              }}
            />
            {codeError ? (
              <small className="setting-note" style={ERROR_COLOR} role="alert">
                {displayText(locale, codeError)}
              </small>
            ) : null}
            <small className="setting-note">
              {t(locale, "kb.viaMacroCodeHelp")}
            </small>
          </div>
          <div className="keyboard-selection-actions">
            <span className="keyboard-selection-count" style={fits ? undefined : ERROR_COLOR}>
              {tp(locale, "kb.vialMacroBytes", { used, size: macros.bufferSize })}
            </span>
            <button
              type="button"
              className="om-btn is-sm"
              disabled={busy || !dirty}
              onClick={() => {
                setDrafts({});
                setCodeText(null);
                setCodeError(null);
              }}
            >
              {t(locale, "kb.vialDiscard")}
            </button>
            <button
              type="button"
              className="om-btn is-primary is-sm"
              disabled={busy || !dirty || invalid || !fits || codeError !== null}
              onClick={save}
            >
              {t(locale, "kb.vialSaveMacros")}
            </button>
          </div>
        </>
      ) : (
        <p className="keyboard-empty">{t(locale, "kb.vialNoMacros")}</p>
      )}
    </article>
  );
}

/**
 * Vial dynamic feature panel: Tap Dance, Combos, Key Overrides, plus Vial Macros & Security Unlock.
 * Embedded automatically inside `ViaKeyboardPanel` when Vial is detected, and can also be mounted standalone.
 */
export function VialPanel({
  snapshot,
  alwaysVisible = false,
}: {
  snapshot: ControlSnapshot;
  alwaysVisible?: boolean;
}): ReactNode {
  const keyboard = snapshot.keyboard;
  const via = keyboard?.workspace.via ?? null;
  const vial = via?.vial ?? null;
  const [section, setSection] = useState<VialSection>("tapDance");
  const [tdIndex, setTdIndex] = useState(0);
  const [comboIndex, setComboIndex] = useState(0);
  const [koIndex, setKoIndex] = useState(0);

  const [tdDraft, setTdDraft] = useState<VialTapDanceEntry | null>(null);
  const [comboDraft, setComboDraft] = useState<VialComboEntry | null>(null);
  const [koDraft, setKoDraft] = useState<VialKeyOverrideEntry | null>(null);

  useEffect(() => {
    setTdDraft(null);
  }, [tdIndex, vial?.tapDances]);

  useEffect(() => {
    setComboDraft(null);
  }, [comboIndex, vial?.combos]);

  useEffect(() => {
    setKoDraft(null);
  }, [koIndex, vial?.keyOverrides]);

  if (!keyboard || !via || !vial) return null;

  const locale = snapshot.preferences.locale;
  const busy = keyboard.trigger.busy;
  const viaProtocol = via.protocolVersion;
  const vialProtocol = vial.vialProtocol;
  const layerCount = Math.max(1, Math.min(16, via.layerCount || 4));

  const currentTd = tdDraft ?? vial.tapDances[tdIndex] ?? null;
  const currentCombo = comboDraft ?? vial.combos[comboIndex] ?? null;
  const currentKo = koDraft ?? vial.keyOverrides[koIndex] ?? null;

  const hasDynamic =
    vial.counts.tapDanceCount > 0 || vial.counts.comboCount > 0 || vial.counts.keyOverrideCount > 0;

  return (
    <>
      <VialUnlockCard snapshot={snapshot} alwaysVisible={alwaysVisible} />

      <article
        className="setting-card keyboard-workspace-card is-wide"
        hidden={!alwaysVisible && snapshot.workspaceTab !== "buttons"}
      >
        <div className="setting-heading">
          <div>
            <h2>{t(locale, "kb.vialDynamicTitle")}</h2>
            <small className="setting-note">
              {`Vial v${vialProtocol} · UID ${vial.uid}${vial.counts.features.capsWord ? " · Caps Word" : ""}${vial.counts.features.layerLock ? " · Layer Lock" : ""}`}
            </small>
          </div>
        </div>

        {hasDynamic ? (
          <>
            <Segmented
              ariaLabel={t(locale, "kb.vialFeatureTabAria")}
              value={section}
              disabled={busy}
              options={[
                { value: "tapDance" as VialSection, label: tp(locale, "kb.vialTabTapDance", { n: vial.counts.tapDanceCount }) },
                { value: "combos" as VialSection, label: tp(locale, "kb.vialTabCombos", { n: vial.counts.comboCount }) },
                { value: "keyOverrides" as VialSection, label: tp(locale, "kb.vialTabKeyOverrides", { n: vial.counts.keyOverrideCount }) },
              ]}
              onChange={setSection}
            />

            {section === "tapDance" && (
              <div className="keyboard-fields">
                {vial.tapDances.length > 0 && currentTd ? (
                  <>
                    <OptionMenu
                      ariaLabel={t(locale, "kb.vialTdSlotAria")}
                      value={tdIndex}
                      disabled={busy}
                      options={vial.tapDances.map((entry, idx) => ({
                        value: idx,
                        label: `TD(${idx}) — ${describeViaKeycode(entry.onTap, viaProtocol).label}`,
                      }))}
                      onChange={setTdIndex}
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialTdOnTap")}
                      value={currentTd.onTap}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(onTap) => setTdDraft({ ...currentTd, onTap })}
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialTdOnHold")}
                      value={currentTd.onHold}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(onHold) => setTdDraft({ ...currentTd, onHold })}
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialTdOnDoubleTap")}
                      value={currentTd.onDoubleTap}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(onDoubleTap) => setTdDraft({ ...currentTd, onDoubleTap })}
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialTdOnTapHold")}
                      value={currentTd.onTapHold}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(onTapHold) => setTdDraft({ ...currentTd, onTapHold })}
                    />
                    <label className="keyboard-field">
                      <span>{t(locale, "kb.vialTappingTerm")}</span>
                      <input
                        type="number"
                        min={0}
                        max={10000}
                        step={10}
                        value={currentTd.tappingTermMs}
                        disabled={busy}
                        onInput={(e) =>
                          setTdDraft({
                            ...currentTd,
                            tappingTermMs: Math.max(0, Number.parseInt(e.currentTarget.value, 10) || 0),
                          })
                        }
                      />
                    </label>
                    <div className="keyboard-selection-actions">
                      <button
                        type="button"
                        className="om-btn is-primary is-sm"
                        disabled={busy || tdDraft === null}
                        onClick={() => void control.applyKeyboardCommand({ kind: "vialSetTapDance", index: tdIndex, entry: currentTd })}
                      >
                        {t(locale, "kb.vialSaveTapDance")}
                      </button>
                    </div>
                  </>
                ) : (
                  <p className="keyboard-empty">{t(locale, "kb.vialTapDanceDisabled")}</p>
                )}
              </div>
            )}

            {section === "combos" && (
              <div className="keyboard-fields">
                {vial.combos.length > 0 && currentCombo ? (
                  <>
                    <OptionMenu
                      ariaLabel={t(locale, "kb.vialComboSlotAria")}
                      value={comboIndex}
                      disabled={busy}
                      options={vial.combos.map((entry, idx) => ({
                        value: idx,
                        label: tp(locale, "kb.vialComboItem", {
                          n: idx,
                          key: describeViaKeycode(entry.output, viaProtocol).label,
                        }),
                      }))}
                      onChange={setComboIndex}
                    />
                    {([0, 1, 2, 3] as const).map((keyIdx) => (
                      <KeycodeInputRow
                        key={keyIdx}
                        locale={locale}
                        label={tp(locale, "kb.vialComboKey", { n: keyIdx + 1 })}
                        value={currentCombo.keys[keyIdx]}
                        viaProtocol={viaProtocol}
                        vialProtocol={vialProtocol}
                        disabled={busy}
                        onChange={(code) => {
                          const keys: [number, number, number, number] = [...currentCombo.keys];
                          keys[keyIdx] = code;
                          setComboDraft({ ...currentCombo, keys });
                        }}
                      />
                    ))}
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialComboOutput")}
                      value={currentCombo.output}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(output) => setComboDraft({ ...currentCombo, output })}
                    />
                    <div className="keyboard-selection-actions">
                      <button
                        type="button"
                        className="om-btn is-primary is-sm"
                        disabled={busy || comboDraft === null}
                        onClick={() => void control.applyKeyboardCommand({ kind: "vialSetCombo", index: comboIndex, entry: currentCombo })}
                      >
                        {t(locale, "kb.vialSaveCombo")}
                      </button>
                    </div>
                  </>
                ) : (
                  <p className="keyboard-empty">{t(locale, "kb.vialCombosDisabled")}</p>
                )}
              </div>
            )}

            {section === "keyOverrides" && (
              <div className="keyboard-fields">
                {vial.keyOverrides.length > 0 && currentKo ? (
                  <>
                    <OptionMenu
                      ariaLabel={t(locale, "kb.vialKoSlotAria")}
                      value={koIndex}
                      disabled={busy}
                      options={vial.keyOverrides.map((entry, idx) => ({
                        value: idx,
                        label: tp(locale, "kb.vialKoItem", {
                          n: idx,
                          trigger: describeViaKeycode(entry.trigger, viaProtocol).label,
                          replacement: describeViaKeycode(entry.replacement, viaProtocol).label,
                        }),
                      }))}
                      onChange={setKoIndex}
                    />
                    <SwitchRow
                      label={t(locale, "kb.vialKoEnabled")}
                      value={(currentKo.options & VIAL_KEY_OVERRIDE_FLAG.enabled) !== 0}
                      disabled={busy}
                      onChange={(on) =>
                        setKoDraft({
                          ...currentKo,
                          options: on
                            ? currentKo.options | VIAL_KEY_OVERRIDE_FLAG.enabled
                            : currentKo.options & ~VIAL_KEY_OVERRIDE_FLAG.enabled,
                        })
                      }
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialKoTrigger")}
                      value={currentKo.trigger}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(trigger) => setKoDraft({ ...currentKo, trigger })}
                    />
                    <KeycodeInputRow
                      locale={locale}
                      label={t(locale, "kb.vialKoReplacement")}
                      value={currentKo.replacement}
                      viaProtocol={viaProtocol}
                      vialProtocol={vialProtocol}
                      disabled={busy}
                      onChange={(replacement) => setKoDraft({ ...currentKo, replacement })}
                    />
                    <div className="keyboard-field">
                      <span>{t(locale, "kb.vialKoLayers")}</span>
                      <div className="keyboard-selection-actions">
                        {Array.from({ length: layerCount }, (_, layer) => {
                          const on = (currentKo.layers & (1 << layer)) !== 0;
                          return (
                            <button
                              key={layer}
                              type="button"
                              className={`om-btn is-sm${on ? " is-primary" : ""}`}
                              disabled={busy}
                              aria-pressed={on}
                              onClick={() => setKoDraft({ ...currentKo, layers: currentKo.layers ^ (1 << layer) })}
                            >
                              {tp(locale, "kb.vialLayerShort", { n: layer })}
                            </button>
                          );
                        })}
                      </div>
                    </div>
                    {(
                      [
                        ["kb.vialKoTriggerMods", "triggerMods"],
                        ["kb.vialKoNegativeMods", "negativeModMask"],
                        ["kb.vialKoSuppressedMods", "suppressedMods"],
                      ] as const
                    ).map(([titleKey, field]) => (
                      <div className="keyboard-field" key={field}>
                        <span>{t(locale, titleKey)}</span>
                        <div className="keyboard-selection-actions">
                          {MOD_BITS.map((mod) => {
                            const on = (currentKo[field] & mod.bit) !== 0;
                            return (
                              <button
                                key={mod.bit}
                                type="button"
                                className={`om-btn is-sm${on ? " is-primary" : ""}`}
                                disabled={busy}
                                aria-pressed={on}
                                onClick={() => setKoDraft({ ...currentKo, [field]: currentKo[field] ^ mod.bit })}
                              >
                                {mod.label}
                              </button>
                            );
                          })}
                        </div>
                      </div>
                    ))}
                    <div className="keyboard-selection-actions">
                      <button
                        type="button"
                        className="om-btn is-primary is-sm"
                        disabled={busy || koDraft === null}
                        onClick={() => void control.applyKeyboardCommand({ kind: "vialSetKeyOverride", index: koIndex, entry: currentKo })}
                      >
                        {t(locale, "kb.vialSaveKeyOverride")}
                      </button>
                    </div>
                  </>
                ) : (
                  <p className="keyboard-empty">{t(locale, "kb.vialKeyOverridesDisabled")}</p>
                )}
              </div>
            )}
          </>
        ) : (
          <p className="keyboard-empty">{t(locale, "kb.vialNoDynamic")}</p>
        )}
      </article>

      <VialMacroEditorCard snapshot={snapshot} alwaysVisible={alwaysVisible} />
    </>
  );
}
