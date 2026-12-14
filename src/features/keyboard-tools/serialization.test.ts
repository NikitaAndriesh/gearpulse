import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_KILL_SHORTCUT,
  MAX_TRIGGER_TIMING_MS,
  MIN_TRIGGER_TIMING_MS,
  VK_LBUTTON,
  VK_LCONTROL,
  VK_LSHIFT,
  VK_WHEEL_UP,
  VK_XBUTTON2,
  createPresetRule,
  defaultRemapConfig,
  deserializeRemapConfig,
  isUnsafeLeftClickTrigger,
  normalizeAppExe,
  normalizeVidPid,
  serializeRemapConfig,
  summarizeAction,
  validateMacroDelays,
} from "./serialization.ts";
import type { InputRemapConfig } from "./types.ts";

test("default remap config starts disabled with Ctrl+Alt+Pause kill shortcut", () => {
  const cfg = defaultRemapConfig();
  assert.equal(cfg.enabled, false);
  assert.deepEqual(cfg.killShortcut, DEFAULT_KILL_SHORTCUT);
  assert.ok(cfg.scripts.length >= 3);
});

test("VID:PID and app exe normalization handle hex prefixes and full paths", () => {
  assert.equal(normalizeVidPid("0x1a2c:0x4fe8"), "1A2C:4FE8");
  assert.equal(normalizeVidPid("46d:b369"), "046D:B369");
  assert.equal(normalizeVidPid("   "), null);
  assert.equal(normalizeVidPid("invalid"), null);
  assert.equal(normalizeAppExe("C:\\Windows\\System32\\Notepad.exe"), "notepad.exe");
  assert.equal(normalizeAppExe(""), null);
});

test("remap config round-trips all rule variants through JSON serialization", () => {
  const input: InputRemapConfig = {
    enabled: false,
    killShortcut: { ctrl: true, alt: true, shift: false, vk: 0x13 },
    scripts: [
      {
        id: "s1",
        name: "Greeting",
        description: "Types text",
        code: 'type_text("hello");',
      },
    ],
    profiles: [
      {
        id: "p1",
        name: "1A2C in VS Code",
        enabled: true,
        deviceVidPid: "0x1a2c:0x4fe8",
        appExe: "C:\\Program Files\\Microsoft VS Code\\Code.exe",
        rules: [
          {
            id: "r-key",
            enabled: true,
            trigger: { vk: 0x14, scanCode: null, extended: null, label: "CapsLock", layer: "base" },
            action: { type: "key", vk: 0x1b, scanCode: null, extended: false, label: "Esc" },
          },
          {
            id: "r-combo",
            enabled: true,
            trigger: { vk: 0x7c, scanCode: null, extended: null, label: "F13", layer: null },
            action: {
              type: "combo",
              modifiers: [VK_LCONTROL, VK_LSHIFT],
              vk: 0x56,
              scanCode: null,
              extended: false,
              label: "V",
            },
          },
          {
            id: "r-macro",
            enabled: true,
            trigger: { vk: 0x7d, scanCode: null, extended: null, label: "F14", layer: null },
            action: {
              type: "macro",
              steps: [
                { kind: "keyTap", vk: 0x41, extended: false, label: "A" },
                { kind: "delay", ms: 40 },
                { kind: "text", text: "ok" },
              ],
            },
          },
          {
            id: "r-layer",
            enabled: true,
            trigger: { vk: 0x20, scanCode: null, extended: null, label: "Space", layer: null },
            action: {
              type: "layerHold",
              layer: "nav",
              tapVk: 0x20,
              tapExtended: false,
              tapLabel: "Space",
            },
          },
          {
            id: "r-script",
            enabled: true,
            trigger: { vk: 0x48, scanCode: null, extended: null, label: "H", layer: "nav" },
            action: { type: "script", scriptId: "s1" },
          },
        ],
      },
    ],
  };

  const json = serializeRemapConfig(input);
  const parsed = deserializeRemapConfig(json);

  assert.equal(parsed.enabled, false);
  assert.equal(parsed.profiles[0]?.deviceVidPid, "1A2C:4FE8");
  assert.equal(parsed.profiles[0]?.appExe, "code.exe");
  assert.equal(parsed.profiles[0]?.rules[0]?.trigger.layer, null);
  assert.equal(parsed.profiles[0]?.rules.length, 5);
  assert.equal(
    summarizeAction(parsed.profiles[0]!.rules[1]!.action, parsed.scripts),
    "LCtrl + LShift + V",
  );
  assert.equal(
    summarizeAction(parsed.profiles[0]!.rules[4]!.action, parsed.scripts),
    "Script: Greeting",
  );
});

test("deserializeRemapConfig rejects non-objects and validates macro delay budgets", () => {
  assert.throws(() => deserializeRemapConfig("[]"));
  assert.throws(() => deserializeRemapConfig("{bad json"));
  assert.ok(
    validateMacroDelays([
      { kind: "delay", ms: 5000 },
      { kind: "delay", ms: 5000 },
      { kind: "delay", ms: 5000 },
      { kind: "delay", ms: 10 },
    ]) !== null,
  );
  assert.equal(
    validateMacroDelays([
      { kind: "delay", ms: 200 },
      { kind: "text", text: "hi" },
    ]),
    null,
  );
});

test("mouse steps, trigger modes, modifiers, and presets round-trip and preserve legacy defaults", () => {
  const legacyJson = JSON.stringify({
    enabled: false,
    profiles: [
      {
        id: "old",
        name: "Old",
        enabled: true,
        rules: [
          {
            id: "r-old",
            enabled: true,
            trigger: { vk: 0x14, label: "CapsLock" },
            action: {
              type: "macro",
              steps: [{ kind: "keyTap", vk: 0x41, extended: false, label: "A" }],
            },
          },
        ],
      },
    ],
  });
  const legacy = deserializeRemapConfig(legacyJson);
  const oldRule = legacy.profiles[0]!.rules[0]!;
  assert.equal(oldRule.trigger.mode, "press");
  assert.deepEqual(oldRule.trigger.modifiers, { ctrl: false, alt: false, shift: false, win: false });
  assert.equal(oldRule.trigger.timingMs, null);
  assert.equal(oldRule.action.type, "macro");
  if (oldRule.action.type === "macro") {
    assert.equal(oldRule.action.play, "once");
    assert.equal(oldRule.action.repeatCount, 1);
  }

  const modern: InputRemapConfig = {
    enabled: false,
    killShortcut: DEFAULT_KILL_SHORTCUT,
    scripts: [],
    profiles: [
      {
        id: "p-mouse",
        name: "Mouse",
        enabled: true,
        rules: [
          {
            id: "r-x2",
            enabled: true,
            trigger: {
              vk: VK_XBUTTON2,
              label: "Mouse X2 (Forward)",
              mode: "doubleTap",
              modifiers: { ctrl: true, alt: false, shift: true, win: false },
              timingMs: 5000,
            },
            action: {
              type: "macro",
              play: "whileHeld",
              repeatCount: 1,
              steps: [
                { kind: "mouseClick", button: "x2" },
                { kind: "mouseDoubleClick", button: "left" },
                { kind: "mouseDown", button: "right" },
                { kind: "mouseUp", button: "right" },
                { kind: "wheel", notches: -3, horizontal: false },
                { kind: "mouseMove", dx: 15, dy: -8 },
              ],
            },
          },
          {
            id: "r-wheel",
            enabled: true,
            trigger: {
              vk: VK_WHEEL_UP,
              label: "Wheel Up",
              mode: "hold",
              timingMs: 10,
            },
            action: { type: "key", vk: 0xaf, extended: true, label: "Vol +" },
          },
        ],
      },
    ],
  };

  const parsed = deserializeRemapConfig(serializeRemapConfig(modern));
  const x2Rule = parsed.profiles[0]!.rules[0]!;
  assert.equal(x2Rule.trigger.mode, "doubleTap");
  assert.equal(x2Rule.trigger.timingMs, MAX_TRIGGER_TIMING_MS);
  assert.equal(x2Rule.trigger.modifiers?.ctrl, true);
  assert.equal(x2Rule.trigger.modifiers?.shift, true);
  assert.equal(summarizeAction(x2Rule.action, []), "Macro (6 steps · while held)");
  if (x2Rule.action.type === "macro") {
    assert.equal(x2Rule.action.steps[4]?.kind, "wheel");
    assert.equal(x2Rule.action.steps[5]?.kind, "mouseMove");
  }

  const wheelRule = parsed.profiles[0]!.rules[1]!;
  assert.equal(wheelRule.trigger.mode, "press");
  assert.equal(wheelRule.trigger.timingMs, MIN_TRIGGER_TIMING_MS);

  assert.equal(isUnsafeLeftClickTrigger({ vk: VK_LBUTTON, label: "Mouse Left" }), true);
  assert.equal(
    isUnsafeLeftClickTrigger({
      vk: VK_LBUTTON,
      label: "Mouse Left",
      modifiers: { ctrl: true, alt: false, shift: false, win: false },
    }),
    false,
  );

  const p1 = createPresetRule("doubleClickX2");
  assert.equal(p1.trigger.vk, VK_XBUTTON2);
  const p2 = createPresetRule("spamKeyHeld");
  assert.equal(p2.action.type === "macro" ? p2.action.play : null, "whileHeld");
  const p3 = createPresetRule("typeText");
  assert.equal(p3.trigger.modifiers?.ctrl, true);
});
