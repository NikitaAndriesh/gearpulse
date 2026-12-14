import { useCallback, useEffect, useRef, useState } from "react";
import { errorMessage } from "../hub/api";
import { createDiscovery } from "../hub/discovery";
import { scanGamepads } from "./api";
import type { GamepadInfo } from "./types";

const discover = createDiscovery(scanGamepads);

export interface GamepadState {
  gamepads: GamepadInfo[] | null;
  loading: boolean;
  error: string | null;
  refresh: () => void;
  updated: (device: GamepadInfo) => void;
  reloaded: (list: GamepadInfo[]) => void;
}

export function useGamepads(snapshotTime: number): GamepadState {
  const [gamepads, setGamepads] = useState<GamepadInfo[] | null>(null);
  const [loading, setLoading] = useState(true);
  const [error, setError] = useState<string | null>(null);
  const version = useRef(0);
  const last = useRef(0);

  const refresh = useCallback(() => {
    last.current = Date.now();
    const id = ++version.current;
    setLoading(true);
    void discover()
      .then((devices) => {
        if (id !== version.current) return;
        setGamepads(devices);
        setError(null);
      })
      .catch((e: unknown) => {
        if (id !== version.current) return;
        setGamepads([]);
        setError(errorMessage(e));
      })
      .finally(() => {
        if (id === version.current) setLoading(false);
      });
  }, []);

  useEffect(() => {
    if (!last.current || Date.now() - last.current >= 30000) refresh();
  }, [refresh, snapshotTime]);

  const updated = useCallback((device: GamepadInfo) => {
    ++version.current;
    setLoading(false);
    setGamepads((current) => {
      if (!current) return [device];
      const exists = current.some((entry) => entry.id === device.id);
      return exists
        ? current.map((entry) => (entry.id === device.id ? device : entry))
        : [...current, device];
    });
  }, []);

  const reloaded = useCallback((list: GamepadInfo[]) => {
    ++version.current;
    setLoading(false);
    setGamepads(list);
  }, []);

  return { gamepads, loading, error, refresh, updated, reloaded };
}
