use crate::models::{PinData, SavedAppState};
use anyhow::Result;
use gpui_kit::component::dock::DockAreaState;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::SystemTime;

const MIN_VALID_IMAGE_BYTES: u64 = 256;
#[cfg(target_os = "macos")]
const KEYCHAIN_SERVICE: &str = "com.gpin.auth";
#[cfg(target_os = "macos")]
const KEYCHAIN_ACCOUNT: &str = "session";
#[cfg(target_os = "windows")]
const WINDOWS_CRED_TARGET: &str = "gpin:session";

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
    config_session_file: Option<PathBuf>,
    use_os_keychain: bool,
    evict_lock: Arc<Mutex<()>>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OsStorageDirs {
    pub data_dir: PathBuf,
    pub cache_dir: PathBuf,
    pub session_file: PathBuf,
}

impl AppCache {
    pub fn default_config_session_file() -> Option<PathBuf> {
        Some(Self::resolve_os_storage_dirs_for(
            cfg!(target_os = "macos"),
            dirs::home_dir(),
            dirs::data_local_dir(),
            dirs::cache_dir(),
            dirs::config_dir(),
        ).session_file)
    }

    pub fn default_storage_dirs() -> OsStorageDirs {
        Self::resolve_os_storage_dirs_for(
            cfg!(target_os = "macos"),
            dirs::home_dir(),
            dirs::data_local_dir(),
            dirs::cache_dir(),
            dirs::config_dir(),
        )
    }

    pub fn resolve_os_storage_dirs_for(
        is_macos: bool,
        home_dir: Option<PathBuf>,
        data_local_dir: Option<PathBuf>,
        cache_dir: Option<PathBuf>,
        config_dir: Option<PathBuf>,
    ) -> OsStorageDirs {
        if is_macos {
            let root = home_dir
                .map(|h| h.join(".gpin"))
                .or_else(|| data_local_dir.clone().map(|d| d.join("gpin")))
                .unwrap_or_else(|| PathBuf::from(".gpin"));
            return OsStorageDirs {
                data_dir: root.clone(),
                cache_dir: root.join("cache"),
                session_file: root.join("session.json"),
            };
        }

        let fallback_root = home_dir
            .map(|h| h.join(".gpin"))
            .unwrap_or_else(|| PathBuf::from(".gpin"));

        let data_dir = data_local_dir
            .map(|d| d.join("gpin"))
            .unwrap_or_else(|| fallback_root.clone());
        let cache_dir = cache_dir
            .map(|c| c.join("gpin"))
            .unwrap_or_else(|| data_dir.join("cache"));
        let session_file = config_dir
            .map(|c| c.join("gpin").join("session.json"))
            .unwrap_or_else(|| data_dir.join("session.json"));

        OsStorageDirs {
            data_dir,
            cache_dir,
            session_file,
        }
    }

    pub fn new() -> Self {
        let storage = Self::default_storage_dirs();
        let legacy_base = std::env::current_dir().ok();
        let cache = Self::with_storage_dirs(
            storage.data_dir,
            storage.cache_dir,
            Some(storage.session_file),
            cfg!(any(target_os = "macos", target_os = "windows")),
        );
        if let Some(legacy_root) = legacy_base {
            cache.migrate_legacy_dir_if_needed(&legacy_root);
        }
        cache.enforce_all_limits();
        cache
    }

    pub fn with_root(base: impl AsRef<Path>) -> Self {
        let base = base.as_ref();
        Self::with_storage_dirs(base.join("cred_root"), base.join("cache"), None, false)
    }

    pub fn with_storage_dirs(
        data_dir: impl AsRef<Path>,
        cache_dir: impl AsRef<Path>,
        config_session_file: Option<PathBuf>,
        use_os_keychain: bool,
    ) -> Self {
        let cred_dir = data_dir.as_ref().to_path_buf();
        let cache_root = cache_dir.as_ref();
        let feeds_dir = cache_root.join("feeds");
        let images_dir = cache_root.join("images");
        let board_feeds_dir = cache_root.join("board_pins").join("feeds");
        let board_images_dir = cache_root.join("board_pins").join("images");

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
            config_session_file,
            use_os_keychain,
            evict_lock: Arc::new(Mutex::new(())),
        }
    }

    pub fn migrate_legacy_dir_if_needed(&self, legacy_base: &Path) {
        let legacy_cred = legacy_base.join("cred_root");
        if legacy_cred != self.cred_dir && legacy_cred.is_dir() {
            migrate_file_if_missing(&legacy_cred.join("app_state.json"), &self.app_state_file());
            migrate_file_if_missing(&legacy_cred.join("dock_layout.json"), &self.dock_state_file());

            let legacy_session = legacy_cred.join("rust_session.json");
            if legacy_session.is_file() {
                if let Ok(raw) = fs::read_to_string(&legacy_session) {
                    if let Some((user, cookie)) = parse_session_json(&raw) {
                        if self.load_session().is_none() && self.save_session(&user, &cookie).is_ok() {
                            let _ = fs::remove_file(&legacy_session);
                        }
                    }
                }
            }
        }

        let legacy_cache = legacy_base.join("cache");
        let target_cache = self.feeds_dir.parent().map(Path::to_path_buf);
        if let Some(target_cache) = target_cache {
            if legacy_cache != target_cache && legacy_cache.is_dir() {
                migrate_dir_files_if_missing(&legacy_cache.join("feeds"), &self.feeds_dir);
                migrate_dir_files_if_missing(&legacy_cache.join("images"), &self.images_dir);
                migrate_dir_files_if_missing(
                    &legacy_cache.join("board_pins").join("feeds"),
                    &self.board_feeds_dir,
                );
                migrate_dir_files_if_missing(
                    &legacy_cache.join("board_pins").join("images"),
                    &self.board_images_dir,
                );
            }
        }
    }

    pub fn with_config_session_path(mut self, path: impl AsRef<Path>) -> Self {
        self.config_session_file = Some(path.as_ref().to_path_buf());
        self
    }

    pub fn config_session_file(&self) -> Option<&Path> {
        self.config_session_file.as_deref()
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
        let json = serde_json::to_string_pretty(&payload)?;

        if self.use_os_keychain && save_session_to_os_keychain(json.as_bytes()).is_ok() {
            if let Some(cfg_path) = &self.config_session_file {
                remove_file_if_exists(cfg_path)?;
            }
            remove_file_if_exists(&self.session_file())?;
            return Ok(());
        }

        if let Some(cfg_path) = &self.config_session_file {
            write_secure_session_file(cfg_path, &json)?;
            if cfg_path != &self.session_file() {
                remove_file_if_exists(&self.session_file())?;
            }
            return Ok(());
        }

        write_secure_session_file(&self.session_file(), &json)?;
        Ok(())
    }

    pub fn load_session(&self) -> Option<(String, String)> {
        if self.use_os_keychain {
            if let Some(raw) = load_session_from_os_keychain() {
                if let Some(parsed) = parse_session_json(&raw) {
                    return Some(parsed);
                }
            }
        }

        if let Some(cfg_path) = &self.config_session_file {
            if let Ok(raw) = fs::read_to_string(cfg_path) {
                if let Some(parsed) = parse_session_json(&raw) {
                    return Some(parsed);
                }
            }
        }

        let legacy_path = self.session_file();
        let raw = fs::read_to_string(&legacy_path).ok()?;
        let (user, cookie) = parse_session_json(&raw)?;
        if self.use_os_keychain || self.config_session_file.is_some() {
            let _ = self.save_session(&user, &cookie);
        }
        Some((user, cookie))
    }

    pub fn clear_session(&self) -> Result<()> {
        if self.use_os_keychain {
            delete_session_from_os_keychain();
        }
        if let Some(cfg_path) = &self.config_session_file {
            remove_file_if_exists(cfg_path)?;
        }
        remove_file_if_exists(&self.session_file())?;
        Ok(())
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

    pub fn remove_pin_from_feed(&self, board_id: &str, feed_type: &str, pin_id: &str) -> bool {
        let mut existing = self.load_feed(board_id, feed_type);
        let original_len = existing.len();
        existing.retain(|p| p.id != pin_id);
        if existing.len() == original_len {
            return false;
        }

        let path = self.feed_path(board_id, feed_type);
        let bucket = Self::feed_bucket(feed_type);
        if existing.is_empty() {
            self.clear_feed(board_id, feed_type);
            return true;
        }

        if let Some(parent) = path.parent() {
            let _ = fs::create_dir_all(parent);
        }
        if let Ok(json) = serde_json::to_string(&existing) {
            let tmp = path.with_extension("json.tmp");
            if fs::write(&tmp, json).is_ok() {
                if fs::rename(&tmp, &path).is_ok() {
                    self.touch_cached_file(&path);
                    self.enforce_feed_limits(bucket, Some(&path));
                    return true;
                }
                let _ = fs::remove_file(&tmp);
            } else {
                let _ = fs::remove_file(&tmp);
            }
        }
        false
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

fn parse_session_json(raw: &str) -> Option<(String, String)> {
    let val: serde_json::Value = serde_json::from_str(raw).ok()?;
    let user = val.get("username")?.as_str()?.trim().to_string();
    let cookie = val.get("cookie")?.as_str()?.trim().to_string();
    if user.is_empty() || cookie.is_empty() {
        return None;
    }
    Some((user, cookie))
}

fn remove_file_if_exists(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(err.into()),
    }
}

fn write_secure_session_file(path: &Path, json: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
        #[cfg(unix)]
        {
            let _ = fs::set_permissions(parent, fs::Permissions::from_mode(0o700));
        }
    }

    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json)?;
    #[cfg(unix)]
    {
        fs::set_permissions(&tmp, fs::Permissions::from_mode(0o600))?;
    }
    fs::rename(&tmp, path)?;
    #[cfg(unix)]
    {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn save_session_to_os_keychain(payload: &[u8]) -> Result<()> {
    security_framework::passwords::set_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
        payload,
    )?;
    Ok(())
}

#[cfg(target_os = "macos")]
fn load_session_from_os_keychain() -> Option<String> {
    let bytes =
        security_framework::passwords::get_generic_password(KEYCHAIN_SERVICE, KEYCHAIN_ACCOUNT)
            .ok()?;
    String::from_utf8(bytes).ok()
}

#[cfg(target_os = "macos")]
fn delete_session_from_os_keychain() {
    let _ = security_framework::passwords::delete_generic_password(
        KEYCHAIN_SERVICE,
        KEYCHAIN_ACCOUNT,
    );
}

#[cfg(target_os = "windows")]
fn encode_wide_null(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

#[cfg(target_os = "windows")]
fn save_session_to_os_keychain(payload: &[u8]) -> Result<()> {
    use windows::core::PWSTR;
    use windows::Win32::Security::Credentials::{
        CredWriteW, CREDENTIALW, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC,
    };

    let mut target = encode_wide_null(WINDOWS_CRED_TARGET);
    let mut blob = payload.to_vec();
    let cred = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: u32::try_from(blob.len())?,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        ..Default::default()
    };
    unsafe { CredWriteW(&cred, 0) }?;
    Ok(())
}

#[cfg(target_os = "windows")]
fn load_session_from_os_keychain() -> Option<String> {
    use std::ffi::c_void;
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{
        CredFree, CredReadW, CREDENTIALW, CRED_TYPE_GENERIC,
    };

    let target = encode_wide_null(WINDOWS_CRED_TARGET);
    let mut cred_ptr: *mut CREDENTIALW = std::ptr::null_mut();
    unsafe {
        CredReadW(
            PCWSTR(target.as_ptr()),
            CRED_TYPE_GENERIC,
            None,
            &mut cred_ptr,
        )
        .ok()?;
    }
    if cred_ptr.is_null() {
        return None;
    }

    let result = unsafe {
        let cred = &*cred_ptr;
        if cred.CredentialBlob.is_null() || cred.CredentialBlobSize == 0 {
            None
        } else {
            let slice =
                std::slice::from_raw_parts(cred.CredentialBlob, cred.CredentialBlobSize as usize);
            std::str::from_utf8(slice).ok().map(str::to_string)
        }
    };
    unsafe { CredFree(cred_ptr as *const c_void) };
    result
}

#[cfg(target_os = "windows")]
fn delete_session_from_os_keychain() {
    use windows::core::PCWSTR;
    use windows::Win32::Security::Credentials::{CredDeleteW, CRED_TYPE_GENERIC};

    let target = encode_wide_null(WINDOWS_CRED_TARGET);
    unsafe {
        let _ = CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None);
    }
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn save_session_to_os_keychain(_payload: &[u8]) -> Result<()> {
    Err(anyhow::anyhow!("OS Keychain is not configured on this platform"))
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn load_session_from_os_keychain() -> Option<String> {
    None
}

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
fn delete_session_from_os_keychain() {}

fn migrate_file_if_missing(src: &Path, dst: &Path) {
    if !src.is_file() || dst.exists() {
        return;
    }
    if let Some(parent) = dst.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if fs::rename(src, dst).is_err() && fs::copy(src, dst).is_ok() {
        let _ = fs::remove_file(src);
    }
}

fn migrate_dir_files_if_missing(src_dir: &Path, dst_dir: &Path) {
    let Ok(entries) = fs::read_dir(src_dir) else {
        return;
    };
    let _ = fs::create_dir_all(dst_dir);
    for entry in entries.flatten() {
        let src = entry.path();
        if is_temp_cache_file(&src) {
            continue;
        }
        let Ok(meta) = entry.metadata() else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Some(name) = src.file_name() else {
            continue;
        };
        let dst = dst_dir.join(name);
        if dst.exists() {
            let _ = fs::remove_file(&src);
            continue;
        }
        if fs::rename(&src, &dst).is_err() && fs::copy(&src, &dst).is_ok() {
            let _ = fs::remove_file(&src);
        }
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
