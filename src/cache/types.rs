use std::fs;
use std::path::Path;

pub const MIN_VALID_IMAGE_BYTES: u64 = 256;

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
pub struct CacheSummary {
    pub general_images: DirCacheStats,
    pub general_feeds: DirCacheStats,
    pub board_images: DirCacheStats,
    pub board_feeds: DirCacheStats,
}

impl CacheSummary {
    pub fn total_general_bytes(&self) -> u64 {
        self.general_images
            .bytes
            .saturating_add(self.general_feeds.bytes)
    }

    pub fn total_board_bytes(&self) -> u64 {
        self.board_images
            .bytes
            .saturating_add(self.board_feeds.bytes)
    }

    pub fn total_bytes(&self) -> u64 {
        self.total_general_bytes()
            .saturating_add(self.total_board_bytes())
    }

    pub fn total_files(&self) -> usize {
        self.general_images.files
            + self.general_feeds.files
            + self.board_images.files
            + self.board_feeds.files
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EvictionReport {
    pub evicted_files: usize,
    pub evicted_bytes: u64,
}

pub fn format_bytes_human(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes < 1024 {
        format!("{} Б", bytes)
    } else if b < MB {
        format!("{:.1} КБ", b / KB)
    } else if b < GB {
        format!("{:.1} МБ", b / MB)
    } else {
        format!("{:.2} ГБ", b / GB)
    }
}

pub(crate) fn is_temp_cache_file(path: &Path) -> bool {
    let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
        return false;
    };
    name.ends_with(".tmp") || name.contains(".part.")
}

pub(super) fn migrate_file_if_missing(src: &Path, dst: &Path) {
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

pub(super) fn migrate_dir_files_if_missing(src_dir: &Path, dst_dir: &Path) {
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
