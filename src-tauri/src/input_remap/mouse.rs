//! Portable mouse helpers shared by the remap engine, macro runner, and Windows backend.
//!
//! Mouse buttons reuse the Win32 virtual-key codes (`VK_LBUTTON`..`VK_XBUTTON2`), which the
//! keyboard hook never reports, so rules can target them through the existing `KeyPattern.vk`.
//! Wheel notches have no VK; they use pseudo codes above the 8-bit VK range.

use serde::{Deserialize, Serialize};

pub const VK_LBUTTON: u16 = 0x01;
pub const VK_RBUTTON: u16 = 0x02;
pub const VK_MBUTTON: u16 = 0x04;
pub const VK_XBUTTON1: u16 = 0x05;
pub const VK_XBUTTON2: u16 = 0x06;
pub const VK_WHEEL_UP: u16 = 0x0E01;
pub const VK_WHEEL_DOWN: u16 = 0x0E02;
pub const VK_WHEEL_LEFT: u16 = 0x0E03;
pub const VK_WHEEL_RIGHT: u16 = 0x0E04;

/// One wheel notch as reported by Windows (`WHEEL_DELTA`).
pub const WHEEL_DELTA: i32 = 120;

// Win32 low-level mouse messages (kept portable so the mapping is unit-testable on any OS).
pub const WM_MOUSEMOVE: u32 = 0x0200;
pub const WM_LBUTTONDOWN: u32 = 0x0201;
pub const WM_LBUTTONUP: u32 = 0x0202;
pub const WM_RBUTTONDOWN: u32 = 0x0204;
pub const WM_RBUTTONUP: u32 = 0x0205;
pub const WM_MBUTTONDOWN: u32 = 0x0207;
pub const WM_MBUTTONUP: u32 = 0x0208;
pub const WM_MOUSEWHEEL: u32 = 0x020A;
pub const WM_XBUTTONDOWN: u32 = 0x020B;
pub const WM_XBUTTONUP: u32 = 0x020C;
pub const WM_MOUSEHWHEEL: u32 = 0x020E;

// `MOUSEINPUT::dwFlags` values for `SendInput`.
pub const MOUSEEVENTF_MOVE: u32 = 0x0001;
pub const MOUSEEVENTF_LEFTDOWN: u32 = 0x0002;
pub const MOUSEEVENTF_LEFTUP: u32 = 0x0004;
pub const MOUSEEVENTF_RIGHTDOWN: u32 = 0x0008;
pub const MOUSEEVENTF_RIGHTUP: u32 = 0x0010;
pub const MOUSEEVENTF_MIDDLEDOWN: u32 = 0x0020;
pub const MOUSEEVENTF_MIDDLEUP: u32 = 0x0040;
pub const MOUSEEVENTF_XDOWN: u32 = 0x0080;
pub const MOUSEEVENTF_XUP: u32 = 0x0100;
pub const MOUSEEVENTF_WHEEL: u32 = 0x0800;
pub const MOUSEEVENTF_HWHEEL: u32 = 0x1000;
const XBUTTON1_DATA: i32 = 0x0001;
const XBUTTON2_DATA: i32 = 0x0002;

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq, Hash)]
#[serde(rename_all = "camelCase")]
pub enum MouseButton {
    #[default]
    Left,
    Right,
    Middle,
    X1,
    X2,
}

impl MouseButton {
    pub const fn vk(self) -> u16 {
        match self {
            Self::Left => VK_LBUTTON,
            Self::Right => VK_RBUTTON,
            Self::Middle => VK_MBUTTON,
            Self::X1 => VK_XBUTTON1,
            Self::X2 => VK_XBUTTON2,
        }
    }

    pub const fn from_vk(vk: u16) -> Option<Self> {
        match vk {
            VK_LBUTTON => Some(Self::Left),
            VK_RBUTTON => Some(Self::Right),
            VK_MBUTTON => Some(Self::Middle),
            VK_XBUTTON1 => Some(Self::X1),
            VK_XBUTTON2 => Some(Self::X2),
            _ => None,
        }
    }

    /// Parses script-friendly names (`"left"`, `"x2"`, `"forward"`, ...).
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "left" | "l" | "lbutton" => Some(Self::Left),
            "right" | "r" | "rbutton" => Some(Self::Right),
            "middle" | "m" | "mbutton" | "wheel" => Some(Self::Middle),
            "x1" | "back" | "xbutton1" | "mouse4" => Some(Self::X1),
            "x2" | "forward" | "xbutton2" | "mouse5" => Some(Self::X2),
            _ => None,
        }
    }

    pub const fn name(self) -> &'static str {
        match self {
            Self::Left => "Left",
            Self::Right => "Right",
            Self::Middle => "Middle",
            Self::X1 => "X1",
            Self::X2 => "X2",
        }
    }
}

pub const fn is_mouse_button_vk(vk: u16) -> bool {
    MouseButton::from_vk(vk).is_some()
}

pub const fn is_wheel_vk(vk: u16) -> bool {
    matches!(vk, VK_WHEEL_UP | VK_WHEEL_DOWN | VK_WHEEL_LEFT | VK_WHEEL_RIGHT)
}

pub const fn is_mouse_vk(vk: u16) -> bool {
    is_mouse_button_vk(vk) || is_wheel_vk(vk)
}

/// Wheel delta and axis for a wheel pseudo-VK (`None` for anything else).
pub const fn wheel_for_vk(vk: u16) -> Option<(i32, bool)> {
    match vk {
        VK_WHEEL_UP => Some((WHEEL_DELTA, false)),
        VK_WHEEL_DOWN => Some((-WHEEL_DELTA, false)),
        VK_WHEEL_RIGHT => Some((WHEEL_DELTA, true)),
        VK_WHEEL_LEFT => Some((-WHEEL_DELTA, true)),
        _ => None,
    }
}

/// One synthetic mouse operation sent through `SendInput`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MouseOp {
    Button { button: MouseButton, down: bool },
    /// `delta` in raw wheel units (120 = one notch; positive = up / right).
    Wheel { delta: i32, horizontal: bool },
    Move { dx: i32, dy: i32 },
}

/// `MOUSEINPUT` fields `(dwFlags, mouseData, dx, dy)` for one operation.
pub fn mouse_input_fields(op: MouseOp) -> (u32, i32, i32, i32) {
    match op {
        MouseOp::Button { button, down } => {
            let (flags, data) = match (button, down) {
                (MouseButton::Left, true) => (MOUSEEVENTF_LEFTDOWN, 0),
                (MouseButton::Left, false) => (MOUSEEVENTF_LEFTUP, 0),
                (MouseButton::Right, true) => (MOUSEEVENTF_RIGHTDOWN, 0),
                (MouseButton::Right, false) => (MOUSEEVENTF_RIGHTUP, 0),
                (MouseButton::Middle, true) => (MOUSEEVENTF_MIDDLEDOWN, 0),
                (MouseButton::Middle, false) => (MOUSEEVENTF_MIDDLEUP, 0),
                (MouseButton::X1, true) => (MOUSEEVENTF_XDOWN, XBUTTON1_DATA),
                (MouseButton::X1, false) => (MOUSEEVENTF_XUP, XBUTTON1_DATA),
                (MouseButton::X2, true) => (MOUSEEVENTF_XDOWN, XBUTTON2_DATA),
                (MouseButton::X2, false) => (MOUSEEVENTF_XUP, XBUTTON2_DATA),
            };
            (flags, data, 0, 0)
        }
        MouseOp::Wheel { delta, horizontal } => (
            if horizontal { MOUSEEVENTF_HWHEEL } else { MOUSEEVENTF_WHEEL },
            delta,
            0,
            0,
        ),
        MouseOp::Move { dx, dy } => (MOUSEEVENTF_MOVE, 0, dx, dy),
    }
}

/// Where an engine key operation must be delivered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InjectTarget {
    Keyboard,
    Mouse(MouseOp),
    /// Wheel "release": a wheel notch has no up event.
    Nothing,
}

/// Routes a down/up of `vk` to the keyboard, a mouse operation, or nothing (wheel release).
pub const fn inject_target(vk: u16, down: bool) -> InjectTarget {
    if let Some(button) = MouseButton::from_vk(vk) {
        return InjectTarget::Mouse(MouseOp::Button { button, down });
    }
    if let Some((delta, horizontal)) = wheel_for_vk(vk) {
        return if down {
            InjectTarget::Mouse(MouseOp::Wheel { delta, horizontal })
        } else {
            InjectTarget::Nothing
        };
    }
    InjectTarget::Keyboard
}

/// A physical mouse event decoded from a `WH_MOUSE_LL` message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MouseHookInput {
    pub vk: u16,
    pub is_down: bool,
    /// Wheel events have no release; the backend synthesizes the up immediately.
    pub is_wheel: bool,
}

/// Decodes a low-level mouse message. Moves and unknown messages return `None`.
pub fn decode_mouse_message(msg: u32, mouse_data: u32) -> Option<MouseHookInput> {
    let button = |vk: u16, is_down: bool| {
        Some(MouseHookInput {
            vk,
            is_down,
            is_wheel: false,
        })
    };
    let high = (mouse_data >> 16) as u16;
    match msg {
        WM_LBUTTONDOWN => button(VK_LBUTTON, true),
        WM_LBUTTONUP => button(VK_LBUTTON, false),
        WM_RBUTTONDOWN => button(VK_RBUTTON, true),
        WM_RBUTTONUP => button(VK_RBUTTON, false),
        WM_MBUTTONDOWN => button(VK_MBUTTON, true),
        WM_MBUTTONUP => button(VK_MBUTTON, false),
        WM_XBUTTONDOWN | WM_XBUTTONUP => {
            let vk = match high {
                1 => VK_XBUTTON1,
                2 => VK_XBUTTON2,
                _ => return None,
            };
            button(vk, msg == WM_XBUTTONDOWN)
        }
        WM_MOUSEWHEEL | WM_MOUSEHWHEEL => {
            let delta = high as i16;
            if delta == 0 {
                return None;
            }
            let vk = match (msg == WM_MOUSEHWHEEL, delta > 0) {
                (false, true) => VK_WHEEL_UP,
                (false, false) => VK_WHEEL_DOWN,
                (true, true) => VK_WHEEL_RIGHT,
                (true, false) => VK_WHEEL_LEFT,
            };
            Some(MouseHookInput {
                vk,
                is_down: true,
                is_wheel: true,
            })
        }
        _ => None,
    }
}

/// Human-readable name for a mouse pseudo-VK.
pub fn mouse_vk_name(vk: u16) -> Option<&'static str> {
    if let Some(button) = MouseButton::from_vk(vk) {
        return Some(match button {
            MouseButton::Left => "Mouse Left",
            MouseButton::Right => "Mouse Right",
            MouseButton::Middle => "Mouse Middle",
            MouseButton::X1 => "Mouse X1 (Back)",
            MouseButton::X2 => "Mouse X2 (Forward)",
        });
    }
    match vk {
        VK_WHEEL_UP => Some("Wheel Up"),
        VK_WHEEL_DOWN => Some("Wheel Down"),
        VK_WHEEL_LEFT => Some("Wheel Left"),
        VK_WHEEL_RIGHT => Some("Wheel Right"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decodes_buttons_xbuttons_and_wheel() {
        assert_eq!(
            decode_mouse_message(WM_LBUTTONDOWN, 0),
            Some(MouseHookInput { vk: VK_LBUTTON, is_down: true, is_wheel: false })
        );
        assert_eq!(
            decode_mouse_message(WM_XBUTTONUP, 2 << 16),
            Some(MouseHookInput { vk: VK_XBUTTON2, is_down: false, is_wheel: false })
        );
        assert_eq!(decode_mouse_message(WM_XBUTTONDOWN, 3 << 16), None);
        let up = decode_mouse_message(WM_MOUSEWHEEL, (120u32) << 16).unwrap();
        assert_eq!((up.vk, up.is_wheel), (VK_WHEEL_UP, true));
        let down = decode_mouse_message(WM_MOUSEWHEEL, ((-120i16) as u16 as u32) << 16).unwrap();
        assert_eq!(down.vk, VK_WHEEL_DOWN);
        let left = decode_mouse_message(WM_MOUSEHWHEEL, ((-30i16) as u16 as u32) << 16).unwrap();
        assert_eq!(left.vk, VK_WHEEL_LEFT);
        assert_eq!(decode_mouse_message(WM_MOUSEMOVE, 0), None);
    }

    #[test]
    fn maps_ops_to_sendinput_fields() {
        assert_eq!(
            mouse_input_fields(MouseOp::Button { button: MouseButton::X1, down: true }),
            (MOUSEEVENTF_XDOWN, 1, 0, 0)
        );
        assert_eq!(
            mouse_input_fields(MouseOp::Button { button: MouseButton::Left, down: false }),
            (MOUSEEVENTF_LEFTUP, 0, 0, 0)
        );
        assert_eq!(
            mouse_input_fields(MouseOp::Wheel { delta: -240, horizontal: false }),
            (MOUSEEVENTF_WHEEL, -240, 0, 0)
        );
        assert_eq!(
            mouse_input_fields(MouseOp::Move { dx: 5, dy: -3 }),
            (MOUSEEVENTF_MOVE, 0, 5, -3)
        );
    }

    #[test]
    fn routes_pseudo_vks_to_mouse_or_keyboard() {
        assert_eq!(inject_target(0x41, true), InjectTarget::Keyboard);
        assert_eq!(
            inject_target(VK_XBUTTON2, false),
            InjectTarget::Mouse(MouseOp::Button { button: MouseButton::X2, down: false })
        );
        assert_eq!(
            inject_target(VK_WHEEL_DOWN, true),
            InjectTarget::Mouse(MouseOp::Wheel { delta: -120, horizontal: false })
        );
        assert_eq!(inject_target(VK_WHEEL_DOWN, false), InjectTarget::Nothing);
        assert_eq!(MouseButton::parse("Forward"), Some(MouseButton::X2));
        assert_eq!(MouseButton::parse("nope"), None);
    }
}
