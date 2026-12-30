//! Capture dates: the device's date first, refined by EXIF once the file is on disk, in the same wall-clock form
//! the app indexes (`kho_anh/src/scan/dates.rs`).

use std::{
    fs::File,
    io::Read,
    panic::{AssertUnwindSafe, catch_unwind},
    path::{Path, PathBuf},
    time::SystemTime,
};

use chrono::{DateTime, Datelike, Local, NaiveDate, NaiveDateTime, NaiveTime, TimeZone};

/// Format of every `taken_at` text in this crate, local wall-clock time.
pub const TAKEN_AT_FORMAT: &str = "%Y-%m-%dT%H:%M:%S";
/// Folder for files whose capture date is unknown.
pub const UNDATED_FOLDER: &str = "undated";
/// Camera clocks never set write 0000 or the 1904/1970 epochs.
const MIN_YEAR: i32 = 1971;
/// File-name dates are heuristic; reject small 4-digit numbers before 1990.
const MIN_GUESSED_YEAR: i32 = 1990;
/// EXIF of a HEIC may sit anywhere in the file, so images up to this size are read whole.
const MAX_EXIF_READ: u64 = 128 * 1024 * 1024;

fn plausible(date: NaiveDateTime) -> bool {
    (MIN_YEAR..=Local::now().year() + 1).contains(&date.year())
}

pub fn format_taken_at(date: NaiveDateTime) -> String {
    date.format(TAKEN_AT_FORMAT).to_string()
}

pub(crate) fn local_from_unix(seconds: i64) -> Option<NaiveDateTime> {
    let local = DateTime::from_timestamp(seconds, 0)?
        .with_timezone(&Local)
        .naive_local();
    plausible(local).then_some(local)
}

/// The instant a local wall-clock time stands for, used as the modification time of placed files.
pub(crate) fn to_system_time(date: NaiveDateTime) -> Option<SystemTime> {
    Local.from_local_datetime(&date).earliest().map(SystemTime::from)
}

/// `2024/03`, or [`UNDATED_FOLDER`].
pub(crate) fn dated_folder(date: Option<NaiveDateTime>) -> PathBuf {
    date.map_or_else(
        || PathBuf::from(UNDATED_FOLDER),
        |date| PathBuf::from(format!("{:04}", date.year())).join(format!("{:02}", date.month())),
    )
}

/// EXIF `DateTimeOriginal` (`2023:05:01 10:11:12`), kept as the camera's wall-clock time.
fn parse_exif_text(text: &str) -> Option<NaiveDateTime> {
    let numbers: Vec<u32> = text
        .split(|c: char| !c.is_ascii_digit())
        .filter(|part| !part.is_empty())
        .take(6)
        .map(|part| part.parse().ok())
        .collect::<Option<_>>()?;
    let [year, month, day, hour, minute, second] = numbers.as_slice() else {
        return None;
    };
    let date = NaiveDate::from_ymd_opt(i32::try_from(*year).ok()?, *month, *day)?;
    let date = date.and_time(NaiveTime::from_hms_opt(*hour, *minute, (*second).min(59))?);
    plausible(date).then_some(date)
}

/// Capture date from the EXIF of an image on disk; `None` for videos, huge files and files without EXIF.
pub(crate) fn exif_capture_date(path: &Path) -> Option<NaiveDateTime> {
    let mut bytes = Vec::new();
    File::open(path)
        .ok()?
        .take(MAX_EXIF_READ + 1)
        .read_to_end(&mut bytes)
        .ok()?;
    if bytes.len() as u64 > MAX_EXIF_READ {
        return None;
    }
    // The parser reads untrusted files; a panic there must not take the import down.
    let exif = catch_unwind(AssertUnwindSafe(|| imagia::read_exif(&bytes).ok().flatten()))
        .ok()
        .flatten()?;
    parse_exif_text(&exif.date_time_original()?)
}

/// Capture date guessed from Android and camera file names (`IMG_20240519_143210.jpg`, `VID_20240519_143210.mp4`,
/// `PXL_20240519_073210123.MP.jpg`, `Screenshot_2024-05-19-14-32-10-123.png`, `IMG-20240519-WA0001.jpg`, or
/// 13-digit epoch milliseconds `1716103930123.jpg`) when MTP/WPD omits device timestamps.
pub(crate) fn file_name_capture_date(name: &str) -> Option<NaiveDateTime> {
    let stem = crate::model::split_name(name).0;
    parse_ymd_in_name(stem).or_else(|| parse_millis_in_name(stem))
}

fn parse_ymd_in_name(text: &str) -> Option<NaiveDateTime> {
    let bytes = text.as_bytes();
    let max_year = Local::now().year() + 1;
    for start in 0..bytes.len() {
        if start > 0 && bytes.get(start - 1).is_some_and(u8::is_ascii_digit) {
            continue;
        }
        let Some((year, pos)) = read_digits(bytes, start, 4) else {
            continue;
        };
        let Ok(year_i32) = i32::try_from(year) else {
            continue;
        };
        if !(MIN_GUESSED_YEAR..=max_year).contains(&year_i32) {
            continue;
        }
        let pos = skip_sep(bytes, pos, b"-_.");
        let Some((month, pos)) = read_digits(bytes, pos, 2) else {
            continue;
        };
        let pos = skip_sep(bytes, pos, b"-_.");
        let Some((day, after_date)) = read_digits(bytes, pos, 2) else {
            continue;
        };
        let Some(date) = NaiveDate::from_ymd_opt(year_i32, month, day) else {
            continue;
        };
        if let Some((time, after_time)) = read_hms(bytes, after_date)
            && !bytes.get(after_time).is_some_and(u8::is_ascii_digit)
        {
            return Some(date.and_time(time));
        }
        if !bytes.get(after_date).is_some_and(u8::is_ascii_digit) {
            return Some(date.and_time(NaiveTime::MIN));
        }
    }
    None
}

fn read_hms(bytes: &[u8], pos: usize) -> Option<(NaiveTime, usize)> {
    let pos = skip_sep(bytes, pos, b"-_. T");
    let (hour, pos) = read_digits(bytes, pos, 2)?;
    let pos = skip_sep(bytes, pos, b"-_.:");
    let (minute, pos) = read_digits(bytes, pos, 2)?;
    let pos = skip_sep(bytes, pos, b"-_.:");
    let (second, mut pos) = read_digits(bytes, pos, 2)?;
    let time = NaiveTime::from_hms_opt(hour, minute, second)?;
    // Optional subseconds on Pixel/GCam (`PXL_20240519_073210123`) or Android screenshots (`...-14-32-10-123`).
    let mut frac = 0;
    while frac < 6 && bytes.get(pos).is_some_and(u8::is_ascii_digit) {
        pos += 1;
        frac += 1;
    }
    Some((time, pos))
}

fn read_digits(bytes: &[u8], start: usize, len: usize) -> Option<(u32, usize)> {
    let slice = bytes.get(start..start + len)?;
    if !slice.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let value = std::str::from_utf8(slice).ok()?.parse::<u32>().ok()?;
    Some((value, start + len))
}

fn skip_sep(bytes: &[u8], pos: usize, allowed: &[u8]) -> usize {
    if bytes.get(pos).is_some_and(|b| allowed.contains(b)) {
        pos + 1
    } else {
        pos
    }
}

fn parse_millis_in_name(text: &str) -> Option<NaiveDateTime> {
    let bytes = text.as_bytes();
    let max_year = Local::now().year() + 1;
    for start in 0..bytes.len() {
        if start > 0 && bytes.get(start - 1).is_some_and(u8::is_ascii_digit) {
            continue;
        }
        let Some(slice) = bytes.get(start..start + 13) else {
            break;
        };
        if !slice.iter().all(u8::is_ascii_digit) || bytes.get(start + 13).is_some_and(u8::is_ascii_digit) {
            continue;
        }
        let Ok(millis) = std::str::from_utf8(slice).ok()?.parse::<i64>() else {
            continue;
        };
        if let Some(local) = Local.timestamp_millis_opt(millis).single().map(|dt| dt.naive_local())
            && (MIN_GUESSED_YEAR..=max_year).contains(&local.year())
        {
            return Some(local);
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(text: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(text, TAKEN_AT_FORMAT).unwrap()
    }

    #[test]
    fn exif_text_is_kept_as_wall_clock() {
        assert_eq!(
            parse_exif_text("2023:05:01 10:11:12"),
            Some(date("2023-05-01T10:11:12"))
        );
        assert_eq!(
            parse_exif_text("2023:05:01 10:11:12\0"),
            Some(date("2023-05-01T10:11:12"))
        );
        assert_eq!(parse_exif_text("0000:00:00 00:00:00"), None);
        assert_eq!(parse_exif_text("1904:01:01 00:00:00"), None);
        assert_eq!(parse_exif_text("2023:05:01"), None);
    }

    #[test]
    fn folders_are_year_then_month() {
        assert_eq!(
            dated_folder(Some(date("2024-03-05T10:00:00"))),
            PathBuf::from("2024/03")
        );
        assert_eq!(dated_folder(None), PathBuf::from(UNDATED_FOLDER));
    }

    #[test]
    fn unix_seconds_round_trip_through_local_time() {
        let local = date("2024-03-05T10:00:00");
        let seconds = Local.from_local_datetime(&local).unwrap().timestamp();
        assert_eq!(local_from_unix(seconds), Some(local));
        assert_eq!(local_from_unix(0), None);
        let instant = to_system_time(local).unwrap();
        assert_eq!(DateTime::<Local>::from(instant).timestamp(), seconds);
    }

    /// A JPEG that holds nothing but an EXIF block with `DateTimeOriginal`.
    fn jpeg_with_exif_date(text: &str) -> Vec<u8> {
        assert_eq!(text.len(), 19);
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II*\0");
        tiff.extend_from_slice(&8u32.to_le_bytes());
        // IFD0: one entry pointing at the EXIF IFD.
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x8769u16.to_le_bytes());
        tiff.extend_from_slice(&4u16.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());
        tiff.extend_from_slice(&26u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        // EXIF IFD at 26: DateTimeOriginal, ASCII, 20 bytes at offset 44.
        tiff.extend_from_slice(&1u16.to_le_bytes());
        tiff.extend_from_slice(&0x9003u16.to_le_bytes());
        tiff.extend_from_slice(&2u16.to_le_bytes());
        tiff.extend_from_slice(&20u32.to_le_bytes());
        tiff.extend_from_slice(&44u32.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        tiff.extend_from_slice(text.as_bytes());
        tiff.push(0);

        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        jpeg.extend_from_slice(&u16::try_from(tiff.len() + 8).unwrap().to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        jpeg
    }

    #[test]
    fn exif_date_is_read_from_a_file() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("a.jpg");
        std::fs::write(&path, jpeg_with_exif_date("2019:07:04 08:09:10")).unwrap();
        assert_eq!(exif_capture_date(&path), Some(date("2019-07-04T08:09:10")));

        let plain = folder.path().join("b.mov");
        std::fs::write(&plain, b"not an image").unwrap();
        assert_eq!(exif_capture_date(&plain), None);
    }

    #[test]
    fn android_and_pixel_file_names_yield_capture_dates() {
        assert_eq!(
            file_name_capture_date("IMG_20240519_143210.jpg"),
            Some(date("2024-05-19T14:32:10"))
        );
        assert_eq!(
            file_name_capture_date("VID_20240519_143210.mp4"),
            Some(date("2024-05-19T14:32:10"))
        );
        assert_eq!(
            file_name_capture_date("PXL_20240519_073210123.MP.jpg"),
            Some(date("2024-05-19T07:32:10"))
        );
        assert_eq!(
            file_name_capture_date("Screenshot_2024-05-19-14-32-10-456_com.zing.zalo.jpg"),
            Some(date("2024-05-19T14:32:10"))
        );
        assert_eq!(
            file_name_capture_date("IMG-20240519-WA0001.jpg"),
            Some(date("2024-05-19T00:00:00"))
        );
        assert!(file_name_capture_date("1639471234567.jpg").is_some_and(|d| d.year() == 2021));
        assert_eq!(file_name_capture_date("IMG_0001.HEIC"), None);
    }
}
