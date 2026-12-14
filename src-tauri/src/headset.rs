use crate::models::{HeadsetControls, HeadsetDevice, HeadsetSettingRequest};

/// Query all connected wireless headsets natively via Rust HID drivers.
pub(crate) async fn query() -> Result<Vec<HeadsetDevice>, String> {
    tokio::task::spawn_blocking(crate::drivers::headset::scan_all_headsets)
        .await
        .map_err(|error| format!("Native headset scan task failed: {error}"))?
}

/// Validate and apply a headset setting natively via Rust HID drivers.
pub(crate) async fn apply_setting(
    req: &HeadsetSettingRequest,
) -> Result<Option<HeadsetControls>, String> {
    validate_request(req)?;
    if is_empty_request(req) {
        return Ok(None);
    }
    let req = req.clone();
    tokio::task::spawn_blocking(move || crate::drivers::headset::apply_headset_setting(&req))
        .await
        .map_err(|error| format!("Native headset apply task failed: {error}"))?
}

fn validate_request(req: &HeadsetSettingRequest) -> Result<(), String> {
    if req.sidetone.is_some_and(|value| value > 128) {
        return Err("Sidetone must be between 0 and 128".into());
    }
    if let Some(minutes) = req.inactive_time {
        let supported = match req
            .device_id
            .as_deref()
            .map(str::to_ascii_lowercase)
            .as_deref()
        {
            Some("0x054c:0x0fa8") => matches!(minutes, 0 | 5 | 15 | 30 | 60 | 180),
            Some(
                "0x3329:0x4b19" | "0x3329:0x4b18" | "0x3329:0x4b1e" | "0x3329:0x4b29"
                | "0x3329:0x4b28" | "0x3329:0x4ba9",
            ) => minutes <= 90 || matches!(minutes, 120 | 240),
            Some("0x17ef:0xa07d") => true,
            _ => minutes <= 90,
        };
        if !supported {
            return Err("Unsupported inactivity timeout for this headset".into());
        }
    }
    if let Some(curve) = &req.equalizer_curve {
        if curve.is_empty() || curve.iter().any(|value| !value.is_finite()) {
            return Err("An equalizer curve must contain finite band values".into());
        }
    }
    if let Some(bands) = &req.parametric_equalizer {
        if bands.is_empty() || bands.len() > 10 {
            return Err("Parametric equalizer must contain 1 to 10 bands".into());
        }
        for band in bands {
            if !band.frequency.is_finite() || !band.gain.is_finite() || !band.q_factor.is_finite()
            {
                return Err("Parametric equalizer bands must contain finite values".into());
            }
            if !matches!(
                band.filter_type.as_str(),
                "peaking" | "lowShelf" | "highShelf" | "lowPass" | "highPass" | "notch"
            ) {
                return Err(format!(
                    "Unsupported parametric equalizer filter type: {}",
                    band.filter_type
                ));
            }
        }
    }
    if req
        .microphone_mute_led_brightness
        .is_some_and(|value| value > 3)
    {
        return Err("Microphone mute LED brightness must be between 0 and 3".into());
    }
    if req.microphone_volume.is_some_and(|value| value > 128) {
        return Err("Microphone volume must be between 0 and 128".into());
    }
    if req.bt_call_volume.is_some_and(|value| value > 2) {
        return Err("Bluetooth call volume mode must be between 0 and 2".into());
    }
    if req.noise_filter.is_some_and(|value| value > 2) {
        return Err("Noise filter level must be between 0 and 2".into());
    }
    if req.headset_volume.is_some_and(|value| value > 128) {
        return Err("Headset volume must be between 0 and 128".into());
    }
    if req.anc_mode.is_some_and(|value| value > 2) {
        return Err("ANC mode must be 0 (off), 1 (ANC), or 2 (ambient)".into());
    }
    if req.anc_startup_mode.is_some_and(|value| value > 3) {
        return Err("ANC startup mode must be between 0 and 3".into());
    }
    if let Some(modes) = req.anc_button_modes {
        if !(modes.off || modes.anc || modes.ambient) {
            return Err("At least one ANC button mode must be enabled".into());
        }
    }
    Ok(())
}

fn is_empty_request(req: &HeadsetSettingRequest) -> bool {
    req.sidetone.is_none()
        && req.inactive_time.is_none()
        && req.lights.is_none()
        && req.light_color.is_none()
        && req.voice_prompts.is_none()
        && req.rotate_to_mute.is_none()
        && req.equalizer_preset.is_none()
        && req.equalizer_curve.is_none()
        && req.parametric_equalizer.is_none()
        && req.microphone_mute_led_brightness.is_none()
        && req.microphone_volume.is_none()
        && req.volume_limiter.is_none()
        && req.bt_when_powered_on.is_none()
        && req.bt_call_volume.is_none()
        && req.noise_filter.is_none()
        && req.headset_volume.is_none()
        && req.notification_sound.is_none()
        && req.anc_mode.is_none()
        && req.anc_startup_mode.is_none()
        && req.anc_button_modes.is_none()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_sleep_timers_are_device_specific() {
        let mut req = HeadsetSettingRequest {
            device_id: Some("0x054c:0x0FA8".into()),
            inactive_time: Some(180),
            ..Default::default()
        };
        assert!(validate_request(&req).is_ok());
        req.inactive_time = Some(45);
        assert!(validate_request(&req).is_err());
        req.device_id = Some("0x3329:0x4b19".into());
        req.inactive_time = Some(240);
        assert!(validate_request(&req).is_ok());
        req.device_id = None;
        assert!(validate_request(&req).is_err());
    }

    #[test]
    fn rejects_out_of_range_headset_settings() {
        let bad_sidetone = HeadsetSettingRequest {
            sidetone: Some(129),
            ..Default::default()
        };
        assert!(validate_request(&bad_sidetone).is_err());

        let bad_inactive = HeadsetSettingRequest {
            inactive_time: Some(91),
            ..Default::default()
        };
        assert!(validate_request(&bad_inactive).is_err());

        let bad_eq = HeadsetSettingRequest {
            equalizer_curve: Some(vec![f64::NAN]),
            ..Default::default()
        };
        assert!(validate_request(&bad_eq).is_err());

        let bad_anc = HeadsetSettingRequest {
            anc_button_modes: Some(crate::models::AncButtonModes {
                off: false,
                anc: false,
                ambient: false,
            }),
            ..Default::default()
        };
        assert!(validate_request(&bad_anc).is_err());
    }
}
