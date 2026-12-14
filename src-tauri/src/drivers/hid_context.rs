//! Reuse HID interface metadata until Windows reports a different set of paths.
//! Device handles, receiver slots, battery levels and controls are always queried live.
use hidapi::HidApi;
use std::sync::Arc;
#[cfg(windows)]
use std::sync::Mutex;

#[cfg(windows)]
struct Context {
    paths: Vec<Vec<u16>>,
    api: Arc<HidApi>,
}

#[cfg(windows)]
static CACHE: Mutex<Option<Context>> = Mutex::new(None);

#[cfg(windows)]
static SCAN: Mutex<()> = Mutex::new(());

/// Re-open the matched interface by its OS path for an edit. A disappeared
/// interface fails to open. Only the discovery pass needs to enumerate new devices.
pub(super) fn for_command() -> Result<Arc<HidApi>, String> {
    #[cfg(windows)]
    if let Some(api) = CACHE
        .lock()
        .map_err(|_| "HID enumeration lock poisoned")?
        .as_ref()
        .map(|c| c.api.clone())
    {
        return Ok(api);
    }
    current()
}

fn enumerate() -> Result<Arc<HidApi>, String> {
    HidApi::new()
        .map(Arc::new)
        .map_err(|e| format!("HidApi init failed: {e}"))
}

#[cfg(not(windows))]
pub(crate) fn current() -> Result<Arc<HidApi>, String> {
    enumerate()
}

#[cfg(windows)]
pub(crate) fn current() -> Result<Arc<HidApi>, String> {
    // Coalesce list requests without blocking edits to known paths on hotplug.
    let _scan = SCAN.lock().map_err(|_| "HID scan lock poisoned")?;
    let Some(paths) = interface_paths() else {
        return enumerate();
    };
    if let Some(previous) = CACHE.lock().map_err(|_| "HID cache lock poisoned")?
        .as_ref().filter(|c| c.paths == paths) {
        return Ok(previous.api.clone());
    }
    let api = enumerate()?;
    // Keep the enumeration for targeted writes even if a device changed
    // during discovery. The next scan compares the live set again.
    *CACHE.lock().map_err(|_| "HID cache lock poisoned")? = Some(Context {
        paths,
        api: api.clone(),
    });
    Ok(api)
}

#[cfg(windows)]
fn interface_paths() -> Option<Vec<Vec<u16>>> {
    use std::ptr;
    use windows_sys::Win32::Devices::{
        DeviceAndDriverInstallation::{
            CM_Get_Device_Interface_ListW, CM_Get_Device_Interface_List_SizeW,
            CM_GET_DEVICE_INTERFACE_LIST_PRESENT, CR_SUCCESS,
        },
        HumanInterfaceDevice::GUID_DEVINTERFACE_HID,
    };
    let flags = CM_GET_DEVICE_INTERFACE_LIST_PRESENT;
    let mut len = 0;
    // Both calls count UTF-16 code units, including the terminating double NUL.
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut len, &GUID_DEVINTERFACE_HID, ptr::null(), flags)
            != CR_SUCCESS
            || len == 0
        {
            return None;
        }
        let mut paths = vec![0; len as usize];
        let result = CM_Get_Device_Interface_ListW(
            &GUID_DEVINTERFACE_HID,
            ptr::null(),
            paths.as_mut_ptr(),
            len,
            flags,
        );
        (result == CR_SUCCESS).then(|| {
            // Configuration Manager does not guarantee MultiSZ ordering.
            let mut entries: Vec<_> = paths
                .split(|ch| *ch == 0)
                .filter(|s| !s.is_empty())
                .map(<[u16]>::to_vec)
                .collect();
            entries.sort_unstable();
            entries
        })
    }
}
