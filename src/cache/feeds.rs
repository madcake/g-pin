use super::{AppCache, CacheBucket, MIN_VALID_IMAGE_BYTES};
use crate::models::PinData;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

impl AppCache {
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
}
