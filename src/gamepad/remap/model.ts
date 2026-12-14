import type {
  GamepadRemapConfig,
  GyroMode,
  LogicalButton,
  RemapDriversStatus,
  RemapProfile,
  StickCurve,
  StickSettings,
} from "./types.ts";

export const ALL_LOGICAL_BUTTONS: readonly LogicalButton[] = [
  "south",
  "east",
  "west",
  "north",
  "l1",
  "r1",
  "l2Click",
  "r2Click",
  "select",
  "start",
  "l3",
  "r3",
  "home",
  "dpadUp",
  "dpadDown",
  "dpadLeft",
  "dpadRight",
  "paddle1",
  "paddle2",
  "paddle3",
  "paddle4",
  "fnLeft",
  "fnRight",
  "touchpadClick",
  "micMute",
];

export const ALL_STICK_CURVES: readonly StickCurve[] = [
  "linear",
  "instant",
  "aggressive",
  "smooth",
  "delayed",
  "custom",
];

export const ALL_GYRO_MODES: readonly GyroMode[] = ["off", "rightStick", "leftStick", "mouse"];

export function createDefaultStickSettings(): StickSettings {
  return {
    innerDeadzone: 0.08,
    outerDeadzone: 0.98,
    antiDeadzone: 0.0,
    shape: "radial",
    curve: "linear",
    curveGamma: 1.0,
    invertY: false,
  };
}

export function createDefaultConfig(): GamepadRemapConfig {
  return {
    enabled: false,
    startOnLaunch: false,
    activeProfileId: "ps-to-xinput",
    sourceDeviceId: null,
    useHidhide: true,
    cloakInstanceIds: [],
    profiles: [
      {
        id: "ps-to-xinput",
        name: "PS -> Xbox 360 (XInput)",
        target: "xbox360Wired",
        buttonMappings: [
          { from: "touchpadClick", to: "select" },
          { from: "paddle1", to: "south" },
          { from: "paddle2", to: "east" },
        ],
        leftStick: createDefaultStickSettings(),
        rightStick: createDefaultStickSettings(),
        leftTrigger: { deadzone: 0.03, maxThreshold: 0.98, hairTrigger: false },
        rightTrigger: { deadzone: 0.03, maxThreshold: 0.98, hairTrigger: false },
        gyro: {
          mode: "off",
          sensitivity: 2.0,
          deadzoneDegS: 2.5,
          invertX: false,
          invertY: false,
          activationButton: "l2Click",
        },
        pollRateHz: 250,
      },
    ],
  };
}

export function evalStickCurve(norm: number, curve: StickCurve, gamma: number): number {
  const t = Math.min(1, Math.max(0, norm));
  switch (curve) {
    case "linear":
      return t;
    case "instant":
      return Math.pow(t, 0.45);
    case "aggressive":
      return Math.pow(t, 0.7);
    case "smooth":
      return t * t * (3 - 2 * t);
    case "delayed":
      return Math.pow(t, 1.85);
    case "custom":
      return Math.pow(t, Math.min(4, Math.max(0.2, Number.isFinite(gamma) ? gamma : 1)));
  }
}

export function sampleStickResponseCurve(
  stick: StickSettings,
  steps: number = 24,
): Array<{ x: number; y: number }> {
  const count = Math.max(4, steps);
  const points: Array<{ x: number; y: number }> = [];
  const span = Math.max(0.05, stick.outerDeadzone - stick.innerDeadzone);
  for (let i = 0; i <= count; i++) {
    const raw = i / count;
    if (raw <= stick.innerDeadzone) {
      points.push({ x: raw, y: 0 });
      continue;
    }
    const norm = Math.min(1, Math.max(0, (raw - stick.innerDeadzone) / span));
    const shaped = evalStickCurve(norm, stick.curve, stick.curveGamma);
    const out =
      shaped > 0 ? Math.min(1, stick.antiDeadzone + shaped * (1 - stick.antiDeadzone)) : 0;
    points.push({ x: raw, y: out });
  }
  return points;
}

export function toggleCloakInstance(
  config: GamepadRemapConfig,
  instanceId: string,
): GamepadRemapConfig {
  const normalized = instanceId.trim().toUpperCase();
  if (!normalized) return config;
  const exists = config.cloakInstanceIds.some((id) => id.toUpperCase() === normalized);
  return {
    ...config,
    cloakInstanceIds: exists
      ? config.cloakInstanceIds.filter((id) => id.toUpperCase() !== normalized)
      : [...config.cloakInstanceIds, normalized].sort(),
  };
}

export function updateProfileInConfig(
  config: GamepadRemapConfig,
  profileId: string,
  updater: (profile: RemapProfile) => RemapProfile,
): GamepadRemapConfig {
  return {
    ...config,
    profiles: config.profiles.map((p) => (p.id === profileId ? updater(p) : p)),
  };
}

export function canEnableRemap(drivers: RemapDriversStatus | null): boolean {
  return drivers?.virtualBusReady === true;
}
