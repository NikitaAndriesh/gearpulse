//! Native Windows global hotkeys through `user32.dll`.
//!
//! The hub needs a handful of system-wide shortcuts (cycle the headset equalizer, toggle
//! the microphone) that keep working while the window is hidden. Windows
//! delivers `RegisterHotKey` events as `WM_HOTKEY` thread messages, so the module owns one
//! dedicated thread with its own message queue: registration, dispatch and cleanup all happen
//! there, and [`HotkeyManager::stop`] ends it with `PostThreadMessageW(WM_QUIT)` and joins it.
//! No third-party crate is involved.

use std::sync::{Mutex, MutexGuard};

/// Serialises the tests that touch real system-wide shortcuts, so a test never sees another
/// test's registrations as "taken by another application".
#[cfg(test)]
static TEST_LOCK: Mutex<()> = Mutex::new(());

/// A system-wide shortcut the hub reacts to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HotkeyAction {
    // No mouse host-switch shortcut: Ctrl+Alt+digit is AltGr+digit on many layouts, so typing
    // silently moved the mouse to another computer. Host switching is a confirmed click only.
    /// Step to the next equalizer preset on the active headset (`Ctrl+Alt+E`).
    CycleHeadsetEq,
    /// Toggle the headset microphone mute state (`Ctrl+Alt+M`).
    ToggleMicMute,
}

impl HotkeyAction {
    /// The fixed `RegisterHotKey` identifier that carries this action in a `WM_HOTKEY` message.
    pub fn hotkey_id(self) -> Option<i32> {
        match self {
            Self::CycleHeadsetEq => Some(4),
            Self::ToggleMicMute => Some(5),
        }
    }

    /// The action a `WM_HOTKEY` with the given identifier stands for; `None` for foreign ids.
    pub fn from_hotkey_id(id: i32) -> Option<Self> {
        match id {
            4 => Some(Self::CycleHeadsetEq),
            5 => Some(Self::ToggleMicMute),
            _ => None,
        }
    }
}

/// Owns the global hotkey thread for the lifetime of the application.
///
/// Starting is explicit: [`HotkeyManager::new`] only allocates the handle, and
/// [`HotkeyManager::start`] spawns the thread and registers the shortcuts. Dropping the manager
/// stops the thread, so shortcuts never outlive the value that created them.
pub struct HotkeyManager {
    worker: Mutex<Option<imp::Worker>>,
}

impl HotkeyManager {
    /// Creates a manager that is not listening yet.
    pub fn new() -> Self {
        Self {
            worker: Mutex::new(None),
        }
    }

    /// Registers the shortcuts and calls `on_action` from the hotkey thread for each key press.
    ///
    /// A shortcut another application already owns is skipped (and reported on stderr) while the
    /// rest stay active; the call fails only when no shortcut could be registered at all, or when
    /// the manager is already running.
    pub fn start<F>(&self, on_action: F) -> Result<(), String>
    where
        F: Fn(HotkeyAction) + Send + Sync + 'static,
    {
        let mut worker = lock(&self.worker);
        if worker.is_some() {
            return Err("Global hotkeys are already running.".to_owned());
        }
        *worker = Some(imp::Worker::spawn(on_action)?);
        Ok(())
    }

    /// Stops the hotkey thread, unregisters every shortcut and waits for the thread to exit.
    ///
    /// Calling it when nothing is running is a no-op, so shutdown paths can call it
    /// unconditionally.
    pub fn stop(&self) {
        // Take the worker out under the lock, then join without holding it: the message thread
        // must never wait for a lock the stopping thread still owns.
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker {
            worker.stop();
        }
    }

    /// Reports whether a hotkey thread is currently running.
    ///
    /// On platforms other than Windows the manager tracks the started state but never delivers
    /// an action.
    pub fn is_enabled(&self) -> bool {
        lock(&self.worker).is_some()
    }
}

impl Default for HotkeyManager {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for HotkeyManager {
    fn drop(&mut self) {
        let worker = lock(&self.worker).take();
        if let Some(worker) = worker {
            worker.stop();
        }
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    // A panic in a callback must not brick the manager for the rest of the session.
    mutex
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[cfg(windows)]
mod imp {
    use std::{
        ffi::c_void,
        mem::zeroed,
        panic::{self, AssertUnwindSafe},
        ptr,
        sync::{mpsc, Arc},
        thread::{self, JoinHandle},
    };

    use super::HotkeyAction;

    type Bool = i32;
    type Hwnd = *mut c_void;
    type Uint = u32;
    type Wparam = usize;
    type Lparam = isize;
    type Long = u32;

    const MOD_ALT: Uint = 0x0001;
    const MOD_CONTROL: Uint = 0x0002;
    const MOD_NOREPEAT: Uint = 0x4000;
    /// Every shortcut shares the same chords: `Ctrl+Alt`, one event per key press.
    const MODIFIERS: Uint = MOD_CONTROL | MOD_ALT | MOD_NOREPEAT;

    /// `WM_HOTKEY`: a registered shortcut fired.
    const WM_HOTKEY: Uint = 0x0312;
    /// `WM_QUIT`: the stop request posted to the hotkey thread.
    const WM_QUIT: Uint = 0x0012;
    const PM_NOREMOVE: Uint = 0x0000;

    #[allow(dead_code)]
    #[repr(C)]
    struct Point {
        x: i32,
        y: i32,
    }

    /// `MSG` from `winuser.h`.
    ///
    /// Only `message` and `w_param` are read, but every field of the native layout is present so
    /// `GetMessageW` can never write past the buffer.
    #[allow(dead_code)]
    #[repr(C)]
    struct Msg {
        hwnd: Hwnd,
        message: Uint,
        w_param: Wparam,
        l_param: Lparam,
        time: u32,
        point: Point,
        private: u32,
    }

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterHotKey(hwnd: Hwnd, id: i32, modifiers: Uint, virtual_key: Uint) -> Bool;
        fn UnregisterHotKey(hwnd: Hwnd, id: i32) -> Bool;
        fn GetMessageW(msg: *mut Msg, hwnd: Hwnd, filter_min: Uint, filter_max: Uint) -> Bool;
        fn PeekMessageW(
            msg: *mut Msg,
            hwnd: Hwnd,
            filter_min: Uint,
            filter_max: Uint,
            remove: Uint,
        ) -> Bool;
        fn PostThreadMessageW(thread_id: u32, msg: Uint, w_param: Wparam, l_param: Lparam) -> Bool;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentThreadId() -> u32;
        fn GetLastError() -> Long;
    }

    /// One `RegisterHotKey` binding: the message id, its virtual-key code and a readable label.
    struct Binding {
        id: i32,
        virtual_key: Uint,
        label: &'static str,
    }

    /// `Ctrl+Alt+E` cycles the equalizer presets and `Ctrl+Alt+M` toggles the microphone.
    const BINDINGS: [Binding; 2] = [
        Binding {
            id: 4,
            virtual_key: 0x45,
            label: "Ctrl+Alt+E",
        },
        Binding {
            id: 5,
            virtual_key: 0x4D,
            label: "Ctrl+Alt+M",
        },
    ];

    fn label_for(id: i32) -> &'static str {
        BINDINGS
            .iter()
            .find(|binding| binding.id == id)
            .map_or("unknown shortcut", |binding| binding.label)
    }

    /// What the thread managed to register before it started listening.
    struct Registration {
        thread_id: u32,
        registered: Vec<i32>,
        failures: Vec<(i32, Long)>,
    }

    /// Handle to the running hotkey thread.
    pub(super) struct Worker {
        thread_id: u32,
        handle: JoinHandle<()>,
    }

    impl Worker {
        pub(super) fn spawn<F>(on_action: F) -> Result<Self, String>
        where
            F: Fn(HotkeyAction) + Send + Sync + 'static,
        {
            let on_action = Arc::new(on_action);
            let (ready_tx, ready_rx) = mpsc::sync_channel(1);
            let handle = thread::Builder::new()
                .name("mouse-head-hotkeys".to_owned())
                .spawn(move || message_loop(on_action.as_ref(), ready_tx))
                .map_err(|error| format!("Could not start the global hotkey thread: {error}"))?;
            match ready_rx.recv() {
                Ok(Ok(registration)) => {
                    for (id, error) in &registration.failures {
                        eprintln!(
                            "Global shortcut {} ({id}) is unavailable (Win32 error 0x{error:08X}); \
                             another application probably owns it.",
                            label_for(*id)
                        );
                    }
                    Ok(Self {
                        thread_id: registration.thread_id,
                        handle,
                    })
                }
                Ok(Err(error)) => {
                    // The thread is already returning; collect it so nothing outlives the error.
                    let _ = handle.join();
                    Err(error)
                }
                Err(_) => {
                    let _ = handle.join();
                    Err(
                        "The global hotkey thread stopped before reporting its shortcuts."
                            .to_owned(),
                    )
                }
            }
        }

        pub(super) fn stop(self) {
            // The worker creates its message queue before reporting readiness, so this post is
            // guaranteed to land there. `WM_QUIT` makes `GetMessageW` return 0, the worker
            // unregisters every shortcut, and the join below returns once it has exited.
            let posted = unsafe { PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0) };
            if posted == 0 {
                eprintln!(
                    "Could not ask the global hotkey thread to stop (Win32 error 0x{:08X}).",
                    unsafe { GetLastError() }
                );
            }
            if self.handle.join().is_err() {
                eprintln!(
                    "The global hotkey thread panicked; Windows releases a thread's shortcuts \
                     when it exits."
                );
            }
        }
    }

    /// Registers the shortcuts, reports the outcome through `ready`, then dispatches until quit.
    fn message_loop<F>(on_action: &F, ready: mpsc::SyncSender<Result<Registration, String>>)
    where
        F: Fn(HotkeyAction) + ?Sized,
    {
        // `GetMessageW` would create the queue lazily; create it now so a stop request posted
        // immediately after `start` returns cannot fail with "invalid thread id".
        let mut msg: Msg = unsafe { zeroed() };
        unsafe {
            PeekMessageW(&mut msg, ptr::null_mut(), 0, 0, PM_NOREMOVE);
        }

        let mut registration = Registration {
            thread_id: unsafe { GetCurrentThreadId() },
            registered: Vec::new(),
            failures: Vec::new(),
        };
        for binding in &BINDINGS {
            let registered = unsafe {
                RegisterHotKey(ptr::null_mut(), binding.id, MODIFIERS, binding.virtual_key)
            };
            if registered == 0 {
                registration
                    .failures
                    .push((binding.id, unsafe { GetLastError() }));
            } else {
                registration.registered.push(binding.id);
            }
        }

        if registration.registered.is_empty() {
            let taken = registration
                .failures
                .iter()
                .map(|(id, error)| format!("{} (Win32 error 0x{error:08X})", label_for(*id)))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = ready.send(Err(format!(
                "No global shortcut could be registered; another application owns all of them: \
                 {taken}."
            )));
            return;
        }

        let registered = registration.registered.clone();
        if ready.send(Ok(registration)).is_err() {
            // The caller gave up before the thread was ready; leave nothing behind.
            unregister(&registered);
            return;
        }

        loop {
            let result = unsafe { GetMessageW(&mut msg, ptr::null_mut(), 0, 0) };
            if result == -1 {
                eprintln!(
                    "The global hotkey message loop failed (Win32 error 0x{:08X}).",
                    unsafe { GetLastError() }
                );
                break;
            }
            if result == 0 {
                // WM_QUIT from `Worker::stop`.
                break;
            }
            if msg.message != WM_HOTKEY {
                continue;
            }
            let Some(action) = HotkeyAction::from_hotkey_id(msg.w_param as i32) else {
                continue;
            };
            // A misbehaving callback must not take the whole shortcut service down with it.
            if panic::catch_unwind(AssertUnwindSafe(|| on_action(action))).is_err() {
                eprintln!("A global shortcut callback panicked for {action:?}.");
            }
        }

        unregister(&registered);
    }

    fn unregister(ids: &[i32]) {
        for id in ids {
            unsafe {
                UnregisterHotKey(ptr::null_mut(), *id);
            }
        }
    }

    #[cfg(test)]
    mod tests {
        use std::{
            sync::{mpsc, Arc, Mutex},
            thread,
        };

        use super::{message_loop, HotkeyAction, Msg, BINDINGS, MODIFIERS, WM_HOTKEY, WM_QUIT};

        #[test]
        fn bindings_cover_every_documented_shortcut() {
            let expected = [
                (4, 0x45, HotkeyAction::CycleHeadsetEq, "Ctrl+Alt+E"),
                (5, 0x4D, HotkeyAction::ToggleMicMute, "Ctrl+Alt+M"),
            ];
            assert_eq!(BINDINGS.len(), expected.len());
            for (binding, (id, virtual_key, action, label)) in BINDINGS.iter().zip(expected) {
                assert_eq!(binding.id, id);
                assert_eq!(binding.virtual_key, virtual_key);
                assert_eq!(binding.label, label);
                // The id in the table and the enum mapping must agree in both directions.
                assert_eq!(HotkeyAction::from_hotkey_id(id), Some(action));
                assert_eq!(action.hotkey_id(), Some(id));
            }
        }

        #[test]
        fn bindings_share_control_alt_and_no_repeat() {
            assert_eq!(MODIFIERS, 0x4003);
        }

        #[test]
        fn message_structure_has_the_native_size() {
            // 8 (hwnd) + 4 (message) + 4 (padding) + 8 (wParam) + 8 (lParam) + 4 (time)
            // + 8 (point) + 4 (private) + 4 (tail padding) on 64-bit Windows.
            let expected = if cfg!(target_pointer_width = "64") {
                48
            } else {
                32
            };
            assert_eq!(std::mem::size_of::<Msg>(), expected);
        }

        #[test]
        fn message_loop_dispatches_hotkeys_until_quit() {
            let _guard = super::super::TEST_LOCK
                .lock()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            let seen = Arc::new(Mutex::new(Vec::new()));
            let sink = Arc::clone(&seen);
            let on_action = move |action| sink.lock().expect("action log").push(action);
            let (ready_tx, ready_rx) = mpsc::sync_channel(1);
            let handle = thread::spawn(move || message_loop(&on_action, ready_tx));

            let registration = match ready_rx.recv() {
                Ok(Ok(registration)) => registration,
                Ok(Err(error)) => {
                    handle.join().expect("idle thread exits");
                    // Another application owns every chord; dispatch cannot be exercised here.
                    eprintln!("skipping the dispatch test: {error}");
                    return;
                }
                Err(_) => {
                    handle.join().expect("idle thread exits");
                    panic!("the hotkey thread died before reporting");
                }
            };

            // Posting the messages is exactly what Windows does for a real key press.
            unsafe {
                super::PostThreadMessageW(registration.thread_id, WM_HOTKEY, 4, 0);
                super::PostThreadMessageW(registration.thread_id, WM_HOTKEY, 5, 0);
                // The removed Ctrl+Alt+1 host-switch id must do nothing now.
                super::PostThreadMessageW(registration.thread_id, WM_HOTKEY, 1, 0);
                // An unregistered id must be ignored rather than crash the loop.
                super::PostThreadMessageW(registration.thread_id, WM_HOTKEY, 99, 0);
                super::PostThreadMessageW(registration.thread_id, WM_QUIT, 0, 0);
            }
            handle.join().expect("the loop ends on WM_QUIT");

            assert_eq!(
                *seen.lock().expect("action log"),
                vec![HotkeyAction::CycleHeadsetEq, HotkeyAction::ToggleMicMute]
            );
        }
    }
}

/// Other platforms have no equivalent of `RegisterHotKey`; the manager still tracks the started
/// state so callers can share one code path, but no action is ever delivered.
#[cfg(not(windows))]
mod imp {
    use super::HotkeyAction;

    pub(super) struct Worker;

    impl Worker {
        pub(super) fn spawn<F>(_on_action: F) -> Result<Self, String>
        where
            F: Fn(HotkeyAction) + Send + Sync + 'static,
        {
            Ok(Self)
        }

        pub(super) fn stop(self) {}
    }
}

#[cfg(test)]
mod tests {
    use std::sync::MutexGuard;

    use super::{HotkeyAction, HotkeyManager, TEST_LOCK};

    fn hotkey_guard() -> MutexGuard<'static, ()> {
        TEST_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    #[test]
    fn hotkey_ids_round_trip_through_actions() {
        let actions = [
            HotkeyAction::CycleHeadsetEq,
            HotkeyAction::ToggleMicMute,
        ];
        let ids: Vec<i32> = actions
            .iter()
            .map(|action| action.hotkey_id().expect("mapped action"))
            .collect();
        assert_eq!(ids, vec![4, 5]);
        for (id, action) in ids.iter().zip(actions) {
            assert_eq!(HotkeyAction::from_hotkey_id(*id), Some(action));
        }
    }

    #[test]
    fn unknown_ids_and_hosts_have_no_binding() {
        // 1..3 were the removed Ctrl+Alt+1/2/3 mouse host switches.
        for id in [-1, 0, 1, 2, 3, 6, 7, i32::MAX] {
            assert_eq!(HotkeyAction::from_hotkey_id(id), None);
        }
    }

    #[test]
    fn a_new_manager_is_idle() {
        let _guard = hotkey_guard();
        let manager = HotkeyManager::new();
        assert!(!manager.is_enabled());
        // Stopping something that never started is harmless.
        manager.stop();
        assert!(!manager.is_enabled());
    }

    #[test]
    fn start_then_stop_runs_and_ends_the_worker() {
        let _guard = hotkey_guard();
        let manager = HotkeyManager::new();
        let running = manager.start(|_action| {});
        if let Err(error) = &running {
            // Every chord may be taken on a developer machine; the manager must stay idle then.
            eprintln!("skipping the lifecycle test: {error}");
            assert!(!manager.is_enabled());
            manager.stop();
            return;
        }
        assert!(manager.is_enabled());
        manager.stop();
        assert!(!manager.is_enabled());
        // A second stop is a no-op, and the manager can be started again afterwards.
        manager.stop();
        assert!(!manager.is_enabled());
        assert!(manager.start(|_action| {}).is_ok());
        assert!(manager.is_enabled());
        manager.stop();
        assert!(!manager.is_enabled());
    }

    #[test]
    fn a_running_manager_refuses_a_second_start() {
        let _guard = hotkey_guard();
        let manager = HotkeyManager::new();
        if manager.start(|_action| {}).is_err() {
            assert!(!manager.is_enabled());
            return;
        }
        let second = manager.start(|_action| {});
        assert!(
            second.is_err(),
            "a second start must not spawn a second thread"
        );
        assert!(manager.is_enabled());
        manager.stop();
    }

    #[test]
    fn dropping_the_manager_stops_the_worker() {
        let _guard = hotkey_guard();
        let manager = HotkeyManager::new();
        let started = manager.start(|_action| {}).is_ok();
        drop(manager);
        // The manager is gone; a fresh one can take the shortcuts over right away, which means
        // the dropped thread released them and joined instead of leaking in the background.
        let replacement = HotkeyManager::new();
        if started {
            assert!(replacement.start(|_action| {}).is_ok());
            replacement.stop();
        }
        assert!(!replacement.is_enabled());
    }
}
