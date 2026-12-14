//! Pure input-to-virtual-gamepad mapping, deadzones, response curves, gyro aim, and HID report decoders.

use super::profile::{
    ButtonMapping, DeadzoneShape, GyroMode, LogicalButton, OutputTarget, RemapProfile, StickCurve,
    StickSettings, TriggerSettings,
};
use vigem_client::{DS4Report, XButtons, XGamepad};

/// Bitmask helpers for [`LogicalButton`].
pub fn button_bit(btn: LogicalButton) -> u32 {
    match btn {
        LogicalButton::South => 1 << 0,
        LogicalButton::East => 1 << 1,
        LogicalButton::West => 1 << 2,
        LogicalButton::North => 1 << 3,
        LogicalButton::L1 => 1 << 4,
        LogicalButton::R1 => 1 << 5,
        LogicalButton::L2Click => 1 << 6,
        LogicalButton::R2Click => 1 << 7,
        LogicalButton::Select => 1 << 8,
        LogicalButton::Start => 1 << 9,
        LogicalButton::L3 => 1 << 10,
        LogicalButton::R3 => 1 << 11,
        LogicalButton::Home => 1 << 12,
        LogicalButton::DpadUp => 1 << 13,
        LogicalButton::DpadDown => 1 << 14,
        LogicalButton::DpadLeft => 1 << 15,
        LogicalButton::DpadRight => 1 << 16,
        LogicalButton::Paddle1 => 1 << 17,
        LogicalButton::Paddle2 => 1 << 18,
        LogicalButton::Paddle3 => 1 << 19,
        LogicalButton::Paddle4 => 1 << 20,
        LogicalButton::FnLeft => 1 << 21,
        LogicalButton::FnRight => 1 << 22,
        LogicalButton::TouchpadClick => 1 << 23,
        LogicalButton::MicMute => 1 << 24,
    }
}

/// Normalized physical controller snapshot fed into [`RemapEngineState::process_frame`].
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct RawControllerInput {
    pub buttons: u32,
    pub lx: f32,
    pub ly: f32,
    pub rx: f32,
    pub ry: f32,
    pub lt: f32,
    pub rt: f32,
    /// Angular velocity in degrees/sec (`x` = pitch/up-down, `y` = yaw/left-right, `z` = roll).
    pub gyro_pitch_dps: f32,
    pub gyro_yaw_dps: f32,
}

/// Output produced for one remap tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum VirtualOutputReport {
    Xbox360(XGamepad),
    DualShock4(DS4Report),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MappedFrame {
    pub report: VirtualOutputReport,
    pub mouse_dx: i32,
    pub mouse_dy: i32,
}

#[derive(Default)]
pub struct RemapEngineState {
    mouse_rem_x: f32,
    mouse_rem_y: f32,
}

impl RemapEngineState {
    pub fn process_frame(
        &mut self,
        raw: &RawControllerInput,
        profile: &RemapProfile,
        dt_sec: f32,
    ) -> MappedFrame {
        let mut raw_buttons = raw.buttons;
        // Synthesize L2Click / R2Click when analog trigger exceeds 0.25 if not set explicitly.
        if raw.lt >= 0.25 {
            raw_buttons |= button_bit(LogicalButton::L2Click);
        }
        if raw.rt >= 0.25 {
            raw_buttons |= button_bit(LogicalButton::R2Click);
        }

        let mapped_buttons = apply_button_remap(raw_buttons, &profile.button_mappings);

        let (mut lx, mut ly) = apply_stick_processing(raw.lx, raw.ly, &profile.left_stick);
        let (mut rx, mut ry) = apply_stick_processing(raw.rx, raw.ry, &profile.right_stick);
        let lt = apply_trigger_processing(raw.lt, &profile.left_trigger);
        let rt = apply_trigger_processing(raw.rt, &profile.right_trigger);

        let mut mouse_dx = 0i32;
        let mut mouse_dy = 0i32;
        let gyro_active = profile.gyro.mode != GyroMode::Off
            && profile
                .gyro
                .activation_button
                .is_none_or(|b| (raw_buttons & button_bit(b)) != 0);

        if gyro_active {
            let dz = profile.gyro.deadzone_deg_s;
            let raw_yaw = apply_scalar_deadzone(raw.gyro_yaw_dps, dz)
                * if profile.gyro.invert_x { -1.0 } else { 1.0 };
            let raw_pitch = apply_scalar_deadzone(raw.gyro_pitch_dps, dz)
                * if profile.gyro.invert_y { -1.0 } else { 1.0 };

            match profile.gyro.mode {
                GyroMode::Off => {}
                GyroMode::RightStick => {
                    let scale = profile.gyro.sensitivity / 180.0;
                    rx = (rx + raw_yaw * scale).clamp(-1.0, 1.0);
                    ry = (ry + raw_pitch * scale).clamp(-1.0, 1.0);
                }
                GyroMode::LeftStick => {
                    let scale = profile.gyro.sensitivity / 180.0;
                    lx = (lx + raw_yaw * scale).clamp(-1.0, 1.0);
                    ly = (ly + raw_pitch * scale).clamp(-1.0, 1.0);
                }
                GyroMode::Mouse => {
                    let px_per_deg = profile.gyro.sensitivity * 2.4;
                    self.mouse_rem_x += raw_yaw * px_per_deg * dt_sec.clamp(0.0, 0.05);
                    self.mouse_rem_y += -raw_pitch * px_per_deg * dt_sec.clamp(0.0, 0.05);
                    mouse_dx = self.mouse_rem_x.trunc() as i32;
                    mouse_dy = self.mouse_rem_y.trunc() as i32;
                    self.mouse_rem_x -= mouse_dx as f32;
                    self.mouse_rem_y -= mouse_dy as f32;
                }
            }
        } else {
            self.mouse_rem_x = 0.0;
            self.mouse_rem_y = 0.0;
        }

        let report = match profile.target {
            OutputTarget::Xbox360Wired => {
                VirtualOutputReport::Xbox360(to_xgamepad(mapped_buttons, lx, ly, rx, ry, lt, rt))
            }
            OutputTarget::DualShock4Wired => {
                VirtualOutputReport::DualShock4(to_ds4(mapped_buttons, lx, ly, rx, ry, lt, rt))
            }
        };

        MappedFrame {
            report,
            mouse_dx,
            mouse_dy,
        }
    }
}

fn apply_scalar_deadzone(val: f32, dz: f32) -> f32 {
    let abs = val.abs();
    if abs <= dz {
        0.0
    } else {
        (abs - dz) * val.signum()
    }
}

/// Applies button remaps (`from -> to`). Any source button present in `mappings` moves to its target(s);
/// unmapped physical buttons pass through unchanged unless another mapping redirects them.
pub fn apply_button_remap(buttons: u32, mappings: &[ButtonMapping]) -> u32 {
    if mappings.is_empty() {
        return buttons;
    }
    let mut remapped_sources = 0u32;
    for m in mappings {
        remapped_sources |= button_bit(m.from);
    }
    let mut out = buttons & !remapped_sources;
    for m in mappings {
        if (buttons & button_bit(m.from)) != 0 {
            out |= button_bit(m.to);
        }
    }
    out
}

pub fn eval_curve(norm: f32, curve: StickCurve, gamma: f32) -> f32 {
    let t = norm.clamp(0.0, 1.0);
    match curve {
        StickCurve::Linear => t,
        StickCurve::Instant => t.powf(0.45),
        StickCurve::Aggressive => t.powf(0.70),
        StickCurve::Smooth => t * t * (3.0 - 2.0 * t),
        StickCurve::Delayed => t.powf(1.85),
        StickCurve::Custom => t.powf(gamma.clamp(0.2, 4.0)),
    }
}

fn shape_axis(raw: f32, inner: f32, outer: f32, settings: &StickSettings) -> f32 {
    let abs = raw.abs();
    if abs <= inner {
        return 0.0;
    }
    let span = (outer - inner).max(0.05);
    let norm = ((abs - inner) / span).clamp(0.0, 1.0);
    let shaped = eval_curve(norm, settings.curve, settings.curve_gamma);
    let with_anti = if shaped > 0.0 {
        settings.anti_deadzone + shaped * (1.0 - settings.anti_deadzone)
    } else {
        0.0
    };
    with_anti.clamp(0.0, 1.0) * raw.signum()
}

pub fn apply_stick_processing(x: f32, y: f32, settings: &StickSettings) -> (f32, f32) {
    let x = x.clamp(-1.0, 1.0);
    let mut y = y.clamp(-1.0, 1.0);
    if settings.invert_y {
        y = -y;
    }
    match settings.shape {
        DeadzoneShape::Axial => (
            shape_axis(x, settings.inner_deadzone, settings.outer_deadzone, settings),
            shape_axis(y, settings.inner_deadzone, settings.outer_deadzone, settings),
        ),
        DeadzoneShape::Radial => {
            let mag = (x * x + y * y).sqrt();
            if mag <= settings.inner_deadzone || mag == 0.0 {
                return (0.0, 0.0);
            }
            let span = (settings.outer_deadzone - settings.inner_deadzone).max(0.05);
            let norm = ((mag - settings.inner_deadzone) / span).clamp(0.0, 1.0);
            let shaped = eval_curve(norm, settings.curve, settings.curve_gamma);
            let out_mag = if shaped > 0.0 {
                (settings.anti_deadzone + shaped * (1.0 - settings.anti_deadzone)).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let scale = out_mag / mag;
            ((x * scale).clamp(-1.0, 1.0), (y * scale).clamp(-1.0, 1.0))
        }
    }
}

pub fn apply_trigger_processing(val: f32, settings: &TriggerSettings) -> f32 {
    let v = val.clamp(0.0, 1.0);
    if v <= settings.deadzone {
        return 0.0;
    }
    if settings.hair_trigger {
        return 1.0;
    }
    let span = (settings.max_threshold - settings.deadzone).max(0.05);
    ((v - settings.deadzone) / span).clamp(0.0, 1.0)
}

fn axis_f32_to_i16(v: f32) -> i16 {
    let clamped = v.clamp(-1.0, 1.0);
    if clamped >= 0.0 {
        (clamped * 32767.0).round() as i16
    } else {
        (clamped * 32768.0).round() as i16
    }
}

fn axis_f32_to_u8_centered(v: f32) -> u8 {
    ((v.clamp(-1.0, 1.0) + 1.0) * 127.5).round().clamp(0.0, 255.0) as u8
}

fn trigger_f32_to_u8(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round().clamp(0.0, 255.0) as u8
}

fn has_btn(mask: u32, btn: LogicalButton) -> bool {
    (mask & button_bit(btn)) != 0
}

pub fn to_xgamepad(
    buttons: u32,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lt: f32,
    rt: f32,
) -> XGamepad {
    let mut raw = 0u16;
    if has_btn(buttons, LogicalButton::DpadUp) { raw |= XButtons::UP; }
    if has_btn(buttons, LogicalButton::DpadDown) { raw |= XButtons::DOWN; }
    if has_btn(buttons, LogicalButton::DpadLeft) { raw |= XButtons::LEFT; }
    if has_btn(buttons, LogicalButton::DpadRight) { raw |= XButtons::RIGHT; }
    if has_btn(buttons, LogicalButton::Start) { raw |= XButtons::START; }
    if has_btn(buttons, LogicalButton::Select) { raw |= XButtons::BACK; }
    if has_btn(buttons, LogicalButton::L3) { raw |= XButtons::LTHUMB; }
    if has_btn(buttons, LogicalButton::R3) { raw |= XButtons::RTHUMB; }
    if has_btn(buttons, LogicalButton::L1) { raw |= XButtons::LB; }
    if has_btn(buttons, LogicalButton::R1) { raw |= XButtons::RB; }
    if has_btn(buttons, LogicalButton::Home) { raw |= XButtons::GUIDE; }
    if has_btn(buttons, LogicalButton::South) { raw |= XButtons::A; }
    if has_btn(buttons, LogicalButton::East) { raw |= XButtons::B; }
    if has_btn(buttons, LogicalButton::West) { raw |= XButtons::X; }
    if has_btn(buttons, LogicalButton::North) { raw |= XButtons::Y; }

    XGamepad {
        buttons: XButtons(raw),
        left_trigger: trigger_f32_to_u8(lt),
        right_trigger: trigger_f32_to_u8(rt),
        thumb_lx: axis_f32_to_i16(lx),
        thumb_ly: axis_f32_to_i16(ly),
        thumb_rx: axis_f32_to_i16(rx),
        thumb_ry: axis_f32_to_i16(ry),
    }
}

pub fn to_ds4(
    buttons: u32,
    lx: f32,
    ly: f32,
    rx: f32,
    ry: f32,
    lt: f32,
    rt: f32,
) -> DS4Report {
    let up = has_btn(buttons, LogicalButton::DpadUp);
    let down = has_btn(buttons, LogicalButton::DpadDown);
    let left = has_btn(buttons, LogicalButton::DpadLeft);
    let right = has_btn(buttons, LogicalButton::DpadRight);
    let dpad: u16 = match (up, right, down, left) {
        (true, false, false, false) => 0,
        (true, true, false, false) => 1,
        (false, true, false, false) => 2,
        (false, true, true, false) => 3,
        (false, false, true, false) => 4,
        (false, false, true, true) => 5,
        (false, false, false, true) => 6,
        (true, false, false, true) => 7,
        _ => 8,
    };

    let mut b = dpad;
    if has_btn(buttons, LogicalButton::West) { b |= 1 << 4; }
    if has_btn(buttons, LogicalButton::South) { b |= 1 << 5; }
    if has_btn(buttons, LogicalButton::East) { b |= 1 << 6; }
    if has_btn(buttons, LogicalButton::North) { b |= 1 << 7; }
    if has_btn(buttons, LogicalButton::L1) { b |= 1 << 8; }
    if has_btn(buttons, LogicalButton::R1) { b |= 1 << 9; }
    if lt > 0.1 || has_btn(buttons, LogicalButton::L2Click) { b |= 1 << 10; }
    if rt > 0.1 || has_btn(buttons, LogicalButton::R2Click) { b |= 1 << 11; }
    if has_btn(buttons, LogicalButton::Select) { b |= 1 << 12; }
    if has_btn(buttons, LogicalButton::Start) { b |= 1 << 13; }
    if has_btn(buttons, LogicalButton::L3) { b |= 1 << 14; }
    if has_btn(buttons, LogicalButton::R3) { b |= 1 << 15; }

    let mut special = 0u8;
    if has_btn(buttons, LogicalButton::Home) { special |= 1 << 0; }
    if has_btn(buttons, LogicalButton::TouchpadClick) { special |= 1 << 1; }

    DS4Report {
        thumb_lx: axis_f32_to_u8_centered(lx),
        // DS4 HID Y axis is inverted relative to XInput (+1 is down in HID, +1 is up in logical).
        thumb_ly: axis_f32_to_u8_centered(-ly),
        thumb_rx: axis_f32_to_u8_centered(rx),
        thumb_ry: axis_f32_to_u8_centered(-ry),
        buttons: b,
        special,
        trigger_l: trigger_f32_to_u8(lt),
        trigger_r: trigger_f32_to_u8(rt),
    }
}

fn dpad_hat_to_bits(hat: u8) -> u32 {
    match hat & 0x0f {
        0 => button_bit(LogicalButton::DpadUp),
        1 => button_bit(LogicalButton::DpadUp) | button_bit(LogicalButton::DpadRight),
        2 => button_bit(LogicalButton::DpadRight),
        3 => button_bit(LogicalButton::DpadRight) | button_bit(LogicalButton::DpadDown),
        4 => button_bit(LogicalButton::DpadDown),
        5 => button_bit(LogicalButton::DpadDown) | button_bit(LogicalButton::DpadLeft),
        6 => button_bit(LogicalButton::DpadLeft),
        7 => button_bit(LogicalButton::DpadLeft) | button_bit(LogicalButton::DpadUp),
        _ => 0,
    }
}

fn u8_axis_to_f32(v: u8, invert: bool) -> f32 {
    let norm = (v as f32 - 127.5) / 127.5;
    if invert { -norm } else { norm }
}

/// Decodes a DualShock 4 USB (`0x01`) or Bluetooth (`0x11`) report into [`RawControllerInput`].
pub fn decode_ds4_report(buf: &[u8]) -> Option<RawControllerInput> {
    let off = match *buf.first()? {
        0x01 if buf.len() >= 10 => 1usize,
        0x11 if buf.len() >= 12 => 3usize,
        _ => return None,
    };
    let lx = u8_axis_to_f32(buf[off], false);
    let ly = u8_axis_to_f32(buf[off + 1], true);
    let rx = u8_axis_to_f32(buf[off + 2], false);
    let ry = u8_axis_to_f32(buf[off + 3], true);
    let b0 = buf[off + 4];
    let b1 = buf[off + 5];
    let b2 = buf[off + 6];
    let lt = buf[off + 7] as f32 / 255.0;
    let rt = buf[off + 8] as f32 / 255.0;

    let mut buttons = dpad_hat_to_bits(b0 & 0x0f);
    if b0 & 0x10 != 0 { buttons |= button_bit(LogicalButton::West); }
    if b0 & 0x20 != 0 { buttons |= button_bit(LogicalButton::South); }
    if b0 & 0x40 != 0 { buttons |= button_bit(LogicalButton::East); }
    if b0 & 0x80 != 0 { buttons |= button_bit(LogicalButton::North); }
    if b1 & 0x01 != 0 { buttons |= button_bit(LogicalButton::L1); }
    if b1 & 0x02 != 0 { buttons |= button_bit(LogicalButton::R1); }
    if b1 & 0x10 != 0 { buttons |= button_bit(LogicalButton::Select); }
    if b1 & 0x20 != 0 { buttons |= button_bit(LogicalButton::Start); }
    if b1 & 0x40 != 0 { buttons |= button_bit(LogicalButton::L3); }
    if b1 & 0x80 != 0 { buttons |= button_bit(LogicalButton::R3); }
    if b2 & 0x01 != 0 { buttons |= button_bit(LogicalButton::Home); }
    if b2 & 0x02 != 0 { buttons |= button_bit(LogicalButton::TouchpadClick); }

    let (gyro_pitch_dps, gyro_yaw_dps) = if buf.len() >= off + 18 {
        let gx = i16::from_le_bytes([buf[off + 12], buf[off + 13]]) as f32;
        let gy = i16::from_le_bytes([buf[off + 14], buf[off + 15]]) as f32;
        // DS4 gyro scale ~ 16.4 LSB/(deg/s)
        (gx / 16.4, -gy / 16.4)
    } else {
        (0.0, 0.0)
    };

    Some(RawControllerInput {
        buttons,
        lx,
        ly,
        rx,
        ry,
        lt,
        rt,
        gyro_pitch_dps,
        gyro_yaw_dps,
    })
}

/// Decodes a DualSense / DualSense Edge USB (`0x01`) or Bluetooth (`0x31`) report.
pub fn decode_dualsense_report(buf: &[u8]) -> Option<RawControllerInput> {
    let off = match *buf.first()? {
        0x01 if buf.len() >= 11 => 1usize,
        0x31 if buf.len() >= 12 => 2usize,
        _ => return None,
    };
    let lx = u8_axis_to_f32(buf[off], false);
    let ly = u8_axis_to_f32(buf[off + 1], true);
    let rx = u8_axis_to_f32(buf[off + 2], false);
    let ry = u8_axis_to_f32(buf[off + 3], true);
    let lt = buf[off + 4] as f32 / 255.0;
    let rt = buf[off + 5] as f32 / 255.0;
    let b0 = buf[off + 7];
    let b1 = buf[off + 8];
    let b2 = buf[off + 9];

    let mut buttons = dpad_hat_to_bits(b0 & 0x0f);
    if b0 & 0x10 != 0 { buttons |= button_bit(LogicalButton::West); }
    if b0 & 0x20 != 0 { buttons |= button_bit(LogicalButton::South); }
    if b0 & 0x40 != 0 { buttons |= button_bit(LogicalButton::East); }
    if b0 & 0x80 != 0 { buttons |= button_bit(LogicalButton::North); }
    if b1 & 0x01 != 0 { buttons |= button_bit(LogicalButton::L1); }
    if b1 & 0x02 != 0 { buttons |= button_bit(LogicalButton::R1); }
    if b1 & 0x10 != 0 { buttons |= button_bit(LogicalButton::Select); }
    if b1 & 0x20 != 0 { buttons |= button_bit(LogicalButton::Start); }
    if b1 & 0x40 != 0 { buttons |= button_bit(LogicalButton::L3); }
    if b1 & 0x80 != 0 { buttons |= button_bit(LogicalButton::R3); }
    if b2 & 0x01 != 0 { buttons |= button_bit(LogicalButton::Home); }
    if b2 & 0x02 != 0 { buttons |= button_bit(LogicalButton::TouchpadClick); }
    if b2 & 0x04 != 0 { buttons |= button_bit(LogicalButton::MicMute); }
    // DualSense Edge extra buttons (Fn-L, Fn-R, Left Paddle, Right Paddle)
    if b2 & 0x10 != 0 { buttons |= button_bit(LogicalButton::FnLeft); }
    if b2 & 0x20 != 0 { buttons |= button_bit(LogicalButton::FnRight); }
    if b2 & 0x40 != 0 { buttons |= button_bit(LogicalButton::Paddle1); }
    if b2 & 0x80 != 0 { buttons |= button_bit(LogicalButton::Paddle2); }

    let (gyro_pitch_dps, gyro_yaw_dps) = if buf.len() >= off + 21 {
        let gx = i16::from_le_bytes([buf[off + 15], buf[off + 16]]) as f32;
        let gy = i16::from_le_bytes([buf[off + 17], buf[off + 18]]) as f32;
        (gx / 16.4, -gy / 16.4)
    } else {
        (0.0, 0.0)
    };

    Some(RawControllerInput {
        buttons,
        lx,
        ly,
        rx,
        ry,
        lt,
        rt,
        gyro_pitch_dps,
        gyro_yaw_dps,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn button_swap_and_paddle_mapping_works() {
        let raw = button_bit(LogicalButton::Paddle1) | button_bit(LogicalButton::L1);
        let mapped = apply_button_remap(
            raw,
            &[
                ButtonMapping {
                    from: LogicalButton::Paddle1,
                    to: LogicalButton::South,
                },
                ButtonMapping {
                    from: LogicalButton::L1,
                    to: LogicalButton::R1,
                },
            ],
        );
        assert_ne!(mapped & button_bit(LogicalButton::South), 0);
        assert_ne!(mapped & button_bit(LogicalButton::R1), 0);
        assert_eq!(mapped & button_bit(LogicalButton::L1), 0);
        assert_eq!(mapped & button_bit(LogicalButton::Paddle1), 0);
    }

    #[test]
    fn radial_deadzone_zeros_drift_and_shapes_curve() {
        let settings = StickSettings {
            inner_deadzone: 0.10,
            outer_deadzone: 1.0,
            anti_deadzone: 0.0,
            shape: DeadzoneShape::Radial,
            curve: StickCurve::Linear,
            curve_gamma: 1.0,
            invert_y: false,
        };
        assert_eq!(apply_stick_processing(0.05, -0.05, &settings), (0.0, 0.0));
        let (x, y) = apply_stick_processing(0.55, 0.0, &settings);
        assert!((x - 0.5).abs() < 0.01);
        assert!(y.abs() < 1e-6);
    }

    #[test]
    fn ps_to_xinput_decodes_dualsense_edge_paddle_to_xbox_a() {
        let mut report = [0u8; 64];
        report[0] = 0x01;
        report[1] = 0x80;
        report[2] = 0x80;
        report[3] = 0x80;
        report[4] = 0x80;
        report[8] = 0x08; // D-pad released
        report[10] = 0x40; // DualSense Edge Left Paddle (Paddle1)
        let raw = decode_dualsense_report(&report).unwrap();

        let profile = RemapProfile::default(); // maps Paddle1 -> South (Xbox A)
        let mut st = RemapEngineState::default();
        let frame = st.process_frame(&raw, &profile, 0.004);
        match frame.report {
            VirtualOutputReport::Xbox360(x) => {
                assert_ne!(x.buttons.raw & XButtons::A, 0);
            }
            _ => panic!("expected Xbox360 output"),
        }
    }

    #[test]
    fn gyro_to_mouse_accumulates_when_activation_held() {
        let mut profile = RemapProfile::default();
        profile.gyro.mode = GyroMode::Mouse;
        profile.gyro.sensitivity = 5.0;
        profile.gyro.deadzone_deg_s = 1.0;
        profile.gyro.activation_button = Some(LogicalButton::L2Click);

        let mut st = RemapEngineState::default();
        let raw_inactive = RawControllerInput {
            gyro_yaw_dps: 40.0,
            ..Default::default()
        };
        let f1 = st.process_frame(&raw_inactive, &profile, 0.01);
        assert_eq!(f1.mouse_dx, 0);

        let raw_active = RawControllerInput {
            lt: 0.8,
            gyro_yaw_dps: 40.0,
            gyro_pitch_dps: 20.0,
            ..Default::default()
        };
        let f2 = st.process_frame(&raw_active, &profile, 0.01);
        assert!(f2.mouse_dx > 0);
        assert!(f2.mouse_dy < 0);
    }
}
