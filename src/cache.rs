use crate::models::{PinData, SavedAppState};
use anyhow::Result;
use gpui_kit::component::dock::DockAreaState;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

const MIN_VALID_IMAGE_BYTES: u64 = 256;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CacheBucket {
    General,
    BoardPins,
}

impl CacheBucket {
    pub fn key_prefix(&self) -> &'static str {
        match self {
            CacheBucket::General => "general",
            CacheBucket::BoardPins => "board",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CacheLimits {
    pub max_general_images_bytes: u64,
    pub max_general_images_count: usize,
    pub max_general_feeds_bytes: u64,
    pub max_general_feeds_count: usize,
    pub max_board_images_bytes: u64,
    pub max_board_images_count: usize,
    pub max_board_feeds_bytes: u64,
    pub max_board_feeds_count: usize,
    pub max_pins_per_feed: usize,
    pub max_pins_per_board_feed: usize,
}

impl Default for CacheLimits {
    fn default() -> Self {
        Self {
            max_general_images_bytes: 150 * 1024 * 1024,
            max_general_images_count: 1500,
            max_general_feeds_bytes: 20 * 1024 * 1024,
            max_general_feeds_count: 50,
            max_board_images_bytes: 300 * 1024 * 1024,
            max_board_images_count: 3000,
            max_board_feeds_bytes: 50 * 1024 * 1024,
            max_board_feeds_count: 100,
            max_pins_per_feed: 500,
            max_pins_per_board_feed: 1000,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DirCacheStats {
    pub files: usize,
    pub bytes: u64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvictionReport {
    pub evicted_files: usize,
    pub evicted_bytes: u64,
}

#[derive(Clone)]
pub struct AppCache {
    pub cred_dir: PathBuf,
    pub feeds_dir: PathBuf,
    pub images_dir: PathBuf,
    pub board_feeds_dir: PathBuf,
    pub board_images_dir: PathBuf,
    pub limits: CacheLimits,
    evict_lock: Arc<Mutex<()>>,
}

impl AppCache {
    pub fn new() -> Self {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let cache = Self::with_root(base);
        cache.enforce_all_limits();
        cache
    }

    pub fn with_root(base: impl AsRef<Path>) -> Self {
        let base = base.as_ref();
        let cred_dir = base.join("cred_root");
        let feeds_dir = base.join("cache").join("feeds");
        let images_dir = base.join("cache").join("images");
        let board_feeds_dir = base.join("cache").join("board_pins").join("feeds");
        let board_images_dir = base.join("cache").join("board_pins").join("images");

        let _ = fs::create_dir_all(&cred_dir);
        let _ = fs::create_dir_all(&feeds_dir);
        let _ = fs::create_dir_all(&images_dir);
        let _ = fs::create_dir_all(&board_feeds_dir);
        let _ = fs::create_dir_all(&board_images_dir);

        Self {
            cred_dir,
            feeds_dir,
            images_dir,
            board_feeds_dir,
            board_images_dir,
            limits: CacheLimits::default(),
            evict_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn with_limits(mut self, limits: CacheLimits) -> Self {
        self.limits = limits;
        self
    }

    pub fn session_file(&self) -> PathBuf {
        self.cred_dir.join("rust_session.json")
    }

    pub fn app_state_file(&self) -> PathBuf {
        self.cred_dir.join("app_state.json")
    }

    pub fn dock_state_file(&self) -> PathBuf {
        self.cred_dir.join("dock_layout.json")
    }

    pub fn save_app_state(&self, state: &SavedAppState) -> Result<()> {
        if let Some(parent) = self.app_state_file().parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(state)?;
        let path = self.app_state_file();
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load_app_state(&self) -> SavedAppState {
        fs::read_to_string(self.app_state_file())
            .ok()
            .and_then(|raw| serde_json::from_str::<SavedAppState>(&raw).ok())
            .unwrap_or_default()
    }

    pub fn save_dock_state(&self, state: &DockAreaState) -> Result<()> {
        if let Some(parent) = self.dock_state_file().parent() {
            let _ = fs::create_dir_all(parent);
        }
        let json = serde_json::to_string_pretty(state)?;
        let path = self.dock_state_file();
        let tmp = path.with_extension("json.tmp");
        fs::write(&tmp, json)?;
        fs::rename(&tmp, &path)?;
        Ok(())
    }

    pub fn load_dock_state(&self) -> Option<DockAreaState> {
        fs::read_to_string(self.dock_state_file())
            .ok()
            .and_then(|raw| serde_json::from_str::<DockAreaState>(&raw).ok())
    }

    pub fn clear_dock_state(&self) {
        let _ = fs::remove_file(self.dock_state_file());
    }

    pub fn images_dir_for(&self, bucket: CacheBucket) -> &Path {
        match bucket {
            CacheBucket::General => &self.images_dir,
            CacheBucket::BoardPins => &self.board_images_dir,
        }
    }

    pub fn feeds_dir_for(&self, bucket: CacheBucket) -> &Path {
        match bucket {
            CacheBucket::General => &self.feeds_dir,
            CacheBucket::BoardPins => &self.board_feeds_dir,
        }
    }

    pub fn feed_bucket(feed_type: &str) -> CacheBucket {
        if feed_type == "pins" {
            CacheBucket::BoardPins
        } else {
            CacheBucket::General
        }
    }

    pub fn existing_cached_image(&self, url: &str) -> Option<PathBuf> {
        self.existing_cached_image_in(CacheBucket::BoardPins, url)
            .or_else(|| self.existing_cached_image_in(CacheBucket::General, url))
    }

    pub fn existing_cached_image_in(&self, bucket: CacheBucket, url: &str) -> Option<PathBuf> {
        if url.trim().is_empty() {
            return None;
        }
        let path = self.image_path_for_url_in(bucket, url);
        let meta = fs::metadata(&path).ok()?;
        if meta.is_file() && meta.len() >= MIN_VALID_IMAGE_BYTES {
            self.touch_cached_file(&path);
            Some(path)
        } else {
            None
        }
    }

    pub fn is_board_pin_cached(&self, pin: &PinData) -> bool {
        self.existing_cached_image_in(CacheBucket::BoardPins, &pin.orig_url)
            .is_some()
            || self
                .existing_cached_image_in(CacheBucket::BoardPins, &pin.preview_url)
                .is_some()
    }

    pub fn promote_image_to_board_pins(&self, url: &str) -> Option<PathBuf> {
        if url.trim().is_empty() {
            return None;
        }
        if let Some(existing) = self.existing_cached_image_in(CacheBucket::BoardPins, url) {
            return Some(existing);
        }
        let src = self.existing_cached_image_in(CacheBucket::General, url)?;
        let dst = self.image_path_for_url_in(CacheBucket::BoardPins, url);
        if let Some(parent) = dst.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if fs::rename(&src, &dst).is_err() {
            let tmp = dst.with_extension("promote.tmp");
            if fs::copy(&src, &tmp).is_err() {
                let _ = fs::remove_file(&tmp);
                return None;
            }
            if fs::rename(&tmp, &dst).is_err() {
                let _ = fs::remove_file(&tmp);
                return None;
            }
            let _ = fs::remove_file(&src);
        }
        self.touch_cached_file(&dst);
        self.enforce_image_limits(CacheBucket::BoardPins, Some(&dst));
        Some(dst)
    }

    pub fn normalize_existing_dir(path: Option<&Path>) -> Option<PathBuf> {
        path.filter(|p| p.is_dir()).map(Path::to_path_buf)
    }

    pub fn save_session(&self, username: &str, cookie_header: &str) -> Result<()> {
        let payload = serde_json::json!({
            "username": username,
            "cookie": cookie_header,
        });
        fs::write(self.session_file(), serde_json::to_string_pretty(&payload)?)?;
        Ok(())
    }

    pub fn load_session(&self) -> Option<(String, String)> {
        let raw = fs::read_to_string(self.session_file()).ok()?;
        let val: serde_json::Value = serde_json::from_str(&raw).ok()?;
        let user = val.get("username")?.as_str()?.trim().to_string();
        let cookie = val.get("cookie")?.as_str()?.trim().to_string();
        if user.is_empty() || cookie.is_empty() {
            return None;
        }
        Some((user, cookie))
    }

    fn sanitized_feed_filename(board_id: &str, feed_type: &str) -> String {
        let safe_id: String = board_id
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        format!("{}_{}.json", safe_id, feed_type)
    }

    pub fn feed_path(&self, board_id: &str, feed_type: &str) -> PathBuf {
        let bucket = Self::feed_bucket(feed_type);
        let filename = Self::sanitized_feed_filename(board_id, feed_type);
        self.feeds_dir_for(bucket).join(filename)
    }

    fn legacy_board_feed_path(&self, board_id: &str, feed_type: &str) -> Option<PathBuf> {
        if Self::feed_bucket(feed_type) == CacheBucket::BoardPins {
            Some(
                self.feeds_dir
                    .join(Self::sanitized_feed_filename(board_id, feed_type)),
            )
        } else {
            None
        }
    }

    pub fn load_feed(&self, board_id: &str, feed_type: &str) -> Vec<PinData> {
        let path = self.feed_path(board_id, feed_type);
        if !path.is_file() {
            if let Some(legacy_path) = self
                .legacy_board_feed_path(board_id, feed_type)
                .filter(|p| p.is_file())
            {
                if let Some(parent) = path.parent() {
                    let _ = fs::create_dir_all(parent);
                }
                if fs::rename(&legacy_path, &path).is_err()
                    && fs::copy(&legacy_path, &path).is_ok()
                {
                    let _ = fs::remove_file(&legacy_path);
                }
                self.enforce_feed_limits(CacheBucket::BoardPins, Some(&path));
            }
        }
        if path.is_file() {
            self.touch_cached_file(&path);
        }
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn append_feed(&self, board_id: &str, feed_type: &str, new_items: &[PinData]) {
        if new_items.is_empty() {
            return;
        }
        let bucket = Self::feed_bucket(feed_type);
        let max_pins = match bucket {
            CacheBucket::BoardPins => self.limits.max_pins_per_board_feed,
            CacheBucket::General => self.limits.max_pins_per_feed,
        };
        if max_pins == 0 {
            return;
        }

        let mut existing = self.load_feed(board_id, feed_type);
        let mut changed = false;
        if existing.len() > max_pins {
            existing.truncate(max_pins);
            changed = true;
        }

        let mut seen: HashSet<String> = existing.iter().map(|x| x.id.clone()).collect();
        for item in new_items {
            if existing.len() >= max_pins {
                break;
            }
            if seen.insert(item.id.clone()) {
                existing.push(item.clone());
                changed = true;
            }
        }

        if changed {
            let path = self.feed_path(board_id, feed_type);
            if let Some(parent) = path.parent() {
                let _ = fs::create_dir_all(parent);
            }
            if let Ok(json) = serde_json::to_string(&existing) {
                let tmp = path.with_extension("json.tmp");
                if fs::write(&tmp, json).is_ok() {
                    if fs::rename(&tmp, &path).is_ok() {
                        self.touch_cached_file(&path);
                        self.enforce_feed_limits(bucket, Some(&path));
                    } else {
                        let _ = fs::remove_file(&tmp);
                    }
                } else {
                    let _ = fs::remove_file(&tmp);
                }
            }
        }
    }

    pub fn clear_feed(&self, board_id: &str, feed_type: &str) {
        let _ = fs::remove_file(self.feed_path(board_id, feed_type));
        if let Some(legacy_path) = self.legacy_board_feed_path(board_id, feed_type) {
            let _ = fs::remove_file(legacy_path);
        }
    }

    pub fn image_path_for_url(&self, url: &str) -> PathBuf {
        self.image_path_for_url_in(CacheBucket::General, url)
    }

    pub fn image_path_for_url_in(&self, bucket: CacheBucket, url: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let hash = hex::encode(hasher.finalize());
        let ext = url
            .split('?')
            .next()
            .and_then(|p| p.rsplit('.').next())
            .filter(|e| matches!(*e, "jpg" | "jpeg" | "png" | "webp" | "gif"))
            .unwrap_or("jpg");
        self.images_dir_for(bucket)
            .join(format!("{}.{}", hash, ext))
    }

    pub fn touch_cached_file(&self, path: &Path) {
        if let Ok(file) = fs::OpenOptions::new().write(true).open(path) {
            let _ = file.set_modified(SystemTime::now());
        }
    }

    pub fn enforce_image_limits(
        &self,
        bucket: CacheBucket,
        protected: Option<&Path>,
    ) -> EvictionReport {
        let (dir, max_bytes, max_files) = match bucket {
            CacheBucket::General => (
                &self.images_dir,
                self.limits.max_general_images_bytes,
                self.limits.max_general_images_count,
            ),
            CacheBucket::BoardPins => (
                &self.board_images_dir,
                self.limits.max_board_images_bytes,
                self.limits.max_board_images_count,
            ),
        };
        self.evict_dir_to_limits(dir, max_bytes, max_files, protected)
    }

    pub fn enforce_feed_limits(
        &self,
        bucket: CacheBucket,
        protected: Option<&Path>,
    ) -> EvictionReport {
        let (dir, max_bytes, max_files) = match bucket {
            CacheBucket::General => (
                &self.feeds_dir,
                self.limits.max_general_feeds_bytes,
                self.limits.max_general_feeds_count,
            ),
            CacheBucket::BoardPins => (
                &self.board_feeds_dir,
                self.limits.max_board_feeds_bytes,
                self.limits.max_board_feeds_count,
            ),
        };
        self.evict_dir_to_limits(dir, max_bytes, max_files, protected)
    }

    pub fn enforce_all_limits(&self) {
        self.enforce_image_limits(CacheBucket::General, None);
        self.enforce_image_limits(CacheBucket::BoardPins, None);
        self.enforce_feed_limits(CacheBucket::General, None);
        self.enforce_feed_limits(CacheBucket::BoardPins, None);
    }

    pub fn dir_stats(&self, dir: &Path) -> DirCacheStats {
        let Ok(read_dir) = fs::read_dir(dir) else {
            return DirCacheStats::default();
        };
        let mut stats = DirCacheStats::default();
        for entry in read_dir.flatten() {
            let path = entry.path();
            if is_temp_cache_file(&path) {
                continue;
            }
            if let Ok(meta) = entry.metadata() {
                if meta.is_file() {
                    stats.files += 1;
                    stats.bytes = stats.bytes.saturating_add(meta.len());
                }
            }
        }
        stats
    }

    fn evict_dir_to_limits(
        &self,
        dir: &Path,
        max_bytes: u64,
        max_files: usize,
        protected: Option<&Path>,
    ) -> EvictionReport {
        let _guard = self.evict_lock.lock().unwrap_or_else(|p| p.into_inner());
        let Ok(read_dir) = fs::read_dir(dir) else {
            return EvictionReport::default();
        };

        struct CacheEntry {
            path: PathBuf,
            size: u64,
            modified: SystemTime,
        }

        let mut total_bytes = 0u64;
        let mut entries = Vec::new();

        for entry in read_dir.flatten() {
            let path = entry.path();
            if is_temp_cache_file(&path) {
                continue;
            }
            let Ok(meta) = entry.metadata() else {
                continue;
            };
            if !meta.is_file() {
                continue;
            }
            let size = meta.len();
            let modified = meta.modified().unwrap_or(SystemTime::UNIX_EPOCH);
            total_bytes = total_bytes.saturating_add(size);
            entries.push(CacheEntry {
                path,
                size,
                modified,
            });
        }

        let mut remaining_files = entries.len();
        if total_bytes <= max_bytes && remaining_files <= max_files {
            return EvictionReport::default();
        }

        entries.sort_by(|a, b| a.modified.cmp(&b.modified).then_with(|| a.path.cmp(&b.path)));

        let mut report = EvictionReport::default();
        for entry in entries {
            if total_bytes <= max_bytes && remaining_files <= max_files {
                break;
            }
            if max_files > 0 && protected.is_some_and(|p| p == entry.path.as_path()) {
                continue;
            }
            if fs::remove_file(&entry.path).is_ok() {
                total_bytes = total_bytes.saturating_sub(entry.size);
                remaining_files = remaining_files.saturating_sub(1);
                report.evicted_files += 1;
                report.evicted_bytes = report.evicted_bytes.saturating_add(entry.size);
            }
        }

        report
    }
}

fn is_temp_cache_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.ends_with(".tmp") || name.contains(".part.")
}

impl Default for AppCache {
    fn default() -> Self {
        Self::new()
    }
}
