export interface RawKeyboardInfo {
  handle: string;
  name: string;
  vid: number | null;
  pid: number | null;
  vidPid: string | null;
  transport: string;
  interfacePath: string;
  containerId?: string | null;
  keyUsages?: number[];
}

export interface RawMouseInfo {
  handle: string;
  name: string;
  vid: number | null;
  pid: number | null;
  vidPid: string | null;
  transport: string;
  interfacePath: string;
  containerId?: string | null;
}

export interface RawKeyEventPayload {
  seq: number;
  timestampUs: number;
  vk: number;
  scanCode: number;
  fullScanCode: number;
  extended: boolean;
  isDown: boolean;
  isRepeat: boolean;
  keyName: string;
  deviceHandle: string;
  deviceName: string;
  vidPid: string | null;
}

export type CaptureStopReason =
  | "escHold"
  | "idleTimeout"
  | "maxDuration"
  | "killShortcut"
  | "userStop"
  | "windowClosed";

export interface CaptureAllConfig {
  enabled: boolean;
  selectedHandle?: string | null;
  selectedName?: string | null;
  selectedVidPid?: string | null;
  singlePhysicalKeyboard: boolean;
  recordMouse: boolean;
}

export interface CaptureStoppedPayload {
  reason: CaptureStopReason;
}

export interface KillShortcut {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  vk: number;
}

export type TriggerMode = "press" | "doubleTap" | "hold";

export interface TriggerModifiers {
  ctrl: boolean;
  alt: boolean;
  shift: boolean;
  win: boolean;
}

export interface KeyPattern {
  vk: number;
  scanCode?: number | null;
  extended?: boolean | null;
  label: string;
  layer?: string | null;
  mode?: TriggerMode;
  modifiers?: TriggerModifiers;
  timingMs?: number | null;
}

export type MouseButton = "left" | "right" | "middle" | "x1" | "x2";

export type MacroPlayMode = "once" | "repeat" | "whileHeld" | "toggle";

export type MacroStep =
  | { kind: "keyDown"; vk: number; scanCode?: number | null; extended: boolean; label: string }
  | { kind: "keyUp"; vk: number; scanCode?: number | null; extended: boolean; label: string }
  | { kind: "keyTap"; vk: number; scanCode?: number | null; extended: boolean; label: string }
  | { kind: "delay"; ms: number }
  | { kind: "text"; text: string }
  | { kind: "mouseDown"; button: MouseButton }
  | { kind: "mouseUp"; button: MouseButton }
  | { kind: "mouseClick"; button: MouseButton }
  | { kind: "mouseDoubleClick"; button: MouseButton }
  | { kind: "wheel"; notches: number; horizontal?: boolean }
  | { kind: "mouseMove"; dx: number; dy: number };

export type RemapAction =
  | { type: "key"; vk: number; scanCode?: number | null; extended: boolean; label: string }
  | {
      type: "combo";
      modifiers: number[];
      vk: number;
      scanCode?: number | null;
      extended: boolean;
      label: string;
    }
  | {
      type: "macro";
      steps: MacroStep[];
      play?: MacroPlayMode;
      repeatCount?: number;
    }
  | {
      type: "layerHold";
      layer: string;
      tapVk?: number | null;
      tapScanCode?: number | null;
      tapExtended: boolean;
      tapLabel?: string | null;
    }
  | { type: "script"; scriptId: string };

export interface RemapRule {
  id: string;
  enabled: boolean;
  trigger: KeyPattern;
  action: RemapAction;
}

export interface RemapProfile {
  id: string;
  name: string;
  enabled: boolean;
  deviceVidPid?: string | null;
  appExe?: string | null;
  rules: RemapRule[];
}

export interface RemapScript {
  id: string;
  name: string;
  description: string;
  code: string;
}

export interface InputRemapConfig {
  enabled: boolean;
  killShortcut: KillShortcut;
  profiles: RemapProfile[];
  scripts: RemapScript[];
}

export interface RemapStatus {
  enabled: boolean;
  active: boolean;
  profileCount: number;
  ruleCount: number;
  scriptCount: number;
}

export interface ScriptTestResult {
  ok: boolean;
  error: string | null;
  actions: string[];
  logs: string[];
  elapsedMs: number;
}
