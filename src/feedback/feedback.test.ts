import assert from "node:assert/strict";
import test from "node:test";
import { MAX_FEEDBACK_URL_LENGTH, REPO, githubDiscussionsUrl, githubIssuesNewUrl } from "./config.ts";
import { redactSensitiveText } from "./redact.ts";
import type { CrashReport, DiagnosticsReport } from "./types.ts";
import { buildIssueUrl } from "./url.ts";

function sampleDiagnostics(overrides?: Partial<DiagnosticsReport>): DiagnosticsReport {
  return {
    appVersion: "0.1.0",
    osVersion: "Windows 11 Pro 24H2 (Build 26100.2605)",
    arch: "x86_64",
    devices: [
      {
        name: "Logitech G PRO X 2 LIGHTSPEED",
        vidPid: "046d:0af7",
        connection: "USB",
        kind: "headset",
      },
      {
        name: "MX Master 3S",
        vidPid: "046d:b034",
        connection: "Bolt",
        kind: "mouse",
      },
    ],
    errorLog: ["HID poll timeout on slot 2"],
    collectedAt: "2026-12-13T11:00:00Z",
    ...overrides,
  };
}

function sampleCrash(overrides?: Partial<CrashReport>): CrashReport {
  return {
    timestamp: "2026-12-13T10:55:00Z",
    thread: "poller",
    summary: "panicked at C:\\Users\\Alice\\src\\lib.rs:42: index out of bounds",
    entry:
      "[2026-12-13T10:55:00Z] thread 'poller': panicked at C:\\Users\\Alice\\src\\lib.rs:42\n" +
      "   0: gearpulse_lib::poll_devices\n",
    offset: 512,
    ...overrides,
  };
}

test("default repo config keeps NikitaAndriesh/gearpulse placeholder convention", () => {
  assert.equal(REPO, "NikitaAndriesh/gearpulse");
  assert.equal(githubIssuesNewUrl(), "https://github.com/NikitaAndriesh/gearpulse/issues/new");
  assert.equal(githubDiscussionsUrl(), "https://github.com/NikitaAndriesh/gearpulse/discussions");
});

test("buildIssueUrl populates bug_report.yml fields and redacts sensitive text", () => {
  const result = buildIssueUrl({
    kind: "bug",
    summary: "Battery level frozen for C:\\Users\\Alice",
    description: "Opened C:\\Users\\Alice\\AppData and saw \\\\?\\hid#vid_046d&pid_c548#8&1234abcd",
    includeDiagnostics: true,
    includeDevices: true,
    diagnostics: sampleDiagnostics(),
    crashReport: null,
    appVersion: "0.1.0",
  });

  assert.equal(result.template, "bug_report.yml");
  assert.equal(result.truncated, false);
  assert.ok(result.urlLength <= MAX_FEEDBACK_URL_LENGTH);

  const parsed = new URL(result.url);
  assert.equal(parsed.searchParams.get("template"), "bug_report.yml");
  assert.equal(parsed.searchParams.get("title"), "[Bug]: Battery level frozen for C:\\Users\\<REDACTED>");
  assert.equal(parsed.searchParams.get("version"), "0.1.0");
  assert.match(parsed.searchParams.get("windows_version") ?? "", /Windows 11 Pro 24H2/);
  assert.match(parsed.searchParams.get("device") ?? "", /Logitech G PRO X 2 LIGHTSPEED \[046d:0af7\]/);
  assert.match(parsed.searchParams.get("description") ?? "", /<REDACTED_DEVICE_PATH>/);
  assert.ok(!result.url.includes("Alice"));
  assert.ok(!result.previewText.includes("Alice"));
});

test("buildIssueUrl omits devices and diagnostics when toggles are off", () => {
  const result = buildIssueUrl({
    kind: "bug",
    summary: "Minor UI glitch",
    description: "Button spacing looks tight.",
    includeDiagnostics: false,
    includeDevices: false,
    diagnostics: sampleDiagnostics(),
    crashReport: null,
    appVersion: "0.1.0",
  });

  const parsed = new URL(result.url);
  assert.equal(parsed.searchParams.get("windows_version"), null);
  assert.equal(parsed.searchParams.get("device"), null);
  assert.equal(parsed.searchParams.get("diagnostics"), null);
  assert.equal(parsed.searchParams.get("description"), "Button spacing looks tight.");
});

test("buildIssueUrl builds crash_report, feature_request, and device_request templates", () => {
  const crashRes = buildIssueUrl({
    kind: "crash",
    summary: "",
    description: "Clicked refresh twice",
    includeDiagnostics: true,
    includeDevices: true,
    diagnostics: sampleDiagnostics(),
    crashReport: sampleCrash(),
    appVersion: "0.1.0",
  });
  const crashParams = new URL(crashRes.url).searchParams;
  assert.equal(crashParams.get("template"), "crash_report.yml");
  assert.match(crashParams.get("title") ?? "", /^\[Crash\]: /);
  assert.match(crashParams.get("crash_log") ?? "", /C:\\Users\\<REDACTED>\\src\\lib\.rs/);
  assert.ok(!(crashParams.get("crash_log") ?? "").includes("Alice"));

  const ideaRes = buildIssueUrl({
    kind: "idea",
    summary: "Per-device threshold",
    description: "Allow 15% for mouse and 25% for headset.",
    includeDiagnostics: false,
    includeDevices: false,
    diagnostics: null,
    crashReport: null,
    appVersion: "0.1.0",
  });
  const ideaParams = new URL(ideaRes.url).searchParams;
  assert.equal(ideaParams.get("template"), "feature_request.yml");
  assert.equal(ideaParams.get("title"), "[Idea]: Per-device threshold");

  const deviceRes = buildIssueUrl({
    kind: "device",
    summary: "Pulsar X2H",
    description: "Wired/wireless 4K dongle.",
    includeDiagnostics: false,
    includeDevices: true,
    diagnostics: sampleDiagnostics(),
    crashReport: null,
    appVersion: "0.1.0",
  });
  const deviceParams = new URL(deviceRes.url).searchParams;
  assert.equal(deviceParams.get("template"), "device_request.yml");
  assert.equal(deviceParams.get("device_name"), "Pulsar X2H");
  assert.match(deviceParams.get("vid_pid") ?? "", /046d:0af7/);
});

test("buildIssueUrl truncates huge logs to keep encoded URL under 7,000 chars", () => {
  const hugeFrames = Array.from({ length: 180 }, (_, idx) =>
    `  ${idx}: gearpulse_lib::drivers::very_long_module_name::frame_${idx} at src/drivers/hid_${idx}.rs:${idx + 10}`,
  ).join("\n");
  const hugeErrors = Array.from({ length: 200 }, (_, idx) =>
    `Ошибка ${idx}: HID timeout while reading battery state on channel ${idx}`,
  );

  const result = buildIssueUrl({
    kind: "crash",
    summary: "Panic with huge backtrace and Cyrillic logs",
    description: "Произошёл сбой при обновлении списка устройств.",
    includeDiagnostics: true,
    includeDevices: true,
    diagnostics: sampleDiagnostics({ errorLog: hugeErrors }),
    crashReport: sampleCrash({ entry: hugeFrames }),
    appVersion: "0.1.0",
  });

  assert.equal(result.truncated, true);
  assert.ok(
    result.urlLength <= MAX_FEEDBACK_URL_LENGTH,
    `expected urlLength <= ${MAX_FEEDBACK_URL_LENGTH}, got ${result.urlLength}`,
  );
  assert.equal(result.url.length, result.urlLength);
  assert.match(result.previewText, /truncated to fit 7,000-character URL limit/);
});

test("redactSensitiveText strips paths, serials, device paths, and tokens safely", () => {
  const input = [
    "C:\\Users\\Bob\\Documents\\trace.log",
    "d:/users/Jane.Doe/AppData/Local/GearPulse",
    "/home/devuser/.local/share/gearpulse",
    "\\\\?\\usb#vid_046d&pid_c548#5&1a2b3c4d&0&2#{a5dcbf10}",
    "serial_number: ABC123456789",
    "serial        **** (masked)",
    "token=ghp_abc123XYZ",
    "user clicked refresh on Wireless user guide",
  ].join("\n");

  const redacted = redactSensitiveText(input);
  assert.ok(!redacted.includes("Bob"));
  assert.ok(!redacted.includes("Jane.Doe"));
  assert.ok(!redacted.includes("devuser"));
  assert.ok(!redacted.includes("1a2b3c4d"));
  assert.ok(!redacted.includes("ABC123456789"));
  assert.ok(!redacted.includes("ghp_abc123XYZ"));
  assert.match(redacted, /C:\\Users\\<REDACTED>\\Documents/);
  assert.match(redacted, /d:\/users\/<REDACTED>\/AppData/);
  assert.match(redacted, /\/home\/<REDACTED>\/\.local/);
  assert.match(redacted, /<REDACTED_DEVICE_PATH>/);
  assert.match(redacted, /serial_number: <REDACTED>/);
  assert.match(redacted, /serial        \*\*\*\* \(masked\)/);
  assert.match(redacted, /<REDACTED_TOKEN>/);
  assert.match(redacted, /user clicked refresh on Wireless user guide/);
});
