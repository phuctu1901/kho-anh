//! USB iPhone, Android (MTP/PTP) and camera discovery and read-only transfer on Windows through Windows Portable
//! Devices (WPD).
//!
//! No iTunes or extra driver is needed: Windows' built-in MTP/PTP driver exposes unlocked iPhones and Android
//! phones under WPD. Every session opens with `GENERIC_READ` access only, so nothing on the phone can ever be
//! deleted or modified.

use std::{
    collections::HashMap,
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    time::{Duration, Instant},
};

use chrono::{Local, NaiveDate, TimeZone};
use windows::{
    Win32::{
        Devices::PortableDevices::{
            IEnumPortableDeviceObjectIDs, IPortableDevice, IPortableDeviceContent, IPortableDeviceKeyCollection,
            IPortableDeviceManager, IPortableDeviceProperties, IPortableDeviceValues, PortableDevice,
            PortableDeviceKeyCollection, PortableDeviceManager, PortableDeviceValues, WPD_CLIENT_DESIRED_ACCESS,
            WPD_CLIENT_MAJOR_VERSION, WPD_CLIENT_MINOR_VERSION, WPD_CLIENT_NAME, WPD_CLIENT_REVISION,
            WPD_CONTENT_TYPE_FOLDER, WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT, WPD_DEVICE_OBJECT_ID, WPD_OBJECT_CONTENT_TYPE,
            WPD_OBJECT_DATE_AUTHORED, WPD_OBJECT_DATE_CREATED, WPD_OBJECT_DATE_MODIFIED, WPD_OBJECT_NAME,
            WPD_OBJECT_ORIGINAL_FILE_NAME, WPD_OBJECT_SIZE, WPD_RESOURCE_DEFAULT,
        },
        Foundation::{GENERIC_READ, PROPERTYKEY, S_FALSE, S_OK},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, IStream,
            STGM_READ,
        },
    },
    core::{GUID, PCWSTR, PWSTR, w},
};

use crate::{
    DeviceItem, ItemKind, PhoneDevice, PhoneError, PhoneSource,
    folders::{honours_nomedia, is_nomedia_file, should_descend_folder},
};

const POLL_INTERVAL: Duration = Duration::from_secs(3);
const ENUM_BATCH: usize = 32;
const STREAM_CHUNK: u32 = 256 * 1024;
static RUNNING: AtomicBool = AtomicBool::new(false);

struct Shared {
    devices: Vec<PhoneDevice>,
    scanned_once: bool,
    listener: Option<Sender<Vec<PhoneDevice>>>,
    /// Maps `(device_id, numeric_item_id)` to the WPD object ID string valid for the session.
    objects: HashMap<(String, u64), String>,
}

/// Windows Portable Devices implementation of [`PhoneSource`], exported under the shared `ImageCaptureSource`
/// name so callers compile unchanged across macOS and Windows.
pub struct ImageCaptureSource {
    shared: Arc<(Mutex<Shared>, Condvar)>,
    stop: Arc<AtomicBool>,
    next_id: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ImageCaptureSource {
    pub fn start() -> Result<Self, PhoneError> {
        if RUNNING.swap(true, Ordering::AcqRel) {
            return Err(PhoneError::AlreadyRunning);
        }
        let shared = Arc::new((
            Mutex::new(Shared {
                devices: Vec::new(),
                scanned_once: false,
                listener: None,
                objects: HashMap::new(),
            }),
            Condvar::new(),
        ));
        let stop = Arc::new(AtomicBool::new(false));
        let poll_shared = Arc::clone(&shared);
        let poll_stop = Arc::clone(&stop);
        let spawned = std::thread::Builder::new()
            .name("kho-wpd-poll".to_string())
            .spawn(move || poll_loop(&poll_shared, &poll_stop));
        if let Err(e) = spawned {
            RUNNING.store(false, Ordering::Release);
            return Err(PhoneError::Session(format!("cannot start WPD watcher: {e}")));
        }
        Ok(Self {
            shared,
            stop,
            next_id: AtomicU64::new(1),
        })
    }

    pub fn subscribe(&self) -> Receiver<Vec<PhoneDevice>> {
        let (tx, rx) = mpsc::channel();
        let mut state = lock(&self.shared.0);
        if state.scanned_once {
            let _ = tx.send(state.devices.clone());
        }
        state.listener = Some(tx);
        rx
    }

    pub fn wait_for_initial_scan(&self, timeout: Duration) -> bool {
        let deadline = Instant::now() + timeout;
        let mut state = lock(&self.shared.0);
        while !state.scanned_once {
            let Some(remaining) = deadline.checked_duration_since(Instant::now()) else {
                return false;
            };
            let (next, _) = self
                .shared
                .1
                .wait_timeout(state, remaining)
                .unwrap_or_else(PoisonError::into_inner);
            state = next;
        }
        true
    }
}

impl Drop for ImageCaptureSource {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);
        RUNNING.store(false, Ordering::Release);
    }
}

impl PhoneSource for ImageCaptureSource {
    fn devices(&self) -> Result<Vec<PhoneDevice>, PhoneError> {
        Ok(lock(&self.shared.0).devices.clone())
    }

    fn list_items(&self, device_id: &str, cancel: &AtomicBool) -> Result<Vec<DeviceItem>, PhoneError> {
        ensure_com();
        let device = open_readonly_device(device_id)?;
        // SAFETY: `device` is an open COM interface on a thread where COM is initialized.
        let content = unsafe { device.Content() }.map_err(|e| PhoneError::Session(e.to_string()))?;
        // SAFETY: `content` is a valid COM interface.
        let properties = unsafe { content.Properties() }.map_err(|e| PhoneError::Session(e.to_string()))?;
        let keys = property_keys()?;
        let storages = child_ids(&content, WPD_DEVICE_OBJECT_ID)?;
        if storages.is_empty() {
            return Err(PhoneError::Locked);
        }
        let mut items = Vec::new();
        let mut mapping = Vec::new();
        let multi_storage = storages.len() > 1;
        for (idx, storage) in storages.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(PhoneError::Cancelled);
            }
            let storage_prefix = if multi_storage {
                storage_label(&properties, &keys, storage, idx)
            } else {
                String::new()
            };
            walk_folder(
                &content,
                &properties,
                &keys,
                storage,
                &storage_prefix,
                "",
                &self.next_id,
                cancel,
                &mut items,
                &mut mapping,
            )?;
        }
        let mut state = lock(&self.shared.0);
        state.objects.retain(|(dev, _), _| dev != device_id);
        for (id, obj_id) in mapping {
            state.objects.insert((device_id.to_string(), id), obj_id);
        }
        Ok(items)
    }

    fn download(
        &self,
        device_id: &str,
        item: &DeviceItem,
        directory: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<PathBuf, PhoneError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(PhoneError::Cancelled);
        }
        let object_id = lock(&self.shared.0)
            .objects
            .get(&(device_id.to_string(), item.id))
            .cloned()
            .ok_or_else(|| PhoneError::ItemNotFound(item.name.clone()))?;
        ensure_com();
        let device = open_readonly_device(device_id)?;
        // SAFETY: `device` and `content` are valid COM interfaces on an initialized COM thread.
        let resources =
            unsafe { device.Content().and_then(|c| c.Transfer()) }.map_err(|e| PhoneError::Session(e.to_string()))?;
        let obj_wide = to_wide(&object_id);
        let mut optimal = STREAM_CHUNK;
        let mut stream: Option<IStream> = None;
        // SAFETY: `obj_wide` is NUL-terminated UTF-16; `STGM_READ` requests read-only access to the file stream.
        unsafe {
            resources.GetStream(
                PCWSTR(obj_wide.as_ptr()),
                &WPD_RESOURCE_DEFAULT,
                STGM_READ.0,
                &raw mut optimal,
                &raw mut stream,
            )
        }
        .map_err(|e| PhoneError::Download {
            name: item.name.clone(),
            message: e.to_string(),
        })?;
        let stream = stream.ok_or_else(|| PhoneError::Download {
            name: item.name.clone(),
            message: "device returned an empty stream".to_string(),
        })?;

        fs::create_dir_all(directory).map_err(|e| PhoneError::io(directory, e))?;
        let dest = unique_download_path(directory, &item.name);
        let written = copy_stream_to_file(&stream, &dest, &item.name, optimal, cancel, progress);
        match written {
            Ok(bytes) if item.size > 0 && bytes != item.size => {
                let _ = fs::remove_file(&dest);
                Err(PhoneError::SizeMismatch {
                    name: item.name.clone(),
                    expected: item.size,
                    received: bytes,
                })
            }
            Ok(_) => Ok(dest),
            Err(error) => {
                let _ = fs::remove_file(&dest);
                Err(error)
            }
        }
    }
}

/// Nothing needs to run on the main thread on Windows.
pub fn run_main_loop() {}

fn ensure_com() {
    // SAFETY: safe to call repeatedly on any thread; `RPC_E_CHANGED_MODE` on an STA thread still leaves COM usable.
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

fn to_wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Takes ownership of a `CoTaskMemAlloc`-allocated `PWSTR` and frees it.
unsafe fn take_pwstr(ptr: PWSTR) -> String {
    if ptr.is_null() {
        return String::new();
    }
    // SAFETY: `ptr` is a NUL-terminated UTF-16 string allocated by COM.
    let text = unsafe { ptr.to_string() }.unwrap_or_default();
    // SAFETY: `ptr` was returned by a WPD COM method that transfers `CoTaskMem` ownership to the caller.
    unsafe { CoTaskMemFree(Some(ptr.0.cast())) };
    text
}

fn poll_loop(shared: &Arc<(Mutex<Shared>, Condvar)>, stop: &AtomicBool) {
    ensure_com();
    while !stop.load(Ordering::Acquire) {
        let current = enumerate_devices().unwrap_or_default();
        {
            let mut state = lock(&shared.0);
            let changed = !state.scanned_once || state.devices != current;
            state.devices = current;
            state.scanned_once = true;
            if changed && let Some(listener) = state.listener.as_ref() {
                let _ = listener.send(state.devices.clone());
            }
            shared.1.notify_all();
        }
        let started = Instant::now();
        while !stop.load(Ordering::Acquire) && started.elapsed() < POLL_INTERVAL {
            std::thread::sleep(Duration::from_millis(200));
        }
    }
}

fn enumerate_devices() -> Result<Vec<PhoneDevice>, PhoneError> {
    // SAFETY: COM is initialized on this thread.
    let manager: IPortableDeviceManager =
        unsafe { CoCreateInstance(&PortableDeviceManager, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| PhoneError::Session(e.to_string()))?;
    // SAFETY: `manager` is a valid COM object.
    let _ = unsafe { manager.RefreshDeviceList() };
    let mut count = 0_u32;
    // SAFETY: passing null `ppnpdeviceids` queries the number of connected WPD devices.
    unsafe { manager.GetDevices(std::ptr::null_mut(), &raw mut count) }
        .map_err(|e| PhoneError::Session(e.to_string()))?;
    if count == 0 {
        return Ok(Vec::new());
    }
    let mut raw_ids = vec![PWSTR::null(); count as usize];
    // SAFETY: `raw_ids` has capacity `count` and receives `CoTaskMem`-allocated `PWSTR` pointers.
    let fetched = unsafe { manager.GetDevices(raw_ids.as_mut_ptr(), &raw mut count) };
    let mut ids = Vec::with_capacity(count as usize);
    for ptr in raw_ids {
        if !ptr.is_null() {
            // SAFETY: each non-null pointer was allocated by `GetDevices`.
            ids.push(unsafe { take_pwstr(ptr) });
        }
    }
    fetched.map_err(|e| PhoneError::Session(e.to_string()))?;

    let mut devices = Vec::new();
    for id in ids {
        // Skip mounted USB drives, external NVMe/SATA enclosures, and SD card volumes mirrored into WPD by
        // Windows' WPDBusEnum software bus (`SWD\WPDBUSENUM\...` on Windows 11, `WPDBusEnumRoot\...` on older builds).
        if is_mass_storage_wpd_id(&id) {
            continue;
        }
        let name = device_name(&manager, &id);
        let unlocked = is_device_unlocked(&id);
        devices.push(PhoneDevice {
            id,
            name,
            locked: !unlocked,
            ready: unlocked,
            item_count: None,
            icloud_photos_enabled: false,
        });
    }
    Ok(devices)
}

fn is_mass_storage_wpd_id(id: &str) -> bool {
    let lower = id.to_ascii_lowercase();
    [
        "wpdbusenum",
        "storage#volume",
        r"storage\volume",
        "usbstor#",
        r"usbstor\",
        "uaspstor#",
        r"uaspstor\",
        "scsi#disk",
        r"scsi\disk",
        "nvme#disk",
        r"nvme\disk",
    ]
    .iter()
    .any(|needle| lower.contains(needle))
}

fn device_name(manager: &IPortableDeviceManager, id: &str) -> String {
    let wide = to_wide(id);
    for query in [false, true] {
        let mut len = 0_u32;
        // SAFETY: passing a null buffer queries the required UTF-16 character count.
        let ok = unsafe {
            if query {
                manager.GetDeviceDescription(PCWSTR(wide.as_ptr()), PWSTR::null(), &raw mut len)
            } else {
                manager.GetDeviceFriendlyName(PCWSTR(wide.as_ptr()), PWSTR::null(), &raw mut len)
            }
        };
        if ok.is_ok() && len > 0 {
            let mut buf = vec![0_u16; len as usize];
            // SAFETY: `buf` has `len` `u16` elements.
            let read = unsafe {
                if query {
                    manager.GetDeviceDescription(PCWSTR(wide.as_ptr()), PWSTR(buf.as_mut_ptr()), &raw mut len)
                } else {
                    manager.GetDeviceFriendlyName(PCWSTR(wide.as_ptr()), PWSTR(buf.as_mut_ptr()), &raw mut len)
                }
            };
            if read.is_ok() {
                let text = String::from_utf16_lossy(&buf).trim_matches('\0').trim().to_string();
                if !text.is_empty() {
                    return text;
                }
            }
        }
    }
    "Điện thoại".to_string()
}

fn is_device_unlocked(device_id: &str) -> bool {
    let Ok(device) = open_readonly_device(device_id) else {
        return false;
    };
    // SAFETY: `device` is an open read-only WPD device.
    let Ok(content) = (unsafe { device.Content() }) else {
        return false;
    };
    let Ok(storages) = child_ids(&content, WPD_DEVICE_OBJECT_ID) else {
        return false;
    };
    // A locked or untrusted iPhone exposes the WPD device with zero storage children (or an empty storage).
    storages
        .iter()
        .any(|storage| child_ids_wide(&content, storage).is_ok_and(|children| !children.is_empty()))
}

fn open_readonly_device(device_id: &str) -> Result<IPortableDevice, PhoneError> {
    // SAFETY: COM is initialized on the calling thread.
    let client: IPortableDeviceValues = unsafe { CoCreateInstance(&PortableDeviceValues, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| PhoneError::Session(e.to_string()))?;
    // SAFETY: setting standard WPD client identification and read-only access mask (`GENERIC_READ`).
    unsafe {
        let _ = client.SetStringValue(&WPD_CLIENT_NAME, w!("Kho Ảnh"));
        let _ = client.SetUnsignedIntegerValue(&WPD_CLIENT_MAJOR_VERSION, 0);
        let _ = client.SetUnsignedIntegerValue(&WPD_CLIENT_MINOR_VERSION, 1);
        let _ = client.SetUnsignedIntegerValue(&WPD_CLIENT_REVISION, 0);
        client
            .SetUnsignedIntegerValue(&WPD_CLIENT_DESIRED_ACCESS, GENERIC_READ.0)
            .map_err(|e| PhoneError::Session(e.to_string()))?;
    }
    // SAFETY: COM is initialized on the calling thread.
    let device: IPortableDevice = unsafe { CoCreateInstance(&PortableDevice, None, CLSCTX_INPROC_SERVER) }
        .map_err(|e| PhoneError::Session(e.to_string()))?;
    let wide = to_wide(device_id);
    // SAFETY: `wide` is NUL-terminated UTF-16 and `client` requests `GENERIC_READ`.
    unsafe { device.Open(PCWSTR(wide.as_ptr()), &client) }.map_err(|_| PhoneError::DeviceNotFound(device_id.into()))?;
    Ok(device)
}

fn property_keys() -> Result<IPortableDeviceKeyCollection, PhoneError> {
    // SAFETY: COM is initialized on the calling thread.
    let keys: IPortableDeviceKeyCollection =
        unsafe { CoCreateInstance(&PortableDeviceKeyCollection, None, CLSCTX_INPROC_SERVER) }
            .map_err(|e| PhoneError::Session(e.to_string()))?;
    for key in [
        WPD_OBJECT_CONTENT_TYPE,
        WPD_OBJECT_ORIGINAL_FILE_NAME,
        WPD_OBJECT_NAME,
        WPD_OBJECT_SIZE,
        WPD_OBJECT_DATE_AUTHORED,
        WPD_OBJECT_DATE_CREATED,
        WPD_OBJECT_DATE_MODIFIED,
    ] {
        // SAFETY: `keys` is a valid key collection and `key` is a valid `PROPERTYKEY`.
        unsafe { keys.Add(&raw const key) }.map_err(|e| PhoneError::Session(e.to_string()))?;
    }
    Ok(keys)
}

fn child_ids(content: &IPortableDeviceContent, parent: PCWSTR) -> Result<Vec<String>, PhoneError> {
    // SAFETY: `parent` is a valid NUL-terminated UTF-16 WPD object ID.
    let enumerator: IEnumPortableDeviceObjectIDs =
        unsafe { content.EnumObjects(0, parent, None) }.map_err(|e| PhoneError::Session(e.to_string()))?;
    let mut out = Vec::new();
    loop {
        let mut batch = [PWSTR::null(); ENUM_BATCH];
        let mut fetched = 0_u32;
        // SAFETY: `batch` holds `ENUM_BATCH` `PWSTR` slots and `fetched` receives the count written.
        let hr = unsafe { enumerator.Next(&mut batch, &raw mut fetched) };
        for slot in batch.iter().take(fetched as usize) {
            if !slot.is_null() {
                // SAFETY: each returned `PWSTR` was allocated with `CoTaskMemAlloc` by `Next`.
                out.push(unsafe { take_pwstr(*slot) });
            }
        }
        if hr != S_OK && hr != S_FALSE {
            return Err(PhoneError::Session(format!("EnumObjects Next failed: {hr:?}")));
        }
        if fetched == 0 || hr == S_FALSE {
            break;
        }
    }
    Ok(out)
}

fn child_ids_wide(content: &IPortableDeviceContent, parent_id: &str) -> Result<Vec<String>, PhoneError> {
    let wide = to_wide(parent_id);
    child_ids(content, PCWSTR(wide.as_ptr()))
}

fn string_prop(values: &IPortableDeviceValues, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: `values` is a valid WPD values collection; returned `PWSTR` is freed via `take_pwstr`.
    let ptr = unsafe { values.GetStringValue(key) }.ok()?;
    // SAFETY: `GetStringValue` succeeded and allocated `ptr` via `CoTaskMemAlloc`.
    let text = unsafe { take_pwstr(ptr) };
    (!text.is_empty()).then_some(text)
}

fn storage_label(
    properties: &IPortableDeviceProperties,
    keys: &IPortableDeviceKeyCollection,
    storage_id: &str,
    idx: usize,
) -> String {
    let wide = to_wide(storage_id);
    // SAFETY: `wide` is NUL-terminated UTF-16 and `keys` is a valid key collection.
    let label = unsafe { properties.GetValues(PCWSTR(wide.as_ptr()), keys) }
        .ok()
        .and_then(|values| {
            string_prop(&values, &WPD_OBJECT_NAME).or_else(|| string_prop(&values, &WPD_OBJECT_ORIGINAL_FILE_NAME))
        });
    label.unwrap_or_else(|| format!("storage-{idx}"))
}

struct ChildEntry {
    id: String,
    name: String,
    is_folder: bool,
    values: IPortableDeviceValues,
}

#[expect(clippy::too_many_arguments, reason = "recursive tree walk state")]
fn walk_folder(
    content: &IPortableDeviceContent,
    properties: &IPortableDeviceProperties,
    keys: &IPortableDeviceKeyCollection,
    folder_id: &str,
    storage_prefix: &str,
    rel_folder: &str,
    next_id: &AtomicU64,
    cancel: &AtomicBool,
    items: &mut Vec<DeviceItem>,
    mapping: &mut Vec<(u64, String)>,
) -> Result<(), PhoneError> {
    if cancel.load(Ordering::Relaxed) {
        return Err(PhoneError::Cancelled);
    }
    let children = child_ids_wide(content, folder_id)?;
    let mut entries = Vec::with_capacity(children.len());
    let mut has_nomedia = false;
    for child in children {
        if cancel.load(Ordering::Relaxed) {
            return Err(PhoneError::Cancelled);
        }
        let wide = to_wide(&child);
        // SAFETY: `wide` is NUL-terminated UTF-16 and `keys` is a valid key collection.
        let Ok(values) = (unsafe { properties.GetValues(PCWSTR(wide.as_ptr()), keys) }) else {
            continue;
        };
        // SAFETY: `values` is a valid WPD values collection.
        let content_type: GUID = unsafe { values.GetGuidValue(&WPD_OBJECT_CONTENT_TYPE) }.unwrap_or_default();
        let name = string_prop(&values, &WPD_OBJECT_ORIGINAL_FILE_NAME)
            .or_else(|| string_prop(&values, &WPD_OBJECT_NAME))
            .unwrap_or_default();
        let is_folder = content_type == WPD_CONTENT_TYPE_FOLDER || content_type == WPD_CONTENT_TYPE_FUNCTIONAL_OBJECT;
        if !is_folder && is_nomedia_file(&name) {
            has_nomedia = true;
        }
        entries.push(ChildEntry {
            id: child,
            name,
            is_folder,
            values,
        });
    }
    if has_nomedia && honours_nomedia(rel_folder) {
        return Ok(());
    }

    let full_folder = match (storage_prefix.is_empty(), rel_folder.is_empty()) {
        (true, _) => rel_folder.to_string(),
        (false, true) => storage_prefix.to_string(),
        (false, false) => format!("{storage_prefix}/{rel_folder}"),
    };

    for entry in entries {
        if entry.is_folder {
            if !should_descend_folder(rel_folder, &entry.name) {
                continue;
            }
            let next_rel = if rel_folder.is_empty() {
                entry.name
            } else {
                format!("{rel_folder}/{}", entry.name)
            };
            walk_folder(
                content,
                properties,
                keys,
                &entry.id,
                storage_prefix,
                &next_rel,
                next_id,
                cancel,
                items,
                mapping,
            )?;
            continue;
        }
        if entry.name.is_empty() || entry.name.starts_with('.') {
            continue;
        }
        // SAFETY: `entry.values` is a valid WPD values collection.
        let size = unsafe { entry.values.GetUnsignedLargeIntegerValue(&WPD_OBJECT_SIZE) }.unwrap_or(0);
        let created = string_prop(&entry.values, &WPD_OBJECT_DATE_AUTHORED)
            .and_then(|s| parse_wpd_date(&s))
            .or_else(|| string_prop(&entry.values, &WPD_OBJECT_DATE_CREATED).and_then(|s| parse_wpd_date(&s)));
        let modified = string_prop(&entry.values, &WPD_OBJECT_DATE_MODIFIED).and_then(|s| parse_wpd_date(&s));
        let id = next_id.fetch_add(1, Ordering::Relaxed);
        let kind = ItemKind::from_name(&entry.name);
        mapping.push((id, entry.id));
        items.push(DeviceItem {
            id,
            name: entry.name,
            size,
            created,
            modified,
            uti: None,
            folder: full_folder.clone(),
            kind,
            sidecar_of: None,
            paired_raw: None,
        });
    }
    Ok(())
}

fn unique_download_path(directory: &Path, name: &str) -> PathBuf {
    let safe_name = Path::new(name)
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("item.bin");
    let plain = directory.join(safe_name);
    if !plain.exists() {
        return plain;
    }
    let (stem, ext) = crate::model::split_name(safe_name);
    for counter in 2_u32.. {
        let candidate = if ext.is_empty() {
            directory.join(format!("{stem}-{counter}"))
        } else {
            directory.join(format!("{stem}-{counter}.{ext}"))
        };
        if !candidate.exists() {
            return candidate;
        }
    }
    plain
}

fn copy_stream_to_file(
    stream: &IStream,
    dest: &Path,
    name: &str,
    optimal_chunk: u32,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(u64),
) -> Result<u64, PhoneError> {
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)
        .map_err(|e| PhoneError::io(dest, e))?;
    let chunk_len = optimal_chunk.clamp(16 * 1024, 4 * 1024 * 1024) as usize;
    let mut buffer = vec![0_u8; chunk_len];
    let mut total = 0_u64;
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(PhoneError::Cancelled);
        }
        let mut read = 0_u32;
        // SAFETY: `buffer` has `chunk_len` writable bytes and `read` receives the byte count read.
        let hr = unsafe { stream.Read(buffer.as_mut_ptr().cast(), chunk_len as u32, Some(&raw mut read)) };
        if hr != S_OK && hr != S_FALSE {
            return Err(PhoneError::Download {
                name: name.to_string(),
                message: format!("stream read failed: {hr:?}"),
            });
        }
        let Some(slice) = buffer.get(..read as usize).filter(|s| !s.is_empty()) else {
            break;
        };
        file.write_all(slice).map_err(|e| PhoneError::io(dest, e))?;
        total += u64::from(read);
        progress(total);
        if hr == S_FALSE {
            break;
        }
    }
    file.sync_all().map_err(|e| PhoneError::io(dest, e))?;
    Ok(total)
}

/// Parses WPD timestamp strings such as `2024/05/19:14:32:10.000` or `2024-05-19T14:32:10` as local wall-clock
/// seconds since 1970.
fn parse_wpd_date(raw: &str) -> Option<i64> {
    let digits: Vec<u32> = raw
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .take(6)
        .filter_map(|part| part.parse().ok())
        .collect();
    let &[year, month, day, hour, minute, second] = digits.as_slice() else {
        return None;
    };
    let naive = NaiveDate::from_ymd_opt(i32::try_from(year).ok()?, month, day)?.and_hms_opt(hour, minute, second)?;
    Local
        .from_local_datetime(&naive)
        .earliest()
        .map(|dt| dt.timestamp())
        .filter(|&ts| ts > 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpd_timestamps() {
        let ts = parse_wpd_date("2024/05/19:14:32:10.000").unwrap();
        assert_eq!(ts, parse_wpd_date("2024-05-19T14:32:10").unwrap());
        assert_eq!(parse_wpd_date("not-a-date"), None);
    }

    #[test]
    fn filters_out_external_disks_mirrored_by_wpdbusenum() {
        // Windows 11 external NVMe SSD enclosure (Realtek RTL9210 / JEDIX_SSD)
        assert!(is_mass_storage_wpd_id(
            r"\\?\swd#wpdbusenum#{f9a9deb8-64aa-11f1-831e-2c9c5802321c}#000000000c900000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"
        ));
        assert!(is_mass_storage_wpd_id(
            r"SWD\WPDBUSENUM\{F9A9DEB8-64AA-11F1-831E-2C9C5802321C}#000000000C900000"
        ));
        // Windows 10 legacy WPDBusEnumRoot USB flash drive
        assert!(is_mass_storage_wpd_id(
            r"\\?\wpdbusenumroot\umb\2&37c186b&0&storage#volume#_??_usbstor#disk&ven_sandisk#"
        ));
        // Real USB PTP iPhone and MTP Android phones must NOT be filtered out
        assert!(!is_mass_storage_wpd_id(
            r"\\?\usb#vid_05ac&pid_12a8&mi_00#6&1a2b3c4d&0&0000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"
        ));
        assert!(!is_mass_storage_wpd_id(
            r"\\?\usb#vid_04e8&pid_6860&ms_comp_mtp&samsung_android#6&2b3c4d5e&0&0000#{6ac27878-a6fa-4155-ba85-f98f491d4f33}"
        ));
    }
}
