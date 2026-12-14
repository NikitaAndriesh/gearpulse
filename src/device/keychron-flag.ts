/**
 * Keychron Hall-effect support (`0x3434`, 169 catalogued HE/TMR models) is
 * enabled by default. The protocol was derived from static analysis of Keychron
 * Launcher (`launcher.keychron.com`) and remains marked experimental in the UI
 * until exercised on physical hardware.
 *
 * Opt out in the browser console to fall back to generic VIA:
 *
 *   localStorage.setItem("openmouse.keychronHallEffect", "0"); location.reload();
 */
export const KEYCHRON_HALL_EFFECT_FLAG = "openmouse.keychronHallEffect";

const OPT_OUT_VALUES = new Set(["0", "false", "off"]);

export function keychronHallEffectEnabled(): boolean {
  try {
    const raw = globalThis.localStorage?.getItem(KEYCHRON_HALL_EFFECT_FLAG);
    return raw == null || !OPT_OUT_VALUES.has(raw.trim().toLowerCase());
  } catch {
    return true;
  }
}
