import { invoke } from "@tauri-apps/api/core";
import { emit, listen, type UnlistenFn } from "@tauri-apps/api/event";
import { open as shellOpen } from "@tauri-apps/plugin-shell";
import { isTauriRuntime } from "../hub/api";
import type { CrashReport, DiagnosticsReport, FeedbackKind } from "./types";

export const OPEN_FEEDBACK_EVENT = "gearpulse:open-feedback";

export interface OpenFeedbackOptions {
  kind?: FeedbackKind;
  crashReport?: CrashReport | null;
}

function errorText(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" ? error : String(error);
}

export async function readCrashReport(): Promise<CrashReport | null> {
  if (!isTauriRuntime()) return null;
  try {
    return await invoke<CrashReport | null>("read_crash_report");
  } catch (error: unknown) {
    throw new Error(errorText(error));
  }
}

export async function acknowledgeCrashReport(): Promise<void> {
  if (!isTauriRuntime()) return;
  try {
    await invoke<void>("acknowledge_crash_report");
  } catch (error: unknown) {
    throw new Error(errorText(error));
  }
}

export async function collectDiagnostics(): Promise<DiagnosticsReport> {
  if (!isTauriRuntime()) {
    const version = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "0.1.0";
    return {
      appVersion: version,
      osVersion: "Browser preview",
      arch: "x86_64",
      devices: [],
      errorLog: [],
      collectedAt: new Date().toISOString(),
    };
  }
  try {
    return await invoke<DiagnosticsReport>("collect_diagnostics");
  } catch (error: unknown) {
    throw new Error(errorText(error));
  }
}

export async function openExternalUrl(url: string): Promise<void> {
  if (isTauriRuntime()) {
    await shellOpen(url);
    return;
  }
  const opened = window.open(url, "_blank", "noopener,noreferrer");
  if (!opened) {
    throw new Error("Pop-up blocked by browser.");
  }
}

/** Opens the feedback dialog inside the main hub window. */
export function openFeedbackDialog(options: OpenFeedbackOptions = {}): void {
  if (typeof window === "undefined") return;
  window.dispatchEvent(new CustomEvent<OpenFeedbackOptions>(OPEN_FEEDBACK_EVENT, { detail: options }));
}

/**
 * Triggered from secondary Tauri windows (e.g., taskbar right-click panel):
 * focuses the main window and asks it to open the feedback dialog.
 */
export async function openFeedbackFromPanel(options: OpenFeedbackOptions = {}): Promise<void> {
  if (!isTauriRuntime()) {
    openFeedbackDialog(options);
    return;
  }
  await invoke<void>("open_main_window");
  await emit(OPEN_FEEDBACK_EVENT, options);
}

export function subscribeOpenFeedback(
  handler: (options: OpenFeedbackOptions) => void,
): () => void {
  let disposed = false;
  let unlistenTauri: UnlistenFn | null = null;

  const onWindowEvent = (event: Event): void => {
    const detail = (event as CustomEvent<OpenFeedbackOptions | undefined>).detail ?? {};
    handler(detail);
  };
  window.addEventListener(OPEN_FEEDBACK_EVENT, onWindowEvent);

  if (isTauriRuntime()) {
    void listen<OpenFeedbackOptions>(OPEN_FEEDBACK_EVENT, (event) => {
      if (!disposed) handler(event.payload ?? {});
    })
      .then((off) => {
        if (disposed) off();
        else unlistenTauri = off;
      })
      .catch(() => {
        // Ignore if event bridge is unavailable.
      });
  }

  return () => {
    disposed = true;
    window.removeEventListener(OPEN_FEEDBACK_EVENT, onWindowEvent);
    unlistenTauri?.();
  };
}
