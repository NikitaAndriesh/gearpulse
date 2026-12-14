import { MAX_FEEDBACK_URL_LENGTH, REPO, githubIssuesNewUrl } from "./config.ts";
import { redactCrashReport, redactDiagnostics, redactSensitiveText } from "./redact.ts";
import type {
  BuiltIssueUrl,
  DiagnosticsReport,
  FeedbackDraft,
  FeedbackField,
  FeedbackKind,
} from "./types.ts";

const TRUNCATION_NOTE = "\n\n... [truncated to fit 7,000-character URL limit]";

const TEMPLATE_FOR_KIND: Record<FeedbackKind, string> = {
  bug: "bug_report.yml",
  crash: "crash_report.yml",
  idea: "feature_request.yml",
  device: "device_request.yml",
};

const TITLE_PREFIX_FOR_KIND: Record<FeedbackKind, string> = {
  bug: "[Bug]: ",
  crash: "[Crash]: ",
  idea: "[Idea]: ",
  device: "[Device]: ",
};

function formatDevicesSummary(diagnostics: DiagnosticsReport | null): string {
  if (!diagnostics || diagnostics.devices.length === 0) return "";
  return diagnostics.devices
    .map((d) => {
      const vidPid = d.vidPid && d.vidPid !== "—" ? ` [${d.vidPid}]` : "";
      const conn = d.connection ? ` (${d.connection})` : "";
      return `${d.name}${vidPid}${conn}`;
    })
    .join("; ");
}

function formatDiagnosticsBlock(
  diagnostics: DiagnosticsReport | null,
  includeDevices: boolean,
  includeSystemAndLogs: boolean,
): string {
  if (!diagnostics || (!includeDevices && !includeSystemAndLogs)) return "";
  const lines: string[] = [];

  if (includeSystemAndLogs) {
    lines.push(`App: GearPulse v${diagnostics.appVersion}`);
    lines.push(`OS: ${diagnostics.osVersion}`);
    lines.push(`Arch: ${diagnostics.arch}`);
    lines.push(`Collected: ${diagnostics.collectedAt}`);
  }

  if (includeDevices) {
    if (lines.length > 0) lines.push("");
    if (diagnostics.devices.length === 0) {
      lines.push("Devices: (none detected)");
    } else {
      lines.push(`Devices (${diagnostics.devices.length}):`);
      for (const dev of diagnostics.devices) {
        lines.push(`- ${dev.name} | ${dev.vidPid} | ${dev.connection} | ${dev.kind}`);
      }
    }
  }

  if (includeSystemAndLogs && diagnostics.errorLog.length > 0) {
    lines.push("");
    lines.push(`Recent error log (${diagnostics.errorLog.length} lines):`);
    for (const line of diagnostics.errorLog) {
      lines.push(line);
    }
  }

  return lines.join("\n");
}

function defaultSummary(draft: FeedbackDraft): string {
  const explicit = redactSensitiveText(draft.summary).trim();
  if (explicit) return explicit;
  if (draft.kind === "crash" && draft.crashReport) {
    const firstLine = redactSensitiveText(draft.crashReport.summary)
      .split(/\r?\n/, 1)[0]
      ?.trim();
    if (firstLine) return firstLine.slice(0, 96);
  }
  const firstDesc = redactSensitiveText(draft.description)
    .split(/\r?\n/, 1)[0]
    ?.trim();
  if (firstDesc) return firstDesc.slice(0, 96);
  return "";
}

function encodeIssueUrl(baseUrl: string, template: string, title: string, fields: FeedbackField[]): string {
  const params = new URLSearchParams();
  params.set("template", template);
  params.set("title", title);
  for (const field of fields) {
    if (field.value.trim().length > 0) {
      params.set(field.key, field.value);
    }
  }
  return `${baseUrl}?${params.toString()}`;
}

function safeSlice(text: string, end: number): string {
  if (end <= 0) return "";
  if (end >= text.length) return text;
  const code = text.charCodeAt(end - 1);
  // Avoid splitting a UTF-16 surrogate pair.
  if (code >= 0xd800 && code <= 0xdbff) {
    return text.slice(0, end - 1);
  }
  return text.slice(0, end);
}

function trimFieldToFit(
  baseUrl: string,
  template: string,
  title: string,
  fields: FeedbackField[],
  targetIndex: number,
  maxUrlLength: number,
): { url: string; changed: boolean } {
  const target = fields[targetIndex];
  if (!target || target.value.length === 0) {
    return { url: encodeIssueUrl(baseUrl, template, title, fields), changed: false };
  }

  const original = target.value;
  // First check if clearing the field completely is still over limit.
  target.value = "";
  const withoutField = encodeIssueUrl(baseUrl, template, title, fields);
  if (withoutField.length > maxUrlLength) {
    return { url: withoutField, changed: true };
  }

  // Binary search the longest prefix (+ truncation note) that fits within maxUrlLength.
  let low = 0;
  let high = original.length;
  let bestValue = TRUNCATION_NOTE.trimStart();

  while (low <= high) {
    const mid = Math.floor((low + high) / 2);
    const candidate =
      mid === 0
        ? TRUNCATION_NOTE.trimStart()
        : `${safeSlice(original, mid).trimEnd()}${TRUNCATION_NOTE}`;
    target.value = candidate;
    const candidateUrl = encodeIssueUrl(baseUrl, template, title, fields);
    if (candidateUrl.length <= maxUrlLength) {
      bestValue = candidate;
      low = mid + 1;
    } else {
      high = mid - 1;
    }
  }

  target.value = bestValue;
  const finalUrl = encodeIssueUrl(baseUrl, template, title, fields);
  if (finalUrl.length > maxUrlLength) {
    target.value = "";
    return { url: encodeIssueUrl(baseUrl, template, title, fields), changed: true };
  }
  return { url: finalUrl, changed: bestValue !== original };
}

function renderPreviewText(template: string, title: string, fields: FeedbackField[]): string {
  const sections: string[] = [`Template: ${template}`, `Title: ${title}`];
  for (const field of fields) {
    if (!field.value.trim()) continue;
    sections.push(`\n--- ${field.label} (${field.key}) ---\n${field.value}`);
  }
  return sections.join("\n");
}

/**
 * Builds a pre-filled GitHub `issues/new` URL for the selected issue form,
 * redacts sensitive strings, and truncates log fields so the final URL
 * never exceeds `maxUrlLength` (default 7,000 characters).
 */
export function buildIssueUrl(
  draft: FeedbackDraft,
  options?: { repo?: string; maxUrlLength?: number },
): BuiltIssueUrl {
  const repo = options?.repo ?? REPO;
  const maxUrlLength = options?.maxUrlLength ?? MAX_FEEDBACK_URL_LENGTH;
  const baseUrl = githubIssuesNewUrl(repo);
  const template = TEMPLATE_FOR_KIND[draft.kind];

  const diagnostics = draft.diagnostics ? redactDiagnostics(draft.diagnostics) : null;
  const crash = draft.crashReport ? redactCrashReport(draft.crashReport) : null;
  const version = redactSensitiveText(diagnostics?.appVersion || draft.appVersion || "0.1.0").trim();
  const osArch = diagnostics
    ? `${diagnostics.osVersion} · ${diagnostics.arch}`
    : "";

  const summary = defaultSummary(draft);
  const title = `${TITLE_PREFIX_FOR_KIND[draft.kind]}${summary}`.trimEnd();
  const description = redactSensitiveText(draft.description).trim();
  const deviceSummary = draft.includeDevices ? formatDevicesSummary(diagnostics) : "";
  const diagnosticsBlock = formatDiagnosticsBlock(
    diagnostics,
    draft.includeDevices,
    draft.includeDiagnostics,
  );

  const fields: FeedbackField[] = [];
  if (draft.kind === "bug") {
    fields.push({ key: "version", label: "GearPulse Version", value: version });
    if (draft.includeDiagnostics && osArch) {
      fields.push({ key: "windows_version", label: "Windows Version & Architecture", value: osArch });
    }
    if (deviceSummary) {
      fields.push({ key: "device", label: "Affected Peripheral(s)", value: deviceSummary });
    }
    fields.push({ key: "description", label: "What happened?", value: description });
    if (diagnosticsBlock) {
      fields.push({ key: "diagnostics", label: "Diagnostics & Error Log", value: diagnosticsBlock });
    }
  } else if (draft.kind === "crash") {
    fields.push({ key: "version", label: "GearPulse Version", value: version });
    if (osArch) {
      fields.push({ key: "windows_version", label: "Windows Version & Architecture", value: osArch });
    }
    if (deviceSummary) {
      fields.push({ key: "device", label: "Connected Peripheral(s)", value: deviceSummary });
    }
    fields.push({
      key: "description",
      label: "What were you doing?",
      value: description || (crash ? `Unexpected exit (${crash.timestamp}, thread '${crash.thread}').` : ""),
    });
    if (crash?.entry) {
      fields.push({ key: "crash_log", label: "Crash Trace", value: crash.entry });
    }
    if (diagnosticsBlock) {
      fields.push({ key: "diagnostics", label: "Diagnostics & Error Log", value: diagnosticsBlock });
    }
  } else if (draft.kind === "idea") {
    fields.push({ key: "description", label: "Idea or Problem Statement", value: description });
    fields.push({ key: "version", label: "GearPulse Version", value: version });
    if (diagnosticsBlock) {
      fields.push({ key: "diagnostics", label: "Environment & Devices", value: diagnosticsBlock });
    }
  } else {
    // Device support request (matches existing .github/ISSUE_TEMPLATE/device_request.yml)
    if (summary) {
      fields.push({ key: "device_name", label: "Brand & Model Name", value: summary });
    }
    if (diagnostics && draft.includeDevices && diagnostics.devices.length > 0) {
      const vidPids = diagnostics.devices
        .map((d) => `${d.name}: ${d.vidPid}`)
        .filter((s) => !s.endsWith("—"))
        .join(", ");
      if (vidPids) {
        fields.push({ key: "vid_pid", label: "VID / PID", value: vidPids });
      }
    }
    const notesParts = [description, diagnosticsBlock].filter((part) => part.length > 0);
    if (notesParts.length > 0) {
      fields.push({ key: "notes", label: "Additional Notes", value: notesParts.join("\n\n") });
    }
  }

  let url = encodeIssueUrl(baseUrl, template, title, fields);
  let truncated = false;

  if (url.length > maxUrlLength) {
    const trimOrder = ["diagnostics", "notes", "crash_log", "description", "device", "vid_pid", "device_name"];
    for (const key of trimOrder) {
      if (url.length <= maxUrlLength) break;
      const idx = fields.findIndex((f) => f.key === key);
      if (idx === -1) continue;
      const res = trimFieldToFit(baseUrl, template, title, fields, idx, maxUrlLength);
      url = res.url;
      if (res.changed) truncated = true;
    }
  }

  const nonEmptyFields = fields.filter((f) => f.value.trim().length > 0);
  const previewText = renderPreviewText(template, title, nonEmptyFields);

  return {
    url,
    template,
    title,
    fields: nonEmptyFields,
    previewText,
    truncated,
    urlLength: url.length,
    maxUrlLength,
  };
}
