use std::{
    collections::{BTreeMap, HashSet, VecDeque},
    fs::{File, OpenOptions},
    io::{self, BufRead, BufReader, Write},
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{
    models::{BatteryDevice, BatteryHistoryPoint, HubSnapshot},
    settings::replace_file,
};

const HISTORY_FILE: &str = "battery_history.jsonl";
const POINTS_PER_DEVICE: usize = 2000;

/// Query all wireless battery devices natively via Rust HID + Windows Bluetooth drivers.
pub(crate) async fn query() -> Result<Vec<BatteryDevice>, String> {
    tokio::task::spawn_blocking(crate::drivers::battery::scan_all_battery_devices)
        .await
        .map_err(|error| format!("Native battery scan task failed: {error}"))?
}

pub(crate) struct BatteryReading<'a> {
    pub key: &'a str,
    pub name: &'a str,
    pub percent: i32,
    pub charging: bool,
}

pub(crate) fn live_batteries(snapshot: &HubSnapshot) -> Vec<BatteryReading<'_>> {
    let mut readings = Vec::new();
    for device in &snapshot.battery_devices {
        if device.connected && (0..=100).contains(&device.percent) {
            readings.push(BatteryReading {
                key: &device.key,
                name: &device.name,
                percent: device.percent,
                charging: device.charging,
            });
        }
    }
    let mut paired_keys = HashSet::new();
    for headset in &snapshot.headsets {
        let charging = match headset.battery_status.as_deref() {
            Some("BATTERY_AVAILABLE") => false,
            Some("BATTERY_CHARGING") => true,
            _ => continue,
        };
        let vendor_product = format!("{} {}", headset.vendor, headset.product);
        let matching_battery = snapshot.battery_devices.iter().find(|battery| {
            matches!(battery.kind.as_str(), "headset" | "other")
                && !paired_keys.contains(battery.key.as_str())
                && [&headset.device, &headset.product, &vendor_product]
                    .iter()
                    .any(|name| headset_names_match(&battery.name, name))
        });
        let key = matching_battery.map_or(headset.id.as_str(), |battery| battery.key.as_str());
        if matching_battery.is_some() {
            paired_keys.insert(key);
            if let Some(reading) = readings.iter_mut().find(|reading| reading.key == key) {
                reading.charging |= charging;
                continue;
            }
        }
        let Some(percent) = headset
            .battery_level
            .filter(|percent| (0..=100).contains(percent))
        else {
            continue;
        };
        readings.push(BatteryReading {
            key,
            name: &headset.device,
            percent,
            charging,
        });
    }
    readings
}

fn headset_names_match(left: &str, right: &str) -> bool {
    // Match the headset names used in the frontend's unified device list.
    let normalize = |name: &str| {
        name.chars()
            .filter(char::is_ascii_alphanumeric)
            .map(|character| character.to_ascii_lowercase())
            .collect::<String>()
    };
    let left = normalize(left);
    let right = normalize(right);
    let (shorter, longer) = if left.len() <= right.len() {
        (left, right)
    } else {
        (right, left)
    };
    (shorter.len() >= 3 && shorter == longer) || (shorter.len() >= 6 && longer.contains(&shorter))
}

#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct HistoryEntry<K> {
    device_key: K,
    #[serde(flatten)]
    point: BatteryHistoryPoint,
}

pub(crate) struct BatteryHistory {
    path: PathBuf,
    points: BTreeMap<String, VecDeque<BatteryHistoryPoint>>,
    stale_entries: usize,
    needs_rewrite: bool,
}

impl BatteryHistory {
    pub(crate) fn empty(app_data_dir: &Path) -> Self {
        Self {
            path: app_data_dir.join(HISTORY_FILE),
            points: BTreeMap::new(),
            stale_entries: 0,
            needs_rewrite: false,
        }
    }

    pub(crate) fn load(app_data_dir: &Path) -> io::Result<Self> {
        let mut history = Self::empty(app_data_dir);
        let file = match File::open(&history.path) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(history),
            Err(error) => return Err(error),
        };
        let mut reader = BufReader::new(file);
        let mut line = Vec::new();
        while reader.read_until(b'\n', &mut line)? != 0 {
            // Keep a complete record even if an interrupted append lost its final newline.
            history.needs_rewrite |= line.last() != Some(&b'\n');
            match serde_json::from_slice::<HistoryEntry<String>>(&line) {
                Ok(entry) => history.push(&entry.device_key, entry.point),
                Err(_) => history.needs_rewrite = true,
            }
            line.clear();
        }
        Ok(history)
    }

    pub(crate) fn get(&self, device_key: &str, limit: Option<usize>) -> Vec<BatteryHistoryPoint> {
        let Some(points) = self.points.get(device_key) else {
            return Vec::new();
        };
        let start = points
            .len()
            .saturating_sub(limit.unwrap_or(POINTS_PER_DEVICE));
        points.range(start..).copied().collect()
    }

    pub(crate) fn record(
        &mut self,
        readings: &[BatteryReading<'_>],
        timestamp_ms: i64,
    ) -> io::Result<()> {
        let mut bytes = Vec::new();
        for reading in readings {
            let point = BatteryHistoryPoint {
                timestamp_ms,
                percent: reading.percent,
                charging: reading.charging,
            };
            write_entry(&mut bytes, reading.key, point)?;
            self.push(reading.key, point);
        }
        if self.needs_rewrite || self.stale_entries >= POINTS_PER_DEVICE {
            self.needs_rewrite = true;
            return self.compact();
        }
        if bytes.is_empty() {
            return Ok(());
        }
        let result = OpenOptions::new()
            .create(true)
            .append(true)
            .open(&self.path)
            .and_then(|mut file| file.write_all(&bytes));
        if result.is_err() {
            self.needs_rewrite = true;
        }
        result
    }

    fn push(&mut self, key: &str, point: BatteryHistoryPoint) {
        let points = self.points.entry(key.to_owned()).or_default();
        if points.len() == POINTS_PER_DEVICE {
            points.pop_front();
            self.stale_entries += 1;
        }
        points.push_back(point);
    }

    fn compact(&mut self) -> io::Result<()> {
        let mut bytes = Vec::new();
        for (key, points) in &self.points {
            for &point in points {
                write_entry(&mut bytes, key, point)?;
            }
        }
        replace_file(&self.path, &bytes)?;
        self.stale_entries = 0;
        self.needs_rewrite = false;
        Ok(())
    }
}

fn write_entry(bytes: &mut Vec<u8>, key: &str, point: BatteryHistoryPoint) -> io::Result<()> {
    serde_json::to_writer(
        &mut *bytes,
        &HistoryEntry {
            device_key: key,
            point,
        },
    )?;
    bytes.push(b'\n');
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merges_headset_charging_with_the_battery_hub_reading() {
        let snapshot = serde_json::from_str::<HubSnapshot>(
            r#"{
          "updatedAtMs":1,"batteryHubAvailable":true,"headsetcontrolAvailable":true,"errors":[],
          "batteryDevices":[{
            "key":"receiver-headset","name":"PRO X 2 LIGHTSPEED","via":"2.4 GHz receiver",
            "kind":"headset","percent":10,"level":"","detail":"","charging":false,
            "asleep":false,"connected":true,"millivolts":0,"graceSec":60
          }],
          "headsets":[{
            "id":"0x046d:0x0af7","device":"Logitech G PRO X 2 LIGHTSPEED","vendor":"Logitech",
            "product":"PRO X 2 LIGHTSPEED","idVendor":"0x046d","idProduct":"0x0af7",
            "status":"success","capabilities":[],"capabilitiesStr":[],"equalizerPresets":{},
            "batteryStatus":"BATTERY_CHARGING","batteryLevel":-1
          }]
        }"#,
        )
        .unwrap();

        let readings = live_batteries(&snapshot);
        assert_eq!(readings.len(), 1);
        assert_eq!(readings[0].key, "receiver-headset");
        assert_eq!(readings[0].percent, 10);
        assert!(readings[0].charging);
    }
}
