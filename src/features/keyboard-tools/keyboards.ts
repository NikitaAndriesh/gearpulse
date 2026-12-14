import type { UnifiedWirelessDevice } from "../../hub/types.ts";
import type { RawKeyboardInfo } from "./types.ts";

export interface KeyboardGroup {
  id: string;
  name: string;
  vidPid: string | null;
  transport: string;
  interfaces: RawKeyboardInfo[];
}

export function hardwareId(vid: number, pid: number): string {
  return [vid, pid].map(n => n.toString(16).padStart(4, "0")).join(":").toUpperCase();
}

function physicalId(device: RawKeyboardInfo): string {
  const container = device.containerId?.trim().toUpperCase();
  if (container && !/^\{?0{8}-0000-0000-(?:0000-0{12}|FFFF-FFFFFFFFFFFF)\}?$/.test(container)) {
    return container;
  }
  // Without a container, coalesce only collections that share a PnP instance.
  const path = device.interfacePath.toUpperCase();
  const sibling = path.match(/^(.*)&COL[0-9A-F]+#([^#]+)&[0-9A-F]{4}#/);
  return sibling ? sibling[1] + "#" + sibling[2] : path || device.handle;
}

/**
 * Raw Input also lists keyboards that are not a keyboard the user owns: the system's virtual
 * "Microsoft Keyboard RID" aggregate, and Logitech receivers whose devices already have a
 * HID++ card (mouse, headset, Logitech keyboards).
 */
export function isPhysicalKeyboard(device: RawKeyboardInfo): boolean {
  const path = device.interfacePath.toUpperCase();
  if (!device.vidPid && !/^\\\\\?\\(HID|ACPI)#/.test(path)) return false;
  return !(device.vid === 0x046d && /receiver/i.test(device.name));
}

// Windows' driver names say nothing about the keyboard itself.
const GENERIC_NAMES = /^(HID Keyboard Device|Standard Keyboard|HID-совместимая клавиатура|Клавиатура HID)$/i;

export function groupKeyboards(raw: readonly RawKeyboardInfo[]): KeyboardGroup[] {
  const groups = new Map<string, KeyboardGroup>();
  for (const device of raw) {
    if (!isPhysicalKeyboard(device)) continue;
    const vidPid = device.vidPid?.toUpperCase() ?? null;
    const id = (vidPid ?? device.transport) + "/" + physicalId(device);
    const trimmed = device.name.trim();
    const name = !trimmed || GENERIC_NAMES.test(trimmed) ? "USB Keyboard" : trimmed;
    const group = groups.get(id) ?? { id, name, vidPid, transport: device.transport, interfaces: [] as RawKeyboardInfo[] };
    if (!group.interfaces.some(item => item.handle === device.handle)) group.interfaces.push(device);
    groups.set(id, group);
  }
  const list = [...groups.values()].sort((a,b) => a.id.localeCompare(b.id));
  return list.map(group => {
    const same = list.filter(item => item.name === group.name && item.vidPid === group.vidPid);
    const name = same.length > 1 ? group.name + " #" + (same.indexOf(group) + 1) : group.name;
    return { ...group, name };
  });
}

export function acceptsSource(source: KeyboardGroup | undefined, handle: string): boolean {
  return source?.interfaces.some(item => item.handle === handle) ?? false;
}

export function mergeKeyboardCards(
  existing: readonly UnifiedWirelessDevice[],
  groups: readonly KeyboardGroup[],
  vendorIds: ReadonlyMap<string, string>,
): { devices: UnifiedWirelessDevice[]; sources: Map<string, KeyboardGroup> } {
  const devices = [...existing];
  const sources = new Map<string, KeyboardGroup>();
  const remaining = new Set(groups);
  const keyboards = existing.filter(d => d.kind.toLowerCase() === "keyboard");
  // Reserve driver matches first, even if several keyboards have the same product string.
  for (const card of keyboards) {
    const vidPid = vendorIds.get(card.key);
    if (!vidPid) continue;
    const group = [...remaining].find(item => item.vidPid === vidPid);
    if (group) {
      remaining.delete(group);
      sources.set(card.key, group);
    }
  }
  for (const group of remaining) {
    const match = keyboards.find(card => !sources.has(card.key) && !vendorIds.has(card.key) &&
      group.interfaces.some(item => [card.model, card.name].some(name => name.toLowerCase() === item.name.toLowerCase())));
    const key = match?.key ?? "raw-keyboard:" + group.id;
    sources.set(key, group);
    if (!match) devices.push({
      key, kind: "keyboard", model: group.name, name: group.name,
      via: group.vidPid ?? group.transport, connected: true, percent: null,
      charging: false, asleep: false, timeToEmptyMin: null, headsetId: null,
    });
  }
  return { devices, sources };
}
