import { useEffect, useRef, useState } from "react";
import { isTauriRuntime } from "../../hub/api";
import {
  setKeyTesterCaptureAll,
  startKeyTester,
  stopKeyTester,
  subscribeCaptureStopped,
  subscribeKeyTesterEvents,
} from "./api";
import {
  checkCaptureSafetyTimers,
  createCaptureSafetyClock,
  recordCaptureKey,
  shouldAcceptCapturedEvent,
  startCaptureSafetyClock,
  stopCaptureSafetyClock,
} from "./captureSafety";
import type { KeyboardGroup } from "./keyboards";
import { vkFromBrowserCode } from "./serialization";
import type { CaptureStopReason, RawKeyEventPayload } from "./types";

export interface UseKeyCaptureOptions {
  captureAll?: boolean;
  recordMouse?: boolean;
  singlePhysicalKeyboard?: boolean;
  onCaptureStopped?: (reason: CaptureStopReason) => void;
}

export function useKeyCapture(
  enabled: boolean,
  source: KeyboardGroup | undefined,
  onEvent: (event: RawKeyEventPayload) => void,
  options?: UseKeyCaptureOptions,
): { capturing: boolean; captureError: string | null } {
  const captureAll = Boolean(options?.captureAll);
  const recordMouse = Boolean(options?.recordMouse);
  const singlePhysicalKeyboard = Boolean(options?.singlePhysicalKeyboard);
  const current = useRef({ source, onEvent, onCaptureStopped: options?.onCaptureStopped, captureAll, recordMouse });
  current.current = {
    source,
    onEvent,
    onCaptureStopped: options?.onCaptureStopped,
    captureAll,
    recordMouse,
  };
  const [capturing, setCapturing] = useState(false);
  const [captureError, setCaptureError] = useState<string | null>(null);

  useEffect(() => {
    if (!enabled || (!source && !captureAll)) return;
    let disposed = false;
    const tauri = isTauriRuntime();
    const handleIncoming = (event: RawKeyEventPayload): void => {
      if (
        !disposed &&
        shouldAcceptCapturedEvent(
          tauri,
          current.current.source,
          event,
          current.current.captureAll,
          current.current.recordMouse,
        )
      ) {
        current.current.onEvent(event);
      }
    };
    let unlistenEvents: (() => void) | null = null;
    let unlistenStopped: (() => void) | null = null;

    if (tauri) {
      void subscribeKeyTesterEvents((payload) => {
        if (!disposed) handleIncoming(payload);
      })
        .then((off) => {
          if (disposed) off();
          else unlistenEvents = off;
        })
        .then(() =>
          subscribeCaptureStopped((payload) => {
            if (!disposed) {
              current.current.onCaptureStopped?.(payload.reason);
            }
          }),
        )
        .then((off) => {
          if (disposed) off();
          else unlistenStopped = off;
        })
        .then(() => (disposed ? undefined : startKeyTester()))
        .then(() => {
          if (!disposed) {
            setCapturing(true);
            setCaptureError(null);
          }
        })
        .catch((err: unknown) => {
          if (!disposed) {
            setCapturing(false);
            setCaptureError(err instanceof Error ? err.message : String(err));
          }
        });

      return () => {
        disposed = true;
        setCapturing(false);
        unlistenEvents?.();
        unlistenStopped?.();
        void setKeyTesterCaptureAll(null).catch(() => {});
        void stopKeyTester().catch(() => {});
      };
    }

    // Browser preview fallback using DOM keyboard events + safety clock.
    let seq = 0;
    const startedMs = performance.now();
    const safetyClock = createCaptureSafetyClock();
    if (captureAll) {
      startCaptureSafetyClock(safetyClock, Date.now());
    }
    const onDomKey = (e: KeyboardEvent, isDown: boolean): void => {
      if (current.current.captureAll) {
        e.preventDefault();
        e.stopPropagation();
      }
      const mapped = vkFromBrowserCode(e.code);
      if (!mapped) return;
      if (current.current.captureAll) {
        const stopReason = recordCaptureKey(safetyClock, mapped.vk, isDown, Date.now());
        if (stopReason) {
          current.current.onCaptureStopped?.(stopReason);
          return;
        }
      }
      seq += 1;
      handleIncoming({
        seq,
        timestampUs: Math.round((performance.now() - startedMs) * 1000),
        vk: mapped.vk,
        scanCode: 0,
        fullScanCode: 0,
        extended: Boolean(mapped.extended),
        isDown,
        isRepeat: e.repeat,
        keyName: mapped.label,
        deviceHandle: "browser",
        deviceName: "Browser Keyboard",
        vidPid: null,
      });
    };
    const onDown = (e: KeyboardEvent): void => onDomKey(e, true);
    const onUp = (e: KeyboardEvent): void => onDomKey(e, false);
    window.addEventListener("keydown", onDown, true);
    window.addEventListener("keyup", onUp, true);
    const timer = captureAll
      ? window.setInterval(() => {
          const reason = checkCaptureSafetyTimers(safetyClock, Date.now());
          if (reason) current.current.onCaptureStopped?.(reason);
        }, 200)
      : undefined;
    setCapturing(true);
    return () => {
      stopCaptureSafetyClock(safetyClock);
      if (timer !== undefined) window.clearInterval(timer);
      window.removeEventListener("keydown", onDown, true);
      window.removeEventListener("keyup", onUp, true);
    };
  }, [enabled, source?.id]);

  // Synchronize capture-all state on the backend without restarting the Raw Input worker.
  useEffect(() => {
    if (!enabled || !isTauriRuntime()) return;
    const primary = source?.interfaces[0];
    if (captureAll) {
      void setKeyTesterCaptureAll({
        enabled: true,
        selectedHandle: primary?.handle ?? null,
        selectedName: source?.name ?? null,
        selectedVidPid: source?.vidPid ?? null,
        singlePhysicalKeyboard,
        recordMouse,
      }).catch((err: unknown) => {
        setCaptureError(err instanceof Error ? err.message : String(err));
      });
    } else {
      void setKeyTesterCaptureAll(null).catch(() => {});
    }
    const stopOnUnload = (): void => {
      if (captureAll) {
        void setKeyTesterCaptureAll(null).catch(() => {});
      }
    };
    window.addEventListener("pagehide", stopOnUnload);
    return () => {
      window.removeEventListener("pagehide", stopOnUnload);
      if (captureAll) {
        void setKeyTesterCaptureAll(null).catch(() => {});
      }
    };
  }, [enabled, captureAll, recordMouse, singlePhysicalKeyboard, source?.id, source?.name, source?.vidPid]);

  return { capturing, captureError };
}
