export { openFeedbackDialog, openFeedbackFromPanel } from "./api";
export { REPO, MAX_FEEDBACK_URL_LENGTH, githubIssuesNewUrl, githubDiscussionsUrl } from "./config";
export { CrashReportPrompt } from "./CrashReportPrompt";
export { FeedbackDialog } from "./FeedbackDialog";
export { FeedbackHost } from "./FeedbackHost";
export { feedbackMessages, useFeedbackT, type FeedbackMessages } from "./i18n";
export type {
  BuiltIssueUrl,
  CrashReport,
  DiagnosticDevice,
  DiagnosticsReport,
  FeedbackDraft,
  FeedbackKind,
} from "./types";
