import { useCallback, useEffect, useState } from "react";
import { interfaceThemeSlug, type InterfaceLocale, type InterfaceTheme } from "../features/settings/interface-preferences";
import { hubLocaleFromInterface, initialHubLocale, type HubLocale } from "../hub/i18n";

const OPENMOUSE_STORAGE_KEY = "openmouse-interface-settings-v1";

export interface WidgetCopy {
  flyout: {
    ariaLabel: string;
    noDevices: string;
    charging: string;
    asleep: string;
    eqPreset: string;
    sidetone: string;
    mouseDpi: string;
    masterVolume: string;
    mute: string;
    unmute: string;
    openApp: string;
  };
  panel: {
    ariaLabel: string;
    tabDevices: string;
    tabAudio: string;
    tabSettings: string;
    refresh: string;
    hideWidget: string;
    noDevices: string;
    offline: string;
    connected: string;
    historyRange: (min: number, max: number) => string;
    outputDevice: string;
    outputUnavailable: string;
    masterVolume: string;
    microphones: string;
    defaultMic: string;
    noMicrophones: string;
    audioUnavailable: string;
    widgetVisible: string;
    widgetVisibleDesc: string;
    widgetBackground: string;
    widgetBackgroundDesc: string;
    flyoutOnHover: string;
    flyoutOnHoverDesc: string;
    compactMode: string;
    compactModeDesc: string;
    autostart: string;
    autostartDesc: string;
    wheelVolume: string;
    wheelVolumeDesc: string;
    reverseWheel: string;
    reverseWheelDesc: string;
    openApp: string;
    quit: string;
    feedback: string;
  };
  settingsCard: {
    title: string;
    meta: string;
    statusOn: string;
    statusOff: string;
    enabled: string;
    enabledDesc: string;
    previewLabel: string;
    previewSample: string;
    previewDark: string;
    previewLight: string;
    previewHidden: string;
    background: string;
    backgroundDesc: string;
    flyoutOnHover: string;
    flyoutOnHoverDesc: string;
    compact: string;
    compactDesc: string;
    enabledToast: string;
    disabledToast: string;
    saveFailed: (message: string) => string;
  };
}

const EN_COPY: WidgetCopy = {
  flyout: {
    ariaLabel: "GearPulse battery flyout",
    noDevices: "No wireless devices connected",
    charging: "Charging",
    asleep: "Asleep",
    eqPreset: "Headset EQ",
    sidetone: "Sidetone",
    mouseDpi: "Mouse DPI",
    masterVolume: "Master volume",
    mute: "Mute master volume",
    unmute: "Unmute master volume",
    openApp: "Open GearPulse",
  },
  panel: {
    ariaLabel: "GearPulse quick control panel",
    tabDevices: "Devices",
    tabAudio: "Audio",
    tabSettings: "Settings",
    refresh: "Refresh devices",
    hideWidget: "Hide widget",
    noDevices: "No wireless devices detected",
    offline: "Offline",
    connected: "Online",
    historyRange: (min, max) => `${min}%–${max}%`,
    outputDevice: "Output device",
    outputUnavailable: "No active output device",
    masterVolume: "Master volume",
    microphones: "Microphones",
    defaultMic: "Default",
    noMicrophones: "No active microphones",
    audioUnavailable: "Windows audio mixer unavailable",
    widgetVisible: "Taskbar widget",
    widgetVisibleDesc: "Show live battery levels on the Windows taskbar",
    widgetBackground: "Widget background",
    widgetBackgroundDesc: "Rounded pill backdrop for custom or translucent taskbars",
    flyoutOnHover: "Show flyout on hover",
    flyoutOnHoverDesc: "Open quick controls when hovering over the taskbar strip",
    compactMode: "Compact mode",
    compactModeDesc: "Smaller icons and tighter padding",
    autostart: "Start with Windows",
    autostartDesc: "Launch GearPulse automatically on sign-in",
    wheelVolume: "Thumb-wheel volume",
    wheelVolumeDesc: "Control master volume with the horizontal mouse wheel",
    reverseWheel: "Reverse thumb-wheel",
    reverseWheelDesc: "Flip volume up/down scroll direction",
    openApp: "Open GearPulse",
    quit: "Quit",
    feedback: "Feedback",
  },
  settingsCard: {
    title: "Taskbar widget",
    meta: "Live battery strip docked beside the Windows system tray",
    statusOn: "Visible",
    statusOff: "Hidden",
    enabled: "Show taskbar widget",
    enabledDesc: "Display battery levels in the Windows taskbar (also toggleable from the tray menu).",
    previewLabel: "Live preview",
    previewSample: "Sample devices",
    previewDark: "Dark taskbar",
    previewLight: "Light taskbar",
    previewHidden: "Hidden on taskbar — enable above or via the tray icon to show.",
    background: "Widget background",
    backgroundDesc: "Draw a rounded pill backdrop so text stays legible on TranslucentTB, StartAllBack, Windhawk, or ExplorerPatcher.",
    flyoutOnHover: "Show on hover flyout",
    flyoutOnHoverDesc: "Open quick device and volume controls when hovering the taskbar strip (right-click always opens the control panel).",
    compact: "Compact mode",
    compactDesc: "Use smaller icons and tighter spacing on dense taskbars.",
    enabledToast: "Taskbar widget enabled.",
    disabledToast: "Taskbar widget hidden. You can re-enable it here or from the tray menu.",
    saveFailed: (message) => `Could not update taskbar widget settings: ${message}`,
  },
};

const RU_COPY: WidgetCopy = {
  flyout: {
    ariaLabel: "Виджет заряда GearPulse",
    noDevices: "Нет подключённых устройств",
    charging: "Заряжается",
    asleep: "Спит",
    eqPreset: "Эквалайзер",
    sidetone: "Самопрослушивание",
    mouseDpi: "DPI мыши",
    masterVolume: "Общая громкость",
    mute: "Выключить звук",
    unmute: "Включить звук",
    openApp: "Открыть GearPulse",
  },
  panel: {
    ariaLabel: "Панель управления GearPulse",
    tabDevices: "Устройства",
    tabAudio: "Звук",
    tabSettings: "Настройки",
    refresh: "Обновить устройства",
    hideWidget: "Скрыть виджет",
    noDevices: "Беспроводные устройства не найдены",
    offline: "Не в сети",
    connected: "В сети",
    historyRange: (min, max) => `${min}%–${max}%`,
    outputDevice: "Устройство вывода",
    outputUnavailable: "Нет активного устройства вывода",
    masterVolume: "Общая громкость",
    microphones: "Микрофоны",
    defaultMic: "Основной",
    noMicrophones: "Нет активных микрофонов",
    audioUnavailable: "Микшер Windows недоступен",
    widgetVisible: "Виджет на панели задач",
    widgetVisibleDesc: "Показывать заряд устройств на панели задач Windows",
    widgetBackground: "Подложка виджета",
    widgetBackgroundDesc: "Скруглённая плашка для прозрачных и кастомных панелей задач",
    flyoutOnHover: "Панель при наведении",
    flyoutOnHoverDesc: "Открывать быструю панель при наведении на виджет",
    compactMode: "Компактный режим",
    compactModeDesc: "Уменьшенные иконки и плотные отступы",
    autostart: "Запуск с Windows",
    autostartDesc: "Автозапуск GearPulse при входе в систему",
    wheelVolume: "Громкость боковым колесом",
    wheelVolumeDesc: "Управление громкостью горизонтальной прокруткой",
    reverseWheel: "Инверсия бокового колеса",
    reverseWheelDesc: "Поменять направление громкости",
    openApp: "Открыть GearPulse",
    quit: "Выход",
    feedback: "Отзыв",
  },
  settingsCard: {
    title: "Виджет на панели задач",
    meta: "Полоса заряда устройств рядом с системным треем Windows",
    statusOn: "Показан",
    statusOff: "Скрыт",
    enabled: "Показывать виджет на панели задач",
    enabledDesc: "Отображать уровень заряда в панели задач Windows (также доступно в меню трея).",
    previewLabel: "Предпросмотр",
    previewSample: "Пример устройств",
    previewDark: "Тёмная панель",
    previewLight: "Светлая панель",
    previewHidden: "Скрыт на панели задач — включите выше или через значок в трее.",
    background: "Подложка виджета",
    backgroundDesc: "Скруглённая плашка для хорошей читаемости на TranslucentTB, StartAllBack, Windhawk и ExplorerPatcher.",
    flyoutOnHover: "Открывать панель при наведении",
    flyoutOnHoverDesc: "Наведение на виджет открывает быстрые настройки звука и устройств (ПКМ всегда открывает полную панель).",
    compact: "Компактный режим",
    compactDesc: "Уменьшенные иконки и плотные отступы для узкой панели задач.",
    enabledToast: "Виджет на панели задач включён.",
    disabledToast: "Виджет скрыт. Включить обратно можно здесь или из меню трея.",
    saveFailed: (message) => `Не удалось обновить настройки виджета: ${message}`,
  },
};

export function widgetCopy(locale: HubLocale): WidgetCopy {
  return locale === "ru" ? RU_COPY : EN_COPY;
}

function readStoredPreferences(): { themeSlug: string; locale: HubLocale } {
  let themeSlug = "emerald";
  let locale: HubLocale = initialHubLocale();
  try {
    const raw = window.localStorage.getItem(OPENMOUSE_STORAGE_KEY);
    if (raw) {
      const parsed = JSON.parse(raw) as { theme?: unknown; locale?: unknown };
      if (typeof parsed.theme === "string" && parsed.theme.length > 0) {
        themeSlug = interfaceThemeSlug(parsed.theme as InterfaceTheme);
      }
      if (typeof parsed.locale === "string" && parsed.locale.length > 0) {
        locale = hubLocaleFromInterface(parsed.locale as InterfaceLocale);
      }
    }
  } catch {
    // Ignore storage read failures and keep defaults.
  }
  return { themeSlug, locale };
}

export function applyWidgetThemeFromStorage(): HubLocale {
  const { themeSlug, locale } = readStoredPreferences();
  document.documentElement.dataset.interfaceTheme = themeSlug;
  document.documentElement.lang = locale;
  return locale;
}

export function useWidgetPreferences(): { locale: HubLocale; copy: WidgetCopy; sync: () => void } {
  const [locale, setLocale] = useState<HubLocale>(() => applyWidgetThemeFromStorage());

  const sync = useCallback((): void => {
    setLocale(applyWidgetThemeFromStorage());
  }, []);

  useEffect(() => {
    const onStorage = (event: StorageEvent): void => {
      if (event.key === null || event.key === OPENMOUSE_STORAGE_KEY) {
        sync();
      }
    };
    window.addEventListener("storage", onStorage);
    return () => window.removeEventListener("storage", onStorage);
  }, [sync]);

  return { locale, copy: widgetCopy(locale), sync };
}
