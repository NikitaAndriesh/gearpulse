export const STARTUP_UPDATE_DELAY_MS = 10_000;
export const UPDATE_CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000;
export const SKIPPED_VERSION_STORAGE_KEY = "gearpulse.updater.skippedVersion";

export interface StorageLike {
  getItem(key: string): string | null;
  setItem(key: string, value: string): void;
  removeItem(key: string): void;
}

export interface SchedulerLike {
  setTimeout(handler: () => void, delayMs: number): unknown;
  clearTimeout(id: unknown): void;
  setInterval(handler: () => void, intervalMs: number): unknown;
  clearInterval(id: unknown): void;
}

export type UpdateCheckKind = "background" | "manual";
export type UpdateErrorKind = "unconfigured" | "offline" | "error";

export function normalizeVersion(version: string): string {
  return version.trim().replace(/^v/i, "");
}

export function getSkippedVersion(
  storage: Pick<StorageLike, "getItem"> | null | undefined,
): string | null {
  if (!storage) return null;
  try {
    const raw = storage.getItem(SKIPPED_VERSION_STORAGE_KEY);
    if (!raw) return null;
    const normalized = normalizeVersion(raw);
    return normalized.length > 0 ? normalized : null;
  } catch {
    return null;
  }
}

export function saveSkippedVersion(
  storage: Pick<StorageLike, "setItem"> | null | undefined,
  version: string,
): void {
  if (!storage) return;
  const normalized = normalizeVersion(version);
  if (!normalized) return;
  try {
    storage.setItem(SKIPPED_VERSION_STORAGE_KEY, normalized);
  } catch {
    // Storage may be disabled or full; fail silently.
  }
}

export function clearSkippedVersion(
  storage: Pick<StorageLike, "removeItem"> | null | undefined,
): void {
  if (!storage) return;
  try {
    storage.removeItem(SKIPPED_VERSION_STORAGE_KEY);
  } catch {
    // Ignore blocked storage.
  }
}

export function isVersionSkipped(
  version: string,
  skippedVersion: string | null | undefined,
): boolean {
  if (!skippedVersion) return false;
  const normalizedVersion = normalizeVersion(version);
  const normalizedSkipped = normalizeVersion(skippedVersion);
  return normalizedVersion.length > 0 && normalizedVersion === normalizedSkipped;
}

export function shouldPromptUpdate(
  version: string,
  skippedVersion: string | null | undefined,
  mode: UpdateCheckKind,
): boolean {
  if (mode === "manual") return true;
  return !isVersionSkipped(version, skippedVersion);
}

const UNCONFIGURED_PATTERNS: readonly RegExp[] = [
  /plugin updater not found/i,
  /empty\s*endpoints?/i,
  /pubkey/i,
  /not configured/i,
  /missing field [`'"]?pubkey/i,
  /invalid url/i,
  /insecure transport/i,
  /\{\{owner\}\}/i,
];

const OFFLINE_PATTERNS: readonly RegExp[] = [
  /offline/i,
  /failed to fetch/i,
  /error sending request/i,
  /network/i,
  /dns/i,
  /timed?\s*out/i,
  /connection (?:refused|reset|aborted)/i,
  /enotfound/i,
  /econnrefused/i,
  /econnreset/i,
  /etimedout/i,
  /unreachable/i,
  /socket hang up/i,
];

export function extractErrorMessage(error: unknown): string {
  if (error instanceof Error) return error.message;
  return typeof error === "string" ? error : String(error);
}

export function classifyUpdateError(
  error: unknown,
  isOnline: boolean = true,
): UpdateErrorKind {
  const message = extractErrorMessage(error);
  if (UNCONFIGURED_PATTERNS.some((pattern) => pattern.test(message))) {
    return "unconfigured";
  }
  if (!isOnline || OFFLINE_PATTERNS.some((pattern) => pattern.test(message))) {
    return "offline";
  }
  return "error";
}

export function computeDownloadPercent(
  downloadedBytes: number,
  contentLength: number | null,
): number | null {
  if (contentLength === null || !Number.isFinite(contentLength) || contentLength <= 0) {
    return null;
  }
  const ratio = Math.max(0, downloadedBytes) / contentLength;
  return Math.max(0, Math.min(100, Math.round(ratio * 100)));
}

export function formatByteSize(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 KB";
  const mb = 1024 * 1024;
  if (bytes >= mb) {
    return `${(bytes / mb).toFixed(1)} MB`;
  }
  return `${Math.max(1, Math.round(bytes / 1024))} KB`;
}

export interface ScheduleOptions {
  startupDelayMs?: number;
  intervalMs?: number;
}

/**
 * Runs an initial update check after `startupDelayMs` (10 s default),
 * then repeats every `intervalMs` (6 h default) until the cleanup callback runs.
 */
export function scheduleUpdateChecks(
  scheduler: SchedulerLike,
  onCheck: () => void,
  options?: ScheduleOptions,
): () => void {
  const startupDelayMs = options?.startupDelayMs ?? STARTUP_UPDATE_DELAY_MS;
  const intervalMs = options?.intervalMs ?? UPDATE_CHECK_INTERVAL_MS;

  let disposed = false;
  let intervalId: unknown = null;
  const timeoutId = scheduler.setTimeout(() => {
    if (disposed) return;
    onCheck();
    if (disposed) return;
    intervalId = scheduler.setInterval(() => {
      if (!disposed) onCheck();
    }, intervalMs);
  }, startupDelayMs);

  return () => {
    if (disposed) return;
    disposed = true;
    scheduler.clearTimeout(timeoutId);
    if (intervalId !== null) {
      scheduler.clearInterval(intervalId);
      intervalId = null;
    }
  };
}
