//! One HID++ conversation at a time across the whole process.
//!
//! The battery poller and the mouse settings module both talk to the same Logitech receiver from
//! different threads. HID++ root `getFeature` replies do not echo the feature id, so a reply read by
//! the wrong thread gave it another feature's index; a later "read" (function 1) then hit
//! CHANGE_HOST and moved the mouse to host 1. Holding this lock from write to reply rules that out.

use std::sync::{Mutex, MutexGuard};

static HIDPP_IO: Mutex<()> = Mutex::new(());

/// Hold for the whole request: drain, write and the reply wait.
pub fn lock() -> MutexGuard<'static, ()> {
    HIDPP_IO.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}
