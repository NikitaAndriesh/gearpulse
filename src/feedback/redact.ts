import type { CrashReport, DiagnosticsReport } from "./types.ts";

const USERS_SEGMENT_RE = /([a-zA-Z]:(?:\\{1,2}|\/)[Uu]sers(?:\\{1,2}|\/))([^\\/\s"'()[\],;<>]+)/g;
const UNIX_HOME_RE = /(\/(?:Users|home)\/)([^/\s"'()[\],;<>]+)/g;
const DEVICE_PATH_RE = /\\\\\?\\(?:hid|usb|bth)[^\s"'()[\],;]*/gi;
const SERIAL_LINE_RE = /^(\s*(?:serial_number|serialnumber|serial)\s*[:=]\s*)(?!\*{4}|not reported).*$/gim;
const TOKEN_RE = /\b(?:ghp|gho|ghu|ghs|ghr|github_pat)_[A-Za-z0-9_]+\b/g;

/**
 * Redacts user profile directories, OS HID device instance paths, serial
 * values, and token-like secrets before previewing or building a URL.
 */
export function redactSensitiveText(input: string): string {
  if (!input) return "";
  return input
    .replace(USERS_SEGMENT_RE, "$1<REDACTED>")
    .replace(UNIX_HOME_RE, "$1<REDACTED>")
    .replace(DEVICE_PATH_RE, "<REDACTED_DEVICE_PATH>")
    .replace(SERIAL_LINE_RE, "$1<REDACTED>")
    .replace(TOKEN_RE, "<REDACTED_TOKEN>");
}

export function redactCrashReport(report: CrashReport): CrashReport {
  return {
    ...report,
    summary: redactSensitiveText(report.summary),
    entry: redactSensitiveText(report.entry),
  };
}

export function redactDiagnostics(report: DiagnosticsReport): DiagnosticsReport {
  return {
    ...report,
    osVersion: redactSensitiveText(report.osVersion),
    devices: report.devices.map((device) => ({
      ...device,
      name: redactSensitiveText(device.name),
      connection: redactSensitiveText(device.connection),
      vidPid: redactSensitiveText(device.vidPid),
      kind: redactSensitiveText(device.kind),
    })),
    errorLog: report.errorLog.map((line) => redactSensitiveText(line)),
  };
}
