/**
 * Identifies devices already managed and surfaced on the GearPulse Hub Home
 * (native Logitech HID++ mice via `MxMousePanel` and headsets via `HeadsetPanel`),
 * and merges authorized OpenMouse WebHID/Bridge devices onto the Hub Home grid
 * without duplicating hub-managed hardware.
 */
import { useEffect, useState } from "react";
import type { KeyboardView, SidebarDevice, UnrecognizedDevice } from "../../device/types.ts";
import type { MouseStatus } from "@openmouse/protocol/drivers/mouse-types";
import { getHubSnapshot, isTauriRuntime, mergeWirelessDevices, scanHidppMice } from "../../hub/api.ts";
import { mergePointers, pointerModel } from "../../hub/discovery.ts";
import type { UnifiedWirelessDevice } from "../../hub/types.ts";

export interface HubManagedContext {
  tauri: boolean;
  /** Normalized `pointerModel(...)` names for hub-managed MX/HID++ mice & headsets. */
  models: ReadonlySet<string>;
  /** `vendorId:productId` decimal strings for hub-managed hardware. */
  vidPids: ReadonlySet<string>;
}

export const EMPTY_HUB_CONTEXT: HubManagedContext = {
  tauri: false,
  models: new Set(),
  vidPids: new Set(),
};

function parseHexId(raw: string | null | undefined): number | null {
  if (!raw) return null;
  const cleaned = raw.trim().replace(/^0x/i, "");
  if (!/^[0-9a-f]+$/i.test(cleaned)) return null;
  const value = Number.parseInt(cleaned, 16);
  return Number.isFinite(value) && value > 0 ? value : null;
}

/** Extract hub-managed identities from a Hub snapshot + native HID++ mice list. */
export function buildHubManagedContext(
  tauri: boolean,
  snapshot: Parameters<typeof mergeWirelessDevices>[0] | null,
  pointers: Parameters<typeof mergePointers>[1],
): HubManagedContext {
  const models = new Set<string>();
  const vidPids = new Set<string>();

  if (snapshot) {
    for (const headset of snapshot.headsets ?? []) {
      const vid = parseHexId(headset.idVendor);
      const pid = parseHexId(headset.idProduct);
      if (vid !== null && pid !== null) vidPids.add(`${vid}:${pid}`);
      for (const candidate of [headset.device, headset.product]) {
        const norm = pointerModel(candidate);
        if (norm) models.add(norm);
      }
    }
    const merged = mergePointers(mergeWirelessDevices(snapshot), pointers);
    for (const entry of merged) {
      const isHeadset = Boolean(entry.headsetId) || entry.kind.toLowerCase() === "headset";
      const isMx = Boolean(entry.pointerId) || (entry.kind === "mouse" && /\bMX\s/i.test(entry.model));
      if (!isHeadset && !isMx) continue;
      for (const candidate of [entry.model, entry.name]) {
        const norm = pointerModel(candidate);
        if (norm) models.add(norm);
      }
    }
  }

  for (const pointer of pointers) {
    const norm = pointerModel(pointer.name);
    if (norm) models.add(norm);
  }

  return { tauri, models, vidPids };
}

/** True when `device` is already represented as its own card on the Hub Home. */
export function isHubManagedSidebarDevice(
  device: Pick<SidebarDevice, "name" | "profileDeviceName" | "vendorId" | "productId" | "kind">,
  context: HubManagedContext,
): boolean {
  if (context.vidPids.has(`${device.vendorId}:${device.productId}`)) return true;
  if (context.tauri && device.vendorId === 0x046d && /\bMX\s/i.test(device.name)) return true;
  const candidates = [device.name, device.profileDeviceName ?? ""];
  for (const candidate of candidates) {
    const norm = pointerModel(candidate);
    if (norm && context.models.has(norm)) return true;
  }
  return false;
}

/** True when an unrecognized HID device belongs to hardware already managed by Hub. */
export function isHubManagedUnrecognizedDevice(
  device: Pick<UnrecognizedDevice, "name" | "vendorId" | "productId">,
  context: HubManagedContext,
): boolean {
  if (context.vidPids.has(`${device.vendorId}:${device.productId}`)) return true;
  if (context.tauri && device.vendorId === 0x046d && /\bMX\s/i.test(device.name)) return true;
  const norm = pointerModel(device.name);
  return Boolean(norm && context.models.has(norm));
}

/** True when a Hub card is natively managed by HeadsetPanel or MxMousePanel (never OpenMouse). */
export function isHubManagedHubDevice(
  device: Pick<UnifiedWirelessDevice, "headsetId" | "pointerId" | "kind" | "model" | "name">,
  context: HubManagedContext = EMPTY_HUB_CONTEXT,
): boolean {
  if (device.headsetId || device.kind.toLowerCase() === "headset") return true;
  if (device.pointerId || (device.kind.toLowerCase() === "mouse" && /\bMX\s/i.test(device.model))) return true;
  for (const candidate of [device.model, device.name]) {
    const norm = pointerModel(candidate);
    if (norm && context.models.has(norm)) return true;
  }
  return false;
}

function sidebarModels(device: Pick<SidebarDevice, "name" | "profileDeviceName">): string[] {
  const out: string[] = [];
  for (const candidate of [device.profileDeviceName, device.name]) {
    if (!candidate) continue;
    const norm = pointerModel(candidate);
    if (norm && !out.includes(norm)) out.push(norm);
  }
  return out;
}

function isSidebarOnline(
  device: SidebarDevice,
  activeOpenMouse: { status: MouseStatus | null; keyboard: KeyboardView | null },
): boolean {
  if (device.selected && (activeOpenMouse.status !== null || activeOpenMouse.keyboard !== null)) return true;
  return !/\bnot connected\b|не подключ/i.test(device.detail);
}

export interface MergedHubCards {
  devices: UnifiedWirelessDevice[];
  openMouseByKey: ReadonlyMap<string, number>;
}

/**
 * Merges authorized OpenMouse WebHID/Bridge devices onto the Hub Home device list.
 * Hub-managed devices (HID++ MX mice and HeadsetControl headsets) stay on their
 * native Hub panels and never receive an OpenMouse configurator mapping.
 */
export function mergeHubCards(
  hubDevices: readonly UnifiedWirelessDevice[],
  sidebarDevices: readonly SidebarDevice[],
  context: HubManagedContext,
  activeOpenMouse: { status: MouseStatus | null; keyboard: KeyboardView | null } = { status: null, keyboard: null },
): MergedHubCards {
  const devices = hubDevices.map((device) => ({ ...device }));
  const openMouseByKey = new Map<string, number>();
  const matchedHubIndices = new Set<number>();

  for (const sidebar of sidebarDevices) {
    if (isHubManagedSidebarDevice(sidebar, context)) continue;

    const models = sidebarModels(sidebar);
    const matchIndex = devices.findIndex((existing, index) => {
      if (matchedHubIndices.has(index)) return false;
      if (isHubManagedHubDevice(existing, context)) return false;
      const existingKind = existing.kind.toLowerCase();
      if (existingKind !== "other" && existingKind !== sidebar.kind) return false;
      const existingModels = [pointerModel(existing.model), pointerModel(existing.name)].filter(Boolean);
      return models.some((norm) => existingModels.includes(norm));
    });

    if (matchIndex >= 0) {
      const existing = devices[matchIndex]!;
      matchedHubIndices.add(matchIndex);
      openMouseByKey.set(existing.key, sidebar.index);
      if (existing.kind.toLowerCase() === "other") {
        existing.kind = sidebar.kind;
      }
      if (sidebar.selected && activeOpenMouse.status) {
        if (existing.percent === null && activeOpenMouse.status.batteryPercent !== null) {
          existing.percent = activeOpenMouse.status.batteryPercent;
          existing.charging = activeOpenMouse.status.batteryState === "Charging";
        }
        if (!existing.via) {
          existing.via = activeOpenMouse.status.connectionDetail || activeOpenMouse.status.connectionType || "";
        }
      }
      continue;
    }

    const key = `openmouse:${sidebar.index}:${sidebar.vendorId}:${sidebar.productId}:${sidebar.name}`;
    const via = sidebar.selected && activeOpenMouse.status
      ? activeOpenMouse.status.connectionDetail || activeOpenMouse.status.connectionType || (sidebar.transport === "bridge" ? "Bridge" : "WebHID")
      : sidebar.transport === "bridge"
        ? "Bridge"
        : "WebHID";
    const card: UnifiedWirelessDevice = {
      key,
      model: sidebar.profileDeviceName ?? sidebar.name,
      name: sidebar.name,
      kind: sidebar.kind,
      via,
      percent: sidebar.selected && activeOpenMouse.status?.batteryPercent != null
        ? activeOpenMouse.status.batteryPercent
        : null,
      charging: sidebar.selected && activeOpenMouse.status?.batteryState === "Charging",
      asleep: false,
      connected: isSidebarOnline(sidebar, activeOpenMouse),
      timeToEmptyMin: null,
      headsetId: null,
    };
    devices.push(card);
    openMouseByKey.set(key, sidebar.index);
  }

  return { devices, openMouseByKey };
}

/** Loads Hub-managed device identities when running inside the Tauri Hub shell. */
export function useHubManagedContext(): HubManagedContext {
  const tauri = isTauriRuntime();
  const [context, setContext] = useState<HubManagedContext>(() => ({
    tauri,
    models: new Set(),
    vidPids: new Set(),
  }));

  useEffect(() => {
    if (!tauri) return;
    let alive = true;
    void Promise.all([
      getHubSnapshot().catch(() => null),
      scanHidppMice().catch(() => []),
    ]).then(([snapshot, pointers]) => {
      if (!alive) return;
      setContext(buildHubManagedContext(true, snapshot, pointers));
    });
    return () => {
      alive = false;
    };
  }, [tauri]);

  return context;
}
