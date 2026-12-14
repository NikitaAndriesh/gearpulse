import assert from "node:assert/strict";
import test from "node:test";
import {
  CAPTURE_ESC_HOLD_MS,
  CAPTURE_IDLE_TIMEOUT_MS,
  CAPTURE_MAX_TOTAL_MS,
  appendRecordedEvent,
  checkCaptureSafetyTimers,
  createCaptureSafetyClock,
  recordCaptureKey,
  shouldAcceptCapturedEvent,
  startCaptureSafetyClock,
} from "./captureSafety.ts";
import type { KeyboardGroup } from "./keyboards.ts";
import type { RawKeyEventPayload } from "./types.ts";

function makeEvent(overrides: Partial<RawKeyEventPayload> = {}): RawKeyEventPayload {
  return {
    seq: 1,
    timestampUs: 1000,
    vk: 0x41,
    scanCode: 0x1e,
    fullScanCode: 0x1e,
    extended: false,
    isDown: true,
    isRepeat: false,
    keyName: "A",
    deviceHandle: "0x100",
    deviceName: "Test Keyboard",
    vidPid: "1A2C:4FE8",
    ...overrides,
  };
}

test("capture safety enforces 2s Esc hold, 60s idle, and 5m max total duration", () => {
  const clock = createCaptureSafetyClock();
  startCaptureSafetyClock(clock, 1000);

  // Brief Esc tap does not stop capture.
  assert.equal(recordCaptureKey(clock, 0x1b, true, 1200), null);
  assert.equal(recordCaptureKey(clock, 0x1b, false, 1500), null);
  assert.equal(clock.active, true);

  // Holding Esc >= 2s stops capture (repeats don't reset the timer).
  assert.equal(recordCaptureKey(clock, 0x1b, true, 2000), null);
  assert.equal(recordCaptureKey(clock, 0x1b, true, 2500), null);
  assert.equal(checkCaptureSafetyTimers(clock, 2000 + CAPTURE_ESC_HOLD_MS - 1), null);
  assert.equal(checkCaptureSafetyTimers(clock, 2000 + CAPTURE_ESC_HOLD_MS), "escHold");
  assert.equal(clock.active, false);

  // Idle timeout after 60s without keys.
  startCaptureSafetyClock(clock, 0);
  assert.equal(recordCaptureKey(clock, 0x41, true, 5000), null);
  assert.equal(checkCaptureSafetyTimers(clock, 5000 + CAPTURE_IDLE_TIMEOUT_MS - 1), null);
  assert.equal(checkCaptureSafetyTimers(clock, 5000 + CAPTURE_IDLE_TIMEOUT_MS), "idleTimeout");

  // Max total duration after 5 minutes even with recent activity.
  startCaptureSafetyClock(clock, 0);
  assert.equal(recordCaptureKey(clock, 0x41, true, CAPTURE_MAX_TOTAL_MS - 10_000), null);
  assert.equal(checkCaptureSafetyTimers(clock, CAPTURE_MAX_TOTAL_MS - 1), null);
  assert.equal(checkCaptureSafetyTimers(clock, CAPTURE_MAX_TOTAL_MS), "maxDuration");
});

test("shouldAcceptCapturedEvent counts unknown-attributed keys during learning capture", () => {
  const source: KeyboardGroup = {
    id: "kb1",
    name: "Keychron",
    vidPid: "3434:0100",
    transport: "USB / HID",
    interfaces: [
      {
        handle: "0x100",
        name: "Keychron",
        vid: 0x3434,
        pid: 0x0100,
        vidPid: "3434:0100",
        transport: "USB / HID",
        interfacePath: "\\\\?\\HID#VID_3434&PID_0100",
      },
    ],
  };

  const unknownEv = makeEvent({ deviceHandle: "unknown", deviceName: "Unknown", vidPid: null });
  const otherEv = makeEvent({ deviceHandle: "0x999" });
  const mouseEv = makeEvent({ deviceHandle: "mouse", vk: 0x06, keyName: "Mouse X2 (Forward)" });

  assert.equal(shouldAcceptCapturedEvent(true, source, unknownEv, false), false);
  assert.equal(shouldAcceptCapturedEvent(true, source, unknownEv, true), true);
  assert.equal(shouldAcceptCapturedEvent(true, source, otherEv, true), false);
  assert.equal(shouldAcceptCapturedEvent(true, source, mouseEv, true, false), false);
  assert.equal(shouldAcceptCapturedEvent(true, source, mouseEv, true, true), true);
});

test("appendRecordedEvent folds quick taps/clicks and preserves delays and wheel", () => {
  let steps = appendRecordedEvent([], makeEvent({ vk: 0x41, keyName: "A", isDown: true }), 0);
  steps = appendRecordedEvent(steps, makeEvent({ vk: 0x41, keyName: "A", isDown: false }), 30);
  steps = appendRecordedEvent(steps, makeEvent({ vk: 0x06, keyName: "X2", isDown: true }), 120);
  steps = appendRecordedEvent(steps, makeEvent({ vk: 0x06, keyName: "X2", isDown: false }), 40);
  steps = appendRecordedEvent(steps, makeEvent({ vk: 0x0e02, keyName: "Wheel Down", isDown: true }), 50);

  assert.deepEqual(steps, [
    { kind: "keyTap", vk: 0x41, scanCode: 0x1e, extended: false, label: "A" },
    { kind: "delay", ms: 120 },
    { kind: "mouseClick", button: "x2" },
    { kind: "delay", ms: 50 },
    { kind: "wheel", notches: -1, horizontal: false },
  ]);
});
