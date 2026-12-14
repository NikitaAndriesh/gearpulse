import {
  AlertTriangle,
  Bug,
  Check,
  Copy,
  ExternalLink,
  Lightbulb,
  MessageSquarePlus,
  ShieldCheck,
  Usb,
  X,
  type LucideIcon,
} from "lucide-react";
import { useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { acknowledgeCrashReport, collectDiagnostics, openExternalUrl } from "./api";
import { githubDiscussionsUrl } from "./config";
import { useFeedbackT } from "./i18n";
import type { CrashReport, DiagnosticsReport, FeedbackKind } from "./types";
import { buildIssueUrl } from "./url";

export interface FeedbackDialogProps {
  open: boolean;
  initialKind?: FeedbackKind;
  crashReport?: CrashReport | null;
  onClose: () => void;
  onCrashAcknowledged?: () => void;
}

const KIND_ICONS: Record<FeedbackKind, LucideIcon> = {
  bug: Bug,
  crash: AlertTriangle,
  idea: Lightbulb,
  device: Usb,
};

const KIND_ORDER: readonly FeedbackKind[] = ["bug", "crash", "idea", "device"];

export function FeedbackDialog({
  open,
  initialKind = "bug",
  crashReport = null,
  onClose,
  onCrashAcknowledged,
}: FeedbackDialogProps): ReactNode {
  const t = useFeedbackT();

  const [kind, setKind] = useState<FeedbackKind>(initialKind);
  const [summary, setSummary] = useState("");
  const [description, setDescription] = useState("");
  const [includeDiagnostics, setIncludeDiagnostics] = useState(true);
  const [includeDevices, setIncludeDevices] = useState(true);

  const [diagnostics, setDiagnostics] = useState<DiagnosticsReport | null>(null);
  const [diagLoading, setDiagLoading] = useState(false);
  const [diagError, setDiagError] = useState<string | null>(null);

  const [opening, setOpening] = useState(false);
  const [openError, setOpenError] = useState<string | null>(null);
  const [copied, setCopied] = useState(false);
  const copyTimer = useRef<number | null>(null);

  useEffect(() => {
    if (!open) return;
    setKind(crashReport ? "crash" : initialKind);
    setSummary(crashReport?.summary ? crashReport.summary.slice(0, 96) : "");
    setDescription("");
    setIncludeDiagnostics(true);
    setIncludeDevices(true);
    setOpenError(null);
    setCopied(false);
  }, [open, initialKind, crashReport]);

  useEffect(() => {
    if (!open) return;
    let alive = true;
    setDiagLoading(true);
    setDiagError(null);
    void collectDiagnostics()
      .then((report) => {
        if (!alive) return;
        setDiagnostics(report);
        setDiagLoading(false);
      })
      .catch((error: unknown) => {
        if (!alive) return;
        setDiagError(error instanceof Error ? error.message : String(error));
        setDiagLoading(false);
      });
    return () => {
      alive = false;
    };
  }, [open]);

  useEffect(() => {
    if (!open) return;
    const onKeyDown = (event: KeyboardEvent): void => {
      if (event.key === "Escape") {
        event.preventDefault();
        onClose();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [open, onClose]);

  useEffect(() => {
    return () => {
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
    };
  }, []);

  const appVersion = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "0.1.0";

  const built = useMemo(
    () =>
      buildIssueUrl({
        kind,
        summary,
        description,
        includeDiagnostics,
        includeDevices,
        diagnostics,
        crashReport: kind === "crash" ? crashReport : null,
        appVersion,
      }),
    [kind, summary, description, includeDiagnostics, includeDevices, diagnostics, crashReport, appVersion],
  );

  if (!open) return null;

  const canSubmit =
    summary.trim().length > 0 ||
    description.trim().length > 0 ||
    (kind === "crash" && Boolean(crashReport?.entry));

  const handleOpenGitHub = async (): Promise<void> => {
    if (!canSubmit || opening) return;
    setOpening(true);
    setOpenError(null);
    try {
      await openExternalUrl(built.url);
      if (kind === "crash" && crashReport) {
        await acknowledgeCrashReport().catch(() => {});
        onCrashAcknowledged?.();
      }
      onClose();
    } catch (error: unknown) {
      setOpenError(t.dialog.openFailed(error instanceof Error ? error.message : String(error)));
    } finally {
      setOpening(false);
    }
  };

  const handleOpenDiscussions = async (): Promise<void> => {
    setOpenError(null);
    try {
      await openExternalUrl(githubDiscussionsUrl());
    } catch (error: unknown) {
      setOpenError(t.dialog.openFailed(error instanceof Error ? error.message : String(error)));
    }
  };

  const handleCopyPreview = async (): Promise<void> => {
    try {
      await navigator.clipboard.writeText(built.previewText);
      setCopied(true);
      if (copyTimer.current !== null) window.clearTimeout(copyTimer.current);
      copyTimer.current = window.setTimeout(() => setCopied(false), 1800);
    } catch (error: unknown) {
      setOpenError(error instanceof Error ? error.message : String(error));
    }
  };

  return (
    <div
      className="gp-fb-backdrop"
      role="presentation"
      onMouseDown={(event) => {
        if (event.target === event.currentTarget) onClose();
      }}
    >
      <section
        className="gp-fb-dialog"
        role="dialog"
        aria-modal="true"
        aria-labelledby="gp-fb-dialog-title"
      >
        <header className="gp-fb-dialog-head">
          <span className="gp-fb-head-badge" aria-hidden="true">
            <MessageSquarePlus size={16} strokeWidth={2} />
          </span>
          <div className="gp-fb-head-text">
            <h2 id="gp-fb-dialog-title">{t.dialog.title}</h2>
            <p>{t.dialog.subtitle}</p>
          </div>
          <button
            type="button"
            className="gp-fb-close"
            aria-label={t.dialog.closeAria}
            onClick={onClose}
          >
            <X size={15} strokeWidth={2} aria-hidden="true" />
          </button>
        </header>

        <div className="gp-fb-dialog-body">
          <div className="gp-fb-field">
            <span className="gp-fb-label">{t.dialog.typeLabel}</span>
            <div className="gp-fb-types" role="radiogroup" aria-label={t.dialog.typeLabel}>
              {KIND_ORDER.map((item) => {
                const Icon = KIND_ICONS[item];
                const active = kind === item;
                return (
                  <button
                    key={item}
                    type="button"
                    role="radio"
                    aria-checked={active}
                    className={`gp-fb-type-btn${active ? " is-active" : ""}`}
                    onClick={() => setKind(item)}
                  >
                    <Icon size={14} strokeWidth={2} aria-hidden="true" />
                    <span>{t.dialog.types[item]}</span>
                  </button>
                );
              })}
            </div>
          </div>

          {kind === "idea" ? (
            <div className="gp-fb-discussions">
              <span>{t.dialog.discussionsHint}</span>
              <button
                type="button"
                className="gp-fb-btn is-ghost"
                onClick={() => void handleOpenDiscussions()}
              >
                <ExternalLink size={13} strokeWidth={2} aria-hidden="true" />
                {t.dialog.openDiscussions}
              </button>
            </div>
          ) : null}

          <div className="gp-fb-field">
            <label className="gp-fb-label" htmlFor="gp-fb-summary">
              {t.dialog.summaryLabel}
            </label>
            <input
              id="gp-fb-summary"
              type="text"
              className="gp-fb-input"
              value={summary}
              placeholder={t.dialog.summaryPlaceholders[kind]}
              onChange={(event) => setSummary(event.currentTarget.value)}
            />
          </div>

          <div className="gp-fb-field">
            <label className="gp-fb-label" htmlFor="gp-fb-description">
              {t.dialog.descriptionLabel}
            </label>
            <textarea
              id="gp-fb-description"
              className="gp-fb-textarea"
              rows={3}
              value={description}
              placeholder={t.dialog.descriptionPlaceholders[kind]}
              onChange={(event) => setDescription(event.currentTarget.value)}
            />
          </div>

          <div className="gp-fb-field">
            <span className="gp-fb-label">{t.dialog.optionsLabel}</span>
            <div className="gp-fb-checks">
              <label className="gp-fb-check">
                <input
                  type="checkbox"
                  checked={includeDiagnostics}
                  onChange={(event) => setIncludeDiagnostics(event.currentTarget.checked)}
                />
                <span className="gp-fb-check-text">
                  <span className="gp-fb-check-title">{t.dialog.includeDiagnostics}</span>
                  <span className="gp-fb-check-hint">{t.dialog.includeDiagnosticsHint}</span>
                </span>
              </label>
              <label className="gp-fb-check">
                <input
                  type="checkbox"
                  checked={includeDevices}
                  onChange={(event) => setIncludeDevices(event.currentTarget.checked)}
                />
                <span className="gp-fb-check-text">
                  <span className="gp-fb-check-title">{t.dialog.includeDevices}</span>
                  <span className="gp-fb-check-hint">{t.dialog.includeDevicesHint}</span>
                </span>
              </label>
            </div>
            {diagLoading ? <span className="gp-fb-meta">{t.dialog.loadingDiagnostics}</span> : null}
            {diagError ? (
              <p className="gp-fb-alert is-warn" role="status">
                {t.dialog.diagnosticsFailed(diagError)}
              </p>
            ) : null}
          </div>

          <div className="gp-fb-privacy">
            <ShieldCheck size={15} strokeWidth={2} aria-hidden="true" />
            <span>{t.dialog.privacyBadge}</span>
          </div>

          <div className="gp-fb-field">
            <div className="gp-fb-field-head">
              <span className="gp-fb-label">{t.dialog.previewLabel}</span>
              <span className={`gp-fb-meta${built.truncated ? " is-warn" : ""}`}>
                {t.dialog.urlBudget(built.urlLength, built.maxUrlLength)}
              </span>
            </div>
            <pre className="gp-fb-preview" tabIndex={0} aria-label={t.dialog.previewLabel}>
              {built.previewText}
            </pre>
            {built.truncated ? (
              <p className="gp-fb-alert is-warn" role="status">
                {t.dialog.truncatedNote}
              </p>
            ) : null}
          </div>

          {!canSubmit ? (
            <p className="gp-fb-alert is-warn" role="status">
              {t.dialog.emptyWarning}
            </p>
          ) : null}

          {openError ? (
            <p className="gp-fb-alert is-error" role="alert">
              {openError}
            </p>
          ) : null}
        </div>

        <footer className="gp-fb-dialog-foot">
          <button
            type="button"
            className="gp-fb-btn is-ghost"
            onClick={() => void handleCopyPreview()}
          >
            {copied ? (
              <Check size={13.5} strokeWidth={2} aria-hidden="true" />
            ) : (
              <Copy size={13.5} strokeWidth={2} aria-hidden="true" />
            )}
            {copied ? t.dialog.copied : t.dialog.copyText}
          </button>

          <div className="gp-fb-foot-group">
            <button type="button" className="gp-fb-btn is-ghost" onClick={onClose}>
              {t.dialog.cancel}
            </button>
            <button
              type="button"
              className="gp-fb-btn is-primary"
              disabled={!canSubmit || opening}
              onClick={() => void handleOpenGitHub()}
            >
              <ExternalLink size={13.5} strokeWidth={2} aria-hidden="true" />
              {opening ? t.dialog.opening : t.dialog.openOnGitHub}
            </button>
          </div>
        </footer>
      </section>
    </div>
  );
}
