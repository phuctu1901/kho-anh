//! Embedded MP4 trailer detection for single-file Android Motion Photos (Google Pixel `.MP.jpg` / `MVIMG_*.jpg`,
//! Samsung Motion Photo `MotionPhoto_Data`, Xiaomi / OPPO / `OnePlus` `GCamera` XMP).
//!
//! Unlike Apple Live Photos (two files: `.HEIC` + `.MOV`), Android cameras append an ISO-BMFF MP4 clip to the end
//! of the JPEG/HEIC file. When detected, the asset stores `live_photo_video_id = -asset.id` and the `kho://` media
//! protocol streams just the `[offset .. offset + len]` slice as `video/mp4` with full HTTP byte-range seeking.

use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const HEADER_SCAN_LIMIT: u64 = 512 * 1024;
const SAMSUNG_TAIL_SCAN: u64 = 16 * 1024 * 1024;
const MIN_VIDEO_BYTES: u64 = 4 * 1024;
const MAX_VIDEO_BYTES: u64 = 128 * 1024 * 1024;
const SAMSUNG_MARKER: &[u8] = b"MotionPhoto_Data";
const SAMSUNG_ALT_MARKER: &[u8] = b"EmbeddedVideo_Data";

/// Fast check during library indexing, reusing the `header` bytes already read for EXIF.
pub fn has_embedded_video(path: &Path, size: u64, header: Option<&[u8]>, make: Option<&str>) -> bool {
    if size <= MIN_VIDEO_BYTES {
        return false;
    }
    if let Some(hdr) = header
        && let Some((offset, len)) = xmp_candidate(hdr, size)
        && verify_mp4_at_path(path, size, offset, len).is_some()
    {
        return true;
    }
    let check_tail = make.is_some_and(|m| m.to_ascii_lowercase().contains("samsung"))
        || path
            .file_name()
            .and_then(|n| n.to_str())
            .is_some_and(looks_like_motion_filename)
        || header.is_some_and(|h| contains_subslice(h, b"MotionPhoto") || contains_subslice(h, b"MicroVideo"));
    check_tail && samsung_tail_locate_path(path, size).is_some()
}

/// Returns `(mp4_offset, mp4_length)` inside `path` when it holds a valid embedded Android Motion Photo video.
pub fn locate(path: &Path) -> Option<(u64, u64)> {
    let mut file = File::open(path).ok()?;
    let size = file.metadata().ok()?.len();
    if size <= MIN_VIDEO_BYTES {
        return None;
    }
    let mut header = Vec::new();
    file.by_ref()
        .take(HEADER_SCAN_LIMIT.min(size))
        .read_to_end(&mut header)
        .ok()?;
    if let Some((offset, len)) = xmp_candidate(&header, size)
        && let Some(found) = verify_mp4_in_file(&mut file, size, offset, len)
    {
        return Some(found);
    }
    samsung_tail_locate(&mut file, size)
}

fn looks_like_motion_filename(name: &str) -> bool {
    let upper = name.to_ascii_uppercase();
    upper.starts_with("MVIMG_") || upper.contains(".MP.")
}

fn verify_mp4_at_path(path: &Path, file_size: u64, offset: u64, len: u64) -> Option<(u64, u64)> {
    let mut file = File::open(path).ok()?;
    verify_mp4_in_file(&mut file, file_size, offset, len)
}

fn verify_mp4_in_file(file: &mut File, file_size: u64, offset: u64, len: u64) -> Option<(u64, u64)> {
    if !(MIN_VIDEO_BYTES..=MAX_VIDEO_BYTES).contains(&len) || offset.checked_add(len)? > file_size {
        return None;
    }
    let mut probe = [0_u8; 32];
    file.seek(SeekFrom::Start(offset)).ok()?;
    let n = file.read(&mut probe).ok()?;
    let slice = probe.get(..n)?;
    if is_ftyp_box(slice) {
        return Some((offset, len));
    }
    // Some OEM writers count the 16-byte `MotionPhoto_Data` prefix inside `MicroVideoOffset`.
    for marker in [SAMSUNG_MARKER, SAMSUNG_ALT_MARKER] {
        if slice.starts_with(marker)
            && let Some(rest) = slice.get(marker.len()..)
            && is_ftyp_box(rest)
        {
            let adj = marker.len() as u64;
            return (len > adj + MIN_VIDEO_BYTES).then_some((offset + adj, len - adj));
        }
    }
    None
}

fn is_ftyp_box(bytes: &[u8]) -> bool {
    let Some(header) = bytes.get(..8) else {
        return false;
    };
    let Ok(size_bytes) = <[u8; 4]>::try_from(header.get(..4).unwrap_or_default()) else {
        return false;
    };
    let box_size = u32::from_be_bytes(size_bytes);
    header.get(4..8) == Some(b"ftyp") && (8..=4096).contains(&box_size)
}

/// Parses XMP attributes/elements for `GCamera` v1 (`MicroVideoOffset`) and Motion Photo v1/v2 (`Container:Directory`).
fn xmp_candidate(header: &[u8], file_size: u64) -> Option<(u64, u64)> {
    if !contains_subslice(header, b"MicroVideo") && !contains_subslice(header, b"MotionPhoto") {
        return None;
    }
    let text = String::from_utf8_lossy(header);
    if let Some(len) = xml_u64_value(&text, "MicroVideoOffset")
        && (MIN_VIDEO_BYTES..file_size).contains(&len)
    {
        return Some((file_size - len, len));
    }
    if let Some((len, padding)) = container_motion_item(&text) {
        let tail = len.checked_add(padding)?;
        if (MIN_VIDEO_BYTES..file_size).contains(&len) && tail < file_size {
            return Some((file_size - tail, len));
        }
    }
    None
}

fn container_motion_item(xmp: &str) -> Option<(u64, u64)> {
    // Walk `<Container:Item .../>` or `<rdf:li ...>` segments looking for the `MotionPhoto` or `video/mp4` entry.
    for chunk in xmp.split('<') {
        let is_motion = chunk.contains("Semantic=\"MotionPhoto\"")
            || chunk.contains("Semantic='MotionPhoto'")
            || chunk.contains("Mime=\"video/mp4\"")
            || chunk.contains("Mime='video/mp4'");
        if !is_motion {
            continue;
        }
        if let Some(len) = attr_u64(chunk, "Item:Length").or_else(|| attr_u64(chunk, "Length"))
            && len >= MIN_VIDEO_BYTES
        {
            let padding = attr_u64(chunk, "Item:Padding")
                .or_else(|| attr_u64(chunk, "Padding"))
                .unwrap_or(0);
            return Some((len, padding));
        }
    }
    None
}

fn xml_u64_value(xml: &str, local_name: &str) -> Option<u64> {
    attr_u64(xml, &format!("GCamera:{local_name}"))
        .or_else(|| attr_u64(xml, local_name))
        .or_else(|| element_u64(xml, &format!("GCamera:{local_name}")))
}

fn attr_u64(text: &str, name: &str) -> Option<u64> {
    for quote in ['"', '\''] {
        let needle = format!("{name}={quote}");
        if let Some(idx) = text.find(&needle) {
            let rest = text.get(idx + needle.len()..)?;
            let end = rest.find(quote)?;
            if let Ok(val) = rest.get(..end)?.trim().parse::<u64>() {
                return Some(val);
            }
        }
    }
    None
}

fn element_u64(text: &str, tag: &str) -> Option<u64> {
    let open = format!("<{tag}>");
    let close = format!("</{tag}>");
    let start = text.find(&open)? + open.len();
    let rest = text.get(start..)?;
    let end = rest.find(&close)?;
    rest.get(..end)?.trim().parse::<u64>().ok()
}

fn samsung_tail_locate_path(path: &Path, size: u64) -> Option<(u64, u64)> {
    let mut file = File::open(path).ok()?;
    samsung_tail_locate(&mut file, size)
}

fn samsung_tail_locate(file: &mut File, size: u64) -> Option<(u64, u64)> {
    let window = size.min(SAMSUNG_TAIL_SCAN);
    let base = size - window;
    file.seek(SeekFrom::Start(base)).ok()?;
    let mut buf = Vec::with_capacity(window as usize);
    file.take(window).read_to_end(&mut buf).ok()?;
    for marker in [SAMSUNG_MARKER, SAMSUNG_ALT_MARKER] {
        if let Some(rel) = rfind_subslice(&buf, marker) {
            let mp4_rel = rel + marker.len();
            if let Some(after) = buf.get(mp4_rel..)
                && is_ftyp_box(after)
            {
                let offset = base + mp4_rel as u64;
                // Trim optional trailing Samsung SEF directory (`SEFH`..`SEFT`) if `ftyp` + atoms end earlier;
                // browsers ignore trailing non-atom bytes or read `moov`/`mdat` boxes directly.
                let len = size - offset;
                if (MIN_VIDEO_BYTES..=MAX_VIDEO_BYTES).contains(&len) {
                    return Some((offset, len));
                }
            }
        }
    }
    None
}

fn contains_subslice(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

fn rfind_subslice(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack.windows(needle.len()).rposition(|w| w == needle)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake_mp4(size: usize) -> Vec<u8> {
        let mut mp4 = vec![0_u8; size];
        mp4[0..4].copy_from_slice(&24_u32.to_be_bytes());
        mp4[4..8].copy_from_slice(b"ftyp");
        mp4[8..12].copy_from_slice(b"mp42");
        mp4
    }

    fn jpeg_with_xmp(xmp: &str, trailer: &[u8]) -> Vec<u8> {
        let mut out = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let payload_len = 2 + 29 + xmp.len();
        out.extend_from_slice(&u16::try_from(payload_len).unwrap().to_be_bytes());
        out.extend_from_slice(b"http://ns.adobe.com/xap/1.0/\0");
        out.extend_from_slice(xmp.as_bytes());
        out.extend_from_slice(&[0xFF, 0xD9]);
        out.extend_from_slice(trailer);
        out
    }

    #[test]
    fn detects_pixel_gcamera_microvideo_and_modern_container_motion_photos() {
        let dir = tempfile::tempdir().unwrap();
        let mp4 = fake_mp4(8192);

        let xmp_v1 = format!(
            r#"<x:xmpmeta><rdf:Description GCamera:MicroVideo="1" GCamera:MicroVideoOffset="{}"/></x:xmpmeta>"#,
            mp4.len()
        );
        let bytes_v1 = jpeg_with_xmp(&xmp_v1, &mp4);
        let p1 = dir.path().join("MVIMG_20240519_143210.jpg");
        std::fs::write(&p1, &bytes_v1).unwrap();
        assert!(has_embedded_video(&p1, bytes_v1.len() as u64, Some(&bytes_v1), None));
        assert_eq!(
            locate(&p1),
            Some(((bytes_v1.len() - mp4.len()) as u64, mp4.len() as u64))
        );

        let xmp_v2 = format!(
            r#"<x:xmpmeta><rdf:Description GCamera:MotionPhoto="1"><Container:Directory><rdf:Seq><rdf:li><Container:Item Item:Mime="image/jpeg" Item:Semantic="Primary" Item:Length="0"/></rdf:li><rdf:li><Container:Item Item:Mime="video/mp4" Item:Semantic="MotionPhoto" Item:Length="{}" Item:Padding="0"/></rdf:li></rdf:Seq></Container:Directory></rdf:Description></x:xmpmeta>"#,
            mp4.len()
        );
        let bytes_v2 = jpeg_with_xmp(&xmp_v2, &mp4);
        let p2 = dir.path().join("PXL_20240519_073210123.MP.jpg");
        std::fs::write(&p2, &bytes_v2).unwrap();
        assert!(has_embedded_video(&p2, bytes_v2.len() as u64, Some(&bytes_v2), None));
        assert_eq!(
            locate(&p2),
            Some(((bytes_v2.len() - mp4.len()) as u64, mp4.len() as u64))
        );
    }

    #[test]
    fn detects_samsung_motion_photo_data_trailer_and_ignores_plain_jpegs() {
        let dir = tempfile::tempdir().unwrap();
        let mp4 = fake_mp4(6000);
        let mut samsung = vec![0xFF, 0xD8, 0xFF, 0xD9];
        samsung.extend_from_slice(b"MotionPhoto_Data");
        let expected_offset = samsung.len() as u64;
        samsung.extend_from_slice(&mp4);

        let ps = dir.path().join("20240519_143210.jpg");
        std::fs::write(&ps, &samsung).unwrap();
        assert!(has_embedded_video(
            &ps,
            samsung.len() as u64,
            Some(&samsung[..4]),
            Some("samsung")
        ));
        assert_eq!(locate(&ps), Some((expected_offset, mp4.len() as u64)));

        let plain = dir.path().join("plain.jpg");
        std::fs::write(&plain, [0xFF, 0xD8, 0xFF, 0xD9]).unwrap();
        assert!(!has_embedded_video(&plain, 4, Some(&[0xFF, 0xD8, 0xFF, 0xD9]), None));
        assert_eq!(locate(&plain), None);
    }
}
