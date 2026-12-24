use super::{DEFAULT_MAX_CONCURRENT_IMAGES, InFlightImageMap, InFlightImageSender, PinterestClient};
use crate::models::PinData;
use anyhow::{Result, anyhow};
use serde_json::json;
use std::future::Future;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use tokio::sync::{Mutex, Semaphore, broadcast};
use tokio::task::JoinSet;

const MIN_VALID_IMAGE_BYTES: u64 = 256;
pub const REPIN_ENDPOINT: &str = "https://www.pinterest.com/resource/RepinResource/create/";
pub const CREATE_PIN_ENDPOINT: &str = "https://www.pinterest.com/resource/PinResource/create/";
static TEMP_FILE_SEQ: AtomicU64 = AtomicU64::new(0);

pub fn parse_mutation_response(
    status: reqwest::StatusCode,
    body: &str,
    action_label: &str,
) -> Result<()> {
    let trimmed = body.trim();
    if trimmed.is_empty() {
        return Err(anyhow!(
            "Ошибка {}: пустой ответ сервера (HTTP {})",
            action_label,
            status
        ));
    }

    let resp: serde_json::Value = match serde_json::from_str(trimmed) {
        Ok(val) => val,
        Err(_) => {
            return Err(anyhow!(
                "Ошибка {}: HTTP {}, неожиданный не-JSON ответ ({})",
                action_label,
                status,
                &trimmed[..trimmed.len().min(120)]
            ));
        }
    };

    let err = &resp["resource_response"]["error"];
    if !err.is_null() {
        let err_msg = err["message"]
            .as_str()
            .or_else(|| err["message_detail"].as_str())
            .or_else(|| err.as_str())
            .unwrap_or("отклонено сервером Pinterest");
        return Err(anyhow!(
            "Ошибка {} (HTTP {}): {}",
            action_label,
            status,
            err_msg
        ));
    }

    if !status.is_success() {
        return Err(anyhow!("Ошибка {}: HTTP {}", action_label, status));
    }

    if resp["resource_response"]["status"].as_str() == Some("failure") {
        return Err(anyhow!(
            "Ошибка {}: сервер вернул статус failure",
            action_label
        ));
    }

    if resp.get("resource_response").is_none() {
        return Err(anyhow!(
            "Ошибка {}: некорректная структура ответа сервера",
            action_label
        ));
    }

    Ok(())
}

async fn is_valid_cached_file(path: &Path) -> bool {
    tokio::fs::metadata(path)
        .await
        .map(|m| m.is_file() && m.len() >= MIN_VALID_IMAGE_BYTES)
        .unwrap_or(false)
}

fn temp_part_path(dest: &Path) -> PathBuf {
    let seq = TEMP_FILE_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("image");
    dest.with_file_name(format!("{}.part.{}.{}", name, pid, seq))
}

struct InFlightGuard {
    url: String,
    map: Arc<Mutex<InFlightImageMap>>,
    tx: Option<InFlightImageSender>,
}

impl InFlightGuard {
    async fn finish(mut self, result: Result<PathBuf, String>) {
        if let Some(tx) = self.tx.take() {
            let mut guard = self.map.lock().await;
            guard.remove(&self.url);
            drop(guard);
            let _ = tx.send(result);
        }
    }
}

impl Drop for InFlightGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.tx.take() {
            let url = self.url.clone();
            let map = Arc::clone(&self.map);
            let removed = if let Ok(mut guard) = map.try_lock() {
                guard.remove(&url);
                true
            } else {
                false
            };
            if removed {
                let _ = tx.send(Err("Загрузка отменена".to_string()));
            } else if let Ok(handle) = tokio::runtime::Handle::try_current() {
                handle.spawn(async move {
                    let mut guard = map.lock().await;
                    guard.remove(&url);
                    drop(guard);
                    let _ = tx.send(Err("Загрузка отменена".to_string()));
                });
            }
        }
    }
}

impl PinterestClient {
    pub fn build_repin_request(
        &self,
        post_url: &str,
        board_id: &str,
        pin_id: &str,
    ) -> Result<reqwest::Request> {
        let board_id = board_id.trim();
        let pin_id = pin_id.trim();
        if board_id.is_empty() {
            return Err(anyhow!("Не указан ID доски для репина"));
        }
        if pin_id.is_empty() {
            return Err(anyhow!("Не указан ID пина для репина"));
        }

        let data_param = json!({
            "options": {
                "board_id": board_id,
                "pin_id": pin_id,
            },
            "context": {}
        });

        Ok(self
            .http
            .post(post_url)
            .form(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .build()?)
    }

    pub async fn repin(&self, board_id: &str, pin_id: &str) -> Result<()> {
        self.repin_with(REPIN_ENDPOINT, board_id, pin_id, |req| {
            let client = self.clone();
            async move {
                let res = client.http.execute(req).await?;
                let status = res.status();
                let body = res.text().await?;
                Ok((status, body))
            }
        })
        .await
    }

    pub async fn repin_with<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        pin_id: &str,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let req = self.build_repin_request(post_url, board_id, pin_id)?;
        let (status, body) = executor(req).await?;
        parse_mutation_response(status, &body, "репина")
    }

    pub fn build_create_pin_request(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<reqwest::Request> {
        let data_param = json!({
            "options": {
                "board_id": board_id,
                "image_url": image_url,
                "title": title,
                "description": description,
                "link": link,
                "method": "scraped"
            },
            "context": {}
        });

        Ok(self
            .http
            .post(post_url)
            .form(&[
                ("source_url", "/".to_string()),
                ("data", data_param.to_string()),
            ])
            .build()?)
    }

    pub async fn create_pin_from_url(
        &self,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
        self.create_pin_from_url_with(
            CREATE_PIN_ENDPOINT,
            board_id,
            image_url,
            title,
            description,
            link,
            |req| {
                let client = self.clone();
                async move {
                    let res = client.http.execute(req).await?;
                    let status = res.status();
                    let body = res.text().await?;
                    Ok((status, body))
                }
            },
        )
        .await
    }

    #[allow(clippy::too_many_arguments)]
    pub async fn create_pin_from_url_with<F, Fut>(
        &self,
        post_url: &str,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
        executor: F,
    ) -> Result<()>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let req = self.build_create_pin_request(
            post_url,
            board_id,
            image_url,
            title,
            description,
            link,
        )?;
        let (status, body) = executor(req).await?;
        parse_mutation_response(status, &body, "создания пина")
    }

    async fn fetch_image_bytes(&self, url: &str) -> Result<Vec<u8>> {
        let request = self.build_media_request(url)?;
        let res = self.media_http.execute(request).await?;
        if !res.status().is_success() {
            return Err(anyhow!("HTTP {} при загрузке изображения", res.status()));
        }
        let bytes = res.bytes().await?;
        Ok(bytes.to_vec())
    }

    pub async fn download_cached_image(&self, url: &str) -> Result<PathBuf> {
        let client = self.clone();
        self.download_cached_image_with(url, move |u| async move {
            client.fetch_image_bytes(&u).await
        })
        .await
    }

    /// Загружает изображение с дисковым кэшированием, дедупликацией одновременных
    /// запросов к одному URL (singleflight) и атомарной записью через `.part`-файл.
    pub async fn download_cached_image_with<F, Fut>(
        &self,
        url: &str,
        fetcher: F,
    ) -> Result<PathBuf>
    where
        F: FnOnce(String) -> Fut,
        Fut: Future<Output = Result<Vec<u8>>>,
    {
        if url.trim().is_empty() {
            return Err(anyhow!("Пустой URL изображения"));
        }

        let path = self.cache.image_path_for_url(url);
        if is_valid_cached_file(&path).await {
            return Ok(path);
        }

        enum Role {
            Leader(InFlightGuard),
            Follower(broadcast::Receiver<Result<PathBuf, String>>),
        }

        let role = {
            let mut guard = self.in_flight_images.lock().await;
            if is_valid_cached_file(&path).await {
                return Ok(path);
            }
            if let Some(existing_tx) = guard.get(url) {
                Role::Follower(existing_tx.subscribe())
            } else {
                let (tx, _rx) = broadcast::channel(1);
                guard.insert(url.to_string(), tx.clone());
                Role::Leader(InFlightGuard {
                    url: url.to_string(),
                    map: Arc::clone(&self.in_flight_images),
                    tx: Some(tx),
                })
            }
        };

        match role {
            Role::Follower(mut rx) => match rx.recv().await {
                Ok(Ok(p)) => Ok(p),
                Ok(Err(msg)) => Err(anyhow!("{}", msg)),
                Err(_) => Err(anyhow!("Потерян результат параллельной загрузки")),
            },
            Role::Leader(flight_guard) => {
                let outcome = async {
                    if let Some(parent) = path.parent() {
                        let _ = tokio::fs::create_dir_all(parent).await;
                    }
                    let _ = tokio::fs::remove_file(&path).await;

                    let bytes = fetcher(url.to_string()).await?;
                    if (bytes.len() as u64) < MIN_VALID_IMAGE_BYTES {
                        return Err(anyhow!("Получен пустой файл изображения"));
                    }

                    let tmp_path = temp_part_path(&path);
                    if let Err(e) = tokio::fs::write(&tmp_path, &bytes).await {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return Err(e.into());
                    }
                    if let Err(e) = tokio::fs::rename(&tmp_path, &path).await {
                        let _ = tokio::fs::remove_file(&tmp_path).await;
                        return Err(e.into());
                    }
                    Ok(path.clone())
                }
                .await;

                match outcome {
                    Ok(saved) => {
                        flight_guard.finish(Ok(saved.clone())).await;
                        Ok(saved)
                    }
                    Err(e) => {
                        let msg = e.to_string();
                        flight_guard.finish(Err(msg)).await;
                        Err(e)
                    }
                }
            }
        }
    }

    pub async fn download_pin_previews(&self, pins: Vec<PinData>) -> Vec<(PinData, Option<PathBuf>)> {
        let client = self.clone();
        self.download_pin_previews_with(
            pins,
            DEFAULT_MAX_CONCURRENT_IMAGES,
            move |url| {
                let client = client.clone();
                async move { client.fetch_image_bytes(&url).await }
            },
        )
        .await
    }

    pub async fn download_pin_previews_with<F, Fut>(
        &self,
        pins: Vec<PinData>,
        max_concurrent: usize,
        fetcher: F,
    ) -> Vec<(PinData, Option<PathBuf>)>
    where
        F: Fn(String) -> Fut + Send + Sync + 'static,
        Fut: Future<Output = Result<Vec<u8>>> + Send + 'static,
    {
        if pins.is_empty() {
            return Vec::new();
        }

        let total = pins.len();
        let mut results: Vec<Option<(PinData, Option<PathBuf>)>> = vec![None; total];
        let semaphore = Arc::new(Semaphore::new(max_concurrent.max(1)));
        let fetcher = Arc::new(fetcher);
        let mut join_set = JoinSet::new();

        for (idx, pin) in pins.into_iter().enumerate() {
            let client = self.clone();
            let semaphore = Arc::clone(&semaphore);
            let fetcher = Arc::clone(&fetcher);
            join_set.spawn(async move {
                let path = match semaphore.acquire_owned().await {
                    Ok(_permit) => {
                        let url = pin.preview_url.clone();
                        let fetcher_inner = Arc::clone(&fetcher);
                        client
                            .download_cached_image_with(&url, move |u| fetcher_inner(u))
                            .await
                            .ok()
                    }
                    Err(_) => None,
                };
                (idx, pin, path)
            });
        }

        while let Some(joined) = join_set.join_next().await {
            if let Ok((idx, pin, path)) = joined {
                results[idx] = Some((pin, path));
            }
        }

        results.into_iter().flatten().collect()
    }
}
