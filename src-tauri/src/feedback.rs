//! User-initiated crash reporting and system diagnostics for GitHub issue templates.
//!
//! Nothing leaves the machine automatically: every command only prepares local
//! crash excerpts and redacted diagnostics so the frontend can show a full
//! preview before opening the user's browser on GitHub.

use std::{
    collections::{BTreeSet, VecDeque},
    fs,
    io::{self, Write},
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use chrono::DateTime;
use hidapi::BusType;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

use crate::models::HubSnapshot;

const CRASH_LOG_FILE: &str = "gearpulse-crash.log";
const ACK_STATE_FILE: &str = "feedback_crash_ack.json";
const SNAPSHOT_CACHE_FILE: &str = "last_snapshot.json";
const MAX_ERROR_LOG_LINES: usize = 200;
const MAX_CRASH_ENTRY_LINES: usize = 120;
const MAX_DIAGNOSTIC_DEVICES: usize = 20;
const WINDOWS_EPOCH_TO_UNIX_100NS: u64 = 116_444_736_000_000_000;

static ERROR_LOG: OnceLock<Mutex<VecDeque<String>>> = OnceLock::new();

fn error_log_store() -> &'static Mutex<VecDeque<String>> {
    ERROR_LOG.get_or_init(|| Mutex::new(VecDeque::with_capacity(MAX_ERROR_LOG_LINES)))
}

/// Appends a single error line to the bounded in-memory diagnostic ring buffer.
#[allow(dead_code)]
pub fn push_error_log(line: impl AsRef<str>) {
    let trimmed = line.as_ref().trim();
    if trimmed.is_empty() {
        return;
    }
    let redacted = redact_runtime_text(trimmed);
    if let Ok(mut guard) = error_log_store().lock() {
        for part in redacted.lines() {
            let clean = part.trim();
            if clean.is_empty() {
                continue;
            }
            if guard.len() >= MAX_ERROR_LOG_LINES {
                guard.pop_front();
            }
            guard.push_back(clean.to_owned());
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CrashReport {
    pub timestamp: String,
    pub thread: String,
    pub summary: String,
    pub entry: String,
    pub offset: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticDevice {
    pub name: String,
    pub vid_pid: String,
    pub connection: String,
    pub kind: String,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsReport {
    pub app_version: String,
    pub os_version: String,
    pub arch: String,
    pub devices: Vec<DiagnosticDevice>,
    pub error_log: Vec<String>,
    pub collected_at: String,
}

#[derive(Clone, Debug, Default, Deserialize, Serialize)]
#[serde(default, rename_all = "camelCase")]
struct CrashAckState {
    acknowledged_offset: u64,
    acknowledged_timestamp: Option<String>,
}

fn crash_log_path() -> PathBuf {
    std::env::temp_dir().join(CRASH_LOG_FILE)
}

fn ack_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(ACK_STATE_FILE)
}

#[tauri::command]
pub fn read_crash_report(app: AppHandle) -> Result<Option<CrashReport>, String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not resolve app data directory: {error}"))?;
    let log_path = crash_log_path();
    let ack_path = ack_file_path(&app_data_dir);
    read_crash_report_from_paths(&log_path, &ack_path)
}

#[tauri::command]
pub fn acknowledge_crash_report(app: AppHandle) -> Result<(), String> {
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not resolve app data directory: {error}"))?;
    fs::create_dir_all(&app_data_dir)
        .map_err(|error| format!("Could not create app data directory: {error}"))?;
    let log_path = crash_log_path();
    let ack_path = ack_file_path(&app_data_dir);
    acknowledge_crash_report_at_paths(&log_path, &ack_path)
}

#[tauri::command]
pub async fn collect_diagnostics(app: AppHandle) -> Result<DiagnosticsReport, String> {
    let app_version = app.package_info().version.to_string();
    let app_data_dir = app
        .path()
        .app_data_dir()
        .map_err(|error| format!("Could not resolve app data directory: {error}"))?;
    tokio::task::spawn_blocking(move || collect_diagnostics_sync(&app_version, &app_data_dir))
        .await
        .map_err(|error| format!("Diagnostics collection failed: {error}"))?
}

fn collect_diagnostics_sync(
    app_version: &str,
    app_data_dir: &Path,
) -> Result<DiagnosticsReport, String> {
    let snapshot = load_cached_snapshot(app_data_dir);
    let devices = collect_diagnostic_devices(&snapshot);
    let error_log = collect_error_log(&snapshot);
    let collected_at = chrono::Utc::now().format("%Y-%m-%dT%H:%M:%SZ").to_string();

    Ok(DiagnosticsReport {
        app_version: app_version.to_owned(),
        os_version: detect_os_version(),
        arch: std::env::consts::ARCH.to_owned(),
        devices,
        error_log,
        collected_at,
    })
}

fn load_cached_snapshot(app_data_dir: &Path) -> HubSnapshot {
    let path = app_data_dir.join(SNAPSHOT_CACHE_FILE);
    fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<HubSnapshot>(&bytes).ok())
        .unwrap_or_default()
}

fn collect_error_log(snapshot: &HubSnapshot) -> Vec<String> {
    let mut lines = VecDeque::with_capacity(MAX_ERROR_LOG_LINES);
    if let Ok(guard) = error_log_store().lock() {
        for entry in guard.iter() {
            if lines.len() >= MAX_ERROR_LOG_LINES {
                lines.pop_front();
            }
            lines.push_back(entry.clone());
        }
    }
    for err in &snapshot.errors {
        let clean = redact_runtime_text(err.trim());
        if !clean.is_empty() && !lines.iter().any(|existing| existing == &clean) {
            if lines.len() >= MAX_ERROR_LOG_LINES {
                lines.pop_front();
            }
            lines.push_back(clean);
        }
    }
    lines.into_iter().collect()
}

fn collect_diagnostic_devices(snapshot: &HubSnapshot) -> Vec<DiagnosticDevice> {
    let mut devices = Vec::new();
    let mut seen = BTreeSet::<(String, String)>::new();

    for headset in &snapshot.headsets {
        let vid_pid = format_vid_pid(&headset.id_vendor, &headset.id_product);
        let raw_name = if !headset.device.trim().is_empty() {
            headset.device.trim().to_owned()
        } else {
            format!("{} {}", headset.vendor.trim(), headset.product.trim())
                .trim()
                .to_owned()
        };
        let name = redact_runtime_text(&raw_name);
        if name.is_empty() {
            continue;
        }
        let connection = snapshot
            .battery_devices
            .iter()
            .find(|b| b.kind.eq_ignore_ascii_case("headset") && names_loosely_match(&b.name, &name))
            .map(|b| redact_runtime_text(b.via.trim()))
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "HID / Wireless".to_owned());

        if seen.insert((vid_pid.clone(), name.to_ascii_lowercase())) {
            devices.push(DiagnosticDevice {
                name,
                vid_pid,
                connection,
                kind: "headset".to_owned(),
            });
        }
    }

    for dev in &snapshot.battery_devices {
        // Prefer the physical model recorded before any user-defined alias.
        let model_name = snapshot
            .device_models
            .get(&dev.key)
            .map(String::as_str)
            .unwrap_or(&dev.name);
        let name = redact_runtime_text(model_name.trim());
        if name.is_empty() {
            continue;
        }
        let vid_pid = extract_vid_pid_from_key(&dev.key).unwrap_or_else(|| "—".to_owned());
        let connection = {
            let via = redact_runtime_text(dev.via.trim());
            if via.is_empty() {
                "Wireless".to_owned()
            } else {
                via
            }
        };
        if seen.insert((vid_pid.clone(), name.to_ascii_lowercase())) {
            devices.push(DiagnosticDevice {
                name,
                vid_pid,
                connection,
                kind: dev.kind.trim().to_ascii_lowercase(),
            });
        }
    }

    if let Ok(api) = crate::drivers::hid_context::current() {
        let mut hid_seen = BTreeSet::<(u16, u16, &'static str)>::new();
        for info in api.device_list() {
            if devices.len() >= MAX_DIAGNOSTIC_DEVICES {
                break;
            }
            let vid = info.vendor_id();
            let pid = info.product_id();
            let bus = bus_label(info.bus_type());
            if !hid_seen.insert((vid, pid, bus)) {
                continue;
            }
            let Some(product) = info
                .product_string()
                .map(str::trim)
                .filter(|s| !s.is_empty())
            else {
                continue;
            };
            let manufacturer = info
                .manufacturer_string()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let display_name = match manufacturer {
                Some(m) if !product.to_ascii_lowercase().starts_with(&m.to_ascii_lowercase()) => {
                    format!("{m} {product}")
                }
                _ => product.to_owned(),
            };
            let name = redact_runtime_text(&display_name);
            let vid_pid = format!("{vid:04x}:{pid:04x}");
            if seen.insert((vid_pid.clone(), name.to_ascii_lowercase())) {
                devices.push(DiagnosticDevice {
                    name,
                    vid_pid,
                    connection: bus.to_owned(),
                    kind: "hid".to_owned(),
                });
            }
        }
    }

    devices.truncate(MAX_DIAGNOSTIC_DEVICES);
    devices
}

fn bus_label(bus: BusType) -> &'static str {
    match bus {
        BusType::Usb => "USB",
        BusType::Bluetooth => "Bluetooth",
        BusType::I2c => "I2C",
        BusType::Spi => "SPI",
        BusType::Unknown => "HID",
    }
}

fn format_vid_pid(vendor: &str, product: &str) -> String {
    let parse_hex = |raw: &str| -> Option<u16> {
        let trimmed = raw.trim();
        let hex = trimmed
            .strip_prefix("0x")
            .or_else(|| trimmed.strip_prefix("0X"))
            .unwrap_or(trimmed);
        u16::from_str_radix(hex, 16).ok()
    };
    match (parse_hex(vendor), parse_hex(product)) {
        (Some(v), Some(p)) => format!("{v:04x}:{p:04x}"),
        _ => "—".to_owned(),
    }
}

fn extract_vid_pid_from_key(key: &str) -> Option<String> {
    let lower = key.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    for i in 0..bytes.len() {
        if i + 9 <= bytes.len()
            && bytes[i..i + 4].iter().all(u8::is_ascii_hexdigit)
            && bytes[i + 4] == b':'
            && bytes[i + 5..i + 9].iter().all(u8::is_ascii_hexdigit)
        {
            return Some(lower[i..i + 9].to_owned());
        }
    }
    None
}

fn names_loosely_match(left: &str, right: &str) -> bool {
    let normalize = |s: &str| -> String {
        s.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|c| c.to_ascii_lowercase())
            .collect()
    };
    let a = normalize(left);
    let b = normalize(right);
    !a.is_empty() && (a == b || (a.len() >= 5 && b.contains(&a)) || (b.len() >= 5 && a.contains(&b)))
}

fn read_crash_report_from_paths(
    log_path: &Path,
    ack_path: &Path,
) -> Result<Option<CrashReport>, String> {
    let bytes = match fs::read(log_path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not read crash log: {error}")),
    };
    if bytes.is_empty() {
        return Ok(None);
    }

    let file_len = bytes.len() as u64;
    let ack = load_ack_state(ack_path);
    if file_len == ack.acknowledged_offset {
        return Ok(None);
    }

    // If the log was truncated or recreated, start scanning from byte 0.
    let start = if file_len < ack.acknowledged_offset {
        0
    } else {
        ack.acknowledged_offset as usize
    };
    let tail = String::from_utf8_lossy(&bytes[start..]);
    let Some(parsed) = parse_last_crash_entry(&tail) else {
        return Ok(None);
    };

    let redacted_entry = cap_lines(&redact_runtime_text(&parsed.entry), MAX_CRASH_ENTRY_LINES);
    let redacted_summary = redact_runtime_text(&parsed.summary);

    Ok(Some(CrashReport {
        timestamp: parsed.timestamp,
        thread: parsed.thread,
        summary: redacted_summary,
        entry: redacted_entry,
        offset: file_len,
    }))
}

fn acknowledge_crash_report_at_paths(log_path: &Path, ack_path: &Path) -> Result<(), String> {
    let (offset, timestamp) = match fs::read(log_path) {
        Ok(bytes) => {
            let text = String::from_utf8_lossy(&bytes);
            let ts = parse_last_crash_entry(&text).map(|entry| entry.timestamp);
            (bytes.len() as u64, ts)
        }
        Err(error) if error.kind() == io::ErrorKind::NotFound => (0, None),
        Err(error) => return Err(format!("Could not inspect crash log: {error}")),
    };

    let state = CrashAckState {
        acknowledged_offset: offset,
        acknowledged_timestamp: timestamp,
    };
    let payload = serde_json::to_vec_pretty(&state)
        .map_err(|error| format!("Could not serialize crash ack state: {error}"))?;
    atomic_write(ack_path, &payload)
        .map_err(|error| format!("Could not save crash ack state: {error}"))
}

fn load_ack_state(ack_path: &Path) -> CrashAckState {
    fs::read(ack_path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<CrashAckState>(&bytes).ok())
        .unwrap_or_default()
}

fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let tmp = path.with_extension("tmp");
    {
        let mut file = fs::File::create(&tmp)?;
        file.write_all(bytes)?;
        file.sync_all()?;
    }
    if fs::rename(&tmp, path).is_err() {
        let _ = fs::remove_file(&tmp);
        fs::write(path, bytes)?;
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ParsedCrashEntry {
    timestamp: String,
    thread: String,
    summary: String,
    entry: String,
}

fn parse_last_crash_entry(text: &str) -> Option<ParsedCrashEntry> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return None;
    }

    let mut entries: Vec<(usize, String, String, String)> = Vec::new();
    let mut offset = 0usize;
    for line in text.split_inclusive('\n') {
        let stripped = line.trim_end_matches(['\r', '\n']);
        if let Some((timestamp, thread, summary)) = parse_crash_header(stripped) {
            entries.push((offset, timestamp, thread, summary));
        }
        offset += line.len();
    }

    if let Some((start_idx, timestamp, thread, summary)) = entries.pop() {
        let entry = text[start_idx..].trim().to_owned();
        return Some(ParsedCrashEntry {
            timestamp,
            thread,
            summary,
            entry,
        });
    }

    // Fallback when a log chunk has panic text without the standard header line.
    let first_line = trimmed
        .lines()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("Unexpected crash")
        .trim()
        .to_owned();
    Some(ParsedCrashEntry {
        timestamp: "unknown".to_owned(),
        thread: "?".to_owned(),
        summary: first_line,
        entry: trimmed.to_owned(),
    })
}

fn parse_crash_header(line: &str) -> Option<(String, String, String)> {
    let after_open = line.strip_prefix('[')?;
    let close_idx = after_open.find("] thread '")?;
    let raw_ts = &after_open[..close_idx];
    let after_thread_prefix = &after_open[close_idx + "] thread '".len()..];
    let thread_end = after_thread_prefix.find("':")?;
    let thread = after_thread_prefix[..thread_end].to_owned();
    let rest = after_thread_prefix[thread_end + 2..].trim();
    let summary = if rest.is_empty() {
        "Application panic".to_owned()
    } else {
        rest.to_owned()
    };
    Some((format_crash_timestamp(raw_ts), thread, summary))
}

fn format_crash_timestamp(raw: &str) -> String {
    let trimmed = raw.trim();
    // Windows SystemTime Debug format: "SystemTime { intervals: 133785620511234567 }"
    if let Some(intervals) = extract_named_u64(trimmed, "intervals:") {
        if intervals >= WINDOWS_EPOCH_TO_UNIX_100NS {
            let unix_secs = ((intervals - WINDOWS_EPOCH_TO_UNIX_100NS) / 10_000_000) as i64;
            if let Some(dt) = DateTime::from_timestamp(unix_secs, 0) {
                return dt.format("%Y-%m-%dT%H:%M:%SZ").to_string();
            }
        }
    }
    // Unix SystemTime Debug format: "SystemTime { tv_sec: 1734090000, tv_nsec: 0 }"
    if let Some(tv_sec) = extract_named_u64(trimmed, "tv_sec:") {
        if let Some(dt) = DateTime::from_timestamp(tv_sec as i64, 0) {
            return dt.format("%Y-%m-%dT%H:%M:%SZ").to_string();
        }
    }
    trimmed.to_owned()
}

fn extract_named_u64(haystack: &str, key: &str) -> Option<u64> {
    let pos = haystack.find(key)?;
    let after = haystack[pos + key.len()..].trim_start();
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    if digits.is_empty() {
        None
    } else {
        digits.parse::<u64>().ok()
    }
}

fn cap_lines(text: &str, max_lines: usize) -> String {
    let mut out = String::new();
    let mut count = 0usize;
    let mut truncated = false;
    for line in text.lines() {
        if count >= max_lines {
            truncated = true;
            break;
        }
        if count > 0 {
            out.push('\n');
        }
        out.push_str(line);
        count += 1;
    }
    if truncated {
        out.push_str("\n... [crash trace truncated]");
    }
    out
}

fn redact_runtime_text(input: &str) -> String {
    let user_profile = std::env::var("USERPROFILE").ok();
    let home = std::env::var("HOME").ok();
    let username = std::env::var("USERNAME").ok();
    let mut extra_paths = Vec::new();
    if let Some(ref p) = user_profile {
        extra_paths.push(p.as_str());
    }
    if let Some(ref h) = home {
        extra_paths.push(h.as_str());
    }
    let extra_users: Vec<&str> = username
        .as_deref()
        .filter(|name| !name.trim().is_empty())
        .into_iter()
        .collect();
    redact_sensitive_text(input, &extra_paths, &extra_users)
}

/// Redacts local user profile paths, usernames, OS device paths, serial numbers,
/// and token-like secrets before any diagnostic text is shown or exported.
pub fn redact_sensitive_text(
    input: &str,
    extra_profile_paths: &[&str],
    extra_usernames: &[&str],
) -> String {
    let mut text = redact_profile_segments(input);
    text = redact_device_paths(&text);
    text = redact_serial_fields(&text);
    text = redact_tokens(&text);

    for path in extra_profile_paths {
        let trimmed = path.trim();
        if trimmed.len() >= 4 {
            text = replace_case_insensitive(&text, trimmed, "<REDACTED_PROFILE>");
            let forward = trimmed.replace('\\', "/");
            if forward != trimmed {
                text = replace_case_insensitive(&text, &forward, "<REDACTED_PROFILE>");
            }
            let escaped = trimmed.replace('\\', "\\\\");
            if escaped != trimmed {
                text = replace_case_insensitive(&text, &escaped, "<REDACTED_PROFILE>");
            }
        }
    }

    for username in extra_usernames {
        let name = username.trim();
        if name.is_empty() {
            continue;
        }
        for prefix in ["USERNAME=", "USER=", "User=", "username="] {
            let needle = format!("{prefix}{name}");
            let repl = format!("{prefix}<REDACTED>");
            text = replace_case_insensitive(&text, &needle, &repl);
        }
        // Avoid mangling common English words like "user" or "test" in prose.
        if !is_generic_username(name) && name.len() >= 3 {
            text = replace_word_case_insensitive(&text, name, "<REDACTED>");
        }
    }

    text
}

fn is_generic_username(name: &str) -> bool {
    matches!(
        name.to_ascii_lowercase().as_str(),
        "user" | "admin" | "administrator" | "guest" | "owner" | "test" | "root" | "default"
    )
}

fn redact_profile_segments(input: &str) -> String {
    let mut result = String::with_capacity(input.len());
    let lower = input.to_ascii_lowercase();
    let bytes = lower.as_bytes();
    let mut i = 0usize;

    while i < input.len() {
        // Match `<drive>:\Users\<name>`, `<drive>:/Users/<name>`, `<drive>:\\Users\\<name>`,
        // or Unix `/Users/<name>` and `/home/<name>`.
        let matched = match_users_prefix(&lower[i..]);
        if let Some(prefix_len) = matched {
            let prefix_end = i + prefix_len;
            if let Some(seg_end) = find_path_segment_end(input, prefix_end) {
                result.push_str(&input[i..prefix_end]);
                result.push_str("<REDACTED>");
                i = seg_end;
                continue;
            }
        }

        // Advance by one UTF-8 char.
        if let Some(ch) = input[i..].chars().next() {
            result.push(ch);
            i += ch.len_utf8();
        } else {
            let _ = bytes;
            break;
        }
    }

    result
}

fn match_users_prefix(lower_slice: &str) -> Option<usize> {
    let b = lower_slice.as_bytes();
    // Drive letter prefix: `c:\users\`, `c:/users/`, `c:\\users\\`
    if b.len() >= 10 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        if lower_slice[2..].starts_with("\\users\\") {
            return Some(9);
        }
        if lower_slice[2..].starts_with("/users/") {
            return Some(9);
        }
        if lower_slice[2..].starts_with("\\\\users\\\\") {
            return Some(11);
        }
    }
    // Unix / macOS home prefix when preceded by start, whitespace, quote, or punctuation.
    if lower_slice.starts_with("/users/") {
        return Some(7);
    }
    if lower_slice.starts_with("/home/") {
        return Some(6);
    }
    None
}

fn find_path_segment_end(input: &str, start: usize) -> Option<usize> {
    if start >= input.len() {
        return None;
    }
    let mut end = start;
    for (rel_idx, ch) in input[start..].char_indices() {
        if matches!(
            ch,
            '\\' | '/' | '"' | '\'' | ')' | ']' | '}' | ',' | ';' | '<' | '>' | '\r' | '\n'
        ) || ch.is_whitespace()
        {
            end = start + rel_idx;
            break;
        }
        end = start + rel_idx + ch.len_utf8();
    }
    if end > start {
        Some(end)
    } else {
        None
    }
}

fn redact_device_paths(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let lower = input.to_ascii_lowercase();
    let mut i = 0usize;

    while i < input.len() {
        if lower[i..].starts_with("\\\\?\\hid#")
            || lower[i..].starts_with("\\\\?\\usb#")
            || lower[i..].starts_with("\\\\?\\bth")
        {
            let mut end = i + 8;
            for (rel_idx, ch) in input[i..].char_indices() {
                if ch.is_whitespace() || matches!(ch, '"' | '\'' | ')' | ']' | ',') {
                    end = i + rel_idx;
                    break;
                }
                end = i + rel_idx + ch.len_utf8();
            }
            out.push_str("<REDACTED_DEVICE_PATH>");
            i = end;
            continue;
        }
        if let Some(ch) = input[i..].chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn redact_serial_fields(input: &str) -> String {
    let mut out_lines = Vec::new();
    for line in input.lines() {
        let lower = line.to_ascii_lowercase();
        let mut replaced = line.to_owned();
        for key in ["serial_number", "serialnumber", "serial"] {
            if let Some(pos) = lower.find(key) {
                let after_key = &line[pos + key.len()..];
                let trimmed = after_key.trim_start();
                if trimmed.starts_with(':') || trimmed.starts_with('=') {
                    let sep_len = after_key.len() - trimmed.len() + 1;
                    let prefix = &line[..pos + key.len() + sep_len];
                    let rest = &line[pos + key.len() + sep_len..];
                    let rest_trim = rest.trim_start();
                    // Keep already-masked values intact.
                    if !rest_trim.starts_with("****") && !rest_trim.starts_with("not reported") {
                        replaced = format!("{prefix} <REDACTED>");
                        break;
                    }
                }
            }
        }
        out_lines.push(replaced);
    }
    let mut joined = out_lines.join("\n");
    if input.ends_with('\n') {
        joined.push('\n');
    }
    joined
}

fn redact_tokens(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0usize;
    while i < input.len() {
        let rest = &input[i..];
        let is_token = ["ghp_", "github_pat_", "gho_", "ghu_", "ghs_", "ghr_"]
            .iter()
            .any(|prefix| rest.starts_with(prefix));
        if is_token {
            let mut end = i;
            for (rel_idx, ch) in rest.char_indices() {
                if !(ch.is_ascii_alphanumeric() || ch == '_') {
                    end = i + rel_idx;
                    break;
                }
                end = i + rel_idx + ch.len_utf8();
            }
            out.push_str("<REDACTED_TOKEN>");
            i = end;
            continue;
        }
        if let Some(ch) = rest.chars().next() {
            out.push(ch);
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    out
}

fn replace_case_insensitive(haystack: &str, needle: &str, replacement: &str) -> String {
    if needle.is_empty() {
        return haystack.to_owned();
    }
    let lower_haystack = haystack.to_ascii_lowercase();
    let lower_needle = needle.to_ascii_lowercase();
    if lower_haystack.len() != haystack.len() || lower_needle.len() != needle.len() {
        // Fallback if non-ASCII case folding changes byte lengths.
        return haystack.replace(needle, replacement);
    }

    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    for (idx, _) in lower_haystack.match_indices(&lower_needle) {
        out.push_str(&haystack[last..idx]);
        out.push_str(replacement);
        last = idx + needle.len();
    }
    out.push_str(&haystack[last..]);
    out
}

fn replace_word_case_insensitive(haystack: &str, word: &str, replacement: &str) -> String {
    let lower_haystack = haystack.to_ascii_lowercase();
    let lower_word = word.to_ascii_lowercase();
    if lower_haystack.len() != haystack.len() || lower_word.len() != word.len() {
        return haystack.to_owned();
    }

    let is_boundary = |idx: usize, is_before: bool| -> bool {
        let slice = if is_before {
            &haystack[..idx]
        } else {
            &haystack[idx..]
        };
        let ch = if is_before {
            slice.chars().next_back()
        } else {
            slice.chars().next()
        };
        !matches!(ch, Some(c) if c.is_ascii_alphanumeric() || c == '_')
    };

    let mut out = String::with_capacity(haystack.len());
    let mut last = 0usize;
    for (idx, _) in lower_haystack.match_indices(&lower_word) {
        let end = idx + word.len();
        if idx >= last && is_boundary(idx, true) && is_boundary(end, false) {
            out.push_str(&haystack[last..idx]);
            out.push_str(replacement);
            last = end;
        }
    }
    out.push_str(&haystack[last..]);
    out
}

#[cfg(windows)]
fn detect_os_version() -> String {
    if let Some(info) = read_windows_registry_version() {
        return info;
    }
    format!("Windows ({})", std::env::consts::ARCH)
}

#[cfg(not(windows))]
fn detect_os_version() -> String {
    format!("{} ({})", std::env::consts::OS, std::env::consts::ARCH)
}

#[cfg(windows)]
fn read_windows_registry_version() -> Option<String> {
    use std::{ffi::c_void, ptr};

    type Hkey = *mut c_void;
    const HKEY_LOCAL_MACHINE: Hkey = (-2147483646i32) as isize as Hkey;
    const KEY_QUERY_VALUE: u32 = 0x0001;
    const REG_SZ: u32 = 1;
    const REG_DWORD: u32 = 4;
    const ERROR_SUCCESS: u32 = 0;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            sub_key: *const u16,
            options: u32,
            desired: u32,
            result: *mut Hkey,
        ) -> u32;
        fn RegQueryValueExW(
            hkey: Hkey,
            value_name: *const u16,
            reserved: *mut u32,
            reg_type: *mut u32,
            data: *mut u8,
            len: *mut u32,
        ) -> u32;
        fn RegCloseKey(hkey: Hkey) -> u32;
    }

    struct KeyGuard(Hkey);
    impl Drop for KeyGuard {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    fn wide(value: &str) -> Vec<u16> {
        value.encode_utf16().chain(std::iter::once(0)).collect()
    }

    fn query_str(hkey: Hkey, name: &str) -> Option<String> {
        let name_w = wide(name);
        let mut value_type = 0u32;
        let mut size = 0u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                ptr::null_mut(),
                &mut value_type,
                ptr::null_mut(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS || value_type != REG_SZ || size < 2 {
            return None;
        }
        let mut buf = vec![0u16; (size as usize).div_ceil(2)];
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                ptr::null_mut(),
                &mut value_type,
                buf.as_mut_ptr().cast::<u8>(),
                &mut size,
            )
        };
        if status != ERROR_SUCCESS {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let text = String::from_utf16_lossy(&buf[..end]).trim().to_owned();
        if text.is_empty() {
            None
        } else {
            Some(text)
        }
    }

    fn query_dword(hkey: Hkey, name: &str) -> Option<u32> {
        let name_w = wide(name);
        let mut value_type = 0u32;
        let mut value = 0u32;
        let mut size = std::mem::size_of::<u32>() as u32;
        let status = unsafe {
            RegQueryValueExW(
                hkey,
                name_w.as_ptr(),
                ptr::null_mut(),
                &mut value_type,
                (&mut value as *mut u32).cast::<u8>(),
                &mut size,
            )
        };
        if status == ERROR_SUCCESS && value_type == REG_DWORD {
            Some(value)
        } else {
            None
        }
    }

    let subkey = wide(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion");
    let mut raw_key: Hkey = ptr::null_mut();
    let status = unsafe {
        RegOpenKeyExW(
            HKEY_LOCAL_MACHINE,
            subkey.as_ptr(),
            0,
            KEY_QUERY_VALUE,
            &mut raw_key,
        )
    };
    if status != ERROR_SUCCESS || raw_key.is_null() {
        return None;
    }
    let _guard = KeyGuard(raw_key);

    let product_raw = query_str(raw_key, "ProductName").unwrap_or_else(|| "Windows".to_owned());
    let build_str = query_str(raw_key, "CurrentBuildNumber")
        .or_else(|| query_str(raw_key, "CurrentBuild"));
    let build_num = build_str.as_deref().and_then(|s| s.parse::<u32>().ok());
    let product = if build_num.is_some_and(|b| b >= 22000) {
        product_raw.replacen("Windows 10", "Windows 11", 1)
    } else {
        product_raw
    };
    let display_ver = query_str(raw_key, "DisplayVersion").or_else(|| query_str(raw_key, "ReleaseId"));
    let ubr = query_dword(raw_key, "UBR");

    let mut out = product;
    if let Some(ver) = display_ver {
        out.push(' ');
        out.push_str(&ver);
    }
    if let Some(build) = build_str {
        out.push_str(" (Build ");
        out.push_str(&build);
        if let Some(u) = ubr {
            out.push('.');
            out.push_str(&u.to_string());
        }
        out.push(')');
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_test_dir(label: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!(
            "gearpulse-feedback-test-{label}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).expect("create temp test dir");
        dir
    }

    #[test]
    fn redacts_windows_and_unix_user_paths_without_mangling_prose() {
        let raw = r#"panicked at C:\Users\Alice\Desktop\GearPulse\src\lib.rs:42
also saw c:/users/bob.smith/AppData/Roaming/GearPulse
escaped C:\\Users\\user\\project\\main.rs
unix /home/charlie/.config and /Users/dana/Library
user cancelled operation on Wireless user guide"#;

        let redacted = redact_sensitive_text(
            raw,
            &[r"C:\Users\user", r"C:\Users\Alice"],
            &["user", "Alice"],
        );

        assert!(!redacted.contains("Alice"));
        assert!(!redacted.contains("bob.smith"));
        assert!(!redacted.contains("charlie"));
        assert!(!redacted.contains("dana"));
        assert!(redacted.contains(r"C:\Users\<REDACTED>"));
        assert!(redacted.contains("c:/users/<REDACTED>/AppData"));
        assert!(redacted.contains(r"C:\\Users\\<REDACTED>\\project"));
        assert!(redacted.contains("/home/<REDACTED>/.config"));
        assert!(redacted.contains("/Users/<REDACTED>/Library"));
        // Generic word "user" in normal prose stays readable.
        assert!(redacted.contains("user cancelled operation on Wireless user guide"));
    }

    #[test]
    fn redacts_hid_device_paths_serials_and_tokens() {
        let raw = concat!(
            "open failed for \\\\?\\hid#vid_046d&pid_c548&mi_02#8&1234abcd&0&0000#{4d1e55b2-f16f-11cf-88cb-001111000030}\n",
            "serial_number: \"SN987654321\"\n",
            "serial        **** (masked)\n",
            "auth=ghp_1234567890abcdefABCDEF token=github_pat_secret999\n"
        );
        let redacted = redact_sensitive_text(raw, &[], &[]);
        assert!(!redacted.contains("1234abcd"));
        assert!(!redacted.contains("SN987654321"));
        assert!(!redacted.contains("ghp_1234567890"));
        assert!(!redacted.contains("github_pat_secret999"));
        assert!(redacted.contains("<REDACTED_DEVICE_PATH>"));
        assert!(redacted.contains("serial_number: <REDACTED>"));
        assert!(redacted.contains("serial        **** (masked)"));
        assert!(redacted.contains("<REDACTED_TOKEN>"));
    }

    #[test]
    fn parses_last_crash_entry_and_respects_acknowledgment_offset() {
        let dir = temp_test_dir("crash-ack");
        let log_path = dir.join("gearpulse-crash.log");
        let ack_path = dir.join("feedback_crash_ack.json");

        let first_crash = concat!(
            "[SystemTime { intervals: 133785620510000000 }] thread 'main': panicked at src/first.rs:10:1: boom 1\n",
            "   0: std::panicking::begin_panic\n",
            "\n"
        );
        let second_crash = concat!(
            "[SystemTime { intervals: 134100999990000000 }] thread 'poller': panicked at C:\\Users\\Alice\\src\\second.rs:20:5: boom 2\n",
            "   0: gearpulse_lib::poll_devices\n",
            "   1: std::sys::backtrace\n",
            "\n"
        );
        fs::write(&log_path, format!("{first_crash}{second_crash}")).unwrap();

        let report = read_crash_report_from_paths(&log_path, &ack_path)
            .unwrap()
            .expect("expected unacknowledged crash");
        assert_eq!(report.thread, "poller");
        assert!(report.summary.contains("boom 2"));
        assert!(!report.summary.contains("Alice"));
        assert!(report.entry.contains(r"C:\Users\<REDACTED>\src\second.rs"));
        assert!(!report.entry.contains("boom 1"));
        assert_ne!(report.timestamp, "unknown");

        acknowledge_crash_report_at_paths(&log_path, &ack_path).unwrap();
        assert!(read_crash_report_from_paths(&log_path, &ack_path)
            .unwrap()
            .is_none());

        // Appending a third crash makes it visible again without re-showing older ones.
        let third_crash =
            "[2026-12-13T11:30:00Z] thread 'audio': panicked at src/audio.rs:9:1: boom 3\n   0: frame\n\n";
        let mut f = fs::OpenOptions::new().append(true).open(&log_path).unwrap();
        f.write_all(third_crash.as_bytes()).unwrap();
        drop(f);

        let next = read_crash_report_from_paths(&log_path, &ack_path)
            .unwrap()
            .expect("expected new crash after ack");
        assert_eq!(next.timestamp, "2026-12-13T11:30:00Z");
        assert_eq!(next.thread, "audio");
        assert!(next.summary.contains("boom 3"));
        assert!(!next.entry.contains("boom 2"));

        // Truncated/recreated log resets offset cleanly.
        fs::write(&log_path, first_crash).unwrap();
        let reset = read_crash_report_from_paths(&log_path, &ack_path)
            .unwrap()
            .expect("expected crash after log truncation");
        assert!(reset.summary.contains("boom 1"));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn extract_vid_pid_handles_common_device_keys() {
        assert_eq!(
            extract_vid_pid_from_key("logitech-046d:c548-slot1"),
            Some("046d:c548".to_owned())
        );
        assert_eq!(
            extract_vid_pid_from_key("046D:0AF7"),
            Some("046d:0af7".to_owned())
        );
        assert_eq!(extract_vid_pid_from_key("bt-headset"), None);
    }

    #[test]
    fn error_log_is_bounded_to_200_redacted_lines() {
        for idx in 0..250 {
            push_error_log(format!(
                "err {idx}: failed opening C:\\Users\\Alice\\file_{idx}.log"
            ));
        }
        let snapshot = HubSnapshot {
            errors: vec!["snapshot error for C:\\Users\\Bob\\cache.json".to_owned()],
            ..HubSnapshot::default()
        };
        let lines = collect_error_log(&snapshot);
        assert_eq!(lines.len(), MAX_ERROR_LOG_LINES);
        assert!(lines.iter().all(|l| !l.contains("Alice") && !l.contains("Bob")));
        assert!(lines.last().is_some_and(|l| l.contains("snapshot error")));
    }

    #[test]
    fn os_version_detection_returns_non_empty_string() {
        let ver = detect_os_version();
        assert!(!ver.trim().is_empty());
    }
}
