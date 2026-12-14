import { displayText } from "../i18n/index";
import { lazy, Suspense, useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import * as control from "../device/controller";
import { ensureDisplayLocale } from "../i18n/index";
import { interfaceThemeSlug } from "../features/settings/interface-preferences";
import { AppSidebar, type DesktopPage } from "./AppSidebar";
import { DevicesHome } from "../features/devices/DevicesHome";
import { OverviewPage } from "../features/devices/OverviewPage";
import { NewsBanner } from "../features/news/NewsBanner";
import { BridgeManualUpdate } from "../features/bridge/BridgeManualUpdate";
import { PendingBar } from "./PendingBar";
import { HelpPanel } from "./HelpPanel";
import { ToastHost } from "./Toasts";
import { useBridgeBatteryReporter } from "../features/bridge/useBridgeBatteryReporter";
import { useBridgeProfileApplier } from "../features/bridge/useBridgeProfileApplier";
import { useControl } from "./useControl";
import { setSoundsEnabled } from "../platform/sound-manager";
import { UiLocaleContext } from "../shared/ui-locale";
import { AsciiBackdrop } from "../shared/AsciiBackdrop";

// Secondary pages and dialogs load on demand: the control panel's first paint
// is the device view, so nothing behind a tab or a button belongs in the
// initial bundle. Each boundary below removed its module from main.js.
const InterfaceSettings = lazy(() =>
  import("../features/settings/InterfaceSettings").then((m) => ({ default: m.InterfaceSettings })));
const HardwareTestPage = lazy(() =>
  import("../features/hardware-test/HardwareTestPage").then((m) => ({ default: m.HardwareTestPage })));
const GamesPage = lazy(() =>
  import("../features/games/GamesPage").then((m) => ({ default: m.GamesPage })));
const CaptureDialog = lazy(() =>
  import("../features/capture/CaptureDialog").then((m) => ({ default: m.CaptureDialog })));
const ShareProfileDialog = lazy(() =>
  import("../features/profiles/ShareProfileDialog").then((m) => ({ default: m.ShareProfileDialog })));
const WhatsNewDialog = lazy(() =>
  import("../features/news/WhatsNewDialog").then((m) => ({ default: m.WhatsNewDialog })));

const SIDEBAR_KEY = "openmouse-sidebar-collapsed-v1";

function initialSidebarCollapsed(): boolean {
  try {
    return localStorage.getItem(SIDEBAR_KEY) === "1";
  } catch {
    return false;
  }
}

export type EmbeddedAppView = "devices" | "connect" | "hardware-test";

export function App({
  embedded = true,
  embeddedView = "devices",
  selectedDeviceName = null,
  onBackHome,
  onDeviceConnected,
}: {
  embedded?: boolean;
  embeddedView?: EmbeddedAppView;
  selectedDeviceName?: string | null;
  onBackHome?: () => void;
  onDeviceConnected?: () => void;
} = {}): ReactNode {
  const snapshot = useControl();
  useBridgeProfileApplier(snapshot);
  useBridgeBatteryReporter(snapshot);
  const panel = useRef<HTMLDivElement>(null);
  const [captureOpen, setCaptureOpen] = useState(false);
  const [shareProfileOpen, setShareProfileOpen] = useState(false);
  const [whatsNewOpen, setWhatsNewOpen] = useState(false);
  const [page, setPage] = useState<DesktopPage>("home");
  const [sidebarCollapsed, setSidebarCollapsed] = useState(initialSidebarCollapsed);
  const { preferences, status } = snapshot;
  const locale = preferences.locale;
  const themeSlug = useMemo(() => interfaceThemeSlug(preferences.theme), [preferences.theme]);
  const showingGames = page === "games";
  const showingSettings = page === "settings" || snapshot.interfaceSettingsOpen;
  const resolvedPage: DesktopPage = showingSettings
    ? "settings"
    : page === "hardware-test"
      ? "hardware-test"
      : showingGames
        ? "games"
        : (status !== null || snapshot.keyboard !== null) && snapshot.deviceView === "device"
          ? "dashboard"
          : "home";

  useEffect(() => {
    try {
      const htmlLang: Record<typeof locale, string> = {
        pt: "pt-BR",
        es: "es",
        fr: "fr",
        de: "de",
        zh: "zh-CN",
        ja: "ja",
        ko: "ko",
        ru: "ru",
        vi: "vi",
        ar: "ar",
        tr: "tr",
        en: "en",
      };
      const nextLang = htmlLang[locale] ?? "en";
      if (document.documentElement.lang !== nextLang) {
        document.documentElement.lang = nextLang;
      }
      const nextDir = locale === "ar" ? "rtl" : "ltr";
      if (document.documentElement.dir !== nextDir) {
        document.documentElement.dir = nextDir;
      }
    } catch {
    }
    // A stored non-English locale resolves its table after first paint;
    // re-render once it arrives instead of sticking on fallback strings.
    void ensureDisplayLocale(locale).then(() => {
      control.refreshInterface();
      window.dispatchEvent(new Event("openmouse-localechange"));
    });
  }, [locale]);

  useEffect(() => {
    try {
      document.documentElement.dataset.interfaceTheme = themeSlug;
    } catch {
    }
  }, [themeSlug]);

  const lastTab = useRef({ page, embeddedView, workspaceTab: snapshot.workspaceTab });
  useEffect(() => {
    if (
      lastTab.current.page === page &&
      lastTab.current.embeddedView === embeddedView &&
      lastTab.current.workspaceTab === snapshot.workspaceTab
    ) {
      return;
    }
    lastTab.current = { page, embeddedView, workspaceTab: snapshot.workspaceTab };
    panel.current?.scrollTo({ top: 0, behavior: preferences.reducedMotion ? "auto" : "smooth" });
  }, [page, embeddedView, snapshot.workspaceTab, preferences.reducedMotion]);

  useEffect(() => {
    setSoundsEnabled(preferences.enabledSounds);
  }, [preferences.enabledSounds]);

  const toggleSidebar = useCallback((): void => {
    setSidebarCollapsed((current) => {
      const next = !current;
      try {
        localStorage.setItem(SIDEBAR_KEY, next ? "1" : "0");
      } catch {
      }
      return next;
    });
  }, []);

  const navigate = useCallback((next: DesktopPage): void => {
    if (next === "settings") {
      control.openInterfaceSettings();
      setPage("settings");
      return;
    }
    control.closeInterfaceSettings();
    if (next === "dashboard") {
      void control.showDeviceDashboard();
      setPage("dashboard");
    } else if (next === "hardware-test") {
      control.showDeviceList();
      setPage("hardware-test");
    } else if (next === "games") {
      control.showDeviceList();
      setPage("games");
    } else {
      control.showDeviceList();
      setPage("home");
    }
  }, []);

  const openDevice = useCallback((index: number): void => {
    control.closeInterfaceSettings();
    setPage("home");
    void control.openDeviceOverview(index);
  }, []);

  const openWhatsNew = useCallback((): void => {
    setWhatsNewOpen(true);
  }, []);

  return (
    <UiLocaleContext.Provider value={locale}>
    <div
      className={[
        "control-shell",
        "om-shell",
        embedded ? "is-embedded" : "",
        status || snapshot.keyboard ? "" : "is-empty",
        !embedded && sidebarCollapsed ? "sidebar-collapsed" : "",
        preferences.reducedMotion ? "reduce-interface-motion" : "",
        snapshot.pending.count > 0 ? "has-pending-changes" : "",
      ].filter(Boolean).join(" ")}
      data-interface-theme={themeSlug}
    >
      {!embedded ? <AsciiBackdrop reducedMotion={preferences.reducedMotion} /> : null}
      {!embedded ? (
        <AppSidebar
          snapshot={snapshot}
          page={resolvedPage}
          collapsed={sidebarCollapsed}
          onToggleCollapsed={toggleSidebar}
          onNavigate={navigate}
          onOpenWhatsNew={openWhatsNew}
          onOpenDevice={openDevice}
        />
      ) : null}

      <main className="om-main full-desktop-main">
        {!embedded ? <BridgeManualUpdate locale={locale} /> : null}
        {!embedded ? <NewsBanner locale={locale} /> : null}
        <div className="om-content full-desktop-content" ref={panel}>
          <Suspense fallback={null}>
            {embedded ? (
              embeddedView === "connect" ? (
                <DevicesHome snapshot={snapshot} onConnected={onDeviceConnected} />
              ) : embeddedView === "hardware-test" ? (
                <HardwareTestPage snapshot={snapshot} />
              ) : (
                <OverviewPage
                  snapshot={snapshot}
                  embeddedInHub
                  selectedDeviceName={selectedDeviceName}
                  onBackHome={onBackHome}
                  onDeviceConnected={onDeviceConnected}
                  onOpenCapture={() => setCaptureOpen(true)}
                  onShareProfile={() => setShareProfileOpen(true)}
                />
              )
            ) : showingSettings ? (
              <InterfaceSettings snapshot={snapshot} />
            ) : page === "hardware-test" ? (
              <HardwareTestPage snapshot={snapshot} />
            ) : showingGames ? (
              <GamesPage snapshot={snapshot} />
            ) : (
              <OverviewPage
                snapshot={snapshot}
                onOpenCapture={() => setCaptureOpen(true)}
                onShareProfile={() => setShareProfileOpen(true)}
              />
            )}
          </Suspense>
          <p className="app-live-region" role="status" aria-live="polite">
            {displayText(locale, snapshot.readStatus)}
          </p>
        </div>
        <PendingBar />
      </main>

      {captureOpen ? (
        <Suspense fallback={null}>
          <CaptureDialog open onClose={() => setCaptureOpen(false)} locale={locale} />
        </Suspense>
      ) : null}
      {!embedded && whatsNewOpen ? (
        <Suspense fallback={null}>
          <WhatsNewDialog open onClose={() => setWhatsNewOpen(false)} locale={locale} />
        </Suspense>
      ) : null}
      {shareProfileOpen ? (
        <Suspense fallback={null}>
          <ShareProfileDialog open onClose={() => setShareProfileOpen(false)} snapshot={snapshot} />
        </Suspense>
      ) : null}
      {!embedded ? <HelpPanel locale={locale} /> : null}
      <ToastHost />
    </div>
    </UiLocaleContext.Provider>
  );
}
