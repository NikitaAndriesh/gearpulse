import type { HidppMouseInfo, UnifiedWirelessDevice } from "./types";

export function createDiscovery<T>(load: () => Promise<T>): () => Promise<T> {
  let pending: Promise<T> | undefined;
  return () => pending ??= load().finally(() => { pending = undefined; });
}

export function pointerModel(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]/g, "").replace(/^logitech/, "").replace(/(forbusiness|formac)$/, "");
}

type Pointer = Pick<HidppMouseInfo, "name" | "id" | "connection">;

/** Default name the Rust battery poller gives a receiver slot whose name it could not read. */
const UNNAMED_RECEIVER_DEVICE = "Logitech wireless device";

function receiverSlot(key: string, pattern: RegExp): string | null {
  const match = pattern.exec(key);
  return match?.[1] && match[2] ? `${match[1].toUpperCase()}:${Number(match[2])}` : null;
}

// HID++ can be ready before Windows has read the battery inventory. Preserve
// the battery key (history and aliases) as soon as both reports are available.
export function mergePointers(devices: UnifiedWirelessDevice[], pointers: Pointer[]): UnifiedWirelessDevice[] {
  const result = [...devices];
  const matched = new Set<number>();
  for (const pointer of pointers) {
    let index = devices.findIndex((d, i) => !matched.has(i) && d.kind === "mouse"
      && pointerModel(d.model) === pointerModel(pointer.name));
    // The battery poller can miss the name on a busy receiver; the same receiver PID + slot is the same mouse.
    const slot = receiverSlot(pointer.id, /^hidpp:([0-9a-f]{4}):(\d+)$/i);
    if (index < 0 && slot) {
      index = devices.findIndex((d, i) => !matched.has(i)
        && receiverSlot(d.key, /^logi:([0-9a-f]{4})[^:]*:(\d+)$/i) === slot);
    }
    const existing = devices[index];
    if (existing) {
      matched.add(index);
      const unnamed = existing.name === UNNAMED_RECEIVER_DEVICE;
      result[index] = {
        ...existing, via: pointer.connection || existing.via,
        connected: true, asleep: false, pointerId: pointer.id, kind: "mouse",
        ...(unnamed ? {name: pointer.name, model: pointer.name} : {}),
      };
    } else {
      result.push({
        key:pointer.id, pointerId:pointer.id, name:pointer.name, model:pointer.name, kind:"mouse",
        via:pointer.connection, connected:true, asleep:false, percent:null,
        charging:false, headsetId:null, timeToEmptyMin:null,
      });
    }
  }
  return result;
}

type HeadsetIdentity = Pick<UnifiedWirelessDevice, "key" | "headsetId">;

// The battery key survives a temporary loss of the control interface. A null
// control ID is never an identity, even when only one other headset is online.
export function resolveHeadset<T extends HeadsetIdentity>(
  devices: readonly T[],
  selected: HeadsetIdentity,
): T | undefined {
  return devices.find(d => d.key === selected.key)
    ?? devices.find(d => selected.headsetId !== null && d.headsetId === selected.headsetId);
}
