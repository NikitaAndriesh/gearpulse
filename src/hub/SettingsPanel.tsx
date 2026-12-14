import {
  Activity,
  Bell,
  BellRing,
  Bug,
  Clock3,
  Copy,
  Database,
  Globe,
  Info,
  Keyboard,
  Minimize2,
  Palette,
  Power,
  RotateCcw,
  Save,
  Scale,
  SlidersHorizontal,
  Sparkles,
  Upload,
  Volume2,
  type LucideIcon,
} from "lucide-react";
import { useCallback, useEffect, useRef, useState, type ChangeEvent, type ReactNode } from "react";
import * as control from "../device/controller";
import { useControlSelector } from "../app/useControl";
import { displayText } from "../i18n/index";
import { interfaceThemeSlug, type InterfaceTheme } from "../features/settings/interface-preferences";
import { SwitchButton } from "../shared/ui";
import {
  loadAsciiBackdropSettings,
  saveAsciiBackdropSettings,
  type AsciiBackdropSettings,
} from "../shared/ascii";
import {
  DEFAULT_HUB_SETTINGS,
  collectHidDump,
  emptyDeviceDb,
  errorMessage,
  getAutostartEnabled,
  getDeviceDb,
  getHotkeysEnabled,
  getHubSettings,
  isTauriRuntime,
  setAutostartEnabled,
  setHotkeysEnabled,
  updateDeviceDbJson,
  updateHubSettings,
} from "./api";
import { HUB_LOCALES, useHubLocale, useHubT } from "./i18n";
import { TaskbarWidgetSettingsCard } from "../widget/TaskbarWidgetSettingsCard";
import { openFeedbackDialog, REPO } from "../feedback";
import { openExternalUrl } from "../feedback/api";
import { checkForUpdatesNow } from "../update/useUpdater";
import type { DeviceDb, HubSettings, Notify } from "./types";

// Mirrors the embedded workspace's own picker order (InterfaceSettings keeps its list
// private); theme slugs come from interfaceThemeSlug so both stay identical.
const THEME_ORDER: readonly InterfaceTheme[] = [
  "Emerald",
  "Matt",
  "Violet",
  "Ice",
  "Ember",
  "Mono",
  "OLED",
  "Miku",
  "Catppuccin Mocha",
  "Catppuccin Macchiato",
  "Catppuccin Frappé",
  "NieR: Automata",
  "Light",
];

function clampInt(value: number, min: number, max: number): number {
  if (!Number.isFinite(value)) return min;
  return Math.min(max, Math.max(min, Math.round(value)));
}

function sameSettings(a: HubSettings, b: HubSettings): boolean {
  return (
    a.pollIntervalSec === b.pollIntervalSec &&
    a.lowBatteryThreshold === b.lowBatteryThreshold &&
    a.notificationsEnabled === b.notificationsEnabled &&
    a.horizontalWheelVolume === b.horizontalWheelVolume &&
    a.reverseWheelVolume === b.reverseWheelVolume &&
    a.minimizeToTray === b.minimizeToTray
  );
}

function SettingRow({
  icon: Icon,
  title,
  description,
  children,
}: {
  icon: LucideIcon;
  title: string;
  description: string;
  children: ReactNode;
}): ReactNode {
  return (
    <div className="setting-row">
      <span className="setting-label">
        <span className="setting-title">
          <Icon size={14} strokeWidth={1.9} aria-hidden="true" />
          {title}
        </span>
        <span className="setting-description">{description}</span>
      </span>
      <span className="setting-control">{children}</span>
    </div>
  );
}

/** "11 Dec 2026" from the database's ISO date; the raw text when it will not parse. */
function formatDbDate(updatedAt: string | undefined): string {
  if (!updatedAt) return "—";
  const parsed = new Date(updatedAt);
  if (Number.isNaN(parsed.getTime())) return updatedAt;
  return parsed.toLocaleDateString(undefined, { year: "numeric", month: "short", day: "numeric" });
}

export function SettingsPanel({
  notify,
  page,
  showWheel,
}: {
  notify: Notify;
  page: "general" | "controls" | "advanced";
  showWheel: boolean;
}): ReactNode {
  const t = useHubT();
  const locale = useHubLocale();
  const interfaceLocale = useControlSelector((snapshot) => snapshot.preferences.locale);
  const theme = useControlSelector((snapshot) => snapshot.preferences.theme);
  const [asciiSettings, setAsciiSettings] = useState<AsciiBackdropSettings>(() => loadAsciiBackdropSettings());

  const updateAsciiSettings = useCallback((patch: Partial<AsciiBackdropSettings>): void => {
    setAsciiSettings((current) => saveAsciiBackdropSettings({ ...current, ...patch }));
  }, []);

  const [draft, setDraft] = useState<HubSettings>(DEFAULT_HUB_SETTINGS);
  const [saved, setSaved] = useState<HubSettings>(DEFAULT_HUB_SETTINGS);
  const [loading, setLoading] = useState(true);
  const [saving, setSaving] = useState(false);
  const [loadError, setLoadError] = useState<string | null>(null);

  const [autostart, setAutostart] = useState(false);
  const [autostartBusy, setAutostartBusy] = useState(false);
  const [autostartError, setAutostartError] = useState<string | null>(null);

  const [hotkeys, setHotkeys] = useState(false);
  const [hotkeysBusy, setHotkeysBusy] = useState(false);
  const [hotkeysError, setHotkeysError] = useState<string | null>(null);

  const [deviceDb, setDeviceDb] = useState<DeviceDb>(() => emptyDeviceDb());
  const [dbLoaded, setDbLoaded] = useState(false);
  const [dbBusy, setDbBusy] = useState(false);
  const [dbError, setDbError] = useState<string | null>(null);
  const [dbJson, setDbJson] = useState("");
  const [dbEditorOpen, setDbEditorOpen] = useState(false);
  const [dbPasteError, setDbPasteError] = useState<string | null>(null);

  const [dump, setDump] = useState<string | null>(null);
  const [dumpBusy, setDumpBusy] = useState(false);
  const [dumpError, setDumpError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | null>(null);

  useEffect(() => {
    let alive = true;
    void getAutostartEnabled()
      .then((enabled) => {
        if (alive) setAutostart(enabled);
      })
      .catch((error: unknown) => {
        if (alive) setAutostartError(errorMessage(error));
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    let alive = true;
    void getHotkeysEnabled()
      .then((enabled) => {
        if (alive) setHotkeys(enabled);
      })
      .catch((error: unknown) => {
        if (alive) setHotkeysError(errorMessage(error));
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    let alive = true;
    void getDeviceDb()
      .then((db) => {
        if (!alive) return;
        setDeviceDb(db);
        setDbLoaded(true);
      })
      .catch((error: unknown) => {
        if (!alive) return;
        setDbError(errorMessage(error));
        setDbLoaded(true);
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    const timer = copyTimer;
    return () => {
      if (timer.current !== null) window.clearTimeout(timer.current);
    };
  }, []);

  useEffect(() => {
    let alive = true;
    void getHubSettings()
      .then((settings) => {
        if (!alive) return;
        setDraft(settings);
        setSaved(settings);
        setLoading(false);
      })
      .catch((error: unknown) => {
        if (!alive) return;
        setLoading(false);
        setLoadError(errorMessage(error));
      });
    return () => {
      alive = false;
    };
  }, []);

  const dirty = !sameSettings(draft, saved);

  function update<K extends keyof HubSettings>(key: K, value: HubSettings[K]): void {
    setDraft((current) => ({ ...current, [key]: value }));
  }

  const handleSave = useCallback((): void => {
    const next: HubSettings = {
      pollIntervalSec: clampInt(draft.pollIntervalSec, 5, 3600),
      lowBatteryThreshold: clampInt(draft.lowBatteryThreshold, 0, 100),
      notificationsEnabled: draft.notificationsEnabled,
      horizontalWheelVolume: draft.horizontalWheelVolume,
      reverseWheelVolume: draft.reverseWheelVolume,
      minimizeToTray: draft.minimizeToTray,
    };
    if (!isTauriRuntime()) {
      setDraft(next);
      setSaved(next);
      notify("info", t.settings.savedLocalToast);
      return;
    }
    setSaving(true);
    void updateHubSettings(next)
      .then((result) => {
        setDraft(result);
        setSaved(result);
        notify("success", t.settings.savedToast);
      })
      .catch((error: unknown) => notify("error", t.settings.saveFailed(errorMessage(error))))
      .finally(() => setSaving(false));
  }, [draft, notify, t]);

  const handleRevert = useCallback((): void => {
    setDraft(saved);
  }, [saved]);

  const handleAutostart = useCallback(
    (next: boolean): void => {
      setAutostart(next);
      setAutostartError(null);
      if (!isTauriRuntime()) {
        notify("info", t.settings.autostartPreview);
        return;
      }
      setAutostartBusy(true);
      void setAutostartEnabled(next)
        .then((result) => {
          setAutostart(result);
          notify("success", result ? t.settings.autostartOn : t.settings.autostartOff);
        })
        .catch((error: unknown) => {
          setAutostart(!next);
          setAutostartError(errorMessage(error));
          notify("error", t.settings.autostartFailed(errorMessage(error)));
        })
        .finally(() => setAutostartBusy(false));
    },
    [notify, t],
  );

  const handleHotkeys = useCallback(
    (next: boolean): void => {
      setHotkeys(next);
      setHotkeysError(null);
      if (!isTauriRuntime()) {
        notify("info", t.settings.hotkeysPreview);
        return;
      }
      setHotkeysBusy(true);
      void setHotkeysEnabled(next)
        .then((result) => {
          setHotkeys(result);
          notify("success", result ? t.settings.hotkeysOn : t.settings.hotkeysOff);
        })
        .catch((error: unknown) => {
          setHotkeys(!next);
          setHotkeysError(errorMessage(error));
          notify("error", t.settings.hotkeysFailed(errorMessage(error)));
        })
        .finally(() => setHotkeysBusy(false));
    },
    [notify, t],
  );

  const applyDeviceDb = useCallback(
    (jsonStr: string): void => {
      if (!isTauriRuntime()) {
        notify("info", t.settings.dbPreview);
        return;
      }
      if (jsonStr.trim().length === 0) {
        setDbPasteError(t.settings.dbPasteFirst);
        return;
      }
      setDbBusy(true);
      setDbPasteError(null);
      void updateDeviceDbJson(jsonStr)
        .then((db) => {
          setDeviceDb(db);
          setDbError(null);
          setDbJson("");
          setDbEditorOpen(false);
          notify("success", t.settings.dbApplied(db.devices.length, db.version));
        })
        .catch((error: unknown) => {
          const message = errorMessage(error);
          setDbPasteError(message);
          notify("error", t.settings.dbRejected(message));
        })
        .finally(() => setDbBusy(false));
    },
    [notify, t],
  );

  const handleDbFile = useCallback(
    (event: ChangeEvent<HTMLInputElement>): void => {
      const input = event.currentTarget;
      const file = input.files?.[0] ?? null;
      // Clear the value so picking the same file twice still fires a change.
      input.value = "";
      if (!file) return;
      const reader = new FileReader();
      reader.onload = (): void => {
        applyDeviceDb(typeof reader.result === "string" ? reader.result : "");
      };
      reader.onerror = (): void => notify("error", t.settings.dbReadFileFailed);
      reader.readAsText(file);
    },
    [applyDeviceDb, notify, t],
  );

  const generateDump = useCallback((): void => {
    if (!isTauriRuntime()) {
      notify("info", t.settings.dumpPreview);
      return;
    }
    setDumpBusy(true);
    setDumpError(null);
    void collectHidDump()
      .then((report) => {
        setDump(report);
        notify("success", t.settings.dumpGenerated);
      })
      .catch((error: unknown) => {
        setDumpError(errorMessage(error));
        notify("error", t.settings.dumpFailed(errorMessage(error)));
      })
      .finally(() => setDumpBusy(false));
  }, [notify, t]);

  const copyDump = useCallback((): void => {
    if (dump === null || dump.length === 0) return;
    if (typeof navigator === "undefined" || !navigator.clipboard) {
      notify("error", t.settings.dumpClipboard);
      return;
    }
    void navigator.clipboard
      .writeText(dump)
      .then(() => {
        setCopied(true);
        if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
        copyTimer.current = window.setTimeout(() => setCopied(false), 2200);
        notify("success", t.settings.dumpCopied);
      })
      .catch((error: unknown) => notify("error", t.settings.dumpCopyFailed(errorMessage(error))));
  }, [dump, notify, t]);

  const licenses: ReadonlyArray<{ name: string; detail: string; license: string }> = [
    { name: "OpenMouse", detail: t.settings.licenseOpenMouse, license: "AGPL-3.0" },
    {
      name: "BatteryHub · Wireless-Device-Battery-Monitor",
      detail: t.settings.licenseBatteryHub,
      license: "GPL-3.0",
    },
    { name: "HeadsetControl", detail: t.settings.licenseHeadsetControl, license: "GPL-3.0" },
  ];

  return (
    <section className={"hub-page is-settings is-detail settings-" + page} aria-label={t.settings.title}>
      {loadError ? (
        <div className="hub-error-strip" role="alert">
          <Info size={15} strokeWidth={2} aria-hidden="true" />
          <ul>
            <li>{t.settings.loadFailed(loadError)}</li>
          </ul>
        </div>
      ) : null}

      {page === "general" && <div className="settings-group" key="general">
      <section className="om-panel" aria-labelledby="hub-settings-language">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Globe size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-language">{t.settings.language}</h2>
          </div>
        </header>
        <div className="hub-language-row" role="group" aria-label={t.settings.language}>
          {HUB_LOCALES.map((entry) => (
            <button
              key={entry.code}
              type="button"
              className={`hub-choice${locale === entry.code ? " is-active" : ""}`}
              aria-pressed={locale === entry.code}
              onClick={() => control.setPreference("locale", entry.code)}
            >
              {entry.label}
            </button>
          ))}
        </div>
      </section>

      <section className="om-panel" aria-labelledby="hub-settings-startup">
          <header className="om-panel-head hub-panel-head-icon">
            <span className="hub-panel-badge" aria-hidden="true">
              <Power size={15} strokeWidth={2} />
            </span>
            <div className="hub-panel-head-text">
              <h2 id="hub-settings-startup">{t.settings.startup}</h2>
              <span className="om-meta">{t.settings.startupMeta}</span>
            </div>
          </header>
          <div className="om-settings-rows">
            <SettingRow
              icon={Power}
              title={t.settings.autostart}
              description={t.settings.autostartDescription}
            >
              <SwitchButton
                value={autostart}
                label={t.settings.autostart}
                disabled={autostartBusy}
                onChange={handleAutostart}
              />
            </SettingRow>
          </div>
          {autostartError ? (
            <p className="hub-settings-loading">{t.settings.autostartUnavailable(autostartError)}</p>
          ) : null}
        </section>
      <TaskbarWidgetSettingsCard notify={notify} />
      <section className="om-panel" aria-labelledby="hub-settings-appearance">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Palette size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-appearance">{t.settings.appearance}</h2>
            <span className="om-meta">{t.settings.appearanceMeta}</span>
          </div>
        </header>
        <div className="hub-settings-appearance">
          <fieldset id="hub-theme" className="om-theme-grid" aria-label={t.settings.appearance}>
            {THEME_ORDER.map((name) => (
              <button
                key={name}
                type="button"
                className={`om-theme-tile${theme === name ? " is-active" : ""}`}
                title={displayText(interfaceLocale, name)}
                data-interface-theme={interfaceThemeSlug(name)}
                aria-pressed={theme === name}
                onClick={() => control.setInterfaceTheme(name)}
              >
                <span className="om-theme-preview" aria-hidden="true">
                  <span className="om-theme-preview-side" />
                  <span className="om-theme-preview-main">
                    <span className="om-theme-preview-line is-title" />
                    <span className="om-theme-preview-line" />
                    <span className="om-theme-preview-sheet">
                      <span className="om-theme-preview-accent" />
                      <span className="om-theme-preview-line is-short" />
                    </span>
                  </span>
                </span>
                <span className="om-theme-name">{displayText(interfaceLocale, name)}</span>
              </button>
            ))}
          </fieldset>
        </div>
        <div className="om-settings-rows">
          <SettingRow
            icon={Sparkles}
            title={locale === "ru" ? "ASCII-фон окна" : "ASCII backdrop"}
            description={
              locale === "ru"
                ? "Анимированное поле символов и логотип GearPulse на фоне интерфейса."
                : "Animated character field and GearPulse wordmark behind panels."
            }
          >
            <SwitchButton
              value={asciiSettings.enabled}
              label={locale === "ru" ? "ASCII-фон окна" : "ASCII backdrop"}
              onChange={(enabled) => updateAsciiSettings({ enabled })}
            />
          </SettingRow>
          {asciiSettings.enabled && (
            <SettingRow
              icon={SlidersHorizontal}
              title={locale === "ru" ? "Интенсивность фона" : "Backdrop intensity"}
              description={
                locale === "ru"
                  ? "Яркость символов относительно выбранной темы."
                  : "Character brightness relative to the active theme."
              }
            >
              <input
                type="range"
                min={25}
                max={150}
                step={5}
                value={asciiSettings.intensity}
                aria-label={locale === "ru" ? "Интенсивность ASCII-фона" : "ASCII backdrop intensity"}
                onChange={(event) => updateAsciiSettings({ intensity: Number(event.currentTarget.value) })}
              />
              <span className="hub-control-hint">{`${asciiSettings.intensity}%`}</span>
            </SettingRow>
          )}
        </div>
      </section>

      </div>}
      {page === "controls" && <div className="settings-group" key="controls">
      <section className="om-panel" aria-labelledby="hub-settings-monitoring">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Activity size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-monitoring">{t.settings.monitoring}</h2>
            <span className="om-meta">{t.settings.monitoringMeta}</span>
          </div>
        </header>
        <div className="om-settings-rows">
          <SettingRow
            icon={Clock3}
            title={t.settings.pollInterval}
            description={t.settings.pollIntervalDescription}
          >
            <input
              type="number"
              min={5}
              max={3600}
              step={1}
              value={draft.pollIntervalSec}
              aria-label={t.settings.pollIntervalAria}
              onChange={(event) => update("pollIntervalSec", Number(event.currentTarget.value))}
            />
            <span className="hub-control-hint">{t.common.seconds}</span>
          </SettingRow>
          <SettingRow
            icon={Scale}
            title={t.settings.lowThreshold}
            description={t.settings.lowThresholdDescription}
          >
            <input
              type="number"
              min={0}
              max={100}
              step={1}
              value={draft.lowBatteryThreshold}
              aria-label={t.settings.lowThresholdAria}
              onChange={(event) => update("lowBatteryThreshold", Number(event.currentTarget.value))}
            />
            <span className="hub-control-hint">{t.common.percent}</span>
          </SettingRow>
          <SettingRow
            icon={BellRing}
            title={t.settings.notifications}
            description={t.settings.notificationsDescription}
          >
            <SwitchButton
              value={draft.notificationsEnabled}
              label={t.settings.notifications}
              onChange={(next) => update("notificationsEnabled", next)}
            />
          </SettingRow>
          {showWheel && <SettingRow
            icon={Volume2}
            title={t.settings.wheelVolume}
            description={t.settings.wheelVolumeDescription}
          >
            <SwitchButton
              value={draft.horizontalWheelVolume}
              label={t.settings.wheelVolume}
              disabled={loading || saving || loadError !== null}
              onChange={(next) => update("horizontalWheelVolume", next)}
            />
          </SettingRow>}
          {showWheel && draft.horizontalWheelVolume && <SettingRow
            icon={Volume2} title={t.settings.reverseWheelVolume} description={t.mx.thumbWheelDescription}>
            <SwitchButton value={draft.reverseWheelVolume} label={t.settings.reverseWheelVolume}
              disabled={loading || saving || loadError !== null}
              onChange={(next) => update("reverseWheelVolume", next)} />
          </SettingRow>}
          <SettingRow
            icon={Minimize2}
            title={t.settings.minimize}
            description={t.settings.minimizeDescription}
          >
            <SwitchButton
              value={draft.minimizeToTray}
              label={t.settings.minimize}
              onChange={(next) => update("minimizeToTray", next)}
            />
          </SettingRow>
        </div>
        {dirty && <div className="hub-settings-actions">
          <span className="hub-control-hint">{t.settings.unsaved}</span>
          <button type="button" className="om-btn is-ghost" onClick={handleRevert} disabled={!dirty || saving}>
            <RotateCcw size={14} strokeWidth={2} aria-hidden="true" />
            {t.common.revert}
          </button>
          <button type="button" className="om-btn is-primary" onClick={handleSave} disabled={!dirty || saving}>
            <Save size={14} strokeWidth={2} aria-hidden="true" />
            {saving ? t.common.saving : t.settings.saveChanges}
          </button>
        </div>}
        {loading ? <p className="hub-settings-loading">{t.settings.loading}</p> : null}
      </section>

      <section className="om-panel" aria-labelledby="hub-settings-hotkeys">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Keyboard size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-hotkeys">{t.settings.hotkeys}</h2>
            <span className="om-meta">{t.settings.hotkeysMeta}</span>
          </div>
        </header>
        <div className="om-settings-rows">
          <SettingRow
            icon={Keyboard}
            title={t.settings.hotkeysEnable}
            description={t.settings.hotkeysDescription}
          >
            <SwitchButton
              value={hotkeys}
              label={t.settings.hotkeysEnable}
              disabled={hotkeysBusy}
              onChange={handleHotkeys}
            />
          </SettingRow>
        </div>
        <ul className="hub-hotkey-list">
          <li className="hub-hotkey-row">
            <span className="hub-hotkey-keys">
              <kbd>Ctrl</kbd>
              <span>+</span>
              <kbd>Alt</kbd>
              <span>+</span>
              <kbd>E</kbd>
            </span>
            <span className="hub-hotkey-label">{t.settings.hotkeyEq}</span>
          </li>
          <li className="hub-hotkey-row">
            <span className="hub-hotkey-keys">
              <kbd>Ctrl</kbd>
              <span>+</span>
              <kbd>Alt</kbd>
              <span>+</span>
              <kbd>M</kbd>
            </span>
            <span className="hub-hotkey-label">{t.settings.hotkeyMute}</span>
          </li>
        </ul>
        {hotkeysError ? (
          <p className="hub-settings-loading">{t.settings.hotkeysFailed(hotkeysError)}</p>
        ) : null}
      </section>

      </div>}
      {page === "advanced" && <div className="settings-group" key="advanced">
      <section className="om-panel" aria-labelledby="hub-settings-device-db">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Database size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-device-db">{t.settings.deviceDb}</h2>
            <span className="om-meta">{t.settings.deviceDbMeta}</span>
          </div>
        </header>
        <div className="hub-db-summary">
          <span className="hub-db-stat">
            <span className="hub-db-stat-label">{t.settings.dbVersion}</span>
            <span className="hub-db-stat-value">{dbLoaded ? deviceDb.version : "—"}</span>
          </span>
          <span className="hub-db-stat">
            <span className="hub-db-stat-label">{t.settings.dbUpdated}</span>
            <span className="hub-db-stat-value">{dbLoaded ? formatDbDate(deviceDb.updatedAt) : "—"}</span>
          </span>
          <span className="hub-db-stat">
            <span className="hub-db-stat-label">{t.settings.dbDevices}</span>
            <span className="hub-db-stat-value">{dbLoaded ? deviceDb.devices.length : "—"}</span>
          </span>
        </div>

        {dbError ? (
          <p className="hub-settings-loading">{t.settings.dbReadFailed(dbError)}</p>
        ) : null}

        <div className="hub-db-actions">
          <label className={`om-btn is-sm hub-file-button${dbBusy ? " is-disabled" : ""}`}>
            <Upload size={14} strokeWidth={2} aria-hidden="true" />
            {t.settings.dbLoad}
            <input
              className="hub-file-input"
              type="file"
              accept="application/json,.json"
              disabled={dbBusy}
              onChange={handleDbFile}
            />
          </label>
          <button
            type="button"
            className="om-btn is-sm"
            aria-expanded={dbEditorOpen}
            onClick={() => {
              setDbPasteError(null);
              setDbEditorOpen((open) => !open);
            }}
          >
            <Database size={14} strokeWidth={2} aria-hidden="true" />
            {dbEditorOpen ? t.settings.dbHidePaste : t.settings.dbPaste}
          </button>
        </div>

        {dbEditorOpen ? (
          <div className="hub-db-editor">
            <textarea
              className="hub-db-textarea"
              rows={10}
              spellcheck={false}
              value={dbJson}
              disabled={dbBusy}
              aria-label={t.settings.dbAria}
              placeholder={'{\n  "version": 1,\n  "updatedAt": "2026-12-11",\n  "devices": [ … ]\n}'}
              onChange={(event) => setDbJson(event.currentTarget.value)}
            />
            {dbPasteError ? <p className="hub-db-error">{dbPasteError}</p> : null}
            <div className="hub-settings-actions">
              <button
                type="button"
                className="om-btn is-sm is-ghost"
                disabled={dbBusy}
                onClick={() => {
                  setDbEditorOpen(false);
                  setDbJson("");
                  setDbPasteError(null);
                }}
              >
                {t.common.cancel}
              </button>
              <button
                type="button"
                className="om-btn is-sm is-primary"
                disabled={dbBusy}
                onClick={() => applyDeviceDb(dbJson)}
              >
                {dbBusy ? t.settings.dbApplying : t.settings.dbApply}
              </button>
            </div>
          </div>
        ) : (
          <p className="hub-control-hint hub-db-note">{t.settings.dbNote}</p>
        )}
      </section>

      <section className="om-panel" aria-labelledby="hub-settings-diagnostics">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Bug size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-settings-diagnostics">{t.settings.diagnostics}</h2>
            <span className="om-meta">{t.settings.diagnosticsMeta}</span>
          </div>
        </header>
        <div className="hub-db-actions">
          <button type="button" className="om-btn is-sm" disabled={dumpBusy} onClick={generateDump}>
            <Bug size={14} strokeWidth={2} aria-hidden="true" />
            {dumpBusy ? t.settings.dumpBusy : t.settings.dumpGenerate}
          </button>
          <button type="button" className="om-btn is-sm" disabled={dump === null || dump.length === 0} onClick={copyDump}>
            <Copy size={14} strokeWidth={2} aria-hidden="true" />
            {copied ? t.settings.dumpCopied : t.settings.dumpCopy}
          </button>
        </div>
        {dumpError ? <p className="hub-db-error">{dumpError}</p> : null}
        {dump !== null && dump.length > 0 ? (
          <pre className="hub-hid-dump" tabIndex={0} aria-label={t.settings.dumpAria}>
            {dump}
          </pre>
        ) : (
          <p className="hub-control-hint hub-db-note">{t.settings.dumpNote}</p>
        )}
      </section>

      <section className="om-panel hub-about" aria-labelledby="hub-about-title">
        <header className="om-panel-head hub-panel-head-icon">
          <span className="hub-panel-badge" aria-hidden="true">
            <Info size={15} strokeWidth={2} />
          </span>
          <div className="hub-panel-head-text">
            <h2 id="hub-about-title">{t.settings.about}</h2>
            <span className="om-meta">{`GearPulse ${t.app.version(__APP_VERSION__)}`}</span>
          </div>
        </header>
        <div className="hub-about-body">
          <p>{t.settings.aboutBody}</p>
          <div className="hub-about-actions">
            <button type="button" className="om-btn is-sm" onClick={() => {
              void checkForUpdatesNow().then((result) => {
                const ru = locale === "ru";
                if (result.status === "up-to-date") notify("success", ru ? "Установлена последняя версия." : "You are on the latest version.");
                else if (result.status === "unconfigured") notify("info", ru ? "Автообновление не настроено в этой сборке." : "Auto-updates are not configured in this build.");
                else if (result.status === "offline") notify("info", ru ? "Нет подключения к интернету." : "You appear to be offline.");
                else if (result.status === "error") notify("error", result.message);
              });
            }}>{locale === "ru" ? "Проверить обновления" : "Check for updates"}</button>
            <button type="button" className="om-btn is-sm" onClick={() => openFeedbackDialog({ kind: "bug" })}>
              {locale === "ru" ? "Сообщить об ошибке / идея" : "Send feedback"}
            </button>
            <button type="button" className="om-btn is-sm is-ghost" onClick={() => void openExternalUrl(`https://github.com/${REPO}`)}>
              GitHub
            </button>
          </div>
          <ul className="hub-license-list">
            {licenses.map((entry) => (
              <li key={entry.name}>
                <span className="hub-license-text">
                  <strong>{entry.name}</strong>
                  <small>{entry.detail}</small>
                </span>
                <span className="om-badge">{entry.license}</span>
              </li>
            ))}
          </ul>
          <p className="hub-license-foot">
            <SlidersHorizontal size={14} strokeWidth={1.9} aria-hidden="true" />
            {t.settings.licenseFoot}
          </p>
          <p className="hub-license-foot">
            <Bell size={14} strokeWidth={1.9} aria-hidden="true" />
            {t.settings.privacyFoot}
          </p>
        </div>
      </section>
      </div>}
    </section>
  );
}
