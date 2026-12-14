import { useEffect, useMemo, useState, type ReactNode } from "react";
import {
  ATK_ADVANCED_MODE,
  ATK_ADVANCED_SLOTS,
  ATK_LIGHT_ZONE,
  ATK_NKRO_MODES,
  ATK_REPORT_RATES,
  ATK_SLEEP_NEVER,
  type AtkFlag,
  type AtkLightZone,
  type AtkRgb,
} from "@openmouse/keyboard-protocol/atk";
import {
  ATK_DEFAULT_TRAVEL_BOUNDS,
  ATK_MAX_DEAD_ZONE_MM,
  atkKeyId,
  atkKeyIndex,
  atkKeycodeLegend,
} from "../../../device/atk-keyboard";
import type { AtkKeyboardWorkspace } from "../../../device/atk-keyboard-workspace";
import * as control from "../../../device/controller";
import type { ControlSnapshot } from "../../../device/types";
import { displayText, t, tp, type I18nKey } from "../../../i18n/index";
import { ColorPicker } from "../../../shared/ColorPicker";
import { OptionMenu, RateSlider, Segmented, StepperSlider, SwitchRow } from "../../../shared/ui";
import type { InterfaceLocale } from "../../settings/interface-preferences";

const send = control.applyKeyboardCommand;
const POLLING_OPTIONS = ATK_REPORT_RATES.map(([hz]) => hz).sort((a, b) => a - b);
const SLEEP_MINUTES_OPTIONS = [1, 3, 5, 10, 15, 30, 60] as const;
const EFFECT_OPTIONS = Array.from({ length: 22 }, (_, index) => index);

const ZONE_OPTIONS: ReadonlyArray<{ zone: AtkLightZone; labelKey: I18nKey }> = [
  { zone: ATK_LIGHT_ZONE.logo, labelKey: "kb.atkZoneLogo" },
  { zone: ATK_LIGHT_ZONE.side, labelKey: "kb.atkZoneSide" },
  { zone: ATK_LIGHT_ZONE.front, labelKey: "kb.atkZoneFront" },
  { zone: ATK_LIGHT_ZONE.button, labelKey: "kb.atkZoneButton" },
];

const ADVANCED_MODE_OPTIONS: ReadonlyArray<{ mode: number; labelKey: I18nKey }> = [
  { mode: ATK_ADVANCED_MODE.none, labelKey: "kb.atkAdvModeNone" },
  { mode: ATK_ADVANCED_MODE.rs, labelKey: "kb.atkAdvModeRs" },
  { mode: ATK_ADVANCED_MODE.socd, labelKey: "kb.atkAdvModeSocdLast" },
  { mode: ATK_ADVANCED_MODE.socdKey1, labelKey: "kb.atkAdvModeSocd1" },
  { mode: ATK_ADVANCED_MODE.socdKey2, labelKey: "kb.atkAdvModeSocd2" },
  { mode: ATK_ADVANCED_MODE.socdNeutral, labelKey: "kb.atkAdvModeSocdNeutral" },
  { mode: ATK_ADVANCED_MODE.oks, labelKey: "kb.atkAdvModeOks" },
  { mode: ATK_ADVANCED_MODE.aksKey1, labelKey: "kb.atkAdvModeAks1" },
  { mode: ATK_ADVANCED_MODE.aksKey2, labelKey: "kb.atkAdvModeAks2" },
  { mode: ATK_ADVANCED_MODE.aksNeutral, labelKey: "kb.atkAdvModeAksNeutral" },
];

function millimetres(value: number): string {
  return `${value.toFixed(3)} mm`;
}

function rgbToHex(rgb: AtkRgb): string {
  return `#${rgb.map((channel) => Math.max(0, Math.min(255, channel)).toString(16).padStart(2, "0")).join("")}`;
}

function hexToRgb(hex: string): AtkRgb {
  const clean = hex.replace(/^#/, "");
  if (!/^[0-9a-f]{6}$/i.test(clean)) return [255, 255, 255];
  return [
    Number.parseInt(clean.slice(0, 2), 16),
    Number.parseInt(clean.slice(2, 4), 16),
    Number.parseInt(clean.slice(4, 6), 16),
  ];
}

function effectLabel(locale: InterfaceLocale, effect: number): string {
  if (effect === 0) return t(locale, "kb.atkEffectOff");
  if (effect === 1) return t(locale, "kb.atkEffectStatic");
  return tp(locale, "kb.atkEffectPreset", { n: effect });
}

function clampMm(value: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Number(value.toFixed(3))));
}

function Card({
  id,
  title,
  note,
  hidden,
  children,
}: {
  id?: string;
  title: string;
  note?: string;
  hidden: boolean;
  children: ReactNode;
}): ReactNode {
  return (
    <article id={id} className="setting-card keyboard-workspace-card" hidden={hidden}>
      <div className="setting-heading">
        <div>
          <h2>{title}</h2>
          {note ? <small className="setting-note">{note}</small> : null}
        </div>
      </div>
      {children}
    </article>
  );
}

/** Shared matrix deck for key selection across trigger, keymap, and per-key RGB cards. */
function AtkMatrixDeck({
  atk,
  locale,
  selected,
  disabled,
  ariaLabel,
  subLabel,
  swatch,
  onToggle,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  selected: ReadonlySet<string>;
  disabled: boolean;
  ariaLabel: string;
  subLabel?: (row: number, col: number, index: number) => string | null;
  swatch?: (row: number, col: number, index: number) => AtkRgb | null;
  onToggle: (row: number, col: number) => void;
}): ReactNode {
  const { rows, cols } = atk.capabilities;
  if (rows === null || cols === null) return null;

  return (
    <div className="keyboard-key-deck">
      <div className="keyboard-matrix" role="group" aria-label={ariaLabel}>
        {Array.from({ length: rows }, (_, row) => (
          <div
            className="keyboard-matrix-row"
            style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}
            key={row}
          >
            {Array.from({ length: cols }, (_, col) => {
              const index = atkKeyIndex(row, col, cols);
              const code = atk.keymap?.[index];
              if (atk.keymap !== null && code === 0) {
                return <span key={col} className="keyboard-key is-empty" aria-hidden="true" />;
              }
              const id = atkKeyId(row, col);
              const legend = atk.keymap !== null
                ? atkKeycodeLegend(code)
                : { label: `${row + 1}:${col + 1}`, title: tp(locale, "kb.keyPosition", { row: row + 1, col: col + 1 }) };
              const isSelected = selected.has(id);
              const sub = subLabel?.(row, col, index) ?? null;
              const rgb = swatch?.(row, col, index) ?? null;
              return (
                <button
                  type="button"
                  key={col}
                  disabled={disabled}
                  className={`keyboard-key${isSelected ? " is-selected" : ""}${legend.label.length > 4 ? " is-long" : ""}`}
                  style={rgb ? { boxShadow: `inset 0 -3px 0 rgb(${rgb[0]}, ${rgb[1]}, ${rgb[2]})` } : undefined}
                  aria-pressed={isSelected}
                  aria-label={displayText(locale, sub ? `${legend.title} · ${sub}` : legend.title)}
                  title={displayText(locale, `${legend.title} · ${tp(locale, "kb.keyPosition", { row: row + 1, col: col + 1 })}`)}
                  onClick={() => onToggle(row, col)}
                >
                  <span>{displayText(locale, legend.label)}</span>
                  {sub ? <small>{sub}</small> : null}
                </button>
              );
            })}
          </div>
        ))}
      </div>
    </div>
  );
}

function IdentityCard({
  atk,
  locale,
  busy,
  hidden,
  name,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
  name: string;
}): ReactNode {
  const { state, capabilities, status } = atk;
  const notReported = t(locale, "kb.notReported");
  const limits = state.travelLimits;
  const matrixText = capabilities.hasMatrix
    ? `${capabilities.rows} × ${capabilities.cols}`
    : t(locale, "kb.atkIdMatrixUnknown");
  const limitsText = limits && limits.travelMax > 0
    ? tp(locale, "kb.atkLimitsValue", {
      min: limits.travelMin.toFixed(2),
      max: limits.travelMax.toFixed(2),
      step: limits.travelStep.toFixed(3),
    })
    : t(locale, "kb.atkLimitsUnknown");

  return (
    <Card id="keyboard-card" title={name} note={t(locale, "kb.atkCapabilitiesSummary")} hidden={hidden}>
      <dl className="keyboard-identity">
        <div>
          <dt>{t(locale, "kb.atkIdFirmware")}</dt>
          <dd>{displayText(locale, status.firmwareVersion ?? notReported)}</dd>
        </div>
        <div>
          <dt>{t(locale, "kb.atkIdProtocol")}</dt>
          <dd>{state.protocolVersion !== null ? `v${state.protocolVersion}` : notReported}</dd>
        </div>
        <div>
          <dt>{t(locale, "kb.atkIdMatrix")}</dt>
          <dd>{displayText(locale, matrixText)}</dd>
        </div>
        <div>
          <dt>{t(locale, "kb.atkIdConnection")}</dt>
          <dd>{displayText(locale, `${status.connectionType} · ${status.connectionDetail}`)}</dd>
        </div>
        <div>
          <dt>{t(locale, "kb.atkIdLimits")}</dt>
          <dd>{displayText(locale, limitsText)}</dd>
        </div>
      </dl>
      {capabilities.isWireless ? <p className="setting-note">{t(locale, "kb.atkBatteryNote")}</p> : null}
      <button
        type="button"
        className="om-btn"
        disabled={busy}
        onClick={() => void send({ kind: "refresh" })}
      >
        {t(locale, "kb.refresh")}
      </button>
    </Card>
  );
}

function FeaturesCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const { feature, gameMode, aiMatch, bottomOptimize } = atk.state;
  const nkroLabels = [
    t(locale, "kb.atkNkro0"),
    t(locale, "kb.atkNkro1"),
    t(locale, "kb.atkNkro2"),
  ];
  const flags: ReadonlyArray<{ flag: AtkFlag; id: string; labelKey: I18nKey; value: boolean | null }> = [
    { flag: "gameMode", id: "atk-flag-game-mode", labelKey: "kb.atkGameMode", value: gameMode },
    { flag: "aiMatch", id: "atk-flag-ai-match", labelKey: "kb.atkAiMatch", value: aiMatch },
    { flag: "bottomOptimize", id: "atk-flag-bottom-opt", labelKey: "kb.atkBottomOptimize", value: bottomOptimize },
  ];

  return (
    <Card title={t(locale, "kb.atkFeaturesTitle")} note={t(locale, "kb.atkFeaturesNote")} hidden={hidden}>
      {feature ? (
        <>
          <div className="keyboard-fields">
            <label className="keyboard-field">
              <span>{t(locale, "kb.atkNkro")}</span>
              <OptionMenu
                id="atk-nkro"
                ariaLabel={t(locale, "kb.atkNkro")}
                disabled={busy}
                value={feature.nkro}
                options={ATK_NKRO_MODES.map((_mode, index) => ({
                  value: index,
                  label: nkroLabels[index] ?? String(index),
                }))}
                onChange={(nkro) => void send({ kind: "atkFeature", change: { nkro } })}
              />
            </label>
            <label className="keyboard-field">
              <span>{t(locale, "kb.atkRgbArea")}</span>
              <OptionMenu
                id="atk-rgb-area"
                ariaLabel={t(locale, "kb.atkRgbArea")}
                disabled={busy}
                value={feature.rgbArea}
                options={[0, 1, 2, 3].map((n) => ({ value: n, label: tp(locale, "kb.atkRgbAreaN", { n }) }))}
                onChange={(rgbArea) => void send({ kind: "atkFeature", change: { rgbArea } })}
              />
            </label>
          </div>
          <SwitchRow
            id="atk-win-lock"
            label={t(locale, "kb.atkWinLock")}
            value={feature.winLock !== 0}
            disabled={busy}
            onChange={(next) => void send({ kind: "atkFeature", change: { winLock: next ? 1 : 0 } })}
          />
          <SwitchRow
            id="atk-mac-mode"
            label={t(locale, "kb.atkMacMode")}
            value={feature.macMode !== 0}
            disabled={busy}
            onChange={(next) => void send({ kind: "atkFeature", change: { macMode: next ? 1 : 0 } })}
          />
          <SwitchRow
            id="atk-exchange-wasd"
            label={t(locale, "kb.atkExchangeWasd")}
            value={feature.exchangeWasd !== 0}
            disabled={busy}
            onChange={(next) => void send({ kind: "atkFeature", change: { exchangeWasd: next ? 1 : 0 } })}
          />
        </>
      ) : (
        <p className="setting-note">{t(locale, "kb.notReported")}</p>
      )}
      {flags.map((entry) => (
        <SwitchRow
          key={entry.flag}
          id={entry.id}
          label={t(locale, entry.labelKey)}
          value={entry.value}
          disabled={busy}
          onChange={(enabled) => void send({ kind: "atkFlag", flag: entry.flag, enabled })}
        />
      ))}
    </Card>
  );
}

function PollingAndDeadZoneCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const { reportRate, deadZone, sleepSeconds } = atk.state;
  const [topMm, setTopMm] = useState(deadZone?.top ?? 0.02);
  const [bottomMm, setBottomMm] = useState(deadZone?.bottom ?? 0.02);

  useEffect(() => {
    if (!deadZone) return;
    setTopMm(deadZone.top);
    setBottomMm(deadZone.bottom);
  }, [deadZone]);

  const sleepOptions = useMemo(() => {
    const minutes = sleepSeconds !== null && sleepSeconds !== ATK_SLEEP_NEVER
      ? Math.max(1, Math.round(sleepSeconds / 60))
      : null;
    const list = minutes !== null && !SLEEP_MINUTES_OPTIONS.includes(minutes as typeof SLEEP_MINUTES_OPTIONS[number])
      ? [...SLEEP_MINUTES_OPTIONS, minutes].sort((a, b) => a - b)
      : [...SLEEP_MINUTES_OPTIONS];
    return [
      { value: ATK_SLEEP_NEVER, label: t(locale, "kb.atkSleepNever") },
      ...list.map((min) => ({ value: min * 60, label: tp(locale, "kb.atkSleepMinutes", { n: min }) })),
    ];
  }, [locale, sleepSeconds]);

  return (
    <>
      <Card id="keyboard-polling-card" title={t(locale, "kb.pollingRate")} note={t(locale, "kb.pollingNote")} hidden={hidden}>
        <RateSlider
          id="atk-polling"
          locale={locale}
          options={POLLING_OPTIONS}
          valueHz={reportRate}
          label={t(locale, "kb.pollingRate")}
          disabled={busy}
          onChange={(hz) => void send({ kind: "atkPolling", hz })}
        />
      </Card>
      <Card title={t(locale, "kb.atkDeadZoneTitle")} hidden={hidden}>
        <StepperSlider
          id="atk-deadzone-top"
          label={t(locale, "kb.atkDeadZoneTop")}
          value={clampMm(topMm, 0, ATK_MAX_DEAD_ZONE_MM)}
          min={0}
          max={ATK_MAX_DEAD_ZONE_MM}
          step={0.005}
          scale={["0.000", "", "2.000"]}
          formatValue={millimetres}
          disabled={busy}
          onCommit={setTopMm}
        />
        <StepperSlider
          id="atk-deadzone-bottom"
          label={t(locale, "kb.atkDeadZoneBottom")}
          value={clampMm(bottomMm, 0, ATK_MAX_DEAD_ZONE_MM)}
          min={0}
          max={ATK_MAX_DEAD_ZONE_MM}
          step={0.005}
          scale={["0.000", "", "2.000"]}
          formatValue={millimetres}
          disabled={busy}
          onCommit={setBottomMm}
        />
        <div className="keyboard-selection-actions">
          <button
            type="button"
            className="om-btn is-primary"
            disabled={busy}
            onClick={() => void send({ kind: "atkDeadZone", zone: { top: topMm, bottom: bottomMm } })}
          >
            {t(locale, "kb.atkApplyDeadZone")}
          </button>
        </div>
        <div className="keyboard-fields">
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkSleepTitle")}</span>
            <OptionMenu
              id="atk-sleep"
              ariaLabel={t(locale, "kb.atkSleepTitle")}
              disabled={busy}
              value={sleepSeconds ?? ATK_SLEEP_NEVER}
              options={sleepOptions}
              onChange={(seconds) => void send({ kind: "atkSleep", seconds })}
            />
          </label>
        </div>
      </Card>
    </>
  );
}

function TriggerCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const { capabilities, state, keyTravel } = atk;
  const limits = state.travelLimits;
  const tMin = limits && limits.travelMax > 0 ? limits.travelMin : ATK_DEFAULT_TRAVEL_BOUNDS.travelMin;
  const tMax = limits && limits.travelMax > 0 ? limits.travelMax : ATK_DEFAULT_TRAVEL_BOUNDS.travelMax;
  const tStep = limits && limits.travelStep > 0 ? limits.travelStep : ATK_DEFAULT_TRAVEL_BOUNDS.travelStep;
  const rtMin = limits && limits.rtMax > 0 ? limits.rtMin : ATK_DEFAULT_TRAVEL_BOUNDS.rtMin;
  const rtMax = limits && limits.rtMax > 0 ? limits.rtMax : ATK_DEFAULT_TRAVEL_BOUNDS.rtMax;
  const rtStep = limits && limits.rtStep > 0 ? limits.rtStep : ATK_DEFAULT_TRAVEL_BOUNDS.rtStep;

  const [selected, setSelected] = useState<ReadonlyArray<{ row: number; col: number }>>([{ row: 0, col: 0 }]);
  const [manualRow, setManualRow] = useState(0);
  const [manualCol, setManualCol] = useState(0);

  const selectedSet = useMemo(() => new Set(selected.map((ref) => atkKeyId(ref.row, ref.col))), [selected]);
  const primary = capabilities.hasMatrix ? (selected[0] ?? { row: 0, col: 0 }) : { row: manualRow, col: manualCol };
  const primaryEntry = keyTravel[atkKeyId(primary.row, primary.col)];

  const [travelMm, setTravelMm] = useState(primaryEntry?.travelMm ?? clampMm(1.2, tMin, tMax));
  const [rtEnabled, setRtEnabled] = useState(primaryEntry?.rapidTrigger.enabled ?? false);
  const [rtPressMm, setRtPressMm] = useState(primaryEntry?.rapidTrigger.press ?? clampMm(0.3, rtMin, rtMax));
  const [rtReleaseMm, setRtReleaseMm] = useState(primaryEntry?.rapidTrigger.release ?? clampMm(0.3, rtMin, rtMax));

  useEffect(() => {
    if (!primaryEntry) return;
    setTravelMm(clampMm(primaryEntry.travelMm, tMin, tMax));
    setRtEnabled(primaryEntry.rapidTrigger.enabled);
    setRtPressMm(clampMm(primaryEntry.rapidTrigger.press, rtMin, rtMax));
    setRtReleaseMm(clampMm(primaryEntry.rapidTrigger.release, rtMin, rtMax));
  }, [primaryEntry, tMin, tMax, rtMin, rtMax]);

  const toggleKey = (row: number, col: number): void => {
    setSelected((prev) => {
      const exists = prev.some((ref) => ref.row === row && ref.col === col);
      const next = exists ? prev.filter((ref) => ref.row !== row || ref.col !== col) : [...prev, { row, col }];
      return next.length > 0 ? next : [{ row, col }];
    });
  };

  const selectAll = (): void => {
    if (capabilities.rows === null || capabilities.cols === null) return;
    const refs: { row: number; col: number }[] = [];
    for (let row = 0; row < capabilities.rows; row += 1) {
      for (let col = 0; col < capabilities.cols; col += 1) {
        const index = atkKeyIndex(row, col, capabilities.cols);
        if (atk.keymap && atk.keymap[index] === 0) continue;
        refs.push({ row, col });
      }
    }
    if (refs.length > 0) setSelected(refs);
  };

  const targets = capabilities.hasMatrix ? selected : [{ row: manualRow, col: manualCol }];
  const primaryLabel = capabilities.hasMatrix && atk.keymap && capabilities.cols !== null
    ? atkKeycodeLegend(atk.keymap[atkKeyIndex(primary.row, primary.col, capabilities.cols)]).label
    : `${primary.row + 1}:${primary.col + 1}`;

  return (
    <Card id="keyboard-trigger-card" title={t(locale, "kb.atkTriggerTitle")} note={t(locale, "kb.atkTriggerNote")} hidden={hidden}>
      {capabilities.hasMatrix ? (
        <>
          <AtkMatrixDeck
            atk={atk}
            locale={locale}
            selected={selectedSet}
            disabled={busy}
            ariaLabel={t(locale, "kb.atkTriggerTitle")}
            subLabel={(row, col) => {
              const entry = keyTravel[atkKeyId(row, col)];
              if (!entry) return null;
              return entry.rapidTrigger.enabled ? `${entry.travelMm.toFixed(2)}·RT` : entry.travelMm.toFixed(2);
            }}
            onToggle={toggleKey}
          />
          <div className="keyboard-selection-actions">
            <span className="keyboard-selection-count">{tp(locale, "kb.selectedCount", { n: selected.length })}</span>
            <button type="button" className="om-btn is-sm" disabled={busy} onClick={selectAll}>
              {t(locale, "kb.selectAll")}
            </button>
            <button
              type="button"
              className="om-btn is-sm"
              disabled={busy || selected.length <= 1}
              onClick={() => setSelected([primary])}
            >
              {t(locale, "kb.clearSelection")}
            </button>
            <button
              type="button"
              className="om-btn is-sm"
              disabled={busy}
              onClick={() => void send({ kind: "atkReadKey", row: primary.row, col: primary.col })}
            >
              {t(locale, "kb.atkReadKey")}
            </button>
            <button
              type="button"
              className="om-btn is-sm"
              disabled={busy}
              onClick={() => void send({ kind: "atkReadAllKeys" })}
            >
              {t(locale, "kb.atkReadAllKeys")}
            </button>
          </div>
        </>
      ) : (
        <>
          <p className="setting-note">{t(locale, "kb.atkNoMatrix")}</p>
          <div className="keyboard-fields">
            <label className="keyboard-field">
              <span>{t(locale, "kb.atkRow")}</span>
              <input type="number" min={0} max={15} value={manualRow} disabled={busy} onChange={(e) => setManualRow(Math.max(0, Number(e.currentTarget.value) || 0))} />
            </label>
            <label className="keyboard-field">
              <span>{t(locale, "kb.atkCol")}</span>
              <input type="number" min={0} max={23} value={manualCol} disabled={busy} onChange={(e) => setManualCol(Math.max(0, Number(e.currentTarget.value) || 0))} />
            </label>
          </div>
          <div className="keyboard-selection-actions">
            <button type="button" className="om-btn" disabled={busy} onClick={() => void send({ kind: "atkReadKey", row: manualRow, col: manualCol })}>
              {t(locale, "kb.atkReadKey")}
            </button>
          </div>
        </>
      )}

      {primaryEntry ? (
        <p className="setting-note">
          {tp(locale, "kb.atkSelectedKeyReadout", {
            label: primaryLabel,
            travel: millimetres(primaryEntry.travelMm),
            rt: primaryEntry.rapidTrigger.enabled
              ? `${millimetres(primaryEntry.rapidTrigger.press)} / ${millimetres(primaryEntry.rapidTrigger.release)}`
              : t(locale, "kb.atkEffectOff"),
          })}
        </p>
      ) : null}

      <StepperSlider
        id="atk-actuation"
        label={t(locale, "kb.actuationGroup")}
        value={clampMm(travelMm, tMin, tMax)}
        min={tMin}
        max={tMax}
        step={tStep}
        scale={[tMin.toFixed(2), "", tMax.toFixed(2)]}
        formatValue={millimetres}
        disabled={busy}
        onCommit={setTravelMm}
      />
      <div className="keyboard-selection-actions">
        <button
          type="button"
          className="om-btn is-primary"
          disabled={busy || targets.length === 0}
          onClick={() => void send({ kind: "atkSetTravel", keys: targets, travelMm: clampMm(travelMm, tMin, tMax) })}
        >
          {t(locale, "kb.atkApplyActuation")}
        </button>
      </div>

      <SwitchRow
        id="atk-rt-enabled"
        label={t(locale, "kb.atkRtEnabled")}
        value={rtEnabled}
        disabled={busy}
        onChange={setRtEnabled}
      />
      <StepperSlider
        id="atk-rt-press"
        label={t(locale, "kb.rapidTriggerPress")}
        value={clampMm(rtPressMm, rtMin, rtMax)}
        min={rtMin}
        max={rtMax}
        step={rtStep}
        scale={[rtMin.toFixed(2), "", rtMax.toFixed(2)]}
        formatValue={millimetres}
        disabled={busy || !rtEnabled}
        onCommit={setRtPressMm}
      />
      <StepperSlider
        id="atk-rt-release"
        label={t(locale, "kb.rapidTriggerRelease")}
        value={clampMm(rtReleaseMm, rtMin, rtMax)}
        min={rtMin}
        max={rtMax}
        step={rtStep}
        scale={[rtMin.toFixed(2), "", rtMax.toFixed(2)]}
        formatValue={millimetres}
        disabled={busy || !rtEnabled}
        onCommit={setRtReleaseMm}
      />
      <div className="keyboard-selection-actions">
        <button
          type="button"
          className="om-btn is-primary"
          disabled={busy || targets.length === 0}
          onClick={() => void send({
            kind: "atkSetTravel",
            keys: targets,
            rapidTrigger: {
              enabled: rtEnabled,
              press: clampMm(rtPressMm, rtMin, rtMax),
              release: clampMm(rtReleaseMm, rtMin, rtMax),
            },
          })}
        >
          {t(locale, "kb.atkApplyRt")}
        </button>
      </div>
    </Card>
  );
}

function KeymapCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const [selected, setSelected] = useState<{ row: number; col: number } | null>(null);
  const selectedSet = useMemo(() => new Set(selected ? [atkKeyId(selected.row, selected.col)] : []), [selected]);
  const cols = atk.capabilities.cols;
  const code = selected && atk.keymap && cols !== null ? atk.keymap[atkKeyIndex(selected.row, selected.col, cols)] : undefined;
  const legend = code !== undefined ? atkKeycodeLegend(code) : null;

  return (
    <Card title={t(locale, "kb.atkKeymapTitle")} note={t(locale, "kb.atkKeymapNote")} hidden={hidden}>
      {atk.capabilities.hasMatrix && atk.keymap ? (
        <>
          <AtkMatrixDeck
            atk={atk}
            locale={locale}
            selected={selectedSet}
            disabled={busy}
            ariaLabel={t(locale, "kb.atkKeymapTitle")}
            onToggle={(row, col) => setSelected({ row, col })}
          />
          {selected && code !== undefined && legend ? (
            <p className="setting-note">
              {tp(locale, "kb.atkKeyCodeReadout", {
                row: selected.row + 1,
                col: selected.col + 1,
                title: legend.title,
                hex: `0x${code.toString(16).toUpperCase().padStart(4, "0")}`,
              })}
            </p>
          ) : null}
        </>
      ) : (
        <p className="setting-note">{t(locale, "kb.atkKeymapUnavailable")}</p>
      )}
      <p className="setting-note">{t(locale, "kb.atkRemapNote")}</p>
      <p className="setting-note">{t(locale, "kb.atkMacroNote")}</p>
      <button type="button" className="om-btn" disabled={busy} onClick={() => void send({ kind: "refresh" })}>
        {t(locale, "kb.refresh")}
      </button>
    </Card>
  );
}

function BacklampCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const light = atk.state.light;
  const [effect, setEffect] = useState(light?.effect ?? 1);
  const [colorful, setColorful] = useState(light?.colorful ?? true);
  const [color, setColor] = useState(light ? rgbToHex(light.color) : "#00d2ff");
  const [brightness, setBrightness] = useState(light?.brightness ?? 180);
  const [speed, setSpeed] = useState(light?.speed ?? 128);

  useEffect(() => {
    if (!light) return;
    setEffect(light.effect);
    setColorful(light.colorful);
    setColor(rgbToHex(light.color));
    setBrightness(light.brightness);
    setSpeed(light.speed);
  }, [light]);

  return (
    <Card title={t(locale, "kb.atkBacklampTitle")} hidden={hidden}>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkEffect")}</span>
          <OptionMenu
            id="atk-light-effect"
            ariaLabel={t(locale, "kb.atkEffect")}
            disabled={busy}
            value={effect}
            options={EFFECT_OPTIONS.map((value) => ({ value, label: effectLabel(locale, value) }))}
            onChange={setEffect}
          />
        </label>
      </div>
      <SwitchRow
        id="atk-light-colorful"
        label={t(locale, "kb.atkColorful")}
        value={colorful}
        disabled={busy || effect === 0}
        onChange={setColorful}
      />
      {!colorful && effect !== 0 ? (
        <div className="keyboard-fields">
          <div className="keyboard-field">
            <span>{t(locale, "kb.atkColor")}</span>
            <ColorPicker
              id="atk-light-color"
              ariaLabel={t(locale, "kb.atkColor")}
              value={color}
              disabled={busy}
              onChange={setColor}
            />
          </div>
        </div>
      ) : null}
      <StepperSlider
        id="atk-light-brightness"
        label={t(locale, "kb.atkBrightness")}
        value={brightness}
        min={0}
        max={255}
        step={1}
        scale={["0", "", "255"]}
        formatValue={(v) => String(v)}
        disabled={busy || effect === 0}
        onCommit={setBrightness}
      />
      <StepperSlider
        id="atk-light-speed"
        label={t(locale, "kb.atkSpeed")}
        value={speed}
        min={0}
        max={255}
        step={1}
        scale={["0", "", "255"]}
        formatValue={(v) => String(v)}
        disabled={busy || effect === 0}
        onCommit={setSpeed}
      />
      <button
        type="button"
        className="om-btn is-primary"
        disabled={busy}
        onClick={() => void send({
          kind: "atkLight",
          config: { effect, speed, brightness, colorful, color: hexToRgb(color) },
        })}
      >
        {t(locale, "kb.aulaApplyLight")}
      </button>
    </Card>
  );
}

function ZoneLightingCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const [zone, setZone] = useState<AtkLightZone>(ATK_LIGHT_ZONE.logo);
  const current = atk.zoneLights[zone] ?? null;
  const [effect, setEffect] = useState(current?.effect ?? 1);
  const [colorful, setColorful] = useState(current?.colorful ?? true);
  const [color, setColor] = useState(current ? rgbToHex(current.color) : "#ffffff");
  const [brightness, setBrightness] = useState(current?.brightness ?? 180);
  const [speed, setSpeed] = useState(current?.speed ?? 128);

  useEffect(() => {
    if (!current) return;
    setEffect(current.effect);
    setColorful(current.colorful);
    setColor(rgbToHex(current.color));
    setBrightness(current.brightness);
    setSpeed(current.speed);
  }, [current]);

  return (
    <Card title={t(locale, "kb.atkZoneTitle")} hidden={hidden}>
      <Segmented
        id="atk-zone-select"
        ariaLabel={t(locale, "kb.atkZoneTitle")}
        disabled={busy}
        value={zone}
        options={ZONE_OPTIONS.map((entry) => ({ value: entry.zone, label: t(locale, entry.labelKey) }))}
        onChange={setZone}
      />
      <div className="keyboard-selection-actions">
        <button
          type="button"
          className="om-btn is-sm"
          disabled={busy}
          onClick={() => void send({ kind: "atkReadZoneLight", zone })}
        >
          {t(locale, "kb.atkReadZone")}
        </button>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkEffect")}</span>
          <OptionMenu
            id="atk-zone-effect"
            ariaLabel={t(locale, "kb.atkEffect")}
            disabled={busy}
            value={effect}
            options={EFFECT_OPTIONS.map((value) => ({ value, label: effectLabel(locale, value) }))}
            onChange={setEffect}
          />
        </label>
      </div>
      <SwitchRow
        id="atk-zone-colorful"
        label={t(locale, "kb.atkColorful")}
        value={colorful}
        disabled={busy || effect === 0}
        onChange={setColorful}
      />
      {!colorful && effect !== 0 ? (
        <div className="keyboard-fields">
          <div className="keyboard-field">
            <span>{t(locale, "kb.atkColor")}</span>
            <ColorPicker
              id="atk-zone-color"
              ariaLabel={t(locale, "kb.atkColor")}
              value={color}
              disabled={busy}
              onChange={setColor}
            />
          </div>
        </div>
      ) : null}
      <StepperSlider
        id="atk-zone-brightness"
        label={t(locale, "kb.atkBrightness")}
        value={brightness}
        min={0}
        max={255}
        step={1}
        scale={["0", "", "255"]}
        formatValue={(v) => String(v)}
        disabled={busy || effect === 0}
        onCommit={setBrightness}
      />
      <StepperSlider
        id="atk-zone-speed"
        label={t(locale, "kb.atkSpeed")}
        value={speed}
        min={0}
        max={255}
        step={1}
        scale={["0", "", "255"]}
        formatValue={(v) => String(v)}
        disabled={busy || effect === 0}
        onCommit={setSpeed}
      />
      <button
        type="button"
        className="om-btn is-primary"
        disabled={busy}
        onClick={() => void send({
          kind: "atkZoneLight",
          zone,
          light: { effect, colorful, brightness, speed, color: hexToRgb(color) },
        })}
      >
        {t(locale, "kb.atkApplyZone")}
      </button>
    </Card>
  );
}

function PerKeyLightingCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const { capabilities, keyLights } = atk;
  if (!capabilities.hasMatrix || capabilities.cols === null) return null;
  const cols = capabilities.cols;

  const [selected, setSelected] = useState<ReadonlyArray<{ row: number; col: number }>>([{ row: 0, col: 0 }]);
  const selectedSet = useMemo(() => new Set(selected.map((ref) => atkKeyId(ref.row, ref.col))), [selected]);
  const primary = selected[0] ?? { row: 0, col: 0 };
  const primaryIdx = atkKeyIndex(primary.row, primary.col, cols);
  const [color, setColor] = useState(keyLights[primaryIdx] ? rgbToHex(keyLights[primaryIdx]!) : "#ff5500");

  useEffect(() => {
    const rgb = keyLights[primaryIdx];
    if (rgb) setColor(rgbToHex(rgb));
  }, [keyLights, primaryIdx]);

  const toggle = (row: number, col: number): void => {
    setSelected((prev) => {
      const exists = prev.some((ref) => ref.row === row && ref.col === col);
      const next = exists ? prev.filter((ref) => ref.row !== row || ref.col !== col) : [...prev, { row, col }];
      return next.length > 0 ? next : [{ row, col }];
    });
  };

  return (
    <Card title={t(locale, "kb.atkPerKeyTitle")} note={t(locale, "kb.atkPerKeyNote")} hidden={hidden}>
      <AtkMatrixDeck
        atk={atk}
        locale={locale}
        selected={selectedSet}
        disabled={busy}
        ariaLabel={t(locale, "kb.atkPerKeyTitle")}
        swatch={(_row, _col, index) => keyLights[index] ?? null}
        onToggle={toggle}
      />
      <div className="keyboard-fields">
        <div className="keyboard-field">
          <span>{t(locale, "kb.atkColor")}</span>
          <ColorPicker
            id="atk-perkey-color"
            ariaLabel={t(locale, "kb.atkColor")}
            value={color}
            disabled={busy}
            onChange={setColor}
          />
        </div>
      </div>
      <div className="keyboard-selection-actions">
        <button
          type="button"
          className="om-btn is-sm"
          disabled={busy}
          onClick={() => void send({ kind: "atkReadKeyLight", key: primaryIdx })}
        >
          {t(locale, "kb.atkReadKeyColor")}
        </button>
        <button
          type="button"
          className="om-btn is-primary"
          disabled={busy}
          onClick={() => void send({
            kind: "atkKeyLight",
            keys: selected.map((ref) => atkKeyIndex(ref.row, ref.col, cols)),
            color: hexToRgb(color),
          })}
        >
          {t(locale, "kb.atkApplyPerKey")}
        </button>
      </div>
    </Card>
  );
}

function AdvancedKeysCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const [slot, setSlot] = useState(0);
  const current = atk.advancedKeys[slot] ?? null;
  const [mode, setMode] = useState<number>(current?.mode ?? ATK_ADVANCED_MODE.none);
  const [point, setPoint] = useState(current?.point ?? 1.0);
  const [rt, setRt] = useState(current?.rt ?? false);
  const [k1Row, setK1Row] = useState(current?.key1[0] ?? 2);
  const [k1Col, setK1Col] = useState(current?.key1[1] ?? 1);
  const [k2Row, setK2Row] = useState(current?.key2[0] ?? 2);
  const [k2Col, setK2Col] = useState(current?.key2[1] ?? 3);
  const [layer, setLayer] = useState(current?.layer ?? 0);
  const [triggerDelay, setTriggerDelay] = useState(0);
  const [keyDelay, setKeyDelay] = useState(0);

  useEffect(() => {
    if (!current) return;
    setMode(current.mode);
    setPoint(current.point);
    setRt(current.rt);
    setK1Row(current.key1[0]);
    setK1Col(current.key1[1]);
    setK2Row(current.key2[0]);
    setK2Col(current.key2[1]);
    setLayer(current.layer);
  }, [current]);

  return (
    <Card title={t(locale, "kb.atkAdvancedTitle")} note={t(locale, "kb.atkAdvancedNote")} hidden={hidden}>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkSlot")}</span>
          <OptionMenu
            id="atk-adv-slot"
            ariaLabel={t(locale, "kb.atkSlot")}
            disabled={busy}
            value={slot}
            options={Array.from({ length: ATK_ADVANCED_SLOTS }, (_, index) => ({
              value: index,
              label: tp(locale, "kb.atkSlotN", { n: index + 1 }),
            }))}
            onChange={setSlot}
          />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvMode")}</span>
          <OptionMenu
            id="atk-adv-mode"
            ariaLabel={t(locale, "kb.atkAdvMode")}
            disabled={busy}
            value={mode}
            options={ADVANCED_MODE_OPTIONS.map((entry) => ({
              value: entry.mode,
              label: t(locale, entry.labelKey),
            }))}
            onChange={setMode}
          />
        </label>
      </div>
      <div className="keyboard-selection-actions">
        <button type="button" className="om-btn is-sm" disabled={busy} onClick={() => void send({ kind: "atkReadAdvanced", index: slot })}>
          {t(locale, "kb.atkReadSlot")}
        </button>
        <button type="button" className="om-btn is-sm" disabled={busy} onClick={() => void send({ kind: "atkReadAllAdvanced" })}>
          {t(locale, "kb.atkReadAllSlots")}
        </button>
      </div>

      <StepperSlider
        id="atk-adv-point"
        label={t(locale, "kb.atkAdvPoint")}
        value={clampMm(point, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax)}
        min={0}
        max={ATK_DEFAULT_TRAVEL_BOUNDS.travelMax}
        step={0.05}
        scale={["0.00", "", "4.00"]}
        formatValue={millimetres}
        disabled={busy}
        onCommit={setPoint}
      />
      <SwitchRow
        id="atk-adv-rt"
        label={t(locale, "kb.atkRtEnabled")}
        value={rt}
        disabled={busy}
        onChange={setRt}
      />

      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvKey1")}</span>
          <input type="number" min={0} max={255} value={k1Row} disabled={busy} onChange={(e) => setK1Row(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkCol")}</span>
          <input type="number" min={0} max={255} value={k1Col} disabled={busy} onChange={(e) => setK1Col(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvKey2")}</span>
          <input type="number" min={0} max={255} value={k2Row} disabled={busy} onChange={(e) => setK2Row(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkCol")}</span>
          <input type="number" min={0} max={255} value={k2Col} disabled={busy} onChange={(e) => setK2Col(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvLayer")}</span>
          <input type="number" min={0} max={7} value={layer} disabled={busy} onChange={(e) => setLayer(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvTriggerDelay")}</span>
          <input type="number" min={0} max={65535} value={triggerDelay} disabled={busy} onChange={(e) => setTriggerDelay(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkAdvKeyDelay")}</span>
          <input type="number" min={0} max={65535} value={keyDelay} disabled={busy} onChange={(e) => setKeyDelay(Math.max(0, Number(e.currentTarget.value) || 0))} />
        </label>
      </div>

      <div className="keyboard-selection-actions">
        <button
          type="button"
          className="om-btn is-primary"
          disabled={busy}
          onClick={() => void send({
            kind: "atkSetAdvanced",
            index: slot,
            write: {
              mode,
              point,
              rt,
              key1: [k1Row, k1Col],
              key2: [k2Row, k2Col],
              layer,
              triggerDelay,
              keyDelay,
            },
          })}
        >
          {t(locale, "kb.atkApplySlot")}
        </button>
        <button
          type="button"
          className="om-btn"
          disabled={busy}
          onClick={() => void send({ kind: "atkClearAdvanced", index: slot })}
        >
          {t(locale, "kb.atkClearSlot")}
        </button>
      </div>
    </Card>
  );
}

function TapDanceDksCard({
  atk,
  locale,
  busy,
  hidden,
}: {
  atk: AtkKeyboardWorkspace;
  locale: InterfaceLocale;
  busy: boolean;
  hidden: boolean;
}): ReactNode {
  const [kind, setKind] = useState<"mt" | "tgl" | "dks">("mt");
  const [slot, setSlot] = useState(0);
  const [tap, setTap] = useState(0x04);
  const [hold, setHold] = useState(0xe0);
  const [delayMs, setDelayMs] = useState(200);
  const [dksCodes, setDksCodes] = useState<[number, number, number, number]>([0x04, 0x05, 0, 0]);
  const [top, setTop] = useState(0.5);
  const [bottom, setBottom] = useState(3.2);

  const submit = (): void => {
    if (kind === "mt") {
      void send({ kind: "atkSetMt", index: slot, tap, hold, delayMs });
    } else if (kind === "tgl") {
      void send({ kind: "atkSetTgl", index: slot, key: tap, delayMs });
    } else {
      void send({ kind: "atkSetDks", index: slot, codes: dksCodes, top, bottom });
    }
  };

  return (
    <Card title={t(locale, "kb.atkTapDanceTitle")} note={t(locale, "kb.atkTapDanceNote")} hidden={hidden}>
      <Segmented
        id="atk-td-kind"
        ariaLabel={t(locale, "kb.atkTapDanceTitle")}
        disabled={busy}
        value={kind}
        options={[
          { value: "mt", label: t(locale, "kb.atkTdMt") },
          { value: "tgl", label: t(locale, "kb.atkTdTgl") },
          { value: "dks", label: t(locale, "kb.atkTdDks") },
        ]}
        onChange={setKind}
      />
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.atkSlot")}</span>
          <OptionMenu
            id="atk-td-slot"
            ariaLabel={t(locale, "kb.atkSlot")}
            disabled={busy}
            value={slot}
            options={Array.from({ length: ATK_ADVANCED_SLOTS }, (_, index) => ({
              value: index,
              label: tp(locale, "kb.atkSlotN", { n: index + 1 }),
            }))}
            onChange={setSlot}
          />
        </label>
      </div>

      {kind === "mt" ? (
        <div className="keyboard-fields">
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkTapCode")}</span>
            <input type="number" min={0} max={255} value={tap} disabled={busy} onChange={(e) => setTap(Math.min(255, Math.max(0, Number(e.currentTarget.value) || 0)))} />
          </label>
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkHoldCode")}</span>
            <input type="number" min={0} max={255} value={hold} disabled={busy} onChange={(e) => setHold(Math.min(255, Math.max(0, Number(e.currentTarget.value) || 0)))} />
          </label>
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkDelayMs")}</span>
            <input type="number" min={0} max={65535} value={delayMs} disabled={busy} onChange={(e) => setDelayMs(Math.min(65535, Math.max(0, Number(e.currentTarget.value) || 0)))} />
          </label>
        </div>
      ) : null}

      {kind === "tgl" ? (
        <div className="keyboard-fields">
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkToggleCode")}</span>
            <input type="number" min={0} max={255} value={tap} disabled={busy} onChange={(e) => setTap(Math.min(255, Math.max(0, Number(e.currentTarget.value) || 0)))} />
          </label>
          <label className="keyboard-field">
            <span>{t(locale, "kb.atkDelayMs")}</span>
            <input type="number" min={0} max={65535} value={delayMs} disabled={busy} onChange={(e) => setDelayMs(Math.min(65535, Math.max(0, Number(e.currentTarget.value) || 0)))} />
          </label>
        </div>
      ) : null}

      {kind === "dks" ? (
        <>
          <div className="keyboard-fields">
            {dksCodes.map((code, step) => (
              <label className="keyboard-field" key={step}>
                <span>{tp(locale, "kb.atkDksCode", { n: step + 1 })}</span>
                <input
                  type="number"
                  min={0}
                  max={255}
                  value={code}
                  disabled={busy}
                  onChange={(e) => {
                    const value = Math.min(255, Math.max(0, Number(e.currentTarget.value) || 0));
                    const next: [number, number, number, number] = [...dksCodes];
                    next[step] = value;
                    setDksCodes(next);
                  }}
                />
              </label>
            ))}
          </div>
          <StepperSlider
            id="atk-dks-top"
            label={t(locale, "kb.atkDksTop")}
            value={clampMm(top, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax)}
            min={0}
            max={ATK_DEFAULT_TRAVEL_BOUNDS.travelMax}
            step={0.05}
            scale={["0.00", "", "4.00"]}
            formatValue={millimetres}
            disabled={busy}
            onCommit={setTop}
          />
          <StepperSlider
            id="atk-dks-bottom"
            label={t(locale, "kb.atkDksBottom")}
            value={clampMm(bottom, 0, ATK_DEFAULT_TRAVEL_BOUNDS.travelMax)}
            min={0}
            max={ATK_DEFAULT_TRAVEL_BOUNDS.travelMax}
            step={0.05}
            scale={["0.00", "", "4.00"]}
            formatValue={millimetres}
            disabled={busy}
            onCommit={setBottom}
          />
        </>
      ) : null}

      {atk.lastTapDanceNote ? (
        <p className="setting-note" role="status">
          {tp(locale, "kb.atkLastWrite", { note: atk.lastTapDanceNote })}
        </p>
      ) : null}

      <button type="button" className="om-btn is-primary" disabled={busy} onClick={submit}>
        {t(locale, "kb.atkSendWriteOnly")}
      </button>
    </Card>
  );
}

/** ATK / MADLIONS / EDGE / RS / VELOTA Hall-effect keyboard panel. */
export function AtkKeyboardPanel({ snapshot }: { snapshot: ControlSnapshot }): ReactNode {
  const keyboard = snapshot.keyboard;
  if (!keyboard) return null;
  const locale = snapshot.preferences.locale;
  const atk = keyboard.workspace.atk ?? null;
  const busy = keyboard.trigger.busy;
  const tab = snapshot.workspaceTab;

  return (
    <section className="keyboard-panel" data-workspace-host role="tabpanel" aria-labelledby={`workspace-tab-${tab}`}>
      {keyboard.trigger.statusText ? (
        <output className="keyboard-status" role="status">
          {displayText(locale, keyboard.trigger.statusText)}
        </output>
      ) : null}
      <p className="setting-note setting-note-warning keychron-notice">{t(locale, "kb.atkCaveatUnverified")}</p>
      {atk ? (
        <>
          <IdentityCard atk={atk} locale={locale} busy={busy} hidden={tab !== "overview"} name={keyboard.name} />
          <FeaturesCard atk={atk} locale={locale} busy={busy} hidden={tab !== "overview"} />
          <PollingAndDeadZoneCard atk={atk} locale={locale} busy={busy} hidden={tab !== "performance"} />
          <TriggerCard atk={atk} locale={locale} busy={busy} hidden={tab !== "performance"} />
          <KeymapCard atk={atk} locale={locale} busy={busy} hidden={tab !== "buttons"} />
          <BacklampCard atk={atk} locale={locale} busy={busy} hidden={tab !== "lighting"} />
          <ZoneLightingCard atk={atk} locale={locale} busy={busy} hidden={tab !== "lighting"} />
          <PerKeyLightingCard atk={atk} locale={locale} busy={busy} hidden={tab !== "lighting"} />
          <AdvancedKeysCard atk={atk} locale={locale} busy={busy} hidden={tab !== "advanced"} />
          <TapDanceDksCard atk={atk} locale={locale} busy={busy} hidden={tab !== "advanced"} />
        </>
      ) : (
        <Card title={keyboard.name} hidden={tab !== "overview"}>
          <p className="setting-note">{t(locale, busy ? "kb.keychronLoading" : "kb.keychronNoData")}</p>
        </Card>
      )}
    </section>
  );
}
