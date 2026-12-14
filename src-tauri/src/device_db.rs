//! Hot-updatable external device database.
//!
//! The copy embedded at build time (`data/devices-db.json`) ships with the app.
//! A newer or more complete database can be placed at `<app data dir>/devices-db.json`
//! without rebuilding: the overlay is read at start-up and its entries replace
//! the embedded ones with the same VID/PID pair, so a device that used to be
//! unknown can be added by editing one JSON file.

use std::{
    collections::HashSet,
    fs::{self, File},
    io::{self, Write},
    path::Path,
};

use serde::{Deserialize, Serialize};

/// Database schema version this build understands. An overlay that declares a
/// different version is ignored (on load) or refused (on save) instead of being
/// interpreted with the wrong layout.
pub const SUPPORTED_VERSION: u32 = 1;

const EMBEDDED_DB: &str = include_str!("../data/devices-db.json");
const OVERLAY_FILE: &str = "devices-db.json";

/// A device database document, either embedded or supplied as an overlay.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDb {
    pub version: u32,
    pub updated_at: String,
    #[serde(default)]
    pub devices: Vec<DeviceDbEntry>,
}

/// One known device, keyed by its USB vendor/product ID pair.
#[derive(Clone, Debug, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceDbEntry {
    /// Vendor ID as hexadecimal text, for example `"0x046d"`.
    pub vid: String,
    /// Product ID as hexadecimal text, for example `"0x0af7"`.
    pub pid: String,
    pub name: String,
    pub brand: String,
    /// Coarse device class: `headset`, `mouse`, `keyboard` or `controller`.
    pub kind: String,
    /// Driver key used to pick the protocol implementation.
    pub protocol: String,
    #[serde(default)]
    pub capabilities: Vec<String>,
}

/// Returns the embedded database merged with a valid overlay from `app_data_dir`.
///
/// A missing overlay is normal. An overlay that is unreadable, malformed or of
/// an unsupported version is reported and skipped: the app keeps working with
/// the embedded data instead of losing every device.
pub fn load_effective_db(app_data_dir: &Path) -> DeviceDb {
    let mut db = embedded_db();
    let path = app_data_dir.join(OVERLAY_FILE);
    match read_overlay(&path) {
        Ok(Some(overlay)) => db.merge(overlay),
        Ok(None) => {}
        Err(error) => eprintln!(
            "Ignoring device database overlay {}: {error}",
            path.display()
        ),
    }
    db
}

/// Validates `json_str`, writes it to `<app_data_dir>/devices-db.json` atomically
/// and returns the resulting effective database.
///
/// The file is written next to the destination and renamed into place, so a
/// crash mid-write cannot leave a half-written database behind. Only the
/// overlay document itself is stored, not the merged result, so removing the
/// file always restores the embedded defaults.
pub fn save_overlay_db(app_data_dir: &Path, json_str: &str) -> Result<DeviceDb, String> {
    let overlay = parse_db(json_str)?;
    fs::create_dir_all(app_data_dir)
        .map_err(|error| format!("Could not create {}: {error}", app_data_dir.display()))?;
    let path = app_data_dir.join(OVERLAY_FILE);
    let mut bytes = serde_json::to_vec_pretty(&overlay)
        .map_err(|error| format!("Could not encode device database: {error}"))?;
    bytes.push(b'\n');
    write_atomically(&path, &bytes)?;
    Ok(load_effective_db(app_data_dir))
}

impl DeviceDb {
    /// Finds the entry with exactly this vendor/product ID pair.
    pub fn lookup(&self, vid: u16, pid: u16) -> Option<&DeviceDbEntry> {
        self.devices.iter().find(|entry| {
            parse_id(&entry.vid) == Some(vid) && parse_id(&entry.pid) == Some(pid)
        })
    }

    /// Replaces entries with a matching VID/PID pair and appends the rest.
    fn merge(&mut self, overlay: Self) {
        self.updated_at = overlay.updated_at;
        for entry in overlay.devices {
            match self
                .devices
                .iter_mut()
                .find(|existing| same_ids(existing, &entry))
            {
                Some(existing) => *existing = entry,
                None => self.devices.push(entry),
            }
        }
    }
}

/// Parses and validates the embedded database, falling back to an empty one
/// (with a logged error) if the shipped JSON is broken.
fn embedded_db() -> DeviceDb {
    match parse_db(EMBEDDED_DB) {
        Ok(db) => db,
        Err(error) => {
            eprintln!("Embedded device database is invalid: {error}");
            DeviceDb {
                version: SUPPORTED_VERSION,
                updated_at: String::new(),
                devices: Vec::new(),
            }
        }
    }
}

fn read_overlay(path: &Path) -> Result<Option<DeviceDb>, String> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(format!("Could not read the file: {error}")),
    };
    let json = std::str::from_utf8(&bytes)
        .map_err(|error| format!("The file is not valid UTF-8: {error}"))?;
    parse_db(json).map(Some)
}

fn parse_db(json: &str) -> Result<DeviceDb, String> {
    let db: DeviceDb =
        serde_json::from_str(json).map_err(|error| format!("Invalid JSON: {error}"))?;
    validate(&db)?;
    Ok(db)
}

fn validate(db: &DeviceDb) -> Result<(), String> {
    if db.version != SUPPORTED_VERSION {
        return Err(format!(
            "Unsupported schema version {} (this build supports version {SUPPORTED_VERSION})",
            db.version
        ));
    }
    if db.updated_at.trim().is_empty() {
        return Err("The database is missing updatedAt".into());
    }
    let mut seen = HashSet::with_capacity(db.devices.len());
    for entry in &db.devices {
        let vid = parse_id(&entry.vid).ok_or_else(|| {
            format!(
                "{}: vid {:?} is not a hexadecimal 16-bit ID",
                entry.name, entry.vid
            )
        })?;
        let pid = parse_id(&entry.pid).ok_or_else(|| {
            format!(
                "{}: pid {:?} is not a hexadecimal 16-bit ID",
                entry.name, entry.pid
            )
        })?;
        for (field, value) in [
            ("name", &entry.name),
            ("brand", &entry.brand),
            ("kind", &entry.kind),
            ("protocol", &entry.protocol),
        ] {
            if value.trim().is_empty() {
                return Err(format!("{vid:04x}:{pid:04x} is missing {field}"));
            }
        }
        if !seen.insert((vid, pid)) {
            return Err(format!("Duplicate device ID {vid:04x}:{pid:04x}"));
        }
    }
    Ok(())
}

/// Accepts `"0x046d"`, `"046d"` and `"46d"`, case-insensitively.
fn parse_id(value: &str) -> Option<u16> {
    let trimmed = value.trim();
    let digits = trimmed
        .strip_prefix("0x")
        .or_else(|| trimmed.strip_prefix("0X"))
        .unwrap_or(trimmed);
    if digits.is_empty() || digits.len() > 4 || !digits.chars().all(|c| c.is_ascii_hexdigit()) {
        return None;
    }
    u16::from_str_radix(digits, 16).ok()
}

fn same_ids(left: &DeviceDbEntry, right: &DeviceDbEntry) -> bool {
    parse_id(&left.vid) == parse_id(&right.vid) && parse_id(&left.pid) == parse_id(&right.pid)
}

fn write_atomically(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let temporary_path = path.with_extension("tmp");
    let result = (|| -> io::Result<()> {
        let mut file = File::create(&temporary_path)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temporary_path, path)
    })();
    if let Err(error) = result {
        let _ = fs::remove_file(&temporary_path);
        return Err(format!("Could not write {}: {error}", path.display()));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};

    use serde_json::json;

    use super::{embedded_db, load_effective_db, parse_id, save_overlay_db, SUPPORTED_VERSION};

    /// A per-test directory that disappears when the test ends.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(label: &str) -> Self {
            let path = std::env::temp_dir().join(format!(
                "mouse-head-device-db-{}-{label}",
                std::process::id()
            ));
            let _ = std::fs::remove_dir_all(&path);
            std::fs::create_dir_all(&path).expect("create temp directory");
            Self(path)
        }

        fn path(&self) -> &Path {
            &self.0
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn device(vid: &str, pid: &str, name: &str) -> serde_json::Value {
        json!({
            "vid": vid,
            "pid": pid,
            "name": name,
            "brand": "Test",
            "kind": "mouse",
            "protocol": "test_protocol",
            "capabilities": ["CAP_BATTERY_STATUS"]
        })
    }

    #[test]
    fn embedded_database_parses_and_seeds_real_devices() {
        let db = embedded_db();
        assert_eq!(db.version, SUPPORTED_VERSION);
        assert!(db.updated_at.len() >= 10, "updatedAt is missing");
        assert!(
            db.devices.len() >= 25,
            "embedded database has only {} devices",
            db.devices.len()
        );

        let headset = db
            .lookup(0x046d, 0x0af7)
            .expect("G PRO X 2 is seeded");
        assert_eq!(headset.name, "Logitech G PRO X 2 LIGHTSPEED");
        assert_eq!(headset.brand, "Logitech");
        assert_eq!(headset.kind, "headset");
        assert_eq!(headset.protocol, "logitech_centurion");
        assert!(headset
            .capabilities
            .iter()
            .any(|capability| capability == "CAP_SIDETONE"));

        let kinds: std::collections::HashSet<&str> =
            db.devices.iter().map(|entry| entry.kind.as_str()).collect();
        for expected in ["headset", "mouse", "keyboard", "controller"] {
            assert!(kinds.contains(expected), "no {expected} seeded");
        }

        for entry in &db.devices {
            assert!(parse_id(&entry.vid).is_some(), "bad vid {}", entry.vid);
            assert!(parse_id(&entry.pid).is_some(), "bad pid {}", entry.pid);
            assert!(!entry.name.trim().is_empty());
            assert!(!entry.protocol.trim().is_empty());
        }
    }

    #[test]
    fn overlay_adds_and_overrides_embedded_entries() {
        let dir = TempDir::new("overlay-merge");
        let overlay = json!({
            "version": 1,
            "updatedAt": "2027-01-01",
            "devices": [
                // Uppercase, prefix-less IDs must still override the embedded entry.
                device("046D", "0AF7", "Logitech G PRO X 2 (custom)"),
                device("0xbeef", "0x0001", "Test Device"),
            ]
        });
        std::fs::write(dir.path().join("devices-db.json"), overlay.to_string()).unwrap();

        let db = load_effective_db(dir.path());
        assert_eq!(db.updated_at, "2027-01-01");
        assert_eq!(
            db.lookup(0x046d, 0x0af7).map(|entry| entry.name.as_str()),
            Some("Logitech G PRO X 2 (custom)")
        );
        assert_eq!(
            db.devices
                .iter()
                .filter(|entry| {
                    parse_id(&entry.vid) == Some(0x046d) && parse_id(&entry.pid) == Some(0x0af7)
                })
                .count(),
            1,
            "the overlay must replace, not duplicate, an embedded entry"
        );
        assert!(db.lookup(0xbeef, 0x0001).is_some());
        assert_eq!(db.devices.len(), embedded_db().devices.len() + 1);
    }

    #[test]
    fn invalid_overlay_is_ignored() {
        let dir = TempDir::new("invalid-json");
        std::fs::write(dir.path().join("devices-db.json"), "{ not json").unwrap();

        let db = load_effective_db(dir.path());
        assert_eq!(db.devices.len(), embedded_db().devices.len());
        assert_eq!(db.updated_at, embedded_db().updated_at);
        assert!(db.lookup(0x046d, 0x0af7).is_some());
    }

    #[test]
    fn overlay_with_unsupported_version_is_refused_and_ignored() {
        let dir = TempDir::new("unsupported-version");
        let overlay = json!({
            "version": 2,
            "updatedAt": "2027-01-01",
            "devices": [device("0xbeef", "0x0001", "Test Device")]
        });

        let error = save_overlay_db(dir.path(), &overlay.to_string()).unwrap_err();
        assert!(error.contains("version"), "unexpected error: {error}");
        assert!(!dir.path().join("devices-db.json").exists());

        std::fs::write(dir.path().join("devices-db.json"), overlay.to_string()).unwrap();
        let db = load_effective_db(dir.path());
        assert_eq!(db.devices.len(), embedded_db().devices.len());
        assert!(db.lookup(0xbeef, 0x0001).is_none());
    }

    #[test]
    fn save_writes_a_valid_overlay_that_reloads() {
        let dir = TempDir::new("save-overlay");
        let overlay = json!({
            "version": 1,
            "updatedAt": "2027-05-05",
            "devices": [device("0xbeef", "0x0001", "Test Device")]
        });

        let effective = save_overlay_db(dir.path(), &overlay.to_string()).unwrap();
        assert_eq!(effective.updated_at, "2027-05-05");
        assert_eq!(
            effective.lookup(0xbeef, 0x0001).map(|entry| entry.name.as_str()),
            Some("Test Device")
        );

        let path = dir.path().join("devices-db.json");
        let written = std::fs::read_to_string(&path).unwrap();
        assert!(written.contains("\"updatedAt\": \"2027-05-05\""));
        assert!(written.ends_with('\n'));
        assert!(
            !dir.path().join("devices-db.tmp").exists(),
            "the temporary file must be renamed away"
        );

        let reloaded = load_effective_db(dir.path());
        assert!(reloaded.lookup(0xbeef, 0x0001).is_some());
        assert_eq!(reloaded.devices.len(), embedded_db().devices.len() + 1);
    }

    #[test]
    fn save_rejects_malformed_documents_without_writing() {
        let dir = TempDir::new("save-invalid");
        for (label, document) in [
            (
                "duplicate ids",
                json!({
                    "version": 1,
                    "updatedAt": "2027-01-01",
                    "devices": [
                        device("0xbeef", "0x0001", "First"),
                        device("0xbeef", "0x0001", "Second")
                    ]
                }),
            ),
            (
                "bad hex",
                json!({
                    "version": 1,
                    "updatedAt": "2027-01-01",
                    "devices": [device("0xzzzz", "0x0001", "Broken")]
                }),
            ),
            (
                "empty name",
                json!({
                    "version": 1,
                    "updatedAt": "2027-01-01",
                    "devices": [device("0xbeef", "0x0001", "  ")]
                }),
            ),
            (
                "missing updatedAt",
                json!({ "version": 1, "devices": [] })
            ),
        ] {
            let result = save_overlay_db(dir.path(), &document.to_string());
            assert!(result.is_err(), "{label} should be rejected");
            assert!(
                !dir.path().join("devices-db.json").exists(),
                "{label} must not be written"
            );
        }
    }

    #[test]
    fn lookup_requires_the_exact_pair() {
        let db = embedded_db();
        assert!(db.lookup(0x046d, 0x0af7).is_some());
        assert!(db.lookup(0x046d, 0xffff).is_none());
        assert!(db.lookup(0xffff, 0x0af7).is_none());
    }

    #[test]
    fn parses_prefixed_and_unprefixed_ids() {
        assert_eq!(parse_id("0x046d"), Some(0x046d));
        assert_eq!(parse_id("046D"), Some(0x046d));
        assert_eq!(parse_id("46d"), Some(0x046d));
        assert_eq!(parse_id(" 0X0AF7 "), Some(0x0af7));
        for invalid in ["", "0x", "0x12345", "0xg000", "zz", "-1"] {
            assert_eq!(parse_id(invalid), None, "{invalid:?} must be rejected");
        }
    }
}
