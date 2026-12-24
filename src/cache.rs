use crate::models::{PinData, SavedAppState};
use anyhow::Result;
use sha2::{Digest, Sha256};
use std::collections::HashSet;
use std::fs;
use std::path::{Path, PathBuf};

#[derive(Clone)]
pub struct AppCache {
    pub cred_dir: PathBuf,
    pub feeds_dir: PathBuf,
    pub images_dir: PathBuf,
}

impl AppCache {
    pub fn new() -> Self {
        let base = std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."));
        let cred_dir = base.join("cred_root");
        let feeds_dir = base.join("cache").join("feeds");
        let images_dir = base.join("cache").join("images");

        let _ = fs::create_dir_all(&cred_dir);
        let _ = fs::create_dir_all(&feeds_dir);
        let _ = fs::create_dir_all(&images_dir);

        Self {
            cred_dir,
            feeds_dir,
            images_dir,
        }
    }

    pub fn session_file(&self) -> PathBuf {
        self.cred_dir.join("rust_session.json")
    }

    pub fn app_state_file(&self) -> PathBuf {
        self.cred_dir.join("app_state.json")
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

    pub fn existing_cached_image(&self, url: &str) -> Option<PathBuf> {
        let path = self.image_path_for_url(url);
        let meta = fs::metadata(&path).ok()?;
        (meta.is_file() && meta.len() >= 256).then_some(path)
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

    fn feed_path(&self, board_id: &str, feed_type: &str) -> PathBuf {
        let safe_id: String = board_id
            .chars()
            .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
            .collect();
        self.feeds_dir.join(format!("{}_{}.json", safe_id, feed_type))
    }

    pub fn load_feed(&self, board_id: &str, feed_type: &str) -> Vec<PinData> {
        let path = self.feed_path(board_id, feed_type);
        fs::read_to_string(path)
            .ok()
            .and_then(|s| serde_json::from_str(&s).ok())
            .unwrap_or_default()
    }

    pub fn append_feed(&self, board_id: &str, feed_type: &str, new_items: &[PinData]) {
        if new_items.is_empty() {
            return;
        }
        let mut existing = self.load_feed(board_id, feed_type);
        let mut seen: HashSet<String> = existing.iter().map(|x| x.id.clone()).collect();
        let mut changed = false;
        for item in new_items {
            if seen.insert(item.id.clone()) {
                existing.push(item.clone());
                changed = true;
            }
        }
        if changed {
            if let Ok(json) = serde_json::to_string(&existing) {
                let _ = fs::write(self.feed_path(board_id, feed_type), json);
            }
        }
    }

    pub fn clear_feed(&self, board_id: &str, feed_type: &str) {
        let _ = fs::remove_file(self.feed_path(board_id, feed_type));
    }

    pub fn image_path_for_url(&self, url: &str) -> PathBuf {
        let mut hasher = Sha256::new();
        hasher.update(url.as_bytes());
        let hash = hex::encode(hasher.finalize());
        let ext = url
            .split('?')
            .next()
            .and_then(|p| p.rsplit('.').next())
            .filter(|e| matches!(*e, "jpg" | "jpeg" | "png" | "webp" | "gif"))
            .unwrap_or("jpg");
        self.images_dir.join(format!("{}.{}", hash, ext))
    }
}

impl Default for AppCache {
    fn default() -> Self {
        Self::new()
    }
}
