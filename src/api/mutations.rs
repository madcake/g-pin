use super::PinterestClient;
use anyhow::{anyhow, Result};
use serde_json::json;
use std::path::PathBuf;

impl PinterestClient {
    pub async fn repin(&self, board_id: &str, pin_id: &str) -> Result<()> {
        let data_param = json!({
            "options": { "board_id": board_id, "pin_id": pin_id },
            "context": {}
        });

        let res = self
            .http
            .post("https://pinterest.com")
            .form(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .send()
            .await?;

        if !res.status().is_success() {
            return Err(anyhow!("Ошибка репина: HTTP {}", res.status()));
        }
        Ok(())
    }

    pub async fn create_pin_from_url(
        &self,
        board_id: &str,
        image_url: &str,
        title: &str,
        description: &str,
        link: &str,
    ) -> Result<()> {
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

        let res = self
            .http
            .post("https://pinterest.com")
            .form(&[
                ("source_url", "/".to_string()),
                ("data", data_param.to_string()),
            ])
            .send()
            .await?;

        if !res.status().is_success() {
            return Err(anyhow!("Ошибка создания пина: HTTP {}", res.status()));
        }
        Ok(())
    }

    pub async fn download_cached_image(&self, url: &str) -> Result<PathBuf> {
        let path = self.cache.image_path_for_url(url);
        if path.exists() {
            // Если файл в кэше не пустой — отдаём его
            if std::fs::metadata(&path).map(|m| m.len() > 256).unwrap_or(false) {
                return Ok(path);
            }
            let _ = std::fs::remove_file(&path);
        }

        let res = self
            .http
            .get(url)
            .header(reqwest::header::ACCEPT, "image/avif,image/webp,image/png,image/jpeg,*/*")
            .send()
            .await?;

        if !res.status().is_success() {
            return Err(anyhow!("HTTP {} при загрузке изображения", res.status()));
        }

        let bytes = res.bytes().await?;
        if bytes.len() < 256 {
            return Err(anyhow!("Получен пустой файл изображения"));
        }

        tokio::fs::write(&path, &bytes).await?;
        Ok(path)
    }
}
