use std::{
    env,
    path::{Path, PathBuf},
};

pub const APP_ID: &str = "vn.khoanh.app";

fn home() -> PathBuf {
    env::home_dir().unwrap_or_else(env::temp_dir)
}

#[cfg(target_os = "windows")]
fn windows_local_app_data() -> PathBuf {
    env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("APPDATA"))
        .map_or_else(|| home().join("AppData").join("Local"), PathBuf::from)
}

/// Database location; `KHO_ANH_DATA_DIR` overrides it (tests, smoke runs).
pub fn data_dir() -> PathBuf {
    if let Some(dir) = env::var_os("KHO_ANH_DATA_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library/Application Support").join(APP_ID)
    }
    #[cfg(target_os = "windows")]
    {
        windows_local_app_data().join(APP_ID)
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        home().join(".local/share").join(APP_ID)
    }
}

/// Thumbnail cache location; `KHO_ANH_CACHE_DIR` overrides it.
pub fn cache_dir() -> PathBuf {
    if let Some(dir) = env::var_os("KHO_ANH_CACHE_DIR") {
        return PathBuf::from(dir);
    }
    #[cfg(target_os = "macos")]
    {
        home().join("Library/Caches").join(APP_ID)
    }
    #[cfg(target_os = "windows")]
    {
        windows_local_app_data().join(APP_ID).join("cache")
    }
    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        home().join(".cache").join(APP_ID)
    }
}

fn bundled_model_candidates(exe: &Path) -> Vec<PathBuf> {
    let Some(exe_dir) = exe.parent() else {
        return Vec::new();
    };
    let mut dirs = vec![exe_dir.join("models"), exe_dir.join("resources").join("models")];
    if let Some(parent) = exe_dir.parent() {
        dirs.push(parent.join("Resources").join("models"));
    }
    dirs
}

fn has_complete_models(dir: &Path) -> bool {
    dir.is_dir() && kho_anh_ml::ModelStore::new(dir).missing_files().is_empty()
}

/// AI model files (about 1.7 GB): `KHO_ANH_MODELS_DIR` if set, `<data dir>/models` when already complete,
/// a complete `models` folder shipped next to the app executable, or `<data dir>/models` for download.
pub fn models_dir(data_dir: &Path) -> PathBuf {
    if let Some(dir) = env::var_os("KHO_ANH_MODELS_DIR") {
        return PathBuf::from(dir);
    }
    let user_models = data_dir.join("models");
    if has_complete_models(&user_models) {
        return user_models;
    }
    if let Ok(exe) = env::current_exe()
        && let Some(bundled) = bundled_model_candidates(&exe)
            .into_iter()
            .find(|dir| has_complete_models(dir))
    {
        log::info!("Using bundled AI models in {bundled:?}");
        return bundled;
    }
    user_models
}

/// Trims whitespace and trailing path separators while keeping filesystem roots (`/` and `D:\`) valid and absolute.
pub fn clean_root(raw: &str) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let stripped = trimmed.trim_end_matches(['/', '\\']);
    if stripped.is_empty() {
        return "/".to_string();
    }
    if stripped.len() == 2
        && stripped.as_bytes().first().is_some_and(u8::is_ascii_alphabetic)
        && stripped.as_bytes().get(1) == Some(&b':')
    {
        let sep = if trimmed.contains('\\') || cfg!(windows) {
            '\\'
        } else {
            '/'
        };
        return format!("{stripped}{sep}");
    }
    stripped.to_string()
}

/// Half-open `[from, to)` string range matching every path strictly inside `root` in SQLite `ORDER BY path`.
///
/// `/` (`0x2F`) is followed in ASCII by `'0'` (`0x30`); `\` (`0x5C`) is followed by `']'` (`0x5D`).
pub fn root_prefix_range(root: &str) -> (String, String) {
    let sep = if root.contains('\\') || (cfg!(windows) && !root.contains('/')) {
        '\\'
    } else {
        '/'
    };
    let next = if sep == '\\' { ']' } else { '0' };
    let base = root.trim_end_matches(['/', '\\']);
    (format!("{base}{sep}"), format!("{base}{next}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bundled_candidates_cover_windows_and_macos_layouts() {
        let candidates = bundled_model_candidates(Path::new("/app/bin/kho_anh"));
        assert_eq!(
            candidates,
            vec![
                PathBuf::from("/app/bin/models"),
                PathBuf::from("/app/bin/resources/models"),
                PathBuf::from("/app/Resources/models"),
            ]
        );
    }

    #[test]
    fn clean_root_preserves_unix_and_windows_drive_roots() {
        assert_eq!(clean_root("  /Volumes/SSD/photos/  "), "/Volumes/SSD/photos");
        assert_eq!(clean_root("/"), "/");
        assert_eq!(clean_root("///"), "/");
        assert_eq!(clean_root(r"  D:\Photos\  "), r"D:\Photos");
        assert_eq!(clean_root(r"D:\"), r"D:\");
        assert_eq!(clean_root(r"D:\\\"), r"D:\");
    }

    #[test]
    fn root_prefix_range_matches_children_for_slashes_and_backslashes() {
        let in_range = |(from, to): &(String, String), p: &str| p >= from.as_str() && p < to.as_str();

        let unix = root_prefix_range("/Volumes/SSD");
        assert_eq!(unix, ("/Volumes/SSD/".to_string(), "/Volumes/SSD0".to_string()));
        assert!(in_range(&unix, "/Volumes/SSD/2024/a.jpg"));
        assert!(!in_range(&unix, "/Volumes/SSD"));
        assert!(!in_range(&unix, "/Volumes/SSD-old/a.jpg"));
        assert!(!in_range(&unix, "/Volumes/SSD_2/a.jpg"));

        let unix_root = root_prefix_range("/");
        assert!(in_range(&unix_root, "/Users/a.jpg"));

        let win = root_prefix_range(r"D:\Photos\");
        assert_eq!(win, (r"D:\Photos\".to_string(), r"D:\Photos]".to_string()));
        assert!(in_range(&win, r"D:\Photos\2024\a.jpg"));
        assert!(!in_range(&win, r"D:\Photos"));
        assert!(!in_range(&win, r"D:\Photos-old\a.jpg"));
        assert!(!in_range(&win, r"D:\Photos_2\a.jpg"));

        let win_drive = root_prefix_range(r"D:\");
        assert_eq!(win_drive, (r"D:\".to_string(), "D:]".to_string()));
        assert!(in_range(&win_drive, r"D:\2024\a.jpg"));
        assert!(!in_range(&win_drive, r"E:\2024\a.jpg"));
    }
}
