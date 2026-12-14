import { useHubLocale, type HubLocale } from "../hub/i18n";

const en = {
  crashPrompt: {
    title: "GearPulse closed unexpectedly last time. Send a report?",
    subtitle: (timestamp: string, thread: string): string =>
      `${timestamp} · thread '${thread}'`,
    previewAndSend: "Preview & send",
    dismiss: "Dismiss",
    closeAria: "Dismiss crash report prompt",
  },
  dialog: {
    title: "Send feedback",
    subtitle: "Opens a pre-filled GitHub form in your browser — nothing is sent automatically.",
    closeAria: "Close feedback dialog",
    typeLabel: "Report type",
    types: {
      bug: "Bug",
      crash: "Crash",
      idea: "Idea",
      device: "Device request",
    },
    summaryLabel: "Short summary",
    summaryPlaceholders: {
      bug: "e.g., Headset battery stops updating after sleep",
      crash: "e.g., Crash when scanning wireless receiver",
      idea: "e.g., Add per-device notification threshold",
      device: "e.g., Logitech MX Master 4 (Bolt)",
    },
    descriptionLabel: "Details / comments",
    descriptionPlaceholders: {
      bug: "What happened, what you expected, and steps to reproduce…",
      crash: "Optional: what were you doing right before GearPulse closed?",
      idea: "Describe your idea, workflow, or problem statement…",
      device: "Brand, model, connection type (USB / Bolt / 2.4 GHz / Bluetooth), and notes…",
    },
    optionsLabel: "Included data (optional)",
    includeDiagnostics: "Include system diagnostics & recent error log",
    includeDiagnosticsHint: "App version, Windows build, architecture, and last 200 error lines.",
    includeDevices: "Include detected device list",
    includeDevicesHint: "Device names, VID:PID, and connection type (no serial numbers).",
    loadingDiagnostics: "Collecting redacted diagnostics…",
    diagnosticsFailed: (msg: string): string => `Could not collect diagnostics: ${msg}`,
    privacyBadge: "Nothing leaves automatically — user paths (C:\\Users\\<name>) and serials are redacted.",
    previewLabel: "Exact payload preview",
    urlBudget: (used: number, max: number): string => `${used} / ${max} URL chars`,
    truncatedNote: "Long logs were trimmed to stay under GitHub's URL limit.",
    discussionsHint: "Prefer an open discussion or question instead of an issue?",
    openDiscussions: "Open GitHub Discussions",
    copyText: "Copy text",
    copied: "Copied",
    cancel: "Cancel",
    openOnGitHub: "Open on GitHub",
    opening: "Opening…",
    openFailed: (msg: string): string => `Could not open browser: ${msg}`,
    emptyWarning: "Add a short summary or description before opening GitHub.",
  },
  triggers: {
    settingsTitle: "Feedback & crash reports",
    settingsMeta: "Send a bug report, crash trace, idea, or device request via GitHub",
    settingsDesc:
      "Prepares a pre-filled GitHub issue form with redacted diagnostics so you can review everything before submitting.",
    settingsButton: "Send feedback",
    panelButton: "Send feedback",
  },
};

export type FeedbackMessages = typeof en;

const ru: FeedbackMessages = {
  crashPrompt: {
    title: "В прошлый раз GearPulse завершился неожиданно. Отправить отчёт?",
    subtitle: (timestamp: string, thread: string): string =>
      `${timestamp} · поток «${thread}»`,
    previewAndSend: "Просмотреть и отправить",
    dismiss: "Скрыть",
    closeAria: "Скрыть уведомление о сбое",
  },
  dialog: {
    title: "Отправить отзыв",
    subtitle: "Откроет предзаполненную форму GitHub в браузере — ничего не отправляется автоматически.",
    closeAria: "Закрыть окно обратной связи",
    typeLabel: "Тип обращения",
    types: {
      bug: "Ошибка",
      crash: "Сбой",
      idea: "Идея",
      device: "Новое устройство",
    },
    summaryLabel: "Краткий заголовок",
    summaryPlaceholders: {
      bug: "Например: заряд гарнитуры перестаёт обновляться после сна",
      crash: "Например: сбой при сканировании беспроводного приёмника",
      idea: "Например: отдельный порог уведомления для каждого устройства",
      device: "Например: Logitech MX Master 4 (Bolt)",
    },
    descriptionLabel: "Описание / комментарий",
    descriptionPlaceholders: {
      bug: "Что произошло, что ожидалось и как воспроизвести…",
      crash: "Необязательно: что вы делали перед закрытием GearPulse?",
      idea: "Опишите идею, сценарий использования или задачу…",
      device: "Марка, модель, способ подключения (USB / Bolt / 2.4 ГГц / Bluetooth) и детали…",
    },
    optionsLabel: "Прикрепляемые данные (по выбору)",
    includeDiagnostics: "Приложить диагностику системы и журнал ошибок",
    includeDiagnosticsHint: "Версия приложения, сборка Windows, архитектура и до 200 строк ошибок.",
    includeDevices: "Приложить список найденных устройств",
    includeDevicesHint: "Названия устройств, VID:PID и тип подключения (без серийных номеров).",
    loadingDiagnostics: "Сбор обезличенной диагностики…",
    diagnosticsFailed: (msg: string): string => `Не удалось собрать диагностику: ${msg}`,
    privacyBadge: "Автоматической отправки нет — пути пользователя (C:\\Users\\<имя>) и серийные номера скрыты.",
    previewLabel: "Точный текст к отправке",
    urlBudget: (used: number, max: number): string => `${used} / ${max} симв. URL`,
    truncatedNote: "Длинные логи сокращены, чтобы уложиться в лимит длины URL GitHub.",
    discussionsHint: "Хотите обсудить идею или задать вопрос вместо создания тикета?",
    openDiscussions: "Открыть GitHub Discussions",
    copyText: "Копировать текст",
    copied: "Скопировано",
    cancel: "Отмена",
    openOnGitHub: "Открыть на GitHub",
    opening: "Открытие…",
    openFailed: (msg: string): string => `Не удалось открыть браузер: ${msg}`,
    emptyWarning: "Введите заголовок или описание перед открытием GitHub.",
  },
  triggers: {
    settingsTitle: "Обратная связь и отчёты о сбоях",
    settingsMeta: "Сообщить об ошибке, сбое, идее или запросить поддержку устройства через GitHub",
    settingsDesc:
      "Формирует предзаполненную форму GitHub с обезличенной диагностикой, чтобы вы могли всё проверить перед отправкой.",
    settingsButton: "Отправить отзыв",
    panelButton: "Отправить отзыв",
  },
};

export function feedbackMessages(locale: HubLocale): FeedbackMessages {
  return locale === "ru" ? ru : en;
}

export function useFeedbackT(): FeedbackMessages {
  return feedbackMessages(useHubLocale());
}
