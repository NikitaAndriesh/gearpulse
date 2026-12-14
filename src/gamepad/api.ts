import { Channel, invoke } from "@tauri-apps/api/core";
import { isTauriRuntime } from "../hub/api.ts";
import type {
  GamepadInfo,
  GamepadInputFrame,
  GamepadPatch,
  RumbleRequest,
} from "./types.ts";

export { applyStickCurve, curvePresetExponent, mergeGamepads } from "./logic.ts";

export async function scanGamepads(): Promise<GamepadInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<GamepadInfo[]>("scan_gamepads");
}

export async function applyGamepadPatch(patch: GamepadPatch): Promise<GamepadInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<GamepadInfo>("apply_gamepad_patch", { patch });
}

export async function setGamepadRumble(req: RumbleRequest): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("set_gamepad_rumble", { req });
}

export async function setGamepadModelOverride(
  deviceId: string,
  model: string | null,
): Promise<GamepadInfo[]> {
  if (!isTauriRuntime()) return [];
  return invoke<GamepadInfo[]>("set_gamepad_model_override", { deviceId, model });
}

export async function unlockPlaystationBt(
  deviceId: string,
  confirm: boolean,
): Promise<GamepadInfo | null> {
  if (!isTauriRuntime()) return null;
  return invoke<GamepadInfo>("unlock_playstation_bt", { deviceId, confirm });
}

export async function startGamepadStream(
  deviceId: string,
  onFrame: (frame: GamepadInputFrame) => void,
): Promise<() => Promise<void>> {
  if (!isTauriRuntime()) {
    return async () => {};
  }
  const channel = new Channel<GamepadInputFrame>();
  channel.onmessage = onFrame;
  await invoke<void>("start_gamepad_stream", { deviceId, channel });
  return async () => {
    try {
      await invoke<void>("stop_gamepad_stream");
    } catch {
      // Ignore cleanup errors if window or device already closed.
    }
  };
}

export async function stopGamepadStream(): Promise<void> {
  if (!isTauriRuntime()) return;
  await invoke<void>("stop_gamepad_stream");
}
