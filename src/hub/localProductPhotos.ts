import {
  deviceImageFilename,
  UNKNOWN_DEVICE_FILENAME,
  UNKNOWN_KEYBOARD_FILENAME,
} from "../shared/device-images.ts";

/**
 * Bundled, verified OpenMouse product renders in `public/devices/` for mice
 * and keyboards (no controllers exist in OpenMouse artwork). Excludes
 * placeholders, layout diagrams, headsets, and multi-angle diagram slices.
 */
const VERIFIED_LOCAL_PRODUCT_PHOTOS: ReadonlySet<string> = new Set([
  "asus-rog-harpe-ace-aim-lab.png",
  "atk-f1-v2-ultra-max.png",
  "attackshark-r2.png",
  "attackshark-r5-ultra.png",
  "crdrako-ko-one.png",
  "delux-m800-mini.png",
  "endgame-gear-el1.png",
  "endgame-gear-op1-8k.png",
  "endgame-gear-op1we.png",
  "endgame-gear-xm2-8k.png",
  "endgame-gear-xm2w.png",
  "finalmouse-slx.png",
  "finalmouse-ulx.png",
  "keychron-g6-he.png",
  "lamzu-maya-x.png",
  "logitech-g-pro-2.png",
  "logitech-g-pro.png",
  "logitech-g203.png",
  "logitech-g303.png",
  "logitech-g305.png",
  "logitech-g309.png",
  "logitech-g402.png",
  "logitech-g403.png",
  "logitech-g502-x-plus.png",
  "logitech-g502-x.png",
  "logitech-g502.png",
  "logitech-g703.png",
  "logitech-g903.png",
  "logitech-g915-x-tkl.png",
  "logitech-mx-anywhere-3.png",
  "logitech-mx-ergo-s.png",
  "logitech-mx-master-3s.png",
  "logitech-pro-x-superlight-2c.png",
  "logitech-pro-x2-superstrike.png",
  "logitech-pro-x3-superstrike.png",
  "ninjutso-sora-v2.png",
  "ninjutso-sora-v3.png",
  "ninjutso-ten.png",
  "pulsar-x2-v2.png",
  "razer-cobra.png",
  "razer-deathadder-v2-x-hyperspeed.png",
  "razer-deathadder-v2.png",
  "razer-deathadder-v3-hyperspeed.png",
  "razer-deathadder-v3.png",
  "razer-deathadder-v4-pro.png",
  "razer-orochi-v2.png",
  "razer-viper-mini.png",
  "razer-viper-v2-pro.png",
  "razer-viper-v3-hyperspeed.png",
  "razer-viper-v3-pro.png",
  "razer-viper-v4-pro.png",
  "razer-viper.png",
  "redragon-m991.png",
  "scyrox-v6.png",
  "scyrox-v8.png",
  "scyrox-v8s.png",
  "steelseries-aerox-3-wireless.png",
  "teevolution-terra-pro.png",
  "vgn-dragonfly-f2.png",
  "vxe-r1-se.png",
  "wallhack-k-001.png",
  "wlmouse-beast-g.png",
  "wlmouse-beast-max.png",
  "wlmouse-beast-x-v2.png",
  "wlmouse-sword-x.png",
  "xiaomi-mi-gaming-mouse.png",
  "zaunkoenig-m3k.png",
]);

const NON_TARGET_HARDWARE_RE =
  /\b(?:headset|headphones?|earbuds?|earcups?|microphone|arctis|cloud|void|virtuoso|centurion|astro|qcy|a20\s*x|a50\s*x|g522|g533|g535|g735|g935|g\s*pro\s*series|pro\s*x\s*(?:2|3)\s*lightspeed|g\s*pro\s*x\s*(?:wireless|2|3)|turbolink)\b/i;

const KEYBOARD_MODEL_RE =
  /\b(?:keyboard|tkl|60%|65%|75%|80%|96%|100%|ansi|iso|jis|huntsman|blackwidow|ornata|cynosa|deathstalker|apex\s*pro|azoth|falchion|strix\s*scope|mx\s*keys|pro\s*x\s*60|g515|g517|g713|g715|g316|k400|centerpiece)\b/i;

const STANDALONE_RECEIVER_RE = /\b(?:receiver|dongle)\b$/i;

function verified(filename: string): string | undefined {
  return VERIFIED_LOCAL_PRODUCT_PHOTOS.has(filename) ? filename : undefined;
}

function stripParentheticalNotes(model: string): string {
  return model.replace(/\([^)]*\)/g, " ").replace(/\s+/g, " ").trim();
}

/**
 * Resolve a mouse, keyboard, or controller model name to a bundled, verified
 * local OpenMouse product photo basename (with extension, no path), or
 * `undefined` when no reliable verified local match exists.
 */
export function localProductPhoto(model: string): string | undefined {
  if (typeof model !== "string") return undefined;
  const normalized = model.trim().replace(/\s+/g, " ");
  if (!normalized) return undefined;

  const baseName = stripParentheticalNotes(normalized);
  if (!baseName || STANDALONE_RECEIVER_RE.test(baseName)) return undefined;
  if (NON_TARGET_HARDWARE_RE.test(normalized)) return undefined;

  // Verified keyboard renders only; keep other keyboards from hitting mouse rules.
  if (/\bg915\s*x\b.*\btkl\b/i.test(baseName)) {
    return verified("logitech-g915-x-tkl.png");
  }
  if (/\bk-001\b/i.test(baseName)) {
    return verified("wallhack-k-001.png");
  }
  if (KEYBOARD_MODEL_RE.test(normalized)) return undefined;
  if (/\bkeychron\b/i.test(baseName) && !/\bkeychron\s*g6\s*he\b/i.test(baseName)) {
    return undefined;
  }

  // Verified local renders discovered beyond deviceImageFilename's explicit table.
  if (/\bdeathadder\s*v2\s*x\s*hyperspeed\b/i.test(baseName)) {
    return verified("razer-deathadder-v2-x-hyperspeed.png");
  }
  if (/\bwlmouse\b.*\bbeast\s*x\s*v2\b/i.test(baseName) || /^beast\s*x\s*v2$/i.test(baseName)) {
    return verified("wlmouse-beast-x-v2.png");
  }
  if (/\bendgame\s*gear\b.*\bel1\b/i.test(baseName) || /^el1$/i.test(baseName)) {
    return verified("endgame-gear-el1.png");
  }

  // Avoid obviously wrong variant matches inside deviceImageFilename.
  if (/\bredragon\b|\bm711\b/i.test(baseName) && /\bcobra\b/i.test(baseName)) {
    return undefined;
  }
  if (/\bpulsar\b/i.test(baseName)) {
    // Only the symmetrical X2 family shares the X2 V2 shell; Xlite/X3/Feinmann/X2A do not.
    if (
      !/\bpulsar\s+x2(?:\s+(?:v2|v3|wireless|wired|mini|medium|4k|8k|pro|es))*$/i.test(baseName)
    ) {
      return undefined;
    }
    return verified("pulsar-x2-v2.png");
  }
  if (/\bpro\s*x\s*wireless\b/i.test(baseName)) {
    // Original G Pro X Superlight reports as "PRO X Wireless" over HID++; reject headset/other prefixes.
    return /^(?:logitech\s+)?pro\s*x\s*wireless$/i.test(baseName)
      ? verified("logitech-pro-x-superlight-2c.png")
      : undefined;
  }
  if (/\bg\s*pro\b/i.test(baseName) && !/\bg\s*pro\s*2\b/i.test(baseName) && !/superlight|superstrike/i.test(baseName)) {
    if (/\bwireless\b|\bx\b/i.test(baseName)) return undefined;
  }

  const candidate = deviceImageFilename(baseName);
  if (candidate === UNKNOWN_DEVICE_FILENAME || candidate === UNKNOWN_KEYBOARD_FILENAME) {
    return undefined;
  }
  return verified(candidate);
}
