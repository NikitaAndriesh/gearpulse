import { useState, type ReactNode } from "react";
import { Monitor, Vibrate } from "lucide-react";
import { isTauriRuntime } from "../hub/api";
import { useHubT } from "../hub/i18n";
import type { Notify } from "../hub/types";
import { setGamepadRumble } from "./api";
import type { GamepadInfo } from "./types";

export function ManbaOneControls({
  gamepad,
  section,
  notify,
}: {
  gamepad: GamepadInfo;
  section: "lighting" | "triggers" | "mapping";
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const [rumbling, setRumbling] = useState(false);

  const testRumble = (): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setRumbling(true);
    void setGamepadRumble({
      deviceId: gamepad.id,
      leftMotor: 65,
      rightMotor: 65,
      durationMs: 280,
    })
      .then(() => notify("success", t.gamepad.rumbleSent))
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => {
        window.setTimeout(() => setRumbling(false), 300);
      });
  };

  return (
    <div className="gp-card">
      <div className="gp-card-head">
        <span className="gp-card-title">
          <Monitor size={16} aria-hidden="true" />
          {section === "lighting"
            ? t.gamepad.manbaRgbTitle
            : section === "triggers"
              ? t.gamepad.manbaTriggersTitle
              : t.gamepad.manbaScreenTitle}
        </span>
        <button
          type="button"
          className="om-btn is-sm is-primary"
          disabled={rumbling}
          onClick={testRumble}
        >
          <Vibrate size={13} aria-hidden="true" />
          {t.gamepad.rumbleTest}
        </button>
      </div>
      <div className="gp-card-body">
        <div className="gp-banner">
          <div className="gp-banner-copy">
            <strong>{t.gamepad.manbaBannerTitle}</strong>
            <span>{t.gamepad.manbaBannerBody}</span>
          </div>
        </div>
        <div className="gp-spec-table">
          <div className="gp-spec-item">
            <span>{t.gamepad.manbaModeLabel}</span>
            <strong>
              {gamepad.vendorId === 0x057e
                ? "Switch Pro (057E:2009 · Gyro)"
                : "XInput (045E:028E · 250 Hz)"}
            </strong>
          </div>
          <div className="gp-spec-item">
            <span>{t.gamepad.manbaPaddlesLabel}</span>
            <strong>M1 – M4 (Onboard Screen)</strong>
          </div>
          <div className="gp-spec-item">
            <span>{t.gamepad.manbaSwitchComboLabel}</span>
            <strong>BACK + START (3–5 s)</strong>
          </div>
        </div>
      </div>
    </div>
  );
}
