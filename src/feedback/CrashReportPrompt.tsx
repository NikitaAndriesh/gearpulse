import { AlertTriangle, Send, X } from "lucide-react";
import type { ReactNode } from "react";
import { useFeedbackT } from "./i18n";
import type { CrashReport } from "./types";

export interface CrashReportPromptProps {
  report: CrashReport;
  busy?: boolean;
  onPreview: (report: CrashReport) => void;
  onDismiss: () => void;
}

export function CrashReportPrompt({
  report,
  busy = false,
  onPreview,
  onDismiss,
}: CrashReportPromptProps): ReactNode {
  const t = useFeedbackT();

  return (
    <aside
      className="gp-crash-card"
      role="dialog"
      aria-labelledby="gp-crash-prompt-title"
      aria-live="polite"
    >
      <header className="gp-crash-head">
        <span className="gp-crash-badge" aria-hidden="true">
          <AlertTriangle size={15} strokeWidth={2} />
        </span>
        <div className="gp-crash-heading">
          <h2 id="gp-crash-prompt-title" className="gp-crash-title">
            {t.crashPrompt.title}
          </h2>
          <span className="gp-crash-subtitle">
            {t.crashPrompt.subtitle(report.timestamp, report.thread)}
          </span>
        </div>
        <button
          type="button"
          className="gp-fb-close"
          disabled={busy}
          aria-label={t.crashPrompt.closeAria}
          onClick={onDismiss}
        >
          <X size={14} strokeWidth={2} aria-hidden="true" />
        </button>
      </header>

      {report.summary ? (
        <p className="gp-crash-summary" title={report.summary}>
          {report.summary}
        </p>
      ) : null}

      <footer className="gp-crash-actions">
        <button
          type="button"
          className="gp-fb-btn is-ghost"
          disabled={busy}
          onClick={onDismiss}
        >
          {t.crashPrompt.dismiss}
        </button>
        <button
          type="button"
          className="gp-fb-btn is-primary"
          disabled={busy}
          onClick={() => onPreview(report)}
        >
          <Send size={13.5} strokeWidth={2} aria-hidden="true" />
          {t.crashPrompt.previewAndSend}
        </button>
      </footer>
    </aside>
  );
}
