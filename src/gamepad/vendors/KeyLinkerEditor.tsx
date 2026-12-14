/**
 * KeyLinker BLE GATT editor (RGB zones, sticks/curves, triggers, vibration/sleep, remap).
 * GearPulse is licensed under AGPL-3.0-or-later.
 */

import { CheckCircle2, Palette, Power, RotateCcw, Sliders, Upload, Zap } from "lucide-react";
import { useState, type ReactNode } from "react";
import { SwitchButton } from "../../shared/ui";
import {
  CURVE_PRESETS,
  SLEEP_NEVER_MINUTES,
  evaluatePiecewiseCurve,
  hexToRgbTuple,
  matchCurvePreset,
  rgbTupleToHex,
} from "./api";
import type { VendorMessages } from "./i18n";
import type {
  KeyLinkerConfig,
  KeyLinkerPatch,
  KeyLinkerStickConfig,
  KeyLinkerTriggerConfig,
} from "./types";

export type KeyLinkerTabId = "rgb" | "sticks" | "triggers" | "power" | "remap";
type TabId = KeyLinkerTabId;

interface KeyLinkerEditorProps {
  readonly t: VendorMessages;
  readonly initial: KeyLinkerConfig;
  readonly previous: KeyLinkerConfig | null;
  readonly draft: KeyLinkerConfig;
  readonly writesBlocked: boolean;
  readonly busy: boolean;
  readonly verifiedState: "idle" | "verified" | "mismatch" | "restored";
  readonly onChangeDraft: (next: KeyLinkerConfig) => void;
  readonly onApply: (patch: KeyLinkerPatch) => void;
  readonly onRestorePrevious: () => void;
  readonly onRevertInitial: () => void;
  readonly initialTab?: TabId;
}

const SLEEP_OPTIONS = [1, 5, 10, 20, 30, 60, SLEEP_NEVER_MINUTES] as const;

const COMMON_REMAP_CODES: ReadonlyArray<{ code: number; label: string }> = [
  { code: 1, label: "A" },
  { code: 2, label: "B" },
  { code: 3, label: "X" },
  { code: 4, label: "Y" },
  { code: 5, label: "L1 (LB)" },
  { code: 6, label: "R1 (RB)" },
  { code: 7, label: "L2 (LT)" },
  { code: 8, label: "R2 (RT)" },
  { code: 9, label: "Select / View" },
  { code: 10, label: "Start / Menu" },
  { code: 11, label: "L3" },
  { code: 12, label: "R3" },
  { code: 13, label: "D-Pad Down" },
  { code: 14, label: "D-Pad Up" },
  { code: 15, label: "D-Pad Right" },
  { code: 16, label: "D-Pad Left" },
  { code: 20, label: "L4" },
  { code: 21, label: "R4" },
  { code: 103, label: "M1" },
  { code: 104, label: "M2" },
  { code: 105, label: "M3" },
  { code: 106, label: "M4" },
  { code: 2048, label: "Disabled" },
];

function CurvePreviewSvg({ curve }: { readonly curve: readonly [number, number, number, number] }): ReactNode {
  const pts: string[] = [];
  for (let x = 0; x <= 255; x += 15) {
    const y = evaluatePiecewiseCurve(x, curve);
    const sx = (x / 255) * 96 + 8;
    const sy = 104 - (y / 255) * 96;
    pts.push(`${sx.toFixed(1)},${sy.toFixed(1)}`);
  }
  const endY = 104 - (evaluatePiecewiseCurve(255, curve) / 255) * 96;
  pts.push(`104.0,${endY.toFixed(1)}`);

  return (
    <svg className="gpv-curve-svg" viewBox="0 0 112 112" aria-hidden="true">
      <line x1="8" y1="104" x2="104" y2="8" stroke="var(--line-2)" strokeDasharray="3 3" strokeWidth="1" />
      <polyline fill="none" stroke="var(--accent)" strokeWidth="2.2" points={pts.join(" ")} />
    </svg>
  );
}

export function KeyLinkerEditor({
  t,
  initial,
  previous,
  draft,
  writesBlocked,
  busy,
  verifiedState,
  onChangeDraft,
  onApply,
  onRestorePrevious,
  onRevertInitial,
  initialTab = "rgb",
}: KeyLinkerEditorProps): ReactNode {
  const [tab, setTab] = useState<TabId>(initialTab);

  const tabs: Array<{ id: TabId; label: string; available: boolean }> = [
    { id: "rgb", label: t.tabs.rgb, available: Boolean(draft.lights) },
    { id: "sticks", label: t.tabs.sticks, available: Boolean(draft.sticks) },
    { id: "triggers", label: t.tabs.triggers, available: Boolean(draft.triggers) },
    { id: "power", label: t.tabs.power, available: Boolean(draft.motors) },
    { id: "remap", label: t.tabs.remap, available: Boolean(draft.remap) },
  ];

  const handleApplyAll = (): void => {
    const patch: KeyLinkerPatch = {};
    if (draft.lights) patch.lights = draft.lights;
    if (draft.sticks) patch.sticks = draft.sticks;
    if (draft.triggers) patch.triggers = draft.triggers;
    if (draft.motors) patch.motors = draft.motors;
    if (draft.remap) patch.remap = draft.remap;
    onApply(patch);
  };

  const updateStick = (side: "left" | "right", updater: (s: KeyLinkerStickConfig) => KeyLinkerStickConfig): void => {
    if (!draft.sticks) return;
    onChangeDraft({
      ...draft,
      sticks: {
        ...draft.sticks,
        [side]: updater(draft.sticks[side]),
      },
    });
  };

  const updateTrigger = (
    side: "left" | "right",
    updater: (tr: KeyLinkerTriggerConfig) => KeyLinkerTriggerConfig,
  ): void => {
    if (!draft.triggers) return;
    onChangeDraft({
      ...draft,
      triggers: {
        ...draft.triggers,
        [side]: updater(draft.triggers[side]),
      },
    });
  };

  return (
    <div className="hub-card">
      <div className="gpv-toolbar">
        <div>
          <strong>{t.ble.connectedTo(draft.address)}</strong>
          {verifiedState === "verified" ? (
            <div className="hub-control-hint" style={{ color: "var(--ok)" }}>
              <CheckCircle2 size={13} style={{ verticalAlign: "-2px", marginRight: 4 }} />
              {t.actions.verifiedReadback}
            </div>
          ) : verifiedState === "mismatch" ? (
            <div className="hub-control-hint" style={{ color: "var(--bad)" }}>
              {t.actions.mismatchReadback}
            </div>
          ) : verifiedState === "restored" ? (
            <div className="hub-control-hint" style={{ color: "var(--ok)" }}>
              {t.actions.restored}
            </div>
          ) : null}
        </div>
        <div className="gpv-actions">
          <button
            type="button"
            className="gpv-btn"
            disabled={writesBlocked || busy || !previous}
            onClick={onRestorePrevious}
          >
            <RotateCcw size={14} aria-hidden="true" />
            {t.actions.restorePrev}
          </button>
          <button
            type="button"
            className="gpv-btn"
            disabled={writesBlocked || busy || JSON.stringify(draft) === JSON.stringify(initial)}
            onClick={onRevertInitial}
          >
            {t.actions.revertInitial}
          </button>
          <button
            type="button"
            className="gpv-btn gpv-btn--primary"
            disabled={writesBlocked || busy}
            onClick={handleApplyAll}
          >
            <Upload size={14} aria-hidden="true" />
            {busy ? t.actions.applying : t.actions.apply}
          </button>
        </div>
      </div>

      <div className="gpv-tabs" role="tablist">
        {tabs.map((item) => (
          <button
            key={item.id}
            type="button"
            role="tab"
            aria-selected={tab === item.id}
            disabled={!item.available}
            className={`hub-choice ${tab === item.id ? "is-active" : ""}`}
            onClick={() => setTab(item.id)}
          >
            {item.label}
          </button>
        ))}
      </div>

      {tab === "rgb" && draft.lights ? (
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Palette size={14} aria-hidden="true" />
              {t.tabs.rgb}
            </span>
          </div>
          <div className="gpv-grid-2">
            {draft.lights.zones.map((zone, idx) => (
              <div key={idx} className="gpv-zone-card">
                <div className="gpv-color-row">
                  <strong>{t.rgb.zone(idx)}</strong>
                  <input
                    type="color"
                    className="gpv-color-input"
                    value={rgbTupleToHex(zone.color)}
                    onInput={(e) => {
                      const rgb = hexToRgbTuple((e.currentTarget as HTMLInputElement).value);
                      if (!rgb || !draft.lights) return;
                      const zones = draft.lights.zones.map((z, i) => (i === idx ? { ...z, color: rgb } : z));
                      onChangeDraft({ ...draft, lights: { zones } });
                    }}
                  />
                </div>
                <div className="gpv-color-row">
                  <span className="hub-control-hint">{t.rgb.breathing}</span>
                  <SwitchButton
                    value={zone.breathing}
                    label={t.rgb.breathing}
                    onChange={(next) => {
                      if (!draft.lights) return;
                      const zones = draft.lights.zones.map((z, i) => (i === idx ? { ...z, breathing: next } : z));
                      onChangeDraft({ ...draft, lights: { zones } });
                    }}
                  />
                </div>
                <label className="hub-control-hint">
                  {t.rgb.brightness}: {Math.round((zone.brightness / 255) * 100)}%
                  <input
                    type="range"
                    min={0}
                    max={255}
                    value={zone.brightness}
                    onInput={(e) => {
                      const brightness = Number((e.currentTarget as HTMLInputElement).value);
                      if (!draft.lights) return;
                      const zones = draft.lights.zones.map((z, i) => (i === idx ? { ...z, brightness } : z));
                      onChangeDraft({ ...draft, lights: { zones } });
                    }}
                  />
                </label>
                {zone.breathing ? (
                  <label className="hub-control-hint">
                    {t.rgb.speed}: {zone.speed}
                    <input
                      type="range"
                      min={0}
                      max={2048}
                      step={16}
                      value={zone.speed}
                      onInput={(e) => {
                        const speed = Number((e.currentTarget as HTMLInputElement).value);
                        if (!draft.lights) return;
                        const zones = draft.lights.zones.map((z, i) => (i === idx ? { ...z, speed } : z));
                        onChangeDraft({ ...draft, lights: { zones } });
                      }}
                    />
                  </label>
                ) : null}
              </div>
            ))}
          </div>
        </div>
      ) : null}

      {tab === "sticks" && draft.sticks ? (
        <div className="hub-control-row">
          <div className="gpv-grid-2">
            {(["left", "right"] as const).map((side) => {
              const st = draft.sticks![side];
              const preset = matchCurvePreset(st.curve);
              return (
                <div key={side} className="gpv-zone-card">
                  <strong>{side === "left" ? t.sticks.left : t.sticks.right}</strong>
                  <div className="gpv-curve-wrap">
                    <CurvePreviewSvg curve={st.curve} />
                    <div style={{ flex: 1, minWidth: 150, display: "grid", gap: 8 }}>
                      <label className="hub-control-hint">
                        {t.sticks.innerDeadzone}: {st.inner}%
                        <input
                          type="range"
                          min={0}
                          max={Math.max(0, st.outer - 5)}
                          value={st.inner}
                          onInput={(e) =>
                            updateStick(side, (cur) => ({
                              ...cur,
                              inner: Number((e.currentTarget as HTMLInputElement).value),
                            }))
                          }
                        />
                      </label>
                      <label className="hub-control-hint">
                        {t.sticks.outerLimit}: {st.outer}%
                        <input
                          type="range"
                          min={Math.min(100, st.inner + 5)}
                          max={100}
                          value={st.outer}
                          onInput={(e) =>
                            updateStick(side, (cur) => ({
                              ...cur,
                              outer: Number((e.currentTarget as HTMLInputElement).value),
                            }))
                          }
                        />
                      </label>
                    </div>
                  </div>
                  <label className="gpv-color-row">
                    <span className="hub-control-hint">{t.sticks.preset}</span>
                    <select
                      className="gpv-select"
                      value={preset}
                      onChange={(e) => {
                        const key = (e.currentTarget as HTMLSelectElement).value;
                        const pts = CURVE_PRESETS[key];
                        if (pts) {
                          updateStick(side, (cur) => ({ ...cur, curve: [...pts] as [number, number, number, number] }));
                        }
                      }}
                    >
                      <option value="linear">{t.sticks.presets.linear}</option>
                      <option value="fast">{t.sticks.presets.fast}</option>
                      <option value="slow">{t.sticks.presets.slow}</option>
                      <option value="smooth">{t.sticks.presets.smooth}</option>
                      <option value="precise">{t.sticks.presets.precise}</option>
                      {preset === "custom" ? <option value="custom">{t.sticks.presets.custom}</option> : null}
                    </select>
                  </label>
                  <div className="gpv-color-row">
                    <span className="hub-control-hint">{t.sticks.invertX}</span>
                    <SwitchButton
                      value={st.invertX}
                      label={t.sticks.invertX}
                      onChange={(invertX) => updateStick(side, (cur) => ({ ...cur, invertX }))}
                    />
                  </div>
                  <div className="gpv-color-row">
                    <span className="hub-control-hint">{t.sticks.invertY}</span>
                    <SwitchButton
                      value={st.invertY}
                      label={t.sticks.invertY}
                      onChange={(invertY) => updateStick(side, (cur) => ({ ...cur, invertY }))}
                    />
                  </div>
                </div>
              );
            })}
          </div>
          <div className="gpv-color-row" style={{ marginTop: 6 }}>
            <span className="hub-control-hint">{t.sticks.swapSticks}</span>
            <SwitchButton
              value={draft.sticks.left.swap}
              label={t.sticks.swapSticks}
              onChange={(swap) =>
                onChangeDraft({
                  ...draft,
                  sticks: {
                    ...draft.sticks!,
                    left: { ...draft.sticks!.left, swap },
                    right: { ...draft.sticks!.right, swap },
                  },
                })
              }
            />
          </div>
        </div>
      ) : null}

      {tab === "triggers" && draft.triggers ? (
        <div className="hub-control-row">
          <div className="gpv-grid-2">
            {(["left", "right"] as const).map((side) => {
              const tr = draft.triggers![side];
              const innerPct = Math.round(tr.inner / 2);
              const outerPct = Math.round(tr.outer / 2);
              return (
                <div key={side} className="gpv-zone-card">
                  <strong>{side === "left" ? t.triggers.left : t.triggers.right}</strong>
                  <label className="hub-control-hint">
                    {t.triggers.innerDeadzone}: {innerPct}%
                    <input
                      type="range"
                      min={0}
                      max={Math.max(0, outerPct - 5)}
                      value={innerPct}
                      onInput={(e) => {
                        const pct = Number((e.currentTarget as HTMLInputElement).value);
                        updateTrigger(side, (cur) => ({ ...cur, inner: pct * 2 }));
                      }}
                    />
                  </label>
                  <label className="hub-control-hint">
                    {t.triggers.outerLimit}: {outerPct}%
                    <input
                      type="range"
                      min={Math.min(100, innerPct + 5)}
                      max={100}
                      value={outerPct}
                      onInput={(e) => {
                        const pct = Number((e.currentTarget as HTMLInputElement).value);
                        updateTrigger(side, (cur) => ({ ...cur, outer: pct * 2 }));
                      }}
                    />
                  </label>
                </div>
              );
            })}
          </div>
          <div className="gpv-color-row" style={{ marginTop: 6 }}>
            <span className="hub-control-hint">{t.triggers.swapTriggers}</span>
            <SwitchButton
              value={draft.triggers.left.swap}
              label={t.triggers.swapTriggers}
              onChange={(swap) =>
                onChangeDraft({
                  ...draft,
                  triggers: {
                    ...draft.triggers!,
                    left: { ...draft.triggers!.left, swap },
                    right: { ...draft.triggers!.right, swap },
                  },
                })
              }
            />
          </div>
        </div>
      ) : null}

      {tab === "power" && draft.motors ? (
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Zap size={14} aria-hidden="true" />
              {t.tabs.power}
            </span>
          </div>
          <div className="gpv-grid-2">
            {([0, 1] as const).map((idx) => (
              <label key={idx} className="gpv-zone-card hub-control-hint">
                <span>
                  {idx === 0 ? t.power.leftGrip : t.power.rightGrip}:{" "}
                  <strong>{Math.round((draft.motors!.motors[idx] / 255) * 100)}%</strong>
                </span>
                <input
                  type="range"
                  min={0}
                  max={255}
                  value={draft.motors!.motors[idx]}
                  onInput={(e) => {
                    const val = Number((e.currentTarget as HTMLInputElement).value);
                    const nextMotors = [...draft.motors!.motors] as [number, number, number, number];
                    nextMotors[idx] = val;
                    onChangeDraft({
                      ...draft,
                      motors: { ...draft.motors!, motors: nextMotors },
                    });
                  }}
                />
              </label>
            ))}
          </div>
          <div className="hub-control-head" style={{ marginTop: 8 }}>
            <span className="hub-control-title">
              <Power size={14} aria-hidden="true" />
              {t.power.sleepTimer}
            </span>
          </div>
          <div className="hub-choice-row">
            {SLEEP_OPTIONS.map((mins) => {
              const active =
                mins >= SLEEP_NEVER_MINUTES
                  ? draft.motors!.sleepMinutes >= SLEEP_NEVER_MINUTES
                  : draft.motors!.sleepMinutes === mins;
              return (
                <button
                  key={mins}
                  type="button"
                  className={`hub-choice ${active ? "is-active" : ""}`}
                  onClick={() =>
                    onChangeDraft({
                      ...draft,
                      motors: { ...draft.motors!, sleepMinutes: mins },
                    })
                  }
                >
                  {mins >= SLEEP_NEVER_MINUTES ? t.power.sleepNever : t.power.sleepMinutes(mins)}
                </button>
              );
            })}
          </div>
        </div>
      ) : null}

      {tab === "remap" && draft.remap ? (
        <div className="hub-control-row">
          <div className="hub-control-head">
            <span className="hub-control-title">
              <Sliders size={14} aria-hidden="true" />
              {t.tabs.remap}
            </span>
          </div>
          <div className="gpv-remap-grid">
            {draft.remap.buttons.map((physCode, idx) => {
              const physName = draft.remap!.buttonNames[idx] ?? `Code ${physCode}`;
              const curTarget = draft.remap!.targets[idx] ?? physCode;
              return (
                <div key={physCode} className="gpv-remap-row">
                  <span>
                    <strong>{physName}</strong>
                  </span>
                  <select
                    className="gpv-select"
                    value={curTarget}
                    onChange={(e) => {
                      const nextCode = Number((e.currentTarget as HTMLSelectElement).value);
                      const nextTargets = [...draft.remap!.targets];
                      nextTargets[idx] = nextCode;
                      onChangeDraft({
                        ...draft,
                        remap: { ...draft.remap!, targets: nextTargets },
                      });
                    }}
                  >
                    {!COMMON_REMAP_CODES.some((c) => c.code === physCode) ? (
                      <option value={physCode}>{physName}</option>
                    ) : null}
                    {COMMON_REMAP_CODES.map((opt) => (
                      <option key={opt.code} value={opt.code}>
                        {opt.code === physCode ? `${opt.label} (${t.remap.unchanged})` : opt.label}
                      </option>
                    ))}
                  </select>
                </div>
              );
            })}
          </div>
        </div>
      ) : null}
    </div>
  );
}
