//! Which device folders hold user photos and videos on iPhones, Android phones and cameras.
//!
//! iPhones over PTP/WPD expose only `DCIM/*`. Android phones in MTP ("File transfer") mode expose the entire
//! shared storage tree, including `Android/data` (tens of thousands of app cache files), hidden `.thumbnails`
//! folders and folders marked with `.nomedia`. Filtering those out before recursing keeps listing fast and avoids
//! importing app icons, stickers or cached thumbnails.

/// Marker file Android uses to exclude a directory tree from media scanning.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) const NOMEDIA_FILE: &str = ".nomedia";

/// Top-level storage folders on Android and memory cards that never hold camera or gallery media.
const SKIPPED_ROOT_FOLDERS: &[&str] = &[
    "alarms",
    "android",
    "audiobooks",
    "backups",
    "data",
    "documents",
    "fonts",
    "lost.dir",
    "music",
    "notifications",
    "obb",
    "podcasts",
    "ringtones",
    "subtitles",
];

/// Folder names skipped at any depth.
const SKIPPED_ANYWHERE: &[&str] = &[
    "$recycle.bin",
    "__macosx",
    "cache",
    "caches",
    "lost.dir",
    "stickers",
    "system volume information",
    "temp",
    "thumbnails",
    "tmp",
    "trash",
];

/// `true` when `name` is the Android `.nomedia` sentinel.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn is_nomedia_file(name: &str) -> bool {
    name.trim().eq_ignore_ascii_case(NOMEDIA_FILE)
}

/// Whether a `.nomedia` file inside `relative_folder` (relative to the storage root, `/`-separated) hides that
/// folder. Like Android 11+'s `MediaProvider`, `DCIM` and `DCIM/Camera` ignore stray `.nomedia` files so camera
/// rolls cannot accidentally disappear.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn honours_nomedia(relative_folder: &str) -> bool {
    let trimmed = relative_folder.trim_matches('/');
    !trimmed.eq_ignore_ascii_case("dcim") && !trimmed.eq_ignore_ascii_case("dcim/camera")
}

/// Whether a device folder named `name` inside `parent_relative_to_storage` should be traversed.
#[cfg(any(target_os = "macos", target_os = "windows", test))]
pub(crate) fn should_descend_folder(parent_relative_to_storage: &str, name: &str) -> bool {
    let trimmed = name.trim();
    if trimmed.is_empty() || trimmed.starts_with('.') {
        return false;
    }
    let lower = trimmed.to_ascii_lowercase();
    if SKIPPED_ANYWHERE.contains(&lower.as_str()) {
        return false;
    }
    if parent_relative_to_storage.trim_matches('/').is_empty() && SKIPPED_ROOT_FOLDERS.contains(&lower.as_str()) {
        return false;
    }
    true
}

/// Whether a complete folder path reported by a flat catalog (such as PTP) belongs to user media.
#[cfg(any(target_os = "macos", test))]
pub(crate) fn is_allowed_folder_path(folder_path: &str) -> bool {
    let mut parent = String::new();
    for part in folder_path.split(['/', '\\']).filter(|part| !part.is_empty()) {
        if !should_descend_folder(&parent, part) {
            return false;
        }
        if !parent.is_empty() {
            parent.push('/');
        }
        parent.push_str(part);
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_iphone_android_and_camera_media_folders() {
        assert!(should_descend_folder("", "DCIM"));
        assert!(should_descend_folder("DCIM", "100APPLE"));
        assert!(should_descend_folder("DCIM", "Camera"));
        assert!(should_descend_folder("DCIM", "Screenshots"));
        assert!(should_descend_folder("", "Pictures"));
        assert!(should_descend_folder("Pictures", "Zalo"));
        assert!(should_descend_folder("Pictures", "Messenger"));
        assert!(should_descend_folder("", "Movies"));
        assert!(is_allowed_folder_path("DCIM/100APPLE"));
        assert!(is_allowed_folder_path("Pictures/Screenshots"));
    }

    #[test]
    fn skips_android_app_caches_hidden_and_thumbnail_trees() {
        assert!(!should_descend_folder("", "Android"));
        assert!(!should_descend_folder("", "Music"));
        assert!(!should_descend_folder("", "Notifications"));
        assert!(!should_descend_folder("DCIM", ".thumbnails"));
        assert!(!should_descend_folder("Pictures", "Thumbnails"));
        assert!(!should_descend_folder("WhatsApp/Media", ".Statuses"));
        assert!(!is_allowed_folder_path("Android/data/com.zing.zalo/files"));
        assert!(!is_allowed_folder_path("DCIM/.thumbnails"));
    }

    #[test]
    fn nomedia_hides_non_camera_folders_only() {
        assert!(is_nomedia_file(".nomedia"));
        assert!(is_nomedia_file(".NOMEDIA"));
        assert!(!honours_nomedia("DCIM"));
        assert!(!honours_nomedia("DCIM/Camera"));
        assert!(honours_nomedia("DCIM/Restored"));
        assert!(honours_nomedia("Pictures/WhatsApp Stickers"));
        assert!(honours_nomedia("Download"));
    }
}
