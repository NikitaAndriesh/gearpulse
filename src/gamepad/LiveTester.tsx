import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { Activity, Compass, Gamepad2, Vibrate } from "lucide-react";
import { isTauriRuntime } from "../hub/api";
import { useHubT } from "../hub/i18n";
import type { Notify } from "../hub/types";
import { applyStickCurve, setGamepadRumble, startGamepadStream } from "./api";
import {
  BUTTON_FLAGS,
  type GamepadInfo,
  type GamepadInputFrame,
  type StickPreviewSettings,
} from "./types";

function StickCanvas({
  label,
  raw,
  processed,
  deadzone,
  trail,
  rawLabel,
  processedLabel,
}: {
  label: string;
  raw: [number, number];
  processed: [number, number];
  deadzone: number;
  trail: ReadonlyArray<[number, number]>;
  rawLabel: string;
  processedLabel: string;
}): ReactNode {
  const toSvg = (pt: [number, number]): [number, number] => [
    85 + pt[0] * 68,
    85 - pt[1] * 68,
  ];
  const [rx, ry] = toSvg(raw);
  const [px, py] = toSvg(processed);
  const dzR = Math.max(0, Math.min(0.45, deadzone)) * 68;
  const trailPath = useMemo(() => {
    if (trail.length < 2) return "";
    return trail
      .map((pt, i) => {
        const [tx, ty] = toSvg(pt);
        return `${i === 0 ? "M" : "L"}${tx.toFixed(1)} ${ty.toFixed(1)}`;
      })
      .join(" ");
  }, [trail]);

  const rawMag = Math.min(1, Math.hypot(raw[0], raw[1]));
  const procMag = Math.min(1, Math.hypot(processed[0], processed[1]));

  return (
    <div className="gp-stick-box">
      <div className="gp-meter-head" style={{ width: "100%" }}>
        <span>{label}</span>
        <span>
          {(rawMag * 100).toFixed(0)}% / {(procMag * 100).toFixed(0)}%
        </span>
      </div>
      <svg className="gp-stick-svg" viewBox="0 0 170 170" role="img" aria-label={label}>
        <circle cx="85" cy="85" r="68" fill="none" stroke="var(--line-2)" strokeWidth="1.4" />
        <circle
          cx="85"
          cy="85"
          r="68"
          fill="none"
          stroke="var(--line-1)"
          strokeDasharray="3 4"
          strokeWidth="1"
        />
        <line x1="17" y1="85" x2="153" y2="85" stroke="var(--line-1)" strokeWidth="1" />
        <line x1="85" y1="17" x2="85" y2="153" stroke="var(--line-1)" strokeWidth="1" />
        {dzR > 1 ? (
          <circle
            cx="85"
            cy="85"
            r={dzR}
            fill="color-mix(in srgb, var(--warn) 12%, transparent)"
            stroke="color-mix(in srgb, var(--warn) 55%, transparent)"
            strokeWidth="1"
          />
        ) : null}
        {trailPath ? (
          <path
            d={trailPath}
            fill="none"
            stroke="color-mix(in srgb, var(--accent) 45%, transparent)"
            strokeWidth="1.5"
          />
        ) : null}
        <circle
          cx={rx}
          cy={ry}
          r="5"
          fill="none"
          stroke="var(--text-2)"
          strokeWidth="1.8"
        />
        <circle cx={px} cy={py} r="4.5" fill="var(--accent)" />
      </svg>
      <div className="gp-stick-meta">
        <span>
          {rawLabel}: {raw[0].toFixed(2)}, {raw[1].toFixed(2)}
        </span>
        <span>
          {processedLabel}: {processed[0].toFixed(2)}, {processed[1].toFixed(2)}
        </span>
      </div>
    </div>
  );
}

const EMPTY_FRAME = (deviceId: string): GamepadInputFrame => ({
  deviceId,
  timestampMs: 0,
  pollingRateHz: 0,
  buttons: 0,
  leftStick: [0, 0],
  rightStick: [0, 0],
  leftTrigger: 0,
  rightTrigger: 0,
  gyro: null,
  accel: null,
  touchpad: null,
  rawSource: "idle",
});

export function LiveTester({
  gamepad,
  stickSettings,
  notify,
  active,
}: {
  gamepad: GamepadInfo;
  stickSettings: StickPreviewSettings;
  notify: Notify;
  active: boolean;
}): ReactNode {
  const t = useHubT();
  const [frame, setFrame] = useState<GamepadInputFrame>(() => EMPTY_FRAME(gamepad.id));
  const [leftTrail, setLeftTrail] = useState<Array<[number, number]>>([]);
  const [rightTrail, setRightTrail] = useState<Array<[number, number]>>([]);
  const [rumbling, setRumbling] = useState(false);
  const trailCounter = useRef(0);

  useEffect(() => {
    setFrame(EMPTY_FRAME(gamepad.id));
    setLeftTrail([]);
    setRightTrail([]);
    if (!active) return;

    if (!isTauriRuntime()) {
      // Interactive browser-preview demo pulse so the tester visualizes cleanly without Tauri.
      let angle = 0;
      const timer = window.setInterval(() => {
        angle += 0.08;
        const lx = Math.cos(angle) * 0.72;
        const ly = Math.sin(angle) * 0.72;
        const rx = Math.sin(angle * 0.7) * 0.45;
        const ry = Math.cos(angle * 0.7) * 0.45;
        const btn = Math.sin(angle) > 0.5 ? BUTTON_FLAGS.A : 0;
        const sim: GamepadInputFrame = {
          deviceId: gamepad.id,
          timestampMs: Date.now(),
          pollingRateHz: gamepad.pollingRateHz ?? 250,
          buttons: btn,
          leftStick: [lx, ly],
          rightStick: [rx, ry],
          leftTrigger: (Math.sin(angle) + 1) * 0.45,
          rightTrigger: (Math.cos(angle) + 1) * 0.45,
          gyro: gamepad.capabilities.gyro ? [Math.sin(angle) * 18, Math.cos(angle) * 12, 2.5] : null,
          accel: gamepad.capabilities.gyro ? [0.02, -0.01, 0.99] : null,
          touchpad: gamepad.capabilities.touchpad
            ? [
                { active: true, id: 1, x: Math.round(960 + Math.cos(angle) * 420), y: Math.round(540 + Math.sin(angle) * 260) },
                { active: false, id: 0, x: 0, y: 0 },
              ]
            : null,
          rawSource: "preview",
        };
        setFrame(sim);
        setLeftTrail((prev) => [...prev.slice(-48), [lx, ly]]);
        setRightTrail((prev) => [...prev.slice(-48), [rx, ry]]);
      }, 40);
      return () => window.clearInterval(timer);
    }

    let cancelled = false;
    let stopFn: (() => Promise<void>) | undefined;
    void startGamepadStream(gamepad.id, (next) => {
      if (cancelled) return;
      setFrame(next);
      trailCounter.current += 1;
      if (trailCounter.current % 2 === 0) {
        if (Math.hypot(next.leftStick[0], next.leftStick[1]) > 0.08) {
          setLeftTrail((prev) => [...prev.slice(-64), next.leftStick]);
        }
        if (Math.hypot(next.rightStick[0], next.rightStick[1]) > 0.08) {
          setRightTrail((prev) => [...prev.slice(-64), next.rightStick]);
        }
      }
    })
      .then((stop) => {
        if (cancelled) void stop();
        else stopFn = stop;
      })
      .catch((error: unknown) => {
        if (!cancelled) {
          notify("error", t.gamepad.streamFailed(String(error)));
        }
      });

    return () => {
      cancelled = true;
      if (stopFn) void stopFn();
    };
  }, [active, gamepad.id, gamepad.capabilities.gyro, gamepad.capabilities.touchpad, gamepad.pollingRateHz, notify, t.gamepad]);

  const leftProcessed = useMemo(
    () => applyStickCurve(frame.leftStick, stickSettings),
    [frame.leftStick, stickSettings],
  );
  const rightProcessed = useMemo(
    () => applyStickCurve(frame.rightStick, stickSettings),
    [frame.rightStick, stickSettings],
  );

  const handleRumbleTest = (): void => {
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setRumbling(true);
    void setGamepadRumble({
      deviceId: gamepad.id,
      leftMotor: 90,
      rightMotor: 90,
      durationMs: 320,
    })
      .then(() => notify("success", t.gamepad.rumbleSent))
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => {
        window.setTimeout(() => setRumbling(false), 350);
      });
  };

  const isNintendo = gamepad.family === "switchPro";
  const isSony =
    gamepad.family === "dualSense" ||
    gamepad.family === "dualSenseEdge" ||
    gamepad.family === "dualShock4";

  const buttonBadges: Array<{ bit: number; label: string }> = [
    { bit: BUTTON_FLAGS.A, label: isSony ? "✕" : isNintendo ? "B" : "A" },
    { bit: BUTTON_FLAGS.B, label: isSony ? "○" : isNintendo ? "A" : "B" },
    { bit: BUTTON_FLAGS.X, label: isSony ? "□" : isNintendo ? "Y" : "X" },
    { bit: BUTTON_FLAGS.Y, label: isSony ? "△" : isNintendo ? "X" : "Y" },
    { bit: BUTTON_FLAGS.LB, label: isSony ? "L1" : "LB" },
    { bit: BUTTON_FLAGS.RB, label: isSony ? "R1" : "RB" },
    { bit: BUTTON_FLAGS.BACK, label: isSony ? "Create" : isNintendo ? "−" : "View" },
    { bit: BUTTON_FLAGS.START, label: isSony ? "Options" : isNintendo ? "+" : "Menu" },
    { bit: BUTTON_FLAGS.GUIDE, label: isSony ? "PS" : "Home" },
    { bit: BUTTON_FLAGS.LS, label: "L3" },
    { bit: BUTTON_FLAGS.RS, label: "R3" },
    { bit: BUTTON_FLAGS.DPAD_UP, label: "↑" },
    { bit: BUTTON_FLAGS.DPAD_DOWN, label: "↓" },
    { bit: BUTTON_FLAGS.DPAD_LEFT, label: "←" },
    { bit: BUTTON_FLAGS.DPAD_RIGHT, label: "→" },
    ...(gamepad.capabilities.touchpad ? [{ bit: BUTTON_FLAGS.TOUCHPAD, label: "Touchpad" }] : []),
    ...(gamepad.capabilities.muteLed ? [{ bit: BUTTON_FLAGS.MUTE, label: "Mute" }] : []),
    ...(gamepad.family === "dualSenseEdge"
      ? [
          { bit: BUTTON_FLAGS.FN_L, label: "Fn-L" },
          { bit: BUTTON_FLAGS.FN_R, label: "Fn-R" },
          { bit: BUTTON_FLAGS.PADDLE_1, label: "P1" },
          { bit: BUTTON_FLAGS.PADDLE_2, label: "P2" },
        ]
      : gamepad.capabilities.backPaddles >= 4
        ? [
            { bit: BUTTON_FLAGS.PADDLE_1, label: "P1/M1" },
            { bit: BUTTON_FLAGS.PADDLE_2, label: "P2/M2" },
            { bit: BUTTON_FLAGS.PADDLE_3, label: "P3/M3" },
            { bit: BUTTON_FLAGS.PADDLE_4, label: "P4/M4" },
          ]
        : []),
  ];

  const hzDisplay = frame.pollingRateHz > 0
    ? `${Math.round(frame.pollingRateHz)} Hz`
    : gamepad.pollingRateHz
      ? `~${Math.round(gamepad.pollingRateHz)} Hz`
      : "—";

  return (
    <div className="gp-card">
      <div className="gp-card-head">
        <span className="gp-card-title">
          <Activity size={16} aria-hidden="true" />
          {t.gamepad.liveTesterTitle}
        </span>
        <div className="gp-pill-row">
          <span className="hub-device-via">
            {t.gamepad.pollingRate}: {hzDisplay}
          </span>
          <button
            type="button"
            className="om-btn is-sm"
            onClick={() => {
              setLeftTrail([]);
              setRightTrail([]);
            }}
          >
            {t.gamepad.clearTrail}
          </button>
          {gamepad.capabilities.rumble ? (
            <button
              type="button"
              className="om-btn is-sm is-primary"
              disabled={rumbling}
              onClick={handleRumbleTest}
            >
              <Vibrate size={13} aria-hidden="true" />
              {t.gamepad.rumbleTest}
            </button>
          ) : null}
        </div>
      </div>

      <div className="gp-card-body">
        <div className="gp-sticks-grid">
          <StickCanvas
            label={t.gamepad.leftStick}
            raw={frame.leftStick}
            processed={leftProcessed}
            deadzone={stickSettings.innerDeadzone}
            trail={leftTrail}
            rawLabel={t.gamepad.raw}
            processedLabel={t.gamepad.processed}
          />
          <StickCanvas
            label={t.gamepad.rightStick}
            raw={frame.rightStick}
            processed={rightProcessed}
            deadzone={stickSettings.innerDeadzone}
            trail={rightTrail}
            rawLabel={t.gamepad.raw}
            processedLabel={t.gamepad.processed}
          />
        </div>

        <div className="gp-triggers-row">
          <div className="gp-meter">
            <div className="gp-meter-head">
              <span>{isSony ? "L2" : isNintendo ? "ZL" : "LT"}</span>
              <span>{Math.round(frame.leftTrigger * 100)}%</span>
            </div>
            <div className="gp-meter-track">
              <div
                className="gp-meter-fill"
                style={{ width: `${Math.round(frame.leftTrigger * 100)}%` }}
              />
            </div>
          </div>
          <div className="gp-meter">
            <div className="gp-meter-head">
              <span>{isSony ? "R2" : isNintendo ? "ZR" : "RT"}</span>
              <span>{Math.round(frame.rightTrigger * 100)}%</span>
            </div>
            <div className="gp-meter-track">
              <div
                className="gp-meter-fill"
                style={{ width: `${Math.round(frame.rightTrigger * 100)}%` }}
              />
            </div>
          </div>
        </div>

        <div className="gp-buttons-grid" aria-label={t.gamepad.buttonsLabel}>
          {buttonBadges.map((b) => {
            const pressed = (frame.buttons & b.bit) !== 0;
            return (
              <span key={b.bit} className={`gp-btn-pill${pressed ? " is-pressed" : ""}`}>
                {b.label}
              </span>
            );
          })}
        </div>

        {gamepad.capabilities.gyro ? (
          <div className="gp-imu-grid">
            <div className="gp-imu-box">
              <span className="gp-card-title" style={{ fontSize: "12.5px" }}>
                <Compass size={14} aria-hidden="true" />
                {t.gamepad.gyroLabel}
              </span>
              <div className="gp-imu-values">
                <span>
                  <small>X</small>
                  {(frame.gyro?.[0] ?? 0).toFixed(1)}°/s
                </span>
                <span>
                  <small>Y</small>
                  {(frame.gyro?.[1] ?? 0).toFixed(1)}°/s
                </span>
                <span>
                  <small>Z</small>
                  {(frame.gyro?.[2] ?? 0).toFixed(1)}°/s
                </span>
              </div>
            </div>
            <div className="gp-imu-box">
              <span className="gp-card-title" style={{ fontSize: "12.5px" }}>
                <Gamepad2 size={14} aria-hidden="true" />
                {t.gamepad.accelLabel}
              </span>
              <div className="gp-imu-values">
                <span>
                  <small>X</small>
                  {(frame.accel?.[0] ?? 0).toFixed(2)} g
                </span>
                <span>
                  <small>Y</small>
                  {(frame.accel?.[1] ?? 0).toFixed(2)} g
                </span>
                <span>
                  <small>Z</small>
                  {(frame.accel?.[2] ?? 0).toFixed(2)} g
                </span>
              </div>
            </div>
          </div>
        ) : null}

        {gamepad.capabilities.touchpad && frame.touchpad ? (
          <div>
            <div className="gp-control-hint" style={{ marginBottom: 6 }}>
              {t.gamepad.touchpadPreview}
            </div>
            <div className="gp-touchpad">
              {frame.touchpad.map((pt, idx) =>
                pt.active ? (
                  <span
                    key={idx}
                    className="gp-touch-dot"
                    style={{
                      left: `${Math.min(100, Math.max(0, (pt.x / 1920) * 100))}%`,
                      top: `${Math.min(100, Math.max(0, (pt.y / 1080) * 100))}%`,
                    }}
                  />
                ) : null,
              )}
            </div>
          </div>
        ) : null}
      </div>
    </div>
  );
}
