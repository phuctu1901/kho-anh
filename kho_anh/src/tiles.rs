//! Vietnam-localized map tile proxy for `kho://localhost/tile/<z>/<x>/<y>`.
//!
//! Standard `tile.openstreetmap.org` raster tiles render disputed maritime boundary lines and foreign
//! administrative names (`三沙市` / `南沙区`) over Vietnam's Hoàng Sa and Trường Sa archipelagos.
//! This proxy fetches Vietnam-localized raster tiles (`hl=vi&gl=VN`) with an automatic clean fallback,
//! purges any legacy `map-tiles` cache left by older builds, and caches verified PNG/JPEG tiles on disk
//! under `map-tiles-vn` for offline browsing.

use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};

use crate::{library::NotFound, media::MediaCache};

const LEGACY_CACHE_DIR: &str = "map-tiles";
const CACHE_DIR: &str = "map-tiles-vn";
const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const MAX_ZOOM: u32 = 19;
/// Tiles older than this are fetched again when online; the old copy is served when the fetch fails.
const REFRESH_AFTER: Duration = Duration::from_hours(720);
const DOWNLOAD_THREADS: usize = 4;

pub struct TileProxy {
    dir: PathBuf,
    agent: ureq::Agent,
    downloads: rayon::ThreadPool,
}

impl TileProxy {
    pub fn new(cache_dir: &Path) -> Result<Self, String> {
        let legacy_dir = cache_dir.join(LEGACY_CACHE_DIR);
        if legacy_dir.exists() {
            let _ = fs::remove_dir_all(&legacy_dir);
        }
        let tls = ureq::tls::TlsConfig::builder()
            .provider(ureq::tls::TlsProvider::NativeTls)
            .build();
        let agent = ureq::Agent::config_builder()
            .tls_config(tls)
            .timeout_global(Some(Duration::from_secs(15)))
            .user_agent(USER_AGENT)
            .build()
            .into();
        let downloads = rayon::ThreadPoolBuilder::new()
            .num_threads(DOWNLOAD_THREADS)
            .thread_name(|i| format!("kho-tiles-{i}"))
            .build()
            .map_err(|e| e.to_string())?;
        Ok(Self {
            dir: cache_dir.join(CACHE_DIR),
            agent,
            downloads,
        })
    }

    pub fn tile_path(&self, z: u32, x: u32, y: u32) -> PathBuf {
        self.dir
            .join(z.to_string())
            .join(x.to_string())
            .join(format!("{y}.png"))
    }

    pub fn tile(&self, z: u32, x: u32, y: u32) -> Result<Vec<u8>, NotFound> {
        if !valid_tile(z, x, y) {
            return Err(NotFound);
        }
        let path = self.tile_path(z, x, y);
        let cached = MediaCache::read(&path).filter(|bytes| is_raster_image(bytes));
        let fresh = fs::metadata(&path)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|modified| SystemTime::now().duration_since(modified).ok())
            .is_some_and(|age| age < REFRESH_AFTER);
        if let Some(bytes) = &cached
            && fresh
        {
            return Ok(bytes.clone());
        }
        match self.downloads.install(|| self.download(z, x, y)) {
            Ok(bytes) => {
                if let Err(e) = MediaCache::write(&path, &bytes) {
                    log::warn!("Cannot cache map tile {z}/{x}/{y}: {e}");
                }
                Ok(bytes)
            }
            Err(e) => {
                log::debug!("Map tile {z}/{x}/{y} not downloaded: {e}");
                cached.ok_or(NotFound)
            }
        }
    }

    fn download(&self, z: u32, x: u32, y: u32) -> Result<Vec<u8>, String> {
        let primary = primary_tile_url(z, x, y);
        if let Ok(bytes) = self.fetch_image(&primary) {
            return Ok(bytes);
        }
        let fallback = fallback_tile_url(z, x, y);
        self.fetch_image(&fallback)
    }

    fn fetch_image(&self, url: &str) -> Result<Vec<u8>, String> {
        let bytes = self
            .agent
            .get(url)
            .header("Accept-Language", "vi-VN,vi;q=0.9")
            .call()
            .map_err(|e| e.to_string())?
            .body_mut()
            .read_to_vec()
            .map_err(|e| e.to_string())?;
        if is_raster_image(&bytes) {
            Ok(bytes)
        } else {
            Err("Tile server did not return a PNG or JPEG image".to_string())
        }
    }
}

fn primary_tile_url(z: u32, x: u32, y: u32) -> String {
    let shard = (x.wrapping_add(y)) & 3;
    format!("https://mt{shard}.google.com/vt/lyrs=m&hl=vi&gl=VN&x={x}&y={y}&z={z}")
}

fn fallback_tile_url(z: u32, x: u32, y: u32) -> String {
    format!("https://server.arcgisonline.com/ArcGIS/rest/services/World_Street_Map/MapServer/tile/{z}/{y}/{x}")
}

pub fn is_raster_image(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n") || bytes.starts_with(b"\xFF\xD8\xFF")
}

fn valid_tile(z: u32, x: u32, y: u32) -> bool {
    z <= MAX_ZOOM && x < (1 << z) && y < (1 << z)
}

/// `<z>/<x>/<y>` or `<z>/<x>/<y>.png`.
pub fn parse_tile_path(z: &str, x: &str, y: &str) -> Option<(u32, u32, u32)> {
    let y = y.strip_suffix(".png").unwrap_or(y);
    Some((z.parse().ok()?, x.parse().ok()?, y.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINIMAL_PNG: &[u8] = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR";

    #[test]
    fn tile_coordinates_and_urls() {
        assert_eq!(parse_tile_path("3", "4", "5.png"), Some((3, 4, 5)));
        assert_eq!(parse_tile_path("3", "4", "x"), None);
        assert!(valid_tile(0, 0, 0));
        assert!(!valid_tile(2, 4, 0));
        assert!(!valid_tile(20, 0, 0));
        let url = primary_tile_url(6, 51, 29);
        assert!(url.contains("hl=vi&gl=VN"));
        assert!(!url.contains("openstreetmap.org"));
    }

    #[test]
    fn purges_legacy_osm_cache_folder_on_init() {
        let dir = tempfile::tempdir().unwrap();
        let legacy_tile = dir.path().join("map-tiles/6/51/29.png");
        MediaCache::write(&legacy_tile, MINIMAL_PNG).unwrap();
        assert!(legacy_tile.is_file());

        let proxy = TileProxy::new(dir.path()).unwrap();
        assert!(!dir.path().join("map-tiles").exists());
        assert!(proxy.tile_path(6, 51, 29).starts_with(dir.path().join("map-tiles-vn")));
    }

    #[test]
    #[ignore = "needs the network"]
    fn downloads_and_caches_a_tile() {
        let dir = tempfile::tempdir().unwrap();
        let proxy = TileProxy::new(dir.path()).unwrap();
        let tile = proxy.tile(6, 51, 29).unwrap();
        assert!(is_raster_image(&tile));
        assert!(proxy.tile_path(6, 51, 29).is_file());
    }

    #[test]
    fn cached_tiles_are_served_without_network() {
        let dir = tempfile::tempdir().unwrap();
        let proxy = TileProxy::new(dir.path()).unwrap();
        let path = proxy.tile_path(1, 1, 0);
        MediaCache::write(&path, MINIMAL_PNG).unwrap();
        assert_eq!(proxy.tile(1, 1, 0).unwrap(), MINIMAL_PNG);
        assert_eq!(proxy.tile(1, 2, 0), Err(NotFound));
    }
}
