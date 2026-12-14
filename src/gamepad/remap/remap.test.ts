import assert from "node:assert/strict";
import test from "node:test";

import { REMAP_MESSAGES, getRemapMessages } from "./i18n.ts";
import {
  canEnableRemap,
  createDefaultConfig,
  createDefaultStickSettings,
  evalStickCurve,
  sampleStickResponseCurve,
  toggleCloakInstance,
} from "./model.ts";
import type { RemapDriversStatus } from "./types.ts";

function flattenStrings(obj: unknown, prefix: string = ""): Array<[string, string]> {
  if (typeof obj === "string") return [[prefix, obj]];
  if (typeof obj === "function") return [[prefix, "<fn>"]];
  if (obj && typeof obj === "object") {
    return Object.entries(obj).flatMap(([k, v]) =>
      flattenStrings(v, prefix ? `${prefix}.${k}` : k),
    );
  }
  return [];
}

test("EN and RU remap dictionaries define the same non-empty keys", () => {
  const enFlat = flattenStrings(REMAP_MESSAGES.en);
  const ruFlat = flattenStrings(REMAP_MESSAGES.ru);
  assert.deepEqual(
    enFlat.map(([k]) => k),
    ruFlat.map(([k]) => k),
  );
  for (const [k, v] of [...enFlat, ...ruFlat]) {
    assert.ok(v.trim().length > 0, `Empty translation for ${k}`);
  }
  assert.equal(getRemapMessages("ru"), REMAP_MESSAGES.ru);
  assert.equal(getRemapMessages("en"), REMAP_MESSAGES.en);
  assert.equal(getRemapMessages("de"), REMAP_MESSAGES.en);
});

test("default config starts OFF with zero cloaked devices", () => {
  const cfg = createDefaultConfig();
  assert.equal(cfg.enabled, false);
  assert.equal(cfg.startOnLaunch, false);
  assert.deepEqual(cfg.cloakInstanceIds, []);
  assert.ok(cfg.profiles.length >= 1);
});

test("toggleCloakInstance normalizes and toggles only the chosen device", () => {
  let cfg = createDefaultConfig();
  cfg = toggleCloakInstance(cfg, "hid\\vid_054c&pid_0ce6\\1");
  assert.deepEqual(cfg.cloakInstanceIds, ["HID\\VID_054C&PID_0CE6\\1"]);
  cfg = toggleCloakInstance(cfg, "HID\\VID_054C&PID_0CE6\\1");
  assert.deepEqual(cfg.cloakInstanceIds, []);
});

test("stick curve sampling respects deadzone and monotonic endpoints", () => {
  const stick = { ...createDefaultStickSettings(), innerDeadzone: 0.1, outerDeadzone: 1.0 };
  const pts = sampleStickResponseCurve(stick, 10);
  assert.equal(pts[0].y, 0);
  assert.equal(pts[1].y, 0);
  assert.ok(pts[pts.length - 1].y > 0.99);
  assert.ok(evalStickCurve(0.5, "instant", 1) > evalStickCurve(0.5, "delayed", 1));
});

test("canEnableRemap requires virtualBusReady", () => {
  const base: RemapDriversStatus = {
    virtualBusReady: false,
    activeBusName: null,
    hidhideReady: false,
    vigembus: {
      id: "vigembus",
      name: "ViGEmBus",
      installed: false,
      running: false,
      deviceAccessible: false,
      version: null,
      serviceState: "missing",
      imagePath: null,
      releasesUrl: "https://github.com/nefarius/ViGEmBus/releases",
      uninstallHint: "",
    },
    luminalVgbus: {
      id: "luminalvgbus",
      name: "LuminalVGBus",
      installed: false,
      running: false,
      deviceAccessible: false,
      version: null,
      serviceState: "missing",
      imagePath: null,
      releasesUrl: "https://github.com/NortheBridge/LuminalVGBus/releases",
      uninstallHint: "",
    },
    hidhide: {
      id: "hidhide",
      name: "HidHide",
      installed: false,
      running: false,
      deviceAccessible: false,
      version: null,
      serviceState: "missing",
      imagePath: null,
      releasesUrl: "https://github.com/nefarius/HidHide/releases",
      uninstallHint: "",
    },
    antiCheatWarning: "",
  };
  assert.equal(canEnableRemap(null), false);
  assert.equal(canEnableRemap(base), false);
  assert.equal(canEnableRemap({ ...base, virtualBusReady: true }), true);
});
