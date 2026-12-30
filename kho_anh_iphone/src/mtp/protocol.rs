//! Pure-Rust PIMA 15740 / MTP Bulk-Only container framing, dataset decoding and read-only session operations.

use std::{
    fs::OpenOptions,
    io::Write,
    path::Path,
    sync::atomic::{AtomicBool, AtomicU64, Ordering},
};

use chrono::{DateTime, FixedOffset, Local, NaiveDate, TimeZone};

use crate::{
    DeviceItem, ItemKind, PhoneError,
    folders::{honours_nomedia, is_nomedia_file, should_descend_folder},
};

const HEADER_LEN: usize = 12;
const CONTAINER_COMMAND: u16 = 1;
const CONTAINER_DATA: u16 = 2;
const CONTAINER_RESPONSE: u16 = 3;

const OP_OPEN_SESSION: u16 = 0x1002;
const OP_CLOSE_SESSION: u16 = 0x1003;
const OP_GET_STORAGE_IDS: u16 = 0x1004;
const OP_GET_STORAGE_INFO: u16 = 0x1005;
const OP_GET_OBJECT_HANDLES: u16 = 0x1007;
const OP_GET_OBJECT_INFO: u16 = 0x1008;
const OP_GET_OBJECT: u16 = 0x1009;
const OP_GET_OBJECT_PROP_VALUE: u16 = 0x9803;
const OP_GET_PARTIAL_OBJECT_64: u16 = 0x95C1;

const RESP_OK: u16 = 0x2001;
const RESP_SESSION_ALREADY_OPEN: u16 = 0x201E;

const FORMAT_ASSOCIATION: u16 = 0x3001;
const PROP_OBJECT_SIZE: u32 = 0xDC04;
const ROOT_PARENT: u32 = 0xFFFF_FFFF;
const READ_CHUNK: usize = 256 * 1024;
const PARTIAL_CHUNK: u32 = 4 * 1024 * 1024;
/// Cap in-memory metadata datasets at 64 MiB so a malformed device header cannot exhaust memory.
const MAX_METADATA_BYTES: usize = 64 * 1024 * 1024;

/// USB Bulk-IN / Bulk-OUT packet seam; mocked in unit tests.
pub(crate) trait MtpTransport {
    fn write_packet(&mut self, data: &[u8]) -> Result<(), PhoneError>;
    fn read_packet(&mut self, max_len: usize) -> Result<Vec<u8>, PhoneError>;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct ContainerHeader {
    length: u32,
    kind: u16,
    code: u16,
    tx_id: u32,
}

impl ContainerHeader {
    fn parse(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < HEADER_LEN {
            return None;
        }
        let u32_at = |i: usize| Some(u32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?));
        let u16_at = |i: usize| Some(u16::from_le_bytes(bytes.get(i..i + 2)?.try_into().ok()?));
        Some(Self {
            length: u32_at(0)?,
            kind: u16_at(4)?,
            code: u16_at(6)?,
            tx_id: u32_at(8)?,
        })
    }
}

fn encode_command(op: u16, tx_id: u32, params: &[u32]) -> Vec<u8> {
    let len = HEADER_LEN + params.len() * 4;
    let mut out = Vec::with_capacity(len);
    out.extend_from_slice(&(len as u32).to_le_bytes());
    out.extend_from_slice(&CONTAINER_COMMAND.to_le_bytes());
    out.extend_from_slice(&op.to_le_bytes());
    out.extend_from_slice(&tx_id.to_le_bytes());
    for param in params {
        out.extend_from_slice(&param.to_le_bytes());
    }
    out
}

#[derive(Debug)]
struct ObjectMeta {
    format: u16,
    compressed_size: u32,
    name: String,
    created: Option<i64>,
    modified: Option<i64>,
}

/// An open read-only MTP session (`SessionID = 1`).
pub(crate) struct MtpSession<T: MtpTransport> {
    transport: T,
    tx_id: u32,
    open: bool,
}

impl<T: MtpTransport> MtpSession<T> {
    pub(crate) fn open(mut transport: T) -> Result<Self, PhoneError> {
        let first = Self::raw_no_data(&mut transport, OP_OPEN_SESSION, 0, &[1])?;
        if first == RESP_SESSION_ALREADY_OPEN {
            let _ = Self::raw_no_data(&mut transport, OP_CLOSE_SESSION, 0, &[]);
            let second = Self::raw_no_data(&mut transport, OP_OPEN_SESSION, 0, &[1])?;
            if second != RESP_OK {
                return Err(PhoneError::Session(format!("MTP OpenSession refused: 0x{second:04X}")));
            }
        } else if first != RESP_OK {
            return Err(PhoneError::Session(format!("MTP OpenSession failed: 0x{first:04X}")));
        }
        Ok(Self {
            transport,
            tx_id: 1,
            open: true,
        })
    }

    fn next_tx(&mut self) -> u32 {
        let id = self.tx_id;
        self.tx_id = self.tx_id.wrapping_add(1).max(1);
        id
    }

    fn raw_no_data(transport: &mut T, op: u16, tx_id: u32, params: &[u32]) -> Result<u16, PhoneError> {
        let cmd = encode_command(op, tx_id, params);
        transport.write_packet(&cmd)?;
        loop {
            let pkt = transport.read_packet(512)?;
            let Some(hdr) = ContainerHeader::parse(&pkt) else {
                return Err(PhoneError::Session("truncated MTP response header".to_string()));
            };
            if hdr.kind == CONTAINER_RESPONSE {
                return Ok(hdr.code);
            }
        }
    }

    /// Executes a read command that returns a bounded metadata payload followed by a response container.
    fn transact_data(&mut self, op: u16, params: &[u32]) -> Result<(u16, Vec<u8>), PhoneError> {
        let tx = self.next_tx();
        let cmd = encode_command(op, tx, params);
        self.transport.write_packet(&cmd)?;

        let first = self.transport.read_packet(READ_CHUNK)?;
        let Some(hdr) = ContainerHeader::parse(&first) else {
            return Err(PhoneError::Session("truncated MTP container header".to_string()));
        };
        if hdr.kind == CONTAINER_RESPONSE {
            return Ok((hdr.code, Vec::new()));
        }
        if hdr.kind != CONTAINER_DATA {
            return Err(PhoneError::Session(format!(
                "unexpected MTP container kind {}",
                hdr.kind
            )));
        }
        let expected_payload = (hdr.length as usize).saturating_sub(HEADER_LEN);
        if expected_payload > MAX_METADATA_BYTES {
            return Err(PhoneError::Session(format!(
                "MTP metadata payload too large ({expected_payload} bytes)"
            )));
        }
        let mut payload = Vec::with_capacity(expected_payload);
        if let Some(initial) = first.get(HEADER_LEN..) {
            let take = initial.len().min(expected_payload);
            payload.extend_from_slice(initial.get(..take).unwrap_or_default());
        }
        // Note: Android's f_mtp gadget driver often sends the 12-byte Data header as its own short packet first,
        // then sends the payload in subsequent bulk packets until `expected_payload` bytes have arrived.
        while payload.len() < expected_payload {
            let chunk = self.transport.read_packet(READ_CHUNK)?;
            if chunk.is_empty() {
                break;
            }
            // If the device aborted early and sent a Response packet, surface its code.
            if chunk.len() >= HEADER_LEN
                && payload.is_empty()
                && let Some(resp) = ContainerHeader::parse(&chunk)
                && resp.kind == CONTAINER_RESPONSE
            {
                return Ok((resp.code, Vec::new()));
            }
            let remaining = expected_payload - payload.len();
            let take = chunk.len().min(remaining);
            payload.extend_from_slice(chunk.get(..take).unwrap_or_default());
        }

        let code = self.read_response()?;
        Ok((code, payload))
    }

    fn read_response(&mut self) -> Result<u16, PhoneError> {
        loop {
            let pkt = self.transport.read_packet(512)?;
            let Some(hdr) = ContainerHeader::parse(&pkt) else {
                return Err(PhoneError::Session("truncated MTP response packet".to_string()));
            };
            if hdr.kind == CONTAINER_RESPONSE {
                return Ok(hdr.code);
            }
        }
    }

    pub(crate) fn storage_ids(&mut self) -> Result<Vec<u32>, PhoneError> {
        let (code, data) = self.transact_data(OP_GET_STORAGE_IDS, &[])?;
        if code != RESP_OK {
            return Err(PhoneError::Session(format!("MTP GetStorageIDs failed: 0x{code:04X}")));
        }
        parse_u32_array(&data).ok_or_else(|| PhoneError::Session("malformed MTP StorageID array".to_string()))
    }

    pub(crate) fn storage_label(&mut self, storage_id: u32, idx: usize) -> String {
        let Ok((code, data)) = self.transact_data(OP_GET_STORAGE_INFO, &[storage_id]) else {
            return format!("storage-{idx}");
        };
        if code != RESP_OK {
            return format!("storage-{idx}");
        }
        parse_storage_description(&data)
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| format!("storage-{idx}"))
    }

    fn object_handles(&mut self, storage_id: u32, parent: u32) -> Result<Vec<u32>, PhoneError> {
        let (code, data) = self.transact_data(OP_GET_OBJECT_HANDLES, &[storage_id, 0, parent])?;
        if code != RESP_OK {
            return Ok(Vec::new());
        }
        Ok(parse_u32_array(&data).unwrap_or_default())
    }

    fn object_info(&mut self, handle: u32) -> Result<Option<ObjectMeta>, PhoneError> {
        let (code, data) = self.transact_data(OP_GET_OBJECT_INFO, &[handle])?;
        if code != RESP_OK {
            return Ok(None);
        }
        Ok(parse_object_info(&data))
    }

    fn object_size_64(&mut self, handle: u32, fallback: u32) -> u64 {
        if fallback != u32::MAX {
            return u64::from(fallback);
        }
        if let Ok((RESP_OK, data)) = self.transact_data(OP_GET_OBJECT_PROP_VALUE, &[handle, PROP_OBJECT_SIZE])
            && let Some(bytes) = data.get(..8).and_then(|s| s.try_into().ok())
        {
            return u64::from_le_bytes(bytes);
        }
        u64::from(fallback)
    }

    /// Walks all unlocked storages on the phone, filtering out Android app/cache/`.nomedia` directories.
    pub(crate) fn list_items(
        &mut self,
        next_id: &AtomicU64,
        cancel: &AtomicBool,
    ) -> Result<(Vec<DeviceItem>, Vec<(u64, u32)>), PhoneError> {
        let storages = self.storage_ids()?;
        if storages.is_empty() {
            return Err(PhoneError::Locked);
        }
        let multi = storages.len() > 1;
        let mut items = Vec::new();
        let mut handles = Vec::new();
        for (idx, &storage_id) in storages.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                return Err(PhoneError::Cancelled);
            }
            let prefix = if multi {
                self.storage_label(storage_id, idx)
            } else {
                String::new()
            };
            self.walk_folder(
                storage_id,
                ROOT_PARENT,
                &prefix,
                "",
                next_id,
                cancel,
                &mut items,
                &mut handles,
            )?;
        }
        Ok((items, handles))
    }

    #[expect(clippy::too_many_arguments, reason = "recursive MTP directory walk")]
    fn walk_folder(
        &mut self,
        storage_id: u32,
        parent: u32,
        storage_prefix: &str,
        rel_folder: &str,
        next_id: &AtomicU64,
        cancel: &AtomicBool,
        items: &mut Vec<DeviceItem>,
        handles: &mut Vec<(u64, u32)>,
    ) -> Result<(), PhoneError> {
        if cancel.load(Ordering::Relaxed) {
            return Err(PhoneError::Cancelled);
        }
        let child_handles = self.object_handles(storage_id, parent)?;
        let mut children = Vec::with_capacity(child_handles.len());
        let mut has_nomedia = false;
        for handle in child_handles {
            if cancel.load(Ordering::Relaxed) {
                return Err(PhoneError::Cancelled);
            }
            let Some(info) = self.object_info(handle)? else {
                continue;
            };
            if info.format != FORMAT_ASSOCIATION && is_nomedia_file(&info.name) {
                has_nomedia = true;
            }
            children.push((handle, info));
        }
        if has_nomedia && honours_nomedia(rel_folder) {
            return Ok(());
        }

        let full_folder = match (storage_prefix.is_empty(), rel_folder.is_empty()) {
            (true, _) => rel_folder.to_string(),
            (false, true) => storage_prefix.to_string(),
            (false, false) => format!("{storage_prefix}/{rel_folder}"),
        };

        for (handle, info) in children {
            if info.format == FORMAT_ASSOCIATION {
                if !should_descend_folder(rel_folder, &info.name) {
                    continue;
                }
                let next_rel = if rel_folder.is_empty() {
                    info.name
                } else {
                    format!("{rel_folder}/{}", info.name)
                };
                self.walk_folder(
                    storage_id,
                    handle,
                    storage_prefix,
                    &next_rel,
                    next_id,
                    cancel,
                    items,
                    handles,
                )?;
                continue;
            }
            if info.name.is_empty() || info.name.starts_with('.') {
                continue;
            }
            let size = self.object_size_64(handle, info.compressed_size);
            let kind = ItemKind::from_name(&info.name);
            let id = next_id.fetch_add(1, Ordering::Relaxed);
            handles.push((id, handle));
            items.push(DeviceItem {
                id,
                name: info.name,
                size,
                created: info.created,
                modified: info.modified,
                uti: None,
                folder: full_folder.clone(),
                kind,
                sidecar_of: None,
                paired_raw: None,
            });
        }
        Ok(())
    }

    /// Streams `handle` into `dest`, falling back to `GetPartialObject64` when a >4 GiB object cannot be sent
    /// via `GetObject`.
    pub(crate) fn download_to_file(
        &mut self,
        handle: u32,
        item: &DeviceItem,
        dest: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, PhoneError> {
        match self.stream_full_object(handle, item, dest, cancel, progress) {
            Ok(bytes) => Ok(bytes),
            Err(PhoneError::Cancelled) => Err(PhoneError::Cancelled),
            Err(first_err) if item.size >= u64::from(u32::MAX - HEADER_LEN as u32) => {
                let _ = std::fs::remove_file(dest);
                self.stream_partial_64(handle, item, dest, cancel, progress)
                    .or(Err(first_err))
            }
            Err(err) => Err(err),
        }
    }

    fn stream_full_object(
        &mut self,
        handle: u32,
        item: &DeviceItem,
        dest: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, PhoneError> {
        let tx = self.next_tx();
        let cmd = encode_command(OP_GET_OBJECT, tx, &[handle]);
        self.transport.write_packet(&cmd)?;

        let first = self.transport.read_packet(READ_CHUNK)?;
        let Some(hdr) = ContainerHeader::parse(&first) else {
            return Err(PhoneError::Download {
                name: item.name.clone(),
                message: "truncated MTP data header".to_string(),
            });
        };
        if hdr.kind == CONTAINER_RESPONSE {
            return Err(PhoneError::Download {
                name: item.name.clone(),
                message: format!("MTP GetObject returned 0x{:04X}", hdr.code),
            });
        }
        if hdr.kind != CONTAINER_DATA {
            return Err(PhoneError::Download {
                name: item.name.clone(),
                message: format!("unexpected MTP container kind {}", hdr.kind),
            });
        }
        let target_bytes = if hdr.length == u32::MAX {
            item.size
        } else {
            u64::from(hdr.length.saturating_sub(HEADER_LEN as u32))
        };

        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(|e| PhoneError::io(dest, e))?;
        let mut written = 0_u64;
        if let Some(initial) = first.get(HEADER_LEN..).filter(|s| !s.is_empty()) {
            let take = (target_bytes - written).min(initial.len() as u64) as usize;
            let slice = initial.get(..take).unwrap_or_default();
            file.write_all(slice).map_err(|e| PhoneError::io(dest, e))?;
            written += slice.len() as u64;
            progress(written);
        }
        while written < target_bytes {
            if cancel.load(Ordering::Relaxed) {
                return Err(PhoneError::Cancelled);
            }
            let chunk = self.transport.read_packet(READ_CHUNK)?;
            if chunk.is_empty() {
                break;
            }
            let take = (target_bytes - written).min(chunk.len() as u64) as usize;
            let slice = chunk.get(..take).unwrap_or_default();
            file.write_all(slice).map_err(|e| PhoneError::io(dest, e))?;
            written += slice.len() as u64;
            progress(written);
        }
        file.sync_all().map_err(|e| PhoneError::io(dest, e))?;

        let code = self.read_response()?;
        if code != RESP_OK {
            return Err(PhoneError::Download {
                name: item.name.clone(),
                message: format!("MTP GetObject finished with 0x{code:04X}"),
            });
        }
        Ok(written)
    }

    fn stream_partial_64(
        &mut self,
        handle: u32,
        item: &DeviceItem,
        dest: &Path,
        cancel: &AtomicBool,
        progress: &mut dyn FnMut(u64),
    ) -> Result<u64, PhoneError> {
        let mut file = OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(dest)
            .map_err(|e| PhoneError::io(dest, e))?;
        let mut offset = 0_u64;
        while offset < item.size {
            if cancel.load(Ordering::Relaxed) {
                return Err(PhoneError::Cancelled);
            }
            let want = (item.size - offset).min(u64::from(PARTIAL_CHUNK)) as u32;
            let lo = offset as u32;
            let hi = (offset >> 32) as u32;
            let (code, chunk) = self.transact_data(OP_GET_PARTIAL_OBJECT_64, &[handle, lo, hi, want])?;
            if code != RESP_OK || chunk.is_empty() {
                return Err(PhoneError::Download {
                    name: item.name.clone(),
                    message: format!("MTP GetPartialObject64 failed at {offset}: 0x{code:04X}"),
                });
            }
            file.write_all(&chunk).map_err(|e| PhoneError::io(dest, e))?;
            offset += chunk.len() as u64;
            progress(offset);
        }
        file.sync_all().map_err(|e| PhoneError::io(dest, e))?;
        Ok(offset)
    }
}

impl<T: MtpTransport> Drop for MtpSession<T> {
    fn drop(&mut self) {
        if self.open {
            let tx = self.next_tx();
            let _ = Self::raw_no_data(&mut self.transport, OP_CLOSE_SESSION, tx, &[]);
            self.open = false;
        }
    }
}

fn parse_u32_array(bytes: &[u8]) -> Option<Vec<u32>> {
    let count = u32::from_le_bytes(bytes.get(0..4)?.try_into().ok()?) as usize;
    let body = bytes.get(4..)?;
    if body.len() < count.checked_mul(4)? {
        return None;
    }
    let mut out = Vec::with_capacity(count);
    for idx in 0..count {
        let off = idx * 4;
        out.push(u32::from_le_bytes(body.get(off..off + 4)?.try_into().ok()?));
    }
    Some(out)
}

fn read_ptp_string(bytes: &[u8], pos: usize) -> Option<(String, usize)> {
    let chars = usize::from(*bytes.get(pos)?);
    if chars == 0 {
        return Some((String::new(), pos + 1));
    }
    let byte_len = chars.checked_mul(2)?;
    let raw = bytes.get(pos + 1..pos + 1 + byte_len)?;
    let utf16: Vec<u16> = raw.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes).collect();
    let text = String::from_utf16_lossy(&utf16).trim_end_matches('\0').to_string();
    Some((text, pos + 1 + byte_len))
}

fn parse_storage_description(bytes: &[u8]) -> Option<String> {
    // StorageInfo fixed header before StorageDescription is 26 bytes.
    let (desc, next) = read_ptp_string(bytes, 26)?;
    if !desc.trim().is_empty() {
        return Some(desc.trim().to_string());
    }
    let (label, _) = read_ptp_string(bytes, next)?;
    Some(label.trim().to_string())
}

fn parse_object_info(bytes: &[u8]) -> Option<ObjectMeta> {
    // ObjectInfo fixed header before Filename is 52 bytes (PIMA 15740 Table 22).
    if bytes.len() < 53 {
        return None;
    }
    let format = u16::from_le_bytes(bytes.get(4..6)?.try_into().ok()?);
    let compressed_size = u32::from_le_bytes(bytes.get(8..12)?.try_into().ok()?);
    let (name, next) = read_ptp_string(bytes, 52)?;
    let (capture_raw, next) = read_ptp_string(bytes, next).unwrap_or((String::new(), bytes.len()));
    let (modified_raw, _) = read_ptp_string(bytes, next).unwrap_or((String::new(), bytes.len()));
    Some(ObjectMeta {
        format,
        compressed_size,
        name,
        created: parse_mtp_date(&capture_raw),
        modified: parse_mtp_date(&modified_raw),
    })
}

/// Parses PTP/MTP `DateTime` strings (`20240519T143210`, `20240519T143210.0`, `20240519T143210+0700`,
/// `20240519T073210Z`) into Unix seconds.
pub(crate) fn parse_mtp_date(raw: &str) -> Option<i64> {
    let text = raw.trim();
    if text.len() < 15 {
        return None;
    }
    let year: i32 = text.get(0..4)?.parse().ok()?;
    let month: u32 = text.get(4..6)?.parse().ok()?;
    let day: u32 = text.get(6..8)?.parse().ok()?;
    if !matches!(text.as_bytes().get(8), Some(b'T' | b't' | b' ')) {
        return None;
    }
    let hour: u32 = text.get(9..11)?.parse().ok()?;
    let minute: u32 = text.get(11..13)?.parse().ok()?;
    let second = text.get(13..15)?.parse::<u32>().ok()?.min(59);
    let naive = NaiveDate::from_ymd_opt(year, month, day)?.and_hms_opt(hour, minute, second)?;

    let suffix = text.get(15..).unwrap_or_default();
    // Strip optional `.tenths` before looking for `Z` or `+/-HHMM`.
    let tz_part = if let Some(rest) = suffix.strip_prefix('.') {
        rest.trim_start_matches(|c: char| c.is_ascii_digit())
    } else {
        suffix
    };
    let ts = if tz_part.eq_ignore_ascii_case("z") {
        naive.and_utc().timestamp()
    } else if let Some(offset) = parse_tz_offset(tz_part) {
        DateTime::<FixedOffset>::from_naive_utc_and_offset(naive - offset, offset).timestamp()
    } else {
        Local.from_local_datetime(&naive).earliest()?.timestamp()
    };
    (ts > 0).then_some(ts)
}

fn parse_tz_offset(text: &str) -> Option<FixedOffset> {
    let bytes = text.as_bytes();
    let sign = match bytes.first()? {
        b'+' => 1_i32,
        b'-' => -1_i32,
        _ => return None,
    };
    let digits: String = text.get(1..)?.chars().filter(char::is_ascii_digit).take(4).collect();
    if digits.len() != 4 {
        return None;
    }
    let hours: i32 = digits.get(0..2)?.parse().ok()?;
    let mins: i32 = digits.get(2..4)?.parse().ok()?;
    FixedOffset::east_opt(sign * (hours * 3600 + mins * 60))
}

#[cfg(test)]
mod tests {
    use std::collections::VecDeque;

    use super::*;

    struct FakeTransport {
        sent: Vec<Vec<u8>>,
        replies: VecDeque<Vec<u8>>,
    }

    impl FakeTransport {
        fn new(replies: Vec<Vec<u8>>) -> Self {
            Self {
                sent: Vec::new(),
                replies: replies.into(),
            }
        }
    }

    impl MtpTransport for FakeTransport {
        fn write_packet(&mut self, data: &[u8]) -> Result<(), PhoneError> {
            self.sent.push(data.to_vec());
            Ok(())
        }

        fn read_packet(&mut self, _max_len: usize) -> Result<Vec<u8>, PhoneError> {
            self.replies
                .pop_front()
                .ok_or_else(|| PhoneError::Session("no more fake packets".to_string()))
        }
    }

    fn resp(code: u16, tx_id: u32) -> Vec<u8> {
        let mut out = Vec::with_capacity(12);
        out.extend_from_slice(&12_u32.to_le_bytes());
        out.extend_from_slice(&CONTAINER_RESPONSE.to_le_bytes());
        out.extend_from_slice(&code.to_le_bytes());
        out.extend_from_slice(&tx_id.to_le_bytes());
        out
    }

    fn data_split(op: u16, tx_id: u32, payload: &[u8]) -> Vec<Vec<u8>> {
        let total = (12 + payload.len()) as u32;
        let mut hdr = Vec::with_capacity(12);
        hdr.extend_from_slice(&total.to_le_bytes());
        hdr.extend_from_slice(&CONTAINER_DATA.to_le_bytes());
        hdr.extend_from_slice(&op.to_le_bytes());
        hdr.extend_from_slice(&tx_id.to_le_bytes());
        vec![hdr, payload.to_vec()]
    }

    fn ptp_str(text: &str) -> Vec<u8> {
        if text.is_empty() {
            return vec![0];
        }
        let wide: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
        let mut out = vec![u8::try_from(wide.len()).unwrap()];
        for ch in wide {
            out.extend_from_slice(&ch.to_le_bytes());
        }
        out
    }

    fn u32_array(items: &[u32]) -> Vec<u8> {
        let mut out = Vec::with_capacity(4 + items.len() * 4);
        out.extend_from_slice(&(items.len() as u32).to_le_bytes());
        for item in items {
            out.extend_from_slice(&item.to_le_bytes());
        }
        out
    }

    fn object_info_bytes(format: u16, size: u32, name: &str, created: &str, modified: &str) -> Vec<u8> {
        let mut out = vec![0_u8; 52];
        out[0..4].copy_from_slice(&0x0001_0001_u32.to_le_bytes());
        out[4..6].copy_from_slice(&format.to_le_bytes());
        out[8..12].copy_from_slice(&size.to_le_bytes());
        out.extend_from_slice(&ptp_str(name));
        out.extend_from_slice(&ptp_str(created));
        out.extend_from_slice(&ptp_str(modified));
        out.extend_from_slice(&ptp_str(""));
        out
    }

    #[test]
    fn parses_mtp_timestamps_with_and_without_offsets() {
        let utc = parse_mtp_date("20240519T073210Z").unwrap();
        let plus7 = parse_mtp_date("20240519T143210.0+0700").unwrap();
        assert_eq!(utc, plus7);
        assert!(parse_mtp_date("20240519T143210").is_some());
        assert_eq!(parse_mtp_date(""), None);
    }

    #[test]
    fn empty_storages_report_locked_phone() {
        let mut replies = vec![resp(RESP_OK, 0)];
        replies.extend(data_split(OP_GET_STORAGE_IDS, 1, &u32_array(&[])));
        replies.push(resp(RESP_OK, 1));
        replies.push(resp(RESP_OK, 2)); // CloseSession on drop

        let mut session = MtpSession::open(FakeTransport::new(replies)).unwrap();
        let err = session
            .list_items(&AtomicU64::new(1), &AtomicBool::new(false))
            .unwrap_err();
        assert!(matches!(err, PhoneError::Locked));
    }

    #[test]
    fn walks_android_dcim_skips_app_caches_nomedia_and_reads_64bit_sizes() {
        let mut replies = vec![
            // Pre-existing session recovered cleanly
            resp(RESP_SESSION_ALREADY_OPEN, 0),
            resp(RESP_OK, 0),
            resp(RESP_OK, 0),
        ];
        // 1: GetStorageIDs -> [0x00010001]
        replies.extend(data_split(OP_GET_STORAGE_IDS, 1, &u32_array(&[0x0001_0001])));
        replies.push(resp(RESP_OK, 1));
        // 2: Root handles -> [10 (DCIM), 11 (Android), 12 (Pictures)]
        replies.extend(data_split(OP_GET_OBJECT_HANDLES, 2, &u32_array(&[10, 11, 12])));
        replies.push(resp(RESP_OK, 2));
        // 3..5: ObjectInfo for 10, 11, 12
        for (tx, name) in [(3, "DCIM"), (4, "Android"), (5, "Pictures")] {
            replies.extend(data_split(
                OP_GET_OBJECT_INFO,
                tx,
                &object_info_bytes(FORMAT_ASSOCIATION, 0, name, "", ""),
            ));
            replies.push(resp(RESP_OK, tx));
        }
        // 6: DCIM handles -> [20 (Camera), 21 (.thumbnails)]
        replies.extend(data_split(OP_GET_OBJECT_HANDLES, 6, &u32_array(&[20, 21])));
        replies.push(resp(RESP_OK, 6));
        for (tx, name) in [(7, "Camera"), (8, ".thumbnails")] {
            replies.extend(data_split(
                OP_GET_OBJECT_INFO,
                tx,
                &object_info_bytes(FORMAT_ASSOCIATION, 0, name, "", ""),
            ));
            replies.push(resp(RESP_OK, tx));
        }
        // 9: DCIM/Camera handles -> [30 (PXL.jpg), 31 (VID_4K.mp4 >= 4GiB)]
        replies.extend(data_split(OP_GET_OBJECT_HANDLES, 9, &u32_array(&[30, 31])));
        replies.push(resp(RESP_OK, 9));
        replies.extend(data_split(
            OP_GET_OBJECT_INFO,
            10,
            &object_info_bytes(0x3801, 2048, "PXL_20240519_073210123.MP.jpg", "20240519T143210", ""),
        ));
        replies.push(resp(RESP_OK, 10));
        replies.extend(data_split(
            OP_GET_OBJECT_INFO,
            11,
            &object_info_bytes(0xB982, u32::MAX, "VID_20240519_143210.mp4", "", "20240519T143210"),
        ));
        replies.push(resp(RESP_OK, 11));
        // 12: GetObjectPropValue(ObjectSize) for handle 31 -> 5_000_000_000
        let big_size = 5_000_000_000_u64;
        replies.extend(data_split(OP_GET_OBJECT_PROP_VALUE, 12, &big_size.to_le_bytes()));
        replies.push(resp(RESP_OK, 12));

        // 13: Pictures handles -> [40 (WhatsApp Stickers with .nomedia)]
        replies.extend(data_split(OP_GET_OBJECT_HANDLES, 13, &u32_array(&[40])));
        replies.push(resp(RESP_OK, 13));
        replies.extend(data_split(
            OP_GET_OBJECT_INFO,
            14,
            &object_info_bytes(FORMAT_ASSOCIATION, 0, "CustomPack", "", ""),
        ));
        replies.push(resp(RESP_OK, 14));
        // 15: Pictures/CustomPack handles -> [50 (.nomedia), 51 (sticker.webp)]
        replies.extend(data_split(OP_GET_OBJECT_HANDLES, 15, &u32_array(&[50, 51])));
        replies.push(resp(RESP_OK, 15));
        replies.extend(data_split(
            OP_GET_OBJECT_INFO,
            16,
            &object_info_bytes(0x3000, 0, ".nomedia", "", ""),
        ));
        replies.push(resp(RESP_OK, 16));
        replies.extend(data_split(
            OP_GET_OBJECT_INFO,
            17,
            &object_info_bytes(0x3801, 500, "sticker.webp", "", ""),
        ));
        replies.push(resp(RESP_OK, 17));

        // 18: Download handle 30 via split-header GetObject
        let content = b"android-motion-photo-bytes";
        replies.extend(data_split(OP_GET_OBJECT, 18, content));
        replies.push(resp(RESP_OK, 18));
        // 19: CloseSession on drop
        replies.push(resp(RESP_OK, 19));

        let mut session = MtpSession::open(FakeTransport::new(replies)).unwrap();
        let (items, map) = session.list_items(&AtomicU64::new(1), &AtomicBool::new(false)).unwrap();
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].folder, "DCIM/Camera");
        assert_eq!(items[0].name, "PXL_20240519_073210123.MP.jpg");
        assert_eq!(items[0].size, 2048);
        assert_eq!(items[1].name, "VID_20240519_143210.mp4");
        assert_eq!(items[1].size, big_size);
        assert_eq!(items[1].kind, ItemKind::Video);
        assert_eq!(map, vec![(1, 30), (2, 31)]);

        let dir = tempfile::tempdir().unwrap();
        let dest = dir.path().join(&items[0].name);
        let mut reported = 0;
        let mut dl_item = items[0].clone();
        dl_item.size = content.len() as u64;
        let written = session
            .download_to_file(30, &dl_item, &dest, &AtomicBool::new(false), &mut |b| reported = b)
            .unwrap();
        assert_eq!(written, content.len() as u64);
        assert_eq!(reported, content.len() as u64);
        assert_eq!(std::fs::read(&dest).unwrap(), content);
    }
}
