use super::*;

// ---------------------------------------------------------------------------------------------
// Scan / apply
// ---------------------------------------------------------------------------------------------

/// Scans every Logitech HID++ link for configurable mice and trackballs.
pub fn scan_hidpp_mice() -> Result<Vec<HidppMouseInfo>, String> {
    #[cfg(windows)]
    let _session = windows::SESSION.lock().map_err(|_| "HID++ session lock poisoned")?;
    let (api, infos) = inventory()?;

    let mut mice = Vec::new();
    let mut seen = HashSet::new();
    for group in hidpp_groups(&infos) {
        let Some(link) = HidppLink::open(
            &api,
            group.shorts.first().copied(),
            group.longs.first().copied(),
        ) else {
            continue;
        };
        for idx in probe_indices(&link, &group) {
            let Some(info) = read_mouse_info(&link, idx, group.product_id) else {
                continue;
            };
            if seen.insert(info.key.clone()) {
                mice.push(info);
            }
        }
    }
    Ok(mice)
}

/// Validates a patch and separates settings from an explicitly confirmed host request.
fn validate_patch(patch: &HidppMousePatch) -> Result<(&str, Option<u8>), String> {
    if patch.switch_to_host.is_some() {
        return Err("Easy-Switch requires confirmation in the mouse panel".to_string());
    }
    if patch.dpi == Some(0) {
        return Err("DPI must be greater than zero".to_string());
    }
    if let Some(mode) = &patch.smartshift_wheel_mode {
        ratchet_mode_value(mode).ok_or_else(|| format!("invalid SmartShift wheel mode: {mode}"))?;
    }
    if let Some(auto_disengage) = patch.smartshift_auto_disengage {
        if auto_disengage > MAX_AUTO_DISENGAGE {
            return Err(format!(
                "SmartShift auto-disengage must be 0..={MAX_AUTO_DISENGAGE}"
            ));
        }
    }
    match &patch.key {
        HidppMouseTarget::Device(key) => Ok((key, None)),
        HidppMouseTarget::ConfirmedHostSwitch {
            device_key,
            host_index,
        } => {
            if *host_index > 15 {
                return Err("host index must be 0..=15".to_string());
            }
            Ok((device_key, Some(*host_index)))
        }
    }
}

/// Opens the link a `hidpp:` key points at and reads its current state.
fn open_patched_device(
    api: &HidApi,
    infos: &[DeviceInfo],
    product_id: u16,
    slot: u8,
) -> Option<(HidppLink, HidppMouseInfo)> {
    for group in hidpp_groups(infos) {
        if group.product_id != product_id {
            continue;
        }
        let Some(link) = HidppLink::open(
            api,
            group.shorts.first().copied(),
            group.longs.first().copied(),
        ) else {
            continue;
        };
        if let Some(info) = read_mouse_info(&link, slot, product_id) {
            return Some((link, info));
        }
    }
    None
}

/// Applies a patch and returns the device state read back afterwards.
pub fn apply_hidpp_mouse_patch(patch: &HidppMousePatch) -> Result<HidppMouseInfo, String> {
    let (key, host_switch) = validate_patch(patch)?;
    let (product_id, slot) =
        parse_mouse_key(key).ok_or_else(|| format!("invalid HID++ mouse key: {key}"))?;

    #[cfg(windows)]
    let _session = windows::SESSION.lock().map_err(|_| "HID++ session lock poisoned")?;
    let (api, infos) = inventory()?;
    let (link, mut info) = open_patched_device(&api, &infos, product_id, slot)
        .ok_or_else(|| format!("HID++ mouse {key} not found"))?;

    if let Some(host) = host_switch {
        return switch_mouse_host(&link, slot, info, host);
    }

    if let Some(pair) = patch.assignment {
        buttons::assign(&link, slot, &mut info.buttons, pair)?;
        return Ok(info);
    }

    if let Some(dpi) = patch.dpi {
        let feature = link.feature_index(slot, FEATURE_ADJUSTABLE_DPI);
        if feature != 0 && write_dpi(&link, slot, feature, dpi) {
            info.dpi = Some(dpi);
        }
    }

    if patch.smartshift_wheel_mode.is_some() || patch.smartshift_auto_disengage.is_some() {
        let enhanced = link.feature_index(slot, FEATURE_SMART_SHIFT_ENHANCED);
        let legacy = link.feature_index(slot, FEATURE_SMART_SHIFT);
        if let Some((state, is_enhanced)) = read_smartshift(&link, slot, enhanced, legacy) {
            let mode = match &patch.smartshift_wheel_mode {
                Some(name) => ratchet_mode_value(name).unwrap_or(state.mode),
                None => state.mode,
            };
            let auto_disengage = patch
                .smartshift_auto_disengage
                .map(normalize_auto)
                .unwrap_or(state.auto_disengage);
            let feature = if is_enhanced { enhanced } else { legacy };
            if write_smartshift(
                &link,
                slot,
                feature,
                is_enhanced,
                state,
                mode,
                auto_disengage,
            ) {
                info.smartshift_wheel_mode = ratchet_mode_name(mode).map(str::to_string);
                info.smartshift_auto_disengage = Some(auto_disengage);
            }
        }
    }

    if patch.hires_enabled.is_some() || patch.hires_inverted.is_some() {
        let feature = link.feature_index(slot, FEATURE_HI_RES_WHEEL);
        if feature != 0 {
            if let Some(current) = read_wheel_mode(&link, slot, feature) {
                let mode = compose_wheel_mode(current, patch.hires_enabled, patch.hires_inverted);
                if write_wheel_mode(&link, slot, feature, mode) {
                    info.hires_enabled = Some(wheel_mode_hires(mode));
                    info.hires_inverted = Some(wheel_mode_inverted(mode));
                }
            }
        }
    }

    if let Some(inverted) = patch.thumb_wheel_inverted {
        let feature = link.feature_index(slot, FEATURE_THUMB_WHEEL);
        if feature != 0 {
            if let Some(status) = read_thumb_status(&link, slot, feature) {
                let params = compose_thumb_status(status, inverted);
                if write_thumb_status(&link, slot, feature, params) {
                    info.thumb_wheel_inverted = Some(inverted);
                }
            }
        }
    }

    // Read everything back so the caller sees the device's real state.
    if let Some(fresh) = read_mouse_info(&link, slot, product_id) {
        info = fresh;
    }
    Ok(info)
}

fn switch_mouse_host(
    link: &HidppLink,
    slot: u8,
    mut info: HidppMouseInfo,
    host: u8,
) -> Result<HidppMouseInfo, String> {
    let count = info
        .easy_switch_hosts
        .ok_or("Mouse did not report Easy-Switch hosts")?;
    if host >= count {
        return Err(format!("Easy-Switch host {} is out of range", host + 1));
    }
    if info.easy_switch_current == Some(host) {
        return Ok(info);
    }
    let feature = link.feature_index(slot, FEATURE_CHANGE_HOST);
    if feature == 0 {
        return Err("Mouse did not report the CHANGE_HOST feature".to_string());
    }

    // A successful host switch can drop the old link before a reply arrives.
    match link.request(slot, feature, (1 << 4) | SW_ID, &[host], false, 500) {
        Reply::Answered(_) | Reply::Timeout => {
            info.easy_switch_current = Some(host);
            Ok(info)
        }
        Reply::Error(code) => Err(format!("Easy-Switch returned HID++ error 0x{code:02X}")),
        Reply::SendFailed => Err("Could not send the Easy-Switch request".to_string()),
    }
}

// ---------------------------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_unconfirmed_host_switches_from_legacy_patches() {
        let key = "hidpp:C548:02";
        let legacy: HidppMousePatch = serde_json::from_value(serde_json::json!({
            "key": key,
            "switchToHost": 2
        }))
        .expect("legacy host patch");
        assert!(validate_patch(&legacy).is_err());

        let settings: HidppMousePatch = serde_json::from_value(serde_json::json!({
            "key": key, "dpi": 800, "activeHost": 3
        }))
        .expect("regular settings with an observed host");
        assert_eq!(validate_patch(&settings), Ok((key, None)));
        assert_eq!(serde_json::to_value(&settings.key).unwrap(), key);

        let confirmed: HidppMousePatch = serde_json::from_value(serde_json::json!({
            "key": { "deviceKey": key, "hostIndex": 2 }
        }))
        .expect("confirmed request");
        assert_eq!(validate_patch(&confirmed), Ok((key, Some(2))));
    }

    #[test]
    #[ignore = "requires an online HID++ mouse"]
    fn live_pointer_discovery() {
        let now = Instant::now();
        let found = scan_hidpp_mice().expect("scan");
        println!("HID++ discovery took {:?}", now.elapsed());
        assert!(found.iter().any(|mouse| mouse.dpi.is_some() && !mouse.buttons.is_empty()));
    }

    #[test]
    fn receiver_errors_end_the_wait_for_an_unoccupied_slot() {
        let error = [0x10, 1, 0x8f, 0, 0x1d, 8, 0];
        assert_eq!(decode_reply(1, 0, 0x1d, &error), Some(Reply::Error(8)));
        assert_eq!(decode_reply(2, 0, 0x1d, &error), None);
        assert_eq!(decode_reply(1, 0, 0x1b, &error), None);
    }

    #[test]
    fn dpi_list_expands_a_step_marker_range() {
        // 200 (start), then step 50 (0xE000 | 50) up to 8000, then the list terminator.
        let bytes = [0x00, 0xC8, 0xE0, 0x32, 0x1F, 0x40, 0x00, 0x00];
        let spec = parse_dpi_list(&bytes).expect("range list");
        assert_eq!(spec.min, 200);
        assert_eq!(spec.max, 8000);
        assert_eq!(spec.step, Some(50));
    }

    #[test]
    fn dpi_list_reads_a_discrete_list() {
        // 300, 600, 900 then the terminator: the smallest gap is the step.
        let bytes = [0x01, 0x2C, 0x02, 0x58, 0x03, 0x84, 0x00, 0x00];
        let spec = parse_dpi_list(&bytes).expect("discrete list");
        assert_eq!(spec.min, 300);
        assert_eq!(spec.max, 900);
        assert_eq!(spec.step, Some(300));
    }

    #[test]
    fn dpi_list_handles_a_single_value_and_rejects_empty_lists() {
        let single = parse_dpi_list(&[0x03, 0x20, 0x00, 0x00]).expect("single value");
        assert_eq!(single.min, 800);
        assert_eq!(single.max, 800);
        assert_eq!(single.step, None);

        assert!(parse_dpi_list(&[]).is_none());
        assert!(parse_dpi_list(&[0x00, 0x00]).is_none());
        assert!(parse_dpi_list(&[0xE0, 0x00, 0x1F, 0x40]).is_none());
    }

    #[test]
    fn sensor_dpi_prefers_the_current_value_and_falls_back_to_the_default() {
        assert_eq!(parse_sensor_dpi(&[0x00, 0x03, 0x20, 0x00, 0xC8]), Some(800));
        assert_eq!(parse_sensor_dpi(&[0x00, 0x00, 0x00, 0x01, 0xF4]), Some(500));
        assert_eq!(parse_sensor_dpi(&[0x00, 0x03, 0x20]), Some(800));
        assert_eq!(parse_sensor_dpi(&[0x03, 0x20]), Some(800));
        assert_eq!(parse_sensor_dpi(&[0x00]), None);
        assert_eq!(parse_sensor_dpi(&[]), None);
    }

    #[test]
    fn dpi_params_encode_sensor_and_value() {
        assert_eq!(dpi_params(800), [0x00, 0x03, 0x20]);
        assert_eq!(dpi_params(0x1F40), [0x00, 0x1F, 0x40]);
    }

    #[test]
    fn smartshift_ratchet_control_decodes_mode_and_threshold() {
        let state = parse_ratchet_control(&[0x01, 0x14, 0x1E]).expect("ratchet control");
        assert_eq!(state.mode, RATCHET_FREESPIN);
        assert_eq!(state.auto_disengage, 20);
        assert_eq!(state.default_auto, 30);
        assert_eq!(ratchet_mode_name(state.mode), Some("freespin"));
        assert_eq!(ratchet_mode_name(RATCHET_RATCHET), Some("ratchet"));
        assert_eq!(ratchet_mode_name(0x00), None);
        assert_eq!(ratchet_mode_value("RATCHET"), Some(RATCHET_RATCHET));
        assert_eq!(ratchet_mode_value("free-spin"), Some(RATCHET_FREESPIN));
        assert_eq!(ratchet_mode_value("spin"), None);
        assert_eq!(normalize_auto(0xFF), MAX_AUTO_DISENGAGE);
        assert!(parse_ratchet_control(&[]).is_none());
    }

    #[test]
    fn smartshift_write_params_differ_between_the_two_features() {
        assert_eq!(ratchet_write_params(true, 2, 30, 10), vec![2, 30]);
        assert_eq!(ratchet_write_params(false, 2, 30, 10), vec![2, 30, 10]);
    }

    #[test]
    fn hires_wheel_mode_flags_compose_without_touching_other_bits() {
        assert_eq!(parse_wheel_mode(&[0x06, 0x00]), Some(0x06));
        assert_eq!(parse_wheel_mode(&[]), None);
        assert!(wheel_mode_hires(0x02));
        assert!(!wheel_mode_hires(0x04));
        assert!(wheel_mode_inverted(0x04));

        // The diversion bit (0x01) and reserved bits survive an edit.
        assert_eq!(compose_wheel_mode(0x01, Some(true), None), 0x03);
        assert_eq!(compose_wheel_mode(0x02, None, Some(true)), 0x06);
        assert_eq!(compose_wheel_mode(0x06, Some(false), Some(false)), 0x00);
        assert_eq!(compose_wheel_mode(0x07, Some(false), None), 0x05);
    }

    #[test]
    fn thumb_wheel_status_reads_reporting_and_inversion() {
        let status = parse_thumb_status(&[0x01, 0x01]).expect("thumb status");
        assert!(status.reporting);
        assert!(status.inverted);
        assert_eq!(compose_thumb_status(status, false), [0x01, 0x00]);
        assert_eq!(compose_thumb_status(status, true), [0x01, 0x01]);

        // Older firmware packs the invert flag into the first byte.
        let single = parse_thumb_status(&[0x02]).expect("single byte status");
        assert!(!single.reporting);
        assert!(single.inverted);
        assert_eq!(compose_thumb_status(single, true), [0x00, 0x01]);

        assert!(parse_thumb_status(&[]).is_none());
    }

    #[test]
    fn host_info_reads_count_and_current_host() {
        assert_eq!(parse_host_info(&[0x03, 0x01, 0x00]), Some((3, 1)));
        assert_eq!(parse_host_info(&[0x02, 0x00]), Some((2, 0)));
        // No hosts or a current host past the count is not usable.
        assert_eq!(parse_host_info(&[0x00, 0x00]), None);
        assert_eq!(parse_host_info(&[0x03, 0x03]), None);
        assert_eq!(parse_host_info(&[0x03]), None);
    }

    #[test]
    fn mouse_keys_round_trip_and_reject_foreign_keys() {
        assert_eq!(mouse_key(0x046D, 1), "hidpp:046D:01");
        assert_eq!(mouse_key(0x046D, 0xFF), "hidpp:046D:FF");
        assert_eq!(parse_mouse_key("hidpp:046D:01"), Some((0x046D, 1)));
        assert_eq!(parse_mouse_key("hidpp:046d:ff"), Some((0x046D, 0xFF)));
        assert_eq!(parse_mouse_key("logi:046D:01"), None);
        assert_eq!(parse_mouse_key("hidpp:ZZ:01"), None);
        assert_eq!(parse_mouse_key("hidpp:046D"), None);
        assert_eq!(parse_mouse_key("hidpp:046D:01:02"), None);
    }

    #[test]
    fn pointer_filter_keeps_mice_and_trackballs_but_not_keyboards() {
        assert!(is_pointer_kind(Some(0x03)));
        assert!(is_pointer_kind(Some(0x05)));
        assert!(!is_pointer_kind(Some(0x00)));
        assert!(!is_pointer_kind(Some(0x07)));
        assert!(!is_pointer_kind(None));

        assert!(should_include_device(Some(0x03), false, false, false));
        assert!(should_include_device(Some(0x05), true, true, true));
        // An unknown device type is decided by its pointer features.
        assert!(should_include_device(None, true, false, false));
        assert!(should_include_device(Some(0x07), false, true, false));
        assert!(!should_include_device(None, false, false, false));
        // Keyboards, numpads and remotes stay out even with a stray feature.
        assert!(!should_include_device(Some(0x00), true, true, true));
        assert!(!should_include_device(Some(0x02), false, false, false));
    }

    #[test]
    fn reply_matching_ignores_foreign_reports_and_reads_errors() {
        let reply = decode_reply(0x02, 0x04, 0x11, &[0x11, 0x02, 0x04, 0x11, 87, 0, 1]);
        assert_eq!(reply, Some(Reply::Answered(vec![87, 0, 1])));

        let error = decode_reply(
            0x02,
            0x04,
            0x11,
            &[0x10, 0x02, 0xFF, 0x04, 0x11, 0x09, 0x00],
        );
        assert_eq!(error, Some(Reply::Error(0x09)));

        assert_eq!(
            decode_reply(0x02, 0x04, 0x11, &[0x11, 0x03, 0x04, 0x11, 87]),
            None
        );
        assert_eq!(
            decode_reply(0x02, 0x04, 0x11, &[0x11, 0x02, 0x04, 0x1D, 87]),
            None
        );
    }
}
