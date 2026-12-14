import { mergePointers, resolveHeadset } from "./discovery";
import { usePointers } from "./usePointers";
import { mergeGamepads } from "../gamepad/api";
import { useGamepads } from "../gamepad/useGamepads";
import { GamepadPanel } from "../gamepad/GamepadPanel";
import type { GamepadInfo, GamepadTab } from "../gamepad/types";
import { mouseControls, availableHeadsetControls } from "./automaticMap";
import { deviceLayout, type Section } from "./deviceLayouts";
import type { MapSelection } from "./DeviceMap";
import { mergeWirelessDevices } from "./api";
import {
  AlertTriangle,
  ArrowLeft,
  AudioLines,
  CheckCircle2,
  Gamepad2,
  Headphones,
  Info,
  Keyboard,
  Mouse,
  Settings,
  type LucideIcon,
} from "lucide-react";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { useKeyboardCards } from "../features/keyboard-tools/useKeyboardCards";
import type { KeyboardToolsTab } from "../features/keyboard-tools/KeyboardToolsPanel";
import { hardwareId } from "../features/keyboard-tools/keyboards";

const KeyboardToolsPanel = lazy(() =>
  import("../features/keyboard-tools/KeyboardToolsPanel").then((m) => ({ default: m.KeyboardToolsPanel })),
);
const MacrosHotkeysView = lazy(() =>
  import("../features/keyboard-tools/MacrosHotkeysView").then((m) => ({ default: m.MacrosHotkeysView })),
);
import { App } from "../app/App";
import { useControl } from "../app/useControl";
import * as control from "../device/controller";
import { AppIconMark } from "../features/devices/AppIconMark";
import { getHubDevPreview } from "../features/devices/hub-dev-preview";
import { buildHubManagedContext, isHubManagedHubDevice, mergeHubCards } from "../features/devices/hub-managed";
import { loadInterfacePreferences, interfaceThemeSlug } from "../features/settings/interface-preferences";
import {
  clampPercent,
  emptySnapshot,
  errorMessage,
  getHubSnapshot,
  isTauriRuntime,
  refreshDevices,
  subscribeHubSnapshot,
  toggleBatteryWidget,
} from "./api";
import { AudioPanel } from "./AudioPanel";
import { HeadsetPanel } from "./HeadsetPanel";
import { HubLocaleContext, hubLocaleFromInterface, hubMessages } from "./i18n";
import { MxMousePanel } from "./MxMousePanel";
import { DeviceSummary, OverviewPanel } from "./OverviewPanel";
import { SettingsPanel } from "./SettingsPanel";
import { TitleBar } from "./TitleBar";
import { AsciiBackdrop } from "../shared/AsciiBackdrop";
import { UpdatePrompt } from "../update/UpdatePrompt";
import { FeedbackHost } from "../feedback";
import type {
  HubSnapshot,
  Notify,
  NotifyKind,
  UnifiedWirelessDevice,
} from "./types";

/** Single-screen navigation state: Home devices grid or one full-screen detail view. */
type HubView =
  | { kind: "home" }
  | { kind: "headset"; key: string; headsetId: string | null }
  | { kind: "mx"; key: string; pointerId?: string }
  | { kind: "gamepad"; key: string; gamepadId: string }
  | { kind: "keyboard"; key: string; name: string; sourceId?: string; vidPid?: string }
  | { kind: "macros"; key: string; name: string; vidPid?: string; returnTo?: HubView }
  | { kind: "gaming"; mode: "connect" }
  | { kind: "gaming"; mode: "device"; key: string; name: string; deviceKind: string; openMouseIndex?: number }
  | { kind: "audio" }
  | { kind: "settings" };

interface ToastEntry {
  id: number;
  kind: NotifyKind;
  message: string;
}

interface DetailMeta {
  icon: LucideIcon;
  title: string;
  subtitle: string;
  selectedName: string | null;
}

function ToastGlyph({ kind }: { kind: NotifyKind }): ReactNode {
  if (kind === "success") return <CheckCircle2 size={16} strokeWidth={2} aria-hidden="true" />;
  if (kind === "error") return <AlertTriangle size={16} strokeWidth={2} aria-hidden="true" />;
  return <Info size={16} strokeWidth={2} aria-hidden="true" />;
}

function gamingDetailIcon(deviceKind?: string): LucideIcon {
  switch (deviceKind?.toLowerCase()) {
    case "mouse":
      return Mouse;
    case "keyboard":
      return Keyboard;
    default:
      return Gamepad2;
  }
}

export function HubShell(): ReactNode {
  const controlSnapshot = useControl();
  const interfaceLocale = controlSnapshot.preferences.locale;
  const reducedMotion = controlSnapshot.preferences.reducedMotion;
  const locale = hubLocaleFromInterface(interfaceLocale);
  const t = hubMessages(locale);

  const [snapshot, setSnapshot] = useState<HubSnapshot>(() => emptySnapshot());
  const [loading, setLoading] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [view, setView] = useState<HubView>({ kind: "home" });
  const [section, setSection] = useState<Section>("headset");
  const [mxTab, setMxTab] = useState<"buttons" | "tracking" | "macros" | "test">("buttons");
  const [gamepadTab, setGamepadTab] = useState<GamepadTab>("overview");
  const [active, setActive] = useState(7);
  const selection: MapSelection = {
    active,
    choose: point => {
      setActive(point.id);
      setSection(point.section);
      if (point.section === "buttons" || point.section === "tracking") {
        setMxTab(point.section);
      } else if (point.section === "controls") {
        setGamepadTab("overview");
      } else if (point.section === "lighting") {
        setGamepadTab("lighting");
      } else if (point.section === "triggers") {
        setGamepadTab("triggers");
      } else if (point.section === "calibration") {
        setGamepadTab("sticks");
      } else if (point.section === "mapping") {
        setGamepadTab("mapping");
      }
      if (point.target) requestAnimationFrame(() => {
        const row = document.querySelector<HTMLElement>(`.gear-workspace [data-feature~="${CSS.escape(point.target ?? "")}"]`);
        row?.scrollIntoView({ block: "nearest" });
        row?.querySelector<HTMLElement>("input, button")?.focus({ preventScroll: true });
      });
    },
  };
  const [widgetVisible, setWidgetVisible] = useState(false);
  const [widgetBusy, setWidgetBusy] = useState(false);
  const [toasts, setToasts] = useState<ToastEntry[]>([]);
  const toastId = useRef(0);
  const toastTimers = useRef<number[]>([]);

  const devPreview = useMemo(() => (import.meta.env.DEV ? getHubDevPreview() : null), []);
  const effectiveSnapshot = devPreview ? devPreview.snapshot : snapshot;
  const rawPointers = usePointers(snapshot.updatedAtMs);
  const pointers = useMemo(
    () => devPreview
      ? {
          ...rawPointers,
          mice: devPreview.pointers,
          loading: false,
          error: null,
        }
      : rawPointers,
    [devPreview, rawPointers],
  );
  const rawGamepads = useGamepads(snapshot.updatedAtMs);
  const [previewGamepads, setPreviewGamepads] = useState<GamepadInfo[] | null>(null);
  const effectiveGamepads = useMemo(
    () => (devPreview ? (previewGamepads ?? devPreview.gamepads) : (rawGamepads.gamepads ?? [])),
    [devPreview, previewGamepads, rawGamepads.gamepads],
  );
  const effectiveSidebarDevices = devPreview && controlSnapshot.devices.length === 0
    ? devPreview.sidebarDevices
    : controlSnapshot.devices;
  const hubContext = useMemo(
    () => buildHubManagedContext(devPreview ? true : isTauriRuntime(), effectiveSnapshot, pointers.mice ?? []),
    [devPreview, effectiveSnapshot, pointers.mice],
  );
  const { devices: hubCards, openMouseByKey } = useMemo(
    () => mergeHubCards(
      mergeGamepads(
        mergePointers(mergeWirelessDevices(effectiveSnapshot), pointers.mice ?? []),
        effectiveGamepads,
      ),
      effectiveSidebarDevices,
      hubContext,
      { status: controlSnapshot.status, keyboard: controlSnapshot.keyboard },
    ),
    [effectiveSnapshot, pointers.mice, effectiveGamepads, effectiveSidebarDevices, controlSnapshot.status, controlSnapshot.keyboard, hubContext],
  );
  const keyboards = useKeyboardCards(hubCards, effectiveSidebarDevices, openMouseByKey);
  const { devices } = keyboards;
  // Even an offline receiver offers the Windows mixer and microphone tabs.
  const hasHeadset = devices.some(d => d.headsetId || d.kind.toLowerCase() === "headset");
  const [audioRefresh, setAudioRefresh] = useState(0);
  const previous = useRef<HubView>({kind:"home"});
  const [settingsPage, setSettingsPage] = useState<"general" | "controls" | "advanced">("general");
  const [keyboardTab, setKeyboardTab] = useState<KeyboardToolsTab>("tester");

  const { onlineCount, lowestPercent } = useMemo(() => {
    let online = 0;
    let lowest: number | null = null;
    for (const device of devices) {
      if (device.connected) online += 1;
      if (device.connected && device.percent !== null && !device.charging) {
        const clamped = clampPercent(device.percent);
        if (lowest === null || clamped < lowest) lowest = clamped;
      }
    }
    return { onlineCount: online, lowestPercent: lowest };
  }, [devices]);

  const notify = useCallback<Notify>((kind, message) => {
    const id = ++toastId.current;
    setToasts((list) => [...list, { id, kind, message }].slice(-4));
    const timer = window.setTimeout(() => {
      setToasts((list) => list.filter((entry) => entry.id !== id));
    }, 4200);
    toastTimers.current.push(timer);
  }, []);

  useEffect(() => {
    const timers = toastTimers.current;
    return () => {
      for (const timer of timers) window.clearTimeout(timer);
    };
  }, []);

  // The theme lives in the shared interface preferences; apply the saved one
  // before the first paint of hub panels so no view flashes the default scheme.
  useEffect(() => {
    try {
      const preferences = loadInterfacePreferences(window.localStorage);
      document.documentElement.dataset.interfaceTheme = interfaceThemeSlug(preferences.theme);
    } catch {
      // Storage blocked: theme-init.js already set a usable default.
    }
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlisten: UnlistenFn | null = null;
    void subscribeHubSnapshot((next) => {
      if (disposed) return;
      setSnapshot(next);
      setLoading(false);
    })
      .then((off) => {
        if (disposed) off();
        else unlisten = off;
      })
      .catch((error: unknown) => {
        if (!disposed) console.warn("Hub snapshot subscription failed:", errorMessage(error));
      });
    void getHubSnapshot()
      .then((next) => {
        if (disposed) return;
        setSnapshot(next);
        setLoading(false);
      })
      .catch((error: unknown) => {
        if (disposed) return;
        setLoading(false);
        notify("error", t.overview.snapshotFailed(errorMessage(error)));
      });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [notify, t]);

  const handleRefresh = useCallback((): void => {
    if (!isTauriRuntime()) {
      notify("info", t.overview.refreshNeedsApp);
      return;
    }
    if (view.kind === "audio" || (view.kind === "headset" && section !== "headset")) {
      setAudioRefresh(n => n + 1);
      return;
    }
    keyboards.refresh();
    pointers.refresh();
    rawGamepads.refresh();
    if (view.kind === "mx") return;
    setRefreshing(true);
    void refreshDevices()
      .then((next) => {
        setSnapshot(next);
        notify("success", t.overview.refreshed);
      })
      .catch((error: unknown) => notify("error", t.overview.refreshFailed(errorMessage(error))))
      .finally(() => setRefreshing(false));
  }, [notify, t, view.kind, section, pointers.refresh, keyboards.refresh]);

  const openKeyboardTools = useCallback((key: string, name: string): void => {
    const source = keyboards.sources.get(key);
    setKeyboardTab("tester");
    setView({ kind: "keyboard", key, name, sourceId: source?.id,
      vidPid: source?.vidPid ?? keyboards.vendorIds.get(key) });
  }, [keyboards.sources, keyboards.vendorIds]);

  const handleSelectDevice = useCallback((device: UnifiedWirelessDevice): void => {
    if (device.headsetId || device.kind.toLowerCase() === "headset") {
      setSection("headset");
      setActive(7);
      setView({ kind: "headset", key: device.key, headsetId: device.headsetId });
    } else if (device.gamepadId || device.kind.toLowerCase() === "controller") {
      setSection("controls");
      setGamepadTab("overview");
      setActive(101);
      setView({ kind: "gamepad", key: device.key, gamepadId: device.gamepadId ?? device.key });
    } else if (device.kind.toLowerCase() === "keyboard" && !openMouseByKey.has(device.key)) {
      openKeyboardTools(device.key, device.name);
    } else if (device.pointerId || (device.kind === "mouse" && /\bMX\s/i.test(device.model)) || isHubManagedHubDevice(device, hubContext)) {
      setSection("buttons");
      setMxTab("buttons");
      setActive(82);
      setView({ kind: "mx", key: device.key, pointerId: device.pointerId });
    } else {
      const openMouseIndex = openMouseByKey.get(device.key);
      if (openMouseIndex !== undefined) {
        void control.openDeviceOverview(openMouseIndex);
      }
      setView({
        kind: "gaming",
        mode: "device",
        key: device.key,
        name: device.name,
        deviceKind: device.kind,
        openMouseIndex,
      });
    }
  }, [hubContext, openMouseByKey, openKeyboardTools]);

  const handleAddDevice = useCallback((): void => {
    setView({ kind: "gaming", mode: "connect" });
  }, []);

  const handleBackToHome = useCallback((): void => {
    setView({ kind: "home" });
  }, []);

  function handleToggleSettings(): void {
    if (view.kind === "settings") {
      setView(previous.current);
      return;
    }
    previous.current = view;
    setSettingsPage("general");
    setView({kind:"settings"});
  }

  function openSystemAudio(): void {
    setSection("audio");
    setView({kind:"audio"});
  }



  const handleToggleWidget = useCallback((): void => {
    setWidgetBusy(true);
    void toggleBatteryWidget()
      .then((visible) => {
        setWidgetVisible(visible);
        notify("success", visible ? t.settings.widgetVisible : t.settings.widgetHidden);
      })
      .catch((error: unknown) => notify("error", t.settings.widgetFailed(errorMessage(error))))
      .finally(() => setWidgetBusy(false));
  }, [notify, t]);

  useEffect(() => {
    const onOpenGamepad = (event: Event): void => {
      const gp = (event as CustomEvent<GamepadInfo>).detail;
      if (!gp) return;
      setSection("controls");
      setGamepadTab("overview");
      setActive(101);
      setView({ kind: "gamepad", key: gp.batteryKey ?? gp.id, gamepadId: gp.id });
    };
    window.addEventListener("gearpulse:open-gamepad", onOpenGamepad);
    return () => window.removeEventListener("gearpulse:open-gamepad", onOpenGamepad);
  }, []);

  const selected = view.kind === "headset"
    ? resolveHeadset(devices, view)
    : view.kind === "mx" || view.kind === "gamepad" || (view.kind === "gaming" && view.mode === "device") || (view.kind === "keyboard" && view.key)
      ? devices.find(entry =>
          entry.key === view.key
          || (view.kind === "mx" && view.pointerId && entry.pointerId === view.pointerId)
          || (view.kind === "gamepad" && entry.gamepadId === view.gamepadId))
      : undefined;
  const selectedGamepad = view.kind === "gamepad"
    ? (selected?.gamepad ?? effectiveGamepads.find((gp) => gp.id === view.gamepadId))
    : undefined;
  const detailInfo = useMemo<DetailMeta | null>(() => {
    if (view.kind === "home") return null;
    if (view.kind === "gamepad") {
      const title = selectedGamepad?.name ?? selected?.name ?? t.overview.kindController;
      return {
        icon: Gamepad2,
        title,
        subtitle: t.devices.gamepadSubtitle,
        selectedName: selectedGamepad?.detectedModel ?? selected?.model ?? null,
      };
    }
    if (view.kind === "keyboard") {
      const title = selected?.name ?? view.name ?? t.keyboardTools.hubTitle;
      return {
        icon: Keyboard,
        title,
        subtitle: t.keyboardTools.hubSubtitle,
        selectedName: selected?.model ?? null,
      };
    }
    if (view.kind === "macros") {
      return {
        icon: Mouse,
        title: `${view.name} · ${t.keyboardTools.macrosFromMouse}`,
        subtitle: t.keyboardTools.remapSubtitle,
        selectedName: view.name,
      };
    }
    if (view.kind === "headset") {
      const title = selected?.name ?? t.devices.headsets;
      return {
        icon: Headphones,
        title,
        subtitle: t.devices.headsetSubtitle,
        selectedName: title,
      };
    }
    if (view.kind === "mx") {
      const title = selected?.name ?? t.devices.mx;
      return {
        icon: Mouse,
        title,
        subtitle: t.devices.mxSubtitle,
        selectedName: selected?.model ?? null,
      };
    }
    if (view.kind === "audio") {
      return {
        icon: AudioLines,
        title: t.audio.title,
        subtitle: t.devices.audioSubtitle,
        selectedName: null,
      };
    }
    if (view.kind === "settings") {
      return {
        icon: Settings,
        title: t.settings.title,
        subtitle: t.devices.settingsSubtitle,
        selectedName: null,
      };
    }
    if (view.mode === "connect") {
      return {
        icon: Gamepad2,
        title: t.overview.addDeviceTitle,
        subtitle: "",
        selectedName: null,
      };
    }
    return {
      icon: gamingDetailIcon(view.deviceKind),
      title: selected?.name ?? view.name,
      subtitle: "",
      selectedName: view.name,
    };
  }, [selected, t, view]);

  const ru = locale === "ru";
  const headset = effectiveSnapshot.headsets.find(h => h.id === selected?.headsetId);
  const headsetPoints = view.kind === "headset"
    ? availableHeadsetControls(headset, headset && effectiveSnapshot.headsetControls?.[headset.id]?.frequencies)
    : undefined;
  const hasEq = headsetPoints?.some(point => point.target?.startsWith("CAP_EQUALIZER"));
  const tabs: [Section, string, number][] = view.kind === "mx" ? [
    ["buttons", ru ? "Кнопки" : "Buttons", 82],
    ["tracking", ru ? "DPI и прокрутка" : "DPI & scroll", -3],
  ] : [
    ["headset", hasEq ? t.devices.headsetTabControls : t.overview.kindHeadset, 7],
    ["audio", ru ? "Микшер" : "Mixer", 2],
    ["voice", ru ? "Микрофон" : "Microphone", 5],
  ];
  const pointer = view.kind === "mx" ? pointers.mice?.find(m => m.id === (selected?.pointerId ?? view.pointerId)) : undefined;
  if (pointer) selection.controls = mouseControls(pointer);
  if (headsetPoints) selection.controls = headsetPoints;
  const availableTabs = tabs.filter(([id]) => {
    if (view.kind === "audio") return id !== "headset";
    if (!pointer) return true;
    if (id === "buttons") return pointer.buttons.length > 0 || pointer.thumbWheelInvert !== null;
    return pointer.dpi !== null || pointer.smartShiftSupported || pointer.hiResScroll !== null ||
      pointer.invertScroll !== null || pointer.thumbWheelInvert !== null || pointer.hostCount > 0;
  });
  const mxTabItems: Array<["buttons" | "tracking" | "macros" | "test", string, number]> = view.kind === "mx"
    ? [
        ...availableTabs.map(([id, title, point]) => [id as "buttons" | "tracking", title, point] as ["buttons" | "tracking", string, number]),
        ["macros", t.keyboardTools.macrosFromMouse, 82],
        ...(pointer ? [["test", t.devices.tabHardwareTest, -3] as ["test", string, number]] : []),
      ]
    : [];
  const visibleMxTab: "buttons" | "tracking" | "macros" | "test" = mxTabItems.some(([id]) => id === mxTab)
    ? mxTab
    : mxTabItems[0]?.[0] ?? "buttons";
  const visibleSection = availableTabs.some(([id]) => id === section) ? section : availableTabs[0]?.[0] ?? section;
  if (selected && !deviceLayout(selected) && selection.controls && !selection.controls.some(point => point.id === active)) {
    selection.active = selection.controls.find(point => point.section === visibleSection)?.id ?? active;
  }
  const summary = selected ? (
    <DeviceSummary selection={selection} key={selected.key} device={selected} onSnapshot={setSnapshot} notify={notify} />
  ) : null;

  const DetailIcon = detailInfo?.icon ?? Gamepad2;
  const settingsTabs = [
    ["general", ru ? "Основные" : "General"],
    ["controls", ru ? "Управление" : "Controls"],
    ["advanced", ru ? "Сервис" : "Advanced"],
  ] as const;

  return (
    <HubLocaleContext.Provider value={locale}>
      <div className="hub-shell">
        <AsciiBackdrop reducedMotion={reducedMotion} />
        <TitleBar
          onlineCount={onlineCount}
          totalCount={devices.length}
          lowestPercent={lowestPercent}
          loading={loading}
          settingsOpen={view.kind === "settings"}
          onSettings={handleToggleSettings}
          refreshing={view.kind === "mx" ? pointers.loading : refreshing}
          widgetVisible={widgetVisible}
          widgetBusy={widgetBusy}
          onRefresh={handleRefresh}
          onToggleWidget={handleToggleWidget}
        />

        <main className="hub-main">
          {/* Home screen: All Devices grid. Kept mounted via [hidden] alongside the
              embedded gaming workspace so active HID sessions never drop. */}
          <div className="hub-view" hidden={view.kind !== "home"}>
            <OverviewPanel
              snapshot={effectiveSnapshot}
              devices={devices}
              loading={devPreview ? false : loading}
              refreshing={refreshing}
              onRefresh={handleRefresh}
              onSelectDevice={handleSelectDevice}
              onAddDevice={handleAddDevice}
              onSystemAudio={hasHeadset ? undefined : openSystemAudio}
            />
          </div>

          {view.kind !== "home" && detailInfo !== null ? (
            <header className="hub-detail-header">
              <div className="hub-detail-inner">
                <div className="hub-detail-left">
                  <button
                    type="button"
                    className="hub-detail-back"
                    onClick={
                      view.kind === "settings"
                        ? handleToggleSettings
                        : view.kind === "macros" && view.returnTo
                          ? () => {
                              if (view.returnTo) setView(view.returnTo);
                            }
                          : handleBackToHome
                    }
                  >
                    <ArrowLeft size={15} strokeWidth={2} aria-hidden="true" />
                    <span>
                      {(view.kind === "settings" && previous.current.kind !== "home") || (view.kind === "macros" && view.returnTo)
                        ? (ru ? "Назад" : "Back")
                        : t.devices.backToAll}
                    </span>
                  </button>
                  <span className="hub-detail-sep" aria-hidden="true" />
                  <div className="hub-detail-identity">
                    {view.kind === "gaming" && view.mode === "connect" ? (
                      <AppIconMark size={30} />
                    ) : (
                      <span className="hub-detail-icon" aria-hidden="true">
                        <DetailIcon size={15} strokeWidth={1.9} />
                      </span>
                    )}
                    <div className="hub-detail-titles">
                      <span className="hub-detail-title" title={detailInfo.title}>
                        {summary && view.kind === "mx" ? t.overview.kindMouse
                          : summary && view.kind === "headset" ? t.overview.kindHeadset : detailInfo.title}
                      </span>
                    </div>
                  </div>
                </div>

                <div className="hub-detail-actions">
                  {view.kind === "mx" && mxTabItems.length > 1 ? (
                    <div className="hub-detail-segment" role="tablist" aria-label={detailInfo.title}>
                      {mxTabItems.map(([id, title, point]) => (
                        <button key={id} type="button" role="tab" aria-selected={visibleMxTab === id}
                          className={"hub-detail-seg-btn" + (visibleMxTab === id ? " is-active" : "")}
                          onClick={() => {
                            setMxTab(id);
                            if (id === "buttons" || id === "tracking") setSection(id);
                            setActive(point);
                          }}>
                          {title}
                        </button>
                      ))}
                    </div>
                  ) : null}

                  {(view.kind === "headset" || view.kind === "audio") && availableTabs.length > 1 ? (
                    <div className="hub-detail-segment" role="tablist" aria-label={detailInfo.title}>
                      {availableTabs.map(([id, title, point]) => (
                        <button key={id} type="button" role="tab" aria-selected={visibleSection === id}
                          className={"hub-detail-seg-btn" + (visibleSection === id ? " is-active" : "")}
                          onClick={() => {setSection(id); setActive(point);}}>
                          {title}
                        </button>
                      ))}
                    </div>
                  ) : null}

                  {view.kind === "settings" && (
                    <div className="hub-detail-segment" role="group" aria-label={detailInfo.title}>
                      {settingsTabs.map(([id, title]) => (
                        <button key={id} type="button" aria-pressed={settingsPage === id}
                          className={"hub-detail-seg-btn" + (settingsPage === id ? " is-active" : "")}
                          onClick={() => setSettingsPage(id)}>{title}</button>
                      ))}
                    </div>
                  )}

                  {view.kind === "keyboard" && (
                    <div className="hub-detail-segment" role="tablist" aria-label={detailInfo.title}>
                      {([
                        ["tester", t.keyboardTools.tabTester],
                        ["remap", t.keyboardTools.tabRemap],
                        ["scripts", t.keyboardTools.tabScripts],
                      ] as const).map(([id, label]) => (
                        <button
                          key={id}
                          type="button"
                          role="tab"
                          aria-selected={keyboardTab === id}
                          className={"hub-detail-seg-btn" + (keyboardTab === id ? " is-active" : "")}
                          onClick={() => setKeyboardTab(id)}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  )}

                  {view.kind === "gamepad" && (
                    <div className="hub-detail-segment" role="tablist" aria-label={detailInfo.title}>
                      {([
                        ["overview", t.gamepad.tabOverview],
                        ["lighting", t.gamepad.tabLighting],
                        ["triggers", t.gamepad.tabTriggers],
                        ["sticks", t.gamepad.tabSticks],
                        ["mapping", t.gamepad.tabMapping],
                        ["vendor", t.gamepad.tabVendor],
                      ] as const).map(([id, label]) => (
                        <button
                          key={id}
                          type="button"
                          role="tab"
                          aria-selected={gamepadTab === id}
                          className={"hub-detail-seg-btn" + (gamepadTab === id ? " is-active" : "")}
                          onClick={() => setGamepadTab(id)}
                        >
                          {label}
                        </button>
                      ))}
                    </div>
                  )}

                  {view.kind === "gaming" && view.mode === "device" && view.deviceKind.toLowerCase() === "keyboard" && (
                    <button
                      type="button"
                      className="om-btn is-sm"
                      onClick={() => openKeyboardTools(view.key, view.name)}
                    >
                      <Keyboard size={14} aria-hidden="true" />
                      {t.keyboardTools.openFromDevice}
                    </button>
                  )}

                  {view.kind === "gaming" && view.mode === "device" && view.deviceKind.toLowerCase() === "mouse" && (
                    <button
                      type="button"
                      className="om-btn is-sm"
                      onClick={() => {
                        const sidebarDev = effectiveSidebarDevices.find((d) => d.index === view.openMouseIndex);
                        const vidPid = sidebarDev ? hardwareId(sidebarDev.vendorId, sidebarDev.productId) : undefined;
                        setView({
                          kind: "macros",
                          key: view.key,
                          name: view.name,
                          vidPid,
                          returnTo: view,
                        });
                      }}
                    >
                      <Mouse size={14} aria-hidden="true" />
                      {t.keyboardTools.macrosFromMouse}
                    </button>
                  )}
                </div>
              </div>
            </header>
          ) : null}

          <div className="hub-detail-body" hidden={view.kind === "home"}>
            {view.kind === "headset" || view.kind === "mx" ? (
              <div className="hub-view" key={view.kind}>
                <div className={summary ? "gear-workspace" : undefined}>
                  {summary}
                  {view.kind === "mx" ? (
                    <MxMousePanel
                      selection={selection}
                      editingButtons={visibleMxTab === "buttons"}
                      activeTab={visibleMxTab}
                      controlSnapshot={controlSnapshot}
                      batteryPercent={selected?.percent ?? null}
                      notify={notify}
                      selectedName={detailInfo?.selectedName ?? null}
                      pointers={pointers}
                      pointerId={selected?.pointerId ?? view.pointerId}
                    />
                  ) : (
                    <div className="studio-body">
                    <div hidden={section !== "headset"}>
                    <HeadsetPanel
                      snapshot={effectiveSnapshot}
                      onSnapshot={setSnapshot}
                      notify={notify}
                      selectedHeadsetId={selected?.headsetId ?? null}
                      connected={selected?.connected ?? false}
                      active={section === "headset"}
                    />
                    </div>
                    {section !== "headset" && <AudioPanel notify={notify} refresh={audioRefresh}
                      voiceDevice={section === "voice" ? selected ?? null : undefined} />}
                    </div>
                  )}
                </div>
              </div>
            ) : null}

            {view.kind === "audio" ? (
              <div className="hub-view">
                <AudioPanel notify={notify} refresh={audioRefresh} voiceDevice={section === "voice" ? null : undefined} />
              </div>
            ) : null}

            {view.kind === "settings" ? (
              <div className="hub-view" key="settings">
                <SettingsPanel notify={notify} page={settingsPage}
                  showWheel={!pointers.mice?.some(m => m.thumbWheelInvert !== null)} />
              </div>
            ) : null}

            {view.kind === "keyboard" ? (
              <div className="hub-view" key="keyboard-tools">
                <Suspense fallback={null}>
                  <KeyboardToolsPanel
                    activeTab={keyboardTab}
                    initialVidPid={view.vidPid ?? null}
                    initialSourceId={view.sourceId}
                    onSourceChange={id => {
                      const match = devices.find(device => keyboards.sources.get(device.key)?.id === id);
                      if (match) openKeyboardTools(match.key, match.name);
                    }}
                    groups={keyboards.groups}
                    refresh={keyboards.refresh}
                    scanError={keyboards.error}
                    keyboard={controlSnapshot.keyboard}
                    notify={notify}
                  />
                </Suspense>
              </div>
            ) : null}

            {view.kind === "macros" ? (
              <div className="hub-view" key={`macros-${view.key}`}>
                <Suspense fallback={null}>
                  <MacrosHotkeysView initialVidPid={view.vidPid ?? null} notify={notify} />
                </Suspense>
              </div>
            ) : null}

            {view.kind === "gamepad" && selectedGamepad ? (
              <div className="hub-view" key={`gamepad-${selectedGamepad.id}`}>
                <div className={summary ? "gear-workspace" : undefined}>
                  {summary}
                  <GamepadPanel
                    gamepad={selectedGamepad}
                    activeTab={gamepadTab}
                    onUpdatedGamepad={(updated) => {
                      if (devPreview) {
                        setPreviewGamepads((prev) =>
                          (prev ?? devPreview.gamepads).map((g) => (g.id === updated.id ? updated : g)),
                        );
                      } else {
                        rawGamepads.updated(updated);
                      }
                    }}
                    onGamepadsReloaded={(list) => {
                      if (devPreview) setPreviewGamepads(list);
                      else rawGamepads.reloaded(list);
                    }}
                    notify={notify}
                  />
                </div>
              </div>
            ) : null}

            <div className="hub-app-host" hidden={view.kind !== "gaming"}>
              <App
                embedded
                embeddedView={view.kind === "gaming" && view.mode === "connect" ? "connect" : "devices"}
                selectedDeviceName={view.kind === "gaming" && view.mode === "device" ? view.name : null}
                onBackHome={handleBackToHome}
                onDeviceConnected={handleBackToHome}
              />
            </div>
          </div>
        </main>

        <UpdatePrompt />
        <FeedbackHost />
        {toasts.length > 0 ? (
          <div className="hub-toast-stack" role="status" aria-live="polite">
            {toasts.map((toast) => (
              <div key={toast.id} className={`hub-toast is-${toast.kind}`}>
                <span className="hub-toast-icon">
                  <ToastGlyph kind={toast.kind} />
                </span>
                <span className="hub-toast-message">{toast.message}</span>
              </div>
            ))}
          </div>
        ) : null}
      </div>
    </HubLocaleContext.Provider>
  );
}
