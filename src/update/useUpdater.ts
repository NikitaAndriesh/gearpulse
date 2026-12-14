import { useEffect, useSyncExternalStore } from "react";
import { relaunch } from "@tauri-apps/plugin-process";
import { check, type DownloadEvent, type Update } from "@tauri-apps/plugin-updater";
import { isTauriRuntime } from "../hub/api";
import {
  classifyUpdateError,
  clearSkippedVersion,
  computeDownloadPercent,
  extractErrorMessage,
  getSkippedVersion,
  saveSkippedVersion,
  scheduleUpdateChecks,
  shouldPromptUpdate,
  type StorageLike,
  type UpdateCheckKind,
} from "./updater-logic";

export type UpdaterPhase =
  | "idle"
  | "checking"
  | "available"
  | "downloading"
  | "installing"
  | "error";

export interface AvailableUpdateInfo {
  version: string;
  currentVersion: string;
  date?: string;
  body?: string;
}

export interface UpdaterSnapshot {
  phase: UpdaterPhase;
  update: AvailableUpdateInfo | null;
  visible: boolean;
  downloadedBytes: number;
  contentLength: number | null;
  progressPercent: number | null;
  errorMessage: string | null;
}

export type ManualCheckResult =
  | { status: "available"; version: string }
  | { status: "up-to-date" }
  | { status: "unconfigured" }
  | { status: "offline" }
  | { status: "error"; message: string };

const INITIAL_SNAPSHOT: UpdaterSnapshot = {
  phase: "idle",
  update: null,
  visible: false,
  downloadedBytes: 0,
  contentLength: null,
  progressPercent: null,
  errorMessage: null,
};

let snapshot: UpdaterSnapshot = INITIAL_SNAPSHOT;
let activeUpdate: Update | null = null;
let inFlightCheck: Promise<ManualCheckResult> | null = null;
let manualCheckRequested = false;

let autoCheckSubscribers = 0;
let stopAutoChecks: (() => void) | null = null;

const listeners = new Set<() => void>();

function emit(): void {
  for (const listener of listeners) {
    listener();
  }
}

function setSnapshot(next: UpdaterSnapshot): void {
  snapshot = next;
  emit();
}

function patchSnapshot(patch: Partial<UpdaterSnapshot>): void {
  setSnapshot({ ...snapshot, ...patch });
}

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function getSnapshot(): UpdaterSnapshot {
  return snapshot;
}

function safeLocalStorage(): StorageLike | null {
  try {
    return typeof window !== "undefined" ? window.localStorage : null;
  } catch {
    return null;
  }
}

function isOnline(): boolean {
  try {
    return typeof navigator === "undefined" || navigator.onLine !== false;
  } catch {
    return true;
  }
}

function closeActiveUpdate(): void {
  const current = activeUpdate;
  activeUpdate = null;
  if (current) {
    void current.close().catch(() => undefined);
  }
}

function toAvailableInfo(update: Update): AvailableUpdateInfo {
  return {
    version: update.version,
    currentVersion: update.currentVersion,
    date: update.date,
    body: update.body,
  };
}

async function runCheck(mode: UpdateCheckKind): Promise<ManualCheckResult> {
  if (!isTauriRuntime()) {
    return { status: "unconfigured" };
  }
  if (!isOnline()) {
    return { status: "offline" };
  }
  if (snapshot.phase === "downloading" || snapshot.phase === "installing") {
    return snapshot.update
      ? { status: "available", version: snapshot.update.version }
      : { status: "up-to-date" };
  }

  if (mode === "manual") {
    manualCheckRequested = true;
  }

  if (inFlightCheck) {
    return inFlightCheck;
  }

  if (mode === "manual" && !snapshot.visible) {
    patchSnapshot({ phase: "checking", errorMessage: null });
  }

  const task = (async (): Promise<ManualCheckResult> => {
    try {
      const update = await check();
      const effectiveMode: UpdateCheckKind = manualCheckRequested ? "manual" : mode;
      if (!update) {
        closeActiveUpdate();
        setSnapshot(INITIAL_SNAPSHOT);
        return { status: "up-to-date" };
      }

      const skipped = getSkippedVersion(safeLocalStorage());
      if (!shouldPromptUpdate(update.version, skipped, effectiveMode)) {
        void update.close().catch(() => undefined);
        if (!snapshot.visible) {
          setSnapshot(INITIAL_SNAPSHOT);
        }
        return { status: "up-to-date" };
      }

      closeActiveUpdate();
      activeUpdate = update;
      setSnapshot({
        phase: "available",
        update: toAvailableInfo(update),
        visible: true,
        downloadedBytes: 0,
        contentLength: null,
        progressPercent: null,
        errorMessage: null,
      });
      return { status: "available", version: update.version };
    } catch (error: unknown) {
      const errorKind = classifyUpdateError(error, isOnline());
      if (!snapshot.visible) {
        setSnapshot(INITIAL_SNAPSHOT);
      }
      if (errorKind === "unconfigured") {
        return { status: "unconfigured" };
      }
      if (errorKind === "offline") {
        return { status: "offline" };
      }
      return { status: "error", message: extractErrorMessage(error) };
    } finally {
      inFlightCheck = null;
      manualCheckRequested = false;
    }
  })();

  inFlightCheck = task;
  return task;
}

/**
 * Checks for updates immediately and surfaces the prompt if a newer release is found
 * (even if that version was previously skipped during background checks).
 */
export function checkForUpdatesNow(): Promise<ManualCheckResult> {
  return runCheck("manual");
}

export async function installAvailableUpdate(): Promise<void> {
  const update = activeUpdate;
  if (!update || snapshot.phase === "downloading" || snapshot.phase === "installing") {
    return;
  }

  let downloaded = 0;
  let totalLength: number | null = null;

  patchSnapshot({
    phase: "downloading",
    downloadedBytes: 0,
    contentLength: null,
    progressPercent: null,
    errorMessage: null,
  });

  try {
    await update.downloadAndInstall((event: DownloadEvent) => {
      switch (event.event) {
        case "Started":
          totalLength =
            typeof event.data.contentLength === "number" && event.data.contentLength > 0
              ? event.data.contentLength
              : null;
          patchSnapshot({
            contentLength: totalLength,
            progressPercent: computeDownloadPercent(downloaded, totalLength),
          });
          break;
        case "Progress":
          downloaded += event.data.chunkLength;
          patchSnapshot({
            downloadedBytes: downloaded,
            contentLength: totalLength,
            progressPercent: computeDownloadPercent(downloaded, totalLength),
          });
          break;
        case "Finished":
          patchSnapshot({
            phase: "installing",
            progressPercent: 100,
          });
          break;
      }
    });

    clearSkippedVersion(safeLocalStorage());
    patchSnapshot({ phase: "installing", progressPercent: 100 });

    try {
      await relaunch();
    } catch {
      // On Windows NSIS/MSI updates, downloadAndInstall may terminate and relaunch the app itself.
    }
  } catch (error: unknown) {
    patchSnapshot({
      phase: "error",
      errorMessage: extractErrorMessage(error),
    });
  }
}

export function dismissUpdateLater(): void {
  closeActiveUpdate();
  setSnapshot(INITIAL_SNAPSHOT);
}

export function skipAvailableUpdate(): void {
  if (snapshot.update) {
    saveSkippedVersion(safeLocalStorage(), snapshot.update.version);
  }
  closeActiveUpdate();
  setSnapshot(INITIAL_SNAPSHOT);
}

function retainAutoScheduler(): () => void {
  autoCheckSubscribers += 1;
  if (autoCheckSubscribers === 1 && isTauriRuntime() && !stopAutoChecks) {
    stopAutoChecks = scheduleUpdateChecks(
      {
        setTimeout: (handler, delayMs) => window.setTimeout(handler, delayMs),
        clearTimeout: (id) => window.clearTimeout(id as number),
        setInterval: (handler, intervalMs) => window.setInterval(handler, intervalMs),
        clearInterval: (id) => window.clearInterval(id as number),
      },
      () => {
        void runCheck("background");
      },
    );
  }

  return () => {
    autoCheckSubscribers = Math.max(0, autoCheckSubscribers - 1);
    if (autoCheckSubscribers === 0 && stopAutoChecks) {
      stopAutoChecks();
      stopAutoChecks = null;
    }
  };
}

export interface UseUpdaterResult extends UpdaterSnapshot {
  checkNow: () => Promise<ManualCheckResult>;
  installNow: () => Promise<void>;
  later: () => void;
  skipVersion: () => void;
}

export function useUpdater(options?: { autoCheck?: boolean }): UseUpdaterResult {
  const autoCheck = options?.autoCheck ?? true;
  const current = useSyncExternalStore(subscribe, getSnapshot);

  useEffect(() => {
    if (!autoCheck) return undefined;
    return retainAutoScheduler();
  }, [autoCheck]);

  return {
    ...current,
    checkNow: checkForUpdatesNow,
    installNow: installAvailableUpdate,
    later: dismissUpdateLater,
    skipVersion: skipAvailableUpdate,
  };
}
