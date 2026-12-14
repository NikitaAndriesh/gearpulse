import type { UnifiedWirelessDevice } from "../hub/types.ts";
import type {
  GamepadInfo,
  StickCurvePreset,
  StickPreviewSettings,
} from "./types.ts";

function normalizeName(s: string): string {
  return s.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/**
 * Merge detected native gamepads into `UnifiedWirelessDevice[]` while deduplicating
 * against existing `controllers_bt` and `bluetooth_win` battery cards.
 */
export function mergeGamepads(
  devices: readonly UnifiedWirelessDevice[],
  gamepads: readonly GamepadInfo[],
): UnifiedWirelessDevice[] {
  const result = devices.map((d) => ({ ...d }));
  const matchedIndices = new Set<number>();

  for (const gp of gamepads) {
    let idx = -1;
    if (gp.batteryKey) {
      idx = result.findIndex((d, i) => !matchedIndices.has(i) && d.key === gp.batteryKey);
    }
    if (idx < 0 && gp.containerId) {
      const btKey = `bt:${gp.containerId}`.toLowerCase();
      idx = result.findIndex(
        (d, i) => !matchedIndices.has(i) && d.key.toLowerCase() === btKey,
      );
    }
    if (idx < 0) {
      const normGp = normalizeName(gp.detectedModel || gp.name);
      if (normGp.length >= 4) {
        idx = result.findIndex((d, i) => {
          if (matchedIndices.has(i) || d.kind.toLowerCase() !== "controller") return false;
          const normD = normalizeName(d.model || d.name);
          return (
            normD === normGp ||
            (normD.length >= 6 && (normD.includes(normGp) || normGp.includes(normD)))
          );
        });
      }
    }

    if (idx >= 0) {
      matchedIndices.add(idx);
      const existing = result[idx]!;
      result[idx] = {
        ...existing,
        gamepadId: gp.id,
        gamepad: gp,
        kind: "controller",
        name: gp.modelOverride ? gp.name : existing.name,
        model: gp.name,
        via: gp.via || existing.via,
        connected: gp.connected,
        percent: existing.percent ?? gp.batteryPercent,
        charging: existing.charging || gp.charging,
      };
    } else {
      result.push({
        key: gp.batteryKey ?? gp.id,
        gamepadId: gp.id,
        gamepad: gp,
        model: gp.name,
        name: gp.name,
        kind: "controller",
        via: gp.via,
        percent: gp.batteryPercent,
        charging: gp.charging,
        asleep: false,
        connected: gp.connected,
        timeToEmptyMin: null,
        headsetId: null,
      });
    }
  }

  return result;
}

export function applyStickCurve(
  raw: [number, number],
  settings: StickPreviewSettings,
): [number, number] {
  const inner = Math.min(0.45, Math.max(0, settings.innerDeadzone));
  const outer = Math.min(1, Math.max(inner + 0.1, settings.outerDeadzone));

  const shape = (mag: number): number => {
    if (mag <= inner) return 0;
    const norm = Math.min(1, (mag - inner) / (outer - inner));
    switch (settings.curve) {
      case "instant":
        return Math.pow(norm, 0.65);
      case "aggressive":
        return Math.pow(norm, 0.8);
      case "smooth":
        return Math.pow(norm, 1.55);
      case "delayed":
        return Math.pow(norm, 2.2);
      case "linear":
      default:
        return norm;
    }
  };

  if (settings.radialDeadzone) {
    const mag = Math.hypot(raw[0], raw[1]);
    if (mag < 1e-6 || mag <= inner) return [0, 0];
    const scaled = shape(mag);
    return [(raw[0] / mag) * scaled, (raw[1] / mag) * scaled];
  }

  const shapeAxis = (v: number): number => {
    const s = shape(Math.abs(v));
    return v < 0 ? -s : s;
  };
  return [shapeAxis(raw[0]), shapeAxis(raw[1])];
}

export function curvePresetExponent(preset: StickCurvePreset): number {
  switch (preset) {
    case "instant":
      return 0.65;
    case "aggressive":
      return 0.8;
    case "smooth":
      return 1.55;
    case "delayed":
      return 2.2;
    case "linear":
    default:
      return 1.0;
  }
}
