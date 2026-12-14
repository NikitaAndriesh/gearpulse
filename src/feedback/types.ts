export type FeedbackKind = "bug" | "crash" | "idea" | "device";

export interface CrashReport {
  timestamp: string;
  thread: string;
  summary: string;
  entry: string;
  offset: number;
}

export interface DiagnosticDevice {
  name: string;
  vidPid: string;
  connection: string;
  kind: string;
}

export interface DiagnosticsReport {
  appVersion: string;
  osVersion: string;
  arch: string;
  devices: DiagnosticDevice[];
  errorLog: string[];
  collectedAt: string;
}

export interface FeedbackDraft {
  kind: FeedbackKind;
  summary: string;
  description: string;
  includeDiagnostics: boolean;
  includeDevices: boolean;
  diagnostics: DiagnosticsReport | null;
  crashReport: CrashReport | null;
  appVersion: string;
}

export interface FeedbackField {
  key: string;
  label: string;
  value: string;
}

export interface BuiltIssueUrl {
  url: string;
  template: string;
  title: string;
  fields: FeedbackField[];
  previewText: string;
  truncated: boolean;
  urlLength: number;
  maxUrlLength: number;
}
