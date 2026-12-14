import {
  Plus,
  RotateCcw,
  Save,
  ShieldAlert,
  Sparkles,
  Trash2,
} from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { useHubT } from "../../hub/i18n";
import type { Notify } from "../../hub/types";
import { SwitchButton } from "../../shared/ui";
import { KeySelect, MacroEditor } from "./MacroEditor";
import type { KeyboardGroup } from "./keyboards";
import {
  DEFAULT_DOUBLE_TAP_MS,
  DEFAULT_HOLD_MS,
  MAX_TRIGGER_TIMING_MS,
  MIN_TRIGGER_TIMING_MS,
  VK_LBUTTON,
  VK_LCONTROL,
  VK_MBUTTON,
  VK_RBUTTON,
  VK_WHEEL_DOWN,
  VK_WHEEL_LEFT,
  VK_WHEEL_RIGHT,
  VK_WHEEL_UP,
  VK_XBUTTON1,
  VK_XBUTTON2,
  createDefaultProfile,
  createDefaultRule,
  createPresetRule,
  defaultModifiers,
  isUnsafeLeftClickTrigger,
  isWheelTriggerVk,
  normalizeAppExe,
  vkFromBrowserCode,
  vkLabel,
  type MacroRulePresetId,
} from "./serialization";
import type {
  InputRemapConfig,
  RawMouseInfo,
  RemapAction,
  RemapProfile,
  RemapRule,
  TriggerMode,
  TriggerModifiers,
} from "./types";

const COMBO_MODIFIERS = [
  { vk: 0xa2, label: "Ctrl" },
  { vk: 0xa0, label: "Shift" },
  { vk: 0xa4, label: "Alt" },
  { vk: 0x5b, label: "Win" },
] as const;

const TRIGGER_MODIFIER_KEYS: ReadonlyArray<{ key: keyof TriggerModifiers; label: string }> = [
  { key: "ctrl", label: "Ctrl" },
  { key: "alt", label: "Alt" },
  { key: "shift", label: "Shift" },
  { key: "win", label: "Win" },
];

function mouseVkFromDomButton(button: number): number | null {
  switch (button) {
    case 0: return VK_LBUTTON;
    case 1: return VK_MBUTTON;
    case 2: return VK_RBUTTON;
    case 3: return VK_XBUTTON1;
    case 4: return VK_XBUTTON2;
    default: return null;
  }
}

export function RemapRulesTab({
  config,
  savedConfig,
  rawKeyboards,
  rawMice = [],
  selectedVidPid,
  busy,
  onChangeDraft,
  onSave,
  onToggleEnabled,
  onRevert,
  notify,
}: {
  config: InputRemapConfig;
  savedConfig: InputRemapConfig;
  rawKeyboards: readonly KeyboardGroup[];
  rawMice?: readonly RawMouseInfo[];
  selectedVidPid: string | null;
  busy: boolean;
  onChangeDraft: (next: InputRemapConfig) => void;
  onSave: () => void;
  onToggleEnabled: (enabled: boolean) => void;
  onRevert: () => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;

  const [selectedProfileId, setSelectedProfileId] = useState<string | null>(
    () => config.profiles.find((p) => p.deviceVidPid === selectedVidPid)?.id ?? config.profiles[0]?.id ?? null,
  );
  const [capturingRuleId, setCapturingRuleId] = useState<string | null>(null);

  useEffect(() => {
    if (config.profiles.length === 0) {
      setSelectedProfileId(null);
    } else if (!config.profiles.some((p) => p.id === selectedProfileId)) {
      setSelectedProfileId(
        config.profiles.find((p) => p.deviceVidPid === selectedVidPid)?.id ?? config.profiles[0]?.id ?? null,
      );
    }
  }, [config.profiles, selectedProfileId, selectedVidPid]);

  // Interactive "Press to choose" trigger capture (keyboard keys + mouse buttons/wheel).
  useEffect(() => {
    if (!capturingRuleId) return;
    const applyCapturedTrigger = (
      vk: number,
      label: string,
      extended: boolean,
      modifiers?: TriggerModifiers,
    ): void => {
      setCapturingRuleId(null);
      const isWheel = isWheelTriggerVk(vk);
      const rules = (profile: RemapProfile): RemapRule[] =>
        capturingRuleId === "new"
          ? [
              {
                ...createDefaultRule(),
                trigger: {
                  vk,
                  extended,
                  label,
                  scanCode: null,
                  mode: "press",
                  modifiers: modifiers ?? defaultModifiers(),
                  timingMs: null,
                },
              },
              ...profile.rules,
            ]
          : profile.rules.map((r) =>
              r.id === capturingRuleId
                ? {
                    ...r,
                    trigger: {
                      ...r.trigger,
                      vk,
                      extended,
                      label,
                      scanCode: null,
                      mode: isWheel ? "press" : (r.trigger.mode ?? "press"),
                      modifiers: modifiers ?? r.trigger.modifiers ?? defaultModifiers(),
                    },
                  }
                : r,
            );
      onChangeDraft({
        ...config,
        profiles: config.profiles.map((p) => (p.id === selectedProfileId ? { ...p, rules: rules(p) } : p)),
      });
    };

    const onKeyDown = (e: KeyboardEvent): void => {
      e.preventDefault();
      e.stopPropagation();
      if (e.repeat) return;
      const mapped = vkFromBrowserCode(e.code);
      if (!mapped) {
        setCapturingRuleId(null);
        notify("info", kt.captureUnsupported);
        return;
      }
      applyCapturedTrigger(mapped.vk, mapped.label, Boolean(mapped.extended));
    };

    const onMouseDown = (e: MouseEvent): void => {
      if ((e.target as HTMLElement | null)?.closest("[data-capture-trigger-btn]")) return;
      e.preventDefault();
      e.stopPropagation();
      const vk = mouseVkFromDomButton(e.button);
      if (!vk) return;
      // Left click always requires a modifier so normal clicks never get swallowed.
      const mods: TriggerModifiers | undefined =
        vk === VK_LBUTTON
          ? {
              ctrl: e.ctrlKey || (!e.altKey && !e.shiftKey && !e.metaKey),
              alt: e.altKey,
              shift: e.shiftKey,
              win: e.metaKey,
            }
          : undefined;
      applyCapturedTrigger(vk, vkLabel(vk), false, mods);
    };

    const onWheel = (e: WheelEvent): void => {
      e.preventDefault();
      e.stopPropagation();
      const vk =
        Math.abs(e.deltaY) >= Math.abs(e.deltaX)
          ? e.deltaY < 0
            ? VK_WHEEL_UP
            : VK_WHEEL_DOWN
          : e.deltaX > 0
            ? VK_WHEEL_RIGHT
            : VK_WHEEL_LEFT;
      applyCapturedTrigger(vk, vkLabel(vk), false);
    };

    window.addEventListener("keydown", onKeyDown, true);
    window.addEventListener("mousedown", onMouseDown, true);
    window.addEventListener("wheel", onWheel, { capture: true, passive: false });
    return () => {
      window.removeEventListener("keydown", onKeyDown, true);
      window.removeEventListener("mousedown", onMouseDown, true);
      window.removeEventListener("wheel", onWheel, true);
    };
  }, [capturingRuleId, config, onChangeDraft, selectedProfileId, notify, kt.captureUnsupported]);

  useEffect(() => setCapturingRuleId(null), [selectedProfileId]);

  const activeProfile: RemapProfile | null =
    config.profiles.find((p) => p.id === selectedProfileId) ?? null;

  const dirty = JSON.stringify(config) !== JSON.stringify(savedConfig);

  const updateProfile = (patch: Partial<RemapProfile>): void => {
    if (!activeProfile) return;
    onChangeDraft({
      ...config,
      profiles: config.profiles.map((p) => (p.id === activeProfile.id ? { ...p, ...patch } : p)),
    });
  };

  const updateRule = (ruleId: string, updater: (rule: RemapRule) => RemapRule): void => {
    if (!activeProfile) return;
    updateProfile({
      rules: activeProfile.rules.map((r) => (r.id === ruleId ? updater(r) : r)),
    });
  };

  const deviceOptions = (() => {
    const map = new Map<string, string>();
    for (const k of rawKeyboards) {
      if (k.vidPid && !map.has(k.vidPid)) map.set(k.vidPid, k.name);
    }
    for (const m of rawMice) {
      if (m.vidPid && !map.has(m.vidPid)) map.set(m.vidPid, m.name);
    }
    return [...map.entries()].map(([vidPid, name]) => ({ vidPid, name }));
  })();

  const addProfile = (): void => {
    const created = createDefaultProfile(selectedVidPid);
    const matchedName = deviceOptions.find((d) => d.vidPid === selectedVidPid)?.name;
    created.name = matchedName ?? kt.anyDevice;
    onChangeDraft({
      ...config,
      profiles: [...config.profiles, created],
    });
    setSelectedProfileId(created.id);
  };

  const addPresetRule = (presetId: MacroRulePresetId): void => {
    const preset = createPresetRule(presetId);
    if (!activeProfile) {
      const created = createDefaultProfile(selectedVidPid);
      created.name = deviceOptions.find((d) => d.vidPid === selectedVidPid)?.name ?? kt.anyDevice;
      created.rules = [preset];
      onChangeDraft({
        ...config,
        profiles: [...config.profiles, created],
      });
      setSelectedProfileId(created.id);
      return;
    }
    updateProfile({ rules: [preset, ...activeProfile.rules] });
  };

  const deleteProfile = (id: string): void => {
    onChangeDraft({
      ...config,
      profiles: config.profiles.filter((p) => p.id !== id),
    });
  };

  const setActionType = (type: RemapAction["type"]): RemapAction => {
    switch (type) {
      case "key":
        return { type: "key", vk: 0x1b, scanCode: null, extended: false, label: "Esc" };
      case "combo":
        return {
          type: "combo",
          modifiers: [VK_LCONTROL],
          vk: 0x56,
          scanCode: null,
          extended: false,
          label: "V",
        };
      case "macro":
        return {
          type: "macro",
          steps: [
            { kind: "keyTap", vk: 0x41, extended: false, label: "A" },
            { kind: "delay", ms: 30 },
          ],
          play: "once",
          repeatCount: 1,
        };
      case "layerHold":
        return {
          type: "layerHold",
          layer: "nav",
          tapVk: 0x1b,
          tapScanCode: null,
          tapExtended: false,
          tapLabel: "Esc",
        };
      case "script":
        return {
          type: "script",
          scriptId: config.scripts[0]?.id ?? "",
        };
    }
  };

  return (
    <div className="kt-stack">
      <section className="hub-card">
        <header className="hub-card-head">
          <div>
            <h2 className="hub-card-title">{kt.remapTitle}</h2>
            <p className="hub-card-meta">{kt.remapSubtitle}</p>
          </div>
          <div className="kt-head-actions">
            <span className="kt-kill-badge">
              <ShieldAlert size={13} aria-hidden="true" />
              {kt.killShortcutBadge}
            </span>
          </div>
        </header>

        <div className="hub-toggle-row">
          <div className="hub-toggle-text">
            <span className="hub-control-title">{kt.remapMasterLabel}</span>
            <span className="hub-control-hint">{kt.remapMasterHint}</span>
          </div>
          <SwitchButton
            value={config.enabled}
            label={kt.remapMasterLabel}
            disabled={busy}
            onChange={(next) => {
              if (dirty) {
                notify("info", kt.saveBeforeEnable);
              }
              onToggleEnabled(next);
            }}
          />
        </div>

        <details className="kt-details">
          <summary>{kt.details}</summary>
          <p>{kt.remapEngine}</p>
          <p>{kt.remapSafetyNote}</p>
        </details>
      </section>

      <div className="kt-stack">
        <section className="hub-card kt-profile-sidebar">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.profilesTitle}</h3>
              <p className="hub-card-meta">{kt.profilesMeta}</p>
            </div>
            <button type="button" className="om-btn is-sm is-primary" onClick={addProfile}>
              <Plus size={13} aria-hidden="true" />
              {kt.addProfile}
            </button>
          </header>

          {config.profiles.length > 0 && (
            <ul className="kt-profile-list">
              {config.profiles.map((profile) => {
                const selected = profile.id === activeProfile?.id;
                return (
                  <li
                    key={profile.id}
                    className={`kt-profile-item${selected ? " is-active" : ""}`}
                  >
                    <button
                      type="button"
                      className="kt-profile-select"
                      onClick={() => setSelectedProfileId(profile.id)}
                    >
                      <strong>{profile.name}</strong>
                      <span className="kt-muted">
                        {profile.deviceVidPid ?? kt.anyDevice}
                        {" · "}
                        {profile.appExe ?? kt.anyApp}
                        {" · "}
                        {kt.rulesCount(profile.rules.length)}
                      </span>
                    </button>
                    <button
                      type="button"
                      className="om-btn is-sm is-ghost"
                      aria-label={kt.deleteProfile}
                      onClick={() => deleteProfile(profile.id)}
                    >
                      <Trash2 size={13} aria-hidden="true" />
                    </button>
                  </li>
                );
              })}
            </ul>
          )}
          {activeProfile && (
            <>
              <div className="kt-scope-grid">
                <label className="kt-field">
                  <span>{kt.profileName}</span>
                  <input
                    type="text"
                    value={activeProfile.name}
                    onChange={(e) => updateProfile({ name: e.currentTarget.value })}
                  />
                </label>

                <label className="kt-field">
                  <span>{kt.deviceFilter}</span>
                  <select
                    value={activeProfile.deviceVidPid ?? ""}
                    onChange={(e) => updateProfile({ deviceVidPid: e.currentTarget.value || null })}
                  >
                    <option value="">{kt.anyDevice}</option>
                    {activeProfile.deviceVidPid &&
                    !deviceOptions.some((d) => d.vidPid === activeProfile.deviceVidPid) ? (
                      <option value={activeProfile.deviceVidPid}>{activeProfile.deviceVidPid}</option>
                    ) : null}
                    {deviceOptions.map((d) => (
                      <option key={d.vidPid} value={d.vidPid}>
                        {d.name} · {d.vidPid}
                      </option>
                    ))}
                  </select>
                </label>

                <label className="kt-field">
                  <span>{kt.appFilter}</span>
                  <input
                    type="text"
                    placeholder={kt.anyApp + " · code.exe"}
                    value={activeProfile.appExe ?? ""}
                    onChange={(e) => {
                      const raw = e.currentTarget.value;
                      updateProfile({ appExe: raw.trim() ? raw : null });
                    }}
                    onBlur={(e) => {
                      updateProfile({ appExe: normalizeAppExe(e.currentTarget.value) });
                    }}
                  />
                </label>
              </div>

              <div className="kt-profile-state">
                <SwitchButton
                  value={activeProfile.enabled}
                  label={kt.profileEnabled}
                  onChange={(enabled) => updateProfile({ enabled })}
                />
                <span>{kt.profileEnabled}</span>
                <span className="kt-muted">{kt.profileScopeHint}</span>
              </div>
            </>
          )}
        </section>

        <section className="hub-card kt-rules-editor">
          <header className="hub-card-head">
            <div>
              <h3 className="hub-card-title">{kt.ruleStep}</h3>
              <p className="hub-card-meta">{kt.ruleHint}</p>
            </div>
            <button
              type="button"
              data-capture-trigger-btn="true"
              className="om-btn is-sm is-primary"
              disabled={!activeProfile || busy}
              onClick={() => setCapturingRuleId(capturingRuleId === "new" ? null : "new")}
            >
              {capturingRuleId === "new" ? (
                t.common.cancel
              ) : (
                <>
                  <Plus size={13} />
                  {kt.addRule}
                </>
              )}
            </button>
          </header>

          <div className="kt-examples-bar">
            <span className="kt-muted">
              <Sparkles size={12} aria-hidden="true" /> {kt.presetsLabel}:
            </span>
            <button
              type="button"
              className="om-btn is-sm is-ghost"
              disabled={busy}
              onClick={() => addPresetRule("doubleClickX2")}
            >
              + {kt.presetDoubleClickX2}
            </button>
            <button
              type="button"
              className="om-btn is-sm is-ghost"
              disabled={busy}
              onClick={() => addPresetRule("spamKeyHeld")}
            >
              + {kt.presetSpamKeyHeld}
            </button>
            <button
              type="button"
              className="om-btn is-sm is-ghost"
              disabled={busy}
              onClick={() => addPresetRule("typeText")}
            >
              + {kt.presetTypeText}
            </button>
          </div>

          {capturingRuleId === "new" && (
            <div role="status" className="kt-warning-strip">
              {kt.pressKeyNow}
            </div>
          )}

          {activeProfile && activeProfile.rules.length > 0 && (
            <ul className="kt-rules-list">
              {activeProfile.rules.map((rule) => {
                const triggerMode: TriggerMode = rule.trigger.mode ?? "press";
                const triggerMods: TriggerModifiers = rule.trigger.modifiers ?? defaultModifiers();
                const wheelTrigger = isWheelTriggerVk(rule.trigger.vk);
                const unsafeLeft = isUnsafeLeftClickTrigger(rule.trigger);
                const timingDefault = triggerMode === "hold" ? DEFAULT_HOLD_MS : DEFAULT_DOUBLE_TAP_MS;

                return (
                  <li key={rule.id} className="kt-rule-card">
                    <div className="kt-rule-top">
                      <div className="kt-rule-trigger">
                        <SwitchButton
                          value={rule.enabled}
                          label={rule.trigger.label}
                          onChange={(enabled) => updateRule(rule.id, (r) => ({ ...r, enabled }))}
                        />
                        <span>{kt.triggerKey}</span>
                        <KeySelect
                          ariaLabel={kt.triggerKey}
                          includeMouse
                          value={rule.trigger.vk}
                          extended={rule.trigger.extended}
                          onChange={(vk, label, extended) =>
                            updateRule(rule.id, (r) => ({
                              ...r,
                              trigger: {
                                ...r.trigger,
                                vk,
                                label,
                                extended,
                                mode: isWheelTriggerVk(vk) ? "press" : (r.trigger.mode ?? "press"),
                              },
                            }))
                          }
                        />
                        <button
                          type="button"
                          data-capture-trigger-btn="true"
                          className={`om-btn is-sm ${capturingRuleId === rule.id ? "is-primary" : "is-ghost"}`}
                          onClick={() =>
                            setCapturingRuleId((cur) => (cur === rule.id ? null : rule.id))
                          }
                        >
                          {capturingRuleId === rule.id ? kt.pressKeyNow : kt.captureKey}
                        </button>

                        <select
                          aria-label={kt.triggerMode}
                          value={wheelTrigger ? "press" : triggerMode}
                          disabled={wheelTrigger}
                          onChange={(e) => {
                            const nextMode = e.currentTarget.value as TriggerMode;
                            updateRule(rule.id, (r) => ({
                              ...r,
                              trigger: { ...r.trigger, mode: nextMode },
                            }));
                          }}
                        >
                          <option value="press">{kt.modePress}</option>
                          <option value="doubleTap">{kt.modeDoubleTap}</option>
                          <option value="hold">{kt.modeHold}</option>
                        </select>

                        {!wheelTrigger && triggerMode !== "press" ? (
                          <label className="kt-inline-field">
                            <input
                              type="number"
                              className="kt-timing-input"
                              min={MIN_TRIGGER_TIMING_MS}
                              max={MAX_TRIGGER_TIMING_MS}
                              step={25}
                              aria-label={kt.timingMsLabel}
                              value={rule.trigger.timingMs ?? timingDefault}
                              onChange={(e) => {
                                const raw = Number(e.currentTarget.value);
                                const clamped = Number.isFinite(raw)
                                  ? Math.max(MIN_TRIGGER_TIMING_MS, Math.min(MAX_TRIGGER_TIMING_MS, Math.round(raw)))
                                  : timingDefault;
                                updateRule(rule.id, (r) => ({
                                  ...r,
                                  trigger: { ...r.trigger, timingMs: clamped },
                                }));
                              }}
                            />
                            <span>{kt.timingMsLabel}</span>
                          </label>
                        ) : null}

                        <details className="kt-layer-details">
                          <summary>{kt.triggerLayer}</summary>
                          <input
                            type="text"
                            className="kt-layer-input"
                            placeholder={kt.layerBase}
                            aria-label={kt.triggerLayer}
                            value={rule.trigger.layer ?? ""}
                            onChange={(e) => {
                              const val = e.currentTarget.value;
                              updateRule(rule.id, (r) => ({
                                ...r,
                                trigger: { ...r.trigger, layer: val.trim() ? val : null },
                              }));
                            }}
                          />
                        </details>
                      </div>

                      <span className="kt-arrow" aria-hidden="true">
                        →
                      </span>

                      <div className="kt-rule-kind">
                        <select
                          aria-label={kt.actionType}
                          value={rule.action.type}
                          onChange={(e) => {
                            const nextType = e.currentTarget.value as RemapAction["type"];
                            updateRule(rule.id, (r) => ({
                              ...r,
                              action: setActionType(nextType),
                            }));
                          }}
                        >
                          <option value="key">{kt.actionKey}</option>
                          <option value="combo">{kt.actionCombo}</option>
                          <option value="macro">{kt.actionMacro}</option>
                          <option value="layerHold">{kt.actionLayerHold}</option>
                          <option value="script" disabled={!config.scripts.length}>
                            {kt.actionScript}
                          </option>
                        </select>

                        <button
                          type="button"
                          className="om-btn is-sm is-ghost"
                          aria-label={kt.deleteRule}
                          onClick={() =>
                            updateProfile({
                              rules: activeProfile.rules.filter((r) => r.id !== rule.id),
                            })
                          }
                        >
                          <Trash2 size={13} aria-hidden="true" />
                        </button>
                      </div>
                    </div>

                    <div className="kt-trigger-mods-row">
                      <span className="kt-muted">{kt.triggerModifiers}:</span>
                      <div className="kt-mod-pills">
                        {TRIGGER_MODIFIER_KEYS.map((mod) => {
                          const active = triggerMods[mod.key];
                          return (
                            <button
                              key={mod.key}
                              type="button"
                              aria-pressed={active}
                              className={`hub-choice${active ? " is-active" : ""}`}
                              onClick={() => {
                                const nextMods: TriggerModifiers = {
                                  ...triggerMods,
                                  [mod.key]: !active,
                                };
                                updateRule(rule.id, (r) => ({
                                  ...r,
                                  trigger: { ...r.trigger, modifiers: nextMods },
                                }));
                              }}
                            >
                              {mod.label}
                            </button>
                          );
                        })}
                      </div>
                    </div>

                    {unsafeLeft ? (
                      <p className="kt-error-inline" role="alert">
                        {kt.leftClickModifierWarning}
                      </p>
                    ) : null}

                    <div className="kt-rule-body">
                      {rule.action.type === "key" ? (
                        <label className="kt-inline-field">
                          <span>{kt.targetKey}</span>
                          <KeySelect
                            ariaLabel={kt.targetKey}
                            includeMouse
                            value={rule.action.vk}
                            extended={rule.action.extended}
                            onChange={(vk, label, extended) =>
                              updateRule(rule.id, (r) => ({
                                ...r,
                                action: { type: "key", vk, label, extended },
                              }))
                            }
                          />
                        </label>
                      ) : rule.action.type === "combo" ? (
                        <div className="kt-combo-editor">
                          <div className="kt-mod-pills">
                            {COMBO_MODIFIERS.map((mod) => {
                              const action = rule.action;
                              if (action.type !== "combo") return null;
                              const active = action.modifiers.includes(mod.vk);
                              return (
                                <button
                                  key={mod.vk}
                                  type="button"
                                  aria-pressed={active}
                                  className={`hub-choice${active ? " is-active" : ""}`}
                                  onClick={() => {
                                    const mods = active
                                      ? action.modifiers.filter((m) => m !== mod.vk)
                                      : [...action.modifiers, mod.vk];
                                    updateRule(rule.id, (r) => ({
                                      ...r,
                                      action: { ...action, modifiers: mods },
                                    }));
                                  }}
                                >
                                  {mod.label}
                                </button>
                              );
                            })}
                          </div>
                          <KeySelect
                            ariaLabel={kt.targetKey}
                            includeMouse
                            value={rule.action.vk}
                            extended={rule.action.extended}
                            onChange={(vk, label, extended) =>
                              updateRule(rule.id, (r) => {
                                if (r.action.type !== "combo") return r;
                                return {
                                  ...r,
                                  action: { ...r.action, vk, label, extended },
                                };
                              })
                            }
                          />
                        </div>
                      ) : rule.action.type === "macro" ? (
                        <MacroEditor
                          steps={rule.action.steps}
                          play={rule.action.play ?? "once"}
                          repeatCount={rule.action.repeatCount ?? 1}
                          onChange={(steps, play, repeatCount) =>
                            updateRule(rule.id, (r) => ({
                              ...r,
                              action: { type: "macro", steps, play, repeatCount },
                            }))
                          }
                        />
                      ) : rule.action.type === "layerHold" ? (
                        <div className="kt-layer-editor">
                          <label className="kt-inline-field">
                            <span>{kt.holdLayerName}</span>
                            <input
                              type="text"
                              value={rule.action.layer}
                              onChange={(e) => {
                                const layer = e.currentTarget.value;
                                updateRule(rule.id, (r) => {
                                  if (r.action.type !== "layerHold") return r;
                                  return { ...r, action: { ...r.action, layer } };
                                });
                              }}
                            />
                          </label>
                          <label className="kt-inline-field">
                            <span>{kt.tapFallback}</span>
                            <KeySelect
                              ariaLabel={kt.tapFallback}
                              optional={kt.noneOption}
                              value={rule.action.tapVk ?? 0}
                              extended={rule.action.tapExtended}
                              onChange={(vk, label, extended) =>
                                updateRule(rule.id, (r) =>
                                  r.action.type !== "layerHold"
                                    ? r
                                    : {
                                        ...r,
                                        action: {
                                          ...r.action,
                                          tapVk: vk || null,
                                          tapExtended: extended,
                                          tapLabel: label || null,
                                        },
                                      },
                                )
                              }
                            />
                          </label>
                        </div>
                      ) : (
                        <label className="kt-inline-field">
                          <span>{kt.selectScript}</span>
                          <select
                            value={rule.action.scriptId}
                            onChange={(e) => {
                              const scriptId = e.currentTarget.value;
                              updateRule(rule.id, (r) => ({
                                ...r,
                                action: { type: "script", scriptId },
                              }));
                            }}
                          >
                            {config.scripts.map((s) => (
                              <option key={s.id} value={s.id}>
                                {s.name}
                              </option>
                            ))}
                          </select>
                        </label>
                      )}
                    </div>
                  </li>
                );
              })}
            </ul>
          )}
        </section>
      </div>

      <div className="kt-save-bar">
        <span className="kt-muted">{dirty ? kt.unsavedChanges : kt.allSaved}</span>
        <div className="kt-head-actions">
          <button
            type="button"
            className="om-btn is-sm is-ghost"
            disabled={!dirty || busy}
            onClick={() => {
              setCapturingRuleId(null);
              onRevert();
            }}
          >
            <RotateCcw size={13} aria-hidden="true" />
            {t.common.revert}
          </button>
          <button
            type="button"
            className="om-btn is-sm is-primary"
            disabled={!dirty || busy}
            onClick={onSave}
          >
            <Save size={13} aria-hidden="true" />
            {busy ? t.common.saving : kt.saveRules}
          </button>
        </div>
      </div>
    </div>
  );
}
