import { useState, type ReactNode } from "react";
import { Cpu, Sliders, Vibrate } from "lucide-react";
import { isTauriRuntime } from "../hub/api";
import { useHubT } from "../hub/i18n";
import type { Notify } from "../hub/types";
import { setGamepadRumble } from "./api";
import type { GamepadInfo } from "./types";

export function XboxControls({
  gamepad,
  section,
  notify,
}: {
  gamepad: GamepadInfo;
  section: "triggers" | "mapping";
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const [ltStrength, setLtStrength] = useState(110);
  const [rtStrength, setRtStrength] = useState(110);
  const [busy, setBusy] = useState(false);

  const testImpulseTriggers = (): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setBusy(true);
    void setGamepadRumble({
      deviceId: gamepad.id,
      leftMotor: 0,
      rightMotor: 0,
      leftTrigger: ltStrength,
      rightTrigger: rtStrength,
      durationMs: 360,
    })
      .then(() => notify("success", t.gamepad.impulseSent))
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => {
        window.setTimeout(() => setBusy(false), 380);
      });
  };

  if (section === "mapping") {
    return (
      <div className="gp-card">
        <div className="gp-card-head">
          <span className="gp-card-title">
            <Cpu size={16} aria-hidden="true" />
            {gamepad.family === "xboxElite2"
              ? t.gamepad.elitePaddlesTitle
              : t.gamepad.xboxMappingTitle}
          </span>
        </div>
        <div className="gp-card-body">
          <p className="hub-control-hint">
            {gamepad.family === "xboxElite2"
              ? t.gamepad.elitePaddlesHint
              : t.gamepad.xboxMappingHint}
          </p>
        </div>
      </div>
    );
  }

  return (
    <div className="gp-card">
      <div className="gp-card-head">
        <span className="gp-card-title">
          <Sliders size={16} aria-hidden="true" />
          {t.gamepad.impulseTriggersTitle}
        </span>
        {gamepad.capabilities.impulseTriggers ? (
          <button
            type="button"
            className="om-btn is-sm is-primary"
            disabled={busy}
            onClick={testImpulseTriggers}
          >
            <Vibrate size={13} aria-hidden="true" />
            {t.gamepad.impulseTestBtn}
          </button>
        ) : null}
      </div>
      <div className="gp-card-body">
        {gamepad.capabilities.impulseTriggers ? (
          <>
            <p className="hub-control-hint">{t.gamepad.impulseHint}</p>
            <div className="gp-imu-grid">
              <label className="gp-meter">
                <span className="gp-meter-head">
                  <span>LT Impulse</span>
                  <span>{Math.round((ltStrength / 255) * 100)}%</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={255}
                  value={ltStrength}
                  onInput={(e) => setLtStrength(Number(e.currentTarget.value))}
                />
              </label>
              <label className="gp-meter">
                <span className="gp-meter-head">
                  <span>RT Impulse</span>
                  <span>{Math.round((rtStrength / 255) * 100)}%</span>
                </span>
                <input
                  type="range"
                  min={0}
                  max={255}
                  value={rtStrength}
                  onInput={(e) => setRtStrength(Number(e.currentTarget.value))}
                />
              </label>
            </div>
          </>
        ) : (
          <p className="hub-control-hint">{t.gamepad.xbox360NoImpulse}</p>
        )}
      </div>
    </div>
  );
}
