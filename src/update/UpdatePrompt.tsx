import { AlertTriangle, ArrowDownToLine, RefreshCw, Sparkles, X } from "lucide-react";
import type { ReactNode } from "react";
import { useHubLocale } from "../hub/i18n";
import { formatByteSize, normalizeVersion } from "./updater-logic";
import { useUpdater } from "./useUpdater";
import "./update.css";

interface UpdateCopy {
  availableTitle: string;
  downloadingTitle: string;
  installingTitle: string;
  errorTitle: string;
  defaultNotes: string;
  preparingDownload: string;
  installingBody: string;
  updateNow: string;
  retry: string;
  later: string;
  skipVersion: string;
  closeLabel: string;
}

const COPY_EN: UpdateCopy = {
  availableTitle: "Update available",
  downloadingTitle: "Downloading update…",
  installingTitle: "Installing update…",
  errorTitle: "Update failed",
  defaultNotes: "A new version of GearPulse is ready to install.",
  preparingDownload: "Preparing download…",
  installingBody: "Installing package and relaunching GearPulse…",
  updateNow: "Update now",
  retry: "Retry",
  later: "Later",
  skipVersion: "Skip this version",
  closeLabel: "Dismiss update prompt",
};

const COPY_RU: UpdateCopy = {
  availableTitle: "Доступно обновление",
  downloadingTitle: "Загрузка обновления…",
  installingTitle: "Установка обновления…",
  errorTitle: "Не удалось обновить",
  defaultNotes: "Новая версия GearPulse готова к установке.",
  preparingDownload: "Подготовка загрузки…",
  installingBody: "Установка пакета и перезапуск GearPulse…",
  updateNow: "Обновить сейчас",
  retry: "Повторить",
  later: "Позже",
  skipVersion: "Пропустить версию",
  closeLabel: "Закрыть окно обновления",
};

export function UpdatePrompt(): ReactNode {
  const locale = useHubLocale();
  const copy = locale === "ru" ? COPY_RU : COPY_EN;

  const {
    phase,
    update,
    visible,
    downloadedBytes,
    contentLength,
    progressPercent,
    errorMessage,
    installNow,
    later,
    skipVersion,
  } = useUpdater({ autoCheck: true });

  if (!visible || !update) {
    return null;
  }

  const versionTag = `v${normalizeVersion(update.version)}`;
  const currentTag = update.currentVersion ? `v${normalizeVersion(update.currentVersion)}` : null;
  const busy = phase === "downloading" || phase === "installing";

  const title =
    phase === "downloading"
      ? copy.downloadingTitle
      : phase === "installing"
        ? copy.installingTitle
        : phase === "error"
          ? copy.errorTitle
          : copy.availableTitle;

  const progressLabel =
    phase === "installing"
      ? copy.installingBody
      : contentLength !== null && contentLength > 0
        ? `${formatByteSize(downloadedBytes)} / ${formatByteSize(contentLength)}`
        : downloadedBytes > 0
          ? formatByteSize(downloadedBytes)
          : copy.preparingDownload;

  const notes = update.body?.trim() || copy.defaultNotes;

  return (
    <aside
      className={`gp-update-card${phase === "error" ? " is-error" : ""}`}
      role="dialog"
      aria-labelledby="gp-update-title"
      aria-live="polite"
    >
      <header className="gp-update-head">
        <span className={`gp-update-badge${phase === "error" ? " is-error" : ""}`} aria-hidden="true">
          {phase === "error" ? (
            <AlertTriangle size={15} strokeWidth={2} />
          ) : busy ? (
            <RefreshCw size={15} strokeWidth={2} className="gp-update-spin" />
          ) : (
            <Sparkles size={15} strokeWidth={2} />
          )}
        </span>

        <div className="gp-update-heading">
          <div className="gp-update-title-row">
            <h2 id="gp-update-title" className="gp-update-title">
              {title}
            </h2>
            <span className="gp-update-version">{versionTag}</span>
          </div>
          {currentTag ? (
            <span className="gp-update-subtitle">{`${currentTag} → ${versionTag}`}</span>
          ) : null}
        </div>

        {!busy ? (
          <button
            type="button"
            className="gp-update-close"
            aria-label={copy.closeLabel}
            onClick={later}
          >
            <X size={14} strokeWidth={2} aria-hidden="true" />
          </button>
        ) : null}
      </header>

      {phase === "available" ? (
        <div className="gp-update-notes">{notes}</div>
      ) : null}

      {busy ? (
        <div className="gp-update-progress-wrap">
          <div
            className={`gp-update-progress-track${progressPercent === null ? " is-indeterminate" : ""}`}
            role="progressbar"
            aria-valuemin={0}
            aria-valuemax={100}
            aria-valuenow={progressPercent ?? undefined}
          >
            <div
              className="gp-update-progress-fill"
              style={progressPercent !== null ? { width: `${progressPercent}%` } : undefined}
            />
          </div>
          <div className="gp-update-progress-meta">
            <span>{progressLabel}</span>
            {progressPercent !== null ? (
              <span className="gp-update-percent">{`${progressPercent}%`}</span>
            ) : null}
          </div>
        </div>
      ) : null}

      {phase === "error" && errorMessage ? (
        <p className="gp-update-error" role="alert">
          {errorMessage}
        </p>
      ) : null}

      {phase === "available" ? (
        <footer className="gp-update-actions">
          <button type="button" className="gp-update-skip" onClick={skipVersion}>
            {copy.skipVersion}
          </button>
          <div className="gp-update-action-group">
            <button type="button" className="gp-update-btn is-ghost" onClick={later}>
              {copy.later}
            </button>
            <button
              type="button"
              className="gp-update-btn is-primary"
              onClick={() => void installNow()}
            >
              <ArrowDownToLine size={14} strokeWidth={2} aria-hidden="true" />
              {copy.updateNow}
            </button>
          </div>
        </footer>
      ) : null}

      {phase === "error" ? (
        <footer className="gp-update-actions is-end">
          <div className="gp-update-action-group">
            <button type="button" className="gp-update-btn is-ghost" onClick={later}>
              {copy.later}
            </button>
            <button
              type="button"
              className="gp-update-btn is-primary"
              onClick={() => void installNow()}
            >
              <RefreshCw size={13.5} strokeWidth={2} aria-hidden="true" />
              {copy.retry}
            </button>
          </div>
        </footer>
      ) : null}
    </aside>
  );
}
