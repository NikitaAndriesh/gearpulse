import {
  ArrowDown,
  ArrowUp,
  Circle,
  Square,
  Trash2,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ReactNode } from "react";
import { isTauriRuntime } from "../../hub/api";
import { useHubT } from "../../hub/i18n";
import { appendRecordedEvent } from "./captureSafety";
import {
  COMMON_VK_OPTIONS,
  MAX_MACRO_REPEAT,
  MAX_MACRO_STEP_DELAY_MS,
  MAX_MOUSE_MOVE,
  MAX_WHEEL_NOTCHES,
  MOUSE_BUTTON_OPTIONS,
  MOUSE_TRIGGER_OPTIONS,
  mouseButtonFromVk,
  validateMacroDelays,
  vkFromBrowserCode,
} from "./serialization";
import type {
  CaptureStopReason,
  MacroPlayMode,
  MacroStep,
  MouseButton,
  RawKeyEventPayload,
} from "./types";
import { useKeyCapture } from "./useKeyCapture";

export function KeySelect({
  value,
  extended,
  onChange,
  ariaLabel,
  optional,
  includeMouse = false,
}: {
  value: number;
  extended?: boolean | null;
  optional?: string;
  onChange: (vk: number, label: string, extended: boolean) => void;
  ariaLabel: string;
  includeMouse?: boolean;
}): ReactNode {
  const id = value === 13 && extended ? "NumpadEnter" : String(value);
  const options = includeMouse
    ? [...MOUSE_TRIGGER_OPTIONS, ...COMMON_VK_OPTIONS]
    : COMMON_VK_OPTIONS;
  return (
    <select
      aria-label={ariaLabel}
      value={id}
      onChange={(e) => {
        const code = e.currentTarget.value;
        const found = options.find(
          (item) => item.browserCode === code || String(item.vk) === code,
        );
        onChange(found?.vk ?? 0, found?.label ?? "", Boolean(found?.extended));
      }}
    >
      {optional && <option value="0">{optional}</option>}
      {options.map((opt) => (
        <option
          key={`${opt.vk}-${opt.browserCode ?? opt.label}`}
          value={opt.browserCode === "NumpadEnter" ? opt.browserCode : String(opt.vk)}
        >
          {opt.label}
        </option>
      ))}
    </select>
  );
}

function MouseButtonSelect({
  value,
  ariaLabel,
  onChange,
}: {
  value: MouseButton;
  ariaLabel: string;
  onChange: (btn: MouseButton) => void;
}): ReactNode {
  return (
    <select
      aria-label={ariaLabel}
      value={value}
      onChange={(e) => onChange(e.currentTarget.value as MouseButton)}
    >
      {MOUSE_BUTTON_OPTIONS.map((opt) => (
        <option key={opt.value} value={opt.value}>
          {opt.label}
        </option>
      ))}
    </select>
  );
}

export function MacroEditor({
  steps,
  play,
  repeatCount,
  onChange,
}: {
  steps: readonly MacroStep[];
  play: MacroPlayMode;
  repeatCount: number;
  onChange: (nextSteps: MacroStep[], nextPlay: MacroPlayMode, nextRepeat: number) => void;
}): ReactNode {
  const t = useHubT();
  const kt = t.keyboardTools;
  const delayWarning = validateMacroDelays(steps);

  const [recording, setRecording] = useState(false);
  const [captureAllOnRecord, setCaptureAllOnRecord] = useState(true);
  const lastRecordUs = useRef<number | null>(null);
  const ignoreTrailingStopClick = useRef(false);
  const stepsRef = useRef(steps);
  stepsRef.current = steps;
  const playRef = useRef({ play, repeatCount, onChange });
  playRef.current = { play, repeatCount, onChange };

  const stopRecording = useCallback((trimStopClick: boolean): void => {
    setRecording(false);
    lastRecordUs.current = null;
    if (trimStopClick) {
      let trimmed = [...stepsRef.current];
      const tail = trimmed[trimmed.length - 1];
      if (tail && (tail.kind === "mouseDown" || tail.kind === "mouseClick") && tail.button === "left") {
        trimmed.pop();
        if (trimmed[trimmed.length - 1]?.kind === "delay") {
          trimmed.pop();
        }
        playRef.current.onChange(trimmed, playRef.current.play, playRef.current.repeatCount);
      }
    }
    ignoreTrailingStopClick.current = false;
  }, []);

  const handleStopped = useCallback(
    (_reason: CaptureStopReason): void => {
      stopRecording(false);
    },
    [stopRecording],
  );

  useKeyCapture(
    recording && isTauriRuntime(),
    undefined,
    (ev) => {
      if (ignoreTrailingStopClick.current && mouseButtonFromVk(ev.vk) === "left") {
        return;
      }
      const prevUs = lastRecordUs.current;
      const gapMs = prevUs !== null ? Math.max(0, (ev.timestampUs - prevUs) / 1000) : 0;
      lastRecordUs.current = ev.timestampUs;
      const next = appendRecordedEvent(stepsRef.current, ev, gapMs);
      playRef.current.onChange(next, playRef.current.play, playRef.current.repeatCount);
    },
    {
      captureAll: recording && captureAllOnRecord,
      recordMouse: recording,
      singlePhysicalKeyboard: false,
      onCaptureStopped: handleStopped,
    },
  );

  // Browser preview fallback for macro recording when not running inside Tauri.
  useEffect(() => {
    if (!recording || isTauriRuntime()) return;
    let lastMs = performance.now();
    let seq = 0;
    const onKey = (e: KeyboardEvent, isDown: boolean): void => {
      if (captureAllOnRecord) {
        e.preventDefault();
        e.stopPropagation();
      }
      const mapped = vkFromBrowserCode(e.code);
      if (!mapped) return;
      const now = performance.now();
      const gapMs = now - lastMs;
      lastMs = now;
      seq += 1;
      const ev: RawKeyEventPayload = {
        seq,
        timestampUs: Math.round(now * 1000),
        vk: mapped.vk,
        scanCode: 0,
        fullScanCode: 0,
        extended: Boolean(mapped.extended),
        isDown,
        isRepeat: e.repeat,
        keyName: mapped.label,
        deviceHandle: "browser",
        deviceName: "Browser",
        vidPid: null,
      };
      const next = appendRecordedEvent(stepsRef.current, ev, gapMs);
      playRef.current.onChange(next, playRef.current.play, playRef.current.repeatCount);
    };
    const onDown = (e: KeyboardEvent): void => onKey(e, true);
    const onUp = (e: KeyboardEvent): void => onKey(e, false);
    const onMouse = (e: MouseEvent, isDown: boolean): void => {
      if ((e.target as HTMLElement | null)?.closest("[data-macro-recorder-stop]")) return;
      const vk =
        e.button === 0 ? 0x01 : e.button === 1 ? 0x04 : e.button === 2 ? 0x02 : e.button === 3 ? 0x05 : e.button === 4 ? 0x06 : 0;
      if (!vk) return;
      const now = performance.now();
      const gapMs = now - lastMs;
      lastMs = now;
      seq += 1;
      const ev: RawKeyEventPayload = {
        seq,
        timestampUs: Math.round(now * 1000),
        vk,
        scanCode: 0,
        fullScanCode: 0,
        extended: false,
        isDown,
        isRepeat: false,
        keyName: "Mouse",
        deviceHandle: "mouse",
        deviceName: "Mouse",
        vidPid: null,
      };
      const next = appendRecordedEvent(stepsRef.current, ev, gapMs);
      playRef.current.onChange(next, playRef.current.play, playRef.current.repeatCount);
    };
    const onMDown = (e: MouseEvent): void => onMouse(e, true);
    const onMUp = (e: MouseEvent): void => onMouse(e, false);
    window.addEventListener("keydown", onDown, true);
    window.addEventListener("keyup", onUp, true);
    window.addEventListener("mousedown", onMDown, true);
    window.addEventListener("mouseup", onMUp, true);
    return () => {
      window.removeEventListener("keydown", onDown, true);
      window.removeEventListener("keyup", onUp, true);
      window.removeEventListener("mousedown", onMDown, true);
      window.removeEventListener("mouseup", onMUp, true);
    };
  }, [recording, captureAllOnRecord]);

  const setSteps = (next: MacroStep[]): void => onChange(next, play, repeatCount);

  const addStep = (kind: MacroStep["kind"]): void => {
    const next = [...steps];
    switch (kind) {
      case "delay":
        next.push({ kind: "delay", ms: 40 });
        break;
      case "text":
        next.push({ kind: "text", text: "" });
        break;
      case "mouseClick":
      case "mouseDoubleClick":
      case "mouseDown":
      case "mouseUp":
        next.push({ kind, button: "left" });
        break;
      case "wheel":
        next.push({ kind: "wheel", notches: -1, horizontal: false });
        break;
      case "mouseMove":
        next.push({ kind: "mouseMove", dx: 10, dy: 0 });
        break;
      default:
        next.push({ kind, vk: 0x41, extended: false, label: "A" });
        break;
    }
    setSteps(next);
  };

  const moveStep = (idx: number, delta: -1 | 1): void => {
    const target = idx + delta;
    if (target < 0 || target >= steps.length) return;
    const next = [...steps];
    const [item] = next.splice(idx, 1);
    if (!item) return;
    next.splice(target, 0, item);
    setSteps(next);
  };

  return (
    <div className="kt-macro-box">
      <div className="kt-macro-play-row">
        <label className="kt-inline-field">
          <span>{kt.macroPlayMode}</span>
          <select
            aria-label={kt.macroPlayMode}
            value={play}
            onChange={(e) => onChange([...steps], e.currentTarget.value as MacroPlayMode, repeatCount)}
          >
            <option value="once">{kt.playOnce}</option>
            <option value="repeat">{kt.playRepeat}</option>
            <option value="whileHeld">{kt.playWhileHeld}</option>
            <option value="toggle">{kt.playToggle}</option>
          </select>
        </label>
        {play === "repeat" ? (
          <label className="kt-inline-field">
            <input
              type="number"
              min={1}
              max={MAX_MACRO_REPEAT}
              value={repeatCount}
              aria-label={kt.repeatTimes}
              onChange={(e) =>
                onChange(
                  [...steps],
                  play,
                  Math.max(1, Math.min(MAX_MACRO_REPEAT, Number(e.currentTarget.value) || 1)),
                )
              }
            />
            <span>{kt.repeatTimes}</span>
          </label>
        ) : null}

        <div className="kt-macro-record-group">
          {recording ? (
            <button
              type="button"
              data-macro-recorder-stop="true"
              className="om-btn is-sm is-primary"
              onPointerDown={() => {
                ignoreTrailingStopClick.current = true;
              }}
              onClick={() => stopRecording(true)}
            >
              <Square size={12} aria-hidden="true" />
              {kt.stopRecording}
            </button>
          ) : (
            <button
              type="button"
              className="om-btn is-sm"
              onClick={() => {
                lastRecordUs.current = null;
                ignoreTrailingStopClick.current = false;
                setRecording(true);
              }}
            >
              <Circle size={12} aria-hidden="true" />
              {kt.recordMacro}
            </button>
          )}
          <label className="kt-inline-field kt-record-opt">
            <input
              type="checkbox"
              checked={captureAllOnRecord}
              disabled={recording}
              onChange={(e) => setCaptureAllOnRecord(e.currentTarget.checked)}
            />
            <span>{kt.recordCaptureAll}</span>
          </label>
        </div>
      </div>

      {recording ? (
        <div className="kt-warning-strip is-capture" role="status">
          <span>{kt.recordingBanner}</span>
        </div>
      ) : null}

      <div className="kt-macro-actions">
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("keyTap")}>
          + {kt.macroTap}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("keyDown")}>
          + {kt.macroDown}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("keyUp")}>
          + {kt.macroUp}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("delay")}>
          + {kt.macroDelay}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("text")}>
          + {kt.macroText}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("mouseClick")}>
          + {kt.macroMouseClick}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("mouseDoubleClick")}>
          + {kt.macroMouseDoubleClick}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("mouseDown")}>
          + {kt.macroMouseDown}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("mouseUp")}>
          + {kt.macroMouseUp}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("wheel")}>
          + {kt.macroWheel}
        </button>
        <button type="button" className="om-btn is-sm is-ghost" onClick={() => addStep("mouseMove")}>
          + {kt.macroMouseMove}
        </button>
      </div>

      {delayWarning ? <p className="kt-error-inline">{delayWarning}</p> : null}

      {steps.length === 0 ? (
        <p className="kt-muted">{kt.macroEmpty}</p>
      ) : (
        <ul className="kt-macro-list">
          {steps.map((step, idx) => (
            <li key={idx} className="kt-macro-step">
              <span className="kt-macro-idx">{idx + 1}.</span>
              {step.kind === "delay" ? (
                <label className="kt-inline-field">
                  <span>{kt.macroDelay}</span>
                  <input
                    type="number"
                    min={0}
                    max={MAX_MACRO_STEP_DELAY_MS}
                    step={5}
                    value={step.ms}
                    onChange={(e) => {
                      const next = [...steps];
                      next[idx] = { kind: "delay", ms: Number(e.currentTarget.value) || 0 };
                      setSteps(next);
                    }}
                  />
                  <span>{kt.ms}</span>
                </label>
              ) : step.kind === "text" ? (
                <label className="kt-inline-field kt-grow">
                  <span>{kt.macroText}</span>
                  <input
                    type="text"
                    value={step.text}
                    maxLength={1024}
                    placeholder="Text…"
                    onChange={(e) => {
                      const next = [...steps];
                      next[idx] = { kind: "text", text: e.currentTarget.value };
                      setSteps(next);
                    }}
                  />
                </label>
              ) : step.kind === "mouseDown" ||
                step.kind === "mouseUp" ||
                step.kind === "mouseClick" ||
                step.kind === "mouseDoubleClick" ? (
                <label className="kt-inline-field">
                  <span>
                    {step.kind === "mouseDown"
                      ? kt.macroMouseDown
                      : step.kind === "mouseUp"
                        ? kt.macroMouseUp
                        : step.kind === "mouseDoubleClick"
                          ? kt.macroMouseDoubleClick
                          : kt.macroMouseClick}
                  </span>
                  <MouseButtonSelect
                    ariaLabel={`Macro step ${idx + 1}`}
                    value={step.button}
                    onChange={(button) => {
                      const next = [...steps];
                      next[idx] = { kind: step.kind, button };
                      setSteps(next);
                    }}
                  />
                </label>
              ) : step.kind === "wheel" ? (
                <div className="kt-inline-field">
                  <span>{kt.macroWheel}</span>
                  <input
                    type="number"
                    min={-MAX_WHEEL_NOTCHES}
                    max={MAX_WHEEL_NOTCHES}
                    step={1}
                    value={step.notches}
                    aria-label={kt.macroWheel}
                    onChange={(e) => {
                      const next = [...steps];
                      next[idx] = {
                        kind: "wheel",
                        notches: Math.max(
                          -MAX_WHEEL_NOTCHES,
                          Math.min(MAX_WHEEL_NOTCHES, Number(e.currentTarget.value) || 0),
                        ),
                        horizontal: Boolean(step.horizontal),
                      };
                      setSteps(next);
                    }}
                  />
                  <label className="kt-inline-field">
                    <input
                      type="checkbox"
                      checked={Boolean(step.horizontal)}
                      onChange={(e) => {
                        const next = [...steps];
                        next[idx] = {
                          kind: "wheel",
                          notches: step.notches,
                          horizontal: e.currentTarget.checked,
                        };
                        setSteps(next);
                      }}
                    />
                    <span>{kt.wheelHorizontal}</span>
                  </label>
                </div>
              ) : step.kind === "mouseMove" ? (
                <div className="kt-inline-field">
                  <span>{kt.macroMouseMove}</span>
                  <input
                    type="number"
                    min={-MAX_MOUSE_MOVE}
                    max={MAX_MOUSE_MOVE}
                    value={step.dx}
                    aria-label="dx"
                    onChange={(e) => {
                      const next = [...steps];
                      next[idx] = {
                        kind: "mouseMove",
                        dx: Math.max(-MAX_MOUSE_MOVE, Math.min(MAX_MOUSE_MOVE, Number(e.currentTarget.value) || 0)),
                        dy: step.dy,
                      };
                      setSteps(next);
                    }}
                  />
                  <span>,</span>
                  <input
                    type="number"
                    min={-MAX_MOUSE_MOVE}
                    max={MAX_MOUSE_MOVE}
                    value={step.dy}
                    aria-label="dy"
                    onChange={(e) => {
                      const next = [...steps];
                      next[idx] = {
                        kind: "mouseMove",
                        dx: step.dx,
                        dy: Math.max(-MAX_MOUSE_MOVE, Math.min(MAX_MOUSE_MOVE, Number(e.currentTarget.value) || 0)),
                      };
                      setSteps(next);
                    }}
                  />
                  <span>{kt.px}</span>
                </div>
              ) : (
                <label className="kt-inline-field">
                  <span>
                    {step.kind === "keyDown"
                      ? kt.macroDown
                      : step.kind === "keyUp"
                        ? kt.macroUp
                        : kt.macroTap}
                  </span>
                  <KeySelect
                    ariaLabel={`Macro step ${idx + 1}`}
                    value={step.vk}
                    extended={step.extended}
                    onChange={(vk, label, extended) => {
                      const next = [...steps];
                      next[idx] = { kind: step.kind, vk, label, extended };
                      setSteps(next);
                    }}
                  />
                </label>
              )}

              <div className="kt-macro-step-btns">
                <button
                  type="button"
                  className="om-btn is-sm is-ghost"
                  aria-label="Move up"
                  disabled={idx === 0}
                  onClick={() => moveStep(idx, -1)}
                >
                  <ArrowUp size={12} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  className="om-btn is-sm is-ghost"
                  aria-label="Move down"
                  disabled={idx === steps.length - 1}
                  onClick={() => moveStep(idx, 1)}
                >
                  <ArrowDown size={12} aria-hidden="true" />
                </button>
                <button
                  type="button"
                  className="om-btn is-sm is-ghost"
                  aria-label={kt.deleteStep}
                  onClick={() => setSteps(steps.filter((_, i) => i !== idx))}
                >
                  <Trash2 size={13} aria-hidden="true" />
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}
    </div>
  );
}
