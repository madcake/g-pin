mod eviction;
mod feeds;
mod session;
mod types;

pub use types::{
    CacheBucket, CacheLimits, CacheSummary, DirCacheStats, EvictionReport, MIN_VALID_IMAGE_BYTES,
    format_bytes_human,
};

use crate::models::SavedAppState;
use anyhow::Result;
use gpui_kit::component::dock::DockAreaState;
use session::parse_session_json;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use types::{migrate_dir_files_if_missing, migrate_file_if_missing};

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
        Some(
            Self::resolve_os_storage_dirs_for(
                cfg!(target_os = "macos"),
                dirs::home_dir(),
                dirs::data_local_dir(),
                dirs::cache_dir(),
                dirs::config_dir(),
            )
            .session_file,
        )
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
        let use_os_keychain = Self::should_use_os_keychain_for(
            cfg!(any(target_os = "macos", target_os = "windows")),
            cfg!(debug_assertions),
            std::env::var("GPIN_USE_KEYCHAIN").ok().as_deref(),
        );
        let cache = Self::with_storage_dirs(
            storage.data_dir,
            storage.cache_dir,
            Some(storage.session_file),
            use_os_keychain,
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
                        if self.load_session().is_none() && self.save_session(&user, &cookie).is_ok()
                        {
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

    pub fn normalize_existing_dir(path: Option<&Path>) -> Option<PathBuf> {
        path.filter(|p| p.is_dir()).map(Path::to_path_buf)
    }
}

impl Default for AppCache {
    fn default() -> Self {
        Self::new()
    }
}
