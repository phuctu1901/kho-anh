//! Live folder watcher on Windows through overlapped `ReadDirectoryChangesW`.
//!
//! One background reader per reachable library root receives change records, feeds them into the shared
//! `Debounce` queue and reconciles quiet paths with the index. Because Windows does not expose a persistent
//! unprivileged event journal across unmounts or restarts, each newly attached root runs one low-priority
//! background comparison (`CatchUp::FullScan`) while live changes are already tracked.

use std::{
    collections::HashSet,
    ffi::OsString,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::Ordering,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::JoinHandle,
    time::{Duration, Instant},
};

use windows::{
    Win32::{
        Foundation::{CloseHandle, ERROR_IO_PENDING, HANDLE, WAIT_OBJECT_0},
        Storage::FileSystem::{
            CreateFileW, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OVERLAPPED, FILE_LIST_DIRECTORY,
            FILE_NOTIFY_CHANGE_DIR_NAME, FILE_NOTIFY_CHANGE_FILE_NAME, FILE_NOTIFY_CHANGE_LAST_WRITE,
            FILE_NOTIFY_CHANGE_SIZE, FILE_NOTIFY_INFORMATION, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
            OPEN_EXISTING, ReadDirectoryChangesW,
        },
        System::{
            IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED},
            Threading::{CreateEventW, INFINITE, ResetEvent, SetEvent, WaitForMultipleObjects},
        },
    },
    core::{HRESULT, PCWSTR},
};

use super::{
    Msg, Watch, WatchStatus,
    debounce::{self, Debounce, Kind},
    lock,
};
use crate::{
    db::now_local,
    library::Library,
    model::{CatchUp, IndexStage, LibraryChanged},
    scan,
};

const TICK: Duration = Duration::from_millis(200);
const ROOTS_INTERVAL: Duration = Duration::from_secs(2);
const SAFETY_NET_INTERVAL: Duration = Duration::from_secs(600);
const EMIT_INTERVAL: Duration = Duration::from_secs(1);
const DAY_SECONDS: i64 = 24 * 60 * 60;
const NOTIFY_BUFFER_U32S: usize = 16 * 1024;

#[derive(Clone, Copy)]
struct SendHandle(HANDLE);

// SAFETY: Win32 event and file handles are process-wide kernel handles safe to signal/close across threads.
unsafe impl Send for SendHandle {}
// SAFETY: Signaling an event handle with `SetEvent` is thread-safe in Win32.
unsafe impl Sync for SendHandle {}

struct OwnedHandle(HANDLE);

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: owned kernel handle not closed elsewhere.
            let _ = unsafe { CloseHandle(self.0) };
        }
    }
}

struct RootStream {
    stop_event: OwnedHandle,
    reader: Option<JoinHandle<()>>,
}

impl Drop for RootStream {
    fn drop(&mut self) {
        // SAFETY: `self.stop_event` is a valid manual-reset event handle created by `CreateEventW`.
        let _ = unsafe { SetEvent(self.stop_event.0) };
        if let Some(reader) = self.reader.take() {
            let _ = reader.join();
        }
    }
}

struct Watched {
    root: String,
    root_path: PathBuf,
    generation: u64,
    _stream: RootStream,
    phase: CatchUp,
    scan_needed: bool,
    debounce: Debounce,
}

struct Service {
    library: Arc<Library>,
    sender: Sender<Msg>,
    watched: Vec<Watched>,
    generation: u64,
    marked_offline: HashSet<String>,
    check_roots: bool,
    launched: bool,
    roots_checked: Option<Instant>,
    safety_checked: Instant,
    emitted: Instant,
    outbox: LibraryChanged,
    last_change_at: Option<String>,
}

pub(super) fn start(library: &Arc<Library>) {
    let mut thread = lock(&library.watch.thread);
    if thread.is_some() {
        return;
    }
    library.watch.stop.store(false, Ordering::Release);
    let (sender, receiver) = mpsc::channel();
    *lock(&library.watch.wake) = Some(sender.clone());
    let service_library = Arc::clone(library);
    let spawned = std::thread::Builder::new()
        .name("kho-watch".to_string())
        .spawn(move || Service::new(service_library, sender).run(&receiver));
    match spawned {
        Ok(handle) => *thread = Some(handle),
        Err(e) => log::error!("Cannot start the Windows folder watcher: {e}"),
    }
}

fn unix_now() -> i64 {
    chrono::Utc::now().timestamp()
}

fn full_scan_due(full_scan_at: Option<i64>, now: i64, full_scan_days: u32) -> bool {
    full_scan_at.is_none_or(|at| now.saturating_sub(at) >= i64::from(full_scan_days) * DAY_SECONDS || at > now)
}

fn merge(outbox: &mut LibraryChanged, changes: &scan::Changes) {
    outbox.added.extend(&changes.added);
    outbox.changed.extend(&changes.changed);
    outbox.removed.extend(&changes.removed);
    let removed: HashSet<i64> = outbox.removed.iter().copied().collect();
    let added: HashSet<i64> = outbox.added.iter().copied().collect();
    outbox.added.retain(|id| !removed.contains(id));
    outbox.changed.retain(|id| !removed.contains(id) && !added.contains(id));
    for ids in [&mut outbox.added, &mut outbox.changed, &mut outbox.removed] {
        ids.sort_unstable();
        ids.dedup();
    }
}

impl Service {
    fn new(library: Arc<Library>, sender: Sender<Msg>) -> Self {
        let now = Instant::now();
        let last_change_at = library.db.last_change_at().unwrap_or_default();
        Self {
            library,
            sender,
            watched: Vec::new(),
            generation: 0,
            marked_offline: HashSet::new(),
            check_roots: true,
            launched: false,
            roots_checked: None,
            safety_checked: now,
            emitted: now,
            outbox: LibraryChanged::default(),
            last_change_at,
        }
    }

    fn watch(&self) -> &Watch {
        &self.library.watch
    }

    fn run(mut self, receiver: &Receiver<Msg>) {
        while !self.watch().stop.load(Ordering::Acquire) {
            match receiver.recv_timeout(TICK) {
                Ok(message) => {
                    self.handle(message);
                    while let Ok(message) = receiver.try_recv() {
                        self.handle(message);
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            self.tick();
        }
        self.emit(true);
        self.watched.clear();
        self.publish();
        *lock(&self.watch().wake) = None;
    }

    fn handle(&mut self, message: Msg) {
        let Msg::WinPaths {
            root,
            generation,
            paths,
            overflow,
        } = message
        else {
            self.check_roots = true;
            return;
        };
        let Some(watched) = self
            .watched
            .iter_mut()
            .find(|w| w.root == root && w.generation == generation)
        else {
            return;
        };
        let now = Instant::now();
        if overflow {
            watched.debounce.touch(watched.root_path.clone(), Kind::Dir, now, None);
            return;
        }
        for path in paths {
            if path == watched.root_path {
                watched.debounce.touch(path, Kind::Dir, now, None);
                continue;
            }
            if !scan::is_visible(&watched.root_path, &path) {
                continue;
            }
            if path.is_dir() {
                watched.debounce.touch(path, Kind::Dir, now, None);
            } else if scan::kind_of(&path).is_some() {
                let sample = debounce::sample(&path);
                watched.debounce.touch(path, Kind::File, now, sample);
            } else if !path.exists() && path.extension().is_none() {
                watched.debounce.touch(path, Kind::Dir, now, None);
            }
        }
    }

    fn tick(&mut self) {
        let now = Instant::now();
        if self.check_roots
            || self
                .roots_checked
                .is_none_or(|at| now.duration_since(at) >= ROOTS_INTERVAL)
        {
            self.check_roots = false;
            self.roots_checked = Some(now);
            self.sync_roots();
        }
        if now.duration_since(self.safety_checked) >= SAFETY_NET_INTERVAL {
            self.safety_checked = now;
            self.check_safety_net();
        }
        self.accept_scans();
        self.request_scans();
        self.apply_ready(now);
        self.emit(false);
        self.publish();
        if !self.launched {
            self.launched = true;
            if self.watched.iter().all(|w| !w.scan_needed) {
                self.follow_up(true);
            }
        }
    }

    fn sync_roots(&mut self) {
        let roots = match self.library.db.roots() {
            Ok(roots) => roots,
            Err(e) => {
                log::error!("Cannot read the library folders: {e}");
                return;
            }
        };
        let mut kept = Vec::with_capacity(self.watched.len());
        for watched in std::mem::take(&mut self.watched) {
            if roots.contains(&watched.root) && watched.root_path.is_dir() {
                kept.push(watched);
            } else {
                log::info!("No longer watching {}", watched.root);
            }
        }
        self.watched = kept;
        for root in &roots {
            if self.watched.iter().any(|w| &w.root == root) {
                continue;
            }
            let root_path = PathBuf::from(root);
            if root_path.is_dir() {
                self.marked_offline.remove(root);
                self.start_watching(root, root_path);
            } else if self.marked_offline.insert(root.clone()) {
                match scan::mark_root_offline(&self.library.db, root) {
                    Ok(rows) => log::info!("{root} is not reachable, {rows} photos marked offline"),
                    Err(e) => log::error!("Cannot mark {root} offline: {e}"),
                }
            }
        }
    }

    fn start_watching(&mut self, root: &str, root_path: PathBuf) {
        self.generation += 1;
        let Some(stream) = open_root_stream(root, &root_path, self.generation, self.sender.clone()) else {
            log::warn!("Cannot watch {root} on Windows; will retry");
            return;
        };
        log::info!("Watching {root} with ReadDirectoryChangesW");
        let settle_ms = self.watch().settle_ms.load(Ordering::Acquire);
        self.watched.push(Watched {
            root: root.to_string(),
            root_path,
            generation: self.generation,
            _stream: stream,
            phase: CatchUp::FullScan,
            scan_needed: true,
            debounce: Debounce::new(Duration::from_millis(settle_ms)),
        });
    }

    fn check_safety_net(&mut self) {
        let days = self
            .library
            .db
            .full_scan_interval_days()
            .unwrap_or(crate::db::DEFAULT_FULL_SCAN_DAYS);
        let now = unix_now();
        for watched in &mut self.watched {
            if watched.scan_needed {
                continue;
            }
            let scanned_at = self
                .library
                .db
                .watch_root(&watched.root)
                .ok()
                .flatten()
                .and_then(|w| w.full_scan_at);
            if full_scan_due(scanned_at, now, days) {
                watched.scan_needed = true;
                watched.phase = CatchUp::FullScan;
            }
        }
    }

    fn accept_scans(&mut self) {
        let finished = std::mem::take(&mut *lock(&self.watch().finished));
        for done in finished {
            for watched in &mut self.watched {
                if watched.scan_needed && done.walked.contains(&watched.root) {
                    watched.scan_needed = false;
                    watched.phase = CatchUp::None;
                }
            }
        }
    }

    fn request_scans(&self) {
        let roots: Vec<String> = self
            .watched
            .iter()
            .filter(|w| w.scan_needed)
            .map(|w| w.root.clone())
            .collect();
        if !roots.is_empty() {
            self.library.start_scan(Some(roots));
        }
    }

    fn apply_ready(&mut self, now: Instant) {
        if self.library.cleanup.organizing() {
            return;
        }
        for index in 0..self.watched.len() {
            let Some(watched) = self.watched.get_mut(index) else {
                continue;
            };
            if watched.scan_needed || !watched.debounce.has_quiet(now) {
                continue;
            }
            if self.library.running.swap(true, Ordering::AcqRel) {
                return;
            }
            if self.library.cleanup.organizing() {
                self.library.running.store(false, Ordering::Release);
                return;
            }
            let ready = watched.debounce.take_ready(now, &debounce::sample);
            let root = watched.root.clone();
            self.publish();
            let mut files = Vec::new();
            let mut dirs = Vec::new();
            for (path, kind) in ready {
                match kind {
                    Kind::File => files.push(path),
                    Kind::Dir => dirs.push(path),
                }
            }
            let applied = if files.is_empty() && dirs.is_empty() {
                Ok(scan::Changes::default())
            } else {
                self.library.apply_watched(&root, &files, &dirs)
            };
            self.library.running.store(false, Ordering::Release);
            self.library.report(IndexStage::Idle, 0, 0);
            match applied {
                Ok(changes) if changes.is_empty() => {}
                Ok(changes) => self.applied(&root, &changes),
                Err(e) => {
                    log::error!("Cannot apply changes in {root}: {e}");
                    if let Some(watched) = self.watched.get_mut(index) {
                        watched.scan_needed = true;
                        watched.phase = CatchUp::FullScan;
                    }
                }
            }
        }
    }

    fn applied(&mut self, root: &str, changes: &scan::Changes) {
        log::info!(
            "{root}: {} added, {} changed, {} removed",
            changes.added.len(),
            changes.changed.len(),
            changes.removed.len()
        );
        merge(&mut self.outbox, changes);
        let at = now_local();
        if let Err(e) = self.library.db.set_last_change_at(&at) {
            log::warn!("Cannot record the time of the last change: {e}");
        }
        self.last_change_at = Some(at);
        self.follow_up(!changes.stored.is_empty());
    }

    fn follow_up(&self, new_pictures: bool) {
        if new_pictures && self.library.ml.models_ready() {
            self.library.start_ml();
        }
        self.library.maybe_auto_backup();
    }

    fn emit(&mut self, force: bool) {
        let empty = self.outbox.added.is_empty() && self.outbox.changed.is_empty() && self.outbox.removed.is_empty();
        if empty || (!force && self.emitted.elapsed() < EMIT_INTERVAL) {
            return;
        }
        self.emitted = Instant::now();
        let changed = std::mem::take(&mut self.outbox);
        if let Some(listener) = lock(&self.watch().listener).as_ref() {
            listener(&changed);
        }
    }

    fn publish(&self) {
        let catch_up = if self.watched.iter().any(|w| w.phase == CatchUp::FullScan) {
            CatchUp::FullScan
        } else {
            CatchUp::None
        };
        let status = WatchStatus {
            watching: self.watched.iter().map(|w| w.root.clone()).collect(),
            pending: self.watched.iter().map(|w| w.debounce.len() as u64).sum(),
            last_change_at: self.last_change_at.clone(),
            catch_up,
        };
        let changed = {
            let mut current = lock(&self.watch().status);
            let changed = *current != status;
            *current = status;
            changed
        };
        if changed {
            self.library.notify();
        }
    }
}

fn open_root_stream(root: &str, root_path: &Path, generation: u64, sender: Sender<Msg>) -> Option<RootStream> {
    let wide: Vec<u16> = root_path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    // SAFETY: `wide` is NUL-terminated UTF-16; opens the directory with full sharing so Explorer and eject work.
    let dir_handle = unsafe {
        CreateFileW(
            PCWSTR(wide.as_ptr()),
            FILE_LIST_DIRECTORY.0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            None,
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED,
            None,
        )
    }
    .ok()?;
    let dir_handle = OwnedHandle(dir_handle);

    // SAFETY: creates an unnamed manual-reset event handle.
    let stop_raw = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }.ok()?;
    let stop_event = OwnedHandle(stop_raw);
    let stop_send = SendHandle(stop_raw);
    let dir_send = SendHandle(dir_handle.0);
    // Ownership of `dir_handle` moves into the reader thread so it closes after `CancelIoEx`.
    std::mem::forget(dir_handle);

    let root_name = root.to_string();
    let base_path = root_path.to_path_buf();
    let reader = std::thread::Builder::new()
        .name("kho-watch-win".to_string())
        .spawn(move || read_changes_loop(dir_send, stop_send, &root_name, &base_path, generation, &sender))
        .ok()?;
    Some(RootStream {
        stop_event,
        reader: Some(reader),
    })
}

fn read_changes_loop(
    dir_send: SendHandle,
    stop_send: SendHandle,
    root: &str,
    root_path: &Path,
    generation: u64,
    sender: &Sender<Msg>,
) {
    let dir = OwnedHandle(dir_send.0);
    // SAFETY: creates an unnamed manual-reset event for overlapped directory notifications.
    let Ok(io_raw) = (unsafe { CreateEventW(None, true, false, PCWSTR::null()) }) else {
        return;
    };
    let io_event = OwnedHandle(io_raw);
    let filter = FILE_NOTIFY_CHANGE_FILE_NAME
        | FILE_NOTIFY_CHANGE_DIR_NAME
        | FILE_NOTIFY_CHANGE_SIZE
        | FILE_NOTIFY_CHANGE_LAST_WRITE;
    let mut buffer = vec![0_u32; NOTIFY_BUFFER_U32S];

    loop {
        // SAFETY: resets our manual-reset `io_event` before issuing a new overlapped read.
        let _ = unsafe { ResetEvent(io_event.0) };
        let mut overlapped = OVERLAPPED {
            hEvent: io_event.0,
            ..Default::default()
        };
        // SAFETY: `buffer` is 4-byte aligned (`Vec<u32>`, required by `FILE_NOTIFY_INFORMATION`) and lives
        // across the overlapped wait or `CancelIoEx` below.
        let issued = unsafe {
            ReadDirectoryChangesW(
                dir.0,
                buffer.as_mut_ptr().cast(),
                (buffer.len() * size_of::<u32>()) as u32,
                true,
                filter,
                None,
                Some(&raw mut overlapped),
                None,
            )
        };
        if let Err(err) = issued
            && err.code() != HRESULT::from_win32(ERROR_IO_PENDING.0)
        {
            let _ = sender.send(Msg::Wake);
            break;
        }

        let handles = [io_event.0, stop_send.0];
        // SAFETY: both event handles are valid for the duration of this wait.
        let waited = unsafe { WaitForMultipleObjects(&handles, false, INFINITE) };
        if waited != WAIT_OBJECT_0 {
            // Stop requested (or wait error): cancel pending overlapped I/O and wait for completion before
            // `buffer` and `overlapped` drop out of scope.
            // SAFETY: cancels pending overlapped request on `dir.0` matching `overlapped`.
            let _ = unsafe { CancelIoEx(dir.0, Some(&raw const overlapped)) };
            let mut ignored = 0_u32;
            // SAFETY: waits for the cancelled I/O to release `buffer` and `overlapped`.
            let _ = unsafe { GetOverlappedResult(dir.0, &raw const overlapped, &raw mut ignored, true) };
            break;
        }

        let mut bytes = 0_u32;
        // SAFETY: `io_event` signaled, so retrieving the overlapped byte count is valid.
        let Ok(()) = (unsafe { GetOverlappedResult(dir.0, &raw const overlapped, &raw mut bytes, false) }) else {
            let _ = sender.send(Msg::Wake);
            break;
        };
        let byte_slice =
            // SAFETY: `buffer` holds `buffer.len() * 4` initialized bytes.
            unsafe { std::slice::from_raw_parts(buffer.as_ptr().cast::<u8>(), buffer.len() * size_of::<u32>()) };
        let (paths, overflow) = parse_notify_records(root_path, byte_slice, bytes as usize);
        if (overflow || !paths.is_empty())
            && sender
                .send(Msg::WinPaths {
                    root: root.to_string(),
                    generation,
                    paths,
                    overflow,
                })
                .is_err()
        {
            break;
        }
    }
}

fn parse_notify_records(root_path: &Path, buffer: &[u8], bytes: usize) -> (Vec<PathBuf>, bool) {
    if bytes == 0 {
        return (Vec::new(), true);
    }
    let valid = buffer.get(..bytes.min(buffer.len())).unwrap_or_default();
    let mut paths = Vec::new();
    let mut offset = 0_usize;
    let header_bytes = 12_usize; // NextEntryOffset (u32) + Action (u32) + FileNameLength (u32)
    while let Some(rest) = valid.get(offset..) {
        if rest.len() < size_of::<FILE_NOTIFY_INFORMATION>() {
            break;
        }
        let next = u32::from_ne_bytes(rest.get(0..4).and_then(|s| s.try_into().ok()).unwrap_or_default()) as usize;
        let name_bytes =
            u32::from_ne_bytes(rest.get(8..12).and_then(|s| s.try_into().ok()).unwrap_or_default()) as usize;
        if let Some(raw_name) = rest.get(header_bytes..header_bytes.saturating_add(name_bytes)) {
            let utf16: Vec<u16> = raw_name
                .as_chunks::<2>()
                .0
                .iter()
                .copied()
                .map(u16::from_ne_bytes)
                .collect();
            if !utf16.is_empty() {
                let rel = OsString::from_wide(&utf16);
                paths.push(root_path.join(rel));
            }
        }
        if next == 0 {
            break;
        }
        offset = offset.saturating_add(next);
    }
    (paths, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_chained_notify_records_and_overflow() {
        let root = Path::new(r"D:\Photos");
        assert_eq!(parse_notify_records(root, &[], 0), (Vec::new(), true));

        let make_entry = |next: u32, name: &str| {
            let wide: Vec<u16> = name.encode_utf16().collect();
            let mut bytes = Vec::new();
            bytes.extend_from_slice(&next.to_ne_bytes());
            bytes.extend_from_slice(&1_u32.to_ne_bytes());
            bytes.extend_from_slice(&((wide.len() * 2) as u32).to_ne_bytes());
            for unit in wide {
                bytes.extend_from_slice(&unit.to_ne_bytes());
            }
            while !bytes.len().is_multiple_of(4) {
                bytes.push(0);
            }
            bytes
        };
        let mut first = make_entry(0, r"2024\a.jpg");
        let first_len = first.len() as u32;
        first[0..4].copy_from_slice(&first_len.to_ne_bytes());
        let second = make_entry(0, r"2024\b.heic");
        let combined = [first, second].concat();
        let (paths, overflow) = parse_notify_records(root, &combined, combined.len());
        assert!(!overflow);
        assert_eq!(paths, vec![root.join(r"2024\a.jpg"), root.join(r"2024\b.heic")]);
    }
}
