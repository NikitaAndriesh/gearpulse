import type {
  InputRemapConfig,
  KeyPattern,
  KillShortcut,
  MacroPlayMode,
  MacroStep,
  MouseButton,
  RemapAction,
  RemapProfile,
  RemapRule,
  RemapScript,
  TriggerMode,
  TriggerModifiers,
} from "./types.ts";

export interface VkOption {
  vk: number;
  label: string;
  extended?: boolean;
  browserCode?: string;
}

export const VK_PAUSE = 0x13;
export const VK_LCONTROL = 0xa2;
export const VK_LSHIFT = 0xa0;
export const VK_LMENU = 0xa4;
export const VK_LWIN = 0x5b;

export const VK_LBUTTON = 0x01;
export const VK_RBUTTON = 0x02;
export const VK_MBUTTON = 0x04;
export const VK_XBUTTON1 = 0x05;
export const VK_XBUTTON2 = 0x06;
export const VK_WHEEL_UP = 0x0e01;
export const VK_WHEEL_DOWN = 0x0e02;
export const VK_WHEEL_LEFT = 0x0e03;
export const VK_WHEEL_RIGHT = 0x0e04;

export const DEFAULT_DOUBLE_TAP_MS = 300;
export const DEFAULT_HOLD_MS = 400;
export const MIN_TRIGGER_TIMING_MS = 100;
export const MAX_TRIGGER_TIMING_MS = 2000;
export const MAX_MACRO_REPEAT = 100;
export const MAX_WHEEL_NOTCHES = 20;
export const MAX_MOUSE_MOVE = 2000;
export const MAX_MACRO_STEP_DELAY_MS = 5000;
export const MAX_MACRO_TOTAL_DELAY_MS = 15000;

export const MOUSE_TRIGGER_OPTIONS: readonly VkOption[] = [
  { vk: VK_LBUTTON, label: "Mouse Left" },
  { vk: VK_RBUTTON, label: "Mouse Right" },
  { vk: VK_MBUTTON, label: "Mouse Middle" },
  { vk: VK_XBUTTON1, label: "Mouse X1 (Back)" },
  { vk: VK_XBUTTON2, label: "Mouse X2 (Forward)" },
  { vk: VK_WHEEL_UP, label: "Wheel Up" },
  { vk: VK_WHEEL_DOWN, label: "Wheel Down" },
  { vk: VK_WHEEL_LEFT, label: "Wheel Left" },
  { vk: VK_WHEEL_RIGHT, label: "Wheel Right" },
];

export const MOUSE_BUTTON_OPTIONS: ReadonlyArray<{ value: MouseButton; label: string; vk: number }> = [
  { value: "left", label: "Left", vk: VK_LBUTTON },
  { value: "right", label: "Right", vk: VK_RBUTTON },
  { value: "middle", label: "Middle", vk: VK_MBUTTON },
  { value: "x1", label: "X1 (Back)", vk: VK_XBUTTON1 },
  { value: "x2", label: "X2 (Forward)", vk: VK_XBUTTON2 },
];

export const COMMON_VK_OPTIONS: readonly VkOption[] = [
  { vk: 0x14, label: "CapsLock", browserCode: "CapsLock" },
  { vk: 0x1b, label: "Esc", browserCode: "Escape" },
  { vk: 0x09, label: "Tab", browserCode: "Tab" },
  { vk: 0x0d, label: "Enter", browserCode: "Enter" },
  { vk: 0x20, label: "Space", browserCode: "Space" },
  { vk: 0x08, label: "Backspace", browserCode: "Backspace" },
  { vk: 0xa2, label: "LCtrl", browserCode: "ControlLeft" },
  { vk: 0xa3, label: "RCtrl", extended: true, browserCode: "ControlRight" },
  { vk: 0xa0, label: "LShift", browserCode: "ShiftLeft" },
  { vk: 0xa1, label: "RShift", browserCode: "ShiftRight" },
  { vk: 0xa4, label: "LAlt", browserCode: "AltLeft" },
  { vk: 0xa5, label: "RAlt", extended: true, browserCode: "AltRight" },
  { vk: 0x5b, label: "LWin", extended: true, browserCode: "MetaLeft" },
  { vk: 0x5c, label: "RWin", extended: true, browserCode: "MetaRight" },
  { vk: 0x5d, label: "Menu", extended: true, browserCode: "ContextMenu" },
  { vk: 0x25, label: "Left", extended: true, browserCode: "ArrowLeft" },
  { vk: 0x26, label: "Up", extended: true, browserCode: "ArrowUp" },
  { vk: 0x27, label: "Right", extended: true, browserCode: "ArrowRight" },
  { vk: 0x28, label: "Down", extended: true, browserCode: "ArrowDown" },
  { vk: 0x2d, label: "Insert", extended: true, browserCode: "Insert" },
  { vk: 0x2e, label: "Delete", extended: true, browserCode: "Delete" },
  { vk: 0x24, label: "Home", extended: true, browserCode: "Home" },
  { vk: 0x23, label: "End", extended: true, browserCode: "End" },
  { vk: 0x21, label: "PageUp", extended: true, browserCode: "PageUp" },
  { vk: 0x22, label: "PageDown", extended: true, browserCode: "PageDown" },
  { vk: 0x2c, label: "PrintScreen", extended: true, browserCode: "PrintScreen" },
  { vk: 0x91, label: "ScrollLock", browserCode: "ScrollLock" },
  { vk: 0x13, label: "Pause", browserCode: "Pause" },
  { vk: 0xad, label: "Mute", extended: true, browserCode: "AudioVolumeMute" },
  { vk: 0xae, label: "Vol −", extended: true, browserCode: "AudioVolumeDown" },
  { vk: 0xaf, label: "Vol +", extended: true, browserCode: "AudioVolumeUp" },
  { vk: 0xb0, label: "⏭", extended: true, browserCode: "MediaTrackNext" },
  { vk: 0xb1, label: "⏮", extended: true, browserCode: "MediaTrackPrevious" },
  { vk: 0xb2, label: "Stop", extended: true, browserCode: "MediaStop" },
  { vk: 0xb3, label: "⏯", extended: true, browserCode: "MediaPlayPause" },
  { vk: 0xc0, label: "`", browserCode: "Backquote" },
  { vk: 0xbd, label: "-", browserCode: "Minus" },
  { vk: 0xbb, label: "=", browserCode: "Equal" },
  { vk: 0xdb, label: "[", browserCode: "BracketLeft" },
  { vk: 0xdd, label: "]", browserCode: "BracketRight" },
  { vk: 0xdc, label: "\\", browserCode: "Backslash" },
  { vk: 0xe2, label: "< >", browserCode: "IntlBackslash" },
  { vk: 0xba, label: ";", browserCode: "Semicolon" },
  { vk: 0xde, label: "'", browserCode: "Quote" },
  { vk: 0xbc, label: ",", browserCode: "Comma" },
  { vk: 0xbe, label: ".", browserCode: "Period" },
  { vk: 0xbf, label: "/", browserCode: "Slash" },
  { vk: 0x90, label: "NumLock", extended: true, browserCode: "NumLock" },
  { vk: 0x6f, label: "Num /", extended: true, browserCode: "NumpadDivide" },
  { vk: 0x6a, label: "Num *", browserCode: "NumpadMultiply" },
  { vk: 0x6d, label: "Num -", browserCode: "NumpadSubtract" },
  { vk: 0x6b, label: "Num +", browserCode: "NumpadAdd" },
  { vk: 0x6e, label: "Num .", browserCode: "NumpadDecimal" },
  { vk: 0x0d, label: "Num Enter", extended: true, browserCode: "NumpadEnter" },
  ...Array.from({ length: 10 }, (_, i) => ({
    vk: 0x60 + i, label: "Num " + i, browserCode: "Numpad" + i,
  })),
  ...Array.from({ length: 24 }, (_, idx): VkOption => ({
    vk: 0x70 + idx,
    label: `F${idx + 1}`,
    browserCode: `F${idx + 1}`,
  })),
  ...Array.from({ length: 26 }, (_, idx): VkOption => {
    const ch = String.fromCharCode(65 + idx);
    return { vk: 0x41 + idx, label: ch, browserCode: `Key${ch}` };
  }),
  ...Array.from({ length: 10 }, (_, idx): VkOption => ({
    vk: 0x30 + idx,
    label: String(idx),
    browserCode: `Digit${idx}`,
  })),
];

export const DEFAULT_KILL_SHORTCUT: KillShortcut = {
  ctrl: true,
  alt: true,
  shift: false,
  vk: VK_PAUSE,
};

export const EXAMPLE_SCRIPTS: readonly RemapScript[] = [
  {
    id: "example-iso-stamp",
    name: "Type Signature / Snippet",
    description: "Logs active app/device and types a quick snippet.",
    code: [
      "// Runs in a sandboxed Rhai worker (off the hook thread).",
      "let app = active_app();",
      'log("Triggered in app: " + app);',
      'type_text("[GearPulse] ");',
      'tap("Tab");',
    ].join("\n"),
  },
  {
    id: "example-app-aware",
    name: "App-Aware Shortcut",
    description: "Sends Ctrl+Shift+P in VS Code, or F13 elsewhere.",
    code: [
      'if active_app() == "code.exe" {',
      '    combo("Ctrl+Shift+P");',
      "} else {",
      '    tap("F13");',
      "}",
    ].join("\n"),
  },
  {
    id: "example-media-burst",
    name: "Delayed Macro Sequence",
    description: "Demonstrates combo + bounded sleep_ms + tap.",
    code: [
      'combo("Ctrl+C");',
      "sleep_ms(40);",
      'combo("Ctrl+V");',
    ].join("\n"),
  },
  {
    id: "example-mouse-burst",
    name: "Mouse Click Burst",
    description: "Clicks three times, then scrolls down two notches.",
    code: [
      "for i in 0..3 {",
      '    click("left");',
      "    sleep(30);",
      "}",
      "scroll(-2);",
    ].join("\n"),
  },
];

export function defaultRemapConfig(): InputRemapConfig {
  return {
    enabled: false,
    killShortcut: { ...DEFAULT_KILL_SHORTCUT },
    profiles: [],
    scripts: EXAMPLE_SCRIPTS.map((script) => ({ ...script })),
  };
}

export function vkLabel(vk: number): string {
  const known =
    COMMON_VK_OPTIONS.find((item) => item.vk === vk) ??
    MOUSE_TRIGGER_OPTIONS.find((item) => item.vk === vk);
  if (known) return known.label;
  return `VK_${vk.toString(16).toUpperCase().padStart(2, "0")}`;
}

export function defaultModifiers(): TriggerModifiers {
  return { ctrl: false, alt: false, shift: false, win: false };
}

export function hasAnyModifier(mods?: TriggerModifiers | null): boolean {
  return Boolean(mods && (mods.ctrl || mods.alt || mods.shift || mods.win));
}

export function isMouseTriggerVk(vk: number): boolean {
  return MOUSE_TRIGGER_OPTIONS.some((opt) => opt.vk === vk);
}

export function isWheelTriggerVk(vk: number): boolean {
  return vk === VK_WHEEL_UP || vk === VK_WHEEL_DOWN || vk === VK_WHEEL_LEFT || vk === VK_WHEEL_RIGHT;
}

export function mouseButtonFromVk(vk: number): MouseButton | null {
  return MOUSE_BUTTON_OPTIONS.find((opt) => opt.vk === vk)?.value ?? null;
}

export function isUnsafeLeftClickTrigger(trigger: KeyPattern): boolean {
  return trigger.vk === VK_LBUTTON && !hasAnyModifier(trigger.modifiers);
}

export function vkFromBrowserCode(code: string): VkOption | null {
  return COMMON_VK_OPTIONS.find((item) => item.browserCode === code) ?? null;
}

export function normalizeVidPid(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const parts = trimmed.split(":");
  if (parts.length !== 2) return null;
  const clean = (part: string): string | null => {
    const hex = part.trim().replace(/^0x/i, "");
    if (!/^[0-9a-f]{1,4}$/i.test(hex)) return null;
    return hex.toUpperCase().padStart(4, "0");
  };
  const vid = clean(parts[0] ?? "");
  const pid = clean(parts[1] ?? "");
  return vid && pid ? `${vid}:${pid}` : null;
}

export function normalizeAppExe(raw: string | null | undefined): string | null {
  if (!raw) return null;
  const trimmed = raw.trim();
  if (!trimmed) return null;
  const file = trimmed.split(/[\\/]/).pop()?.trim() ?? "";
  return file ? file.toLowerCase() : null;
}

export function createDefaultProfile(vidPid?: string | null): RemapProfile {
  const normalized = normalizeVidPid(vidPid);
  return {
    id: `profile-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    name: normalized ? `Keyboard ${normalized}` : "All Keyboards",
    enabled: true,
    deviceVidPid: normalized,
    appExe: null,
    rules: [],
  };
}

export function createDefaultRule(): RemapRule {
  return {
    id: `rule-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`,
    enabled: true,
    trigger: {
      vk: 0x14, // CapsLock
      scanCode: null,
      extended: null,
      label: "CapsLock",
      layer: null,
      mode: "press",
      modifiers: defaultModifiers(),
      timingMs: null,
    },
    action: {
      type: "key",
      vk: 0x1b, // Esc
      scanCode: null,
      extended: false,
      label: "Esc",
    },
  };
}

export type MacroRulePresetId = "doubleClickX2" | "spamKeyHeld" | "typeText";

export function createPresetRule(presetId: MacroRulePresetId): RemapRule {
  const id = `rule-${Date.now().toString(36)}-${Math.random().toString(36).slice(2, 6)}`;
  switch (presetId) {
    case "doubleClickX2":
      return {
        id,
        enabled: true,
        trigger: {
          vk: VK_XBUTTON2,
          scanCode: null,
          extended: null,
          label: "Mouse X2 (Forward)",
          layer: null,
          mode: "press",
          modifiers: defaultModifiers(),
          timingMs: null,
        },
        action: {
          type: "macro",
          steps: [{ kind: "mouseDoubleClick", button: "left" }],
          play: "once",
          repeatCount: 1,
        },
      };
    case "spamKeyHeld":
      return {
        id,
        enabled: true,
        trigger: {
          vk: 0x7c, // F13
          scanCode: null,
          extended: null,
          label: "F13",
          layer: null,
          mode: "press",
          modifiers: defaultModifiers(),
          timingMs: null,
        },
        action: {
          type: "macro",
          steps: [
            { kind: "keyTap", vk: 0x20, extended: false, label: "Space" },
            { kind: "delay", ms: 40 },
          ],
          play: "whileHeld",
          repeatCount: 1,
        },
      };
    case "typeText":
      return {
        id,
        enabled: true,
        trigger: {
          vk: 0x74, // F5
          scanCode: null,
          extended: null,
          label: "F5",
          layer: null,
          mode: "press",
          modifiers: { ctrl: true, alt: false, shift: true, win: false },
          timingMs: null,
        },
        action: {
          type: "macro",
          steps: [
            { kind: "text", text: "Hello from GearPulse" },
            { kind: "keyTap", vk: 0x0d, extended: false, label: "Enter" },
          ],
          play: "once",
          repeatCount: 1,
        },
      };
  }
}

function sanitizeTriggerMode(raw: unknown, vk: number): TriggerMode {
  if (isWheelTriggerVk(vk)) return "press";
  if (raw === "doubleTap" || raw === "hold" || raw === "press") return raw;
  return "press";
}

function sanitizeModifiers(raw: unknown): TriggerModifiers {
  const obj = (raw && typeof raw === "object" ? raw : {}) as Partial<TriggerModifiers>;
  return {
    ctrl: Boolean(obj.ctrl),
    alt: Boolean(obj.alt),
    shift: Boolean(obj.shift),
    win: Boolean(obj.win),
  };
}

function sanitizeKeyPattern(raw: unknown): KeyPattern {
  const obj = (raw && typeof raw === "object" ? raw : {}) as Partial<KeyPattern>;
  const vk = typeof obj.vk === "number" && Number.isInteger(obj.vk) && obj.vk > 0 && obj.vk <= 0xffff
    ? obj.vk
    : 0x14;
  const layer = typeof obj.layer === "string" && obj.layer.trim() && obj.layer.trim().toLowerCase() !== "base"
    ? obj.layer.trim()
    : null;
  const mode = sanitizeTriggerMode(obj.mode, vk);
  const timingMs = typeof obj.timingMs === "number" && Number.isFinite(obj.timingMs)
    ? Math.max(MIN_TRIGGER_TIMING_MS, Math.min(MAX_TRIGGER_TIMING_MS, Math.round(obj.timingMs)))
    : null;
  return {
    vk,
    scanCode: typeof obj.scanCode === "number" && obj.scanCode > 0 ? obj.scanCode : null,
    extended: typeof obj.extended === "boolean" ? obj.extended : null,
    label: typeof obj.label === "string" && obj.label.trim() ? obj.label.trim() : vkLabel(vk),
    layer,
    mode,
    modifiers: sanitizeModifiers(obj.modifiers),
    timingMs,
  };
}

function sanitizeMouseButton(raw: unknown): MouseButton {
  if (raw === "left" || raw === "right" || raw === "middle" || raw === "x1" || raw === "x2") {
    return raw;
  }
  return "left";
}

function sanitizeMacroStep(raw: unknown): MacroStep | null {
  if (!raw || typeof raw !== "object") return null;
  const step = raw as Record<string, unknown>;
  switch (step.kind) {
    case "keyDown":
    case "keyUp":
    case "keyTap": {
      const vk = typeof step.vk === "number" && Number.isInteger(step.vk) && step.vk > 0 ? step.vk : 0;
      if (vk === 0) return null;
      return {
        kind: step.kind,
        vk,
        scanCode: typeof step.scanCode === "number" && step.scanCode > 0 ? step.scanCode : null,
        extended: Boolean(step.extended),
        label: typeof step.label === "string" && step.label.trim() ? step.label.trim() : vkLabel(vk),
      };
    }
    case "delay": {
      const ms = typeof step.ms === "number" && Number.isFinite(step.ms)
        ? Math.max(0, Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(step.ms)))
        : 20;
      return { kind: "delay", ms };
    }
    case "text": {
      const text = typeof step.text === "string" ? step.text.slice(0, 1024) : "";
      return { kind: "text", text };
    }
    case "mouseDown":
    case "mouseUp":
    case "mouseClick":
    case "mouseDoubleClick":
      return { kind: step.kind, button: sanitizeMouseButton(step.button) };
    case "wheel": {
      const rawNotches = typeof step.notches === "number" && Number.isFinite(step.notches)
        ? Math.round(step.notches)
        : 1;
      return {
        kind: "wheel",
        notches: Math.max(-MAX_WHEEL_NOTCHES, Math.min(MAX_WHEEL_NOTCHES, rawNotches)),
        horizontal: Boolean(step.horizontal),
      };
    }
    case "mouseMove": {
      const dx = typeof step.dx === "number" && Number.isFinite(step.dx)
        ? Math.max(-MAX_MOUSE_MOVE, Math.min(MAX_MOUSE_MOVE, Math.round(step.dx)))
        : 0;
      const dy = typeof step.dy === "number" && Number.isFinite(step.dy)
        ? Math.max(-MAX_MOUSE_MOVE, Math.min(MAX_MOUSE_MOVE, Math.round(step.dy)))
        : 0;
      return { kind: "mouseMove", dx, dy };
    }
    default:
      return null;
  }
}

function sanitizePlayMode(raw: unknown): MacroPlayMode {
  if (raw === "once" || raw === "repeat" || raw === "whileHeld" || raw === "toggle") {
    return raw;
  }
  return "once";
}

function sanitizeAction(raw: unknown): RemapAction {
  const obj = (raw && typeof raw === "object" ? raw : {}) as Record<string, unknown>;
  switch (obj.type) {
    case "combo": {
      const vk = typeof obj.vk === "number" && obj.vk > 0 ? obj.vk : 0x56;
      const modifiers = Array.isArray(obj.modifiers)
        ? obj.modifiers.filter((m): m is number => typeof m === "number" && m > 0).slice(0, 6)
        : [VK_LCONTROL];
      return {
        type: "combo",
        modifiers,
        vk,
        scanCode: typeof obj.scanCode === "number" && obj.scanCode > 0 ? obj.scanCode : null,
        extended: Boolean(obj.extended),
        label: typeof obj.label === "string" && obj.label.trim() ? obj.label.trim() : vkLabel(vk),
      };
    }
    case "macro": {
      const steps = Array.isArray(obj.steps)
        ? obj.steps.map(sanitizeMacroStep).filter((s): s is MacroStep => s !== null).slice(0, 128)
        : [];
      const play = sanitizePlayMode(obj.play);
      const repeatCount = typeof obj.repeatCount === "number" && Number.isFinite(obj.repeatCount)
        ? Math.max(1, Math.min(MAX_MACRO_REPEAT, Math.round(obj.repeatCount)))
        : 1;
      return { type: "macro", steps, play, repeatCount };
    }
    case "layerHold": {
      const layer = typeof obj.layer === "string" && obj.layer.trim() ? obj.layer.trim() : "nav";
      const tapVk = typeof obj.tapVk === "number" && obj.tapVk > 0 ? obj.tapVk : null;
      return {
        type: "layerHold",
        layer,
        tapVk,
        tapScanCode: typeof obj.tapScanCode === "number" && obj.tapScanCode > 0 ? obj.tapScanCode : null,
        tapExtended: Boolean(obj.tapExtended),
        tapLabel: tapVk ? (typeof obj.tapLabel === "string" && obj.tapLabel.trim() ? obj.tapLabel.trim() : vkLabel(tapVk)) : null,
      };
    }
    case "script": {
      const scriptId = typeof obj.scriptId === "string" ? obj.scriptId.trim() : "";
      return { type: "script", scriptId: scriptId || (EXAMPLE_SCRIPTS[0]?.id ?? "") };
    }
    case "key":
    default: {
      const vk = typeof obj.vk === "number" && obj.vk > 0 ? obj.vk : 0x1b;
      return {
        type: "key",
        vk,
        scanCode: typeof obj.scanCode === "number" && obj.scanCode > 0 ? obj.scanCode : null,
        extended: Boolean(obj.extended),
        label: typeof obj.label === "string" && obj.label.trim() ? obj.label.trim() : vkLabel(vk),
      };
    }
  }
}

export function normalizeRemapConfig(raw: unknown): InputRemapConfig {
  const defaults = defaultRemapConfig();
  if (!raw || typeof raw !== "object") return defaults;
  const obj = raw as Record<string, unknown>;

  const killRaw = (obj.killShortcut && typeof obj.killShortcut === "object"
    ? obj.killShortcut
    : {}) as Partial<KillShortcut>;

  const profiles: RemapProfile[] = Array.isArray(obj.profiles)
    ? obj.profiles
        .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === "object"))
        .map((profile, idx) => ({
          id: typeof profile.id === "string" && profile.id.trim() ? profile.id.trim() : `profile-${idx + 1}`,
          name: typeof profile.name === "string" && profile.name.trim() ? profile.name.trim() : `Profile ${idx + 1}`,
          enabled: typeof profile.enabled === "boolean" ? profile.enabled : true,
          deviceVidPid: normalizeVidPid(typeof profile.deviceVidPid === "string" ? profile.deviceVidPid : null),
          appExe: normalizeAppExe(typeof profile.appExe === "string" ? profile.appExe : null),
          rules: Array.isArray(profile.rules)
            ? profile.rules
                .filter((rule): rule is Record<string, unknown> => Boolean(rule && typeof rule === "object"))
                .map((rule, rIdx) => ({
                  id: typeof rule.id === "string" && rule.id.trim() ? rule.id.trim() : `rule-${rIdx + 1}`,
                  enabled: typeof rule.enabled === "boolean" ? rule.enabled : true,
                  trigger: sanitizeKeyPattern(rule.trigger),
                  action: sanitizeAction(rule.action),
                }))
            : [],
        }))
    : [];

  const scripts: RemapScript[] = Array.isArray(obj.scripts)
    ? obj.scripts
        .filter((item): item is Record<string, unknown> => Boolean(item && typeof item === "object"))
        .map((script, idx) => ({
          id: typeof script.id === "string" && script.id.trim() ? script.id.trim() : `script-${idx + 1}`,
          name: typeof script.name === "string" && script.name.trim() ? script.name.trim() : `Script ${idx + 1}`,
          description: typeof script.description === "string" ? script.description : "",
          code: typeof script.code === "string" ? script.code : "",
        }))
    : defaults.scripts;

  return {
    enabled: typeof obj.enabled === "boolean" ? obj.enabled : false,
    killShortcut: {
      ctrl: typeof killRaw.ctrl === "boolean" ? killRaw.ctrl : true,
      alt: typeof killRaw.alt === "boolean" ? killRaw.alt : true,
      shift: typeof killRaw.shift === "boolean" ? killRaw.shift : false,
      vk: typeof killRaw.vk === "number" && killRaw.vk > 0 ? killRaw.vk : VK_PAUSE,
    },
    profiles,
    scripts,
  };
}

export function serializeRemapConfig(config: InputRemapConfig): string {
  return JSON.stringify(normalizeRemapConfig(config), null, 2);
}

export function deserializeRemapConfig(json: string): InputRemapConfig {
  const parsed: unknown = JSON.parse(json);
  if (!parsed || typeof parsed !== "object" || Array.isArray(parsed)) {
    throw new Error("Expected a JSON object for remap configuration.");
  }
  return normalizeRemapConfig(parsed);
}

export function validateMacroDelays(steps: readonly MacroStep[]): string | null {
  let total = 0;
  for (const step of steps) {
    if (step.kind === "delay") {
      if (step.ms < 0 || step.ms > MAX_MACRO_STEP_DELAY_MS) {
        return `Delay step (${step.ms} ms) must be 0..=${MAX_MACRO_STEP_DELAY_MS} ms.`;
      }
      total += step.ms;
    }
  }
  if (total > MAX_MACRO_TOTAL_DELAY_MS) {
    return `Macro total delay (${total} ms) exceeds ${MAX_MACRO_TOTAL_DELAY_MS} ms.`;
  }
  return null;
}

export function summarizeAction(action: RemapAction, scripts: readonly RemapScript[]): string {
  switch (action.type) {
    case "key":
      return action.label || vkLabel(action.vk);
    case "combo": {
      const mods = action.modifiers.map(vkLabel);
      return [...mods, action.label || vkLabel(action.vk)].join(" + ");
    }
    case "macro": {
      const modeSuffix = action.play === "whileHeld"
        ? " · while held"
        : action.play === "toggle"
          ? " · toggle"
          : action.play === "repeat" && (action.repeatCount ?? 1) > 1
            ? ` · ×${action.repeatCount}`
            : "";
      return `Macro (${action.steps.length} steps${modeSuffix})`;
    }
    case "layerHold":
      return action.tapVk
        ? `Hold: ${action.layer} / Tap: ${action.tapLabel || vkLabel(action.tapVk)}`
        : `Hold layer: ${action.layer}`;
    case "script": {
      const found = scripts.find((s) => s.id === action.scriptId);
      return found ? `Script: ${found.name}` : `Script: ${action.scriptId}`;
    }
  }
}
