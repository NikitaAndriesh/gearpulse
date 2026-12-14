//! HID++ REPROG_CONTROLS_V4. Only offer physical mouse actions advertised by this link.
use super::*;

const FEATURE: u16 = 0x1b04;
// The firmware advertises eligible controls and allowed target groups.
fn remap_group(cid: u16, group: u8, mask: u8) -> Option<u8> {
    (cid != 0 && (1..=8).contains(&group) && mask != 0).then(|| 1u8 << (group - 1))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Button {
    cid: u16,
    target: u16,
    allowed: Vec<u16>,
}

fn read_target(cid: u16, data: &[u8]) -> Option<u16> {
    let &[hi, lo, flags, to_hi, to_lo, ..] = data else {
        return None;
    };
    // Do not take over a control diverted to another application.
    if u16::from_be_bytes([hi, lo]) != cid || flags & 5 != 0 {
        return None;
    }
    let target = u16::from_be_bytes([to_hi, to_lo]);
    Some(if target == 0 { cid } else { target })
}

pub(super) fn read(link: &HidppLink, slot: u8) -> Vec<Button> {
    let feature = link.feature_index(slot, FEATURE);
    if feature == 0 {
        return vec![];
    }
    let Some(count) = link
        .call(slot, feature, 0, &[])
        .and_then(|data| data.first().copied())
    else {
        return vec![];
    };
    let mut groups = Vec::new();
    for index in 0..count.min(32) {
        let Some(data) = link.call(slot, feature, 1, &[index]) else {
            break;
        };
        let &[a, b, _, _, _, _, group, mask, ..] = data.as_slice() else {
            continue;
        };
        let cid = u16::from_be_bytes([a, b]);
        if let Some(bit) = remap_group(cid, group, mask) {
            groups.push((cid, bit, mask));
        }
    }
    groups
        .iter()
        .filter_map(|&(cid, _, mask)| {
            let reply = link.call(slot, feature, 2, &cid.to_be_bytes())?;
            let target = read_target(cid, &reply)?;
            let allowed = groups
                .iter()
                .filter_map(|&(to, group, _)| (to == cid || mask & group != 0).then_some(to))
                .collect();
            Some(Button {
                cid,
                target,
                allowed,
            })
        })
        .collect()
}

fn packet(buttons: &[Button], [cid, to]: [u16; 2]) -> Result<[u8; 5], String> {
    if !buttons
        .iter()
        .any(|b| b.cid == cid && b.allowed.contains(&to))
    {
        return Err("Unsupported mouse assignment".into());
    }
    if to != 0x50 && !buttons.iter().any(|b| b.cid != cid && b.target == 0x50) {
        return Err("Keep at least one primary click".into());
    }
    let [a, b] = cid.to_be_bytes();
    let [c, d] = to.to_be_bytes();
    // Leave all diversion flags and raw motion reporting untouched.
    Ok([a, b, 0, c, d])
}

pub(super) fn assign(
    link: &HidppLink,
    slot: u8,
    controls: &mut [Button],
    pair: [u16; 2],
) -> Result<(), String> {
    let payload = packet(controls, pair)?;
    let feature = link.feature_index(slot, FEATURE);
    if feature == 0 || link.call(slot, feature, 3, &payload).is_none() {
        return Err("Mouse did not acknowledge the assignment".into());
    }
    let [cid, target] = pair;
    let actual = link
        .call(slot, feature, 2, &cid.to_be_bytes())
        .and_then(|data| read_target(cid, &data));
    if actual != Some(target) {
        return Err("Mouse did not confirm the new action".into());
    }
    if let Some(button) = controls.iter_mut().find(|b| b.cid == cid) {
        button.target = target
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_extra_firmware_controls_only_with_valid_groups() {
        assert_eq!(remap_group(0xfb, 8, 0x80), Some(0x80));
        assert_eq!(remap_group(0, 1, 1), None);
        assert_eq!(remap_group(0xfb, 0, 1), None);
        assert_eq!(remap_group(0xfb, 9, 1), None);
        assert_eq!(remap_group(0xfb, 1, 0), None);
    }

    #[test]
    fn primary_click_must_remain_available() {
        let mut controls = vec![
            Button {
                cid: 80,
                target: 80,
                allowed: vec![80, 81],
            },
            Button {
                cid: 81,
                target: 81,
                allowed: vec![80, 81],
            },
            Button {
                cid: 83,
                target: 83,
                allowed: vec![80, 81, 83],
            },
        ];
        assert!(packet(&controls, [80, 81]).is_err());
        assert!(packet(&controls, [81, 83]).is_err());
        assert!(packet(&controls, [195, 83]).is_err());
        assert_eq!(packet(&controls, [81, 80]).unwrap(), [0, 81, 0, 0, 80]);
        controls[1].target = 80;
        assert!(packet(&controls, [80, 81]).is_ok());
        assert!(packet(&controls, [83, 83]).is_ok());
    }

    #[test]
    fn rejects_wrong_ids_and_diverted_controls() {
        assert_eq!(read_target(83, &[0, 83, 0, 0, 0]), Some(83));
        assert_eq!(read_target(83, &[0, 83, 0, 0, 86]), Some(86));
        assert_eq!(read_target(83, &[0, 83, 1, 0, 86]), None);
        assert_eq!(read_target(83, &[0, 86, 0, 0, 83]), None);
        assert_eq!(read_target(83, &[0, 83]), None);
    }
}
