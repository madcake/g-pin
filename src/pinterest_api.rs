use crate::cache::AppCache;
use crate::models::{Board, PinData};
use anyhow::{anyhow, Result};
use reqwest::header::{HeaderMap, HeaderValue, COOKIE, REFERER, USER_AGENT};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Clone)]
pub struct PinterestClient {
    http: reqwest::Client,
    pub username: String,
    csrf_token: String,
    cache: AppCache,
}

impl PinterestClient {
    pub fn new(username: String, cookie_header: String, cache: AppCache) -> Result<Self> {
        let csrf_token = cookie_header
            .split(';')
            .find_map(|part| {
                let kv = part.trim();
                kv.strip_prefix("csrftoken=").map(|v| v.to_string())
            })
            .unwrap_or_default();

        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            ),
        );
        headers.insert(REFERER, HeaderValue::from_static("https://pinterest.com"));
        headers.insert("X-Requested-With", HeaderValue::from_static("XMLHttpRequest"));
        headers.insert("X-Pinterest-AppState", HeaderValue::from_static("active"));
        if !csrf_token.is_empty() {
            if let Ok(val) = HeaderValue::from_str(&csrf_token) {
                headers.insert("X-CSRFToken", val);
            }
        }
        if let Ok(val) = HeaderValue::from_str(&cookie_header) {
            headers.insert(COOKIE, val);
        }

        let http = reqwest::Client::builder()
            .default_headers(headers)
            .build()?;

        Ok(Self {
            http,
            username,
            csrf_token,
            cache,
        })
    }

    pub async fn fetch_boards(&self) -> Result<Vec<Board>> {
        let data_param = json!({
            "options": {
                "username": self.username,
                "page_size": 100,
                "field_set_key": "detailed"
            },
            "context": {}
        });

        let url = format!(
            "https://pinterest.com{}/&data={}",
            self.username,
            urlencoding_encode(&data_param.to_string())
        );

        let resp: Value = self.http.get(&url).send().await?.json().await?;
        let arr = resp["resource_response"]["data"]
            .as_array()
            .ok_or_else(|| anyhow!("Не удалось получить список досок (проверьте cookies)"))?;

        let mut boards = Vec::new();
        for item in arr {
            if let Some(id) = item["id"].as_str() {
                boards.push(Board {
                    id: id.to_string(),
                    name: item["name"].as_str().unwrap_or("Без названия").to_string(),
                    pin_count: item["pin_count"].as_u64().unwrap_or(0) as usize,
                });
            }
        }
        Ok(boards)
    }

    pub async fn fetch_board_feed(
        &self,
        board_id: &str,
        board_name: &str,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        let mut options = json!({
            "board_id": board_id,
            "page_size": 25,
            "field_set_key": "react_grid_pin"
        });
        if let Some(bm) = bookmark {
            options["bookmarks"] = json!([bm]);
        }

        let data_param = json!({ "options": options, "context": {} });
        let url = format!(
            "https://pinterest.com{}",
            urlencoding_encode(&data_param.to_string())
        );

        let resp: Value = self.http.get(&url).send().await?.json().await?;
        let next_bookmark = resp["resource_response"]["bookmark"]
            .as_str()
            .filter(|b| !b.is_empty() && *b != "-end-")
            .map(|s| s.to_string());

        let pins = parse_pin_list(&resp["resource_response"]["data"], board_name);
        Ok((pins, next_bookmark))
    }

    pub async fn search_pins(
        &self,
        query: &str,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        let mut options = json!({
            "query": query,
            "scope": "pins",
            "page_size": 25
        });
        if let Some(bm) = bookmark {
            options["bookmarks"] = json!([bm]);
        }

        let data_param = json!({ "options": options, "context": {} });
        let url = format!(
            "https://pinterest.com{}",
            urlencoding_encode(&data_param.to_string())
        );

        let resp: Value = self.http.get(&url).send().await?.json().await?;
        let next_bookmark = resp["resource_response"]["bookmark"]
            .as_str()
            .filter(|b| !b.is_empty() && *b != "-end-")
            .map(|s| s.to_string());

        let results = if resp["resource_response"]["data"]["results"].is_array() {
            &resp["resource_response"]["data"]["results"]
        } else {
            &resp["resource_response"]["data"]
        };

        Ok((parse_pin_list(results, "Рекомендации"), next_bookmark))
    }

    pub async fn repin(&self, board_id: &str, pin_id: &str) -> Result<()> {
        let data_param = json!({
            "options": {
                "board_id": board_id,
                "pin_id": pin_id
            },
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
            return Ok(path);
        }
        let bytes = self.http.get(url).send().await?.bytes().await?;
        tokio::fs::write(&path, &bytes).await?;
        Ok(path)
    }
}

fn parse_pin_list(arr_val: &Value, default_board: &str) -> Vec<PinData> {
    let Some(arr) = arr_val.as_array() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in arr {
        let Some(id) = item["id"].as_str() else { continue };
        let images = &item["images"];
        let preview_url = images["474x"]["url"]
            .as_str()
            .or_else(|| images["736x"]["url"].as_str())
            .or_else(|| images["orig"]["url"].as_str())
            .unwrap_or("");
        if preview_url.is_empty() {
            continue;
        }
        let orig_url = images["orig"]["url"]
            .as_str()
            .unwrap_or(preview_url)
            .to_string();

        let author = item["pinner"]["full_name"]
            .as_str()
            .or_else(|| item["pinner"]["username"].as_str())
            .unwrap_or("Неизвестен")
            .to_string();

        let board = item["board"]["name"]
            .as_str()
            .unwrap_or(default_board)
            .to_string();

        out.push(PinData {
            id: id.to_string(),
            title: item["title"].as_str().unwrap_or("").to_string(),
            description: item["description"]
                .as_str()
                .or_else(|| item["grid_description"].as_str())
                .unwrap_or("")
                .to_string(),
            author,
            board,
            link: item["link"].as_str().unwrap_or("").to_string(),
            pin_url: format!("https://pinterest.com{}/", id),
            preview_url: preview_url.to_string(),
            orig_url,
            repin_count: item["repin_count"].as_u64().unwrap_or(0),
        });
    }
    out
}

fn urlencoding_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
