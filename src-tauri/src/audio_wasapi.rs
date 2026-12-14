//! Native Windows WASAPI (Core Audio) controller.
//!
//! Exposes the default output volume, every active capture endpoint (microphones, USB ones
//! included) and the per-application audio sessions, and lets the UI change them.
//!
//! Everything is plain Win32 COM through `ole32` (plus `kernel32` for process names): no extra
//! crates, no helper processes. Every COM interface is owned by an RAII guard that calls
//! `Release` on drop, every `CoTaskMemAlloc`ed string is freed, and `CoUninitialize` runs only
//! when this thread really initialised COM, so polling the mixer can neither leak nor panic.

use serde::{Deserialize, Serialize};

#[cfg(windows)]
#[path = "wheel_volume.rs"]
pub(crate) mod wheel_volume;

// Public data model

/// A Windows audio endpoint: an output device or a microphone.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioEndpoint {
    /// `IMMDevice::GetId` — the stable endpoint id (`{0.0.1.00000000}.{...}`).
    pub id: String,
    /// `PKEY_Device_FriendlyName`, e.g. "Headset Earphone (HyperX Cloud III)".
    pub name: String,
    /// Master level, already clamped to `0.0..=1.0`.
    pub volume: f32,
    pub muted: bool,
    pub is_default: bool,
}

/// One application's audio session (a process rendering or capturing audio).
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AppAudioSession {
    pub pid: u32,
    /// Executable name without path or extension, e.g. "chrome".
    pub name: String,
    /// Session level, already clamped to `0.0..=1.0`.
    pub volume: f32,
    pub muted: bool,
}

/// Everything one poll of the mixer returns.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct AudioSnapshot {
    pub master_volume: f32,
    pub master_muted: bool,
    pub output_name: Option<String>,
    pub stereo_levels: Option<[f32; 2]>,
    pub microphones: Vec<AudioEndpoint>,
    pub sessions: Vec<AppAudioSession>,
}

// Shared helpers (platform independent, unit tested)

const VOLUME_MIN: f32 = 0.0;
const VOLUME_MAX: f32 = 1.0;

/// Level reported when Windows has no endpoint to ask (no device plugged in).
const FALLBACK_LEVEL: f32 = 1.0;

/// Clamps any value Windows or a caller hands us into the scalar range Core Audio accepts.
/// `NaN` collapses to silence instead of poisoning the UI slider.
fn clamp_volume(volume: f32) -> f32 {
    if volume.is_nan() {
        return VOLUME_MIN;
    }
    volume.clamp(VOLUME_MIN, VOLUME_MAX)
}

/// `C:\Program Files\Google\Chrome\Application\chrome.exe` -> `chrome`.
///
/// Windows mixes separator and extension case, so the last component is taken for both `\`
/// and `/`, and `.exe` is matched case insensitively.
fn clean_process_name(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let base = trimmed.rsplit(['\\', '/']).next().unwrap_or(trimmed).trim();
    let bytes = base.as_bytes();
    if bytes.len() > 4 && bytes[bytes.len() - 4..].eq_ignore_ascii_case(b".exe") {
        base[..base.len() - 4].trim_end().to_string()
    } else {
        base.to_string()
    }
}

// Windows: raw COM FFI

#[cfg(windows)]
#[path = "audio_com.rs"]
mod com;

// Windows: snapshot and commands

/// Runs `f` with COM initialised and a device enumerator, then balances COM again.
#[cfg(windows)]
fn with_com<T>(f: impl FnOnce(&com::ComPtr) -> Result<T, String>) -> Result<T, String> {
    let _scope = com::ComScope::new()?;
    let enumerator = com::create_enumerator()?;
    f(&enumerator)
}

/// Every active output device (each one exposes its own list of app sessions).
#[cfg(windows)]
fn render_devices(enumerator: &com::ComPtr) -> Vec<com::ComPtr> {
    let mut devices = Vec::new();
    let Some(collection) = com::enum_endpoints(enumerator, com::E_RENDER) else {
        return devices;
    };
    for index in 0..com::collection_len(&collection) {
        if let Some(device) = com::collection_item(&collection, index) {
            devices.push(device);
        }
    }
    devices
}

/// Active capture endpoints in enumeration order, with the default marked.
#[cfg(windows)]
fn capture_endpoints(enumerator: &com::ComPtr) -> Vec<AudioEndpoint> {
    let mut endpoints = Vec::new();
    let default_id = com::default_device(enumerator, com::E_CAPTURE, com::E_CONSOLE)
        .map(|device| com::device_id(&device))
        .unwrap_or_default();

    let Some(collection) = com::enum_endpoints(enumerator, com::E_CAPTURE) else {
        return endpoints;
    };
    for index in 0..com::collection_len(&collection) {
        let Some(device) = com::collection_item(&collection, index) else {
            continue;
        };
        let id = com::device_id(&device);
        if id.is_empty() {
            continue;
        }
        let name = com::friendly_name(&device);
        let (volume, muted) = com::endpoint_volume(&device)
            .and_then(|volume| com::endpoint_state(&volume))
            .unwrap_or((FALLBACK_LEVEL, false));
        endpoints.push(AudioEndpoint {
            is_default: !default_id.is_empty() && id == default_id,
            id,
            name,
            volume,
            muted,
        });
    }
    endpoints
}

/// One entry per process with a live session, de-duplicated across every output device.
#[cfg(windows)]
fn render_sessions(enumerator: &com::ComPtr) -> Vec<AppAudioSession> {
    let own_pid = std::process::id();
    let mut sessions: Vec<AppAudioSession> = Vec::new();
    let mut seen: Vec<u32> = Vec::new();

    for device in render_devices(enumerator) {
        let Some(manager) = com::session_manager(&device) else {
            continue;
        };
        let Some(list) = com::session_enumerator(&manager) else {
            continue;
        };
        for index in 0..com::session_len(&list) {
            let Some(control) = com::session_control(&list, index) else {
                continue;
            };
            let pid = com::session_pid(&control);
            // pid 0 has no process behind it, and our own mixer UI needs no row.
            if pid == 0 || pid == own_pid || seen.contains(&pid) {
                continue;
            }
            let Some(volume) = com::simple_volume(&control) else {
                continue;
            };
            let (level, muted) = com::simple_state(&volume).unwrap_or((FALLBACK_LEVEL, false));
            let name = com::process_name(pid);
            if name.is_empty() {
                continue;
            }
            seen.push(pid);
            sessions.push(AppAudioSession {
                pid,
                name,
                volume: level,
                muted,
            });
        }
    }

    sessions.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.pid.cmp(&b.pid))
    });
    sessions
}

/// Master output level/mute, every microphone and every app session in one poll.
#[cfg(windows)]
pub fn get_audio_state() -> Result<AudioSnapshot, String> {
    with_com(|enumerator| {
        let device = com::default_device(enumerator, com::E_RENDER, com::E_CONSOLE);
        let output_name = device.as_ref().map(com::friendly_name);
        let endpoint = device.as_ref().and_then(com::endpoint_volume);
        let (master_volume, master_muted) = endpoint
            .as_ref()
            .and_then(com::endpoint_state)
            .unwrap_or((FALLBACK_LEVEL, false));
        let stereo_levels = endpoint.as_ref().and_then(com::stereo_levels);
        Ok(AudioSnapshot {
            master_volume,
            master_muted,
            output_name,
            stereo_levels,
            microphones: capture_endpoints(enumerator),
            sessions: render_sessions(enumerator),
        })
    })
}

/// Sets the default output device's level and mute, then returns a fresh snapshot.
#[cfg(windows)]
pub fn set_master_volume(volume: f32, muted: bool) -> Result<AudioSnapshot, String> {
    let level = clamp_volume(volume);
    with_com(|enumerator| {
        let device = com::default_device(enumerator, com::E_RENDER, com::E_CONSOLE)
            .ok_or_else(|| "no default audio output device".to_string())?;
        let endpoint = com::endpoint_volume(&device)
            .ok_or_else(|| "default output device has no volume control".to_string())?;
        com::set_endpoint_state(&endpoint, Some(level), Some(muted))
    })?;
    get_audio_state()
}

/// Sets one microphone's level and mute by endpoint id, then returns a fresh snapshot.
#[cfg(windows)]
pub fn set_mic_volume(device_id: &str, volume: f32, muted: bool) -> Result<AudioSnapshot, String> {
    let level = clamp_volume(volume);
    if device_id.trim().is_empty() {
        return Err("empty microphone device id".to_string());
    }
    with_com(|enumerator| {
        let device = com::device_by_id(enumerator, device_id)
            .ok_or_else(|| format!("microphone not found: {device_id}"))?;
        if com::device_state(&device) != Some(com::DEVICE_STATE_ACTIVE) {
            return Err(format!("microphone is not active: {device_id}"));
        }
        let endpoint = com::endpoint_volume(&device)
            .ok_or_else(|| format!("microphone has no volume control: {device_id}"))?;
        com::set_endpoint_state(&endpoint, Some(level), Some(muted))
    })?;
    get_audio_state()
}

/// Sets one process's audio session level and mute, then returns a fresh snapshot.
#[cfg(windows)]
pub fn set_app_volume(pid: u32, volume: f32, muted: bool) -> Result<AudioSnapshot, String> {
    let level = clamp_volume(volume);
    if pid == 0 {
        return Err("invalid process id".to_string());
    }
    let touched = with_com(|enumerator| {
        let mut touched = 0usize;
        for device in render_devices(enumerator) {
            let Some(manager) = com::session_manager(&device) else {
                continue;
            };
            let Some(list) = com::session_enumerator(&manager) else {
                continue;
            };
            for index in 0..com::session_len(&list) {
                let Some(control) = com::session_control(&list, index) else {
                    continue;
                };
                if com::session_pid(&control) != pid {
                    continue;
                }
                let Some(session) = com::simple_volume(&control) else {
                    continue;
                };
                com::set_simple_state(&session, Some(level), Some(muted))?;
                touched += 1;
            }
        }
        Ok(touched)
    })?;
    if touched == 0 {
        return Err(format!("no audio session for process {pid}"));
    }
    get_audio_state()
}

/// Flips the default microphone's mute and returns the new state.
#[cfg(windows)]
pub fn toggle_default_mic_mute() -> Result<bool, String> {
    with_com(|enumerator| {
        let device = com::default_device(enumerator, com::E_CAPTURE, com::E_CONSOLE)
            .ok_or_else(|| "no default microphone".to_string())?;
        let endpoint = com::endpoint_volume(&device)
            .ok_or_else(|| "default microphone has no volume control".to_string())?;
        let (_, currently_muted) = com::endpoint_state(&endpoint)
            .ok_or_else(|| "cannot read the microphone mute state".to_string())?;
        let muted = !currently_muted;
        com::set_endpoint_state(&endpoint, None, Some(muted))?;
        Ok(muted)
    })
}

// Every other platform: harmless stubs so the crate still builds

#[cfg(not(windows))]
pub fn get_audio_state() -> Result<AudioSnapshot, String> {
    Ok(AudioSnapshot::default())
}

#[cfg(not(windows))]
pub fn set_master_volume(_volume: f32, _muted: bool) -> Result<AudioSnapshot, String> {
    Ok(AudioSnapshot::default())
}

#[cfg(not(windows))]
pub fn set_mic_volume(
    _device_id: &str,
    _volume: f32,
    _muted: bool,
) -> Result<AudioSnapshot, String> {
    Ok(AudioSnapshot::default())
}

#[cfg(not(windows))]
pub fn set_app_volume(_pid: u32, _volume: f32, _muted: bool) -> Result<AudioSnapshot, String> {
    Ok(AudioSnapshot::default())
}

#[cfg(not(windows))]
pub fn toggle_default_mic_mute() -> Result<bool, String> {
    Ok(false)
}

pub fn set_stereo_level(index: u32, level: f32) -> Result<AudioSnapshot, String> {
    #[cfg(windows)]
    with_com(|enumerator| {
        let endpoint = com::default_device(enumerator, com::E_RENDER, com::E_CONSOLE)
            .and_then(|device| com::endpoint_volume(&device))
            .ok_or("No default output")?;
        com::set_channel(&endpoint, index, level)
    })?;
    #[cfg(not(windows))]
    let _ = (index, level);
    get_audio_state()
}

// Tests

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clamp_keeps_levels_in_range() {
        assert_eq!(clamp_volume(-0.5), 0.0);
        assert_eq!(clamp_volume(-100.0), 0.0);
        assert_eq!(clamp_volume(1.5), 1.0);
        assert_eq!(clamp_volume(0.0), 0.0);
        assert_eq!(clamp_volume(1.0), 1.0);
        assert_eq!(clamp_volume(0.42), 0.42);
        assert_eq!(clamp_volume(f32::NAN), 0.0);
        assert_eq!(clamp_volume(f32::INFINITY), 1.0);
        assert_eq!(clamp_volume(f32::NEG_INFINITY), 0.0);
    }

    #[test]
    fn process_names_lose_path_and_extension() {
        assert_eq!(
            clean_process_name(r"C:\Program Files\Google\Chrome\Application\chrome.exe"),
            "chrome"
        );
        assert_eq!(clean_process_name("C:/Games/Steam/steam.EXE"), "steam");
        assert_eq!(
            clean_process_name(r"  C:\Windows\System32\svchost.exe  "),
            "svchost"
        );
        assert_eq!(clean_process_name(r"C:\tools\node.exe "), "node");
        assert_eq!(clean_process_name("Spotify"), "Spotify");
        assert_eq!(clean_process_name(""), "");
        assert_eq!(clean_process_name("   "), "");
        // A dot in the middle belongs to the name; only a trailing `.exe` goes.
        assert_eq!(clean_process_name(r"C:\a\my.app.exe"), "my.app");
        // Non-ASCII names survive (no byte slicing panic).
        assert_eq!(clean_process_name(r"C:\apps\Плеер.exe"), "Плеер");
        assert_eq!(clean_process_name(r"C:\apps\файл"), "файл");
    }

    #[test]
    fn snapshot_serializes_as_camel_case() {
        let snapshot = AudioSnapshot {
            master_volume: 0.5,
            master_muted: false,
            output_name: None,
            stereo_levels: None,
            microphones: vec![AudioEndpoint {
                id: "{0.0.1.00000000}.{mic-1}".to_string(),
                name: "USB Microphone".to_string(),
                volume: 0.75,
                muted: true,
                is_default: true,
            }],
            sessions: vec![AppAudioSession {
                pid: 42,
                name: "chrome".to_string(),
                volume: 0.25,
                muted: false,
            }],
        };

        let json = serde_json::to_value(&snapshot).expect("snapshot serializes");
        assert_eq!(json["masterVolume"], 0.5);
        assert_eq!(json["masterMuted"], false);
        assert_eq!(json["microphones"][0]["id"], "{0.0.1.00000000}.{mic-1}");
        assert_eq!(json["microphones"][0]["name"], "USB Microphone");
        assert_eq!(json["microphones"][0]["volume"], 0.75);
        assert_eq!(json["microphones"][0]["muted"], true);
        assert_eq!(json["microphones"][0]["isDefault"], true);
        assert_eq!(json["sessions"][0]["pid"], 42);
        assert_eq!(json["sessions"][0]["name"], "chrome");
        assert_eq!(json["sessions"][0]["volume"], 0.25);
        assert!(json.get("master_volume").is_none());
        assert!(json.get("masterMuted").is_some());

        let back: AudioSnapshot = serde_json::from_value(json).expect("snapshot deserializes");
        assert_eq!(back.master_volume, 0.5);
        assert_eq!(back.microphones.len(), 1);
        assert!(back.microphones[0].is_default);
        assert_eq!(back.sessions[0].pid, 42);
    }

    /// Live smoke test: reads the real mixer, so it also proves the COM guards release
    /// correctly (no hang, no panic, no double free on the second poll).
    #[cfg(windows)]
    #[test]
    fn live_snapshot_is_consistent() {
        let snapshot = get_audio_state().expect("audio snapshot");
        assert!((0.0..=1.0).contains(&snapshot.master_volume));
        for mic in &snapshot.microphones {
            assert!((0.0..=1.0).contains(&mic.volume), "mic {}", mic.name);
            assert!(!mic.id.is_empty());
        }
        for session in &snapshot.sessions {
            assert!(
                (0.0..=1.0).contains(&session.volume),
                "app {}",
                session.name
            );
            assert!(!session.name.is_empty());
            assert_ne!(session.pid, 0);
        }
        assert!(get_audio_state().is_ok());
    }
}
