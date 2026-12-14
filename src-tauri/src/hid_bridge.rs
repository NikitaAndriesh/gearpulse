use std::collections::HashMap;
use std::ffi::CString;
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc, Mutex,
};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use hidapi::{DeviceInfo, HidDevice, MAX_REPORT_DESCRIPTOR_SIZE};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, State};

const REPORT_BUFFER_SIZE: usize = 513;
const MAX_COLLECTION_DEPTH: usize = 64;

#[derive(Clone)]
pub struct HidBridgeState {
    devices: Arc<Mutex<HashMap<String, OpenDevice>>>,
}

impl HidBridgeState {
    pub fn new() -> Self {
        Self {
            devices: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    fn execute(&self, app: AppHandle, id: u64, command: Command) -> Result<Value, String> {
        // Control transfers for already open handles must not wait for discovery.
        let inventory = if matches!(command, Command::List { .. } | Command::Open { .. }) {
            Some(crate::drivers::hid_context::current()?)
        } else {
            None
        };
        let mut devices = self.devices.lock().map_err(|error| error.to_string())?;
        match command {
            Command::List { vendor_ids, usages } => {
                let api = inventory.ok_or("Missing HID inventory")?;
                let interfaces: HashMap<_, _> = api
                    .device_list()
                    .filter_map(|info| Some((info.path().to_str().ok()?, info)))
                    .collect();
                devices.retain(|key, _| interfaces.contains_key(key.as_str()));

                let list_all = vendor_ids.is_empty() && usages.is_empty();
                let mut summaries = Vec::new();
                for (key, info) in interfaces {
                    let vendor_matches = vendor_ids.contains(&info.vendor_id());
                    let (usage_page, usage) = (info.usage_page(), info.usage());
                    let enumerated_usage_matches = usages
                        .iter()
                        .any(|filter| filter.matches(usage_page, usage));
                    // Windows paths identify individual top-level collections, so the
                    // enumerated usage can rule out unrelated interfaces before opening.
                    let enumerated_usage_complete = cfg!(target_os = "windows") && usage_page != 0;
                    if !list_all
                        && !vendor_matches
                        && (usages.is_empty()
                            || (enumerated_usage_complete && !enumerated_usage_matches))
                    {
                        continue;
                    }
                    let collections = match devices.get(key) {
                        Some(device) => device.collections.clone(),
                        None => {
                            let handle = api.open_path(info.path()).ok();
                            describe_collections(handle.as_ref(), Some(info))
                        }
                    };
                    // The WebHID shim sends vendor filters and vendor-defined usage-only
                    // filters as separate alternatives, then applies its full filters in JS.
                    if !list_all
                        && !vendor_matches
                        && !enumerated_usage_matches
                        && !usages.iter().any(|filter| {
                            collections.iter().any(|collection| {
                                filter.matches(collection.usage_page, collection.usage)
                            })
                        })
                    {
                        continue;
                    }
                    summaries.push(DeviceSummary {
                        key,
                        vendor_id: info.vendor_id(),
                        product_id: info.product_id(),
                        product_name: info.product_string().unwrap_or_default(),
                        collections,
                    });
                }
                summaries.sort_unstable_by_key(|summary| summary.key);
                return Ok(json!({ "id": id, "ok": true, "devices": summaries }));
            }
            Command::Open { device } => {
                if let std::collections::hash_map::Entry::Vacant(entry) = devices.entry(device) {
                    let path =
                        CString::new(entry.key().as_bytes()).map_err(|error| error.to_string())?;
                    let api = inventory.ok_or("Missing HID inventory")?;
                    let handle = api.open_path(&path).map_err(|error| error.to_string())?;
                    let info = api
                        .device_list()
                        .find(|info| info.path() == path.as_c_str());
                    let collections = describe_collections(Some(&handle), info);
                    entry.insert(OpenDevice {
                        listener: None,
                        handle: Arc::new(Mutex::new(handle)),
                        collections,
                    });
                }
            }
            Command::Close { device } => {
                devices.remove(&device);
            }
            Command::Listen { device } => {
                let opened = devices.get_mut(&device).ok_or("HID device is not open")?;
                opened.listen(app, device)?;
            }
            Command::Unlisten { device } => {
                if let Some(opened) = devices.get_mut(&device) {
                    opened.listener = None;
                }
            }
            Command::SendReport {
                device,
                report_id,
                data,
            } => {
                let report = framed_report(report_id, data);
                let written = with_handle(&devices, &device, |handle| handle.write(&report))?;
                if written < report.len() {
                    return Err(format!(
                        "HID write sent {written} of {} bytes",
                        report.len()
                    ));
                }
            }
            Command::SendFeatureReport {
                device,
                report_id,
                data,
            } => {
                let report = framed_report(report_id, data);
                with_handle(&devices, &device, |handle| {
                    handle.send_feature_report(&report)
                })?;
            }
            Command::ReceiveFeatureReport { device, report_id } => {
                let data =
                    receive_report(&devices, &device, report_id, HidDevice::get_feature_report)?;
                return Ok(json!({ "id": id, "ok": true, "data": data }));
            }
            Command::ReceiveInputReport { device, report_id } => {
                let data = receive_report(&devices, &device, report_id, get_input_report)?;
                return Ok(json!({ "id": id, "ok": true, "data": data }));
            }
        }

        Ok(json!({ "id": id, "ok": true }))
    }
}

#[derive(Deserialize)]
#[serde(
    tag = "type",
    rename_all = "camelCase",
    rename_all_fields = "camelCase"
)]
enum Command {
    List {
        #[serde(default)]
        vendor_ids: Vec<u16>,
        #[serde(default)]
        usages: Vec<UsageFilter>,
    },
    Open {
        device: String,
    },
    Close {
        device: String,
    },
    Listen {
        device: String,
    },
    Unlisten {
        device: String,
    },
    SendReport {
        device: String,
        report_id: u8,
        data: Vec<u8>,
    },
    SendFeatureReport {
        device: String,
        report_id: u8,
        data: Vec<u8>,
    },
    ReceiveFeatureReport {
        device: String,
        report_id: u8,
    },
    ReceiveInputReport {
        device: String,
        report_id: u8,
    },
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UsageFilter {
    usage_page: u16,
    usage: Option<u16>,
}

impl UsageFilter {
    fn matches(&self, page: u16, usage: u16) -> bool {
        self.usage_page == page && self.usage.is_none_or(|expected| expected == usage)
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct DeviceSummary<'a> {
    key: &'a str,
    vendor_id: u16,
    product_id: u16,
    product_name: &'a str,
    collections: Vec<Collection>,
}

#[tauri::command]
pub async fn hid_bridge_command(
    app: AppHandle,
    state: State<'_, HidBridgeState>,
    frame: String,
) -> Result<String, String> {
    let error_reply =
        |id, error: String| json!({ "id": id, "ok": false, "error": error }).to_string();
    let frame: Value = match serde_json::from_str(&frame) {
        Ok(frame) => frame,
        Err(error) => return Ok(error_reply(0, error.to_string())),
    };
    let Some(id) = frame.get("id").and_then(Value::as_u64) else {
        return Ok(error_reply(
            0,
            "HID bridge command requires a numeric id".into(),
        ));
    };
    let command = match serde_json::from_value(frame) {
        Ok(command) => command,
        Err(error) => return Ok(error_reply(id, error.to_string())),
    };
    let bridge = state.inner().clone();
    let result =
        tauri::async_runtime::spawn_blocking(move || bridge.execute(app, id, command)).await;
    Ok(match result {
        Ok(Ok(reply)) => reply.to_string(),
        Ok(Err(error)) => error_reply(id, error),
        Err(error) => error_reply(id, error.to_string()),
    })
}

struct OpenDevice {
    // Dropping the listener joins its thread before the handle is released.
    listener: Option<Listener>,
    handle: Arc<Mutex<HidDevice>>,
    collections: Vec<Collection>,
}

impl OpenDevice {
    fn listen(&mut self, app: AppHandle, key: String) -> Result<(), String> {
        if self.listener.as_ref().is_some_and(Listener::is_running) {
            return Ok(());
        }
        self.listener = None;
        let numbered = self.collections.iter().any(|collection| {
            collection
                .input_reports
                .iter()
                .any(|report| report.report_id != 0)
        });
        let handle = Arc::clone(&self.handle);
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = thread::Builder::new()
            .name("hid-bridge-reader".into())
            .spawn(move || {
                let mut buffer = [0; REPORT_BUFFER_SIZE];
                while !stopping.load(Ordering::Acquire) {
                    // An idle reader leaves the device lock available to writes and
                    // control transfers. On Windows HIDAPI keeps the read pending.
                    let read = match handle.lock() {
                        Ok(handle) => handle.read_timeout(&mut buffer, 0),
                        Err(_) => break,
                    };
                    let Ok(size) = read else { break };
                    if size == 0 {
                        thread::park_timeout(Duration::from_millis(2));
                        continue;
                    }
                    if stopping.load(Ordering::Acquire) {
                        break;
                    }
                    let Some(report) = buffer.get(..size) else { break };
                    // HIDAPI already removes Windows' synthetic zero byte for
                    // unnumbered interrupt reports. Their first byte is payload.
                    let (report_id, data) = if numbered {
                        (report[0], &report[1..])
                    } else {
                        (0, report)
                    };
                    let event = json!({ "type": "inputReport", "device": key, "reportId": report_id, "data": data });
                    if app.emit("hid-bridge-event", event.to_string()).is_err() {
                        break;
                    }
                }
            })
            .map_err(|error| error.to_string())?;
        self.listener = Some(Listener {
            stop,
            thread: Some(thread),
        });
        Ok(())
    }
}

struct Listener {
    stop: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl Listener {
    fn is_running(&self) -> bool {
        self.thread
            .as_ref()
            .is_some_and(|thread| !thread.is_finished())
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }
    }
}

fn with_handle<T>(
    devices: &HashMap<String, OpenDevice>,
    key: &str,
    operation: impl FnOnce(&HidDevice) -> hidapi::HidResult<T>,
) -> Result<T, String> {
    let device = devices.get(key).ok_or("HID device is not open")?;
    let handle = device.handle.lock().map_err(|error| error.to_string())?;
    operation(&handle).map_err(|error| error.to_string())
}

fn framed_report(report_id: u8, data: Vec<u8>) -> Vec<u8> {
    let mut report = Vec::with_capacity(data.len() + 1);
    report.push(report_id);
    report.extend(data);
    report
}

fn receive_report(
    devices: &HashMap<String, OpenDevice>,
    key: &str,
    report_id: u8,
    read: impl FnOnce(&HidDevice, &mut [u8]) -> hidapi::HidResult<usize>,
) -> Result<Vec<u8>, String> {
    let mut buffer = [0; REPORT_BUFFER_SIZE];
    buffer[0] = report_id;
    let size = with_handle(devices, key, |handle| read(handle, &mut buffer))?;
    // HIDAPI's control getters include the report ID even when it is zero.
    buffer
        .get(1..size)
        .map(<[u8]>::to_vec)
        .ok_or_else(|| "Invalid HID control report length".into())
}

fn get_input_report(handle: &HidDevice, buffer: &mut [u8]) -> hidapi::HidResult<usize> {
    #[cfg(any(target_os = "windows", target_os = "linux"))]
    {
        handle.get_input_report(buffer)
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux")))]
    {
        let report_id = buffer[0];
        let (offset, expected_id) = if report_id == 0 {
            (1, 0)
        } else {
            (0, report_id)
        };
        let size = handle.read_timeout(&mut buffer[offset..], 0)?;
        if size == 0 || buffer[0] != expected_id {
            return Err(hidapi::HidError::HidApiError {
                message: "Requested input report is unavailable".into(),
            });
        }
        Ok(size + offset)
    }
}

fn describe_collections(handle: Option<&HidDevice>, info: Option<&DeviceInfo>) -> Vec<Collection> {
    let mut buffer = [0; MAX_REPORT_DESCRIPTOR_SIZE];
    let mut collections = handle
        .and_then(|handle| handle.get_report_descriptor(&mut buffer).ok())
        .and_then(|size| buffer.get(..size))
        .and_then(parse_report_descriptor)
        .unwrap_or_default();
    if let Some(info) = info {
        let (page, usage) = (info.usage_page(), info.usage());
        if !collections
            .iter()
            .any(|collection| (collection.usage_page, collection.usage) == (page, usage))
        {
            collections.push(Collection::new(page, usage, 1));
        }
    }
    collections
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Collection {
    usage_page: u16,
    usage: u16,
    #[serde(rename = "type")]
    kind: u8,
    children: Vec<Self>,
    input_reports: Vec<Report>,
    output_reports: Vec<Report>,
    feature_reports: Vec<Report>,
}

impl Collection {
    fn new(usage_page: u16, usage: u16, kind: u8) -> Self {
        Self {
            usage_page,
            usage,
            kind,
            children: Vec::new(),
            input_reports: Vec::new(),
            output_reports: Vec::new(),
            feature_reports: Vec::new(),
        }
    }

    fn add_report_item(&mut self, tag: u8, globals: Globals) {
        let reports = match tag {
            0x80 => &mut self.input_reports,
            0x90 => &mut self.output_reports,
            0xb0 => &mut self.feature_reports,
            _ => return,
        };
        let item = ReportItem {
            report_size: globals.report_size,
            report_count: globals.report_count,
        };
        if let Some(report) = reports
            .iter_mut()
            .find(|report| report.report_id == globals.report_id)
        {
            report.items.push(item);
        } else {
            reports.push(Report {
                report_id: globals.report_id,
                items: vec![item],
            });
        }
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct Report {
    report_id: u8,
    items: Vec<ReportItem>,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
struct ReportItem {
    report_size: u32,
    report_count: u32,
}

#[derive(Clone, Copy, Default)]
struct Globals {
    usage_page: u16,
    report_id: u8,
    report_size: u32,
    report_count: u32,
}

fn parse_report_descriptor(mut bytes: &[u8]) -> Option<Vec<Collection>> {
    let mut collections = Vec::new();
    let mut parents: Vec<Collection> = Vec::new();
    let mut globals = Globals::default();
    let mut saved_globals = Vec::new();
    let mut usage = None;

    while let Some((&prefix, remaining)) = bytes.split_first() {
        if prefix == 0xfe {
            let length = usize::from(*remaining.first()?);
            bytes = remaining.get(2 + length..)?;
            continue;
        }

        let length = [0, 1, 2, 4][usize::from(prefix & 0x03)];
        let data = remaining.get(..length)?;
        bytes = &remaining[length..];
        let mut value = [0; 4];
        value[..length].copy_from_slice(data);
        let value = u32::from_le_bytes(value);
        let tag = prefix & 0xfc;

        match tag {
            0x04 => globals.usage_page = u16::try_from(value).ok()?,
            0x74 => globals.report_size = value,
            0x84 => globals.report_id = u8::try_from(value).ok()?,
            0x94 => globals.report_count = value,
            0xa4 => saved_globals.push(globals),
            0xb4 => globals = saved_globals.pop()?,
            0x08 | 0x18 => {
                // A four-byte local usage includes its own usage page.
                let page = if length == 4 {
                    (value >> 16) as u16
                } else {
                    globals.usage_page
                };
                usage.get_or_insert((page, value as u16));
            }
            0xa0 => {
                if parents.len() == MAX_COLLECTION_DEPTH {
                    return None;
                }
                let (page, usage) = usage.unwrap_or((globals.usage_page, 0));
                parents.push(Collection::new(page, usage, u8::try_from(value).ok()?));
            }
            0xc0 => {
                let collection = parents.pop()?;
                if let Some(parent) = parents.last_mut() {
                    parent.children.push(collection);
                } else {
                    collections.push(collection);
                }
            }
            0x80 | 0x90 | 0xb0 => {
                // Describe the report at every enclosing collection. The
                // driver registry often checks only the application collection.
                for collection in &mut parents {
                    collection.add_report_item(tag, globals);
                }
            }
            _ => {}
        }
        // HID local items apply only to the next main item.
        if prefix & 0x0c == 0 {
            usage = None;
        }
    }

    parents.is_empty().then_some(collections)
}

#[cfg(test)]
mod tests {
    use super::parse_report_descriptor;

    #[test]
    fn groups_numbered_reports_and_keeps_their_item_sizes() {
        let descriptor = [
            0x06, 0x00, 0xff, // Usage Page (vendor-defined)
            0x0a, 0x11, 0x02, // Usage 0x0211
            0xa1, 0x01, // Application collection
            0x85, 0x05, // Report ID 5
            0x75, 0x08, 0x95, 0x10, 0x81, 0x02, // Input: 16 bytes
            0x91, 0x02, // Output: 16 bytes
            0x95, 0x02, 0x91, 0x02, // Same output report: 2 more bytes
            0x85, 0x06, 0xb1, 0x02, // Feature report 6: 2 bytes
            0xc0,
        ];

        let collections = parse_report_descriptor(&descriptor).unwrap();
        let collection = &collections[0];
        assert_eq!(collections.len(), 1);
        assert_eq!((collection.usage_page, collection.usage), (0xff00, 0x0211));
        assert_eq!(collection.kind, 1);
        assert_eq!(collection.input_reports[0].report_id, 5);
        assert_eq!(collection.input_reports[0].items[0].report_size, 8);
        assert_eq!(collection.input_reports[0].items[0].report_count, 16);
        assert_eq!(collection.output_reports.len(), 1);
        assert_eq!(collection.output_reports[0].items[1].report_count, 2);
        assert_eq!(collection.feature_reports[0].report_id, 6);
        assert!(collection.children.is_empty());
    }

    #[test]
    fn retains_nested_reports_and_restores_globals_for_unnumbered_reports() {
        let descriptor = [
            0x05, 0x01, 0x09, 0x02, 0xa1, 0x01, // Mouse collection
            0x75, 0x08, 0x95, 0x03, 0xa4, // Save the global state
            0x0b, 0x01, 0x00, 0x01, 0xff, 0xa1, 0x02, // Extended child usage
            0x85, 0x04, 0x95, 0x02, 0xb1, 0x02, 0xc0, // Child feature report
            0xb4, 0x80, 0xc0, // Restore globals and add unnumbered input
            0x09, 0x06, 0xa0, 0x90, 0xc0, // Second root with a zero-size item
        ];

        let collections = parse_report_descriptor(&descriptor).unwrap();
        assert_eq!(collections.len(), 2);
        let mouse = &collections[0];
        assert_eq!((mouse.usage_page, mouse.usage), (1, 2));
        let child = &mouse.children[0];
        assert_eq!((child.usage_page, child.usage, child.kind), (0xff01, 1, 2));
        assert_eq!(child.feature_reports[0].report_id, 4);
        assert_eq!(mouse.feature_reports[0].report_id, 4);
        assert_eq!(mouse.input_reports[0].report_id, 0);
        assert_eq!(mouse.input_reports[0].items[0].report_count, 3);
        assert_eq!(collections[1].usage, 6);
        assert_eq!(collections[1].output_reports[0].report_id, 0);
    }

    #[test]
    fn skips_long_items_and_rejects_truncated_descriptors() {
        let descriptor = [0x05, 1, 0xfe, 2, 0x99, 0xc0, 0x85, 0x09, 2, 0xa1, 1, 0xc0];
        assert_eq!(parse_report_descriptor(&descriptor).unwrap()[0].usage, 2);
        for malformed in [&descriptor[..5], &[0x06, 0x01], &[0xa1, 0x01], &[0xc0]] {
            assert!(parse_report_descriptor(malformed).is_none());
        }
    }
}
