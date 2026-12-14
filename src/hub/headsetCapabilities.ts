export type HeadsetCapabilityMode = "setting" | "status" | "unavailable";

export interface HeadsetCapability {
  id: string;
  label: [string, string];
  mode: HeadsetCapabilityMode;
}

type HeadsetCapabilitySpec = Omit<HeadsetCapability, "id">;

/**
 * Typed inventory of every `CAP_*` capability emitted by the native Rust headset
 * drivers (`logitech`, `steelseries`, `corsair_hyperx`, `other_brands`).
 *
 * `mode` reflects actual end-to-end support across `HeadsetSettingRequest`,
 * Rust drivers, and `HeadsetPanel`:
 * - `"setting"`: writable natively end-to-end in `HeadsetSettingRequest`, drivers, and `HeadsetPanel`.
 * - `"status"`: read by Rust drivers into `HeadsetDevice` and displayed read-only.
 * - `"unavailable"`: declared in driver tables / `cap_label` only (no end-to-end write or readback).
 */
export const HEADSET_CAPABILITY_INVENTORY: Readonly<Record<string, HeadsetCapabilitySpec>> = {
  // Writable end-to-end
  CAP_SIDETONE: {
    label: ["Sidetone", "Сайдтон"],
    mode: "setting",
  },
  CAP_INACTIVE_TIME: {
    label: ["Inactivity power-off", "Отключение при простое"],
    mode: "setting",
  },
  CAP_LIGHTS: {
    label: ["Lights", "Подсветка"],
    mode: "setting",
  },
  CAP_VOICE_PROMPTS: {
    label: ["Voice prompts", "Голосовые подсказки"],
    mode: "setting",
  },
  CAP_EQUALIZER_PRESET: {
    label: ["Equalizer preset", "Пресет эквалайзера"],
    mode: "setting",
  },
  CAP_EQUALIZER: {
    label: ["Equalizer", "Эквалайзер"],
    mode: "setting",
  },

  // Read-only status exposed on HeadsetDevice / HeadsetControls and rendered in UI
  CAP_BATTERY_STATUS: {
    label: ["Battery status", "Статус батареи"],
    mode: "status",
  },
  CAP_CHATMIX_STATUS: {
    label: ["ChatMix balance", "Баланс ChatMix"],
    mode: "status",
  },
  CAP_SIDETONE_STATUS: {
    label: ["Sidetone status", "Статус сайдтона"],
    mode: "status",
  },
  CAP_MICROPHONE_MUTE_STATUS: {
    label: ["Mic mute status", "Статус отключения микрофона"],
    mode: "status",
  },
  CAP_MICROPHONE_ATTACHMENT_STATUS: {
    label: ["Mic attachment status", "Статус подключения микрофона"],
    mode: "status",
  },

  // Writable end-to-end
  CAP_ROTATE_TO_MUTE: {
    label: ["Rotate to mute", "Поворот для отключения микрофона"],
    mode: "setting",
  },
  CAP_PARAMETRIC_EQUALIZER: {
    label: ["Parametric equalizer", "Параметрический эквалайзер"],
    mode: "setting",
  },
  CAP_MICROPHONE_MUTE_LED_BRIGHTNESS: {
    label: ["Mic mute LED brightness", "Яркость индикатора микрофона"],
    mode: "setting",
  },
  CAP_MICROPHONE_VOLUME: {
    label: ["Hardware mic gain", "Аппаратная громкость микрофона"],
    mode: "setting",
  },
  CAP_VOLUME_LIMITER: {
    label: ["Volume limiter", "Ограничитель громкости"],
    mode: "setting",
  },
  CAP_BT_WHEN_POWERED_ON: {
    label: ["Bluetooth on power-on", "Bluetooth при включении"],
    mode: "setting",
  },
  CAP_BT_CALL_VOLUME: {
    label: ["Bluetooth call volume", "Громкость звонка по Bluetooth"],
    mode: "setting",
  },
  CAP_NOISE_FILTER: {
    label: ["Mic noise filter", "Шумоподавление микрофона"],
    mode: "setting",
  },
  CAP_HEADSET_VOLUME: {
    label: ["Headset hardware volume", "Аппаратная громкость гарнитуры"],
    mode: "setting",
  },
  CAP_NOTIFICATION_SOUND: {
    label: ["Notification sound", "Звуки уведомлений"],
    mode: "setting",
  },
  CAP_LIGHT_COLOR: {
    label: ["Light color", "Цвет подсветки"],
    mode: "setting",
  },
  CAP_ANC: {
    label: ["Active noise cancellation", "Активное шумоподавление (ANC)"],
    mode: "setting",
  },
  CAP_ANC_STARTUP_MODE: {
    label: ["ANC startup mode", "Режим ANC при включении"],
    mode: "setting",
  },
  CAP_ANC_BUTTON_MODES: {
    label: ["ANC button modes", "Режим кнопки ANC"],
    mode: "setting",
  },
};

export interface HeadsetUiControlSpec {
  id: string;
  kind: "setting" | "status";
  readable: boolean;
}

const CAPABILITY_TO_READABLE_MAP: Readonly<Record<string, string>> = {
  CAP_SIDETONE: "CAP_SIDETONE",
  CAP_INACTIVE_TIME: "CAP_INACTIVE_TIME",
  CAP_LIGHTS: "CAP_LIGHTS",
  CAP_LIGHT_COLOR: "CAP_LIGHT_COLOR",
  CAP_VOICE_PROMPTS: "CAP_VOICE_PROMPTS",
  CAP_EQUALIZER_PRESET: "CAP_EQUALIZER_PRESET",
  CAP_EQUALIZER: "CAP_EQUALIZER",
  CAP_MICROPHONE_VOLUME: "CAP_MICROPHONE_VOLUME",
  CAP_VOLUME_LIMITER: "CAP_VOLUME_LIMITER",
  CAP_NOISE_FILTER: "CAP_NOISE_FILTER",
  CAP_HEADSET_VOLUME: "CAP_HEADSET_VOLUME",
  CAP_ANC: "CAP_ANC",
};

const ALWAYS_READABLE_STATUS_CAPS = new Set([
  "CAP_BATTERY_STATUS",
  "CAP_CHATMIX_STATUS",
  "CAP_SIDETONE_STATUS",
  "CAP_MICROPHONE_MUTE_STATUS",
  "CAP_MICROPHONE_ATTACHMENT_STATUS",
]);

/**
 * Pure mapping from device capabilities + live `readableCaps` to the UI controls
 * that `HeadsetPanel` should render and whether each control supports live read-back.
 */
export function resolveHeadsetUiControls(
  caps: readonly string[],
  readableCaps: readonly string[] = [],
  options: { bandCount?: number; presetCount?: number } = {},
): HeadsetUiControlSpec[] {
  const readable = new Set(readableCaps);
  const out: HeadsetUiControlSpec[] = [];
  for (const cap of headsetCapabilities(caps)) {
    if (cap.id === "CAP_EQUALIZER" && options.bandCount === 0) continue;
    if (cap.id === "CAP_EQUALIZER_PRESET" && options.presetCount === 0) continue;
    if (cap.mode === "unavailable") continue;
    const isReadable =
      cap.mode === "status"
        ? ALWAYS_READABLE_STATUS_CAPS.has(cap.id)
        : readable.has(CAPABILITY_TO_READABLE_MAP[cap.id] ?? "");
    out.push({
      id: cap.id,
      kind: cap.mode,
      readable: isReadable,
    });
  }
  return out;
}

function formatUnknownLabel(id: string): [string, string] {
  const words = id
    .replace(/^CAP_/, "")
    .split(/[_\s-]+/)
    .filter(Boolean)
    .map((part) => part.toLowerCase());
  if (words.length === 0) {
    return [id, id];
  }
  const phrase = words.join(" ");
  const en = phrase.charAt(0).toUpperCase() + phrase.slice(1);
  return [en, `Функция: ${en}`];
}

export function headsetCapabilities(
  caps: readonly string[],
): Array<{ id: string; label: [string, string]; mode: "setting" | "status" | "unavailable" }> {
  const result: HeadsetCapability[] = [];
  const seen = new Set<string>();

  for (const raw of caps) {
    const id = raw.trim();
    if (!id || seen.has(id)) {
      continue;
    }
    seen.add(id);

    const known = Object.prototype.hasOwnProperty.call(HEADSET_CAPABILITY_INVENTORY, id)
      ? HEADSET_CAPABILITY_INVENTORY[id]
      : undefined;

    if (known) {
      result.push({
        id,
        label: [known.label[0], known.label[1]],
        mode: known.mode,
      });
    } else {
      result.push({
        id,
        label: formatUnknownLabel(id),
        mode: "unavailable",
      });
    }
  }

  return result;
}
