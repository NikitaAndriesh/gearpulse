//! Optional Windows horizontal-wheel binding. Never perform COM work in a mouse callback.
use std::{
    cell::OnceCell,
    ptr,
    sync::{
        atomic::{AtomicBool, Ordering},
        mpsc, Arc,
    },
    thread,
};
use windows_sys::Win32::{System::Threading::GetCurrentThreadId, UI::WindowsAndMessaging::*};

use super::{com, with_com};

#[derive(Default)]
struct Wheel {
    remainder: i32,
    reverse: bool,
}

impl Wheel {
    fn steps(&mut self, delta: i16, reverse: bool) -> i32 {
        if self.reverse != reverse {
            self.remainder = 0;
            self.reverse = reverse;
        }
        // Windows reports horizontal movement, not louder/quieter. Map the
        // thumb wheel independently of the mouse's firmware scroll setting.
        self.remainder += if reverse {
            i32::from(delta)
        } else {
            -i32::from(delta)
        };
        let steps = self.remainder / 120;
        self.remainder %= 120;
        steps
    }
}

/// Media volume keys move the level by Windows' own 2% step and show the system volume flyout.
fn press_volume_keys(steps: i32) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
    let vk = if steps > 0 { VK_VOLUME_UP } else { VK_VOLUME_DOWN };
    let key = |flags| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: vk, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 },
        },
    };
    let inputs: Vec<INPUT> = (0..steps.unsigned_abs().min(25))
        .flat_map(|_| [key(0), key(KEYEVENTF_KEYUP)])
        .collect();
    let sent = unsafe {
        SendInput(inputs.len() as u32, inputs.as_ptr(), std::mem::size_of::<INPUT>() as i32)
    };
    sent as usize == inputs.len()
}

fn adjust(steps: i32) -> Result<f32, String> {
    if press_volume_keys(steps) {
        // The shell applies media keys asynchronously; give it a moment before reading back.
        thread::sleep(std::time::Duration::from_millis(60));
        return with_com(|enumerator| {
            com::default_device(enumerator, com::E_RENDER, com::E_CONSOLE)
                .and_then(|device| com::endpoint_volume(&device))
                .and_then(|volume| com::endpoint_state(&volume))
                .map(|(level, _)| level)
                .ok_or_else(|| "Could not read back output volume".to_string())
        });
    }
    // SendInput can be blocked (e.g. UIPI over an elevated window): fall back to a direct write.
    with_com(|enumerator| {
        let volume = com::default_device(enumerator, com::E_RENDER, com::E_CONSOLE)
            .and_then(|device| com::endpoint_volume(&device))
            .ok_or("No default output volume control")?;
        let (level, _) = com::endpoint_state(&volume).ok_or("Could not read output volume")?;
        // Preserve mute. The shared WASAPI writer clamps the scalar to 0..=1.
        com::set_endpoint_state(&volume, Some(level + steps as f32 * 0.02), None)?;
        com::endpoint_state(&volume)
            .map(|(level, _)| level)
            .ok_or_else(|| "Could not read back output volume".to_string())
    })
}

thread_local! {
    static DELTAS: OnceCell<mpsc::Sender<i16>> = const { OnceCell::new() };
}

unsafe extern "system" fn on_mouse(code: i32, message: usize, data: isize) -> isize {
    if code == HC_ACTION as i32 && message == WM_MOUSEHWHEEL as usize && data != 0 {
        // WH_MOUSE_LL supplies an MSLLHOOKSTRUCT valid only during this call.
        let delta = unsafe { (*(data as *const MSLLHOOKSTRUCT)).mouseData >> 16 } as i16;
        if delta != 0 && DELTAS.with(|tx| tx.get().is_some_and(|tx| tx.send(delta).is_ok())) {
            return 1;
        }
    }
    unsafe { CallNextHookEx(ptr::null_mut(), code, message, data) }
}

pub(crate) struct Binding {
    reverse: Arc<AtomicBool>,
    thread_id: u32,
    listener: Option<thread::JoinHandle<()>>,
    audio: Option<thread::JoinHandle<()>>,
}

impl Binding {
    pub(crate) fn set_reverse(&self, reverse: bool) {
        self.reverse.store(reverse, Ordering::Relaxed);
    }

    pub(crate) fn start(
        reverse: bool,
        on_level: impl Fn(f32) + Send + 'static,
    ) -> Result<Self, String> {
        let reverse = Arc::new(AtomicBool::new(reverse));
        let direction = Arc::clone(&reverse);
        let (tx, rx) = mpsc::channel();
        let (ready, started) = mpsc::sync_channel(1);
        let audio = thread::Builder::new()
            .name("wheel-audio".into())
            .spawn(move || {
                let mut wheel = Wheel::default();
                for delta in rx {
                    let steps = wheel.steps(delta, direction.load(Ordering::Relaxed));
                    if steps != 0 {
                        match adjust(steps) {
                            Ok(level) => on_level(level),
                            Err(error) => eprintln!("Wheel volume failed: {error}"),
                        }
                    }
                }
            })
            .map_err(|err| err.to_string())?;
        let listener = thread::Builder::new()
            .name("wheel-input".into())
            .spawn(move || {
                DELTAS.with(|cell| {
                    let _ = cell.set(tx);
                });
                // The installing thread owns the hook and its message queue until WM_QUIT.
                unsafe {
                    let mut msg = MSG::default();
                    PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), ptr::null_mut(), 0);
                    if hook.is_null() {
                        let _ = ready.send(Err(std::io::Error::last_os_error().to_string()));
                        return;
                    }
                    if ready.send(Ok(GetCurrentThreadId())).is_ok() {
                        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {}
                    }
                    UnhookWindowsHookEx(hook);
                }
            })
            .map_err(|err| err.to_string())?;
        let thread_id = started.recv().map_err(|err| err.to_string())??;
        Ok(Self {
            reverse,
            thread_id,
            listener: Some(listener),
            audio: Some(audio),
        })
    }
}

impl Drop for Binding {
    fn drop(&mut self) {
        if unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) } != 0 {
            for worker in [self.listener.take(), self.audio.take()]
                .into_iter()
                .flatten()
            {
                let _ = worker.join();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn horizontal_wheel_accumulates_signed_partial_and_multiple_detents() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.steps(60, false), 0);
        assert_eq!(wheel.steps(60, false), -1);
        assert_eq!(wheel.steps(-240, false), 2);
        assert_eq!(wheel.steps(-40, false), 0);
        assert_eq!(wheel.steps(40, false), 0);
        assert_eq!(wheel.steps(120, false), -1);
    }

    #[test]
    fn switching_direction_clears_partial_motion() {
        let mut wheel = Wheel::default();
        assert_eq!(wheel.steps(-90, false), 0);
        assert_eq!(wheel.steps(60, true), 0);
        assert_eq!(wheel.steps(60, true), 1);
        assert_eq!(wheel.steps(-120, true), -1);
        assert_eq!(wheel.steps(-120, false), 1);
    }
}
