//! HidHide IOCTL control with persistent change journal and guaranteed revert.
//!
//! HidHide stores its allow-list (DOS device paths), device blacklist (PnP
//! instance IDs), and active flag persistently inside the kernel driver.
//! GearPulse strictly records every change it makes in `hidhide_journal.json`
//! BEFORE issuing HidHide write IOCTLs, and reverts ONLY its own entries when
//! disabled, reset, or when the application exits.

use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{self, Write},
    path::{Path, PathBuf},
};

pub const HIDHIDE_JOURNAL_FILE: &str = "hidhide_journal.json";

pub const IOCTL_GET_WHITELIST: u32 = 0x8001_6000;
pub const IOCTL_SET_WHITELIST: u32 = 0x8001_6004;
pub const IOCTL_GET_BLACKLIST: u32 = 0x8001_6008;
pub const IOCTL_SET_BLACKLIST: u32 = 0x8001_600C;
pub const IOCTL_GET_ACTIVE: u32 = 0x8001_6010;
pub const IOCTL_SET_ACTIVE: u32 = 0x8001_6014;

/// Recorded delta applied by GearPulse to HidHide so revert touches nothing else.
#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(default, rename_all = "camelCase")]
pub struct HidHideJournal {
    pub version: u32,
    pub added_whitelist_paths: Vec<String>,
    pub added_blacklist_instances: Vec<String>,
    /// Prior `active` flag before GearPulse enabled cloaking.
    /// `Some(false)` means GearPulse turned `active` on and must turn it back off on revert.
    pub previous_active_state: Option<bool>,
    pub applied_at_ms: i64,
}

impl HidHideJournal {
    pub fn is_empty(&self) -> bool {
        self.added_whitelist_paths.is_empty()
            && self.added_blacklist_instances.is_empty()
            && self.previous_active_state != Some(false)
    }
}

/// Result of reverting GearPulse's recorded HidHide modifications.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub enum RevertOutcome {
    NothingToRevert,
    Reverted {
        removed_whitelist_count: usize,
        removed_blacklist_count: usize,
        restored_active: Option<bool>,
    },
}

/// Abstract HidHide driver interface so journal + revert logic can be unit-tested.
pub trait HidHideBackend {
    fn get_whitelist(&self) -> Result<Vec<String>, String>;
    fn set_whitelist(&self, paths: &[String]) -> Result<(), String>;
    fn get_blacklist(&self) -> Result<Vec<String>, String>;
    fn set_blacklist(&self, instances: &[String]) -> Result<(), String>;
    fn get_active(&self) -> Result<bool, String>;
    fn set_active(&self, active: bool) -> Result<(), String>;
}

/// Encodes a slice of strings into Windows `REG_MULTI_SZ` UTF-16LE words
/// (each string NUL-terminated, followed by a trailing NUL).
pub fn encode_multi_sz(entries: &[String]) -> Vec<u16> {
    let mut out = Vec::new();
    for entry in entries {
        let trimmed = entry.trim();
        if trimmed.is_empty() {
            continue;
        }
        out.extend(trimmed.encode_utf16());
        out.push(0);
    }
    if out.is_empty() {
        out.push(0);
    }
    out.push(0);
    out
}

/// Decodes a Windows `REG_MULTI_SZ` UTF-16LE buffer into a list of non-empty strings.
pub fn decode_multi_sz(words: &[u16]) -> Vec<String> {
    let mut result = Vec::new();
    let mut start = 0;
    while start < words.len() {
        let end = words[start..]
            .iter()
            .position(|&c| c == 0)
            .map(|rel| start + rel)
            .unwrap_or(words.len());
        if end == start {
            break;
        }
        let s = String::from_utf16_lossy(&words[start..end]);
        if !s.is_empty() {
            result.push(s);
        }
        start = end + 1;
    }
    result
}

/// Normalizes a PnP Device Instance ID for HidHide blacklist matching.
pub fn normalize_instance_id(raw: &str) -> String {
    let trimmed = raw.trim();
    let stripped = trimmed
        .strip_prefix(r"\\?\")
        .or_else(|| trimmed.strip_prefix(r"\??\"))
        .unwrap_or(trimmed);
    stripped.to_uppercase()
}

/// Replaces a drive letter prefix (`C:`) with its NT DOS device target (`\Device\HarddiskVolume3`).
pub(crate) fn replace_drive_prefix_with_device(
    win32_path: &str,
    drive_prefix: &str,
    dos_device: &str,
) -> Result<String, String> {
    let clean = win32_path.strip_prefix(r"\\?\").unwrap_or(win32_path);
    if clean.len() < drive_prefix.len()
        || !clean[..drive_prefix.len()].eq_ignore_ascii_case(drive_prefix)
    {
        return Err(format!(
            "Path '{clean}' does not begin with drive '{drive_prefix}'"
        ));
    }
    let rest = &clean[drive_prefix.len()..];
    let dev = dos_device.trim_end_matches('\\');
    if rest.starts_with('\\') {
        Ok(format!("{dev}{rest}"))
    } else {
        Ok(format!(r"{dev}\{rest}"))
    }
}

pub fn journal_file_path(app_data_dir: &Path) -> PathBuf {
    app_data_dir.join(HIDHIDE_JOURNAL_FILE)
}

pub fn load_journal(journal_path: &Path) -> Result<Option<HidHideJournal>, String> {
    match fs::read(journal_path) {
        Ok(bytes) => {
            let parsed: HidHideJournal = serde_json::from_slice(&bytes).map_err(|e| {
                format!("Invalid HidHide journal {}: {e}", journal_path.display())
            })?;
            Ok(Some(parsed))
        }
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(None),
        Err(err) => Err(format!(
            "Could not read HidHide journal {}: {err}",
            journal_path.display()
        )),
    }
}

fn save_journal_atomic(journal_path: &Path, journal: &HidHideJournal) -> Result<(), String> {
    if let Some(parent) = journal_path.parent() {
        fs::create_dir_all(parent)
            .map_err(|e| format!("Could not create directory {}: {e}", parent.display()))?;
    }
    let bytes = serde_json::to_vec_pretty(journal).map_err(|e| e.to_string())?;
    let tmp = journal_path.with_extension("json.tmp");
    let mut file = File::create(&tmp)
        .map_err(|e| format!("Could not write temporary journal {}: {e}", tmp.display()))?;
    file.write_all(&bytes)
        .map_err(|e| format!("Could not write temporary journal {}: {e}", tmp.display()))?;
    file.sync_all()
        .map_err(|e| format!("Could not flush temporary journal {}: {e}", tmp.display()))?;
    drop(file);
    fs::rename(&tmp, journal_path)
        .map_err(|e| format!("Could not commit journal {}: {e}", journal_path.display()))?;
    Ok(())
}

pub fn delete_journal_file(journal_path: &Path) -> Result<(), String> {
    match fs::remove_file(journal_path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!(
            "Could not remove HidHide journal {}: {err}",
            journal_path.display()
        )),
    }
}

fn contains_ci(list: &[String], candidate: &str) -> bool {
    list.iter().any(|item| item.eq_ignore_ascii_case(candidate))
}

fn push_unique_ci(list: &mut Vec<String>, value: String) {
    if !contains_ci(list, &value) {
        list.push(value);
    }
}

/// Applies HidHide cloaking for ONLY `target_instances` and allow-lists ONLY
/// `exe_dos_path`, recording every delta in `journal_path` BEFORE writing to HidHide.
pub fn apply_cloaking<B: HidHideBackend>(
    backend: &B,
    journal_path: &Path,
    exe_dos_path: &str,
    target_instances: &[String],
    now_ms: i64,
) -> Result<HidHideJournal, String> {
    let normalized_targets: Vec<String> = target_instances
        .iter()
        .map(|s| normalize_instance_id(s))
        .filter(|s| !s.is_empty())
        .collect();
    if normalized_targets.is_empty() {
        return Ok(load_journal(journal_path)?.unwrap_or_default());
    }

    let mut journal = load_journal(journal_path)?.unwrap_or(HidHideJournal {
        version: 1,
        ..Default::default()
    });
    if journal.version == 0 {
        journal.version = 1;
    }

    let orig_whitelist = backend.get_whitelist()?;
    let orig_blacklist = backend.get_blacklist()?;
    let orig_active = backend.get_active()?;

    let mut next_whitelist = orig_whitelist.clone();
    let add_whitelist = !contains_ci(&orig_whitelist, exe_dos_path);
    if add_whitelist {
        next_whitelist.push(exe_dos_path.to_string());
        push_unique_ci(&mut journal.added_whitelist_paths, exe_dos_path.to_string());
    }

    let mut next_blacklist = orig_blacklist.clone();
    let mut newly_blacklisted = false;
    for inst in &normalized_targets {
        if !contains_ci(&orig_blacklist, inst) {
            next_blacklist.push(inst.clone());
            push_unique_ci(&mut journal.added_blacklist_instances, inst.clone());
            newly_blacklisted = true;
        }
    }

    if journal.previous_active_state.is_none() {
        journal.previous_active_state = Some(orig_active);
    }
    journal.applied_at_ms = now_ms;

    // Persist the journal BEFORE touching the persistent kernel driver state.
    // "Never cloak a device without a visible way back."
    save_journal_atomic(journal_path, &journal)?;

    if add_whitelist {
        if let Err(err) = backend.set_whitelist(&next_whitelist) {
            let _ = delete_journal_file(journal_path);
            return Err(format!("Failed to add GearPulse to HidHide allow-list: {err}"));
        }
    }

    if newly_blacklisted {
        if let Err(err) = backend.set_blacklist(&next_blacklist) {
            if add_whitelist {
                let _ = backend.set_whitelist(&orig_whitelist);
            }
            let _ = delete_journal_file(journal_path);
            return Err(format!("Failed to cloak selected device(s) in HidHide: {err}"));
        }
    }

    if !orig_active {
        if let Err(err) = backend.set_active(true) {
            if newly_blacklisted {
                let _ = backend.set_blacklist(&orig_blacklist);
            }
            if add_whitelist {
                let _ = backend.set_whitelist(&orig_whitelist);
            }
            let _ = delete_journal_file(journal_path);
            return Err(format!("Failed to activate HidHide filtering: {err}"));
        }
    }

    Ok(journal)
}

/// Reverts ONLY the HidHide changes recorded in `journal_path`.
pub fn revert_cloaking<B: HidHideBackend>(
    backend: &B,
    journal_path: &Path,
) -> Result<RevertOutcome, String> {
    let Some(journal) = load_journal(journal_path)? else {
        return Ok(RevertOutcome::NothingToRevert);
    };
    if journal.is_empty() {
        delete_journal_file(journal_path)?;
        return Ok(RevertOutcome::NothingToRevert);
    }

    let current_blacklist = backend.get_blacklist()?;
    let next_blacklist: Vec<String> = current_blacklist
        .iter()
        .filter(|entry| !contains_ci(&journal.added_blacklist_instances, entry))
        .cloned()
        .collect();
    let removed_blacklist_count = current_blacklist
        .len()
        .saturating_sub(next_blacklist.len());
    if removed_blacklist_count > 0 {
        backend.set_blacklist(&next_blacklist)?;
    }

    let current_whitelist = backend.get_whitelist()?;
    let next_whitelist: Vec<String> = current_whitelist
        .iter()
        .filter(|entry| !contains_ci(&journal.added_whitelist_paths, entry))
        .cloned()
        .collect();
    let removed_whitelist_count = current_whitelist
        .len()
        .saturating_sub(next_whitelist.len());
    if removed_whitelist_count > 0 {
        backend.set_whitelist(&next_whitelist)?;
    }

    let mut restored_active = None;
    if journal.previous_active_state == Some(false) {
        let current_active = backend.get_active()?;
        if current_active {
            backend.set_active(false)?;
            restored_active = Some(false);
        }
    }

    delete_journal_file(journal_path)?;
    Ok(RevertOutcome::Reverted {
        removed_whitelist_count,
        removed_blacklist_count,
        restored_active,
    })
}

/// Returns the current executable path formatted as an NT DOS device path for HidHide.
pub fn current_exe_dos_path() -> Result<String, String> {
    let exe = std::env::current_exe()
        .map_err(|e| format!("Could not resolve current executable path: {e}"))?;
    #[cfg(windows)]
    {
        win::win32_path_to_dos_device_path(&exe)
    }
    #[cfg(not(windows))]
    {
        Ok(exe.to_string_lossy().into_owned())
    }
}

/// Real Windows `\\.\HidHide` IOCTL backend.
#[cfg(windows)]
pub struct WinHidHideBackend;

#[cfg(windows)]
impl WinHidHideBackend {
    fn open_device() -> Result<win::OwnedHandle, String> {
        win::open_hidhide_device()
    }
}

#[cfg(windows)]
impl HidHideBackend for WinHidHideBackend {
    fn get_whitelist(&self) -> Result<Vec<String>, String> {
        let handle = Self::open_device()?;
        win::ioctl_get_multi_sz(handle.raw(), IOCTL_GET_WHITELIST)
    }

    fn set_whitelist(&self, paths: &[String]) -> Result<(), String> {
        let handle = Self::open_device()?;
        win::ioctl_set_multi_sz(handle.raw(), IOCTL_SET_WHITELIST, paths)
    }

    fn get_blacklist(&self) -> Result<Vec<String>, String> {
        let handle = Self::open_device()?;
        win::ioctl_get_multi_sz(handle.raw(), IOCTL_GET_BLACKLIST)
    }

    fn set_blacklist(&self, instances: &[String]) -> Result<(), String> {
        let handle = Self::open_device()?;
        win::ioctl_set_multi_sz(handle.raw(), IOCTL_SET_BLACKLIST, instances)
    }

    fn get_active(&self) -> Result<bool, String> {
        let handle = Self::open_device()?;
        win::ioctl_get_bool(handle.raw(), IOCTL_GET_ACTIVE)
    }

    fn set_active(&self, active: bool) -> Result<(), String> {
        let handle = Self::open_device()?;
        win::ioctl_set_bool(handle.raw(), IOCTL_SET_ACTIVE, active)
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::ffi::c_void;
    use std::ptr;
    use windows_sys::Win32::Foundation::{
        CloseHandle, GetLastError, ERROR_INSUFFICIENT_BUFFER, ERROR_MORE_DATA, HANDLE,
        INVALID_HANDLE_VALUE,
    };

    const GENERIC_READ: u32 = 0x8000_0000;
    const GENERIC_WRITE: u32 = 0x4000_0000;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    const OPEN_EXISTING: u32 = 3;
    const FILE_ATTRIBUTE_NORMAL: u32 = 0x80;

    #[link(name = "kernel32")]
    extern "system" {
        fn CreateFileW(
            lpFileName: *const u16,
            dwDesiredAccess: u32,
            dwShareMode: u32,
            lpSecurityAttributes: *const c_void,
            dwCreationDisposition: u32,
            dwFlagsAndAttributes: u32,
            hTemplateFile: HANDLE,
        ) -> HANDLE;
        fn DeviceIoControl(
            hDevice: HANDLE,
            dwIoControlCode: u32,
            lpInBuffer: *mut c_void,
            nInBufferSize: u32,
            lpOutBuffer: *mut c_void,
            nOutBufferSize: u32,
            lpBytesReturned: *mut u32,
            lpOverlapped: *mut c_void,
        ) -> i32;
        fn QueryDosDeviceW(
            lpDeviceName: *const u16,
            lpTargetPath: *mut u16,
            ucchMax: u32,
        ) -> u32;
    }

    pub(super) struct OwnedHandle(HANDLE);

    impl OwnedHandle {
        pub(super) fn raw(&self) -> HANDLE {
            self.0
        }
    }

    impl Drop for OwnedHandle {
        fn drop(&mut self) {
            unsafe {
                CloseHandle(self.0);
            }
        }
    }

    fn to_wide(s: &str) -> Vec<u16> {
        s.encode_utf16().chain(std::iter::once(0)).collect()
    }

    pub(super) fn open_hidhide_device() -> Result<OwnedHandle, String> {
        let path_w = to_wide(r"\\.\HidHide");
        let h = unsafe {
            CreateFileW(
                path_w.as_ptr(),
                GENERIC_READ | GENERIC_WRITE,
                FILE_SHARE_READ | FILE_SHARE_WRITE,
                ptr::null(),
                OPEN_EXISTING,
                FILE_ATTRIBUTE_NORMAL,
                ptr::null_mut(),
            )
        };
        if h == INVALID_HANDLE_VALUE {
            let err = unsafe { GetLastError() };
            return Err(format!(
                "Could not open \\\\.\\HidHide (Win32 error {err}). Ensure HidHide is installed and running."
            ));
        }
        Ok(OwnedHandle(h))
    }

    pub(super) fn ioctl_get_multi_sz(handle: HANDLE, code: u32) -> Result<Vec<String>, String> {
        let mut needed: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                code,
                ptr::null_mut(),
                0,
                ptr::null_mut(),
                0,
                &mut needed,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            if err != ERROR_INSUFFICIENT_BUFFER && err != ERROR_MORE_DATA {
                return Err(format!(
                    "HidHide IOCTL 0x{code:08X} size query failed (Win32 error {err})"
                ));
            }
        }
        if needed == 0 {
            return Ok(Vec::new());
        }
        let mut words = vec![0u16; (needed as usize + 1) / 2];
        let mut returned: u32 = 0;
        let ok2 = unsafe {
            DeviceIoControl(
                handle,
                code,
                ptr::null_mut(),
                0,
                words.as_mut_ptr() as *mut c_void,
                (words.len() * 2) as u32,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok2 == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!(
                "HidHide IOCTL 0x{code:08X} read failed (Win32 error {err})"
            ));
        }
        let word_len = (returned as usize / 2).min(words.len());
        Ok(decode_multi_sz(&words[..word_len]))
    }

    pub(super) fn ioctl_set_multi_sz(
        handle: HANDLE,
        code: u32,
        entries: &[String],
    ) -> Result<(), String> {
        let words = encode_multi_sz(entries);
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                code,
                words.as_ptr() as *mut c_void,
                (words.len() * 2) as u32,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!(
                "HidHide IOCTL 0x{code:08X} write failed (Win32 error {err})"
            ));
        }
        Ok(())
    }

    pub(super) fn ioctl_get_bool(handle: HANDLE, code: u32) -> Result<bool, String> {
        let mut val: u8 = 0;
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                code,
                ptr::null_mut(),
                0,
                &mut val as *mut u8 as *mut c_void,
                1,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!(
                "HidHide IOCTL 0x{code:08X} bool read failed (Win32 error {err})"
            ));
        }
        Ok(val != 0)
    }

    pub(super) fn ioctl_set_bool(handle: HANDLE, code: u32, value: bool) -> Result<(), String> {
        let mut val: u8 = u8::from(value);
        let mut returned: u32 = 0;
        let ok = unsafe {
            DeviceIoControl(
                handle,
                code,
                &mut val as *mut u8 as *mut c_void,
                1,
                ptr::null_mut(),
                0,
                &mut returned,
                ptr::null_mut(),
            )
        };
        if ok == 0 {
            let err = unsafe { GetLastError() };
            return Err(format!(
                "HidHide IOCTL 0x{code:08X} bool write failed (Win32 error {err})"
            ));
        }
        Ok(())
    }

    pub(super) fn win32_path_to_dos_device_path(path: &Path) -> Result<String, String> {
        let s = path.to_string_lossy();
        let clean = s.strip_prefix(r"\\?\").unwrap_or(&s);
        let bytes = clean.as_bytes();
        if bytes.len() < 2 || bytes[1] != b':' {
            return Err(format!(
                "Expected drive-rooted path for HidHide allow-list, got '{clean}'"
            ));
        }
        let drive = &clean[..2];
        let mut current = clean.to_string();
        // Resolve one level of SUBST if QueryDosDeviceW returns `\??\X:\...`.
        for _ in 0..2 {
            let cur_bytes = current.as_bytes();
            if cur_bytes.len() < 2 || cur_bytes[1] != b':' {
                break;
            }
            let cur_drive = &current[..2];
            let drive_w = to_wide(cur_drive);
            let mut buf = vec![0u16; 1024];
            let count = unsafe { QueryDosDeviceW(drive_w.as_ptr(), buf.as_mut_ptr(), buf.len() as u32) };
            if count == 0 {
                let err = unsafe { GetLastError() };
                return Err(format!("QueryDosDeviceW('{cur_drive}') failed (Win32 error {err})"));
            }
            let end = buf[..(count as usize).min(buf.len())]
                .iter()
                .position(|&c| c == 0)
                .unwrap_or((count as usize).min(buf.len()));
            let target = String::from_utf16_lossy(&buf[..end]);
            if let Some(subst_target) = target.strip_prefix(r"\??\") {
                current = replace_drive_prefix_with_device(&current, cur_drive, subst_target)?;
                continue;
            }
            return replace_drive_prefix_with_device(&current, cur_drive, &target);
        }
        Err(format!("Could not resolve DOS device path for drive '{drive}'"))
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    pub(crate) struct MockHidHide {
        pub state: Mutex<MockHidHideState>,
    }

    #[derive(Default, Clone)]
    pub(crate) struct MockHidHideState {
        pub whitelist: Vec<String>,
        pub blacklist: Vec<String>,
        pub active: bool,
        pub fail_on_set_blacklist: bool,
        pub fail_on_set_active: bool,
    }

    impl HidHideBackend for MockHidHide {
        fn get_whitelist(&self) -> Result<Vec<String>, String> {
            Ok(self.state.lock().unwrap().whitelist.clone())
        }
        fn set_whitelist(&self, paths: &[String]) -> Result<(), String> {
            self.state.lock().unwrap().whitelist = paths.to_vec();
            Ok(())
        }
        fn get_blacklist(&self) -> Result<Vec<String>, String> {
            Ok(self.state.lock().unwrap().blacklist.clone())
        }
        fn set_blacklist(&self, instances: &[String]) -> Result<(), String> {
            let mut st = self.state.lock().unwrap();
            if st.fail_on_set_blacklist {
                return Err("injected blacklist error".into());
            }
            st.blacklist = instances.to_vec();
            Ok(())
        }
        fn get_active(&self) -> Result<bool, String> {
            Ok(self.state.lock().unwrap().active)
        }
        fn set_active(&self, active: bool) -> Result<(), String> {
            let mut st = self.state.lock().unwrap();
            if st.fail_on_set_active {
                return Err("injected active error".into());
            }
            st.active = active;
            Ok(())
        }
    }

    fn temp_journal(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("gearpulse-hidhide-test-{name}"));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir.join(HIDHIDE_JOURNAL_FILE)
    }

    #[test]
    fn multi_sz_roundtrip_handles_empty_and_multiple() {
        let empty = encode_multi_sz(&[]);
        assert_eq!(empty, vec![0, 0]);
        assert_eq!(decode_multi_sz(&empty), Vec::<String>::new());

        let items = vec![
            r"HID\VID_054C&PID_0CE6\7&1234&0&0000".to_string(),
            r"\Device\HarddiskVolume3\Apps\GearPulse.exe".to_string(),
        ];
        let encoded = encode_multi_sz(&items);
        assert_eq!(decode_multi_sz(&encoded), items);
    }

    #[test]
    fn drive_prefix_replacement_formats_dos_device_path() {
        let out = replace_drive_prefix_with_device(
            r"\\?\C:\Program Files\GearPulse\gearpulse.exe",
            "C:",
            r"\Device\HarddiskVolume3",
        )
        .unwrap();
        assert_eq!(
            out,
            r"\Device\HarddiskVolume3\Program Files\GearPulse\gearpulse.exe"
        );
    }

    #[test]
    fn apply_and_revert_preserves_preexisting_entries() {
        let journal = temp_journal("preserve");
        let mock = MockHidHide {
            state: Mutex::new(MockHidHideState {
                whitelist: vec![r"\Device\HarddiskVolume3\Other\DS4Windows.exe".into()],
                blacklist: vec![r"HID\VID_054C&PID_09CC\EXISTING".into()],
                active: true,
                ..Default::default()
            }),
        };

        let exe = r"\Device\HarddiskVolume3\Apps\GearPulse.exe";
        let targets = vec![r"hid\vid_054c&pid_0ce6\new_pad".into()];
        let recorded = apply_cloaking(&mock, &journal, exe, &targets, 1000).unwrap();

        assert_eq!(recorded.added_whitelist_paths, vec![exe]);
        assert_eq!(
            recorded.added_blacklist_instances,
            vec![r"HID\VID_054C&PID_0CE6\NEW_PAD"]
        );
        assert_eq!(recorded.previous_active_state, Some(true));
        assert!(journal.exists());

        let st = mock.state.lock().unwrap().clone();
        assert_eq!(st.whitelist.len(), 2);
        assert_eq!(st.blacklist.len(), 2);
        assert!(st.active);

        let outcome = revert_cloaking(&mock, &journal).unwrap();
        assert_eq!(
            outcome,
            RevertOutcome::Reverted {
                removed_whitelist_count: 1,
                removed_blacklist_count: 1,
                restored_active: None,
            }
        );
        assert!(!journal.exists());

        let after = mock.state.lock().unwrap().clone();
        assert_eq!(
            after.whitelist,
            vec![r"\Device\HarddiskVolume3\Other\DS4Windows.exe"]
        );
        assert_eq!(after.blacklist, vec![r"HID\VID_054C&PID_09CC\EXISTING"]);
        assert!(after.active);
    }

    #[test]
    fn revert_turns_off_active_when_gearpulse_turned_it_on() {
        let journal = temp_journal("active-off");
        let mock = MockHidHide::default();
        let exe = r"\Device\HarddiskVolume3\Apps\GearPulse.exe";
        apply_cloaking(&mock, &journal, exe, &[r"HID\VID_054C&PID_0CE6\PAD1".into()], 42)
            .unwrap();
        assert!(mock.state.lock().unwrap().active);

        let outcome = revert_cloaking(&mock, &journal).unwrap();
        assert_eq!(
            outcome,
            RevertOutcome::Reverted {
                removed_whitelist_count: 1,
                removed_blacklist_count: 1,
                restored_active: Some(false),
            }
        );
        let after = mock.state.lock().unwrap().clone();
        assert!(!after.active);
        assert!(after.whitelist.is_empty());
        assert!(after.blacklist.is_empty());
    }

    #[test]
    fn failure_during_blacklist_rolls_back_whitelist_and_journal() {
        let journal = temp_journal("rollback");
        let mock = MockHidHide {
            state: Mutex::new(MockHidHideState {
                fail_on_set_blacklist: true,
                ..Default::default()
            }),
        };
        let res = apply_cloaking(
            &mock,
            &journal,
            r"\Device\HarddiskVolume3\Apps\GearPulse.exe",
            &[r"HID\VID_054C&PID_0CE6\PAD1".into()],
            50,
        );
        assert!(res.is_err());
        assert!(!journal.exists());
        assert!(mock.state.lock().unwrap().whitelist.is_empty());
    }
}
