import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import type { SidebarDevice } from "../../device/types";
import { getDeviceDb } from "../../hub/api";
import type { UnifiedWirelessDevice } from "../../hub/types";
import { listRawKeyboards } from "./api";
import { groupKeyboards, hardwareId, mergeKeyboardCards, type KeyboardGroup } from "./keyboards";

export function useKeyboardCards(
  cards: readonly UnifiedWirelessDevice[],
  sidebar: readonly SidebarDevice[],
  openMouseByKey: ReadonlyMap<string, number>,
): {
  devices: UnifiedWirelessDevice[];
  groups: KeyboardGroup[];
  sources: Map<string, KeyboardGroup>;
  vendorIds: Map<string, string>;
  refresh: () => void;
  error: string | null;
} {
  const [groups, setGroups] = useState<KeyboardGroup[]>([]);
  const [error, setError] = useState<string | null>(null);
  const [revision, setRevision] = useState(0);
  const refresh = useCallback(() => setRevision(n => n + 1), []);
  // Rescan when the hub's device set changes: at startup the first scan can run before Windows lists
  // every keyboard, and a keyboard plugged in later should show up without a window refocus.
  const cardKeys = cards.map(card => card.key).join("|");
  // Startup changes the card set several times; keep every finished scan unless a newer one already landed,
  // and show raw names first so the card does not wait for the model database.
  const applied = useRef(0);
  const started = useRef(0);
  useEffect(() => {
    const id = ++started.current;
    const apply = (groups: KeyboardGroup[]): void => {
      if (id < applied.current) return;
      applied.current = id;
      setGroups(groups);
      setError(null);
    };
    const raw = listRawKeyboards();
    void raw.then(list => apply(groupKeyboards(list))).catch((err: unknown) => {
      if (id >= applied.current) setError(String(err));
    });
    void Promise.all([raw, getDeviceDb()]).then(([list, db]) => {
      const models = new Map(db.devices?.filter(d => d.kind === "keyboard")
        .map(d => [hardwareId(Number(d.vid), Number(d.pid)), d.name]));
      apply(groupKeyboards(list.map(d => ({...d, name: models.get(d.vidPid ?? "") ?? d.name}))));
    }).catch(() => {});
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, [revision, refresh, cardKeys]);

  return useMemo(() => {
    const vendorIds = new Map<string,string>();
    for (const [key,index] of openMouseByKey) {
      const device = sidebar.find(d => d.index === index && d.kind === "keyboard");
      if (device) vendorIds.set(key, hardwareId(device.vendorId, device.productId));
    }
    return { ...mergeKeyboardCards(cards, groups, vendorIds), groups, vendorIds, refresh, error };
  }, [cards, groups, sidebar, openMouseByKey, refresh, error]);
}
