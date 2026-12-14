import { useCallback, useEffect, useState, type ReactNode } from "react";
import {
  acknowledgeCrashReport,
  readCrashReport,
  subscribeOpenFeedback,
} from "./api";
import { CrashReportPrompt } from "./CrashReportPrompt";
import { FeedbackDialog } from "./FeedbackDialog";
import type { CrashReport, FeedbackKind } from "./types";
import "./feedback.css";

/**
 * Mounts both the startup crash-report prompt and the modal feedback dialog
 * inside HubShell. Listens for open requests from Settings and TaskbarPanel.
 */
export function FeedbackHost(): ReactNode {
  const [crashReport, setCrashReport] = useState<CrashReport | null>(null);
  const [promptVisible, setPromptVisible] = useState(false);
  const [promptBusy, setPromptBusy] = useState(false);

  const [dialogOpen, setDialogOpen] = useState(false);
  const [dialogKind, setDialogKind] = useState<FeedbackKind>("bug");
  const [dialogCrash, setDialogCrash] = useState<CrashReport | null>(null);

  useEffect(() => {
    let alive = true;
    void readCrashReport()
      .then((report) => {
        if (!alive || !report) return;
        setCrashReport(report);
        setPromptVisible(true);
      })
      .catch(() => {
        // Ignore if crash log is unreadable on startup.
      });
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    return subscribeOpenFeedback((options) => {
      const nextCrash = options.crashReport ?? (options.kind === "crash" ? crashReport : null);
      setDialogKind(options.kind ?? (nextCrash ? "crash" : "bug"));
      setDialogCrash(nextCrash);
      setDialogOpen(true);
    });
  }, [crashReport]);

  const handleDismissPrompt = useCallback((): void => {
    if (promptBusy) return;
    setPromptBusy(true);
    void acknowledgeCrashReport()
      .catch(() => {})
      .finally(() => {
        setPromptBusy(false);
        setPromptVisible(false);
        setCrashReport(null);
      });
  }, [promptBusy]);

  const handlePreviewCrash = useCallback((report: CrashReport): void => {
    setPromptVisible(false);
    setDialogKind("crash");
    setDialogCrash(report);
    setDialogOpen(true);
  }, []);

  return (
    <>
      {promptVisible && crashReport ? (
        <CrashReportPrompt
          report={crashReport}
          busy={promptBusy}
          onPreview={handlePreviewCrash}
          onDismiss={handleDismissPrompt}
        />
      ) : null}

      <FeedbackDialog
        open={dialogOpen}
        initialKind={dialogKind}
        crashReport={dialogCrash}
        onClose={() => setDialogOpen(false)}
        onCrashAcknowledged={() => {
          setPromptVisible(false);
          setCrashReport(null);
        }}
      />
    </>
  );
}
