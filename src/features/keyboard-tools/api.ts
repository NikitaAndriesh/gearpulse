import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { isTauriRuntime } from "../../hub/api";
import { defaultRemapConfig } from "./serialization";
import type {
  CaptureAllConfig,
  CaptureStoppedPayload,
  InputRemapConfig,
  RawKeyboardInfo,
  RawKeyEventPayload,
  RawMouseInfo,
  RemapStatus,
  ScriptTestResult,
} from "./types";

export const KEYBOARD_TESTER_EVENT = "keyboard-tester-event";
export const KEYBOARD_TESTER_CAPTURE_STOPPED_EVENT = "keyboard-tester-capture-stopped";
export const KEYBOARD_REMAP_KILLED_EVENT = "keyboard-remap-killed";

export async function listRawKeyboards(): Promise<RawKeyboardInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<RawKeyboardInfo[]>("list_raw_keyboards");
}

export async function listRawMice(): Promise<RawMouseInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<RawMouseInfo[]>("list_raw_mice");
}

export async function startKeyTester(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("start_key_tester");
}

export async function stopKeyTester(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("stop_key_tester");
}

export async function setKeyTesterCaptureAll(config: CaptureAllConfig | null): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("set_key_tester_capture_all", { config });
}

export async function subscribeKeyTesterEvents(
  handler: (payload: RawKeyEventPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<RawKeyEventPayload>(KEYBOARD_TESTER_EVENT, (event) => handler(event.payload));
}

export async function subscribeCaptureStopped(
  handler: (payload: CaptureStoppedPayload) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<CaptureStoppedPayload>(KEYBOARD_TESTER_CAPTURE_STOPPED_EVENT, (event) => handler(event.payload));
}

export async function getRemapConfig(): Promise<InputRemapConfig> {
  if (!isTauriRuntime()) return defaultRemapConfig();
  return invoke<InputRemapConfig>("get_remap_config");
}

export async function getRemapStatus(): Promise<RemapStatus> {
  if (!isTauriRuntime()) {
    return { enabled: false, active: false, profileCount: 0, ruleCount: 0, scriptCount: 3 };
  }
  return invoke<RemapStatus>("get_remap_status");
}

export async function saveRemapConfig(config: InputRemapConfig): Promise<InputRemapConfig> {
  if (!isTauriRuntime()) return config;
  return invoke<InputRemapConfig>("save_remap_config", { config });
}

export async function setRemapEnabled(enabled: boolean): Promise<RemapStatus> {
  if (!isTauriRuntime()) {
    return { enabled, active: enabled, profileCount: 0, ruleCount: 0, scriptCount: 3 };
  }
  return invoke<RemapStatus>("set_remap_enabled", { enabled });
}

export async function subscribeRemapKilled(handler: () => void): Promise<UnlistenFn> {
  if (!isTauriRuntime()) return () => {};
  return listen<void>(KEYBOARD_REMAP_KILLED_EVENT, () => handler());
}

export async function testRhaiScript(
  code: string,
  activeApp?: string,
  activeDevice?: string,
): Promise<ScriptTestResult> {
  if (!isTauriRuntime()) {
    return {
      ok: true,
      error: null,
      actions: ["(dry-run requires desktop Tauri backend)"],
      logs: [],
      elapsedMs: 0,
    };
  }
  return invoke<ScriptTestResult>("test_rhai_script", {
    code,
    activeApp: activeApp ?? "",
    activeDevice: activeDevice ?? "",
  });
}
