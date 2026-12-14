//! Battery intelligence ported from BatteryHub: discharge rate, remaining
//! runtime, time to full while charging, and per-device display aliases.
//!
//! The estimates are local projections from the readings we observed, never a
//! device-reported value or a battery-health measurement. The thresholds follow
//! BatteryHub's `runtime_estimate.h` and `charge_estimate.h`; aliases follow
//! `device_aliases.h`.

use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

use serde::{Deserialize, Serialize};

use crate::{models::BatteryHistoryPoint, settings::replace_file};

/// A reading older than this cannot describe the current state any more.
const STALE_AFTER_MS: i64 = 3 * 3_600_000;
/// A reading slightly in the future is clock skew, not a stale one.
const FUTURE_TOLERANCE_MS: i64 = 5 * 60_000;
/// A longer gap means the device slept or was disconnected: the window ends.
const MAX_WINDOW_GAP_MS: i64 = 4 * 3_600_000;
const MIN_DISCHARGE_SAMPLES: usize = 4;
const MIN_DISCHARGE_HOURS: f64 = 2.0;
const MIN_DISCHARGE_DROP: i32 = 3;
/// Longer single steps are sensor noise or a reporting anomaly.
const MIN_STEP_PERCENT: i32 = -25;
const MAX_STEP_PERCENT: i32 = 1;
/// Below this the integer percentage quantisation dominates; above it the
/// telemetry is usually corrupted.
const MIN_DRAIN_RATE: f64 = 0.02;
const MAX_DRAIN_RATE: f64 = 12.0;
const MAX_RUNTIME_HOURS: f64 = 90.0 * 24.0;

const MIN_CHARGE_ELAPSED_MS: i64 = 10 * 60_000;
const MIN_CHARGE_RISE: i32 = 3;
const MIN_CHARGE_RATE_PER_MIN: f64 = 0.1;
const MAX_CHARGE_RATE_PER_MIN: f64 = 5.0;
const MAX_CHARGE_MINUTES: i32 = 24 * 60;

const MS_PER_HOUR: f64 = 3_600_000.0;

const ALIASES_FILE: &str = "device_aliases.json";
const MAX_ALIAS_LENGTH: usize = 64;
const MAX_DEVICE_KEY_LENGTH: usize = 512;
const MAX_ALIASES: usize = 128;

/// Forecast for one device, projected from its recent history.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BatteryEstimate {
    /// Observed discharge rate in percentage points per hour.
    pub drain_rate_pct_per_hour: Option<f64>,
    /// Minutes until 0% at the observed discharge rate.
    pub estimated_runtime_min: Option<i32>,
    /// Minutes until 100% at the observed charge rate.
    pub estimated_charge_min: Option<i32>,
    /// Readings that made up the window the estimate was computed from.
    pub sample_count: usize,
}

/// Estimates from history that ends at the wall clock.
pub fn estimate_from_history(points: &[BatteryHistoryPoint]) -> BatteryEstimate {
    estimate_at(points, wall_clock_ms())
}

/// Estimates from history relative to an explicit `now_ms`, so the caller can
/// reuse the timestamp of the poll that produced the points.
pub fn estimate_at(points: &[BatteryHistoryPoint], now_ms: i64) -> BatteryEstimate {
    let mut estimate = BatteryEstimate::default();
    if points.is_empty() {
        return estimate;
    }
    let mut sorted = points.to_vec();
    sorted.sort_by_key(|point| point.timestamp_ms);
    let latest = sorted[sorted.len() - 1];

    if latest.timestamp_ms > now_ms.saturating_add(FUTURE_TOLERANCE_MS)
        || now_ms.saturating_sub(latest.timestamp_ms) > STALE_AFTER_MS
    {
        return estimate;
    }
    if latest.charging {
        estimate.sample_count = charge_sample_count(&sorted);
        estimate.estimated_charge_min = charge_window(&sorted).minutes_to_full(now_ms);
        return estimate;
    }
    if latest.percent == 0 {
        // An empty battery has no runtime left, whatever the history says.
        estimate.sample_count = 1;
        estimate.estimated_runtime_min = Some(0);
        return estimate;
    }
    if latest.percent < 0 {
        return estimate;
    }

    // Walk back over the current continuous discharge segment.
    let last_index = sorted.len() - 1;
    let mut start = last_index;
    while start > 0 {
        let previous = sorted[start - 1];
        let current = sorted[start];
        let gap = current.timestamp_ms - previous.timestamp_ms;
        let difference = current.percent - previous.percent;
        // Break on a charge transition, a gap from sleep/disconnect, a jump
        // upwards (sensor noise or partial charge) and an implausible single
        // step down.
        if previous.charging
            || current.charging
            || gap <= 0
            || gap > MAX_WINDOW_GAP_MS
            || !(MIN_STEP_PERCENT..=MAX_STEP_PERCENT).contains(&difference)
        {
            break;
        }
        start -= 1;
    }
    estimate.sample_count = last_index + 1 - start;
    if estimate.sample_count < MIN_DISCHARGE_SAMPLES {
        return estimate;
    }

    let observation_hours = (latest.timestamp_ms - sorted[start].timestamp_ms) as f64 / MS_PER_HOUR;
    if observation_hours < MIN_DISCHARGE_HOURS {
        return estimate;
    }
    let drop = sorted[start].percent - latest.percent;
    if drop < MIN_DISCHARGE_DROP {
        return estimate;
    }
    let rate = f64::from(drop) / observation_hours;
    if !rate.is_finite() || !(MIN_DRAIN_RATE..=MAX_DRAIN_RATE).contains(&rate) {
        return estimate;
    }
    let hours = f64::from(latest.percent) / rate;
    if !hours.is_finite() || hours > MAX_RUNTIME_HOURS {
        return estimate;
    }
    estimate.drain_rate_pct_per_hour = Some(rate);
    estimate.estimated_runtime_min = Some((hours * 60.0).round() as i32);
    estimate
}

/// Readings seen during the current charge, replayed from the history.
struct ChargeWindow {
    start_ms: i64,
    /// Level when the current charge was first seen; negative until it starts.
    start_percent: i32,
    last_percent: i32,
}

impl Default for ChargeWindow {
    fn default() -> Self {
        Self {
            start_ms: 0,
            start_percent: -1,
            last_percent: -1,
        }
    }
}

impl ChargeWindow {
    /// Mirrors `charge::Observe`: a new charge starts when charging begins or
    /// when the level drops while charging, since the rate no longer applies.
    fn observe(&mut self, charging: bool, percent: i32, now_ms: i64) {
        if !charging || !(0..=100).contains(&percent) {
            *self = Self::default();
            return;
        }
        if self.start_percent < 0 || percent < self.last_percent {
            self.start_ms = now_ms;
            self.start_percent = percent;
        }
        self.last_percent = percent;
    }

    /// Mirrors `charge::MinutesToFull`: at least 10 minutes and 3 points of
    /// rise this charge, a plausible rate, and no estimate beyond a day.
    fn minutes_to_full(&self, now_ms: i64) -> Option<i32> {
        if self.start_percent < 0 || self.last_percent < 0 {
            return None;
        }
        if self.last_percent >= 100 {
            return Some(0);
        }
        let elapsed_ms = now_ms.saturating_sub(self.start_ms);
        let rise = self.last_percent - self.start_percent;
        if elapsed_ms < MIN_CHARGE_ELAPSED_MS || rise < MIN_CHARGE_RISE {
            return None;
        }
        let per_minute = f64::from(rise) * 60_000.0 / elapsed_ms as f64;
        if !(MIN_CHARGE_RATE_PER_MIN..=MAX_CHARGE_RATE_PER_MIN).contains(&per_minute) {
            return None;
        }
        let minutes = ((100 - self.last_percent) as f64 / per_minute + 0.5) as i32;
        if !(0..=MAX_CHARGE_MINUTES).contains(&minutes) {
            return None;
        }
        Some(minutes)
    }
}

fn charge_window(points: &[BatteryHistoryPoint]) -> ChargeWindow {
    let mut window = ChargeWindow::default();
    for point in points {
        window.observe(point.charging, point.percent, point.timestamp_ms);
    }
    window
}

/// Readings in the trailing run of charging samples, which is one charge.
fn charge_sample_count(points: &[BatteryHistoryPoint]) -> usize {
    points
        .iter()
        .rev()
        .take_while(|point| point.charging)
        .count()
}

fn wall_clock_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|elapsed| i64::try_from(elapsed.as_millis()).unwrap_or(i64::MAX))
        .unwrap_or(0)
}

/// Display-name preferences. The device key and the driver-provided name stay
/// untouched; an alias only changes what the UI shows.
pub struct AliasStore {
    path: PathBuf,
    aliases: BTreeMap<String, String>,
}

impl AliasStore {
    /// Reads `<app_data_dir>/device_aliases.json`; a missing file is empty, an
    /// unreadable or malformed one is an error the caller may fall back from.
    pub fn load(app_data_dir: &Path) -> Result<Self, String> {
        let path = app_data_dir.join(ALIASES_FILE);
        let bytes = match fs::read(&path) {
            Ok(bytes) => bytes,
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(Self::empty(app_data_dir));
            }
            Err(error) => return Err(format!("Could not read {}: {error}", path.display())),
        };
        let stored: BTreeMap<String, String> = serde_json::from_slice(&bytes)
            .map_err(|error| format!("Invalid {}: {error}", path.display()))?;
        let mut aliases = BTreeMap::new();
        for (key, alias) in stored {
            if aliases.len() >= MAX_ALIASES {
                break;
            }
            if validate_key(&key).is_ok() && validate_alias(&alias).is_ok() {
                aliases.insert(key, alias);
            }
        }
        Ok(Self { path, aliases })
    }

    /// A store with no aliases that still saves to `app_data_dir`.
    pub fn empty(app_data_dir: &Path) -> Self {
        Self {
            path: app_data_dir.join(ALIASES_FILE),
            aliases: BTreeMap::new(),
        }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The alias for `key`, or `None` when the device keeps its own name.
    pub fn get(&self, key: &str) -> Option<&str> {
        self.aliases.get(key).map(String::as_str)
    }

    /// Stores and persists an alias. Surrounding whitespace is trimmed and an
    /// alias that is empty after trimming is rejected.
    pub fn set(&mut self, key: String, alias: String) -> Result<(), String> {
        validate_key(&key)?;
        let alias = alias.trim();
        validate_alias(alias)?;
        let previous = self.aliases.insert(key.clone(), alias.to_owned());
        if previous.is_none() && self.aliases.len() > MAX_ALIASES {
            self.aliases.remove(&key);
            return Err(format!(
                "At most {MAX_ALIASES} device aliases can be stored."
            ));
        }
        if let Err(error) = self.save() {
            match previous {
                Some(value) => {
                    self.aliases.insert(key, value);
                }
                None => {
                    self.aliases.remove(&key);
                }
            }
            return Err(error);
        }
        Ok(())
    }

    /// Removes and persists an alias; removing an unknown key is a no-op.
    pub fn remove(&mut self, key: &str) -> Result<(), String> {
        let Some(previous) = self.aliases.remove(key) else {
            return Ok(());
        };
        if let Err(error) = self.save() {
            self.aliases.insert(key.to_owned(), previous);
            return Err(error);
        }
        Ok(())
    }

    fn save(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.aliases)
            .map_err(|error| format!("Could not encode device aliases: {error}"))?;
        replace_file(&self.path, &bytes)
            .map_err(|error| format!("Could not write {}: {error}", self.path.display()))
    }
}

fn validate_key(key: &str) -> Result<(), String> {
    if key.is_empty() {
        return Err("A device key must not be empty.".into());
    }
    if key.chars().count() > MAX_DEVICE_KEY_LENGTH {
        return Err(format!(
            "A device key must be at most {MAX_DEVICE_KEY_LENGTH} characters long."
        ));
    }
    if key.chars().any(char::is_control) {
        return Err("A device key must not contain control characters.".into());
    }
    Ok(())
}

fn validate_alias(alias: &str) -> Result<(), String> {
    if alias.is_empty() {
        return Err("An alias must not be empty.".into());
    }
    if alias.chars().count() > MAX_ALIAS_LENGTH {
        return Err(format!(
            "An alias must be at most {MAX_ALIAS_LENGTH} characters long."
        ));
    }
    if alias.chars().any(char::is_control) {
        return Err("An alias must not contain control characters.".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        sync::atomic::{AtomicUsize, Ordering},
        time::{SystemTime, UNIX_EPOCH},
    };

    const BASE_MS: i64 = 1_700_000_000_000;

    fn draining(
        count: usize,
        start_percent: i32,
        step_minutes: i64,
        step_percent: i32,
    ) -> Vec<BatteryHistoryPoint> {
        (0..count)
            .map(|index| BatteryHistoryPoint {
                timestamp_ms: BASE_MS + index as i64 * step_minutes * 60_000,
                percent: start_percent - index as i32 * step_percent,
                charging: false,
            })
            .collect()
    }

    fn charging(
        count: usize,
        start_percent: i32,
        step_minutes: i64,
        step_percent: i32,
    ) -> Vec<BatteryHistoryPoint> {
        (0..count)
            .map(|index| BatteryHistoryPoint {
                timestamp_ms: BASE_MS + index as i64 * step_minutes * 60_000,
                percent: start_percent + index as i32 * step_percent,
                charging: true,
            })
            .collect()
    }

    fn latest_ms(points: &[BatteryHistoryPoint]) -> i64 {
        points.last().expect("history is not empty").timestamp_ms
    }

    #[test]
    fn discharge_history_yields_rate_and_runtime() {
        // 80% down to 71% over 4.5 hours: 2 %/h, so 35.5 hours from 71%.
        let points = draining(10, 80, 30, 1);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 10);
        assert_eq!(estimate.drain_rate_pct_per_hour, Some(2.0));
        assert_eq!(estimate.estimated_runtime_min, Some(2_130));
        assert_eq!(estimate.estimated_charge_min, None);
    }

    #[test]
    fn discharge_estimate_ignores_input_order() {
        let points = draining(10, 80, 30, 1);
        let mut reversed = points.clone();
        reversed.reverse();

        assert_eq!(
            estimate_at(&reversed, latest_ms(&points) + 60_000),
            estimate_at(&points, latest_ms(&points) + 60_000)
        );
    }

    #[test]
    fn flat_history_gives_no_forecast() {
        let points = draining(10, 80, 30, 0);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 10);
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
        assert_eq!(estimate.estimated_runtime_min, None);
    }

    #[test]
    fn noisy_history_does_not_invent_a_drain() {
        // Alternating readings are within the per-step tolerance, but the total
        // drop is one point, below the useful minimum.
        let points: Vec<_> = (0..10)
            .map(|index| BatteryHistoryPoint {
                timestamp_ms: BASE_MS + index as i64 * 30 * 60_000,
                percent: 80 - (index % 2),
                charging: false,
            })
            .collect();
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 10);
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
        assert_eq!(estimate.estimated_runtime_min, None);
    }

    #[test]
    fn long_gap_starts_a_new_window() {
        // Six readings, then a 5 hour gap from sleep, then two more.
        let mut points = draining(6, 90, 30, 1);
        let restart = latest_ms(&points) + 5 * 3_600_000;
        for index in 0..2 {
            points.push(BatteryHistoryPoint {
                timestamp_ms: restart + index * 30 * 60_000,
                percent: 70 - index as i32,
                charging: false,
            });
        }
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 2);
        assert_eq!(estimate.estimated_runtime_min, None);
    }

    #[test]
    fn stale_history_gives_no_forecast() {
        let points = draining(10, 80, 30, 1);
        let estimate = estimate_at(&points, latest_ms(&points) + 4 * 3_600_000);

        assert_eq!(estimate.sample_count, 0);
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
    }

    #[test]
    fn impossibly_fast_drain_is_rejected() {
        // 40 points over 2 hours is 20 %/h, outside the plausible range.
        let points = draining(5, 90, 30, 10);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 5);
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
        assert_eq!(estimate.estimated_runtime_min, None);
    }

    #[test]
    fn impossibly_slow_drain_is_rejected() {
        // 3 points over 200 hours is 0.015 %/h, too slow to trust.
        let points: Vec<_> = (0..51)
            .map(|index| BatteryHistoryPoint {
                timestamp_ms: BASE_MS + index as i64 * 4 * 3_600_000,
                percent: 90 - index * 3 / 50,
                charging: false,
            })
            .collect();
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 51);
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
    }

    #[test]
    fn empty_battery_has_zero_runtime() {
        let points = draining(5, 4, 30, 1);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 1);
        assert_eq!(estimate.estimated_runtime_min, Some(0));
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
    }

    #[test]
    fn charging_history_yields_time_to_full() {
        // 40% to 70% in one hour is 0.5 %/min, so 30 points need one hour.
        let points = charging(7, 40, 10, 5);
        let estimate = estimate_at(&points, latest_ms(&points));

        assert_eq!(estimate.sample_count, 7);
        assert_eq!(estimate.estimated_charge_min, Some(60));
        assert_eq!(estimate.drain_rate_pct_per_hour, None);
        assert_eq!(estimate.estimated_runtime_min, None);
    }

    #[test]
    fn charging_to_full_reports_zero_minutes() {
        let points = charging(4, 97, 5, 1);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.estimated_charge_min, Some(0));
    }

    #[test]
    fn short_charge_gives_no_forecast() {
        let points = charging(3, 40, 10, 1);
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 3);
        assert_eq!(estimate.estimated_charge_min, None);
    }

    #[test]
    fn a_level_drop_restarts_the_charge_window() {
        // 40 -> 50 -> 49 resets the charge, then 49 -> 52 over 10 minutes.
        let points = vec![
            BatteryHistoryPoint {
                timestamp_ms: BASE_MS,
                percent: 40,
                charging: true,
            },
            BatteryHistoryPoint {
                timestamp_ms: BASE_MS + 20 * 60_000,
                percent: 50,
                charging: true,
            },
            BatteryHistoryPoint {
                timestamp_ms: BASE_MS + 25 * 60_000,
                percent: 49,
                charging: true,
            },
            BatteryHistoryPoint {
                timestamp_ms: BASE_MS + 35 * 60_000,
                percent: 52,
                charging: true,
            },
        ];
        let estimate = estimate_at(&points, latest_ms(&points) + 60_000);

        assert_eq!(estimate.sample_count, 4);
        // 3 points in 11 minutes is 0.27 %/min, so 48 points need 176 minutes.
        assert_eq!(estimate.estimated_charge_min, Some(176));
    }

    #[test]
    fn empty_history_gives_no_forecast() {
        let estimate = estimate_from_history(&[]);

        assert_eq!(estimate, BatteryEstimate::default());
    }

    #[test]
    fn wall_clock_estimate_accepts_recent_history() {
        let now = wall_clock_ms();
        let points: Vec<_> = (0..6)
            .map(|index| BatteryHistoryPoint {
                timestamp_ms: now - (5 - index) * 30 * 60_000,
                percent: 80 - index as i32,
                charging: false,
            })
            .collect();
        let estimate = estimate_from_history(&points);

        assert_eq!(estimate.sample_count, 6);
        assert_eq!(estimate.drain_rate_pct_per_hour, Some(2.0));
        assert_eq!(estimate.estimated_runtime_min, Some(2_250));
    }

    #[test]
    fn estimate_serializes_with_camel_case_fields() {
        let estimate = BatteryEstimate {
            drain_rate_pct_per_hour: Some(1.5),
            estimated_runtime_min: Some(120),
            estimated_charge_min: None,
            sample_count: 5,
        };
        let json = serde_json::to_value(&estimate).unwrap();

        assert_eq!(json["drainRatePctPerHour"].as_f64(), Some(1.5));
        assert_eq!(json["estimatedRuntimeMin"].as_i64(), Some(120));
        assert!(json["estimatedChargeMin"].is_null());
        assert_eq!(json["sampleCount"].as_u64(), Some(5));
        assert_eq!(
            serde_json::from_value::<BatteryEstimate>(json).unwrap(),
            estimate
        );
    }

    fn temp_dir(name: &str) -> PathBuf {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let nonce = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|elapsed| elapsed.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "mouse-head-hub-{name}-{}-{nonce}-{}",
            std::process::id(),
            NEXT.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn aliases_round_trip_through_disk() {
        let dir = temp_dir("aliases");
        let mut store = AliasStore::load(&dir).unwrap();
        assert_eq!(store.get("logi:unit:A643BE5A"), None);

        store
            .set("logi:unit:A643BE5A".into(), "Desk mouse ✳".into())
            .unwrap();
        store
            .set("logi-centurion:0AF7".into(), "  Headset  ".into())
            .unwrap();
        assert_eq!(store.get("logi:unit:A643BE5A"), Some("Desk mouse ✳"));
        assert_eq!(store.get("logi-centurion:0AF7"), Some("Headset"));
        assert_eq!(
            store.path(),
            dir.join(ALIASES_FILE).as_path(),
            "aliases belong in the app data directory"
        );
        assert!(store.path().exists());

        let reloaded = AliasStore::load(&dir).unwrap();
        assert_eq!(reloaded.get("logi:unit:A643BE5A"), Some("Desk mouse ✳"));
        assert_eq!(reloaded.get("logi-centurion:0AF7"), Some("Headset"));

        let mut removed = reloaded;
        removed.remove("logi:unit:A643BE5A").unwrap();
        assert_eq!(removed.get("logi:unit:A643BE5A"), None);
        removed.remove("missing:key").unwrap();

        let reloaded_again = AliasStore::load(&dir).unwrap();
        assert_eq!(reloaded_again.get("logi:unit:A643BE5A"), None);
        assert_eq!(reloaded_again.get("logi-centurion:0AF7"), Some("Headset"));

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aliases_reject_invalid_values() {
        let dir = temp_dir("alias-validation");
        let mut store = AliasStore::load(&dir).unwrap();

        assert!(store.set(String::new(), "Mouse".into()).is_err());
        assert!(store.set("key".into(), "   ".into()).is_err());
        assert!(store
            .set("key".into(), "x".repeat(MAX_ALIAS_LENGTH + 1))
            .is_err());
        assert!(store.set("key".into(), "bad\nname".into()).is_err());
        assert!(store.set("bad\nkey".into(), "Mouse".into()).is_err());
        assert_eq!(store.get("key"), None);

        store
            .set("key".into(), "x".repeat(MAX_ALIAS_LENGTH))
            .unwrap();
        assert!(store.get("key").is_some());

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aliases_load_ignores_invalid_entries() {
        let dir = temp_dir("alias-filter");
        let json = format!(
            r#"{{"good":"Mouse","":"No key","bad":"{}"}}"#,
            "x".repeat(MAX_ALIAS_LENGTH + 1)
        );
        fs::write(dir.join(ALIASES_FILE), json).unwrap();

        let store = AliasStore::load(&dir).unwrap();
        assert_eq!(store.get("good"), Some("Mouse"));
        assert_eq!(store.get(""), None);
        assert_eq!(store.get("bad"), None);

        fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn aliases_report_a_corrupt_file() {
        let dir = temp_dir("alias-corrupt");
        fs::write(dir.join(ALIASES_FILE), b"{not json").unwrap();

        assert!(AliasStore::load(&dir).is_err());
        let empty = AliasStore::empty(&dir);
        assert_eq!(empty.get("key"), None);
        assert_eq!(empty.path(), dir.join(ALIASES_FILE).as_path());

        fs::remove_dir_all(&dir).ok();
    }
}
