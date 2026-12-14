/**
 * USB / 2.4G HID vendor editor for GameSir, 8BitDo, BIGBIG WON ZKM, and Flydigi.
 * GearPulse is licensed under AGPL-3.0-or-later.
 */

import { CheckCircle2, RotateCcw, Upload, Vibrate } from "lucide-react";
import type { ReactNode } from "react";
import { SwitchButton } from "../../shared/ui";
import { hexToRgbObj, hexToRgbTuple, hexToU32Rgb, rgbObjToHex, rgbTupleToHex, u32RgbToHex } from "./api";
import type { VendorMessages } from "./i18n";
import type { HidVendorConfig, HidVendorPatch, VendorBrand } from "./types";

interface HidVendorEditorProps {
  readonly t: VendorMessages;
  readonly path: string;
  readonly initial: HidVendorConfig;
  readonly previous: HidVendorConfig | null;
  readonly draft: HidVendorConfig;
  readonly writesBlocked: boolean;
  readonly busy: boolean;
  readonly verifiedState: "idle" | "verified" | "mismatch" | "restored";
  readonly onChangeDraft: (next: HidVendorConfig) => void;
  readonly onApply: (patch: HidVendorPatch) => void;
  readonly onRestorePrevious: () => void;
  readonly onRevertInitial: () => void;
  readonly onTestRumble: (brand: VendorBrand, path: string) => void;
}

export function HidVendorEditor({
  t,
  path,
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
  onTestRumble,
}: HidVendorEditorProps): ReactNode {
  const isReadOnly =
    (draft.brand === "gameSir" && !draft.config.profileWritable) ||
    (draft.brand === "flydigi" && !draft.config.writable);

  const buildPatch = (): HidVendorPatch => {
    switch (draft.brand) {
      case "gameSir":
        return {
          brand: "gameSir",
          patch: {
            activeProfile: draft.config.activeProfile,
            gameProfile: draft.config.gameProfile,
            lightProfile: draft.config.lightProfile,
          },
        };
      case "eightBitDo": {
        const slot = draft.config.slots[draft.config.activeSlot] ?? draft.config.slots[0];
        return {
          brand: "eightBitDo",
          patch: {
            activeSlot: draft.config.activeSlot,
            ledTheme: draft.config.ledTheme ?? undefined,
            slot,
          },
        };
      }
      case "bigBigWonZkm":
        return {
          brand: "bigBigWonZkm",
          patch: {
            pollingRateHz: draft.config.pollingRateHz ?? undefined,
            ledBrightness: draft.config.ledBrightness ?? undefined,
            logoColor: draft.config.logoColor ?? undefined,
            profile280: draft.config.profileWritable ? draft.config.profile280 ?? undefined : undefined,
          },
        };
      case "flydigi":
        return {
          brand: "flydigi",
          patch: {
            activeSlot: draft.config.activeSlot ?? undefined,
            sleepMinutes: draft.config.global?.sleepMinutes,
            usbReportRateHz: draft.config.global?.usbReportRateHz,
            stickAutoAdjust: draft.config.global?.stickAutoAdjust,
            localMapping: draft.config.global?.localMapping,
            xinputHome: draft.config.global?.xinputHome,
          },
        };
    }
  };

  const canRumble = draft.brand === "gameSir" || draft.brand === "flydigi";

  return (
    <div className="hub-card">
      <div className="gpv-toolbar">
        <div>
          <strong>
            {draft.brand === "gameSir"
              ? `GameSir (${draft.config.firmware?.controller || "HID"})`
              : draft.brand === "eightBitDo"
                ? `8BitDo (${draft.config.generation === "ultimate2" ? "Ultimate 2" : "Ultimate / Pro 2"})`
                : draft.brand === "bigBigWonZkm"
                  ? `BIGBIG WON ZKM (${draft.config.modelMarker || "413D:2104"})`
                  : draft.config.modelName}
          </strong>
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
          {canRumble ? (
            <button
              type="button"
              className="gpv-btn"
              disabled={busy}
              onClick={() => onTestRumble(draft.brand, path)}
            >
              <Vibrate size={14} aria-hidden="true" />
              {t.actions.testRumble}
            </button>
          ) : null}
          <button
            type="button"
            className="gpv-btn"
            disabled={writesBlocked || busy || !previous || isReadOnly}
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
            disabled={writesBlocked || busy || isReadOnly}
            onClick={() => onApply(buildPatch())}
          >
            <Upload size={14} aria-hidden="true" />
            {busy ? t.actions.applying : t.actions.apply}
          </button>
        </div>
      </div>

      {isReadOnly ? (
        <div className="gpv-banner gpv-banner--warn" style={{ margin: 12 }}>
          <div className="gpv-banner-body">{t.safety.readOnlyModel}</div>
        </div>
      ) : null}

      {draft.brand === "gameSir" && draft.config.gameProfile && draft.config.lightProfile ? (
        <div className="hub-control-row">
          <div className="gpv-grid-2">
            <div className="gpv-zone-card">
              <strong>{t.tabs.rgb}</strong>
              <div className="gpv-color-row">
                <span className="hub-control-hint">{t.rgb.logoColor}</span>
                <input
                  type="color"
                  className="gpv-color-input"
                  value={rgbObjToHex(draft.config.lightProfile.profileLed)}
                  onInput={(e) => {
                    const rgb = hexToRgbObj((e.currentTarget as HTMLInputElement).value);
                    if (!rgb) return;
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        lightProfile: { ...draft.config.lightProfile!, profileLed: rgb },
                      },
                    });
                  }}
                />
              </div>
              <div className="gpv-color-row">
                <span className="hub-control-hint">{t.rgb.raiseToWake}</span>
                <SwitchButton
                  value={draft.config.lightProfile.raiseToWake}
                  label={t.rgb.raiseToWake}
                  onChange={(raiseToWake) =>
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        lightProfile: { ...draft.config.lightProfile!, raiseToWake },
                      },
                    })
                  }
                />
              </div>
              <label className="hub-control-hint">
                {t.power.sleepTimer}: {draft.config.lightProfile.standbyMinutes}m
                <input
                  type="range"
                  min={0}
                  max={30}
                  value={draft.config.lightProfile.standbyMinutes}
                  onInput={(e) => {
                    const standbyMinutes = Number((e.currentTarget as HTMLInputElement).value);
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        lightProfile: { ...draft.config.lightProfile!, standbyMinutes },
                      },
                    });
                  }}
                />
              </label>
            </div>

            <div className="gpv-zone-card">
              <strong>{t.tabs.sticks} & {t.tabs.triggers}</strong>
              <label className="hub-control-hint">
                {t.sticks.left} {t.sticks.innerDeadzone}: {draft.config.gameProfile.leftStick.deadzone.start}%
                <input
                  type="range"
                  min={0}
                  max={40}
                  value={draft.config.gameProfile.leftStick.deadzone.start}
                  onInput={(e) => {
                    const start = Number((e.currentTarget as HTMLInputElement).value);
                    const gp = draft.config.gameProfile!;
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        gameProfile: {
                          ...gp,
                          leftStick: { ...gp.leftStick, deadzone: { ...gp.leftStick.deadzone, start } },
                        },
                      },
                    });
                  }}
                />
              </label>
              <label className="hub-control-hint">
                {t.sticks.right} {t.sticks.innerDeadzone}: {draft.config.gameProfile.rightStick.deadzone.start}%
                <input
                  type="range"
                  min={0}
                  max={40}
                  value={draft.config.gameProfile.rightStick.deadzone.start}
                  onInput={(e) => {
                    const start = Number((e.currentTarget as HTMLInputElement).value);
                    const gp = draft.config.gameProfile!;
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        gameProfile: {
                          ...gp,
                          rightStick: { ...gp.rightStick, deadzone: { ...gp.rightStick.deadzone, start } },
                        },
                      },
                    });
                  }}
                />
              </label>
              <div className="gpv-color-row">
                <span className="hub-control-hint">LT {t.triggers.hairTrigger}</span>
                <SwitchButton
                  value={draft.config.gameProfile.lt.hairTrigger.enabled}
                  label={t.triggers.hairTrigger}
                  onChange={(enabled) => {
                    const gp = draft.config.gameProfile!;
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        gameProfile: {
                          ...gp,
                          lt: { ...gp.lt, hairTrigger: { ...gp.lt.hairTrigger, enabled } },
                        },
                      },
                    });
                  }}
                />
              </div>
              <div className="gpv-color-row">
                <span className="hub-control-hint">RT {t.triggers.hairTrigger}</span>
                <SwitchButton
                  value={draft.config.gameProfile.rt.hairTrigger.enabled}
                  label={t.triggers.hairTrigger}
                  onChange={(enabled) => {
                    const gp = draft.config.gameProfile!;
                    onChangeDraft({
                      brand: "gameSir",
                      config: {
                        ...draft.config,
                        gameProfile: {
                          ...gp,
                          rt: { ...gp.rt, hairTrigger: { ...gp.rt.hairTrigger, enabled } },
                        },
                      },
                    });
                  }}
                />
              </div>
            </div>
          </div>
        </div>
      ) : null}

      {draft.brand === "eightBitDo" ? (
        <div className="hub-control-row">
          <div className="hub-choice-row">
            {draft.config.slots.map((s) => (
              <button
                key={s.slot}
                type="button"
                className={`hub-choice ${draft.config.activeSlot === s.slot ? "is-active" : ""}`}
                onClick={() =>
                  onChangeDraft({
                    brand: "eightBitDo",
                    config: { ...draft.config, activeSlot: s.slot },
                  })
                }
              >
                {s.name || `${t.power.activeSlot} ${s.slot + 1}`}
              </button>
            ))}
          </div>
          {(() => {
            const cur = draft.config.slots[draft.config.activeSlot] ?? draft.config.slots[0];
            if (!cur) return null;
            const updateCur = (nextSlot: typeof cur): void => {
              const slots = draft.config.slots.map((s) => (s.slot === cur.slot ? nextSlot : s));
              onChangeDraft({ brand: "eightBitDo", config: { ...draft.config, slots } });
            };
            return (
              <div className="gpv-grid-2">
                <div className="gpv-zone-card">
                  <strong>{t.tabs.sticks} & {t.tabs.power}</strong>
                  <label className="hub-control-hint">
                    {t.sticks.left}: {cur.leftStickInner} / {cur.leftStickOuter}
                    <input
                      type="range"
                      min={0}
                      max={64}
                      value={cur.leftStickInner}
                      onInput={(e) =>
                        updateCur({
                          ...cur,
                          sticksEnabled: true,
                          leftStickInner: Number((e.currentTarget as HTMLInputElement).value),
                        })
                      }
                    />
                  </label>
                  <label className="hub-control-hint">
                    {t.power.leftGrip}: {cur.rumbleLeft}%
                    <input
                      type="range"
                      min={0}
                      max={100}
                      value={cur.rumbleLeft}
                      onInput={(e) =>
                        updateCur({
                          ...cur,
                          rumbleEnabled: true,
                          rumbleLeft: Number((e.currentTarget as HTMLInputElement).value),
                        })
                      }
                    />
                  </label>
                </div>
                {draft.config.generation === "ultimate2" && cur.ledDynamicColor !== null ? (
                  <div className="gpv-zone-card">
                    <strong>{t.tabs.rgb}</strong>
                    <div className="gpv-color-row">
                      <span className="hub-control-hint">{t.rgb.color}</span>
                      <input
                        type="color"
                        className="gpv-color-input"
                        value={u32RgbToHex(cur.ledDynamicColor)}
                        onInput={(e) => {
                          const c = hexToU32Rgb((e.currentTarget as HTMLInputElement).value);
                          if (c !== null) updateCur({ ...cur, ledDynamicColor: c });
                        }}
                      />
                    </div>
                  </div>
                ) : null}
              </div>
            );
          })()}
        </div>
      ) : null}

      {draft.brand === "bigBigWonZkm" ? (
        <div className="hub-control-row">
          {!draft.config.profileWritable ? (
            <div className="gpv-banner gpv-banner--warn">
              <div className="gpv-banner-body">{t.safety.readOnlyZkm}</div>
            </div>
          ) : null}
          <div className="gpv-grid-2">
            <div className="gpv-zone-card">
              <strong>{t.tabs.rgb} & {t.power.pollingRate}</strong>
              {draft.config.ledBrightness !== null ? (
                <label className="hub-control-hint">
                  {t.rgb.brightness}: {Math.round((draft.config.ledBrightness / 255) * 100)}%
                  <input
                    type="range"
                    min={0}
                    max={255}
                    value={draft.config.ledBrightness}
                    onInput={(e) =>
                      onChangeDraft({
                        brand: "bigBigWonZkm",
                        config: {
                          ...draft.config,
                          ledBrightness: Number((e.currentTarget as HTMLInputElement).value),
                        },
                      })
                    }
                  />
                </label>
              ) : null}
              {draft.config.logoColor ? (
                <div className="gpv-color-row">
                  <span className="hub-control-hint">{t.rgb.logoColor}</span>
                  <input
                    type="color"
                    className="gpv-color-input"
                    value={rgbTupleToHex(draft.config.logoColor)}
                    onInput={(e) => {
                      const rgb = hexToRgbTuple((e.currentTarget as HTMLInputElement).value);
                      if (rgb) {
                        onChangeDraft({
                          brand: "bigBigWonZkm",
                          config: { ...draft.config, logoColor: rgb },
                        });
                      }
                    }}
                  />
                </div>
              ) : null}
              <div className="hub-choice-row">
                {[250, 500, 1000, 2000].map((hz) => (
                  <button
                    key={hz}
                    type="button"
                    className={`hub-choice ${draft.config.pollingRateHz === hz ? "is-active" : ""}`}
                    onClick={() =>
                      onChangeDraft({
                        brand: "bigBigWonZkm",
                        config: { ...draft.config, pollingRateHz: hz },
                      })
                    }
                  >
                    {hz} Hz
                  </button>
                ))}
              </div>
            </div>
            {draft.config.profileWritable && draft.config.profile280 ? (
              <div className="gpv-zone-card">
                <strong>280_v36 {t.tabs.sticks} & {t.tabs.triggers}</strong>
                <label className="hub-control-hint">
                  {t.sticks.left} {t.sticks.innerDeadzone}: {draft.config.profile280.leftStick.deadzone}%
                  <input
                    type="range"
                    min={0}
                    max={40}
                    value={draft.config.profile280.leftStick.deadzone}
                    onInput={(e) => {
                      const deadzone = Number((e.currentTarget as HTMLInputElement).value);
                      const p = draft.config.profile280!;
                      onChangeDraft({
                        brand: "bigBigWonZkm",
                        config: {
                          ...draft.config,
                          profile280: { ...p, leftStick: { ...p.leftStick, deadzone } },
                        },
                      });
                    }}
                  />
                </label>
                <div className="gpv-color-row">
                  <span className="hub-control-hint">LT {t.triggers.hairTrigger}</span>
                  <SwitchButton
                    value={draft.config.profile280.hairTriggerLeft}
                    label={t.triggers.hairTrigger}
                    onChange={(hairTriggerLeft) =>
                      onChangeDraft({
                        brand: "bigBigWonZkm",
                        config: {
                          ...draft.config,
                          profile280: { ...draft.config.profile280!, hairTriggerLeft },
                        },
                      })
                    }
                  />
                </div>
              </div>
            ) : null}
          </div>
        </div>
      ) : null}

      {draft.brand === "flydigi" && draft.config.global ? (
        <div className="hub-control-row">
          <div className="gpv-grid-2">
            <div className="gpv-zone-card">
              <strong>{t.power.sleepTimer} & {t.power.pollingRate}</strong>
              <label className="hub-control-hint">
                {t.power.sleepTimer}: {draft.config.global.sleepMinutes}m
                <input
                  type="range"
                  min={0}
                  max={60}
                  value={draft.config.global.sleepMinutes}
                  onInput={(e) => {
                    const sleepMinutes = Number((e.currentTarget as HTMLInputElement).value);
                    onChangeDraft({
                      brand: "flydigi",
                      config: {
                        ...draft.config,
                        global: { ...draft.config.global!, sleepMinutes },
                      },
                    });
                  }}
                />
              </label>
              <div className="hub-choice-row">
                {[125, 250, 500, 1000].map((hz) => (
                  <button
                    key={hz}
                    type="button"
                    className={`hub-choice ${draft.config.global!.usbReportRateHz === hz ? "is-active" : ""}`}
                    onClick={() =>
                      onChangeDraft({
                        brand: "flydigi",
                        config: {
                          ...draft.config,
                          global: { ...draft.config.global!, usbReportRateHz: hz },
                        },
                      })
                    }
                  >
                    {hz} Hz
                  </button>
                ))}
              </div>
            </div>
            <div className="gpv-zone-card">
              <div className="gpv-color-row">
                <span className="hub-control-hint">{t.sticks.autoCenter}</span>
                <SwitchButton
                  value={draft.config.global.stickAutoAdjust}
                  label={t.sticks.autoCenter}
                  onChange={(stickAutoAdjust) =>
                    onChangeDraft({
                      brand: "flydigi",
                      config: {
                        ...draft.config,
                        global: { ...draft.config.global!, stickAutoAdjust },
                      },
                    })
                  }
                />
              </div>
              <div className="gpv-color-row">
                <span className="hub-control-hint">{t.power.localMapping}</span>
                <SwitchButton
                  value={draft.config.global.localMapping}
                  label={t.power.localMapping}
                  onChange={(localMapping) =>
                    onChangeDraft({
                      brand: "flydigi",
                      config: {
                        ...draft.config,
                        global: { ...draft.config.global!, localMapping },
                      },
                    })
                  }
                />
              </div>
              <div className="gpv-color-row">
                <span className="hub-control-hint">{t.power.xinputHome}</span>
                <SwitchButton
                  value={draft.config.global.xinputHome}
                  label={t.power.xinputHome}
                  onChange={(xinputHome) =>
                    onChangeDraft({
                      brand: "flydigi",
                      config: {
                        ...draft.config,
                        global: { ...draft.config.global!, xinputHome },
                      },
                    })
                  }
                />
              </div>
            </div>
          </div>
        </div>
      ) : null}
    </div>
  );
}
