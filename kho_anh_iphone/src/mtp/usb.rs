//! macOS USB enumeration and bulk transport for Android MTP devices on top of pure-Rust `nusb`.

use std::{
    collections::{BTreeMap, HashMap},
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex, PoisonError,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
    time::Duration,
};

use log::{debug, info, warn};
use nusb::{
    DeviceInfo, Endpoint, Interface, MaybeFuture,
    descriptors::TransferType,
    transfer::{Bulk, Direction, In, Out},
};

use super::protocol::{MtpSession, MtpTransport};
use crate::{DeviceItem, PhoneDevice, PhoneError};

/// Prefix distinguishing MTP device IDs from `ImageCaptureCore` PTP/iPhone IDs.
pub(crate) const MTP_ID_PREFIX: &str = "mtp:";
const APPLE_VID: u16 = 0x05AC;
const POLL_INTERVAL: Duration = Duration::from_millis(2500);
const USB_TIMEOUT: Duration = Duration::from_secs(30);
const PROBE_TIMEOUT: Duration = Duration::from_secs(5);

/// Major Android OEM USB vendor IDs.
const ANDROID_VENDOR_IDS: &[u16] = &[
    0x18D1, // Google / Pixel / AOSP
    0x04E8, // Samsung
    0x2717, // Xiaomi / Redmi / POCO
    0x22D9, // OPPO / Realme / OnePlus
    0x2A70, // OnePlus
    0x2D95, // vivo
    0x12D1, // Huawei
    0x339B, // Honor
    0x0FCE, // Sony
    0x22B8, // Motorola
    0x0B05, // ASUS
    0x2B4C, // Nothing
    0x19D2, // ZTE / Nubia
    0x0E8D, // MediaTek
    0x05C6, // Qualcomm
    0x1782, // Unisoc
    0x2A45, // Meizu
    0x0489, // Foxconn / Nokia / Sharp
];

#[derive(Clone, Debug)]
struct Candidate {
    name: String,
    location_id: u32,
    interface_number: Option<u8>,
}

struct NusbTransport {
    _interface: Interface,
    ep_in: Endpoint<Bulk, In>,
    ep_out: Endpoint<Bulk, Out>,
    timeout: Duration,
}

impl NusbTransport {
    fn open(dev_info: &DeviceInfo, interface_number: u8, timeout: Duration) -> Result<Self, PhoneError> {
        let device = dev_info
            .open()
            .wait()
            .map_err(|e| PhoneError::Session(format!("cannot open USB MTP device: {e}")))?;
        let interface = device
            .claim_interface(interface_number)
            .wait()
            .map_err(|e| PhoneError::Session(format!("cannot claim MTP interface (another MTP app open?): {e}")))?;
        let desc = interface
            .descriptor()
            .ok_or_else(|| PhoneError::Session("MTP interface has no active descriptor".to_string()))?;

        let mut bulk_in_addr = None;
        let mut bulk_out_addr = None;
        for ep in desc.endpoints() {
            if ep.transfer_type() == TransferType::Bulk {
                match ep.direction() {
                    Direction::In if bulk_in_addr.is_none() => bulk_in_addr = Some(ep.address()),
                    Direction::Out if bulk_out_addr.is_none() => bulk_out_addr = Some(ep.address()),
                    _ => {}
                }
            }
        }
        let in_addr =
            bulk_in_addr.ok_or_else(|| PhoneError::Session("MTP interface lacks Bulk-IN endpoint".to_string()))?;
        let out_addr =
            bulk_out_addr.ok_or_else(|| PhoneError::Session("MTP interface lacks Bulk-OUT endpoint".to_string()))?;

        let ep_in = interface
            .endpoint::<Bulk, In>(in_addr)
            .map_err(|e| PhoneError::Session(format!("cannot open MTP Bulk-IN: {e}")))?;
        let ep_out = interface
            .endpoint::<Bulk, Out>(out_addr)
            .map_err(|e| PhoneError::Session(format!("cannot open MTP Bulk-OUT: {e}")))?;

        Ok(Self {
            _interface: interface,
            ep_in,
            ep_out,
            timeout,
        })
    }
}

impl MtpTransport for NusbTransport {
    fn write_packet(&mut self, data: &[u8]) -> Result<(), PhoneError> {
        let buf = data.to_vec().into();
        self.ep_out
            .transfer_blocking(buf, self.timeout)
            .into_result()
            .map(|_| ())
            .map_err(|e| PhoneError::Session(format!("MTP USB write failed: {e}")))
    }

    fn read_packet(&mut self, max_len: usize) -> Result<Vec<u8>, PhoneError> {
        let pkt = self.ep_in.max_packet_size().max(64);
        let aligned = max_len.max(pkt).div_ceil(pkt) * pkt;
        let buf = self.ep_in.allocate(aligned);
        let out = self
            .ep_in
            .transfer_blocking(buf, self.timeout)
            .into_result()
            .map_err(|e| PhoneError::Session(format!("MTP USB read failed: {e}")))?;
        Ok(out.into_vec())
    }
}

#[derive(Default)]
struct State {
    candidates: BTreeMap<String, Candidate>,
    /// `(device_id, item_id)` -> MTP `ObjectHandle` from the last `list_items`.
    handles: HashMap<(String, u64), u32>,
}

/// Discovers Android MTP devices on macOS and performs read-only listing and streaming downloads.
pub(crate) struct MtpManager {
    state: Mutex<State>,
    io_lock: Mutex<()>,
    stop: AtomicBool,
    next_id: AtomicU64,
}

fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl MtpManager {
    pub(crate) fn start(
        on_devices: impl Fn(Vec<PhoneDevice>) + Send + 'static,
        ptp_owns_location: impl Fn(u32) -> bool + Send + 'static,
    ) -> Arc<Self> {
        let manager = Arc::new(Self {
            state: Mutex::new(State::default()),
            io_lock: Mutex::new(()),
            stop: AtomicBool::new(false),
            next_id: AtomicU64::new(1_000_000),
        });
        let worker = Arc::clone(&manager);
        let _ = std::thread::Builder::new()
            .name("kho-mtp-poll".to_string())
            .spawn(move || worker.poll_loop(&on_devices, &ptp_owns_location));
        manager
    }

    pub(crate) fn stop(&self) {
        self.stop.store(true, Ordering::Release);
    }

    fn poll_loop(&self, on_devices: &dyn Fn(Vec<PhoneDevice>), ptp_owns_location: &dyn Fn(u32) -> bool) {
        let mut previous: Vec<PhoneDevice> = Vec::new();
        // Remember unlocked MTP sessions while they stay plugged in so polling does not reopen the session every 2.5s.
        let mut unlocked_cache: HashMap<String, bool> = HashMap::new();

        while !self.stop.load(Ordering::Acquire) {
            // Skip probing while `list_items` or `download` holds `io_lock`.
            if let Ok(_guard) = self.io_lock.try_lock() {
                let discovered = discover_candidates(ptp_owns_location);
                unlocked_cache.retain(|id, _| discovered.contains_key(id));
                let mut devices = Vec::with_capacity(discovered.len());
                for (id, cand) in &discovered {
                    let unlocked = match cand.interface_number {
                        None => false,
                        Some(_) if unlocked_cache.get(id) == Some(&true) => true,
                        Some(iface) => {
                            let ok = probe_unlocked(cand.location_id, iface);
                            unlocked_cache.insert(id.clone(), ok);
                            ok
                        }
                    };
                    devices.push(PhoneDevice {
                        id: id.clone(),
                        name: cand.name.clone(),
                        locked: !unlocked,
                        ready: unlocked,
                        item_count: None,
                        icloud_photos_enabled: false,
                    });
                }
                {
                    let mut st = lock(&self.state);
                    st.candidates = discovered;
                }
                if devices != previous {
                    for dev in &devices {
                        info!("Android/MTP device {:?} ({}), locked={}", dev.name, dev.id, dev.locked);
                    }
                    previous.clone_from(&devices);
                    on_devices(devices);
                }
            }
            let started = std::time::Instant::now();
            while !self.stop.load(Ordering::Acquire) && started.elapsed() < POLL_INTERVAL {
                std::thread::sleep(Duration::from_millis(200));
            }
        }
    }

    pub(crate) fn list_items(&self, device_id: &str, cancel: &AtomicBool) -> Result<Vec<DeviceItem>, PhoneError> {
        let _io = lock(&self.io_lock);
        let cand = lock(&self.state)
            .candidates
            .get(device_id)
            .cloned()
            .ok_or_else(|| PhoneError::DeviceNotFound(device_id.to_string()))?;
        let iface = cand.interface_number.ok_or(PhoneError::Locked)?;
        let dev_info =
            find_usb_device(cand.location_id).ok_or_else(|| PhoneError::DeviceNotFound(device_id.to_string()))?;
        let transport = NusbTransport::open(&dev_info, iface, USB_TIMEOUT)?;
        let mut session = MtpSession::open(transport)?;
        let (items, handles) = session.list_items(&self.next_id, cancel)?;
        let mut st = lock(&self.state);
        st.handles.retain(|(dev, _), _| dev != device_id);
        for (item_id, handle) in handles {
            st.handles.insert((device_id.to_string(), item_id), handle);
        }
        Ok(items)
    }

    pub(crate) fn download(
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
        let _io = lock(&self.io_lock);
        let (cand, handle) = {
            let st = lock(&self.state);
            let cand = st
                .candidates
                .get(device_id)
                .cloned()
                .ok_or_else(|| PhoneError::DeviceNotFound(device_id.to_string()))?;
            let handle = st
                .handles
                .get(&(device_id.to_string(), item.id))
                .copied()
                .ok_or_else(|| PhoneError::ItemNotFound(item.name.clone()))?;
            (cand, handle)
        };
        let iface = cand.interface_number.ok_or(PhoneError::Locked)?;
        let dev_info =
            find_usb_device(cand.location_id).ok_or_else(|| PhoneError::DeviceNotFound(device_id.to_string()))?;
        let transport = NusbTransport::open(&dev_info, iface, USB_TIMEOUT)?;
        let mut session = MtpSession::open(transport)?;

        fs::create_dir_all(directory).map_err(|e| PhoneError::io(directory, e))?;
        let dest = unique_download_path(directory, &item.name);
        match session.download_to_file(handle, item, &dest, cancel, progress) {
            Ok(bytes) if item.size > 0 && bytes != item.size => {
                let _ = fs::remove_file(&dest);
                Err(PhoneError::SizeMismatch {
                    name: item.name.clone(),
                    expected: item.size,
                    received: bytes,
                })
            }
            Ok(_) => Ok(dest),
            Err(err) => {
                let _ = fs::remove_file(&dest);
                Err(err)
            }
        }
    }
}

fn find_usb_device(location_id: u32) -> Option<DeviceInfo> {
    nusb::list_devices()
        .wait()
        .ok()?
        .find(|dev| dev.location_id() == location_id)
}

fn probe_unlocked(location_id: u32, interface_number: u8) -> bool {
    let Some(dev_info) = find_usb_device(location_id) else {
        return false;
    };
    let transport = match NusbTransport::open(&dev_info, interface_number, PROBE_TIMEOUT) {
        Ok(t) => t,
        Err(e) => {
            debug!("MTP probe could not claim interface {interface_number} at 0x{location_id:08x}: {e}");
            return false;
        }
    };
    let Ok(mut session) = MtpSession::open(transport) else {
        return false;
    };
    session.storage_ids().is_ok_and(|ids| !ids.is_empty())
}

fn discover_candidates(ptp_owns_location: &dyn Fn(u32) -> bool) -> BTreeMap<String, Candidate> {
    let mut out = BTreeMap::new();
    let Ok(list) = nusb::list_devices().wait() else {
        return out;
    };
    for dev in list {
        if dev.vendor_id() == APPLE_VID {
            continue;
        }
        let loc = dev.location_id();
        if ptp_owns_location(loc) {
            continue;
        }
        if let Some(iface) = mtp_interface(&dev) {
            let id = make_id(&dev);
            let name = friendly_name(&dev);
            out.insert(
                id,
                Candidate {
                    name,
                    location_id: loc,
                    interface_number: Some(iface),
                },
            );
        } else if is_charge_only_android_phone(&dev) {
            let id = make_id(&dev);
            let name = friendly_name(&dev);
            out.insert(
                id,
                Candidate {
                    name,
                    location_id: loc,
                    interface_number: None,
                },
            );
        }
    }
    out
}

fn mtp_interface(dev: &DeviceInfo) -> Option<u8> {
    let is_android_vid = ANDROID_VENDOR_IDS.contains(&dev.vendor_id());
    for iface in dev.interfaces() {
        let label = iface
            .interface_string()
            .map(str::to_owned)
            .or_else(|| iface.get_interface_string().wait().ok().flatten());
        if let Some(text) = &label
            && text.to_ascii_uppercase().contains("MTP")
        {
            return Some(iface.interface_number());
        }
        // Vendor-specific MTP interface on Android OEMs that omit the iInterface string: class 0xFF, not ADB
        // (0xFF/0x42/0x01) and not Fastboot (0xFF/0x42/0x03).
        if is_android_vid
            && iface.class() == 0xFF
            && !(iface.subclass() == 0x42 && matches!(iface.protocol(), 0x01 | 0x03))
            && matches!(iface.subclass(), 0xFF | 0x00)
            && has_bulk_in_and_out(dev, iface.interface_number())
        {
            return Some(iface.interface_number());
        }
    }
    None
}

fn has_bulk_in_and_out(dev: &DeviceInfo, iface_num: u8) -> bool {
    let Ok(handle) = dev.open().wait() else {
        return false;
    };
    let Ok(cfg) = handle.active_configuration() else {
        return false;
    };
    for group in cfg.interfaces() {
        if group.interface_number() != iface_num {
            continue;
        }
        let desc = group.first_alt_setting();
        let has_in = desc
            .endpoints()
            .any(|ep| ep.transfer_type() == TransferType::Bulk && ep.direction() == Direction::In);
        let has_out = desc
            .endpoints()
            .any(|ep| ep.transfer_type() == TransferType::Bulk && ep.direction() == Direction::Out);
        if has_in && has_out {
            return true;
        }
    }
    false
}

/// Detects an Android phone plugged in with ADB or Android Open Accessory active while MTP/PTP file transfer has
/// not been enabled yet, so the UI can prompt the owner to switch USB mode to "Truyền tệp". Never matches USB
/// drives (`0x08`), HID (`0x03`), audio (`0x01`) or hubs (`0x09`).
fn is_charge_only_android_phone(dev: &DeviceInfo) -> bool {
    if !ANDROID_VENDOR_IDS.contains(&dev.vendor_id()) {
        return false;
    }
    let has_peripheral_class = dev
        .interfaces()
        .any(|i| matches!(i.class(), 0x01 | 0x03 | 0x06 | 0x07 | 0x08 | 0x09 | 0x0E | 0xE0));
    if has_peripheral_class {
        return false;
    }
    let has_adb = dev
        .interfaces()
        .any(|i| i.class() == 0xFF && i.subclass() == 0x42 && i.protocol() == 0x01);
    let is_aoa = dev.vendor_id() == 0x18D1 && (0x2D00..=0x2D05).contains(&dev.product_id());
    has_adb || is_aoa
}

fn make_id(dev: &DeviceInfo) -> String {
    match dev.serial_number().map(str::trim).filter(|s| !s.is_empty()) {
        Some(serial) => format!("{MTP_ID_PREFIX}{serial}"),
        None => format!("{MTP_ID_PREFIX}usb-{:08x}", dev.location_id()),
    }
}

fn friendly_name(dev: &DeviceInfo) -> String {
    let product = dev.product_string().map(str::trim).filter(|s| !s.is_empty());
    let vendor = dev.manufacturer_string().map(str::trim).filter(|s| !s.is_empty());
    match (vendor, product) {
        (Some(v), Some(p)) if p.to_ascii_lowercase().starts_with(&v.to_ascii_lowercase()) => p.to_string(),
        (Some(v), Some(p)) if !p.eq_ignore_ascii_case("android") => format!("{v} {p}"),
        (_, Some(p)) => p.to_string(),
        (Some(v), None) => format!("{v} Android"),
        (None, None) => {
            warn!(
                "MTP device 0x{:04x}:0x{:04x} reported no product string",
                dev.vendor_id(),
                dev.product_id()
            );
            "Điện thoại Android".to_string()
        }
    }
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
