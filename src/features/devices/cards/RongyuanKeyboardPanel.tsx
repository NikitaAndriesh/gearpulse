/**
 * Preact configuration panel for Rongyuan RY5088 (VID 0x3151 and rebrands) keyboards.
 *
 * Status: experimental - untested on hardware.
 */

import { useEffect, useState, type FormEvent, type ReactNode } from "react";
import * as control from "../../../device/controller";
import type { KeyboardCommand, KeyboardWorkspace } from "../../../device/keyboard-workspace";
import {
  RONGYUAN_DRIVER_STATUS,
  type RongyuanCommand,
  type RongyuanWorkspace,
} from "../../../device/rongyuan";
import {
  RONGYUAN_LED_BRIGHTNESS_MAX,
  RONGYUAN_LED_EFFECTS,
  RONGYUAN_LED_SPEED_MAX,
  RONGYUAN_MACRO_SLOT_COUNT,
  RONGYUAN_MAG_KEY_MODE,
  RONGYUAN_MAG_MAX_COUNT_V5,
  RONGYUAN_MAG_MIN_COUNT_V5,
  RONGYUAN_MAG_SUBOP,
  RONGYUAN_POLLING_RATES,
  RONGYUAN_USERPIC_LED_SLOTS,
  type RongyuanKeymapEntry,
  type RongyuanLedParams,
  type RongyuanLightingZone,
  type RongyuanMacroEvent,
  type RongyuanMagSubop,
} from "../../../device/rongyuan-protocol";
import type { ControlSnapshot } from "../../../device/types";
import { displayText, t, tp, type I18nKey } from "../../../i18n/index";
import { ColorPicker } from "../../../shared/ColorPicker";
import { OptionMenu, RateSlider, Segmented, StepperSlider, SwitchRow } from "../../../shared/ui";
import type { InterfaceLocale } from "../../settings/interface-preferences";

const POLLING_OPTIONS_HZ = RONGYUAN_POLLING_RATES.map((entry) => entry.hz).reverse();

const KEY_MODE_OPTIONS: ReadonlyArray<{ value: number; labelKey: I18nKey }> = [
  { value: RONGYUAN_MAG_KEY_MODE.normal, labelKey: "kb.ryKeyModeNormal" },
  { value: RONGYUAN_MAG_KEY_MODE.dks, labelKey: "kb.ryKeyModeDks" },
  { value: RONGYUAN_MAG_KEY_MODE.modTap, labelKey: "kb.ryKeyModeModTap" },
  { value: RONGYUAN_MAG_KEY_MODE.toggleHold, labelKey: "kb.ryKeyModeToggleHold" },
  { value: RONGYUAN_MAG_KEY_MODE.toggleDots, labelKey: "kb.ryKeyModeToggleDots" },
  { value: RONGYUAN_MAG_KEY_MODE.snapTap, labelKey: "kb.ryKeyModeSnapTap" },
];

function applyCommand(command: RongyuanCommand): Promise<void> {
  return control.applyKeyboardCommand(command as unknown as KeyboardCommand);
}

function rgbToHex(r: number, g: number, b: number): string {
  return `#${[r, g, b].map((c) => Math.max(0, Math.min(255, c)).toString(16).padStart(2, "0")).join("")}`;
}

function hexToRgb(hex: string): { r: number; g: number; b: number } {
  const clean = hex.replace(/^#/, "");
  if (!/^[0-9a-f]{6}$/i.test(clean)) return { r: 255, g: 255, b: 255 };
  return {
    r: Number.parseInt(clean.slice(0, 2), 16),
    g: Number.parseInt(clean.slice(2, 4), 16),
    b: Number.parseInt(clean.slice(4, 6), 16),
  };
}

function formatHidUsage(locale: InterfaceLocale, entry: RongyuanKeymapEntry): string {
  if (entry.kind === 0 && entry.usage === 0) return t(locale, "kb.ryUnassigned");
  if (entry.kind === 0) {
    if (entry.usage >= 0x04 && entry.usage <= 0x1d) {
      return String.fromCharCode(entry.usage + 0x3d);
    }
    if (entry.usage >= 0x1e && entry.usage <= 0x26) {
      return String(entry.usage - 0x1d);
    }
    if (entry.usage === 0x27) return "0";
    if (entry.usage >= 0x3a && entry.usage <= 0x45) return `F${entry.usage - 0x39}`;
    return `HID 0x${entry.usage.toString(16).padStart(2, "0").toUpperCase()}`;
  }
  return tp(locale, "kb.ryKeyKind", {
    kind: entry.kind,
    hex: entry.usage.toString(16).padStart(2, "0").toUpperCase(),
  });
}

function LightingZoneCard({
  locale,
  zone,
  title,
  params,
  disabled,
}: {
  locale: InterfaceLocale;
  zone: RongyuanLightingZone;
  title: string;
  params: RongyuanLedParams | null;
  disabled: boolean;
}): ReactNode {
  const [mode, setMode] = useState(params?.mode ?? 1);
  const [speed, setSpeed] = useState(params?.speed ?? 2);
  const [brightness, setBrightness] = useState(params?.brightness ?? RONGYUAN_LED_BRIGHTNESS_MAX);
  const [direction, setDirection] = useState(params?.direction ?? 0);
  const [dazzle, setDazzle] = useState(params?.dazzle ?? false);
  const [color, setColor] = useState(params ? rgbToHex(params.r, params.g, params.b) : "#ffffff");

  useEffect(() => {
    if (!params) return;
    setMode(params.mode);
    setSpeed(params.speed);
    setBrightness(params.brightness);
    setDirection(params.direction);
    setDazzle(params.dazzle);
    setColor(rgbToHex(params.r, params.g, params.b));
  }, [params]);

  const apply = () => {
    const { r, g, b } = hexToRgb(color);
    void applyCommand({
      kind: "rongyuanLighting",
      zone,
      params: { mode, speed, brightness, direction, dazzle, r, g, b },
    });
  };

  return (
    <article className="setting-card keyboard-workspace-card">
      <div className="setting-heading">
        <div>
          <h2>{title}</h2>
          <small className="setting-note">
            {t(locale, zone === "main" ? "kb.ryMainLightNote" : "kb.rySideLightNote")}
          </small>
        </div>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryEffectMode")}</span>
          <OptionMenu
            id={`rongyuan-light-mode-${zone}`}
            ariaLabel={t(locale, "kb.ryEffectMode")}
            value={mode}
            disabled={disabled}
            options={RONGYUAN_LED_EFFECTS.map((effect) => ({
              value: effect.id,
              label: displayText(locale, effect.label),
            }))}
            onChange={(next) => setMode(Number(next))}
          />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryDirection")}</span>
          <OptionMenu
            id={`rongyuan-light-dir-${zone}`}
            ariaLabel={t(locale, "kb.ryDirection")}
            value={direction}
            disabled={disabled || mode === 0}
            options={[
              { value: 0, label: t(locale, "kb.ryDir0") },
              { value: 1, label: t(locale, "kb.ryDir1") },
              { value: 2, label: t(locale, "kb.ryDir2") },
              { value: 3, label: t(locale, "kb.ryDir3") },
              { value: 4, label: t(locale, "kb.ryDir4") },
            ]}
            onChange={(next) => setDirection(Number(next))}
          />
        </label>
      </div>
      <SwitchRow
        id={`rongyuan-light-dazzle-${zone}`}
        label={t(locale, "kb.ryDazzle")}
        value={dazzle}
        disabled={disabled || mode === 0}
        onChange={setDazzle}
      />
      {!dazzle && mode !== 0 ? (
        <div className="keyboard-fields">
          <div className="keyboard-field">
            <span>{t(locale, "kb.expColor")}</span>
            <ColorPicker
              id={`rongyuan-light-color-${zone}`}
              ariaLabel={t(locale, "kb.ryRgbColor")}
              value={color}
              disabled={disabled}
              onChange={setColor}
            />
          </div>
        </div>
      ) : null}
      <StepperSlider
        id={`rongyuan-light-brightness-${zone}`}
        label={t(locale, "kb.expBrightness")}
        value={brightness}
        min={0}
        max={RONGYUAN_LED_BRIGHTNESS_MAX}
        step={1}
        scale={["0", "", String(RONGYUAN_LED_BRIGHTNESS_MAX)]}
        formatValue={(v) => String(v)}
        disabled={disabled || mode === 0}
        onCommit={setBrightness}
      />
      <StepperSlider
        id={`rongyuan-light-speed-${zone}`}
        label={t(locale, "kb.expSpeed")}
        value={speed}
        min={0}
        max={RONGYUAN_LED_SPEED_MAX}
        step={1}
        scale={["0", "", String(RONGYUAN_LED_SPEED_MAX)]}
        formatValue={(v) => String(v)}
        disabled={disabled || mode === 0}
        onCommit={setSpeed}
      />
      <button type="button" className="om-btn is-primary" disabled={disabled} onClick={apply}>
        {t(locale, "kb.ryApplyLighting")}
      </button>
    </article>
  );
}

function UserPicCard({
  locale,
  ry,
  disabled,
}: {
  locale: InterfaceLocale;
  ry: RongyuanWorkspace;
  disabled: boolean;
}): ReactNode {
  const [slot, setSlot] = useState(0);
  const [color, setColor] = useState("#ff0000");
  const current = ry.userPic?.[slot];

  useEffect(() => {
    if (current) setColor(rgbToHex(current.r, current.g, current.b));
  }, [slot, current]);

  const applySlot = () => {
    const base = ry.userPic
      ? ry.userPic.map((c) => ({ ...c }))
      : Array.from({ length: RONGYUAN_USERPIC_LED_SLOTS }, () => ({ r: 0, g: 0, b: 0 }));
    base[slot] = hexToRgb(color);
    void applyCommand({ kind: "rongyuanUserPicWrite", leds: base, layer: ry.userPicLayer });
  };

  const fillAll = () => {
    const rgb = hexToRgb(color);
    const leds = Array.from({ length: RONGYUAN_USERPIC_LED_SLOTS }, () => ({ ...rgb }));
    void applyCommand({ kind: "rongyuanUserPicWrite", leds, layer: ry.userPicLayer });
  };

  return (
    <article className="setting-card keyboard-workspace-card is-wide">
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.ryUserPicTitle")}</h2>
          <small className="setting-note">
            {t(locale, "kb.ryUserPicNote")}
          </small>
        </div>
        <button
          type="button"
          className="om-btn"
          disabled={disabled}
          onClick={() => void applyCommand({ kind: "rongyuanUserPicRead", layer: ry.userPicLayer })}
        >
          {t(locale, "kb.ryUserPicRead")}
        </button>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryLedSlot")}</span>
          <input
            type="number"
            min={0}
            max={RONGYUAN_USERPIC_LED_SLOTS - 1}
            value={slot}
            disabled={disabled}
            onChange={(event) => {
              const next = Number(event.currentTarget.value);
              if (Number.isInteger(next) && next >= 0 && next < RONGYUAN_USERPIC_LED_SLOTS) setSlot(next);
            }}
          />
        </label>
        <div className="keyboard-field">
          <span>{t(locale, "kb.rySlotColor")}</span>
          <ColorPicker
            id="rongyuan-userpic-color"
            ariaLabel={t(locale, "kb.rySlotColorAria")}
            value={color}
            disabled={disabled}
            onChange={setColor}
          />
        </div>
      </div>
      <div className="keyboard-inline-form">
        <button type="button" className="om-btn is-primary" disabled={disabled} onClick={applySlot}>
          {t(locale, "kb.ryWriteSlot")}
        </button>
        <button type="button" className="om-btn" disabled={disabled} onClick={fillAll}>
          {t(locale, "kb.ryFillAllSlots")}
        </button>
      </div>
    </article>
  );
}

function MagnetismCard({
  locale,
  ry,
  disabled,
}: {
  locale: InterfaceLocale;
  ry: RongyuanWorkspace;
  disabled: boolean;
}): ReactNode {
  const mag = ry.magnetism;
  const [slot, setSlot] = useState(0);
  const [subop, setSubop] = useState<Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>>(
    RONGYUAN_MAG_SUBOP.pressTravel,
  );
  const [count, setCount] = useState(400); // 2.000 mm in v5 0.005 mm counts
  const [keyMode, setKeyMode] = useState(0);

  const activeColumn =
    subop === RONGYUAN_MAG_SUBOP.pressTravel
      ? mag.pressTravel
      : subop === RONGYUAN_MAG_SUBOP.liftTravel
        ? mag.liftTravel
        : subop === RONGYUAN_MAG_SUBOP.rtPress
          ? mag.rtPress
          : mag.rtLift;

  const slotValue = activeColumn?.[slot];
  useEffect(() => {
    if (slotValue !== undefined) setCount(slotValue);
  }, [slot, subop, slotValue]);

  const slotMode = mag.keyModes?.[slot];
  useEffect(() => {
    if (slotMode !== undefined) setKeyMode(slotMode);
  }, [slot, slotMode]);

  return (
    <article id="keyboard-trigger-card" className="setting-card keyboard-workspace-card is-wide">
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.ryMagTitle")}</h2>
          <small className="setting-note">
            {t(locale, "kb.ryMagNote")}
          </small>
        </div>
        <button
          type="button"
          className="om-btn"
          disabled={disabled}
          onClick={() => void applyCommand({ kind: "rongyuanMagRead" })}
        >
          {t(locale, "kb.ryReadMag")}
        </button>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryParamColumn")}</span>
          <OptionMenu
            id="rongyuan-mag-subop"
            ariaLabel={t(locale, "kb.ryParamColumnAria")}
            value={subop}
            disabled={disabled}
            options={[
              { value: RONGYUAN_MAG_SUBOP.pressTravel, label: t(locale, "kb.rySubopPress") },
              { value: RONGYUAN_MAG_SUBOP.liftTravel, label: t(locale, "kb.rySubopLift") },
              { value: RONGYUAN_MAG_SUBOP.rtPress, label: t(locale, "kb.rySubopRtPress") },
              { value: RONGYUAN_MAG_SUBOP.rtLift, label: t(locale, "kb.rySubopRtLift") },
            ]}
            onChange={(next) => setSubop(Number(next) as Exclude<RongyuanMagSubop, typeof RONGYUAN_MAG_SUBOP.keyMode>)}
          />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryKeySlot")}</span>
          <input
            type="number"
            min={0}
            max={127}
            value={slot}
            disabled={disabled}
            onChange={(event) => {
              const v = Number(event.currentTarget.value);
              if (Number.isInteger(v) && v >= 0 && v < 128) setSlot(v);
            }}
          />
        </label>
      </div>
      <StepperSlider
        id="rongyuan-mag-count"
        label={t(locale, "kb.ryTravelLabel")}
        value={count}
        min={RONGYUAN_MAG_MIN_COUNT_V5}
        max={RONGYUAN_MAG_MAX_COUNT_V5}
        step={5}
        scale={["0.10 mm", "", "3.30 mm"]}
        formatValue={(v) => `${(v * 0.005).toFixed(3)} mm (${v})`}
        disabled={disabled}
        onCommit={(next) => {
          setCount(next);
          return applyCommand({ kind: "rongyuanMagSlotWrite", subop, slot, value: next });
        }}
      />
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryPerKeyMode")}</span>
          <OptionMenu
            id="rongyuan-mag-key-mode"
            ariaLabel={t(locale, "kb.ryPerKeyModeAria")}
            value={keyMode}
            disabled={disabled}
            options={KEY_MODE_OPTIONS.map((opt) => ({ value: opt.value, label: t(locale, opt.labelKey) }))}
            onChange={(next) => {
              const mode = Number(next);
              setKeyMode(mode);
              void applyCommand({ kind: "rongyuanMagKeyModeSlot", slot, mode });
            }}
          />
        </label>
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryGlobalMode")}</span>
          <OptionMenu
            id="rongyuan-mag-global-mode"
            ariaLabel={t(locale, "kb.ryGlobalModeAria")}
            value={mag.globalMode ?? 0}
            disabled={disabled}
            options={[
              { value: 0, label: t(locale, "kb.ryGlobalMode0") },
              { value: 1, label: t(locale, "kb.ryGlobalMode1") },
              { value: 2, label: t(locale, "kb.ryGlobalMode2") },
              { value: 3, label: t(locale, "kb.ryGlobalMode3") },
            ]}
            onChange={(next) => void applyCommand({ kind: "rongyuanMagGlobalMode", mode: Number(next) })}
          />
        </label>
      </div>
    </article>
  );
}

function KeymapCard({
  locale,
  ry,
  disabled,
}: {
  locale: InterfaceLocale;
  ry: RongyuanWorkspace;
  disabled: boolean;
}): ReactNode {
  const [slot, setSlot] = useState(0);
  const entry = ry.keymap?.[slot] ?? { kind: 0, modifier: 0, usage: 0, extra: 0 };
  const [kind, setKind] = useState(entry.kind);
  const [modifier, setModifier] = useState(entry.modifier);
  const [usage, setUsage] = useState(entry.usage);
  const [extra, setExtra] = useState(entry.extra);

  useEffect(() => {
    setKind(entry.kind);
    setModifier(entry.modifier);
    setUsage(entry.usage);
    setExtra(entry.extra);
  }, [slot, entry.kind, entry.modifier, entry.usage, entry.extra]);

  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (!ry.keymap) return;
    const next = ry.keymap.map((item, idx) =>
      idx === slot ? { kind, modifier, usage, extra } : item,
    );
    void applyCommand({ kind: "rongyuanKeymapWrite", entries: next, osLayer: ry.keymapOsLayer });
  };

  return (
    <article className="setting-card keyboard-workspace-card is-wide">
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.ryKeymapTitle")}</h2>
          <small className="setting-note">
            {t(locale, "kb.ryKeymapNote")}
          </small>
        </div>
        <button
          type="button"
          className="om-btn"
          disabled={disabled}
          onClick={() => void applyCommand({ kind: "rongyuanKeymapRead", osLayer: ry.keymapOsLayer })}
        >
          {t(locale, "kb.ryReadKeymap")}
        </button>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryOsLayer")}</span>
          <Segmented
            id="rongyuan-keymap-os"
            ariaLabel={t(locale, "kb.ryOsLayer")}
            disabled={disabled}
            value={ry.keymapOsLayer}
            options={[
              { value: 0, label: t(locale, "kb.ryOsLayer0") },
              { value: 1, label: t(locale, "kb.ryOsLayer1") },
              { value: 2, label: tp(locale, "kb.ryLayerN", { n: 2 }) },
              { value: 3, label: tp(locale, "kb.ryLayerN", { n: 3 }) },
            ]}
            onChange={(osLayer) => void applyCommand({ kind: "rongyuanKeymapRead", osLayer })}
          />
        </label>
      </div>
      {ry.keymap ? (
        <form className="keyboard-fields" onSubmit={submit}>
          <label className="keyboard-field">
            <span>{t(locale, "kb.ryKeymapSlot")}</span>
            <select value={slot} disabled={disabled} onChange={(e) => setSlot(Number(e.currentTarget.value))}>
              {ry.keymap.map((item, idx) => (
                <option key={idx} value={idx}>
                  {`#${idx} · ${formatHidUsage(locale, item)}`}
                </option>
              ))}
            </select>
          </label>
          <div className="keyboard-field-grid">
            <label className="keyboard-field">
              <span>{t(locale, "kb.ryFieldKind")}</span>
              <input type="number" min={0} max={255} value={kind} disabled={disabled} onChange={(e) => setKind(Number(e.currentTarget.value))} />
            </label>
            <label className="keyboard-field">
              <span>{t(locale, "kb.ryFieldModifier")}</span>
              <input type="number" min={0} max={255} value={modifier} disabled={disabled} onChange={(e) => setModifier(Number(e.currentTarget.value))} />
            </label>
            <label className="keyboard-field">
              <span>{t(locale, "kb.ryFieldHidUsage")}</span>
              <input type="number" min={0} max={255} value={usage} disabled={disabled} onChange={(e) => setUsage(Number(e.currentTarget.value))} />
            </label>
            <label className="keyboard-field">
              <span>{t(locale, "kb.ryFieldExtra")}</span>
              <input type="number" min={0} max={255} value={extra} disabled={disabled} onChange={(e) => setExtra(Number(e.currentTarget.value))} />
            </label>
          </div>
          <button type="submit" className="om-btn is-primary" disabled={disabled}>
            {t(locale, "kb.ryWriteKeymap")}
          </button>
        </form>
      ) : (
        <p className="keyboard-empty">{t(locale, "kb.ryKeymapEmpty")}</p>
      )}
    </article>
  );
}

function MacroCard({
  locale,
  ry,
  disabled,
}: {
  locale: InterfaceLocale;
  ry: RongyuanWorkspace;
  disabled: boolean;
}): ReactNode {
  const [slot, setSlot] = useState(ry.macroSlot);
  const [events, setEvents] = useState<RongyuanMacroEvent[]>(() => [...(ry.macroEvents ?? [])]);
  const [usage, setUsage] = useState(0x04);
  const [delayMs, setDelayMs] = useState(25);

  useEffect(() => {
    setSlot(ry.macroSlot);
    setEvents([...(ry.macroEvents ?? [])]);
  }, [ry.macroSlot, ry.macroEvents]);

  const addPair = () => {
    setEvents((prev) => [
      ...prev,
      { action: "down", hidUsage: usage, delayMs },
      { action: "up", hidUsage: usage, delayMs },
    ]);
  };

  return (
    <article className="setting-card keyboard-workspace-card is-wide">
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.ryMacroTitle")}</h2>
          <small className="setting-note">
            {t(locale, "kb.ryMacroNote")}
          </small>
        </div>
        <button
          type="button"
          className="om-btn"
          disabled={disabled}
          onClick={() => void applyCommand({ kind: "rongyuanMacroRead", slot })}
        >
          {t(locale, "kb.ryReadMacro")}
        </button>
      </div>
      <div className="keyboard-fields">
        <label className="keyboard-field">
          <span>{t(locale, "kb.ryMacroSlot")}</span>
          <select
            value={slot}
            disabled={disabled}
            onChange={(e) => {
              const next = Number(e.currentTarget.value);
              setSlot(next);
              void applyCommand({ kind: "rongyuanMacroRead", slot: next });
            }}
          >
            {Array.from({ length: RONGYUAN_MACRO_SLOT_COUNT }, (_, idx) => (
              <option key={idx} value={idx}>{tp(locale, "kb.ryMacroSlotN", { n: idx + 1 })}</option>
            ))}
          </select>
        </label>
        <div className="keyboard-field-grid">
          <label className="keyboard-field">
            <span>{t(locale, "kb.ryMacroUsage")}</span>
            <input type="number" min={4} max={255} value={usage} disabled={disabled} onChange={(e) => setUsage(Number(e.currentTarget.value))} />
          </label>
          <label className="keyboard-field">
            <span>{t(locale, "kb.ryMacroDelayMs")}</span>
            <input type="number" min={0} max={65535} value={delayMs} disabled={disabled} onChange={(e) => setDelayMs(Number(e.currentTarget.value))} />
          </label>
        </div>
        <div className="keyboard-inline-form">
          <button type="button" className="om-btn" disabled={disabled} onClick={addPair}>
            {t(locale, "kb.ryAppendTap")}
          </button>
          <button type="button" className="om-btn" disabled={disabled} onClick={() => setEvents([])}>
            {t(locale, "kb.ryClearEvents")}
          </button>
          <button
            type="button"
            className="om-btn is-primary"
            disabled={disabled}
            onClick={() => void applyCommand({ kind: "rongyuanMacroWrite", slot, events })}
          >
            {t(locale, "kb.rySaveMacro")}
          </button>
        </div>
        {events.length > 0 ? (
          <ol className="keyboard-actuation-slots">
            {events.map((ev, i) => (
              <li key={i}>
                <span>{tp(locale, "kb.ryMacroEvent", { action: ev.action.toUpperCase(), hex: ev.hidUsage.toString(16).padStart(2, "0").toUpperCase() })}</span>
                <strong>{`${ev.delayMs} ms`}</strong>
              </li>
            ))}
          </ol>
        ) : (
          <p className="setting-note">{t(locale, "kb.ryMacroEmpty")}</p>
        )}
      </div>
    </article>
  );
}

export function RongyuanKeyboardPanel({ snapshot }: { snapshot: ControlSnapshot }): ReactNode {
  const keyboard = snapshot.keyboard;
  const [confirmReset, setConfirmReset] = useState(false);

  if (!keyboard || (keyboard.family as string) !== "rongyuan") return null;

  const locale = snapshot.preferences.locale;
  const tab = snapshot.workspaceTab;
  const ry = (keyboard.workspace as KeyboardWorkspace & { rongyuan?: RongyuanWorkspace | null }).rongyuan ?? null;
  const busy = keyboard.trigger.busy;
  const faulted = Boolean(keyboard.faulted);
  const disabled = busy || faulted || !ry;
  const notReported = t(locale, "kb.notReported");
  const usbId = `${keyboard.vendorId.toString(16).padStart(4, "0")}:${keyboard.productId.toString(16).padStart(4, "0")}`.toUpperCase();

  return (
    <section className="keyboard-panel" data-workspace-host role="tabpanel" aria-labelledby={`workspace-tab-${tab}`}>
      {keyboard.trigger.statusText ? (
        <output className="keyboard-status" role="status">{displayText(locale, keyboard.trigger.statusText)}</output>
      ) : null}

      <p className="setting-note setting-note-warning">
        {tp(locale, "kb.ryDriverBanner", { status: displayText(locale, ry?.experimentalStatus ?? RONGYUAN_DRIVER_STATUS) })}
      </p>

      {faulted ? (
        <div className="mchose-fault" role="alert">
          <p className="setting-note">{t(locale, "kb.mchFaulted")}</p>
          <button type="button" className="om-btn" disabled={busy} onClick={() => void control.reconnectKeyboard()}>
            {t(locale, "kb.mchReconnect")}
          </button>
        </div>
      ) : null}

      {tab === "overview" ? (
        <>
          <article id="keyboard-card" className="setting-card keyboard-identity-card keyboard-workspace-card is-wide">
            <div className="setting-heading">
              <div>
                <h2>{keyboard.name}</h2>
                <small className="setting-note">
                  {t(locale, "kb.ryOverviewNote")}
                </small>
              </div>
              <button
                type="button"
                className="om-btn"
                disabled={busy || faulted}
                onClick={() => void applyCommand({ kind: "refresh" })}
              >
                {t(locale, "kb.refresh")}
              </button>
            </div>
            <dl className="keyboard-identity">
              <div>
                <dt>{t(locale, "kb.identityFirmware")}</dt>
                <dd>{displayText(locale, keyboard.identity.firmwareVersion ?? notReported)}</dd>
              </div>
              <div>
                <dt>{t(locale, "kb.boardId")}</dt>
                <dd>{displayText(locale, keyboard.identity.boardId !== null ? String(keyboard.identity.boardId) : notReported)}</dd>
              </div>
              <div>
                <dt>{t(locale, "kb.expUsbId")}</dt>
                <dd>{displayText(locale, usbId)}</dd>
              </div>
              <div>
                <dt>{t(locale, "kb.ryInternalProfile")}</dt>
                <dd>{displayText(locale, ry?.catalogRecord?.internalName ?? notReported)}</dd>
              </div>
            </dl>
          </article>

          {ry ? (
            <>
              <article className="setting-card keyboard-workspace-card">
                <div className="setting-heading">
                  <div>
                    <h2>{t(locale, "kb.ryOnboardProfile")}</h2>
                    <small className="setting-note">{t(locale, "kb.ryOnboardProfileNote")}</small>
                  </div>
                </div>
                <Segmented
                  id="rongyuan-profile"
                  ariaLabel={t(locale, "kb.ryOnboardProfile")}
                  disabled={disabled}
                  value={ry.activeProfile}
                  options={Array.from({ length: ry.profileCount }, (_, profile) => ({
                    value: profile,
                    label: tp(locale, "kb.ryProfileN", { n: profile + 1 }),
                  }))}
                  onChange={(profile) => void applyCommand({ kind: "rongyuanProfile", profile })}
                />
              </article>

              {ry.kbOptions ? (
                <article className="setting-card keyboard-workspace-card">
                  <div className="setting-heading">
                    <div>
                      <h2>{t(locale, "kb.rySystemOptions")}</h2>
                    </div>
                  </div>
                  <Segmented
                    id="rongyuan-os-mode"
                    ariaLabel={t(locale, "kb.ryOsModeAria")}
                    disabled={disabled}
                    value={ry.kbOptions.osMode}
                    options={[
                      { value: 0, label: t(locale, "kb.aulaSystemWin") },
                      { value: 1, label: t(locale, "kb.aulaSystemMac") },
                    ]}
                    onChange={(osMode) =>
                      void applyCommand({
                        kind: "rongyuanKbOptions",
                        options: { ...ry.kbOptions!, osMode },
                      })
                    }
                  />
                  <SwitchRow
                    id="rongyuan-win-lock"
                    label={t(locale, "kb.ryWinLock")}
                    value={ry.kbOptions.winLock}
                    disabled={disabled}
                    onChange={(winLock) =>
                      void applyCommand({
                        kind: "rongyuanKbOptions",
                        options: { ...ry.kbOptions!, winLock },
                      })
                    }
                  />
                </article>
              ) : null}

              <article className="setting-card keyboard-workspace-card is-wide">
                <div className="setting-heading">
                  <div>
                    <h2>{t(locale, "kb.ryFactoryReset")}</h2>
                    <small className="setting-note">{t(locale, "kb.ryFactoryResetNote")}</small>
                  </div>
                  {confirmReset ? (
                    <div className="keyboard-inline-form">
                      <button
                        type="button"
                        className="om-btn is-primary"
                        disabled={disabled}
                        onClick={() => {
                          setConfirmReset(false);
                          void applyCommand({ kind: "rongyuanFactoryReset" });
                        }}
                      >
                        {t(locale, "kb.ryConfirmReset")}
                      </button>
                      <button type="button" className="om-btn" disabled={disabled} onClick={() => setConfirmReset(false)}>
                        {t(locale, "common.cancel")}
                      </button>
                    </div>
                  ) : (
                    <button type="button" className="om-btn" disabled={disabled} onClick={() => setConfirmReset(true)}>
                      {t(locale, "kb.ryResetKeyboard")}
                    </button>
                  )}
                </div>
              </article>
            </>
          ) : null}
        </>
      ) : null}

      {tab === "performance" && ry ? (
        <>
          <article id="keyboard-polling-card" className="setting-card keyboard-workspace-card">
            <div className="setting-heading">
              <div>
                <h2>{t(locale, "kb.pollingRate")}</h2>
                <small className="setting-note">{t(locale, "kb.ryPollingNote")}</small>
              </div>
            </div>
            <RateSlider
              id="rongyuan-polling"
              locale={locale}
              options={POLLING_OPTIONS_HZ}
              valueHz={ry.pollingRateHz}
              label={t(locale, "kb.pollingRate")}
              disabled={disabled}
              onChange={(hz) => void applyCommand({ kind: "rongyuanPolling", hz })}
            />
          </article>

          {ry.debounceMs !== null ? (
            <article className="setting-card keyboard-workspace-card">
              <div className="setting-heading">
                <div><h2>{t(locale, "kb.ryDebounceTitle")}</h2></div>
              </div>
              <StepperSlider
                id="rongyuan-debounce"
                label={t(locale, "kb.ryDebounceLabel")}
                value={ry.debounceMs}
                min={0}
                max={50}
                step={1}
                scale={["0 ms", "", "50 ms"]}
                formatValue={(v) => `${v} ms`}
                disabled={disabled}
                onCommit={(ms) => applyCommand({ kind: "rongyuanDebounce", ms })}
              />
            </article>
          ) : null}

          {ry.sleepTimers ? (
            <article className="setting-card keyboard-workspace-card">
              <div className="setting-heading">
                <div>
                  <h2>{t(locale, "kb.rySleepTitle")}</h2>
                  <small className="setting-note">{t(locale, "kb.rySleepNote")}</small>
                </div>
              </div>
              <StepperSlider
                id="rongyuan-sleep-24g"
                label={t(locale, "kb.rySleep24g")}
                value={ry.sleepTimers.wirelessSleepSec}
                min={0}
                max={3600}
                step={30}
                scale={["0 s", "", "3600 s"]}
                formatValue={(v) => `${v} s`}
                disabled={disabled}
                onCommit={(wirelessSleepSec) =>
                  applyCommand({
                    kind: "rongyuanSleep",
                    timers: { ...ry.sleepTimers!, wirelessSleepSec },
                  })
                }
              />
              <StepperSlider
                id="rongyuan-sleep-bt"
                label={t(locale, "kb.rySleepBt")}
                value={ry.sleepTimers.bluetoothSleepSec}
                min={0}
                max={3600}
                step={30}
                scale={["0 s", "", "3600 s"]}
                formatValue={(v) => `${v} s`}
                disabled={disabled}
                onCommit={(bluetoothSleepSec) =>
                  applyCommand({
                    kind: "rongyuanSleep",
                    timers: { ...ry.sleepTimers!, bluetoothSleepSec },
                  })
                }
              />
            </article>
          ) : null}

          <MagnetismCard locale={locale} ry={ry} disabled={disabled} />
        </>
      ) : null}

      {tab === "lighting" && ry ? (
        <>
          {ry.ledPower ? (
            <article className="setting-card keyboard-workspace-card is-wide">
              <div className="setting-heading">
                <div><h2>{t(locale, "kb.ryLedPowerTitle")}</h2></div>
              </div>
              <SwitchRow
                id="rongyuan-main-led-power"
                label={t(locale, "kb.ryMainLedPower")}
                value={ry.ledPower.mainOn}
                disabled={disabled}
                onChange={(mainOn) =>
                  void applyCommand({
                    kind: "rongyuanLedPower",
                    power: { ...ry.ledPower!, mainOn },
                  })
                }
              />
              <SwitchRow
                id="rongyuan-side-led-power"
                label={t(locale, "kb.rySideLedPower")}
                value={ry.ledPower.sideOn}
                disabled={disabled}
                onChange={(sideOn) =>
                  void applyCommand({
                    kind: "rongyuanLedPower",
                    power: { ...ry.ledPower!, sideOn },
                  })
                }
              />
            </article>
          ) : null}
          <LightingZoneCard locale={locale} zone="main" title={t(locale, "kb.ryMainLighting")} params={ry.mainLighting} disabled={disabled} />
          <LightingZoneCard locale={locale} zone="side" title={t(locale, "kb.rySideLighting")} params={ry.sideLighting} disabled={disabled} />
          <UserPicCard locale={locale} ry={ry} disabled={disabled} />
        </>
      ) : null}

      {tab === "buttons" && ry ? (
        <KeymapCard locale={locale} ry={ry} disabled={disabled} />
      ) : null}

      {tab === "macro" && ry ? (
        <MacroCard locale={locale} ry={ry} disabled={disabled} />
      ) : null}
    </section>
  );
}
