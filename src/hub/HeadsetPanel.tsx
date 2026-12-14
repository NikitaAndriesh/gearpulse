import {
  AudioLines,
  Gamepad2,
  Headphones,
  History,
  Lightbulb,
  MessageSquare,
  Mic,
  Power,
  SlidersHorizontal,
  Volume2,
} from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import {
  applyHeadsetSetting,
  errorMessage,
  getHeadsetStates,
  isTauriRuntime,
  setHeadsetAutoRestore,
} from "./api";
import { EqualizerPlayer } from "./EqualizerPlayer";
import { EqCurvePreview } from "./headset/EqCurvePreview";
import {
  CustomEqPresetBar,
  HeadsetChoiceRow,
  HeadsetSliderRow,
  HeadsetToggleRow,
  VerifyPill,
  readStoredEqPresets,
  type ReadbackBadge,
} from "./headset/HeadsetControls";
import {
  HeadsetSection,
  readHeadsetSectionsState,
  writeHeadsetSectionsState,
  type HeadsetSectionId,
} from "./headset/HeadsetSection";
import { headsetCapabilities, resolveHeadsetUiControls } from "./headsetCapabilities";
import {
  defaultParametricBands,
  fitCurve,
  headsetProfile,
  stockEqualizer,
} from "./headsetProfiles";
import {
  SOUND_PRESETS,
  computePresetCurve,
  curvesMatch,
  formatEqFrequency,
  formatSignedDb,
  resolveBandFrequencies,
  type SoundPresetId,
} from "./headsetSoundPresets";
import { useHubLocale, useHubT } from "./i18n";
import type {
  AncButtonModes,
  HeadsetControls,
  HeadsetDevice,
  HeadsetSettingRequest,
  HubSnapshot,
  LightColor,
  Notify,
  ParametricEqBand,
  ParametricEqFilterType,
  SavedHeadsetState,
} from "./types";
import "./headset.css";

const CAP = {
  sidetone: "CAP_SIDETONE",
  sidetoneStatus: "CAP_SIDETONE_STATUS",
  inactiveTime: "CAP_INACTIVE_TIME",
  lights: "CAP_LIGHTS",
  lightColor: "CAP_LIGHT_COLOR",
  voicePrompts: "CAP_VOICE_PROMPTS",
  rotateToMute: "CAP_ROTATE_TO_MUTE",
  chatmix: "CAP_CHATMIX_STATUS",
  equalizerPreset: "CAP_EQUALIZER_PRESET",
  equalizer: "CAP_EQUALIZER",
  parametricEqualizer: "CAP_PARAMETRIC_EQUALIZER",
  micMuteLed: "CAP_MICROPHONE_MUTE_LED_BRIGHTNESS",
  micVolume: "CAP_MICROPHONE_VOLUME",
  volumeLimiter: "CAP_VOLUME_LIMITER",
  btWhenPoweredOn: "CAP_BT_WHEN_POWERED_ON",
  btCallVolume: "CAP_BT_CALL_VOLUME",
  noiseFilter: "CAP_NOISE_FILTER",
  headsetVolume: "CAP_HEADSET_VOLUME",
  notificationSound: "CAP_NOTIFICATION_SOUND",
  anc: "CAP_ANC",
  ancStartupMode: "CAP_ANC_STARTUP_MODE",
  ancButtonModes: "CAP_ANC_BUTTON_MODES",
  micMuteStatus: "CAP_MICROPHONE_MUTE_STATUS",
  micAttachmentStatus: "CAP_MICROPHONE_ATTACHMENT_STATUS",
} as const;

type EqWriteOutcome =
  | { status: "verified" }
  | { status: "mismatch"; actual: number[] | null }
  | { status: "no-readback" }
  | { status: "preview" };

interface NumericVerifyRecord {
  written: number;
  readback: number | null;
}

function rgbToHex(color: LightColor): string {
  const hex = (n: number) => clampInt(n, 0, 255).toString(16).padStart(2, "0");
  return `#${hex(color.r)}${hex(color.g)}${hex(color.b)}`;
}

function hexToRgb(hex: string): LightColor | null {
  const match = /^#?([0-9a-f]{2})([0-9a-f]{2})([0-9a-f]{2})$/i.exec(hex.trim());
  if (!match) return null;
  return {
    r: Number.parseInt(match[1] ?? "ff", 16),
    g: Number.parseInt(match[2] ?? "ff", 16),
    b: Number.parseInt(match[3] ?? "ff", 16),
  };
}

function clampInt(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function headsetDisplayName(headset: HeadsetDevice): string {
  return headset.device || headset.product || headset.id;
}

function HeadsetCard({
  active,
  headset,
  controls,
  saved,
  onSnapshot,
  notify,
}: {
  active: boolean;
  headset: HeadsetDevice;
  controls?: HeadsetControls;
  saved: SavedHeadsetState | null;
  onSnapshot: (snapshot: HubSnapshot) => void;
  notify: Notify;
}): ReactNode {
  const t = useHubT();
  const locale = useHubLocale();
  const ru = locale === "ru";
  const langIdx = ru ? 1 : 0;
  const name = headsetDisplayName(headset);

  const [busy, setBusy] = useState<string | null>(null);
  const [sidetone, setSidetone] = useState(controls?.sidetone ?? 0);
  const [inactiveMinutes, setInactiveMinutes] = useState(controls?.inactiveTime ?? 0);
  const [lights, setLights] = useState(controls?.lights ?? true);
  const [lightColor, setLightColor] = useState<LightColor>(
    controls?.lightColor ?? { r: 255, g: 255, b: 255 },
  );
  const [voicePrompts, setVoicePrompts] = useState(controls?.voicePrompts ?? true);
  const [rotateToMute, setRotateToMute] = useState(true);
  const [micMuteLed, setMicMuteLed] = useState(1);
  const [micVolume, setMicVolume] = useState(controls?.microphoneVolume ?? 64);
  const [volumeLimiter, setVolumeLimiter] = useState(controls?.volumeLimiter ?? false);
  const [btWhenPoweredOn, setBtWhenPoweredOn] = useState(false);
  const [btCallVolume, setBtCallVolume] = useState<number>(0);
  const [noiseFilter, setNoiseFilter] = useState<number>(controls?.noiseFilter ?? 0);
  const [headsetVolume, setHeadsetVolume] = useState(controls?.headsetVolume ?? 64);
  const [ancMode, setAncMode] = useState<number>(controls?.ancMode ?? 0);
  const [ancStartupMode, setAncStartupMode] = useState<number>(0);
  const [ancButtonModes, setAncButtonModes] = useState<AncButtonModes>({
    off: true,
    anc: true,
    ambient: true,
  });
  const [autoRestore, setAutoRestore] = useState(false);
  const [restoring, setRestoring] = useState(false);

  const [appliedSidetone, setAppliedSidetone] = useState(sidetone);
  const [appliedInactive, setAppliedInactive] = useState(inactiveMinutes);
  const [appliedMicMuteLed, setAppliedMicMuteLed] = useState(micMuteLed);
  const [appliedMicVolume, setAppliedMicVolume] = useState(micVolume);
  const [appliedHeadsetVolume, setAppliedHeadsetVolume] = useState(headsetVolume);

  const [sidetoneVerify, setSidetoneVerify] = useState<NumericVerifyRecord | null>(null);
  const [inactiveVerify, setInactiveVerify] = useState<NumericVerifyRecord | null>(null);
  const [micVolVerify, setMicVolVerify] = useState<NumericVerifyRecord | null>(null);
  const [headsetVolVerify, setHeadsetVolVerify] = useState<NumericVerifyRecord | null>(null);

  const [openSections, setOpenSections] = useState<Record<HeadsetSectionId, boolean>>(
    readHeadsetSectionsState,
  );
  const handleSectionToggle = useCallback((id: HeadsetSectionId, isOpen: boolean): void => {
    setOpenSections((prev) => {
      if (prev[id] === isOpen) return prev;
      const next = { ...prev, [id]: isOpen };
      writeHeadsetSectionsState(next);
      return next;
    });
  }, []);

  const presets = headset.equalizerPresets ?? {};
  const profile = headsetProfile(
    headset.id,
    controls?.frequencies,
    Object.values(presets)[0]?.length,
  );
  const bandCount = profile.bands;
  const [slot, setSlot] = useState<number>();
  const needsCustomSlot = profile.slots === 10 && (slot === undefined || slot < 6);
  const presetNames = profile.slots
    ? Array.from({ length: profile.slots }, (_, i) =>
        profile.slots === 10 && i >= 6 ? (ru ? "Свой " : "Custom ") + (i - 5) : String(i + 1),
      )
    : Object.keys(presets);
  const hasCurvePresets = Object.values(presets).some((values) => values.length > 0);
  const sleepIndex = profile.sleep?.indexOf(inactiveMinutes) ?? inactiveMinutes;
  const sleepMax = profile.sleep ? profile.sleep.length - 1 : profile.sleepMax ?? 90;

  const [curve, setCurve] = useState<number[]>(() => fitCurve(controls?.gains ?? [], profile));
  const curveEdited = useRef(false);
  const [eqWriteOutcome, setEqWriteOutcome] = useState<EqWriteOutcome | null>(null);
  const [paraBands, setParaBands] = useState<ParametricEqBand[]>(() =>
    profile.parametricEq ? defaultParametricBands(profile.parametricEq) : [],
  );

  const presetIndex =
    profile.slots || !hasCurvePresets
      ? slot
      : presetNames.findIndex((presetName) => {
          const values = presets[presetName];
          return values?.length === curve.length && values.every((gain, i) => curve[i] === gain);
        });
  const stock = stockEqualizer(headset.id, presetNames, presetIndex ?? -1);
  const frequencies = stock?.frequencies ?? profile.frequencies;
  const effectiveFrequencies = useMemo(
    () => resolveBandFrequencies(bandCount, frequencies),
    [bandCount, frequencies],
  );
  const labelForBand = (index: number): string => {
    const hz = effectiveFrequencies[index];
    return hz ? formatEqFrequency(hz, ru) : t.headsets.band(index + 1);
  };

  const soundPresetCurves = useMemo(
    () =>
      SOUND_PRESETS.map((preset) => ({
        ...preset,
        curve: computePresetCurve(preset.id, {
          bands: bandCount,
          frequencies: effectiveFrequencies,
          limit: profile.limit,
          step: profile.step,
        }),
      })),
    [bandCount, effectiveFrequencies, profile.limit, profile.step],
  );

  const activeSoundPreset = useMemo(
    () => soundPresetCurves.find((entry) => curvesMatch(curve, entry.curve)),
    [soundPresetCurves, curve],
  );

  const eqStorageKey = `eq.${headset.id}.${profile.frequencies.join("-") || bandCount}`;
  const validEqCurve = useCallback(
    (values: number[]) =>
      values.length === bandCount &&
      values.every((n) => Number.isFinite(n) && Math.abs(n) <= profile.limit),
    [bandCount, profile.limit],
  );

  // Saved settings arrive from the backend after the first paint.
  const restored = useRef(false);
  useEffect(() => {
    if (saved === null || restored.current) return;
    restored.current = true;
    if (controls?.sidetone == null && typeof saved.sidetone === "number") {
      const value = clampInt(saved.sidetone, 0, 128);
      setSidetone(value);
      setAppliedSidetone(value);
    }
    if (controls?.inactiveTime == null && typeof saved.inactiveTime === "number") {
      const value = profile.sleep
        ? profile.sleep.includes(saved.inactiveTime)
          ? saved.inactiveTime
          : 0
        : clampInt(saved.inactiveTime, 0, sleepMax);
      setInactiveMinutes(value);
      setAppliedInactive(value);
    }
    if (controls?.lights == null && typeof saved.lights === "boolean") setLights(saved.lights);
    if (controls?.lightColor == null && saved.lightColor) setLightColor(saved.lightColor);
    if (controls?.voicePrompts == null && typeof saved.voicePrompts === "boolean") {
      setVoicePrompts(saved.voicePrompts);
    }
    if (typeof saved.rotateToMute === "boolean") setRotateToMute(saved.rotateToMute);
    if (typeof saved.microphoneMuteLedBrightness === "number") {
      const value = clampInt(saved.microphoneMuteLedBrightness, 0, profile.micLedMax ?? 3);
      setMicMuteLed(value);
      setAppliedMicMuteLed(value);
    }
    if (controls?.microphoneVolume == null && typeof saved.microphoneVolume === "number") {
      const value = clampInt(saved.microphoneVolume, 0, 128);
      setMicVolume(value);
      setAppliedMicVolume(value);
    }
    if (controls?.volumeLimiter == null && typeof saved.volumeLimiter === "boolean") {
      setVolumeLimiter(saved.volumeLimiter);
    }
    if (typeof saved.btWhenPoweredOn === "boolean") setBtWhenPoweredOn(saved.btWhenPoweredOn);
    if (typeof saved.btCallVolume === "number") setBtCallVolume(clampInt(saved.btCallVolume, 0, 2));
    if (controls?.noiseFilter == null && typeof saved.noiseFilter === "number") {
      setNoiseFilter(clampInt(saved.noiseFilter, 0, profile.noiseMax ?? 2));
    }
    if (controls?.headsetVolume == null && typeof saved.headsetVolume === "number") {
      const value = clampInt(saved.headsetVolume, 0, 128);
      setHeadsetVolume(value);
      setAppliedHeadsetVolume(value);
    }
    if (controls?.ancMode == null && typeof saved.ancMode === "number") {
      setAncMode(clampInt(saved.ancMode, 0, 2));
    }
    if (typeof saved.ancStartupMode === "number") {
      setAncStartupMode(clampInt(saved.ancStartupMode, 0, 3));
    }
    if (saved.ancButtonModes) setAncButtonModes(saved.ancButtonModes);
    if (
      profile.parametricEq &&
      Array.isArray(saved.parametricEqualizer) &&
      saved.parametricEqualizer.length > 0
    ) {
      setParaBands(saved.parametricEqualizer);
    }
    if (!controls?.gains.length) {
      if (controls?.equalizerPreset == null && typeof saved.equalizerPreset === "number") {
        if (profile.slots || !hasCurvePresets) setSlot(saved.equalizerPreset);
        const preset = presets[presetNames[saved.equalizerPreset] ?? ""];
        if (preset) setCurve(fitCurve(preset, profile));
      }
      if (Array.isArray(saved.equalizerCurve)) setCurve(fitCurve(saved.equalizerCurve, profile));
    }
    if (typeof saved.autoRestore === "boolean") setAutoRestore(saved.autoRestore);
  }, [saved, bandCount, controls]);

  // Do not overwrite uncommitted slider drags when background snapshots arrive.
  useEffect(() => {
    if (!controls || busy !== null) return;
    if (controls.sidetone != null && sidetone === appliedSidetone) {
      setSidetone(controls.sidetone);
      setAppliedSidetone(controls.sidetone);
    }
    if (controls.inactiveTime != null && inactiveMinutes === appliedInactive) {
      setInactiveMinutes(controls.inactiveTime);
      setAppliedInactive(controls.inactiveTime);
    }
    if (controls.lights != null) setLights(controls.lights);
    if (controls.lightColor != null) setLightColor(controls.lightColor);
    if (controls.voicePrompts != null) setVoicePrompts(controls.voicePrompts);
    if (controls.equalizerPreset != null) setSlot(controls.equalizerPreset);
    if (controls.microphoneVolume != null && micVolume === appliedMicVolume) {
      setMicVolume(controls.microphoneVolume);
      setAppliedMicVolume(controls.microphoneVolume);
    }
    if (controls.volumeLimiter != null) setVolumeLimiter(controls.volumeLimiter);
    if (controls.noiseFilter != null) setNoiseFilter(controls.noiseFilter);
    if (controls.headsetVolume != null && headsetVolume === appliedHeadsetVolume) {
      setHeadsetVolume(controls.headsetVolume);
      setAppliedHeadsetVolume(controls.headsetVolume);
    }
    if (controls.ancMode != null) setAncMode(controls.ancMode);
    if (controls.gains.length === bandCount && !curveEdited.current) {
      setCurve(controls.gains.slice());
    }
  }, [controls]);

  const capabilities = Array.isArray(headset.capabilities) ? headset.capabilities : [];
  const uiControls = resolveHeadsetUiControls(capabilities, controls?.readableCaps, {
    bandCount,
    presetCount: presetNames.length,
  });
  const readableMap = new Map(uiControls.map((entry) => [entry.id, entry.readable]));
  const unavailable = headsetCapabilities(capabilities).filter(
    (feature) =>
      feature.mode === "unavailable" ||
      (feature.id === CAP.equalizer && !bandCount) ||
      (feature.id === CAP.equalizerPreset && !presetNames.length),
  );
  const has = (capability: string): boolean => capabilities.includes(capability);

  const readbackBadge = (
    capability: string,
    opts: {
      written?: number;
      readback?: number | null;
      tolerance?: number;
      pending?: boolean;
    } = {},
  ): ReadbackBadge | null => {
    const isReadable = readableMap.get(capability);
    if (isReadable === false) {
      return { status: "no-readback", text: t.headsets.noReadback };
    }
    if (opts.pending) {
      return { status: "pending", text: t.headsets.pendingBadge };
    }
    if (opts.readback != null && opts.written != null) {
      const diff = Math.abs(opts.readback - opts.written);
      if (diff <= (opts.tolerance ?? 0)) {
        return {
          status: "verified",
          text:
            opts.readback !== opts.written
              ? t.headsets.verifiedRounded(opts.readback)
              : t.headsets.verified,
        };
      }
      return {
        status: "mismatch",
        text: t.headsets.mismatchDetail(String(opts.readback)),
      };
    }
    if (isReadable === true) {
      return { status: "verified", text: t.headsets.verified };
    }
    return null;
  };

  const apply = async (
    patch: HeadsetSettingRequest,
    label: string,
    successMessage: string,
  ): Promise<{ ok: boolean; snapshot: HubSnapshot | null }> => {
    if (!isTauriRuntime()) {
      notify("info", t.headsets.previewOnly);
      return { ok: false, snapshot: null };
    }
    setBusy(label);
    try {
      const request: HeadsetSettingRequest = headset.id
        ? { deviceId: headset.id, ...patch }
        : { ...patch };
      const next = await applyHeadsetSetting(request);
      if (next) onSnapshot(next);
      notify("success", successMessage);
      return { ok: true, snapshot: next };
    } catch (error: unknown) {
      notify("error", t.common.failed(label, errorMessage(error)));
      return { ok: false, snapshot: null };
    } finally {
      setBusy(null);
    }
  };

  const setBand = (index: number, value: number): void => {
    setCurve((current) => current.map((entry, position) => (position === index ? value : entry)));
    curveEdited.current = true;
    setEqWriteOutcome(null);
  };

  const writeEqCurve = async (
    nextCurve: number[],
    successMessage: string,
    presetIdxForStock?: number,
  ): Promise<void> => {
    const fitted = fitCurve(nextCurve, profile);
    setCurve(fitted);
    if (needsCustomSlot) {
      curveEdited.current = true;
      setEqWriteOutcome(null);
      notify(
        "info",
        ru
          ? "Для записи выберите один из четырёх своих пресетов."
          : "Choose a custom slot before writing the curve.",
      );
      return;
    }

    const stockMatch =
      presetIdxForStock !== undefined
        ? stockEqualizer(headset.id, presetNames, presetIdxForStock)
        : undefined;
    const patch: HeadsetSettingRequest = stockMatch
      ? { equalizerPreset: stockMatch.equalizerPreset }
      : { equalizerCurve: fitted };

    if (!isTauriRuntime()) {
      curveEdited.current = false;
      setEqWriteOutcome({ status: "preview" });
      notify("info", t.headsets.previewOnly);
      return;
    }

    const result = await apply(patch, t.headsets.equalizer, successMessage);
    if (!result.ok) {
      setEqWriteOutcome({ status: "mismatch", actual: null });
      return;
    }

    curveEdited.current = false;
    const nextControls = result.snapshot?.headsetControls?.[headset.id];
    const eqReadable =
      nextControls?.readableCaps?.includes(CAP.equalizer) ??
      readableMap.get(CAP.equalizer) === true;

    if (!eqReadable) {
      setEqWriteOutcome({ status: "no-readback" });
      return;
    }
    if (nextControls && nextControls.gains.length === fitted.length) {
      if (curvesMatch(nextControls.gains, fitted)) {
        setEqWriteOutcome({ status: "verified" });
      } else {
        setEqWriteOutcome({ status: "mismatch", actual: nextControls.gains.slice() });
      }
      return;
    }
    setEqWriteOutcome({ status: "verified" });
  };

  const applyPreset = (index: number, presetName: string): void => {
    const preset = presets[presetName];
    if (preset && preset.length > 0 && has(CAP.equalizer)) {
      void writeEqCurve(preset, t.headsets.presetApplied(presetName), index);
      return;
    }
    void apply(
      { equalizerPreset: index },
      t.headsets.equalizerPreset,
      t.headsets.presetApplied(presetName),
    ).then(({ ok }) => {
      if (!ok) return;
      if (profile.slots || !hasCurvePresets) setSlot(index);
      curveEdited.current = false;
      if (preset && preset.length > 0) setCurve(fitCurve(preset, profile));
    });
  };

  const applyEq = (): void => {
    void writeEqCurve(curve, t.headsets.eqApplied, presetIndex);
  };

  const toggleAutoRestore = (next: boolean): void => {
    setAutoRestore(next);
    if (!isTauriRuntime()) {
      notify("info", t.headsets.autoRestoreNeedsApp);
      return;
    }
    setRestoring(true);
    void setHeadsetAutoRestore(headset.id, next)
      .then((state) => {
        setAutoRestore(typeof state.autoRestore === "boolean" ? state.autoRestore : next);
        notify(
          "success",
          next ? t.headsets.autoRestoreOn(name) : t.headsets.autoRestoreOff(name),
        );
      })
      .catch((error: unknown) => {
        setAutoRestore(!next);
        notify("error", t.headsets.autoRestoreFailed(errorMessage(error)));
      })
      .finally(() => setRestoring(false));
  };

  const disabled = busy !== null;

  const commitSidetone = (): void => {
    if (disabled || sidetone === appliedSidetone) return;
    const value = sidetone;
    void apply(
      { sidetone: value },
      t.headsets.sidetone,
      t.headsets.sidetoneApplied(value),
    ).then(({ ok, snapshot: nextSnap }) => {
      if (!ok) {
        setSidetone(appliedSidetone);
        return;
      }
      const rb = nextSnap?.headsetControls?.[headset.id]?.sidetone ?? null;
      const finalVal = rb != null && Math.abs(rb - value) <= 1 ? rb : value;
      setSidetone(finalVal);
      setAppliedSidetone(finalVal);
      setSidetoneVerify({ written: value, readback: rb });
    });
  };

  const commitInactive = (): void => {
    if (disabled || inactiveMinutes === appliedInactive) return;
    const value = inactiveMinutes;
    void apply(
      { inactiveTime: value },
      t.headsets.inactiveTime,
      t.headsets.inactiveApplied(value),
    ).then(({ ok, snapshot: nextSnap }) => {
      if (!ok) {
        setInactiveMinutes(appliedInactive);
        return;
      }
      const rb = nextSnap?.headsetControls?.[headset.id]?.inactiveTime ?? null;
      setAppliedInactive(value);
      setInactiveVerify({ written: value, readback: rb });
    });
  };

  const commitMicVolume = (): void => {
    if (disabled || micVolume === appliedMicVolume) return;
    const value = micVolume;
    void apply(
      { microphoneVolume: value },
      t.headsets.micVolume,
      t.headsets.micVolumeApplied(value),
    ).then(({ ok, snapshot: nextSnap }) => {
      if (!ok) {
        setMicVolume(appliedMicVolume);
        return;
      }
      const rb = nextSnap?.headsetControls?.[headset.id]?.microphoneVolume ?? null;
      setAppliedMicVolume(value);
      setMicVolVerify({ written: value, readback: rb });
    });
  };

  const commitHeadsetVolume = (): void => {
    if (disabled || headsetVolume === appliedHeadsetVolume) return;
    const value = headsetVolume;
    void apply(
      { headsetVolume: value },
      t.headsets.headsetVolume,
      t.headsets.headsetVolumeApplied(value),
    ).then(({ ok, snapshot: nextSnap }) => {
      if (!ok) {
        setHeadsetVolume(appliedHeadsetVolume);
        return;
      }
      const rb = nextSnap?.headsetControls?.[headset.id]?.headsetVolume ?? null;
      setAppliedHeadsetVolume(value);
      setHeadsetVolVerify({ written: value, readback: rb });
    });
  };

  const hasEqGraphic = has(CAP.equalizer) && bandCount > 0;
  const hasEqPresets = has(CAP.equalizerPreset) && presetNames.length > 0;
  const hasParametricEq = has(CAP.parametricEqualizer) && Boolean(profile.parametricEq);
  const showEqSection = hasEqGraphic || hasEqPresets || hasParametricEq;

  const showMicSection =
    has(CAP.sidetone) ||
    has(CAP.micVolume) ||
    has(CAP.noiseFilter) ||
    has(CAP.rotateToMute) ||
    has(CAP.micMuteLed) ||
    has(CAP.micMuteStatus) ||
    has(CAP.micAttachmentStatus) ||
    (has(CAP.sidetoneStatus) && !has(CAP.sidetone));

  const showPowerSection = has(CAP.inactiveTime) || has(CAP.btWhenPoweredOn);
  const showLightingSection = has(CAP.lights) || has(CAP.lightColor);
  const hasAnyControl = uiControls.length > 0;

  const noiseOptions =
    (profile.noiseMax ?? 2) === 1
      ? t.headsets.noiseFilterBinaryOptions
      : t.headsets.noiseFilterOptions;

  // Resolve EQ read-back badge from latest write or live read-back state.
  const eqVerifyBadge: ReadbackBadge | null = useMemo(() => {
    if (!hasEqGraphic) {
      return hasEqPresets ? readbackBadge(CAP.equalizerPreset) : null;
    }
    if (eqWriteOutcome?.status === "mismatch") {
      return {
        status: "mismatch",
        text: eqWriteOutcome.actual
          ? t.headsets.mismatchDetail(eqWriteOutcome.actual.map(formatSignedDb).join(", "))
          : t.headsets.mismatch,
      };
    }
    if (eqWriteOutcome?.status === "no-readback") {
      return { status: "no-readback", text: t.headsets.noReadback };
    }
    if (eqWriteOutcome?.status === "preview") {
      return { status: "preview", text: t.headsets.previewBadge };
    }
    if (curveEdited.current) {
      return { status: "pending", text: t.headsets.pendingBadge };
    }
    if (readableMap.get(CAP.equalizer) === false) {
      return { status: "no-readback", text: t.headsets.noReadback };
    }
    if (eqWriteOutcome?.status === "verified") {
      return { status: "verified", text: t.headsets.verified };
    }
    if (
      readableMap.get(CAP.equalizer) === true &&
      controls?.gains.length === bandCount &&
      curvesMatch(controls.gains, curve)
    ) {
      return { status: "verified", text: t.headsets.verified };
    }
    if (
      readableMap.get(CAP.equalizer) === true &&
      controls?.gains.length === bandCount &&
      !curvesMatch(controls.gains, curve)
    ) {
      return isTauriRuntime()
        ? {
            status: "mismatch",
            text: t.headsets.mismatchDetail(controls.gains.map(formatSignedDb).join(", ")),
          }
        : { status: "preview", text: t.headsets.previewBadge };
    }
    return null;
  }, [hasEqGraphic, hasEqPresets, eqWriteOutcome, controls, curve, bandCount, readableMap, t]);

  const sidetoneBadge = readbackBadge(CAP.sidetone, {
    written: sidetoneVerify?.written,
    readback: sidetoneVerify?.readback ?? controls?.sidetone,
    tolerance: 1,
    pending: sidetone !== appliedSidetone,
  });

  const inactiveBadge = readbackBadge(CAP.inactiveTime, {
    written: inactiveVerify?.written,
    readback: inactiveVerify?.readback ?? controls?.inactiveTime,
    tolerance: 0,
    pending: inactiveMinutes !== appliedInactive,
  });

  const micVolBadge = readbackBadge(CAP.micVolume, {
    written: micVolVerify?.written,
    readback: micVolVerify?.readback ?? controls?.microphoneVolume,
    tolerance: 1,
    pending: micVolume !== appliedMicVolume,
  });

  const headsetVolBadge = readbackBadge(CAP.headsetVolume, {
    written: headsetVolVerify?.written,
    readback: headsetVolVerify?.readback ?? controls?.headsetVolume,
    tolerance: 1,
    pending: headsetVolume !== appliedHeadsetVolume,
  });

  const storedCustomPresets = useMemo(
    () => (hasEqGraphic ? readStoredEqPresets(eqStorageKey, validEqCurve) : []),
    [hasEqGraphic, eqStorageKey, validEqCurve, curve],
  );

  const activeCustomPreset = useMemo(
    () => storedCustomPresets.find((item) => curvesMatch(item.values, curve)),
    [storedCustomPresets, curve],
  );

  const activePresetLabel = activeSoundPreset
    ? activeSoundPreset.label[langIdx]
    : activeCustomPreset
      ? activeCustomPreset.name
      : presetIndex !== undefined && presetIndex >= 0 && presetNames[presetIndex]
        ? presetNames[presetIndex]!
        : t.headsets.eqCustom;

  // Pick up to 4 most-used Quick Setup controls supported by this headset.
  type QuickItemId =
    | "eqPreset"
    | "sidetone"
    | "micVolume"
    | "headsetVolume"
    | "anc"
    | "noiseFilter"
    | "inactiveTime";
  const quickItems: QuickItemId[] = [];
  if (hasEqGraphic || hasEqPresets) quickItems.push("eqPreset");
  if (has(CAP.sidetone)) quickItems.push("sidetone");
  if (has(CAP.micVolume) && quickItems.length < 4) quickItems.push("micVolume");
  if (has(CAP.headsetVolume) && quickItems.length < 4) quickItems.push("headsetVolume");
  if (has(CAP.anc) && quickItems.length < 4) quickItems.push("anc");
  if (has(CAP.noiseFilter) && quickItems.length < 4) quickItems.push("noiseFilter");
  if (has(CAP.inactiveTime) && quickItems.length < 4) quickItems.push("inactiveTime");

  const spanLastQuick = quickItems.length % 2 === 1;

  // Closed-state summaries mirroring Voice Lab.
  const eqSummary = useMemo(() => {
    const parts: string[] = [activePresetLabel];
    if (bandCount > 0) parts.push(t.headsets.bandCount(bandCount));
    if (eqVerifyBadge) parts.push(eqVerifyBadge.text);
    return parts.join(" · ");
  }, [activePresetLabel, bandCount, eqVerifyBadge, t]);

  const micSummary = useMemo(() => {
    const parts: string[] = [];
    if (has(CAP.sidetone)) parts.push(`${t.headsets.sidetone} ${sidetone}`);
    if (has(CAP.micVolume)) parts.push(`${t.headsets.micVolume} ${micVolume}`);
    if (has(CAP.noiseFilter)) parts.push(noiseOptions[noiseFilter] ?? "");
    if (has(CAP.rotateToMute)) {
      parts.push(
        rotateToMute
          ? `${t.headsets.rotateToMute}: ${ru ? "вкл" : "on"}`
          : `${t.headsets.rotateToMute}: ${ru ? "выкл" : "off"}`,
      );
    }
    if (has(CAP.micMuteStatus) && controls?.micMuted != null) {
      parts.push(controls.micMuted ? t.headsets.micMuted : t.headsets.micActive);
    }
    return parts.filter(Boolean).join(" · ");
  }, [sidetone, micVolume, noiseFilter, noiseOptions, rotateToMute, controls, ru, t]);

  const powerSummary = useMemo(() => {
    const parts: string[] = [];
    if (has(CAP.inactiveTime)) {
      parts.push(
        inactiveMinutes === 0
          ? t.headsets.inactiveDisabled
          : t.headsets.inactiveMinutes(inactiveMinutes),
      );
    }
    if (has(CAP.btWhenPoweredOn)) {
      parts.push(`BT ${btWhenPoweredOn ? (ru ? "вкл" : "on") : ru ? "выкл" : "off"}`);
    }
    return parts.join(" · ");
  }, [inactiveMinutes, btWhenPoweredOn, ru, t]);

  const lightingSummary = useMemo(() => {
    const parts: string[] = [];
    if (has(CAP.lights)) parts.push(lights ? (ru ? "Вкл" : "On") : ru ? "Выкл" : "Off");
    if (has(CAP.lightColor)) parts.push(rgbToHex(lightColor));
    return parts.join(" · ");
  }, [lights, lightColor, ru]);

  const advancedSummary = useMemo(() => {
    const parts: string[] = [];
    parts.push(
      `${ru ? "Автовосст." : "Auto-restore"}: ${autoRestore ? (ru ? "вкл" : "on") : ru ? "выкл" : "off"}`,
    );
    if (has(CAP.headsetVolume)) parts.push(`${t.headsets.headsetVolume} ${headsetVolume}`);
    if (has(CAP.anc)) parts.push(`ANC: ${t.headsets.ancOptions[ancMode] ?? ""}`);
    if (has(CAP.volumeLimiter)) {
      parts.push(`${t.headsets.volumeLimiter}: ${volumeLimiter ? (ru ? "вкл" : "on") : ru ? "выкл" : "off"}`);
    }
    if (has(CAP.voicePrompts)) {
      parts.push(`${t.headsets.voicePrompts}: ${voicePrompts ? (ru ? "вкл" : "on") : ru ? "выкл" : "off"}`);
    }
    return parts.join(" · ");
  }, [autoRestore, headsetVolume, ancMode, volumeLimiter, voicePrompts, ru, t]);

  return (
    <article className="om-panel headset-lab">
      {hasAnyControl ? (
        <>
          {hasEqGraphic && (
            <div className="hs-presets-block" data-feature={CAP.equalizer}>
              <div className="hs-presets-head">
                <span className="hs-presets-title">{t.headsets.soundPresetsLabel}</span>
                <VerifyPill badge={eqVerifyBadge} />
              </div>
              <div className="hs-presets-row" role="group" aria-label={t.headsets.soundPresetsLabel}>
                {soundPresetCurves.map((preset) => {
                  const isActive = curvesMatch(curve, preset.curve);
                  return (
                    <button
                      key={preset.id}
                      type="button"
                      className={`hs-preset-chip${isActive ? " is-active" : ""}`}
                      aria-pressed={isActive}
                      disabled={disabled}
                      onClick={() => {
                        void writeEqCurve(
                          preset.curve,
                          t.headsets.presetApplied(preset.label[langIdx]),
                        );
                      }}
                    >
                      {preset.label[langIdx]}
                    </button>
                  );
                })}
              </div>

              <CustomEqPresetBar
                key={eqStorageKey}
                storage={eqStorageKey}
                values={curve}
                valid={validEqCurve}
                disabled={disabled}
                notify={notify}
                onApplyPreset={(values, presetName) => {
                  void writeEqCurve(values, t.headsets.presetApplied(presetName));
                }}
              />
            </div>
          )}

          {quickItems.length > 0 && (
            <div className="hs-simple">
              <div className="hs-simple-head">
                <span className="hs-simple-title">{t.headsets.quickSetupTitle}</span>
                <span className="hs-simple-hint">{t.headsets.quickSetupHint}</span>
              </div>
              <div className="hs-simple-grid">
                {quickItems.map((item, idx) => {
                  const span = spanLastQuick && idx === quickItems.length - 1;
                  if (item === "eqPreset") {
                    const quickSelectValue = hasEqGraphic
                      ? activeSoundPreset
                        ? `sound:${activeSoundPreset.id}`
                        : activeCustomPreset
                          ? `custom:${activeCustomPreset.name}`
                          : "__custom__"
                      : presetIndex !== undefined && presetIndex >= 0
                        ? `hw:${presetIndex}`
                        : "__custom__";

                    return (
                      <div
                        key="quick-eq"
                        data-feature={hasEqGraphic ? undefined : CAP.equalizerPreset}
                        className={`hs-quick-select-cell${span ? " is-span" : ""}`}
                      >
                        <div className="hs-slider-head">
                          <span className="hs-slider-name">
                            <AudioLines size={13} strokeWidth={1.9} aria-hidden="true" />
                            <span>{t.headsets.equalizerPreset}</span>
                            <VerifyPill badge={eqVerifyBadge} />
                          </span>
                        </div>
                        <select
                          className="hs-quick-select"
                          aria-label={t.headsets.equalizerPreset}
                          disabled={disabled}
                          value={quickSelectValue}
                          onChange={(event) => {
                            const val = event.currentTarget.value;
                            if (val.startsWith("sound:")) {
                              const id = val.slice("sound:".length) as SoundPresetId;
                              const found = soundPresetCurves.find((p) => p.id === id);
                              if (found) {
                                void writeEqCurve(
                                  found.curve,
                                  t.headsets.presetApplied(found.label[langIdx]),
                                );
                              }
                            } else if (val.startsWith("custom:")) {
                              const customName = val.slice("custom:".length);
                              const found = storedCustomPresets.find((p) => p.name === customName);
                              if (found) {
                                void writeEqCurve(
                                  found.values,
                                  t.headsets.presetApplied(found.name),
                                );
                              }
                            } else if (val.startsWith("hw:")) {
                              const hwIdx = Number(val.slice("hw:".length));
                              const hwName = presetNames[hwIdx];
                              if (hwName) applyPreset(hwIdx, hwName);
                            }
                          }}
                        >
                          {hasEqGraphic &&
                            soundPresetCurves.map((preset) => (
                              <option key={preset.id} value={`sound:${preset.id}`}>
                                {preset.label[langIdx]}
                              </option>
                            ))}
                          {hasEqGraphic &&
                            storedCustomPresets.map((preset) => (
                              <option key={`c-${preset.name}`} value={`custom:${preset.name}`}>
                                {preset.name}
                              </option>
                            ))}
                          {!hasEqGraphic &&
                            presetNames.map((hwName, hwIdx) => (
                              <option key={hwName} value={`hw:${hwIdx}`}>
                                {hwName}
                              </option>
                            ))}
                          {quickSelectValue === "__custom__" && (
                            <option value="__custom__">{t.headsets.eqCustom}</option>
                          )}
                        </select>
                      </div>
                    );
                  }

                  if (item === "sidetone") {
                    return (
                      <div key="quick-sidetone" className={span ? "hs-slider is-span" : undefined}>
                        <HeadsetSliderRow
                          feature={CAP.sidetone}
                          icon={Mic}
                          title={t.headsets.sidetone}
                          valueLabel={String(sidetone)}
                          verifyBadge={sidetoneBadge}
                          min={0}
                          max={128}
                          value={sidetone}
                          disabled={disabled}
                          ariaLabel={t.headsets.sidetoneAria}
                          hint={t.headsets.sidetoneHint}
                          simple
                          onInput={setSidetone}
                          onCommit={commitSidetone}
                        />
                      </div>
                    );
                  }

                  if (item === "micVolume") {
                    return (
                      <div key="quick-micvol" className={span ? "hs-slider is-span" : undefined}>
                        <HeadsetSliderRow
                          feature={CAP.micVolume}
                          icon={Mic}
                          title={t.headsets.micVolume}
                          valueLabel={String(micVolume)}
                          verifyBadge={micVolBadge}
                          min={0}
                          max={128}
                          value={micVolume}
                          disabled={disabled}
                          ariaLabel={t.headsets.micVolume}
                          simple
                          onInput={setMicVolume}
                          onCommit={commitMicVolume}
                        />
                      </div>
                    );
                  }

                  if (item === "headsetVolume") {
                    return (
                      <div key="quick-hsvol" className={span ? "hs-slider is-span" : undefined}>
                        <HeadsetSliderRow
                          feature={CAP.headsetVolume}
                          icon={Volume2}
                          title={t.headsets.headsetVolume}
                          valueLabel={String(headsetVolume)}
                          verifyBadge={headsetVolBadge}
                          min={0}
                          max={128}
                          value={headsetVolume}
                          disabled={disabled}
                          ariaLabel={t.headsets.headsetVolume}
                          simple
                          onInput={setHeadsetVolume}
                          onCommit={commitHeadsetVolume}
                        />
                      </div>
                    );
                  }

                  if (item === "anc") {
                    return (
                      <div
                        key="quick-anc"
                        data-feature={CAP.anc}
                        className={`hs-quick-select-cell${span ? " is-span" : ""}`}
                      >
                        <div className="hs-slider-head">
                          <span className="hs-slider-name">
                            <Headphones size={13} strokeWidth={1.9} aria-hidden="true" />
                            <span>{t.headsets.ancMode}</span>
                            <VerifyPill badge={readbackBadge(CAP.anc)} />
                          </span>
                        </div>
                        <select
                          className="hs-quick-select"
                          aria-label={t.headsets.ancMode}
                          disabled={disabled}
                          value={ancMode}
                          onChange={(event) => {
                            const index = Number(event.currentTarget.value);
                            const label = t.headsets.ancOptions[index] ?? "";
                            const previous = ancMode;
                            setAncMode(index);
                            void apply(
                              { ancMode: index },
                              t.headsets.ancMode,
                              t.headsets.ancApplied(label),
                            ).then(({ ok }) => {
                              if (!ok) setAncMode(previous);
                            });
                          }}
                        >
                          {t.headsets.ancOptions.map((label, index) => (
                            <option key={label} value={index}>
                              {label}
                            </option>
                          ))}
                        </select>
                      </div>
                    );
                  }

                  if (item === "noiseFilter") {
                    return (
                      <div
                        key="quick-noise"
                        data-feature={CAP.noiseFilter}
                        className={`hs-quick-select-cell${span ? " is-span" : ""}`}
                      >
                        <div className="hs-slider-head">
                          <span className="hs-slider-name">
                            <Mic size={13} strokeWidth={1.9} aria-hidden="true" />
                            <span>{t.headsets.noiseFilter}</span>
                            <VerifyPill badge={readbackBadge(CAP.noiseFilter)} />
                          </span>
                        </div>
                        <select
                          className="hs-quick-select"
                          aria-label={t.headsets.noiseFilter}
                          disabled={disabled}
                          value={noiseFilter}
                          onChange={(event) => {
                            const index = Number(event.currentTarget.value);
                            const label = noiseOptions[index] ?? "";
                            const previous = noiseFilter;
                            setNoiseFilter(index);
                            void apply(
                              { noiseFilter: index },
                              t.headsets.noiseFilter,
                              t.headsets.noiseFilterApplied(label),
                            ).then(({ ok }) => {
                              if (!ok) setNoiseFilter(previous);
                            });
                          }}
                        >
                          {noiseOptions.map((label, index) => (
                            <option key={label} value={index}>
                              {label}
                            </option>
                          ))}
                        </select>
                      </div>
                    );
                  }

                  return (
                    <div key="quick-inactive" className={span ? "hs-slider is-span" : undefined}>
                      <HeadsetSliderRow
                        feature={CAP.inactiveTime}
                        icon={Power}
                        title={t.headsets.inactiveTime}
                        valueLabel={
                          inactiveMinutes === 0
                            ? t.headsets.inactiveDisabled
                            : t.headsets.inactiveMinutes(inactiveMinutes)
                        }
                        verifyBadge={inactiveBadge}
                        min={0}
                        max={sleepMax}
                        value={sleepIndex}
                        disabled={disabled}
                        ariaLabel={t.headsets.inactiveAria}
                        ariaValueText={
                          inactiveMinutes
                            ? t.headsets.inactiveMinutes(inactiveMinutes)
                            : t.headsets.inactiveDisabled
                        }
                        hint={t.headsets.inactiveHint}
                        simple
                        onInput={(index) => setInactiveMinutes(profile.sleep?.[index] ?? index)}
                        onCommit={commitInactive}
                      />
                    </div>
                  );
                })}
              </div>
            </div>
          )}

          <div className="hs-sections">
            {showEqSection && (
              <HeadsetSection
                id="eq"
                icon={AudioLines}
                title={t.headsets.sections.eq}
                summary={eqSummary}
                open={openSections.eq}
                onToggle={handleSectionToggle}
              >
                {hasEqGraphic && (
                  <>
                    <EqCurvePreview
                      gains={curve}
                      frequencies={effectiveFrequencies}
                      limit={profile.limit}
                      ru={ru}
                    />
                    <div className="hub-eq-bands">
                      {curve.map((gain, index) => (
                        <label key={index} className="hub-eq-band">
                          <span className="hub-eq-value">{formatSignedDb(gain)}</span>
                          <span className="hub-eq-slider">
                            <input
                              className="hub-eq-range"
                              type="range"
                              min={-profile.limit}
                              max={profile.limit}
                              step={profile.step}
                              value={gain}
                              disabled={disabled}
                              aria-label={t.headsets.bandGainAria(labelForBand(index))}
                              onChange={(event) => setBand(index, Number(event.currentTarget.value))}
                            />
                          </span>
                          <span className="hub-eq-label">{labelForBand(index)}</span>
                        </label>
                      ))}
                    </div>
                    <div className="hs-eq-footer">
                      <span className="hs-eq-status" role="status">
                        <VerifyPill badge={eqVerifyBadge} />
                        <span className="hs-slider-hint">
                          {needsCustomSlot
                            ? ru
                              ? "Для записи выберите один из четырёх своих пресетов."
                              : "Choose a custom slot before writing the curve."
                            : t.headsets.eqHint}
                        </span>
                      </span>
                      <button
                        type="button"
                        className="om-btn is-sm"
                        disabled={disabled || needsCustomSlot}
                        onClick={applyEq}
                      >
                        <AudioLines size={14} strokeWidth={2} aria-hidden="true" />
                        {t.headsets.applyEq}
                      </button>
                    </div>
                  </>
                )}

                {hasEqPresets && (
                  <div className={hasEqGraphic ? "hs-subblock" : undefined}>
                    <HeadsetChoiceRow
                      feature={CAP.equalizerPreset}
                      icon={AudioLines}
                      title={hasEqGraphic ? t.headsets.eqDevicePresets : t.headsets.equalizerPreset}
                      options={presetNames}
                      selectedIndex={presetIndex}
                      verifyBadge={readbackBadge(CAP.equalizerPreset)}
                      disabled={disabled}
                      onSelect={applyPreset}
                    />
                  </div>
                )}

                {hasParametricEq && profile.parametricEq && (
                  <div
                    data-feature={CAP.parametricEqualizer}
                    className={hasEqGraphic || hasEqPresets ? "hs-subblock" : "hs-section-stack"}
                  >
                    <div className="hs-slider-head">
                      <span className="hs-slider-name">
                        <AudioLines size={13} strokeWidth={1.9} aria-hidden="true" />
                        <span>{t.headsets.parametricEq}</span>
                        <VerifyPill badge={readbackBadge(CAP.parametricEqualizer)} />
                      </span>
                      <strong className="hs-slider-val">
                        {t.headsets.bandCount(paraBands.length)}
                      </strong>
                    </div>
                    <div className="hub-eq-bands">
                      {paraBands.map((band, index) => {
                        const spec = profile.parametricEq!;
                        const canPickFilter = !spec.edgeShelves && spec.filterTypes.length > 1;
                        return (
                          <div key={index} className="hub-eq-band hs-para-band">
                            <span className="hub-eq-value">{formatSignedDb(band.gain)} dB</span>
                            <input
                              className="hub-eq-range"
                              type="range"
                              min={spec.gainMin}
                              max={spec.gainMax}
                              step={spec.gainStep}
                              value={band.gain}
                              disabled={disabled}
                              aria-label={`${t.headsets.parametricEq} ${index + 1} gain`}
                              onChange={(event) => {
                                const nextGain = Number(event.currentTarget.value);
                                setParaBands((cur) =>
                                  cur.map((entry, idx) =>
                                    idx === index ? { ...entry, gain: nextGain } : entry,
                                  ),
                                );
                              }}
                            />
                            <input
                              type="number"
                              min={spec.freqMin}
                              max={spec.freqMax}
                              value={band.frequency}
                              disabled={disabled}
                              aria-label={`${t.headsets.parametricEq} ${index + 1} Hz`}
                              onChange={(event) => {
                                const freq = Number(event.currentTarget.value);
                                setParaBands((cur) =>
                                  cur.map((entry, idx) =>
                                    idx === index ? { ...entry, frequency: freq } : entry,
                                  ),
                                );
                              }}
                            />
                            <input
                              type="number"
                              min={spec.qMin}
                              max={spec.qMax}
                              step={0.1}
                              value={band.qFactor}
                              disabled={disabled}
                              aria-label={`${t.headsets.parametricEq} ${index + 1} Q`}
                              onChange={(event) => {
                                const qFactor = Number(event.currentTarget.value);
                                setParaBands((cur) =>
                                  cur.map((entry, idx) =>
                                    idx === index ? { ...entry, qFactor } : entry,
                                  ),
                                );
                              }}
                            />
                            {canPickFilter ? (
                              <select
                                value={band.filterType}
                                disabled={disabled}
                                aria-label={`${t.headsets.parametricEq} ${index + 1} type`}
                                onChange={(event) => {
                                  const filterType = event.currentTarget
                                    .value as ParametricEqFilterType;
                                  setParaBands((cur) =>
                                    cur.map((entry, idx) =>
                                      idx === index ? { ...entry, filterType } : entry,
                                    ),
                                  );
                                }}
                              >
                                {spec.filterTypes.map((ft) => (
                                  <option key={ft} value={ft}>
                                    {ft}
                                  </option>
                                ))}
                              </select>
                            ) : (
                              <span className="hub-eq-label">{band.filterType}</span>
                            )}
                          </div>
                        );
                      })}
                    </div>
                    <div className="hs-eq-footer">
                      <span className="hs-slider-hint">{t.headsets.eqHint}</span>
                      <button
                        type="button"
                        className="om-btn is-sm"
                        disabled={disabled}
                        onClick={() => {
                          void apply(
                            { parametricEqualizer: paraBands },
                            t.headsets.parametricEq,
                            t.headsets.parametricEqApplied,
                          );
                        }}
                      >
                        <AudioLines size={14} strokeWidth={2} aria-hidden="true" />
                        {t.headsets.applyParametricEq}
                      </button>
                    </div>
                  </div>
                )}

                {hasEqGraphic && active && effectiveFrequencies.length === bandCount && (
                  <EqualizerPlayer
                    key={effectiveFrequencies.join("-")}
                    frequencies={effectiveFrequencies}
                    gains={curve}
                    notify={notify}
                  />
                )}
              </HeadsetSection>
            )}

            {showMicSection && (
              <HeadsetSection
                id="mic"
                icon={Mic}
                title={t.headsets.sections.mic}
                summary={micSummary}
                open={openSections.mic}
                onToggle={handleSectionToggle}
              >
                <div className="hs-section-grid">
                  {has(CAP.sidetone) && (
                    <HeadsetSliderRow
                      feature={CAP.sidetone}
                      icon={Mic}
                      title={t.headsets.sidetone}
                      valueLabel={String(sidetone)}
                      verifyBadge={sidetoneBadge}
                      min={0}
                      max={128}
                      value={sidetone}
                      disabled={disabled}
                      ariaLabel={t.headsets.sidetoneAria}
                      hint={
                        headset.id.toLowerCase() === "0x046d:0x0af7"
                          ? `${t.headsets.sidetoneHint} ${t.headsets.sidetoneRoundingHint}`
                          : t.headsets.sidetoneHint
                      }
                      onInput={setSidetone}
                      onCommit={commitSidetone}
                    />
                  )}

                  {has(CAP.micVolume) && (
                    <HeadsetSliderRow
                      feature={CAP.micVolume}
                      icon={Mic}
                      title={t.headsets.micVolume}
                      valueLabel={String(micVolume)}
                      verifyBadge={micVolBadge}
                      min={0}
                      max={128}
                      value={micVolume}
                      disabled={disabled}
                      ariaLabel={t.headsets.micVolume}
                      hint={t.headsets.autoApplied}
                      onInput={setMicVolume}
                      onCommit={commitMicVolume}
                    />
                  )}

                  {has(CAP.micMuteLed) && (
                    <HeadsetSliderRow
                      feature={CAP.micMuteLed}
                      icon={Lightbulb}
                      title={t.headsets.micMuteLed}
                      valueLabel={String(micMuteLed)}
                      verifyBadge={readbackBadge(CAP.micMuteLed)}
                      min={0}
                      max={profile.micLedMax ?? 3}
                      value={micMuteLed}
                      disabled={disabled}
                      ariaLabel={t.headsets.micMuteLed}
                      hint={t.headsets.autoApplied}
                      onInput={setMicMuteLed}
                      onCommit={() => {
                        if (disabled || micMuteLed === appliedMicMuteLed) return;
                        const value = micMuteLed;
                        void apply(
                          { microphoneMuteLedBrightness: value },
                          t.headsets.micMuteLed,
                          t.headsets.micMuteLedApplied(value),
                        ).then(({ ok }) => {
                          if (ok) setAppliedMicMuteLed(value);
                          else setMicMuteLed(appliedMicMuteLed);
                        });
                      }}
                    />
                  )}

                  {has(CAP.noiseFilter) && (
                    <HeadsetChoiceRow
                      feature={CAP.noiseFilter}
                      icon={Mic}
                      title={t.headsets.noiseFilter}
                      options={noiseOptions}
                      selectedIndex={noiseFilter}
                      verifyBadge={readbackBadge(CAP.noiseFilter)}
                      disabled={disabled}
                      onSelect={(index, label) => {
                        const previous = noiseFilter;
                        setNoiseFilter(index);
                        void apply(
                          { noiseFilter: index },
                          t.headsets.noiseFilter,
                          t.headsets.noiseFilterApplied(label),
                        ).then(({ ok }) => {
                          if (!ok) setNoiseFilter(previous);
                        });
                      }}
                    />
                  )}
                </div>

                {has(CAP.rotateToMute) && (
                  <HeadsetToggleRow
                    feature={CAP.rotateToMute}
                    icon={Mic}
                    title={t.headsets.rotateToMute}
                    description={t.headsets.rotateToMuteDescription}
                    verifyBadge={readbackBadge(CAP.rotateToMute)}
                    value={rotateToMute}
                    disabled={disabled}
                    onChange={(next) => {
                      setRotateToMute(next);
                      void apply(
                        { rotateToMute: next },
                        t.headsets.rotateToMute,
                        next ? t.headsets.rotateToMuteOn : t.headsets.rotateToMuteOff,
                      ).then(({ ok }) => {
                        if (!ok) setRotateToMute((current) => !current);
                      });
                    }}
                  />
                )}

                {has(CAP.sidetoneStatus) && !has(CAP.sidetone) && (
                  <div className="hs-status-row" data-feature={CAP.sidetoneStatus}>
                    <span className="hs-slider-name">
                      <Mic size={13} strokeWidth={1.9} aria-hidden="true" />
                      <span>{t.headsets.sidetone}</span>
                    </span>
                    <span className="hs-status-pill">
                      {controls?.sidetone != null
                        ? String(controls.sidetone)
                        : t.headsets.statusUnavailable}
                    </span>
                  </div>
                )}

                {(has(CAP.micMuteStatus) || has(CAP.micAttachmentStatus)) && (
                  <div
                    data-feature={
                      has(CAP.micMuteStatus) ? CAP.micMuteStatus : CAP.micAttachmentStatus
                    }
                    className="hs-status-row"
                  >
                    <span className="hs-slider-name">
                      <Mic size={13} strokeWidth={1.9} aria-hidden="true" />
                      <span>{t.headsets.micStatusTitle}</span>
                    </span>
                    <div className="hs-status-pills">
                      {has(CAP.micMuteStatus) && (
                        <span className="hs-status-pill">
                          {controls?.micMuted == null
                            ? t.headsets.statusUnavailable
                            : controls.micMuted
                              ? t.headsets.micMuted
                              : t.headsets.micActive}
                        </span>
                      )}
                      {has(CAP.micAttachmentStatus) && (
                        <span className="hs-status-pill">
                          {controls?.micAttached == null
                            ? t.headsets.statusUnavailable
                            : controls.micAttached
                              ? t.headsets.micAttached
                              : t.headsets.micDetached}
                        </span>
                      )}
                    </div>
                  </div>
                )}
              </HeadsetSection>
            )}

            {showPowerSection && (
              <HeadsetSection
                id="power"
                icon={Power}
                title={t.headsets.sections.power}
                summary={powerSummary}
                open={openSections.power}
                onToggle={handleSectionToggle}
              >
                <div className="hs-section-stack">
                  {has(CAP.inactiveTime) && (
                    <HeadsetSliderRow
                      feature={CAP.inactiveTime}
                      icon={Power}
                      title={t.headsets.inactiveTime}
                      valueLabel={
                        inactiveMinutes === 0
                          ? t.headsets.inactiveDisabled
                          : t.headsets.inactiveMinutes(inactiveMinutes)
                      }
                      verifyBadge={inactiveBadge}
                      min={0}
                      max={sleepMax}
                      value={sleepIndex}
                      disabled={disabled}
                      ariaLabel={t.headsets.inactiveAria}
                      ariaValueText={
                        inactiveMinutes
                          ? t.headsets.inactiveMinutes(inactiveMinutes)
                          : t.headsets.inactiveDisabled
                      }
                      hint={`${t.headsets.inactiveHint} ${t.headsets.autoApplied}`}
                      onInput={(index) => setInactiveMinutes(profile.sleep?.[index] ?? index)}
                      onCommit={commitInactive}
                    />
                  )}

                  {has(CAP.btWhenPoweredOn) && (
                    <HeadsetToggleRow
                      feature={CAP.btWhenPoweredOn}
                      icon={Headphones}
                      title={t.headsets.btWhenPoweredOn}
                      description={t.headsets.btWhenPoweredOnDescription}
                      verifyBadge={readbackBadge(CAP.btWhenPoweredOn)}
                      value={btWhenPoweredOn}
                      disabled={disabled}
                      onChange={(next) => {
                        setBtWhenPoweredOn(next);
                        void apply(
                          { btWhenPoweredOn: next },
                          t.headsets.btWhenPoweredOn,
                          next ? t.headsets.btWhenPoweredOnOn : t.headsets.btWhenPoweredOnOff,
                        ).then(({ ok }) => {
                          if (!ok) setBtWhenPoweredOn((current) => !current);
                        });
                      }}
                    />
                  )}
                </div>
              </HeadsetSection>
            )}

            {showLightingSection && (
              <HeadsetSection
                id="lighting"
                icon={Lightbulb}
                title={t.headsets.sections.lighting}
                summary={lightingSummary}
                open={openSections.lighting}
                onToggle={handleSectionToggle}
              >
                <div className="hs-section-stack">
                  {has(CAP.lights) && (
                    <HeadsetToggleRow
                      feature={CAP.lights}
                      icon={Lightbulb}
                      title={t.headsets.lights}
                      description={t.headsets.lightsDescription}
                      verifyBadge={readbackBadge(CAP.lights)}
                      value={lights}
                      disabled={disabled}
                      onChange={(next) => {
                        setLights(next);
                        void apply(
                          { lights: next },
                          t.headsets.lights,
                          next ? t.headsets.lightsOn : t.headsets.lightsOff,
                        ).then(({ ok }) => {
                          if (!ok) setLights((current) => !current);
                        });
                      }}
                    />
                  )}

                  {has(CAP.lightColor) && (
                    <div data-feature={CAP.lightColor} className="hs-color-row">
                      <span className="hs-slider-name">
                        <Lightbulb size={13} strokeWidth={1.9} aria-hidden="true" />
                        <span>{t.headsets.lightColor}</span>
                        <VerifyPill badge={readbackBadge(CAP.lightColor)} />
                      </span>
                      <div className="hs-color-controls">
                        <span className="hs-slider-val">{rgbToHex(lightColor)}</span>
                        <input
                          type="color"
                          aria-label={t.headsets.lightColor}
                          value={rgbToHex(lightColor)}
                          disabled={disabled}
                          onChange={(event) => {
                            const parsed = hexToRgb(event.currentTarget.value);
                            if (parsed) setLightColor(parsed);
                          }}
                        />
                        <button
                          type="button"
                          className="om-btn is-sm"
                          disabled={disabled}
                          onClick={() => {
                            void apply(
                              { lightColor },
                              t.headsets.lightColor,
                              t.headsets.lightColorApplied,
                            );
                          }}
                        >
                          {t.common.apply}
                        </button>
                      </div>
                    </div>
                  )}
                </div>
              </HeadsetSection>
            )}

            <HeadsetSection
              id="advanced"
              icon={SlidersHorizontal}
              title={t.headsets.sections.advanced}
              summary={advancedSummary}
              open={openSections.advanced}
              onToggle={handleSectionToggle}
            >
              <div className="hs-section-stack">
                <HeadsetToggleRow
                  icon={History}
                  title={t.headsets.autoRestore}
                  description={t.headsets.autoRestoreDescription}
                  value={autoRestore}
                  disabled={restoring}
                  onChange={toggleAutoRestore}
                />

                {has(CAP.headsetVolume) && (
                  <HeadsetSliderRow
                    feature={CAP.headsetVolume}
                    icon={Volume2}
                    title={t.headsets.headsetVolume}
                    valueLabel={String(headsetVolume)}
                    verifyBadge={headsetVolBadge}
                    min={0}
                    max={128}
                    value={headsetVolume}
                    disabled={disabled}
                    ariaLabel={t.headsets.headsetVolume}
                    hint={t.headsets.autoApplied}
                    onInput={setHeadsetVolume}
                    onCommit={commitHeadsetVolume}
                  />
                )}

                {has(CAP.volumeLimiter) && (
                  <HeadsetToggleRow
                    feature={CAP.volumeLimiter}
                    icon={Volume2}
                    title={t.headsets.volumeLimiter}
                    description={t.headsets.volumeLimiterDescription}
                    verifyBadge={readbackBadge(CAP.volumeLimiter)}
                    value={volumeLimiter}
                    disabled={disabled}
                    onChange={(next) => {
                      setVolumeLimiter(next);
                      void apply(
                        { volumeLimiter: next },
                        t.headsets.volumeLimiter,
                        next ? t.headsets.volumeLimiterOn : t.headsets.volumeLimiterOff,
                      ).then(({ ok }) => {
                        if (!ok) setVolumeLimiter((current) => !current);
                      });
                    }}
                  />
                )}

                {has(CAP.voicePrompts) && (
                  <HeadsetToggleRow
                    feature={CAP.voicePrompts}
                    icon={Volume2}
                    title={t.headsets.voicePrompts}
                    description={t.headsets.voicePromptsDescription}
                    verifyBadge={readbackBadge(CAP.voicePrompts)}
                    value={voicePrompts}
                    disabled={disabled}
                    onChange={(next) => {
                      setVoicePrompts(next);
                      void apply(
                        { voicePrompts: next },
                        t.headsets.voicePrompts,
                        next ? t.headsets.voicePromptsOn : t.headsets.voicePromptsOff,
                      ).then(({ ok }) => {
                        if (!ok) setVoicePrompts((current) => !current);
                      });
                    }}
                  />
                )}

                {has(CAP.anc) && (
                  <HeadsetChoiceRow
                    feature={CAP.anc}
                    icon={Headphones}
                    title={t.headsets.ancMode}
                    options={t.headsets.ancOptions}
                    selectedIndex={ancMode}
                    verifyBadge={readbackBadge(CAP.anc)}
                    disabled={disabled}
                    onSelect={(index, label) => {
                      const previous = ancMode;
                      setAncMode(index);
                      void apply(
                        { ancMode: index },
                        t.headsets.ancMode,
                        t.headsets.ancApplied(label),
                      ).then(({ ok }) => {
                        if (!ok) setAncMode(previous);
                      });
                    }}
                  />
                )}

                {has(CAP.ancStartupMode) && (
                  <HeadsetChoiceRow
                    feature={CAP.ancStartupMode}
                    icon={Power}
                    title={t.headsets.ancStartupMode}
                    options={t.headsets.ancStartupOptions}
                    selectedIndex={ancStartupMode}
                    verifyBadge={readbackBadge(CAP.ancStartupMode)}
                    disabled={disabled}
                    onSelect={(index, label) => {
                      const previous = ancStartupMode;
                      setAncStartupMode(index);
                      void apply(
                        { ancStartupMode: index },
                        t.headsets.ancStartupMode,
                        t.headsets.ancStartupApplied(label),
                      ).then(({ ok }) => {
                        if (!ok) setAncStartupMode(previous);
                      });
                    }}
                  />
                )}

                {has(CAP.ancButtonModes) && (
                  <div data-feature={CAP.ancButtonModes} className="hs-choice-block">
                    <div className="hs-slider-head">
                      <span className="hs-slider-name">
                        <Headphones size={13} strokeWidth={1.9} aria-hidden="true" />
                        <span>{t.headsets.ancButtonModes}</span>
                        <VerifyPill badge={readbackBadge(CAP.ancButtonModes)} />
                      </span>
                    </div>
                    <div className="hub-choice-row">
                      {(["off", "anc", "ambient"] as const).map((key, idx) => (
                        <button
                          key={key}
                          type="button"
                          className={`hub-choice${ancButtonModes[key] ? " is-active" : ""}`}
                          disabled={disabled}
                          aria-pressed={ancButtonModes[key]}
                          onClick={() => {
                            setAncButtonModes((cur) => {
                              const next = { ...cur, [key]: !cur[key] };
                              return next.off || next.anc || next.ambient ? next : cur;
                            });
                          }}
                        >
                          {t.headsets.ancOptions[idx]}
                        </button>
                      ))}
                      <button
                        type="button"
                        className="om-btn is-sm"
                        disabled={disabled}
                        onClick={() => {
                          void apply(
                            { ancButtonModes },
                            t.headsets.ancButtonModes,
                            t.headsets.ancButtonApplied,
                          );
                        }}
                      >
                        {t.headsets.ancButtonApply}
                      </button>
                    </div>
                  </div>
                )}

                {has(CAP.btCallVolume) && (
                  <HeadsetChoiceRow
                    feature={CAP.btCallVolume}
                    icon={Headphones}
                    title={t.headsets.btCallVolume}
                    options={t.headsets.btCallVolumeOptions}
                    selectedIndex={btCallVolume}
                    verifyBadge={readbackBadge(CAP.btCallVolume)}
                    disabled={disabled}
                    onSelect={(index, label) => {
                      const previous = btCallVolume;
                      setBtCallVolume(index);
                      void apply(
                        { btCallVolume: index },
                        t.headsets.btCallVolume,
                        t.headsets.btCallVolumeApplied(label),
                      ).then(({ ok }) => {
                        if (!ok) setBtCallVolume(previous);
                      });
                    }}
                  />
                )}

                {has(CAP.notificationSound) && (
                  <div data-feature={CAP.notificationSound} className="hs-choice-block">
                    <div className="hs-slider-head">
                      <span className="hs-slider-name">
                        <Volume2 size={13} strokeWidth={1.9} aria-hidden="true" />
                        <span>{t.headsets.notificationSound}</span>
                        <VerifyPill badge={{ status: "no-readback", text: t.headsets.noReadback }} />
                      </span>
                    </div>
                    <div className="hub-choice-row">
                      {[0, 1].map((soundId) => (
                        <button
                          key={soundId}
                          type="button"
                          className="hub-choice"
                          disabled={disabled}
                          onClick={() => {
                            void apply(
                              { notificationSound: soundId },
                              t.headsets.notificationSound,
                              t.headsets.notificationSoundPlayed(soundId),
                            );
                          }}
                        >
                          {t.headsets.notificationSoundPlay(soundId)}
                        </button>
                      ))}
                    </div>
                  </div>
                )}

                {has(CAP.chatmix) && (
                  <div data-feature={CAP.chatmix} className="hs-slider">
                    <div className="hs-slider-head">
                      <span className="hs-slider-name">
                        <Gamepad2 size={13} strokeWidth={1.9} aria-hidden="true" />
                        <span>{t.headsets.chatmix}</span>
                      </span>
                      <strong className="hs-slider-val">
                        {headset.chatmix === null
                          ? t.headsets.chatmixUnavailable
                          : String(headset.chatmix)}
                      </strong>
                    </div>
                    <div className="hub-chatmix">
                      <div className="hub-chatmix-track">
                        <span
                          className="hub-chatmix-fill"
                          style={{
                            width: `${headset.chatmix === null ? 0 : (headset.chatmix / 128) * 100}%`,
                          }}
                        />
                      </div>
                      <div className="hub-chatmix-labels">
                        <span>{t.headsets.chatmixGame}</span>
                        <span>{t.headsets.chatmixChat}</span>
                      </div>
                    </div>
                    <span className="hs-slider-hint">{t.headsets.chatmixHint}</span>
                  </div>
                )}
              </div>
            </HeadsetSection>
          </div>
        </>
      ) : (
        <p className="hub-control-hint hub-headset-note">
          <MessageSquare size={14} strokeWidth={1.9} aria-hidden="true" />
          {t.headsets.batteryOnly}
        </p>
      )}

      {unavailable.length > 0 && (
        <details className="hs-driver-notes">
          <summary>
            {ru ? "Недоступно в текущем драйвере" : "Unavailable in this driver"} ·{" "}
            {unavailable.length}
          </summary>
          <p>{unavailable.map((item) => item.label[langIdx]).join(" · ")}</p>
        </details>
      )}
    </article>
  );
}

export function HeadsetPanel({
  active = true,
  snapshot,
  onSnapshot,
  notify,
  selectedHeadsetId,
  connected,
}: {
  snapshot: HubSnapshot;
  onSnapshot: (snapshot: HubSnapshot) => void;
  notify: Notify;
  active?: boolean;
  selectedHeadsetId: string | null;
  connected: boolean;
}): ReactNode {
  const t = useHubT();
  const ru = useHubLocale() === "ru";
  const headset = snapshot.headsets.find((entry) => entry.id === selectedHeadsetId);
  const [savedStates, setSavedStates] = useState<Record<string, SavedHeadsetState> | null>(null);

  useEffect(() => {
    let alive = true;
    void getHeadsetStates()
      .then((states) => {
        if (alive) setSavedStates(states ?? {});
      })
      .catch((error: unknown) => {
        if (!alive) return;
        setSavedStates({});
        notify("info", t.headsets.savedUnavailable(errorMessage(error)));
      });
    return () => {
      alive = false;
    };
  }, [notify, t]);

  return (
    <section className="hub-page is-detail" aria-label={t.headsets.title}>
      {headset ? (
        <HeadsetCard
          active={active}
          key={headset.id}
          headset={headset}
          controls={snapshot.headsetControls?.[headset.id]}
          saved={savedStates === null ? null : savedStates[headset.id] ?? null}
          onSnapshot={onSnapshot}
          notify={notify}
        />
      ) : (
        <div className="hub-empty" role="status">
          <Headphones size={26} strokeWidth={1.6} aria-hidden="true" />
          <strong>
            {connected
              ? ru
                ? "Настройки гарнитуры недоступны"
                : "Headset controls unavailable"
              : ru
                ? "Гарнитура не на связи"
                : "Headset offline"}
          </strong>
          <p>
            {connected
              ? ru
                ? "Доступен только уровень заряда. Попробуйте обновить устройства."
                : "Only battery data is available. Try refreshing devices."
              : ru
                ? "Включите гарнитуру и проверьте подключение к приёмнику."
                : "Turn on the headset and check its connection to the receiver."}
          </p>
          <p>
            {ru
              ? "Микшер и микрофон Windows доступны на соседних вкладках."
              : "The Mixer and Microphone tabs still offer Windows audio controls."}
          </p>
        </div>
      )}
    </section>
  );
}
