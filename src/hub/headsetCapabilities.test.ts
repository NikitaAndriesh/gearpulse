import { strict as assert } from "node:assert";
import test from "node:test";
import {
  HEADSET_CAPABILITY_INVENTORY,
  headsetCapabilities,
  resolveHeadsetUiControls,
} from "./headsetCapabilities.ts";

const EXPECTED_SETTING_CAPS = [
  "CAP_SIDETONE",
  "CAP_INACTIVE_TIME",
  "CAP_LIGHTS",
  "CAP_VOICE_PROMPTS",
  "CAP_EQUALIZER_PRESET",
  "CAP_EQUALIZER",
  "CAP_ROTATE_TO_MUTE",
  "CAP_PARAMETRIC_EQUALIZER",
  "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
  "CAP_MICROPHONE_VOLUME",
  "CAP_VOLUME_LIMITER",
  "CAP_BT_WHEN_POWERED_ON",
  "CAP_BT_CALL_VOLUME",
  "CAP_NOISE_FILTER",
  "CAP_HEADSET_VOLUME",
  "CAP_NOTIFICATION_SOUND",
  "CAP_LIGHT_COLOR",
  "CAP_ANC",
  "CAP_ANC_STARTUP_MODE",
  "CAP_ANC_BUTTON_MODES",
];

const EXPECTED_STATUS_CAPS = [
  "CAP_BATTERY_STATUS",
  "CAP_CHATMIX_STATUS",
  "CAP_SIDETONE_STATUS",
  "CAP_MICROPHONE_MUTE_STATUS",
  "CAP_MICROPHONE_ATTACHMENT_STATUS",
];

test("every known Rust headset CAP_ is classified as setting or status end-to-end", () => {
  const allKnown = [
    ...EXPECTED_SETTING_CAPS,
    ...EXPECTED_STATUS_CAPS,
  ];
  assert.deepEqual(
    Object.keys(HEADSET_CAPABILITY_INVENTORY).sort(),
    [...allKnown].sort(),
  );

  const entries = headsetCapabilities(allKnown);
  assert.equal(entries.length, allKnown.length);

  for (const entry of entries) {
    assert.equal(entry.label.length, 2);
    assert.ok(entry.label[0].trim().length > 0, `Missing EN label for ${entry.id}`);
    assert.ok(entry.label[1].trim().length > 0, `Missing RU label for ${entry.id}`);

    if (EXPECTED_SETTING_CAPS.includes(entry.id)) {
      assert.equal(entry.mode, "setting", `${entry.id} should be writable`);
    } else {
      assert.equal(entry.mode, "status", `${entry.id} should be read-only status`);
    }
  }
});

test("resolveHeadsetUiControls maps device caps and readableCaps to UI controls accurately", () => {
  // Logitech G PRO X 2: sidetone, inactiveTime, equalizer are readable; preset is not in readableCaps.
  const gprox2 = resolveHeadsetUiControls(
    [
      "CAP_SIDETONE",
      "CAP_BATTERY_STATUS",
      "CAP_INACTIVE_TIME",
      "CAP_EQUALIZER_PRESET",
      "CAP_EQUALIZER",
    ],
    ["CAP_SIDETONE", "CAP_INACTIVE_TIME", "CAP_EQUALIZER"],
    { bandCount: 5, presetCount: 5 },
  );
  assert.deepEqual(gprox2, [
    { id: "CAP_SIDETONE", kind: "setting", readable: true },
    { id: "CAP_BATTERY_STATUS", kind: "status", readable: true },
    { id: "CAP_INACTIVE_TIME", kind: "setting", readable: true },
    { id: "CAP_EQUALIZER_PRESET", kind: "setting", readable: false },
    { id: "CAP_EQUALIZER", kind: "setting", readable: true },
  ]);

  // SteelSeries Nova Pro Omni: sidetone is not readable, battery is status.
  const omni = resolveHeadsetUiControls(["CAP_SIDETONE", "CAP_BATTERY_STATUS"], []);
  assert.deepEqual(omni, [
    { id: "CAP_SIDETONE", kind: "setting", readable: false },
    { id: "CAP_BATTERY_STATUS", kind: "status", readable: true },
  ]);

  // Empty presetCount / bandCount hides empty EQ controls.
  const emptyEq = resolveHeadsetUiControls(
    ["CAP_EQUALIZER_PRESET", "CAP_EQUALIZER"],
    [],
    { bandCount: 0, presetCount: 0 },
  );
  assert.deepEqual(emptyEq, []);

  // Sony INZONE H9 II statuses + ANC readability.
  const h9ii = resolveHeadsetUiControls(
    ["CAP_ANC", "CAP_MICROPHONE_MUTE_STATUS", "CAP_MICROPHONE_ATTACHMENT_STATUS"],
    ["CAP_ANC"],
  );
  assert.deepEqual(h9ii, [
    { id: "CAP_ANC", kind: "setting", readable: true },
    { id: "CAP_MICROPHONE_MUTE_STATUS", kind: "status", readable: true },
    { id: "CAP_MICROPHONE_ATTACHMENT_STATUS", kind: "status", readable: true },
  ]);
});

test("deduplicates capability identifiers and ignores blank entries", () => {
  const input = [
    "CAP_SIDETONE",
    " CAP_SIDETONE ",
    "",
    "   ",
    "CAP_BATTERY_STATUS",
    "CAP_EQUALIZER",
    "CAP_BATTERY_STATUS",
    "CAP_UNKNOWN_FEATURE",
    "CAP_UNKNOWN_FEATURE",
  ];
  const entries = headsetCapabilities(input);
  assert.deepEqual(
    entries.map((entry) => entry.id),
    ["CAP_SIDETONE", "CAP_BATTERY_STATUS", "CAP_EQUALIZER", "CAP_UNKNOWN_FEATURE"],
  );
  assert.deepEqual(headsetCapabilities([]), []);
});

test("unknown capabilities receive readable EN/RU fallback labels and unavailable mode", () => {
  const entries = headsetCapabilities(["CAP_SPATIAL_AUDIO", "custom_led_mode"]);
  assert.deepEqual(entries, [
    {
      id: "CAP_SPATIAL_AUDIO",
      label: ["Spatial audio", "Функция: Spatial audio"],
      mode: "unavailable",
    },
    {
      id: "custom_led_mode",
      label: ["Custom led mode", "Функция: Custom led mode"],
      mode: "unavailable",
    },
  ]);
});
