import { acceptsSource, type KeyboardGroup } from "./keyboards.ts";
import {
  MAX_MACRO_STEP_DELAY_MS,
  VK_WHEEL_LEFT,
  VK_WHEEL_RIGHT,
  VK_WHEEL_UP,
  isWheelTriggerVk,
  mouseButtonFromVk,
} from "./serialization.ts";
import type { CaptureStopReason, MacroStep, RawKeyEventPayload } from "./types.ts";

export const CAPTURE_IDLE_TIMEOUT_MS = 60_000;
export const CAPTURE_MAX_TOTAL_MS = 300_000;
export const CAPTURE_ESC_HOLD_MS = 2_000;

export interface CaptureSafetyClock {
  active: boolean;
  startedMs: number;
  lastActivityMs: number;
  escDownSinceMs: number | null;
}

export function createCaptureSafetyClock(): CaptureSafetyClock {
  return {
    active: false,
    startedMs: 0,
    lastActivityMs: 0,
    escDownSinceMs: null,
  };
}

export function startCaptureSafetyClock(clock: CaptureSafetyClock, nowMs: number): void {
  clock.active = true;
  clock.startedMs = nowMs;
  clock.lastActivityMs = nowMs;
  clock.escDownSinceMs = null;
}

export function stopCaptureSafetyClock(clock: CaptureSafetyClock): void {
  clock.active = false;
  clock.escDownSinceMs = null;
}

export function checkCaptureSafetyTimers(
  clock: CaptureSafetyClock,
  nowMs: number,
): CaptureStopReason | null {
  if (!clock.active) return null;
  if (clock.escDownSinceMs !== null && nowMs - clock.escDownSinceMs >= CAPTURE_ESC_HOLD_MS) {
    stopCaptureSafetyClock(clock);
    return "escHold";
  }
  if (nowMs - clock.startedMs >= CAPTURE_MAX_TOTAL_MS) {
    stopCaptureSafetyClock(clock);
    return "maxDuration";
  }
  if (nowMs - clock.lastActivityMs >= CAPTURE_IDLE_TIMEOUT_MS) {
    stopCaptureSafetyClock(clock);
    return "idleTimeout";
  }
  return null;
}

export function recordCaptureKey(
  clock: CaptureSafetyClock,
  vk: number,
  isDown: boolean,
  nowMs: number,
): CaptureStopReason | null {
  if (!clock.active) return null;
  clock.lastActivityMs = nowMs;
  if (vk === 0x1b) {
    if (isDown) {
      if (clock.escDownSinceMs === null) {
        clock.escDownSinceMs = nowMs;
      }
      if (nowMs - clock.escDownSinceMs >= CAPTURE_ESC_HOLD_MS) {
        stopCaptureSafetyClock(clock);
        return "escHold";
      }
    } else {
      clock.escDownSinceMs = null;
    }
  }
  return checkCaptureSafetyTimers(clock, nowMs);
}

/**
 * Determines whether a tester event should be counted for the selected source keyboard.
 * During capture-all learning/recording, `WH_KEYBOARD_LL` suppresses `WM_INPUT` so events
 * attributed to `"unknown"` (or `"mouse"` when recording macros) must still be counted.
 */
export function shouldAcceptCapturedEvent(
  isTauri: boolean,
  source: KeyboardGroup | undefined,
  event: RawKeyEventPayload,
  captureAll: boolean,
  recordMouse = false,
): boolean {
  if (!isTauri) return true;
  if (captureAll) {
    if (recordMouse && event.deviceHandle === "mouse") return true;
    if (event.deviceHandle === "unknown") return true;
  }
  return acceptsSource(source, event.deviceHandle);
}

/** Appends a live raw input event to a recorded macro step list, folding quick taps/clicks. */
export function appendRecordedEvent(
  steps: readonly MacroStep[],
  ev: RawKeyEventPayload,
  gapMs: number,
): MacroStep[] {
  if (ev.isRepeat) return [...steps];
  const next = [...steps];

  if (isWheelTriggerVk(ev.vk)) {
    if (!ev.isDown) return next;
    if (gapMs >= 15 && next.length > 0) {
      next.push({ kind: "delay", ms: Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(gapMs)) });
    }
    const horizontal = ev.vk === VK_WHEEL_LEFT || ev.vk === VK_WHEEL_RIGHT;
    const notches = ev.vk === VK_WHEEL_UP || ev.vk === VK_WHEEL_RIGHT ? 1 : -1;
    next.push({ kind: "wheel", notches, horizontal });
    return next;
  }

  const mouseBtn = mouseButtonFromVk(ev.vk);
  if (mouseBtn) {
    if (!ev.isDown) {
      const last = next[next.length - 1];
      if (last?.kind === "mouseDown" && last.button === mouseBtn && gapMs < 250) {
        next[next.length - 1] = { kind: "mouseClick", button: mouseBtn };
        return next;
      }
      if (gapMs >= 15 && next.length > 0) {
        next.push({ kind: "delay", ms: Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(gapMs)) });
      }
      next.push({ kind: "mouseUp", button: mouseBtn });
      return next;
    }
    if (gapMs >= 15 && next.length > 0) {
      next.push({ kind: "delay", ms: Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(gapMs)) });
    }
    next.push({ kind: "mouseDown", button: mouseBtn });
    return next;
  }

  if (!ev.isDown) {
    const last = next[next.length - 1];
    if (
      last?.kind === "keyDown" &&
      last.vk === ev.vk &&
      last.extended === ev.extended &&
      gapMs < 250
    ) {
      next[next.length - 1] = {
        kind: "keyTap",
        vk: last.vk,
        scanCode: last.scanCode ?? null,
        extended: last.extended,
        label: last.label,
      };
      return next;
    }
    if (gapMs >= 15 && next.length > 0) {
      next.push({ kind: "delay", ms: Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(gapMs)) });
    }
    next.push({
      kind: "keyUp",
      vk: ev.vk,
      scanCode: ev.scanCode > 0 ? ev.scanCode : null,
      extended: ev.extended,
      label: ev.keyName,
    });
    return next;
  }

  if (gapMs >= 15 && next.length > 0) {
    next.push({ kind: "delay", ms: Math.min(MAX_MACRO_STEP_DELAY_MS, Math.round(gapMs)) });
  }
  next.push({
    kind: "keyDown",
    vk: ev.vk,
    scanCode: ev.scanCode > 0 ? ev.scanCode : null,
    extended: ev.extended,
    label: ev.keyName,
  });
  return next;
}
