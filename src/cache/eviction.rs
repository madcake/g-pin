use super::types::is_temp_cache_file;
use super::{AppCache, CacheBucket, CacheSummary, DirCacheStats, EvictionReport};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

impl AppCache {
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

    pub fn cache_summary(&self) -> CacheSummary {
        CacheSummary {
            general_images: self.dir_stats(&self.images_dir),
            general_feeds: self.dir_stats(&self.feeds_dir),
            board_images: self.dir_stats(&self.board_images_dir),
            board_feeds: self.dir_stats(&self.board_feeds_dir),
        }
    }

    pub fn clear_general_cache(&self) -> EvictionReport {
        let imgs = self.evict_dir_to_limits(&self.images_dir, 0, 0, None);
        let feeds = self.evict_dir_to_limits(&self.feeds_dir, 0, 0, None);
        EvictionReport {
            evicted_files: imgs.evicted_files + feeds.evicted_files,
            evicted_bytes: imgs.evicted_bytes.saturating_add(feeds.evicted_bytes),
        }
    }

    pub fn clear_all_caches(&self) -> EvictionReport {
        let general = self.clear_general_cache();
        let b_imgs = self.evict_dir_to_limits(&self.board_images_dir, 0, 0, None);
        let b_feeds = self.evict_dir_to_limits(&self.board_feeds_dir, 0, 0, None);
        EvictionReport {
            evicted_files: general.evicted_files + b_imgs.evicted_files + b_feeds.evicted_files,
            evicted_bytes: general
                .evicted_bytes
                .saturating_add(b_imgs.evicted_bytes)
                .saturating_add(b_feeds.evicted_bytes),
        }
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
