//! The Rust constructor always enumerates every vendor, even in discovery-disabled
//! mode in hidapi 2.6.7. Use the vendor-filtered entry point of the same linked
//! Windows HIDAPI library. Nothing crosses threads or survives a scan / edit.
use std::ffi::{c_char, c_void, CStr, CString};
use std::ptr::NonNull;
use std::sync::Mutex;

use super::LOGITECH_VID;

// The Windows hid_device_info prefix through next, in hidapi.h order.
// Only read through a pointer: the library owns this list and its strings.
#[repr(C)]
struct Info {
    path: *const c_char,
    vendor: u16,
    product: u16,
    serial: *const u16,
    release: u16,
    manufacturer: *const u16,
    name: *const u16,
    page: u16,
    usage: u16,
    interface: i32,
    next: *mut Info,
}

extern "C" {
    fn hid_init() -> i32;
    fn hid_enumerate(vendor: u16, product: u16) -> *mut Info;
    fn hid_free_enumeration(list: *mut Info);
    fn hid_open_path(path: *const c_char) -> *mut c_void;
    fn hid_close(device: *mut c_void);
    fn hid_read_timeout(device: *mut c_void, data: *mut u8, length: usize, ms: i32) -> i32;
    fn hid_write(device: *mut c_void, data: *const u8, length: usize) -> i32;
}

/// Initialize the linked Windows backend before starting any discovery threads.
pub(crate) fn prepare() {
    // SAFETY: hid_init takes no arguments and is idempotent. Enumeration
    // will retry initialization if a platform library was unavailable.
    unsafe { hid_init(); }
}

struct List(*mut Info);
impl Drop for List {
    fn drop(&mut self) {
        // SAFETY: owned original head returned by hid_enumerate, freed exactly once.
        unsafe { hid_free_enumeration(self.0) }
    }
}

pub(super) struct DeviceInfo {
    path: CString,
    product: u16,
    name: String,
    page: u16,
    usage: u16,
}
impl DeviceInfo {
    pub(super) fn vendor_id(&self) -> u16 {
        LOGITECH_VID
    }
    pub(super) fn product_id(&self) -> u16 {
        self.product
    }
    pub(super) fn usage_page(&self) -> u16 {
        self.page
    }
    pub(super) fn usage(&self) -> u16 {
        self.usage
    }
    pub(super) fn path(&self) -> &CStr {
        &self.path
    }
    pub(super) fn product_string(&self) -> Option<&str> {
        Some(&self.name)
    }
}

pub(super) struct HidApi;
pub(super) fn inventory() -> Result<(HidApi, Vec<DeviceInfo>), String> {
    // SAFETY: hid_enumerate initializes HIDAPI. All non-null strings on the
    // returned list are NUL terminated and copied while the list is alive.
    let mut result = Vec::new();
    unsafe {
        let list = List(hid_enumerate(LOGITECH_VID, 0));
        let mut node = list.0;
        while let Some(info) = node.as_ref() {
            node = info.next;
            if info.vendor != LOGITECH_VID || info.path.is_null() {
                continue;
            }
            let mut name = String::new();
            if !info.name.is_null() {
                let mut n = 0;
                while *info.name.add(n) != 0 {
                    n += 1;
                }
                name = String::from_utf16_lossy(std::slice::from_raw_parts(info.name, n));
            }
            result.push(DeviceInfo {
                path: CStr::from_ptr(info.path).to_owned(),
                product: info.product,
                name,
                page: info.page,
                usage: info.usage,
            });
        }
    }
    Ok((HidApi, result))
}

pub(super) struct HidDevice(NonNull<c_void>);
impl Drop for HidDevice {
    fn drop(&mut self) {
        // SAFETY: unique open handle, never cloned or shared.
        unsafe { hid_close(self.0.as_ptr()) }
    }
}

pub(super) fn open_info(_: &HidApi, info: &DeviceInfo) -> Result<HidDevice, ()> {
    // SAFETY: path is a live CString copied from the vendor-filtered list.
    NonNull::new(unsafe { hid_open_path(info.path.as_ptr()) })
        .map(HidDevice)
        .ok_or(())
}

impl HidDevice {
    pub(super) fn write(&self, message: &[u8]) -> Result<(), ()> {
        // SAFETY: the live handle consumes only the supplied slice.
        let n = unsafe { hid_write(self.0.as_ptr(), message.as_ptr(), message.len()) };
        if n >= 0 {
            Ok(())
        } else {
            Err(())
        }
    }
    pub(super) fn read_timeout(&self, buf: &mut [u8], ms: i32) -> Result<usize, ()> {
        // SAFETY: HIDAPI copies at most buf.len() bytes before returning.
        let n = unsafe { hid_read_timeout(self.0.as_ptr(), buf.as_mut_ptr(), buf.len(), ms) };
        usize::try_from(n).map_err(|_| ())
    }
}

// Keep two HID++ requests to the same receiver from consuming each other's replies.
pub(super) static SESSION: Mutex<()> = Mutex::new(());
