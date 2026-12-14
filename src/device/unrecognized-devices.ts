/**
 * Local classification choices for HID devices whose vendor/product is not in
 * the driver registry. Persisted in localStorage using the same bounded map
 * pattern as `device-names.ts` so user choices survive reloads.
 */
import type { SidebarDevice, UnrecognizedDevice } from "./types.ts";

export type UnrecognizedDeviceKind = "mouse" | "keyboard" | "headset";
export type UnrecognizedDeviceChoice = UnrecognizedDeviceKind | "ignore";

const STORAGE_KEY = "openmouse.unrecognized-devices";
const MAX_ENTRIES = 128;

const VALID_CHOICES = new Set<UnrecognizedDeviceChoice>(["mouse", "keyboard", "headset", "ignore"]);

let cached: Map<string, UnrecognizedDeviceChoice> | null = null;

function storage(): Storage | null {
  try {
    return typeof localStorage === "undefined" ? null : localStorage;
  } catch {
    return null;
  }
}

function load(): Map<string, UnrecognizedDeviceChoice> {
  if (cached) return cached;
  cached = new Map();
  try {
    const parsed: unknown = JSON.parse(storage()?.getItem(STORAGE_KEY) ?? "{}");
    if (parsed && typeof parsed === "object" && !Array.isArray(parsed)) {
      for (const [key, value] of Object.entries(parsed)) {
        if (typeof value === "string" && VALID_CHOICES.has(value as UnrecognizedDeviceChoice)) {
          cached.set(key, value as UnrecognizedDeviceChoice);
        }
      }
    }
  } catch {
    // Corrupt storage only drops saved classifications; start fresh.
  }
  return cached;
}

function save(entries: Map<string, UnrecognizedDeviceChoice>): void {
  try {
    storage()?.setItem(STORAGE_KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // Storage full or blocked; keep in-memory map for this session.
  }
}

/** Stable local key collapsing multiple HID collections of one physical product. */
export function unrecognizedDeviceKey(
  device: Pick<HIDDevice, "vendorId" | "productId" | "productName">,
): string {
  const name = (device.productName ?? "").trim();
  return `${device.vendorId}:${device.productId}:${name}`;
}

/** Saved user classification for `deviceKey`, or `null` if unclassified. */
export function loadUnrecognizedDeviceChoice(deviceKey: string): UnrecognizedDeviceChoice | null {
  return load().get(deviceKey) ?? null;
}

/** Persist or clear a classification choice for `deviceKey`. */
export function saveUnrecognizedDeviceChoice(
  deviceKey: string,
  choice: UnrecognizedDeviceChoice | null,
): void {
  if (!deviceKey) return;
  const entries = load();
  if (choice === null) {
    if (!entries.delete(deviceKey)) return;
    save(entries);
    return;
  }
  if (entries.get(deviceKey) === choice) return;
  entries.delete(deviceKey);
  entries.set(deviceKey, choice);
  while (entries.size > MAX_ENTRIES) {
    const oldest = entries.keys().next().value;
    if (oldest === undefined) break;
    entries.delete(oldest);
  }
  save(entries);
}

/** Collect unique unrecognized physical HID devices that lack any driver match. */
export function collectUnrecognizedDevices(
  candidates: readonly HIDDevice[],
  recognized: readonly Pick<SidebarDevice, "vendorId" | "productId">[],
): UnrecognizedDevice[] {
  const recognizedVidPid = new Set(
    recognized.map((entry) => `${entry.vendorId}:${entry.productId}`),
  );
  const seen = new Set<string>();
  const out: UnrecognizedDevice[] = [];

  for (const device of candidates) {
    if (device.vendorId === 0 || device.productId === 0) continue;
    if (recognizedVidPid.has(`${device.vendorId}:${device.productId}`)) continue;
    const key = unrecognizedDeviceKey(device);
    if (seen.has(key)) continue;
    seen.add(key);
    const trimmedName = (device.productName ?? "").trim();
    const hexId = `${device.vendorId.toString(16).toUpperCase().padStart(4, "0")}:${device.productId.toString(16).toUpperCase().padStart(4, "0")}`;
    out.push({
      key,
      name: trimmedName || `HID ${hexId}`,
      vendorId: device.vendorId,
      productId: device.productId,
      classification: loadUnrecognizedDeviceChoice(key),
    });
  }
  return out;
}

/** Tests only: clear the in-memory cache so the next call reads storage. */
export function resetUnrecognizedDevicesForTests(): void {
  cached = null;
}
