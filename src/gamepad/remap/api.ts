import { invoke } from "@tauri-apps/api/core";
import { openExternalUrl } from "../../feedback/api";
import { errorMessage, isTauriRuntime } from "../../hub/api";
import { createDefaultConfig } from "./model";
import type {
  GamepadRemapConfig,
  RemapDeviceCandidate,
  RemapDriversStatus,
  RemapStatusSnapshot,
  ResetHidHideResult,
} from "./types";

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(command, args);
  } catch (error: unknown) {
    throw new Error(errorMessage(error));
  }
}

export function emptyDriversStatus(): RemapDriversStatus {
  return {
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
      uninstallHint: "Windows Settings -> Apps -> ViGEm Bus Driver.",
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
      uninstallHint: "Windows Settings -> Apps -> LuminalVGBus.",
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
      uninstallHint: "Reset HidHide changes first, then uninstall via Windows Settings -> Apps -> Nefarius HidHide.",
    },
    antiCheatWarning:
      "Some kernel-level anti-cheat systems flag virtual controllers (ViGEmBus) or HID cloaking (HidHide).",
  };
}

export function emptyStatusSnapshot(): RemapStatusSnapshot {
  return {
    enabled: false,
    running: false,
    activeProfileId: "ps-to-xinput",
    activeDeviceName: null,
    framesSent: 0,
    pollRateHz: 250,
    cloakedInstances: [],
    pendingJournalRevert: false,
    lastError: null,
  };
}

export async function getGamepadRemapStatus(): Promise<RemapStatusSnapshot> {
  if (!isTauriRuntime()) return emptyStatusSnapshot();
  return call<RemapStatusSnapshot>("get_gamepad_remap_status");
}

export async function getGamepadRemapDrivers(): Promise<RemapDriversStatus> {
  if (!isTauriRuntime()) return emptyDriversStatus();
  return call<RemapDriversStatus>("get_gamepad_remap_drivers");
}

export async function listGamepadRemapDevices(): Promise<RemapDeviceCandidate[]> {
  if (!isTauriRuntime()) return [];
  return call<RemapDeviceCandidate[]>("list_gamepad_remap_devices");
}

export async function getGamepadRemapConfig(): Promise<GamepadRemapConfig> {
  if (!isTauriRuntime()) return createDefaultConfig();
  return call<GamepadRemapConfig>("get_gamepad_remap_config");
}

export async function saveGamepadRemapConfig(
  config: GamepadRemapConfig,
): Promise<GamepadRemapConfig> {
  if (!isTauriRuntime()) return config;
  return call<GamepadRemapConfig>("save_gamepad_remap_config", { config });
}

export async function setGamepadRemapEnabled(enabled: boolean): Promise<RemapStatusSnapshot> {
  if (!isTauriRuntime()) {
    throw new Error("Virtual gamepad remap requires the GearPulse desktop app.");
  }
  return call<RemapStatusSnapshot>("set_gamepad_remap_enabled", { enabled });
}

export async function resetHidhideChanges(
  forceClearIfMissing: boolean = false,
): Promise<ResetHidHideResult> {
  if (!isTauriRuntime()) {
    return {
      outcome: "nothing_to_revert",
      removedWhitelistCount: 0,
      removedBlacklistCount: 0,
      restoredActive: null,
      status: emptyStatusSnapshot(),
    };
  }
  return call<ResetHidHideResult>("reset_hidhide_changes", { forceClearIfMissing });
}

export async function openDriverReleasesPage(url: string): Promise<void> {
  await openExternalUrl(url);
}
