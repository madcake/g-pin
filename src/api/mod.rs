pub mod boards;
pub mod mutations;
pub mod parser;

use crate::cache::AppCache;
use anyhow::Result;
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, COOKIE, REFERER, USER_AGENT};

#[derive(Clone)]
pub struct PinterestClient {
    pub(crate) http: reqwest::Client,
    pub username: String,
    pub(crate) cache: AppCache,
}

impl PinterestClient {
    pub fn new(username: String, cookie_header: String, cache: AppCache) -> Result<Self> {
        let csrf_token = cookie_header
            .split(';')
            .find_map(|part| part.trim().strip_prefix("csrftoken=").map(str::to_string))
            .unwrap_or_default();

        let mut headers = HeaderMap::new();
        headers.insert(
            USER_AGENT,
            HeaderValue::from_static(
                "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
            ),
        );
        headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/javascript, */*; q=0.01"),
        );
        headers.insert(
            REFERER,
            HeaderValue::from_str(&format!("https://www.{}/", "pinterest.com"))?,
        );
        headers.insert("X-Requested-With", HeaderValue::from_static("XMLHttpRequest"));
        headers.insert("X-Pinterest-AppState", HeaderValue::from_static("active"));
        headers.insert(
            "X-Pinterest-PWS-Handler",
            HeaderValue::from_static("www/[username].js"),
        );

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
            cache,
        })
    }
}
