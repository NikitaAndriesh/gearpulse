import { useState, type ReactNode } from "react";
import {
  Cpu,
  Gamepad2,
  Lightbulb,
  Sliders,
  Sparkles,
  Tag,
} from "lucide-react";
import { isTauriRuntime } from "../hub/api";
import { useHubT } from "../hub/i18n";
import type { Notify } from "../hub/types";
import { applyGamepadPatch, curvePresetExponent, setGamepadModelOverride } from "./api";
import { DualSenseControls } from "./DualSenseControls";
import { LiveTester } from "./LiveTester";
import { ManbaOneControls } from "./ManbaOneControls";
import { XboxControls } from "./XboxControls";
import { GamepadVendorPanel } from "./vendors/VendorPanel";
import { supportsKeyLinkerHint } from "./vendors/api";
import { RemapPanel } from "./remap/RemapPanel";
import type {
  GamepadInfo,
  GamepadTab,
  StickCurvePreset,
  StickPreviewSettings,
} from "./types";
import "./gamepad.css";

function CurvePlot({ settings }: { settings: StickPreviewSettings }): ReactNode {
  const exp = curvePresetExponent(settings.curve);
  const pts: string[] = [];
  for (let i = 0; i <= 32; i++) {
    const x = i / 32;
    let y = 0;
    if (x > settings.innerDeadzone) {
      const span = Math.max(0.1, settings.outerDeadzone - settings.innerDeadzone);
      const norm = Math.min(1, (x - settings.innerDeadzone) / span);
      y = Math.pow(norm, exp);
    }
    const sx = 18 + x * 204;
    const sy = 154 - y * 130;
    pts.push(`${i === 0 ? "M" : "L"}${sx.toFixed(1)} ${sy.toFixed(1)}`);
  }

  return (
    <svg className="gp-curve-svg" viewBox="0 0 240 172" aria-hidden="true">
      <line x1="18" y1="154" x2="222" y2="154" stroke="var(--line-2)" strokeWidth="1" />
      <line x1="18" y1="24" x2="18" y2="154" stroke="var(--line-2)" strokeWidth="1" />
      <line
        x1="18"
        y1="154"
        x2="222"
        y2="24"
        stroke="var(--line-1)"
        strokeDasharray="4 4"
        strokeWidth="1"
      />
      <path d={pts.join(" ")} fill="none" stroke="var(--accent)" strokeWidth="2.4" />
    </svg>
  );
}

function SwitchProLighting({
  gamepad,
  onUpdated,
  notify,
}: {
  gamepad: GamepadInfo;
  onUpdated: (gp: GamepadInfo) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const [leds, setLeds] = useState(0x01);
  const [busy, setBusy] = useState(false);

  const applyLeds = (mask: number): void => {
    setLeds(mask);
    if (!isTauriRuntime()) {
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setBusy(true);
    void applyGamepadPatch({ deviceId: gamepad.id, playerLeds: mask })
      .then((updated) => {
        if (updated) onUpdated(updated);
        notify("success", t.gamepad.lightingApplied);
      })
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => setBusy(false));
  };

  return (
    <div className="gp-card">
      <div className="gp-card-head">
        <span className="gp-card-title">
          <Lightbulb size={16} aria-hidden="true" />
          {t.gamepad.playerLeds}
        </span>
      </div>
      <div className="gp-card-body">
        <div className="hub-choice-row">
          {(
            [
              ["Off", 0x00],
              ["P1", 0x01],
              ["P1–P2", 0x03],
              ["P1–P3", 0x07],
              ["P1–P4", 0x0f],
            ] as Array<[string, number]>
          ).map(([lbl, mask]) => (
            <button
              key={lbl}
              type="button"
              disabled={busy}
              className={`hub-choice${leds === mask ? " is-active" : ""}`}
              onClick={() => applyLeds(mask)}
            >
              {lbl}
            </button>
          ))}
        </div>
      </div>
    </div>
  );
}

export function GamepadPanel({
  gamepad,
  activeTab,
  onUpdatedGamepad,
  onGamepadsReloaded,
  notify,
}: {
  gamepad: GamepadInfo;
  activeTab: GamepadTab;
  onUpdatedGamepad: (gp: GamepadInfo) => void;
  onGamepadsReloaded: (list: GamepadInfo[]) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const [stickSettings, setStickSettings] = useState<StickPreviewSettings>({
    innerDeadzone: 0.08,
    outerDeadzone: 1.0,
    curve: "linear",
    radialDeadzone: true,
  });
  const [overrideBusy, setOverrideBusy] = useState(false);

  const isPlayStation =
    gamepad.family === "dualSense" ||
    gamepad.family === "dualSenseEdge" ||
    gamepad.family === "dualShock4";
  const isXbox =
    gamepad.family === "xbox360" ||
    gamepad.family === "xboxSeries" ||
    gamepad.family === "xboxElite2";
  const isManba = gamepad.family === "manbaOne";
  // Manba One and other 045E:028E clones keep RGB, triggers and paddles behind KeyLinker BLE.
  const isKeyLinkerPad =
    isManba || (!isXbox && supportsKeyLinkerHint(gamepad.vendorId, gamepad.productId));
  const keyLinkerPanel = (initialTab: "rgb" | "triggers" | "remap"): ReactNode => (
    <div className="gp-card">
      <div className="gp-card-body">
        <GamepadVendorPanel
          deviceId={gamepad.id}
          vendorId={gamepad.vendorId}
          productId={gamepad.productId}
          initialTab={initialTab}
        />
      </div>
    </div>
  );

  const modelChoices =
    gamepad.suggestedModels.length > 0
      ? gamepad.suggestedModels
      : [
          "Manba One",
          "EasySMX X10 / X20",
          "Flydigi (XInput mode)",
          "8BitDo (XInput mode)",
          "GameSir (XInput mode)",
        ];

  const handleModelChange = (nextModel: string): void => {
    const clean = nextModel || null;
    if (!isTauriRuntime()) {
      const lower = (clean ?? "").toLowerCase();
      const updated: GamepadInfo = {
        ...gamepad,
        name: clean ?? gamepad.detectedModel,
        modelOverride: clean,
        family: lower.includes("manba") ? "manbaOne" : gamepad.family,
        brand: lower.includes("manba") ? "Manba" : gamepad.brand,
        capabilities: lower.includes("manba")
          ? {
              ...gamepad.capabilities,
              backPaddles: 4,
              onboardScreenConfig: true,
            }
          : gamepad.capabilities,
      };
      onUpdatedGamepad(updated);
      notify("info", t.gamepad.previewOnly);
      return;
    }
    setOverrideBusy(true);
    void setGamepadModelOverride(gamepad.id, clean)
      .then((list) => {
        onGamepadsReloaded(list);
        notify("success", t.gamepad.modelOverrideSaved);
      })
      .catch((err: unknown) => notify("error", String(err)))
      .finally(() => setOverrideBusy(false));
  };

  const vidHex = `0x${gamepad.vendorId.toString(16).toUpperCase().padStart(4, "0")}`;
  const pidHex = `0x${gamepad.productId.toString(16).toUpperCase().padStart(4, "0")}`;

  return (
    <div className="gp-panel">
      {activeTab === "overview" ? (
        <>
          <LiveTester
            gamepad={gamepad}
            stickSettings={stickSettings}
            notify={notify}
            active={activeTab === "overview"}
          />

          <div className="gp-card">
            <div className="gp-card-head">
              <span className="gp-card-title">
                <Tag size={16} aria-hidden="true" />
                {t.gamepad.identityTitle}
              </span>
              <span className="hub-device-via">
                {vidHex}:{pidHex}
              </span>
            </div>
            <div className="gp-card-body">
              {gamepad.cloneSuspected ? (
                <div className="gp-banner">
                  <div className="gp-banner-copy">
                    <strong>{t.gamepad.cloneDetectedTitle}</strong>
                    <span>{t.gamepad.cloneDetectedBody}</span>
                  </div>
                </div>
              ) : null}

              <div className="gp-pill-row">
                <label className="gp-control-hint" htmlFor="gp-model-override">
                  {t.gamepad.thisIsMyModel}:
                </label>
                <select
                  id="gp-model-override"
                  className="gp-select"
                  disabled={overrideBusy}
                  value={gamepad.modelOverride ?? ""}
                  onChange={(e) => handleModelChange(e.currentTarget.value)}
                >
                  <option value="">
                    {t.gamepad.autoDetectedOption(gamepad.detectedModel)}
                  </option>
                  {modelChoices.map((choice) => (
                    <option key={choice} value={choice}>
                      {choice}
                    </option>
                  ))}
                </select>
              </div>

              <div className="gp-spec-table">
                <div className="gp-spec-item">
                  <span>{t.gamepad.brandLabel}</span>
                  <strong>{gamepad.brand}</strong>
                </div>
                <div className="gp-spec-item">
                  <span>{t.gamepad.transportLabel}</span>
                  <strong>{gamepad.via}</strong>
                </div>
                <div className="gp-spec-item">
                  <span>{t.gamepad.sdlDbLabel}</span>
                  <strong>
                    {gamepad.capabilities.sdlMappingFound
                      ? t.gamepad.sdlMatched
                      : t.gamepad.sdlNative}
                  </strong>
                </div>
                {gamepad.usbDescriptor ? (
                  <div className="gp-spec-item">
                    <span>USB Descriptor</span>
                    <strong>
                      bcd 0x{gamepad.usbDescriptor.bcdDevice.toString(16).toUpperCase().padStart(4, "0")} ·{" "}
                      {gamepad.usbDescriptor.interfaceCount} ifaces ({gamepad.usbDescriptor.configTotalLength} B)
                    </strong>
                  </div>
                ) : null}
              </div>
            </div>
          </div>
        </>
      ) : null}

      {activeTab === "lighting" ? (
        isPlayStation ? (
          <DualSenseControls
            gamepad={gamepad}
            section="lighting"
            onUpdated={onUpdatedGamepad}
            notify={notify}
          />
        ) : isKeyLinkerPad ? (
          keyLinkerPanel("rgb")
        ) : gamepad.family === "switchPro" ? (
          <SwitchProLighting
            gamepad={gamepad}
            onUpdated={onUpdatedGamepad}
            notify={notify}
          />
        ) : (
          <div className="gp-card">
            <div className="gp-card-head">
              <span className="gp-card-title">
                <Lightbulb size={16} aria-hidden="true" />
                {t.gamepad.tabLighting}
              </span>
            </div>
            <div className="gp-card-body">
              <p className="hub-control-hint">{t.gamepad.noRgbNotice}</p>
            </div>
          </div>
        )
      ) : null}

      {activeTab === "triggers" ? (
        isPlayStation ? (
          <DualSenseControls
            gamepad={gamepad}
            section="triggers"
            onUpdated={onUpdatedGamepad}
            notify={notify}
          />
        ) : isXbox ? (
          <XboxControls gamepad={gamepad} section="triggers" notify={notify} />
        ) : isKeyLinkerPad ? (
          keyLinkerPanel("triggers")
        ) : (
          <div className="gp-card">
            <div className="gp-card-body">
              <p className="hub-control-hint">{t.gamepad.noAdaptiveTriggers}</p>
            </div>
          </div>
        )
      ) : null}

      {activeTab === "sticks" ? (
        <div className="gp-card">
          <div className="gp-card-head">
            <span className="gp-card-title">
              <Sliders size={16} aria-hidden="true" />
              {t.gamepad.sticksTitle}
            </span>
          </div>
          <div className="gp-card-body">
            <p className="hub-control-hint">{t.gamepad.sticksHint}</p>
            <div className="gp-imu-grid" style={{ alignItems: "center" }}>
              <CurvePlot settings={stickSettings} />
              <div style={{ display: "grid", gap: 10 }}>
                <label className="gp-meter">
                  <span className="gp-meter-head">
                    <span>{t.gamepad.innerDeadzone}</span>
                    <span>{Math.round(stickSettings.innerDeadzone * 100)}%</span>
                  </span>
                  <input
                    type="range"
                    min={0}
                    max={40}
                    value={Math.round(stickSettings.innerDeadzone * 100)}
                    onInput={(e) =>
                      setStickSettings((s) => ({
                        ...s,
                        innerDeadzone: Number(e.currentTarget.value) / 100,
                      }))
                    }
                  />
                </label>
                <label className="gp-meter">
                  <span className="gp-meter-head">
                    <span>{t.gamepad.outerDeadzone}</span>
                    <span>{Math.round(stickSettings.outerDeadzone * 100)}%</span>
                  </span>
                  <input
                    type="range"
                    min={55}
                    max={100}
                    value={Math.round(stickSettings.outerDeadzone * 100)}
                    onInput={(e) =>
                      setStickSettings((s) => ({
                        ...s,
                        outerDeadzone: Number(e.currentTarget.value) / 100,
                      }))
                    }
                  />
                </label>
                <div className="hub-choice-row">
                  {(["linear", "instant", "aggressive", "smooth", "delayed"] as StickCurvePreset[]).map(
                    (preset) => (
                      <button
                        key={preset}
                        type="button"
                        className={`hub-choice${stickSettings.curve === preset ? " is-active" : ""}`}
                        onClick={() => setStickSettings((s) => ({ ...s, curve: preset }))}
                      >
                        {preset}
                      </button>
                    ),
                  )}
                </div>
              </div>
            </div>
          </div>
        </div>
      ) : null}

      {activeTab === "mapping" ? (
        <div className="gp-panel">
          {isPlayStation ? (
            <DualSenseControls
              gamepad={gamepad}
              section="mapping"
              onUpdated={onUpdatedGamepad}
              notify={notify}
            />
          ) : isXbox ? (
            <XboxControls gamepad={gamepad} section="mapping" notify={notify} />
          ) : isKeyLinkerPad ? (
            <>
              {keyLinkerPanel("remap")}
              {isManba ? <ManbaOneControls gamepad={gamepad} section="mapping" notify={notify} /> : null}
            </>
          ) : (
            <div className="gp-card">
              <div className="gp-card-head">
                <span className="gp-card-title">
                  <Gamepad2 size={16} aria-hidden="true" />
                  {t.gamepad.tabMapping}
                </span>
              </div>
              <div className="gp-card-body">
                <p className="hub-control-hint">{t.gamepad.genericMappingHint}</p>
              </div>
            </div>
          )}

          <div className="gp-card">
            <div className="gp-card-head">
              <span className="gp-card-title">
                <Cpu size={16} aria-hidden="true" />
                {t.gamepad.systemRemapTitle}
              </span>
            </div>
            <div className="gp-card-body">
              <p className="hub-control-hint">{t.gamepad.systemRemapNote}</p>
              <RemapPanel notify={notify} />
            </div>
          </div>
        </div>
      ) : null}

      {activeTab === "vendor" ? (
        <div className="gp-card">
          <div className="gp-card-head">
            <span className="gp-card-title">
              <Sparkles size={16} aria-hidden="true" />
              {t.gamepad.tabVendor}
            </span>
          </div>
          <div className="gp-card-body">
            <GamepadVendorPanel
              deviceId={gamepad.id}
              vendorId={gamepad.vendorId}
              productId={gamepad.productId}
            />
            <p className="hub-control-hint">{t.gamepad.vendorFallbackNote}</p>
          </div>
        </div>
      ) : null}
    </div>
  );
}
