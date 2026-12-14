use super::{clamp_volume, clean_process_name, FALLBACK_LEVEL};

use std::ffi::c_void;
use std::ptr;

pub(super) type Hresult = i32;
pub(super) type Bool = i32;
pub(super) type Dword = u32;

const S_OK: Hresult = 0;
const S_FALSE: Hresult = 1;
/// 0x80010106: the thread already lives in an apartment; COM is usable either way.
const RPC_E_CHANGED_MODE: Hresult = -2_147_417_850;
const CLSCTX_INPROC_SERVER: Dword = 0x1;
const COINIT_MULTITHREADED: Dword = 0x0;
const PROCESS_QUERY_LIMITED_INFORMATION: Dword = 0x1000;
const STGM_READ: Dword = 0x0;
const VT_LPWSTR: u16 = 31;
/// Guard against a malformed or endless string from a broken audio driver.
const MAX_WIDE_CHARS: usize = 4096;

pub(super) const E_RENDER: Dword = 0;
pub(super) const E_CAPTURE: Dword = 1;
pub(super) const E_CONSOLE: Dword = 0;
pub(super) const DEVICE_STATE_ACTIVE: Dword = 0x1;

/// Method signatures, one per distinctive vtable shape (thiscall on x64 == the first
/// argument being the interface pointer).
type FnOut = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> Hresult;
type FnDwordOut = unsafe extern "system" fn(*mut c_void, Dword, *mut *mut c_void) -> Hresult;
type FnTwoDwordsOut =
    unsafe extern "system" fn(*mut c_void, Dword, Dword, *mut *mut c_void) -> Hresult;
type FnIndexOut = unsafe extern "system" fn(*mut c_void, i32, *mut *mut c_void) -> Hresult;
type FnWideOut = unsafe extern "system" fn(*mut c_void, *const u16, *mut *mut c_void) -> Hresult;
type FnWide = unsafe extern "system" fn(*mut c_void, *mut *mut u16) -> Hresult;
type FnDwordPtr = unsafe extern "system" fn(*mut c_void, *mut Dword) -> Hresult;
type FnI32Ptr = unsafe extern "system" fn(*mut c_void, *mut i32) -> Hresult;
type FnF32Ptr = unsafe extern "system" fn(*mut c_void, *mut f32) -> Hresult;
type FnBoolPtr = unsafe extern "system" fn(*mut c_void, *mut Bool) -> Hresult;
type FnSetLevel = unsafe extern "system" fn(*mut c_void, f32, *const Guid) -> Hresult;
type FnSetMute = unsafe extern "system" fn(*mut c_void, Bool, *const Guid) -> Hresult;
type FnPropValue =
    unsafe extern "system" fn(*mut c_void, *const PropertyKey, *mut PropVariant) -> Hresult;

#[repr(C)]
pub(super) struct Guid {
    data1: u32,
    data2: u16,
    data3: u16,
    data4: [u8; 8],
}

const fn guid(data1: u32, data2: u16, data3: u16, data4: [u8; 8]) -> Guid {
    Guid {
        data1,
        data2,
        data3,
        data4,
    }
}

/// PKEY_Device_FriendlyName {A45C254E-DF1C-4EFD-8020-67D146A850E0}, 14
#[repr(C)]
struct PropertyKey {
    fmtid: Guid,
    pid: u32,
}

/// Class, interface and property ids, one per line (rustfmt would only re-wrap them).
#[rustfmt::skip]
mod ids {
    use super::{guid, Guid, PropertyKey};

    pub(super) const CLSID_MM_DEVICE_ENUMERATOR: Guid = guid(0xBCDE_0395, 0xE52F, 0x467C, [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E]);
    pub(super) const IID_IMM_DEVICE_ENUMERATOR: Guid = guid(0xA956_64D2, 0x9614, 0x4F35, [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6]);
    pub(super) const IID_IAUDIO_ENDPOINT_VOLUME: Guid = guid(0x5CDF_2C82, 0x841E, 0x4546, [0x97, 0x22, 0x0C, 0xF7, 0x40, 0x78, 0x22, 0x9A]);
    pub(super) const IID_IAUDIO_SESSION_MANAGER2: Guid = guid(0x77AA_99A0, 0x1BD6, 0x484F, [0x8B, 0xC7, 0x2C, 0x65, 0x4C, 0x9A, 0x9B, 0x6F]);
    pub(super) const IID_IAUDIO_SESSION_CONTROL2: Guid = guid(0xBFB7_FF88, 0x7239, 0x4FC9, [0x8F, 0xA2, 0x07, 0xC9, 0x50, 0xBE, 0x9C, 0x6D]);
    pub(super) const IID_ISIMPLE_AUDIO_VOLUME: Guid = guid(0x87CE_5498, 0x68D6, 0x44E5, [0x92, 0x15, 0x6D, 0xA4, 0x7E, 0xF8, 0x83, 0xD8]);
    pub(super) const PKEY_DEVICE_FRIENDLY_NAME: PropertyKey = PropertyKey { fmtid: guid(0xA45C_254E, 0xDF1C, 0x4EFD, [0x80, 0x20, 0x67, 0xD1, 0x46, 0xA8, 0x50, 0xE0]), pid: 14 };
}

use ids::*;

/// `PROPVARIANT` (24 bytes on x64: an 8 byte header plus a 16 byte union).
#[repr(C)]
struct PropVariant {
    vt: u16,
    reserved1: u16,
    reserved2: u16,
    reserved3: u16,
    data: PropVariantData,
}

#[repr(C)]
union PropVariantData {
    pwsz_val: *mut u16,
    /// Keeps the union the size and alignment the C definition has (`DECIMAL`).
    _decimal: [u64; 2],
}

impl PropVariant {
    fn empty() -> Self {
        Self {
            vt: 0, // VT_EMPTY
            reserved1: 0,
            reserved2: 0,
            reserved3: 0,
            data: PropVariantData { _decimal: [0; 2] },
        }
    }

    /// Copies the `VT_LPWSTR` payload out; `Drop` frees it with `PropVariantClear`.
    fn as_string(&self) -> String {
        if self.vt != VT_LPWSTR {
            return String::new();
        }
        wide_ptr_to_string(unsafe { self.data.pwsz_val })
    }
}

impl Drop for PropVariant {
    fn drop(&mut self) {
        unsafe { PropVariantClear(self) };
    }
}

#[link(name = "ole32")]
unsafe extern "system" {
    fn CoInitializeEx(reserved: *mut c_void, coinit: Dword) -> Hresult;
    fn CoUninitialize();
    fn CoCreateInstance(
        class: *const Guid,
        outer: *mut c_void,
        clsctx: Dword,
        iid: *const Guid,
        out: *mut *mut c_void,
    ) -> Hresult;
    fn CoTaskMemFree(pv: *mut c_void);
    fn PropVariantClear(pvar: *mut PropVariant) -> Hresult;
}

unsafe extern "system" {
    fn OpenProcess(access: Dword, inherit: Bool, pid: Dword) -> *mut c_void;
    fn QueryFullProcessImageNameW(
        process: *mut c_void,
        flags: Dword,
        buffer: *mut u16,
        size: *mut Dword,
    ) -> Bool;
    fn CloseHandle(handle: *mut c_void) -> Bool;
}

/// Reads a method pointer out of a COM vtable by slot (0 = QueryInterface, 2 = Release).
unsafe fn method<F: Copy>(this: *mut c_void, slot: usize) -> F {
    let vtable = *(this as *const *const *const c_void);
    let entry = *vtable.add(slot);
    std::mem::transmute_copy(&entry)
}

unsafe fn release(ptr: *mut c_void) {
    let f: unsafe extern "system" fn(*mut c_void) -> Dword = method(ptr, 2);
    let _ = f(ptr);
}

/// Owns one COM interface pointer and releases it exactly once.
pub(super) struct ComPtr(*mut c_void);

impl ComPtr {
    /// Wraps a pointer the caller just received from COM (null becomes `None`).
    fn from_raw(ptr: *mut c_void) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self(ptr))
        }
    }

    fn as_ptr(&self) -> *mut c_void {
        self.0
    }

    /// Resolves a method pointer for the given vtable slot.
    ///
    /// # Safety
    /// `slot` must be a method of the interface `self` actually points at.
    unsafe fn call<F: Copy>(&self, slot: usize) -> F {
        method(self.0, slot)
    }

    /// `QueryInterface`; the caller gets a new owned reference.
    fn query(&self, iid: &Guid) -> Option<Self> {
        type Fn = unsafe extern "system" fn(*mut c_void, *const Guid, *mut *mut c_void) -> Hresult;
        let f: Fn = unsafe { self.call(0) };
        let mut out: *mut c_void = ptr::null_mut();
        let hr = unsafe { f(self.0, iid, &mut out) };
        if hr < 0 {
            // A failing QueryInterface may still hand out a pointer.
            if !out.is_null() {
                unsafe { release(out) };
            }
            None
        } else {
            Self::from_raw(out)
        }
    }
}

impl Drop for ComPtr {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { release(self.0) };
            self.0 = ptr::null_mut();
        }
    }
}

/// Initialises COM for the current thread (MTA, which Core Audio prefers) and balances it.
pub(super) struct ComScope {
    uninit: bool,
}

impl ComScope {
    pub(super) fn new() -> Result<Self, String> {
        let hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) };
        match hr {
            S_OK | S_FALSE => Ok(Self { uninit: true }),
            // Already owned by another apartment model: usable, but not ours to undo.
            RPC_E_CHANGED_MODE => Ok(Self { uninit: false }),
            other => Err(format!("CoInitializeEx failed: 0x{:08X}", other as u32)),
        }
    }
}

impl Drop for ComScope {
    fn drop(&mut self) {
        if self.uninit {
            unsafe { CoUninitialize() };
        }
    }
}

fn to_wide(value: &str) -> Vec<u16> {
    value.encode_utf16().chain(std::iter::once(0)).collect()
}

fn wide_ptr_to_string(raw: *mut u16) -> String {
    if raw.is_null() {
        return String::new();
    }
    let mut len = 0usize;
    while len < MAX_WIDE_CHARS && unsafe { *raw.add(len) } != 0 {
        len += 1;
    }
    if len == 0 {
        return String::new();
    }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(raw, len) })
}

/// Copies a `CoTaskMemAlloc`ed string out and frees the original.
fn take_wide(raw: *mut u16) -> String {
    let text = wide_ptr_to_string(raw);
    if !raw.is_null() {
        unsafe { CoTaskMemFree(raw as *mut c_void) };
    }
    text
}

pub(super) fn create_enumerator() -> Result<ComPtr, String> {
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        CoCreateInstance(
            &CLSID_MM_DEVICE_ENUMERATOR,
            ptr::null_mut(),
            CLSCTX_INPROC_SERVER,
            &IID_IMM_DEVICE_ENUMERATOR,
            &mut out,
        )
    };
    if hr < 0 {
        return Err(format!(
            "CoCreateInstance(MMDeviceEnumerator) failed: 0x{:08X}",
            hr as u32
        ));
    }
    ComPtr::from_raw(out).ok_or_else(|| "MMDeviceEnumerator returned null".to_string())
}

fn activate(device: &ComPtr, iid: &Guid) -> Option<ComPtr> {
    type Fn = unsafe extern "system" fn(
        *mut c_void,
        *const Guid,
        Dword,
        *mut c_void,
        *mut *mut c_void,
    ) -> Hresult;
    let f: Fn = unsafe { device.call(3) };
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe {
        f(
            device.as_ptr(),
            iid,
            CLSCTX_INPROC_SERVER,
            ptr::null_mut(),
            &mut out,
        )
    };
    if hr < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn enum_endpoints(enumerator: &ComPtr, flow: Dword) -> Option<ComPtr> {
    let f: FnTwoDwordsOut = unsafe { enumerator.call(3) };
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe { f(enumerator.as_ptr(), flow, DEVICE_STATE_ACTIVE, &mut out) };
    if hr < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn collection_len(collection: &ComPtr) -> usize {
    let f: FnDwordPtr = unsafe { collection.call(3) };
    let mut count: Dword = 0;
    match unsafe { f(collection.as_ptr(), &mut count) } {
        hr if hr < 0 => 0,
        _ => count as usize,
    }
}

pub(super) fn collection_item(collection: &ComPtr, index: usize) -> Option<ComPtr> {
    let f: FnIndexOut = unsafe { collection.call(4) };
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe { f(collection.as_ptr(), index as i32, &mut out) };
    if hr < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn default_device(enumerator: &ComPtr, flow: Dword, role: Dword) -> Option<ComPtr> {
    let f: FnTwoDwordsOut = unsafe { enumerator.call(4) };
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe { f(enumerator.as_ptr(), flow, role, &mut out) };
    if hr < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn device_by_id(enumerator: &ComPtr, id: &str) -> Option<ComPtr> {
    let f: FnWideOut = unsafe { enumerator.call(5) };
    let wide = to_wide(id);
    let mut out: *mut c_void = ptr::null_mut();
    let hr = unsafe { f(enumerator.as_ptr(), wide.as_ptr(), &mut out) };
    if hr < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn device_state(device: &ComPtr) -> Option<Dword> {
    let f: FnDwordPtr = unsafe { device.call(6) };
    let mut state: Dword = 0;
    if unsafe { f(device.as_ptr(), &mut state) } < 0 {
        None
    } else {
        Some(state)
    }
}

pub(super) fn device_id(device: &ComPtr) -> String {
    let f: FnWide = unsafe { device.call(5) };
    let mut raw: *mut u16 = ptr::null_mut();
    if unsafe { f(device.as_ptr(), &mut raw) } < 0 {
        String::new()
    } else {
        take_wide(raw)
    }
}

/// `IMMDevice::OpenPropertyStore(STGM_READ)` + `PKEY_Device_FriendlyName`.
pub(super) fn friendly_name(device: &ComPtr) -> String {
    let open: FnDwordOut = unsafe { device.call(4) };
    let mut store_raw: *mut c_void = ptr::null_mut();
    if unsafe { open(device.as_ptr(), STGM_READ, &mut store_raw) } < 0 {
        return String::new();
    }
    let Some(store) = ComPtr::from_raw(store_raw) else {
        return String::new();
    };
    let get: FnPropValue = unsafe { store.call(5) };
    let mut value = PropVariant::empty();
    if unsafe { get(store.as_ptr(), &PKEY_DEVICE_FRIENDLY_NAME, &mut value) } < 0 {
        return String::new();
    }
    value.as_string()
}

// `IAudioEndpointVolume` and `ISimpleAudioVolume` expose the same get/set level+mute
// pattern at different vtable slots, so both go through these two helpers.

fn read_level(volume: &ComPtr, level_slot: usize, mute_slot: usize) -> Option<(f32, bool)> {
    let get_level: FnF32Ptr = unsafe { volume.call(level_slot) };
    let mut level: f32 = FALLBACK_LEVEL;
    let level_ok = unsafe { get_level(volume.as_ptr(), &mut level) } >= 0;

    let get_mute: FnBoolPtr = unsafe { volume.call(mute_slot) };
    let mut muted: Bool = 0;
    let mute_ok = unsafe { get_mute(volume.as_ptr(), &mut muted) } >= 0;

    if !level_ok || !mute_ok {
        return None;
    }
    Some((clamp_volume(level), muted != 0))
}

fn write_level(
    volume: &ComPtr,
    level_slot: usize,
    mute_slot: usize,
    level: Option<f32>,
    muted: Option<bool>,
) -> Result<(), String> {
    if let Some(level) = level {
        let set: FnSetLevel = unsafe { volume.call(level_slot) };
        let hr = unsafe { set(volume.as_ptr(), clamp_volume(level), ptr::null()) };
        if hr < 0 {
            return Err(format!("SetMasterVolume failed: 0x{:08X}", hr as u32));
        }
    }
    if let Some(muted) = muted {
        let set: FnSetMute = unsafe { volume.call(mute_slot) };
        let hr = unsafe { set(volume.as_ptr(), i32::from(muted), ptr::null()) };
        if hr < 0 {
            return Err(format!("SetMute failed: 0x{:08X}", hr as u32));
        }
    }
    Ok(())
}

pub(super) fn endpoint_volume(device: &ComPtr) -> Option<ComPtr> {
    activate(device, &IID_IAUDIO_ENDPOINT_VOLUME)
}

pub(super) fn endpoint_state(volume: &ComPtr) -> Option<(f32, bool)> {
    read_level(volume, 9, 15) // GetMasterVolumeLevelScalar, GetMute
}

pub(super) fn set_endpoint_state(
    volume: &ComPtr,
    level: Option<f32>,
    muted: Option<bool>,
) -> Result<(), String> {
    write_level(volume, 7, 14, level, muted) // SetMasterVolumeLevelScalar, SetMute
}

pub(super) fn simple_state(volume: &ComPtr) -> Option<(f32, bool)> {
    read_level(volume, 4, 6) // GetMasterVolume, GetMute
}

pub(super) fn set_simple_state(
    volume: &ComPtr,
    level: Option<f32>,
    muted: Option<bool>,
) -> Result<(), String> {
    write_level(volume, 3, 5, level, muted) // SetMasterVolume, SetMute
}

pub(super) fn session_manager(device: &ComPtr) -> Option<ComPtr> {
    activate(device, &IID_IAUDIO_SESSION_MANAGER2)
}

pub(super) fn session_enumerator(manager: &ComPtr) -> Option<ComPtr> {
    let f: FnOut = unsafe { manager.call(5) };
    let mut out: *mut c_void = ptr::null_mut();
    if unsafe { f(manager.as_ptr(), &mut out) } < 0 {
        None
    } else {
        ComPtr::from_raw(out)
    }
}

pub(super) fn session_len(enumerator: &ComPtr) -> usize {
    let f: FnI32Ptr = unsafe { enumerator.call(3) };
    let mut count: i32 = 0;
    if unsafe { f(enumerator.as_ptr(), &mut count) } < 0 || count <= 0 {
        0
    } else {
        count as usize
    }
}

/// The session at `index`, upgraded to `IAudioSessionControl2` (needs `GetProcessId`).
pub(super) fn session_control(enumerator: &ComPtr, index: usize) -> Option<ComPtr> {
    let f: FnIndexOut = unsafe { enumerator.call(4) };
    let mut out: *mut c_void = ptr::null_mut();
    if unsafe { f(enumerator.as_ptr(), index as i32, &mut out) } < 0 {
        return None;
    }
    ComPtr::from_raw(out)?.query(&IID_IAUDIO_SESSION_CONTROL2)
}

pub(super) fn session_pid(control: &ComPtr) -> u32 {
    let f: FnDwordPtr = unsafe { control.call(14) };
    let mut pid: Dword = 0;
    if unsafe { f(control.as_ptr(), &mut pid) } < 0 {
        0
    } else {
        pid
    }
}

pub(super) fn simple_volume(control: &ComPtr) -> Option<ComPtr> {
    control.query(&IID_ISIMPLE_AUDIO_VOLUME)
}

/// Executable name (`chrome`) of a live process, empty when it cannot be read
/// (protected process, service, already exited).
pub(super) fn process_name(pid: u32) -> String {
    if pid == 0 {
        return String::new();
    }
    let handle = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
    if handle.is_null() {
        return String::new();
    }
    let mut buffer = [0u16; MAX_WIDE_CHARS];
    let mut len = buffer.len() as Dword;
    let ok = unsafe { QueryFullProcessImageNameW(handle, 0, buffer.as_mut_ptr(), &mut len) };
    unsafe { CloseHandle(handle) };
    if ok == 0 || len == 0 {
        return String::new();
    }
    let path = String::from_utf16_lossy(&buffer[..(len as usize).min(buffer.len())]);
    clean_process_name(&path)
}

// IAudioEndpointVolume channel methods, in vtable order from endpointvolume.h.
pub(super) fn stereo_levels(volume: &ComPtr) -> Option<[f32; 2]> {
    let count: unsafe extern "system" fn(*mut c_void, *mut u32) -> Hresult =
        unsafe { volume.call(5) };
    let mut n = 0;
    if unsafe { count(volume.as_ptr(), &mut n) } < 0 || n != 2 {
        return None;
    }
    let get: unsafe extern "system" fn(*mut c_void, u32, *mut f32) -> Hresult =
        unsafe { volume.call(13) };
    let mut levels = [0.0; 2];
    for (index, value) in levels.iter_mut().enumerate() {
        if unsafe { get(volume.as_ptr(), index as u32, value) } < 0 {
            return None;
        }
    }
    Some(levels)
}

pub(super) fn set_channel(volume: &ComPtr, index: u32, level: f32) -> Result<(), String> {
    if index > 1 || !(0.0..=1.0).contains(&level) || stereo_levels(volume).is_none() {
        return Err("Invalid stereo output or level".into());
    }
    let set: unsafe extern "system" fn(*mut c_void, u32, f32, *const Guid) -> Hresult =
        unsafe { volume.call(11) };
    let hr = unsafe { set(volume.as_ptr(), index, level, ptr::null()) };
    if hr < 0 {
        return Err(format!("SetChannelVolumeLevelScalar failed: {hr:X}"));
    }
    Ok(())
}
