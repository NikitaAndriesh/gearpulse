import { useState, type ReactNode } from "react";
import { AlertTriangle, Lightbulb, LockOpen, ShieldAlert, Sliders, Sparkles } from "lucide-react";
import { isTauriRuntime } from "../hub/api";
import { useHubT } from "../hub/i18n";
import type { Notify } from "../hub/types";
import { applyGamepadPatch, unlockPlaystationBt } from "./api";
import type {
  AdaptiveTriggerEffect,
  AdaptiveTriggerMode,
  GamepadInfo,
} from "./types";

const RGB_PRESETS: Array<[string, [number, number, number]]> = [
  ["#1e6cff", [30, 108, 255]],
  ["#63e6be", [99, 230, 190]],
  ["#ef4444", [239, 68, 68]],
  ["#a855f7", [168, 85, 247]],
  ["#f59e0b", [245, 158, 11]],
  ["#f8fafc", [248, 250, 252]],
];

const PLAYER_LED_MASKS: Array<{ label: string; mask: number }> = [
  { label: "Off", mask: 0x00 },
  { label: "P1", mask: 0x04 },
  { label: "P2", mask: 0x0a },
  { label: "P3", mask: 0x15 },
  { label: "P4", mask: 0x1b },
  { label: "All", mask: 0x1f },
];

function rgbToHex([r, g, b]: [number, number, number]): string {
  const h = (n: number) => Math.max(0, Math.min(255, Math.round(n))).toString(16).padStart(2, "0");
  return `#${h(r)}${h(g)}${h(b)}`;
}

function hexToRgb(hex: string): [number, number, number] {
  const m = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!m) return [30, 108, 255];
  return [
    Number.parseInt(m[1] ?? "1e", 16),
    Number.parseInt(m[2] ?? "6c", 16),
    Number.parseInt(m[3] ?? "ff", 16),
  ];
}

function TriggerEditor({
  title,
  effect,
  onChange,
}: {
  title: string;
  effect: AdaptiveTriggerEffect;
  onChange: (next: AdaptiveTriggerEffect) => void;
}): ReactNode {
  const t = useHubT();
  const modes: Array<{ id: AdaptiveTriggerMode; label: string }> = [
    { id: "off", label: t.gamepad.triggerModeOff },
    { id: "feedback", label: t.gamepad.triggerModeFeedback },
    { id: "weapon", label: t.gamepad.triggerModeWeapon },
    { id: "vibration", label: t.gamepad.triggerModeVibration },
    { id: "bow", label: t.gamepad.triggerModeBow },
    { id: "gallop", label: t.gamepad.triggerModeGallop },
  ];

  return (
    <div className="gp-imu-box" style={{ gap: 10 }}>
      <div className="hub-control-head">
        <span className="hub-control-title">{title}</span>
        <span className="hub-control-value">{effect.mode}</span>
      </div>
      <div className="hub-choice-row">
        {modes.map((m) => (
          <button
            key={m.id}
            type="button"
            className={`hub-choice${effect.mode === m.id ? " is-active" : ""}`}
            onClick={() => onChange({ ...effect, mode: m.id })}
          >
            {m.label}
          </button>
        ))}
      </div>
      {effect.mode !== "off" ? (
        <>
          <label className="gp-meter">
            <span className="gp-meter-head">
              <span>{t.gamepad.triggerStrength}</span>
              <span>{effect.strength}/8</span>
            </span>
            <input
              type="range"
              min={1}
              max={8}
              value={effect.strength}
              onInput={(e) =>
                onChange({ ...effect, strength: Number(e.currentTarget.value) })
              }
            />
          </label>
          <label className="gp-meter">
            <span className="gp-meter-head">
              <span>{t.gamepad.triggerStart}</span>
              <span>{effect.startPosition}/9</span>
            </span>
            <input
              type="range"
              min={0}
              max={8}
              value={effect.startPosition}
              onInput={(e) => {
                const start = Number(e.currentTarget.value);
                onChange({
                  ...effect,
                  startPosition: start,
                  endPosition: Math.max(start + 1, effect.endPosition),
                });
              }}
            />
          </label>
          {effect.mode === "weapon" || effect.mode === "bow" || effect.mode === "gallop" ? (
            <label className="gp-meter">
              <span className="gp-meter-head">
                <span>{t.gamepad.triggerEnd}</span>
                <span>{effect.endPosition}/9</span>
              </span>
              <input
                type="range"
                min={Math.min(9, effect.startPosition + 1)}
                max={9}
                value={effect.endPosition}
                onInput={(e) =>
                  onChange({ ...effect, endPosition: Number(e.currentTarget.value) })
                }
              />
            </label>
          ) : null}
          {effect.mode === "vibration" || effect.mode === "gallop" ? (
            <label className="gp-meter">
              <span className="gp-meter-head">
                <span>{t.gamepad.triggerFreq}</span>
                <span>{effect.frequency} Hz</span>
              </span>
              <input
                type="range"
                min={10}
                max={200}
                value={effect.frequency}
                onInput={(e) =>
                  onChange({ ...effect, frequency: Number(e.currentTarget.value) })
                }
              />
            </label>
          ) : null}
        </>
      ) : null}
    </div>
  );
}

export function DualSenseControls({
  gamepad,
  section,
  onUpdated,
  notify,
}: {
  gamepad: GamepadInfo;
  section: "lighting" | "triggers" | "mapping";
  onUpdated: (gp: GamepadInfo) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const [rgb, setRgb] = useState<[number, number, number]>([30, 108, 255]);
  const [brightness, setBrightness] = useState<number>(0);
  const [playerLeds, setPlayerLeds] = useState<number>(0x04);
  const [muteLed, setMuteLed] = useState<number>(0);
  const [ds4Flash, setDs4Flash] = useState<[number, number]>([0, 0]);
  const [leftTrigger, setLeftTrigger] = useState<AdaptiveTriggerEffect>({
    mode: "off",
    startPosition: 2,
    endPosition: 6,
    strength: 5,
    frequency: 40,
  });
  const [rightTrigger, setRightTrigger] = useState<AdaptiveTriggerEffect>({
    mode: "weapon",
    startPosition: 2,
    endPosition: 6,
    strength: 6,
    frequency: 40,
  });
  const [busy, setBusy] = useState(false);

  const needsBtUnlock =
    gamepad.capabilities.btUnlockRequired && !gamepad.btFullReportUnlocked;

  const handleUnlockBt = (): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setBusy(true);
    void unlockPlaystationBt(gamepad.id, true)
      .then((updated) => {
        if (updated) onUpdated(updated);
        notify("success", t.gamepad.btUnlockedToast);
      })
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => setBusy(false));
  };

  const applyLighting = (nextRgb = rgb, nextBrightness = brightness, nextLeds = playerLeds, nextMute = muteLed, nextFlash = ds4Flash): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setBusy(true);
    void applyGamepadPatch({
      deviceId: gamepad.id,
      lightbarRgb: nextRgb,
      ...(gamepad.family !== "dualShock4"
        ? {
            lightbarBrightness: nextBrightness,
            playerLeds: nextLeds,
            muteLed: nextMute,
          }
        : { ds4Flash: nextFlash }),
    })
      .then((updated) => {
        if (updated) onUpdated(updated);
        notify("success", t.gamepad.lightingApplied);
      })
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => setBusy(false));
  };

  const applyTriggers = (): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setBusy(true);
    void applyGamepadPatch({
      deviceId: gamepad.id,
      leftTrigger,
      rightTrigger,
    })
      .then((updated) => {
        if (updated) onUpdated(updated);
        notify("success", t.gamepad.triggersApplied);
      })
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => setBusy(false));
  };

  const unlockBanner = needsBtUnlock ? (
    <div className="gp-banner is-warn" role="alert">
      <div className="gp-banner-copy">
        <strong>
          <AlertTriangle size={14} style={{ verticalAlign: "text-bottom", marginRight: 6 }} />
          {t.gamepad.btUnlockTitle}
        </strong>
        <span>{t.gamepad.btUnlockBody}</span>
      </div>
      <button
        type="button"
        className="om-btn is-sm is-primary"
        disabled={busy}
        onClick={handleUnlockBt}
      >
        <LockOpen size={13} aria-hidden="true" />
        {t.gamepad.btUnlockCta}
      </button>
    </div>
  ) : null;

  if (section === "mapping") {
    return (
      <div className="gp-panel">
        {unlockBanner}
        <div className="gp-card">
          <div className="gp-card-head">
            <span className="gp-card-title">
              <ShieldAlert size={16} aria-hidden="true" />
              {gamepad.family === "dualSenseEdge"
                ? t.gamepad.edgePaddlesTitle
                : t.gamepad.psMappingTitle}
            </span>
          </div>
          <div className="gp-card-body">
            <p className="hub-control-hint">
              {gamepad.family === "dualSenseEdge"
                ? t.gamepad.edgePaddlesHint
                : t.gamepad.psMappingHint}
            </p>
          </div>
        </div>
      </div>
    );
  }

  if (section === "triggers") {
    if (!gamepad.capabilities.adaptiveTriggers) {
      return (
        <div className="gp-card">
          <div className="gp-card-body">
            <p className="hub-control-hint">{t.gamepad.ds4NoAdaptive}</p>
          </div>
        </div>
      );
    }

    return (
      <div className="gp-panel">
        {unlockBanner}
        <div className="gp-card">
          <div className="gp-card-head">
            <span className="gp-card-title">
              <Sliders size={16} aria-hidden="true" />
              {t.gamepad.adaptiveTriggersTitle}
            </span>
            <div className="gp-pill-row">
              <button
                type="button"
                className="om-btn is-sm"
                onClick={() => {
                  const off: AdaptiveTriggerEffect = {
                    mode: "off",
                    startPosition: 0,
                    endPosition: 9,
                    strength: 1,
                    frequency: 40,
                  };
                  setLeftTrigger(off);
                  setRightTrigger(off);
                }}
              >
                {t.gamepad.triggerReset}
              </button>
              <button
                type="button"
                className="om-btn is-sm is-primary"
                disabled={busy || needsBtUnlock}
                onClick={applyTriggers}
              >
                {t.common.apply}
              </button>
            </div>
          </div>
          <div className="gp-card-body">
            <div className="gp-imu-grid">
              <TriggerEditor
                title="L2"
                effect={leftTrigger}
                onChange={setLeftTrigger}
              />
              <TriggerEditor
                title="R2"
                effect={rightTrigger}
                onChange={setRightTrigger}
              />
            </div>
          </div>
        </div>
      </div>
    );
  }

  return (
    <div className="gp-panel">
      {unlockBanner}
      <div className="gp-card">
        <div className="gp-card-head">
          <span className="gp-card-title">
            <Lightbulb size={16} aria-hidden="true" />
            {t.gamepad.lightbarTitle}
          </span>
          <button
            type="button"
            className="om-btn is-sm is-primary"
            disabled={busy || needsBtUnlock}
            onClick={() => applyLighting()}
          >
            <Sparkles size={13} aria-hidden="true" />
            {t.common.apply}
          </button>
        </div>
        <div className="gp-card-body">
          <div className="gp-pill-row">
            <input
              type="color"
              aria-label={t.gamepad.lightbarTitle}
              value={rgbToHex(rgb)}
              onChange={(e) => setRgb(hexToRgb(e.currentTarget.value))}
            />
            {RGB_PRESETS.map(([hex, vals]) => (
              <button
                key={hex}
                type="button"
                className="gp-color-swatch"
                style={{ backgroundColor: hex }}
                aria-label={hex}
                onClick={() => {
                  setRgb(vals);
                  applyLighting(vals);
                }}
              />
            ))}
          </div>

          {gamepad.family !== "dualShock4" ? (
            <>
              <div>
                <div className="gp-control-hint" style={{ marginBottom: 6 }}>
                  {t.gamepad.lightbarBrightness}
                </div>
                <div className="hub-choice-row">
                  {t.gamepad.brightnessOptions.map((lbl, idx) => (
                    <button
                      key={lbl}
                      type="button"
                      className={`hub-choice${brightness === idx ? " is-active" : ""}`}
                      onClick={() => setBrightness(idx)}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>

              <div>
                <div className="gp-control-hint" style={{ marginBottom: 6 }}>
                  {t.gamepad.playerLeds}
                </div>
                <div className="hub-choice-row">
                  {PLAYER_LED_MASKS.map((item) => (
                    <button
                      key={item.label}
                      type="button"
                      className={`hub-choice${playerLeds === item.mask ? " is-active" : ""}`}
                      onClick={() => setPlayerLeds(item.mask)}
                    >
                      {item.label}
                    </button>
                  ))}
                </div>
              </div>

              <div>
                <div className="gp-control-hint" style={{ marginBottom: 6 }}>
                  {t.gamepad.muteLed}
                </div>
                <div className="hub-choice-row">
                  {t.gamepad.muteLedOptions.map((lbl, idx) => (
                    <button
                      key={lbl}
                      type="button"
                      className={`hub-choice${muteLed === idx ? " is-active" : ""}`}
                      onClick={() => setMuteLed(idx)}
                    >
                      {lbl}
                    </button>
                  ))}
                </div>
              </div>
            </>
          ) : (
            <div>
              <div className="gp-control-hint" style={{ marginBottom: 6 }}>
                {t.gamepad.ds4Flash}
              </div>
              <div className="hub-choice-row">
                {(
                  [
                    [t.gamepad.ds4FlashSolid, [0, 0]],
                    [t.gamepad.ds4FlashSlow, [80, 80]],
                    [t.gamepad.ds4FlashFast, [20, 20]],
                  ] as Array<[string, [number, number]]>
                ).map(([lbl, vals]) => (
                  <button
                    key={lbl}
                    type="button"
                    className={`hub-choice${ds4Flash[0] === vals[0] ? " is-active" : ""}`}
                    onClick={() => setDs4Flash(vals)}
                  >
                    {lbl}
                  </button>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </div>
  );
}
