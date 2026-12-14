import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage, scanHidppMice } from "./api";
import { createDiscovery } from "./discovery";
import type { HidppMouseInfo } from "./types";

const discover = createDiscovery(scanHidppMice);

export interface PointerState {
  mice: HidppMouseInfo[] | null;
  loading: boolean;
  error: string | null;
  refresh: () => void;
  updated: (device: HidppMouseInfo) => void;
}

export function usePointers(snapshotTime: number): PointerState {
  const [mice, setMice] = useState<HidppMouseInfo[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const version = useRef(0);
  const last = useRef(0);
  const refresh = useCallback(() => {
    last.current = Date.now();
    const id = ++version.current;
    setLoading(true);
    void discover().then(devices => {
      if (id !== version.current) return;
      setMice(devices);
      setError(null);
    }).catch((e: unknown) => {
      if (id !== version.current) return;
      setMice([]);
      setError(errorMessage(e));
    }).finally(() => {
      if (id === version.current) setLoading(false);
    });
  }, []);
  useEffect(() => {
    if (!last.current || Date.now() - last.current >= 30000) refresh();
  }, [refresh, snapshotTime]);
  const updated = useCallback((device: HidppMouseInfo) => {
    ++version.current;
    setLoading(false);
    setMice(current => current?.map(entry => entry.id === device.id ? device : entry) ?? [device]);
  }, []);
  return { mice, loading, error, refresh, updated };
}
