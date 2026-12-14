import { assignmentControls, type Control } from "./deviceLayouts.ts";
import { headsetCapabilities } from "./headsetCapabilities.ts";
import { headsetProfile } from "./headsetProfiles.ts";
import type { HeadsetDevice, HidppMouseInfo } from "./types";

export function mouseControls(mouse: HidppMouseInfo): Control[] {
  const points = assignmentControls(mouse);
  const add = (id: number, title: Control["title"], target: string): void => {
    points.push({id, title, target, section: "tracking"});
  };
  if (mouse.dpi !== null) add(-3, ["DPI", "DPI"], "dpi");
  if (mouse.smartShiftSupported) add(-5, ["SmartShift", "SmartShift"], "smartshift");
  if (mouse.hiResScroll !== null || mouse.invertScroll !== null || mouse.thumbWheelInvert !== null) {
    add(-6, ["Scrolling", "Прокрутка"], "scroll");
  }
  if (mouse.hostCount > 0) add(-2, ["Easy-Switch", "Easy-Switch"], "hosts");
  return points;
}

export function headsetControls(caps: readonly string[]): Control[] {
  const points: Control[] = [
    { id: 2, section: "audio", title: ["Mixer", "Микшер"] },
    { id: 5, section: "voice", title: ["Microphone", "Микрофон"] },
  ];
  for (const feature of headsetCapabilities(caps)) {
    if (feature.mode === "unavailable" || feature.id === "CAP_BATTERY_STATUS") continue;
    points.push({
      id: feature.id === "CAP_EQUALIZER" ? 7 : 100 + points.length,
      title: feature.label, section: "headset", target: feature.id,
    });
  }
  return points;
}

// A reported capability can be unusable if the current driver knows neither
// the band's shape nor the preset slots. Keep the map and the editor in sync.
export function availableHeadsetControls(headset?: HeadsetDevice, frequencies?: number[]): Control[] {
  if (!headset) return headsetControls([]);
  const presets = Object.values(headset.equalizerPresets ?? {});
  const profile = headsetProfile(headset.id, frequencies, presets[0]?.length);
  return headsetControls(headset.capabilities ?? []).filter(point => {
    if (point.target === "CAP_EQUALIZER") return profile.bands > 0;
    if (point.target === "CAP_EQUALIZER_PRESET") return presets.length > 0 || profile.slots > 0;
    return true;
  });
}
