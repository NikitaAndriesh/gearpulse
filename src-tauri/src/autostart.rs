//! Native Windows autostart management.
//!
//! A single `REG_SZ` value under
//! `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run` is enough to start the hub
//! with the user's session, so the module talks to `advapi32.dll` directly instead of pulling in a
//! registry crate. Every registry handle is owned by an RAII guard and closed on every path,
//! including early returns on error.

use std::path::Path;

const RUN_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Reports whether `app_name` is registered for autostart.
///
/// The answer is based on the value's presence, so a stale entry that points at an older
/// executable still counts as enabled: Windows would try to launch it.
pub fn is_autostart_enabled(app_name: &str) -> Result<bool, String> {
    let app_name = validate_value_name(app_name)?;
    imp::is_autostart_enabled(app_name)
}

/// Adds (`enabled = true`) or removes (`enabled = false`) the autostart entry for `app_name`.
///
/// Enabling stores the quoted path of the running executable; disabling removes the value and
/// succeeds when it was already absent.
pub fn set_autostart_enabled(app_name: &str, enabled: bool) -> Result<(), String> {
    let app_name = validate_value_name(app_name)?;
    imp::set_autostart_enabled(app_name, enabled)
}

fn validate_value_name(app_name: &str) -> Result<&str, String> {
    if app_name.is_empty() {
        return Err("The autostart entry name must not be empty.".into());
    }
    if app_name.contains('\0') {
        return Err("The autostart entry name must not contain NUL characters.".into());
    }
    Ok(app_name)
}

/// Quotes an executable path for the `Run` key, which expects a command line rather than a path.
fn quote_executable_path(executable: &Path) -> Result<String, String> {
    let path = executable
        .to_str()
        .ok_or("The executable path is not valid Unicode.")?;
    if path.is_empty() {
        return Err("The executable path must not be empty.".into());
    }
    if path.contains('"') {
        return Err("The executable path must not contain quote characters.".into());
    }
    if !executable.is_absolute() {
        return Err(format!("The executable path must be absolute: {path}"));
    }
    Ok(format!("\"{path}\""))
}

/// Encodes `value` as a NUL-terminated UTF-16 code unit sequence, as the registry `*W` APIs expect.
#[cfg_attr(not(windows), allow(dead_code))]
fn wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(windows)]
mod imp {
    use std::{env, ffi::c_void, ptr};

    use super::{quote_executable_path, wide, RUN_KEY};

    type Hkey = *mut c_void;
    type Long = u32;

    /// `HKEY_CURRENT_USER`, sign-extended exactly as the Win32 headers define it.
    const HKEY_CURRENT_USER: Hkey = (-2147483647i32) as isize as Hkey;

    const KEY_QUERY_VALUE: u32 = 0x0001;
    const KEY_SET_VALUE: u32 = 0x0002;
    const REG_SZ: u32 = 1;

    const ERROR_SUCCESS: Long = 0;
    /// `ERROR_FILE_NOT_FOUND`: the key, or the value inside it, does not exist.
    const ERROR_FILE_NOT_FOUND: Long = 2;

    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegOpenKeyExW(
            hkey: Hkey,
            sub_key: *const u16,
            options: u32,
            desired: u32,
            result: *mut Hkey,
        ) -> Long;
        fn RegQueryValueExW(
            hkey: Hkey,
            value_name: *const u16,
            reserved: *mut u32,
            value_type: *mut u32,
            data: *mut u8,
            data_size: *mut u32,
        ) -> Long;
        fn RegSetValueExW(
            hkey: Hkey,
            value_name: *const u16,
            reserved: u32,
            value_type: u32,
            data: *const u8,
            data_size: u32,
        ) -> Long;
        fn RegDeleteValueW(hkey: Hkey, value_name: *const u16) -> Long;
        fn RegCloseKey(hkey: Hkey) -> Long;
    }

    /// Owns an open `HKEY` and closes it when the guard leaves scope.
    struct RunKey(Hkey);

    impl RunKey {
        fn open(for_writing: bool) -> Result<Self, String> {
            let sub_key = wide(RUN_KEY);
            let access = if for_writing {
                KEY_QUERY_VALUE | KEY_SET_VALUE
            } else {
                KEY_QUERY_VALUE
            };
            let mut handle: Hkey = ptr::null_mut();
            let status = unsafe {
                RegOpenKeyExW(HKEY_CURRENT_USER, sub_key.as_ptr(), 0, access, &mut handle)
            };
            if status != ERROR_SUCCESS {
                return Err(win32_error("Opening the autostart registry key", status));
            }
            Ok(Self(handle))
        }

        fn handle(&self) -> Hkey {
            self.0
        }
    }

    impl Drop for RunKey {
        fn drop(&mut self) {
            if !self.0.is_null() {
                unsafe {
                    RegCloseKey(self.0);
                }
            }
        }
    }

    fn win32_error(operation: &str, status: Long) -> String {
        format!("{operation} failed (Win32 error 0x{status:08X}).")
    }

    pub(super) fn is_autostart_enabled(app_name: &str) -> Result<bool, String> {
        let key = RunKey::open(false)?;
        let value_name = wide(app_name);
        let mut data_size: u32 = 0;
        let status = unsafe {
            RegQueryValueExW(
                key.handle(),
                value_name.as_ptr(),
                ptr::null_mut(),
                ptr::null_mut(),
                ptr::null_mut(),
                &mut data_size,
            )
        };
        match status {
            // A size-only query succeeds exactly when the value exists.
            ERROR_SUCCESS => Ok(true),
            ERROR_FILE_NOT_FOUND => Ok(false),
            _ => Err(win32_error("Reading the autostart registry value", status)),
        }
    }

    pub(super) fn set_autostart_enabled(app_name: &str, enabled: bool) -> Result<(), String> {
        let key = RunKey::open(true)?;
        let value_name = wide(app_name);
        if enabled {
            let executable = env::current_exe()
                .map_err(|error| format!("Could not locate the running executable: {error}"))?;
            let command = quote_executable_path(&executable)?;
            let data = wide(&command);
            let data_size = u32::try_from(data.len() * size_of::<u16>()).map_err(|_| {
                "The autostart command line is too long for the registry.".to_owned()
            })?;
            let status = unsafe {
                RegSetValueExW(
                    key.handle(),
                    value_name.as_ptr(),
                    0,
                    REG_SZ,
                    data.as_ptr().cast::<u8>(),
                    data_size,
                )
            };
            if status != ERROR_SUCCESS {
                return Err(win32_error("Writing the autostart registry value", status));
            }
            Ok(())
        } else {
            let status = unsafe { RegDeleteValueW(key.handle(), value_name.as_ptr()) };
            match status {
                // Deleting an absent value is not an error: the goal state is already reached.
                ERROR_SUCCESS | ERROR_FILE_NOT_FOUND => Ok(()),
                _ => Err(win32_error("Removing the autostart registry value", status)),
            }
        }
    }
}

/// Platforms other than Windows have no `Run` key; the hub reports "not enabled" and ignores
/// changes so callers do not need platform branches of their own.
#[cfg(not(windows))]
mod imp {
    pub(super) fn is_autostart_enabled(_app_name: &str) -> Result<bool, String> {
        Ok(false)
    }

    pub(super) fn set_autostart_enabled(_app_name: &str, _enabled: bool) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::{is_autostart_enabled, quote_executable_path, set_autostart_enabled, wide};

    #[test]
    fn utf16_encoding_is_terminated_code_units() {
        assert_eq!(wide("Run"), vec![0x0052, 0x0075, 0x006E, 0x0000]);
    }

    #[test]
    fn utf16_encoding_is_little_endian() {
        let bytes: Vec<u8> = wide("Hz")
            .iter()
            .flat_map(|unit| unit.to_le_bytes())
            .collect();
        assert_eq!(bytes, vec![b'H', 0x00, b'z', 0x00, 0x00, 0x00]);
    }

    #[test]
    fn utf16_encoding_round_trips_unicode() {
        let text = "Mouse-Head Hub \u{2014} \u{20BD}";
        let encoded = wide(text);
        assert_eq!(encoded.last(), Some(&0));
        let decoded = String::from_utf16(&encoded[..encoded.len() - 1]).expect("valid UTF-16");
        assert_eq!(decoded, text);
    }

    #[test]
    fn empty_value_name_is_rejected() {
        assert!(is_autostart_enabled("").is_err());
        assert!(set_autostart_enabled("", true).is_err());
    }

    #[test]
    fn value_name_with_nul_is_rejected() {
        assert!(is_autostart_enabled("Mouse\0Head").is_err());
        assert!(set_autostart_enabled("Mouse\0Head", false).is_err());
    }

    #[test]
    fn quoting_wraps_the_running_executable() {
        let executable = std::env::current_exe().expect("test executable path");
        let path = executable.to_str().expect("unicode test executable path");
        assert_eq!(
            quote_executable_path(&executable),
            Ok(format!("\"{path}\""))
        );
    }

    #[cfg(windows)]
    #[test]
    fn quoting_keeps_spaces_inside_the_quotes() {
        let executable = Path::new(r"C:\Program Files\Mouse Head\mouse-head-hub.exe");
        assert_eq!(
            quote_executable_path(executable),
            Ok(r#""C:\Program Files\Mouse Head\mouse-head-hub.exe""#.to_owned())
        );
    }

    #[test]
    fn quoting_rejects_an_empty_path() {
        assert!(quote_executable_path(Path::new("")).is_err());
    }

    #[test]
    fn quoting_rejects_a_relative_path() {
        assert!(quote_executable_path(Path::new("mouse-head-hub.exe")).is_err());
    }

    #[test]
    fn quoting_rejects_embedded_quotes() {
        let executable = Path::new(concat!("C:\\bad", "\"", "path\\app.exe"));
        assert!(quote_executable_path(executable).is_err());
    }

    #[cfg(not(windows))]
    #[test]
    fn other_platforms_are_inert() {
        assert_eq!(is_autostart_enabled("Mouse-Head Hub"), Ok(false));
        assert_eq!(set_autostart_enabled("Mouse-Head Hub", true), Ok(()));
    }
}
