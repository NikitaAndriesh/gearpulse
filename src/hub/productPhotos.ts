import resources from "./catalogPhotos.json" with { type: "json" };
import { deviceLayout } from "./deviceLayouts.ts";
import { localProductPhoto } from "./localProductPhotos.ts";
import { headsetPhoto } from "./headsetPhotos.ts";
import type { UnifiedWirelessDevice } from "./types";

type Product = Pick<UnifiedWirelessDevice, "model" | "headsetId" | "kind">;
const normalize = (s: string): string => s.toLowerCase().replace(/[ _-]+/g, "");
const catalog = new Map(Object.entries(resources).map(([model, file]) => [normalize(model), file]));

export function productPhoto(device: Product): string | undefined {
  const layout = deviceLayout(device);
  if (layout) return layout.photo + ".png";
  if (device.kind === "headset" || device.headsetId) return headsetPhoto(device.model, device.headsetId);
  const exact = catalog.get(normalize(device.model));
  if (exact) return exact;
  return localProductPhoto(device.model);
}

// User artwork stays in the WebView profile and never changes the hardware identity.
export function photoKey(device: Product): string {
  return device.kind + ":" + normalize(device.model || device.headsetId || "");
}

let database: Promise<IDBDatabase> | undefined;
export async function customPhoto(key: string, file?: File | null): Promise<Blob | undefined> {
  database ??= new Promise<IDBDatabase>((resolve, reject) => {
    const open = indexedDB.open("gearpulse-artwork", 1);
    open.onupgradeneeded = () => open.result.createObjectStore("photos");
    open.onerror = () => reject(open.error);
    open.onsuccess = () => resolve(open.result);
  });
  const db = await database;
  return new Promise((resolve, reject) => {
    const tx = db.transaction("photos", file === undefined ? "readonly" : "readwrite");
    const store = tx.objectStore("photos");
    if (file === null) store.delete(key);
    else if (file) store.put(file, key);
    const request = store.get(key);
    tx.oncomplete = () => resolve(request.result instanceof Blob ? request.result : undefined);
    tx.onabort = () => reject(tx.error);
  });
}
