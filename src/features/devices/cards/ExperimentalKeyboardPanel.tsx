import { useState, type ReactNode } from "react";
import * as control from "../../../device/controller";
import type { KeyboardCommand } from "../../../device/keyboard-workspace";
import type { ControlSnapshot } from "../../../device/types";
import type { SinowealthCommand, SinowealthWorkspace } from "../../../device/sinowealth-keyboard";
import { RK_RGB_MODES, THOR300_COLORS, THOR300_MODES } from "../../../device/sinowealth-protocol";
import type { SonixCommand, SonixWorkspace } from "../../../device/sonix-keyboard";
import { SONIX_MODES } from "../../../device/sonix-protocol";
import type { EvisionCommand, EvisionWorkspace } from "../../../device/evision-keyboard";
import { EVISION_MODES, EVISION_POLLING_RATES } from "../../../device/evision-protocol";
import { displayText, t, tp } from "../../../i18n/index";
import type { InterfaceLocale } from "../../settings/interface-preferences";
import { hexToRgb, rgbToHex } from "../../../shared/color-math";
import { ColorPicker } from "../../../shared/ColorPicker";
import { OptionMenu, RateSlider, Segmented, StepperSlider, SwitchRow } from "../../../shared/ui";

export type ExperimentalKeyboardFamily = "sinowealth" | "sonix" | "evision";

export type ExperimentalKeyboardCommand = SinowealthCommand | SonixCommand | EvisionCommand;

export interface ExperimentalKeyboardWorkspaceFields {
  sinowealth?: SinowealthWorkspace | null;
  sonix?: SonixWorkspace | null;
  evision?: EvisionWorkspace | null;
}

const COMMON_HID_USAGES: ReadonlyArray<{ usage: number; label: string }> = [
  { usage: 0x04, label: "A" },
  { usage: 0x05, label: "B" },
  { usage: 0x06, label: "C" },
  { usage: 0x07, label: "D" },
  { usage: 0x16, label: "S" },
  { usage: 0x1a, label: "W" },
  { usage: 0x28, label: "Enter" },
  { usage: 0x29, label: "Esc" },
  { usage: 0x2a, label: "Backspace" },
  { usage: 0x2b, label: "Tab" },
  { usage: 0x2c, label: "Space" },
  { usage: 0x39, label: "Caps Lock" },
  { usage: 0x4c, label: "Delete" },
  { usage: 0x4a, label: "Home" },
  { usage: 0x4d, label: "End" },
  { usage: 0x4b, label: "Page Up" },
  { usage: 0x4e, label: "Page Down" },
];

function sendExperimentalCommand(command: ExperimentalKeyboardCommand): Promise<void> {
  return control.applyKeyboardCommand(command as unknown as KeyboardCommand);
}

function ExperimentalBanner({
  locale,
  familyLabel,
  usbId,
  warning,
}: {
  locale: InterfaceLocale;
  familyLabel: string;
  usbId: string;
  warning: string | null;
}): ReactNode {
  return (
    <article className="setting-card keyboard-workspace-card is-wide" role="note">
      <div className="setting-heading">
        <div>
          <h2>{t(locale, "kb.expTitle")}</h2>
          <small className="setting-note">
            {tp(locale, "kb.expBannerNote", { family: familyLabel, usbId })}
          </small>
        </div>
      </div>
      {warning ? <p className="setting-note setting-note-warning">{displayText(locale, warning)}</p> : null}
    </article>
  );
}

export function ExperimentalKeyboardPanel({ snapshot }: { snapshot: ControlSnapshot }): ReactNode {
  const keyboard = snapshot.keyboard;
  const family = keyboard?.family as string | undefined;
  const isExperimental = family === "sinowealth" || family === "sonix" || family === "evision";
  const [slotIndex, setSlotIndex] = useState(0);
  const [slotColorHex, setSlotColorHex] = useState("#ff0000");
  const [remapSlot, setRemapSlot] = useState(1);
  const [remapUsage, setRemapUsage] = useState(0x04);
  const [macroUsage, setMacroUsage] = useState(0x04);
  const [macroDelayMs, setMacroDelayMs] = useState(20);

  if (!keyboard || !isExperimental) return null;

  const locale = snapshot.preferences.locale;
  const tab = snapshot.workspaceTab;
  const busy = keyboard.trigger.busy;
  const ws = keyboard.workspace as unknown as ExperimentalKeyboardWorkspaceFields;
  const usbId = `${keyboard.vendorId.toString(16).padStart(4, "0")}:${keyboard.productId.toString(16).padStart(4, "0")}`.toUpperCase();

  const sino = family === "sinowealth" ? ws.sinowealth ?? null : null;
  const sonix = family === "sonix" ? ws.sonix ?? null : null;
  const evision = family === "evision" ? ws.evision ?? null : null;

  const writable = sino ? sino.writable : evision ? evision.writable : true;
  const disabled = busy || !writable;

  const familyLabel = sino
    ? `Sinowealth (${sino.product.variant})`
    : sonix
      ? `Sonix (${sonix.product.transport})`
      : evision
        ? `EVision (${evision.product.protocol.toUpperCase()})`
        : family;

  const warning = sino?.writeWarning ?? evision?.writeWarning ?? null;
  const lastWrite = sino?.lastWriteSummary ?? sonix?.lastWriteSummary ?? evision?.lastWriteSummary ?? null;

  const supportsLighting = Boolean(
    sino?.product.supportsModes
    || sino?.product.supportsPerKeyRgb
    || sonix?.product.supportsLighting
    || evision,
  );
  const supportsPerKey = Boolean(
    sino?.product.supportsPerKeyRgb
    || sonix?.product.supportsPerKeyRgb
    || evision?.product.supportsPerKeyRgb,
  );
  const supportsPerformance = Boolean(sonix?.product.supportsSystem || evision?.product.supportsSystem);
  const supportsRemap = Boolean(sino?.product.supportsRemap || sonix?.product.supportsRemap || evision?.product.supportsRemap);
  const supportsMacros = Boolean(sonix?.product.supportsMacros || evision?.product.supportsMacros);

  const applyPerKeySlot = (): void => {
    const rgb = hexToRgb(slotColorHex) ?? [255, 0, 0];
    if (sino) {
      if (sino.product.variant === "rk") {
        void sendExperimentalCommand({
          kind: "sinowealthRkPerKeyRgb",
          entries: [{ bufferIndex: slotIndex, r: rgb[0], g: rgb[1], b: rgb[2] }],
        });
      } else if (sino.product.variant === "kbd10c") {
        const count = Math.max(1, slotIndex + 1);
        const colors = Array.from({ length: count }, (_, idx) => (
          idx === slotIndex ? { r: rgb[0], g: rgb[1], b: rgb[2] } : { r: 0, g: 0, b: 0 }
        ));
        void sendExperimentalCommand({ kind: "sinowealth10cDirectRgb", colors });
      } else if (sino.product.variant === "thor300") {
        void sendExperimentalCommand({
          kind: "sinowealthThor300PerKeyRgb",
          entries: [{ keyIndex: slotIndex, r: rgb[0], g: rgb[1], b: rgb[2] }],
        });
      }
      return;
    }
    if (sonix) {
      void sendExperimentalCommand({
        kind: "sonixPerKeyRgb",
        brightness: sonix.lighting.brightness,
        colors: [{ slot: slotIndex, r: rgb[0], g: rgb[1], b: rgb[2] }],
      });
      return;
    }
    if (evision) {
      void sendExperimentalCommand({
        kind: "evisionPerKeyRgb",
        entries: [{ slot: slotIndex, r: rgb[0], g: rgb[1], b: rgb[2] }],
      });
    }
  };

  return (
    <section className="keyboard-panel" data-workspace-host role="tabpanel" aria-labelledby={`workspace-tab-${tab}`}>
      {keyboard.trigger.statusText ? (
        <output className="keyboard-status" role="status">{displayText(locale, keyboard.trigger.statusText)}</output>
      ) : null}

      <ExperimentalBanner locale={locale} familyLabel={familyLabel} usbId={usbId} warning={warning} />

      {tab === "overview" ? (
        <article id="keyboard-card" className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{keyboard.name}</h2>
              <small className="setting-note">
                {lastWrite ? tp(locale, "kb.expLastCommand", { command: displayText(locale, lastWrite) }) : t(locale, "kb.expReadOnlyDone")}
              </small>
            </div>
            <button
              type="button"
              className="om-btn"
              disabled={busy}
              onClick={() => void sendExperimentalCommand({ kind: "refresh" })}
            >
              {t(locale, "kb.refresh")}
            </button>
          </div>
          <dl className="keyboard-identity">
            <div><dt>{t(locale, "kb.expFamily")}</dt><dd>{familyLabel}</dd></div>
            <div><dt>{t(locale, "kb.expUsbId")}</dt><dd>{usbId}</dd></div>
            <div><dt>{t(locale, "kb.expDescriptor")}</dt><dd>{displayText(locale, keyboard.identity.pcbVersion ?? t(locale, "kb.notReported"))}</dd></div>
            {sino?.probedModelId != null ? (
              <div><dt>{t(locale, "kb.expProbedModelId")}</dt><dd>{`0x${sino.probedModelId.toString(16).toUpperCase().padStart(2, "0")}`}</dd></div>
            ) : null}
            {sonix?.product.supportsBattery ? (
              <div><dt>{t(locale, "kb.expBattery")}</dt><dd>{sonix.batteryPercent != null ? `${sonix.batteryPercent}%` : t(locale, "kb.expUnavailable")}</dd></div>
            ) : null}
            {evision?.capabilities ? (
              <div><dt>{t(locale, "kb.expMatrixMacros")}</dt><dd>{tp(locale, "kb.expMatrixMacrosValue", { slots: evision.capabilities.mapSize, bytes: evision.capabilities.macrosSize })}</dd></div>
            ) : null}
          </dl>
        </article>
      ) : null}

      {tab === "lighting" && supportsLighting ? (
        <article className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{t(locale, "kb.expLightingTitle")}</h2>
              <small className="setting-note">{t(locale, "kb.expTitle")}</small>
            </div>
          </div>

          {sino?.product.variant === "rk" && sino.rkLighting ? (() => {
            const l = sino.rkLighting;
            const update = (patch: Partial<typeof l>) =>
              void sendExperimentalCommand({ kind: "sinowealthRkLighting", lighting: { ...l, ...patch } });
            return (
              <div className="keyboard-fields">
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expEffect")}</span>
                  <OptionMenu
                    id="exp-sino-rk-mode"
                    ariaLabel={t(locale, "kb.expEffect")}
                    disabled={disabled}
                    value={String(l.mode)}
                    options={RK_RGB_MODES.map((m) => ({ value: String(m.id), label: displayText(locale, m.name) }))}
                    onChange={(next) => update({ mode: Number(next) })}
                  />
                </div>
                <StepperSlider
                  id="exp-sino-rk-brightness"
                  label={t(locale, "kb.expBrightness")}
                  disabled={disabled}
                  min={0}
                  max={5}
                  step={1}
                  scale={["0", "", "5"]}
                  formatValue={(v) => String(v)}
                  value={l.brightness}
                  onCommit={(brightness) => update({ brightness })}
                />
                <StepperSlider
                  id="exp-sino-rk-speed"
                  label={t(locale, "kb.expSpeed")}
                  disabled={disabled}
                  min={1}
                  max={5}
                  step={1}
                  scale={["1", "", "5"]}
                  formatValue={(v) => String(v)}
                  value={l.speed}
                  onCommit={(speed) => update({ speed })}
                />
                <SwitchRow
                  id="exp-sino-rk-random"
                  label={t(locale, "kb.expRandomRainbow")}
                  disabled={disabled}
                  value={l.randomColors}
                  onChange={(randomColors) => update({ randomColors })}
                />
                {!l.randomColors ? (
                  <ColorPicker
                    id="exp-sino-rk-color"
                    ariaLabel={t(locale, "kb.expStaticColor")}
                    disabled={disabled}
                    value={rgbToHex(l.r, l.g, l.b)}
                    onChange={(hex) => {
                      const rgb = hexToRgb(hex);
                      if (rgb) update({ r: rgb[0], g: rgb[1], b: rgb[2] });
                    }}
                  />
                ) : null}
              </div>
            );
          })() : null}

          {sino?.product.variant === "thor300" && sino.thorLighting ? (() => {
            const l = sino.thorLighting;
            const update = (patch: Partial<typeof l>) =>
              void sendExperimentalCommand({ kind: "sinowealthThor300Lighting", lighting: { ...l, ...patch } });
            return (
              <div className="keyboard-fields">
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expEffect")}</span>
                  <OptionMenu
                    id="exp-sino-thor-mode"
                    ariaLabel={t(locale, "kb.expEffect")}
                    disabled={disabled}
                    value={String(l.mode)}
                    options={THOR300_MODES.map((m) => ({ value: String(m.id), label: displayText(locale, m.name) }))}
                    onChange={(next) => update({ mode: Number(next) })}
                  />
                </div>
                <StepperSlider
                  id="exp-sino-thor-brightness"
                  label={t(locale, "kb.expBrightness")}
                  disabled={disabled}
                  min={0}
                  max={4}
                  step={1}
                  scale={["0", "", "4"]}
                  formatValue={(v) => String(v)}
                  value={l.brightness}
                  onCommit={(brightness) => update({ brightness })}
                />
                <StepperSlider
                  id="exp-sino-thor-speed"
                  label={t(locale, "kb.expSpeed")}
                  disabled={disabled}
                  min={0}
                  max={4}
                  step={1}
                  scale={["0", "", "4"]}
                  formatValue={(v) => String(v)}
                  value={l.speed}
                  onCommit={(speed) => update({ speed })}
                />
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expColorPreset")}</span>
                  <OptionMenu
                    id="exp-sino-thor-color"
                    ariaLabel={t(locale, "kb.expColorPreset")}
                    disabled={disabled}
                    value={String(l.colorPreset)}
                    options={THOR300_COLORS.map((c) => ({ value: String(c.id), label: displayText(locale, c.name) }))}
                    onChange={(next) => update({ colorPreset: Number(next) })}
                  />
                </div>
              </div>
            );
          })() : null}

          {sonix ? (() => {
            const l = sonix.lighting;
            const active = SONIX_MODES.find((m) => m.id === l.mode);
            const update = (patch: Partial<typeof l>) =>
              void sendExperimentalCommand({ kind: "sonixLighting", lighting: { ...l, ...patch } });
            return (
              <div className="keyboard-fields">
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expEffect")}</span>
                  <OptionMenu
                    id="exp-sonix-mode"
                    ariaLabel={t(locale, "kb.expEffect")}
                    disabled={disabled}
                    value={String(l.mode)}
                    options={SONIX_MODES.map((m) => ({ value: String(m.id), label: displayText(locale, m.name) }))}
                    onChange={(next) => update({ mode: Number(next) })}
                  />
                </div>
                {active?.hasBrightness !== false ? (
                  <StepperSlider
                    id="exp-sonix-brightness"
                    label={t(locale, "kb.expBrightness")}
                    disabled={disabled}
                    min={0}
                    max={5}
                    step={1}
                    scale={["0", "", "5"]}
                    formatValue={(v) => String(v)}
                    value={l.brightness}
                    onCommit={(brightness) => update({ brightness })}
                  />
                ) : null}
                {active?.hasSpeed ? (
                  <StepperSlider
                    id="exp-sonix-speed"
                    label={t(locale, "kb.expSpeed")}
                    disabled={disabled}
                    min={0}
                    max={5}
                    step={1}
                    scale={["0", "", "5"]}
                    formatValue={(v) => String(v)}
                    value={l.speed}
                    onCommit={(speed) => update({ speed })}
                  />
                ) : null}
                {active?.directionAxis ? (
                  <div className="keyboard-field">
                    <span>{t(locale, "kb.expDirection")}</span>
                    <Segmented
                      ariaLabel={t(locale, "kb.expDirection")}
                      disabled={disabled}
                      value={l.direction}
                      options={active.directionAxis === "vertical"
                        ? [{ value: 0, label: t(locale, "kb.m484.directionDown") }, { value: 1, label: t(locale, "kb.m484.directionUp") }]
                        : [{ value: 0, label: t(locale, "kb.m484.directionRight") }, { value: 1, label: t(locale, "kb.m484.directionLeft") }]}
                      onChange={(direction) => update({ direction: direction as 0 | 1 })}
                    />
                  </div>
                ) : null}
                {active?.hasColor ? (
                  <>
                    <SwitchRow
                      id="exp-sonix-rainbow"
                      label={t(locale, "kb.expRainbow")}
                      disabled={disabled}
                      value={l.rainbow}
                      onChange={(rainbow) => update({ rainbow })}
                    />
                    {!l.rainbow ? (
                      <ColorPicker
                        id="exp-sonix-color"
                        ariaLabel={t(locale, "kb.expColor")}
                        disabled={disabled}
                        value={rgbToHex(l.r, l.g, l.b)}
                        onChange={(hex) => {
                          const rgb = hexToRgb(hex);
                          if (rgb) update({ r: rgb[0], g: rgb[1], b: rgb[2] });
                        }}
                      />
                    ) : null}
                  </>
                ) : null}
              </div>
            );
          })() : null}

          {evision ? (() => {
            const l = evision.lighting;
            const active = EVISION_MODES.find((m) => m.id === l.mode);
            const update = (patch: Partial<typeof l>) =>
              void sendExperimentalCommand({ kind: "evisionLighting", lighting: { ...l, ...patch } });
            return (
              <div className="keyboard-fields">
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expEffect")}</span>
                  <OptionMenu
                    id="exp-evision-mode"
                    ariaLabel={t(locale, "kb.expEffect")}
                    disabled={disabled}
                    value={String(l.mode)}
                    options={EVISION_MODES.map((m) => ({ value: String(m.id), label: displayText(locale, m.name) }))}
                    onChange={(next) => update({ mode: Number(next) })}
                  />
                </div>
                <StepperSlider
                  id="exp-evision-brightness"
                  label={t(locale, "kb.expBrightness")}
                  disabled={disabled}
                  min={0}
                  max={4}
                  step={1}
                  scale={["0", "", "4"]}
                  formatValue={(v) => String(v)}
                  value={l.brightness}
                  onCommit={(brightness) => update({ brightness })}
                />
                {active?.hasSpeed !== false ? (
                  <StepperSlider
                    id="exp-evision-speed"
                    label={t(locale, "kb.expSpeed")}
                    disabled={disabled}
                    min={0}
                    max={4}
                    step={1}
                    scale={["0", "", "4"]}
                    formatValue={(v) => String(v)}
                    value={l.speed}
                    onCommit={(speed) => update({ speed })}
                  />
                ) : null}
                {active?.hasDirection ? (
                  <div className="keyboard-field">
                    <span>{t(locale, "kb.expDirection")}</span>
                    <Segmented
                      ariaLabel={t(locale, "kb.expDirection")}
                      disabled={disabled}
                      value={l.direction}
                      options={[
                        { value: 0, label: t(locale, "kb.expDirRightDown") },
                        { value: 1, label: t(locale, "kb.expDirLeftUp") },
                      ]}
                      onChange={(direction) => update({ direction })}
                    />
                  </div>
                ) : null}
                {active?.hasColor !== false ? (
                  <>
                    <SwitchRow
                      id="exp-evision-rainbow"
                      label={t(locale, "kb.expRainbow")}
                      disabled={disabled}
                      value={l.rainbow}
                      onChange={(rainbow) => update({ rainbow })}
                    />
                    {!l.rainbow ? (
                      <ColorPicker
                        id="exp-evision-color"
                        ariaLabel={t(locale, "kb.expColor")}
                        disabled={disabled}
                        value={rgbToHex(l.r, l.g, l.b)}
                        onChange={(hex) => {
                          const rgb = hexToRgb(hex);
                          if (rgb) update({ r: rgb[0], g: rgb[1], b: rgb[2] });
                        }}
                      />
                    ) : null}
                  </>
                ) : null}
              </div>
            );
          })() : null}

          {supportsPerKey ? (
            <div className="keyboard-fields">
              <h3>{t(locale, "kb.expPerKeyTitle")}</h3>
              <div className="keyboard-inline-form">
                <label className="keyboard-field">
                  <span>{t(locale, "kb.expLedSlot")}</span>
                  <input
                    type="number"
                    min={0}
                    max={143}
                    value={slotIndex}
                    disabled={disabled}
                    onChange={(e) => setSlotIndex(Math.max(0, Math.min(143, Number(e.currentTarget.value) || 0)))}
                  />
                </label>
                <label className="keyboard-field">
                  <span>{t(locale, "kb.expColor")}</span>
                  <input
                    type="color"
                    value={slotColorHex}
                    disabled={disabled}
                    onChange={(e) => setSlotColorHex(e.currentTarget.value)}
                  />
                </label>
                <button type="button" className="om-btn is-primary" disabled={disabled} onClick={applyPerKeySlot}>
                  {t(locale, "kb.expApplyPerKey")}
                </button>
              </div>
            </div>
          ) : null}
        </article>
      ) : null}

      {tab === "performance" && supportsPerformance ? (
        <article className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{t(locale, "kb.expSystemTitle")}</h2>
              <small className="setting-note">{t(locale, "kb.expTitle")}</small>
            </div>
          </div>

          {sonix ? (() => {
            const s = sonix.system;
            const update = (patch: Partial<typeof s>) =>
              void sendExperimentalCommand({ kind: "sonixSystem", system: { ...s, ...patch } });
            return (
              <div className="keyboard-fields">
                <SwitchRow id="exp-sonix-win" label={t(locale, "kb.expLockWin")} value={s.blockWin} disabled={disabled} onChange={(blockWin) => update({ blockWin })} />
                <SwitchRow id="exp-sonix-altf4" label={t(locale, "kb.expLockAltF4")} value={s.blockAltF4} disabled={disabled} onChange={(blockAltF4) => update({ blockAltF4 })} />
                <SwitchRow id="exp-sonix-alttab" label={t(locale, "kb.expLockAltTab")} value={s.blockAltTab} disabled={disabled} onChange={(blockAltTab) => update({ blockAltTab })} />
                <SwitchRow id="exp-sonix-fntoggle" label={t(locale, "kb.expFnToggle")} value={s.fnToggle} disabled={disabled} onChange={(fnToggle) => update({ fnToggle })} />
                <StepperSlider
                  id="exp-sonix-debounce"
                  label={t(locale, "kb.expDebounceLevel")}
                  min={1}
                  max={5}
                  step={1}
                  scale={[t(locale, "kb.expDebounceFast"), "", t(locale, "kb.expDebounceSlow")]}
                  formatValue={(v) => String(v)}
                  value={s.response}
                  disabled={disabled}
                  onCommit={(response) => update({ response })}
                />
                <div className="keyboard-field">
                  <span>{t(locale, "kb.expSleepTimeout")}</span>
                  <Segmented
                    ariaLabel={t(locale, "kb.expSleepTimeout")}
                    disabled={disabled}
                    value={s.sleep}
                    options={[
                      { value: 0, label: t(locale, "kb.expSleepNever") },
                      { value: 1, label: tp(locale, "kb.expSleepMin", { n: 1 }) },
                      { value: 2, label: tp(locale, "kb.expSleepMin", { n: 5 }) },
                      { value: 3, label: tp(locale, "kb.expSleepMin", { n: 30 }) },
                    ]}
                    onChange={(sleep) => update({ sleep })}
                  />
                </div>
              </div>
            );
          })() : null}

          {evision?.product.supportsSystem ? (() => {
            const s = evision.system;
            const update = (patch: Partial<typeof s>) =>
              void sendExperimentalCommand({ kind: "evisionSystem", system: { ...s, ...patch } });
            return (
              <div className="keyboard-fields">
                <RateSlider
                  id="exp-evision-polling"
                  locale={locale}
                  label={t(locale, "kb.pollingRate")}
                  options={[...EVISION_POLLING_RATES]}
                  valueHz={s.pollingRateHz}
                  disabled={disabled}
                  onChange={(pollingRateHz) => update({ pollingRateHz })}
                />
                <SwitchRow id="exp-evision-win" label={t(locale, "kb.expLockWin")} value={s.blockWin} disabled={disabled} onChange={(blockWin) => update({ blockWin })} />
                <SwitchRow id="exp-evision-nkro" label={t(locale, "kb.expNkro")} value={s.nkro} disabled={disabled} onChange={(nkro) => update({ nkro })} />
                <SwitchRow id="exp-evision-wasd" label={t(locale, "kb.expSwapWasd")} value={s.swapWasd} disabled={disabled} onChange={(swapWasd) => update({ swapWasd })} />
                <SwitchRow id="exp-evision-fntoggle" label={t(locale, "kb.expFnToggle")} value={s.fnToggle} disabled={disabled} onChange={(fnToggle) => update({ fnToggle })} />
                <StepperSlider
                  id="exp-evision-debounce"
                  label={t(locale, "kb.expDebounceLevel")}
                  min={1}
                  max={4}
                  step={1}
                  scale={["1", "", "4"]}
                  formatValue={(v) => String(v)}
                  value={s.debounce}
                  disabled={disabled}
                  onCommit={(debounce) => update({ debounce })}
                />
              </div>
            );
          })() : null}
        </article>
      ) : null}

      {tab === "buttons" && supportsRemap ? (
        <article className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{t(locale, "kb.expRemapTitle")}</h2>
              <small className="setting-note">{t(locale, "kb.expRemapNote")}</small>
            </div>
          </div>
          <div className="keyboard-inline-form">
            <label className="keyboard-field">
              <span>{t(locale, "kb.expKeySlot")}</span>
              <input
                type="number"
                min={0}
                max={143}
                value={remapSlot}
                disabled={disabled}
                onChange={(e) => setRemapSlot(Math.max(0, Math.min(143, Number(e.currentTarget.value) || 0)))}
              />
            </label>
            <div className="keyboard-field">
              <span>{t(locale, "kb.expTargetKey")}</span>
              <OptionMenu
                id="exp-remap-usage"
                ariaLabel={t(locale, "kb.expTargetKey")}
                disabled={disabled}
                value={String(remapUsage)}
                options={COMMON_HID_USAGES.map((u) => ({ value: String(u.usage), label: u.label }))}
                onChange={(next) => setRemapUsage(Number(next))}
              />
            </div>
            <button
              type="button"
              className="om-btn is-primary"
              disabled={disabled}
              onClick={() => {
                if (sino?.product.variant === "rk") {
                  void sendExperimentalCommand({
                    kind: "sinowealthRkKeymap",
                    entries: [{ bufferIndex: remapSlot, keyCode: (remapUsage & 0xff) << 8 }],
                  });
                } else if (sonix) {
                  void sendExperimentalCommand({
                    kind: "sonixKeymap",
                    normal: [{ slot: remapSlot, binding: { kind: "key", mods: 0, usage: remapUsage } }],
                    fnLayer: [],
                  });
                } else if (evision?.product.supportsRemap) {
                  void sendExperimentalCommand({
                    kind: "evisionKeymap",
                    entries: [{ slot: remapSlot, binding: { kind: "key", mods: 0, usage: remapUsage } }],
                  });
                }
              }}
            >
              {t(locale, "kb.expApplyRemap")}
            </button>
          </div>
        </article>
      ) : null}

      {tab === "macro" && supportsMacros ? (
        <article className="setting-card keyboard-workspace-card is-wide">
          <div className="setting-heading">
            <div>
              <h2>{t(locale, "kb.expMacroTitle")}</h2>
              <small className="setting-note">{t(locale, "kb.expMacroNote")}</small>
            </div>
          </div>
          <div className="keyboard-inline-form">
            <div className="keyboard-field">
              <span>{t(locale, "kb.expMacroKey")}</span>
              <OptionMenu
                id="exp-macro-usage"
                ariaLabel={t(locale, "kb.expMacroKey")}
                disabled={disabled}
                value={String(macroUsage)}
                options={COMMON_HID_USAGES.map((u) => ({ value: String(u.usage), label: u.label }))}
                onChange={(next) => setMacroUsage(Number(next))}
              />
            </div>
            <label className="keyboard-field">
              <span>{t(locale, "kb.expMacroHoldMs")}</span>
              <input
                type="number"
                min={5}
                max={1000}
                value={macroDelayMs}
                disabled={disabled}
                onChange={(e) => setMacroDelayMs(Math.max(5, Math.min(1000, Number(e.currentTarget.value) || 20)))}
              />
            </label>
            <button
              type="button"
              className="om-btn is-primary"
              disabled={disabled}
              onClick={() => {
                if (sonix) {
                  void sendExperimentalCommand({
                    kind: "sonixKeymap",
                    normal: [],
                    fnLayer: [],
                    macros: [[
                      { kind: "keyDown", usage: macroUsage },
                      { kind: "delay", ms: macroDelayMs },
                      { kind: "keyUp", usage: macroUsage },
                      { kind: "delay", ms: 15 },
                    ]],
                  });
                } else if (evision?.product.supportsMacros) {
                  void sendExperimentalCommand({
                    kind: "evisionMacros",
                    macros: [[
                      { down: true, usage: macroUsage, delayMs: macroDelayMs },
                      { down: false, usage: macroUsage, delayMs: 15 },
                    ]],
                  });
                }
              }}
            >
              {t(locale, "kb.expUploadMacro")}
            </button>
          </div>
        </article>
      ) : null}
    </section>
  );
}
