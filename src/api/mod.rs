pub mod boards;
pub mod mutations;
pub mod parser;
pub mod retry;

use crate::cache::{AppCache, CacheBucket};
use anyhow::{anyhow, Result};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, COOKIE, ORIGIN, REFERER, USER_AGENT};
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::{Mutex, broadcast};

pub const API_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
pub const API_REQUEST_TIMEOUT: Duration = Duration::from_secs(20);
pub const MEDIA_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);
pub const POOL_IDLE_TIMEOUT: Duration = Duration::from_secs(90);
pub const TCP_KEEPALIVE: Duration = Duration::from_secs(30);
pub const API_POOL_MAX_IDLE_PER_HOST: usize = 8;
pub const MEDIA_POOL_MAX_IDLE_PER_HOST: usize = 16;
pub const DEFAULT_MAX_CONCURRENT_IMAGES: usize = 8;

const DEFAULT_USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";

pub(crate) type InFlightImageKey = (CacheBucket, String);
pub(crate) type InFlightImageSender = broadcast::Sender<Result<PathBuf, String>>;
pub(crate) type InFlightImageMap = HashMap<InFlightImageKey, InFlightImageSender>;

#[derive(Clone)]
pub struct PinterestClient {
    pub(crate) http: reqwest::Client,
    pub(crate) media_http: reqwest::Client,
    pub username: String,
    pub(crate) cache: AppCache,
    pub(crate) in_flight_images: Arc<Mutex<InFlightImageMap>>,
}

impl PinterestClient {
    pub fn build_api_headers(cookie_header: &str) -> Result<HeaderMap> {
        let trimmed_cookie = cookie_header.trim();
        if trimmed_cookie.is_empty() {
            return Err(anyhow!("Строка Cookie пуста."));
        }
        if trimmed_cookie
            .chars()
            .any(|c| matches!(c, '\r' | '\n' | '\0'))
        {
            return Err(anyhow!("Строка Cookie содержит недопустимые управляющие символы."));
        }

        let csrf_token = trimmed_cookie
            .split(';')
            .find_map(|part| {
                let (k, v) = part.trim().split_once('=')?;
                if k.trim().eq_ignore_ascii_case("csrftoken") {
                    Some(v.trim().trim_matches('"').to_string())
                } else {
                    None
                }
            })
            .unwrap_or_default();

        let mut api_headers = HeaderMap::new();
        api_headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
        api_headers.insert(
            ACCEPT,
            HeaderValue::from_static("application/json, text/javascript, */*; q=0.01"),
        );
        api_headers.insert(REFERER, HeaderValue::from_static("https://www.pinterest.com/"));
        api_headers.insert(ORIGIN, HeaderValue::from_static("https://www.pinterest.com"));
        api_headers.insert("X-Requested-With", HeaderValue::from_static("XMLHttpRequest"));
        api_headers.insert("X-Pinterest-AppState", HeaderValue::from_static("active"));
        api_headers.insert(
            "X-Pinterest-PWS-Handler",
            HeaderValue::from_static("www/[username].js"),
        );

        if !csrf_token.is_empty() {
            let csrf_val = HeaderValue::from_str(&csrf_token)
                .map_err(|_| anyhow!("Некорректное значение csrftoken для HTTP-заголовка."))?;
            api_headers.insert("X-CSRFToken", csrf_val);
        }
        let cookie_val = HeaderValue::from_str(trimmed_cookie)
            .map_err(|_| anyhow!("Некорректное значение Cookie для HTTP-заголовка."))?;
        api_headers.insert(COOKIE, cookie_val);
        Ok(api_headers)
    }

    pub fn build_media_headers() -> HeaderMap {
        let mut media_headers = HeaderMap::new();
        media_headers.insert(USER_AGENT, HeaderValue::from_static(DEFAULT_USER_AGENT));
        media_headers.insert(REFERER, HeaderValue::from_static("https://www.pinterest.com/"));
        media_headers.insert(
            ACCEPT,
            HeaderValue::from_static("image/avif,image/webp,image/png,image/jpeg,*/*"),
        );
        media_headers
    }

    pub fn new(username: String, cookie_header: String, cache: AppCache) -> Result<Self> {
        let api_headers = Self::build_api_headers(&cookie_header)?;
        let http = reqwest::Client::builder()
            .default_headers(api_headers)
            .connect_timeout(API_CONNECT_TIMEOUT)
            .timeout(API_REQUEST_TIMEOUT)
            .pool_max_idle_per_host(API_POOL_MAX_IDLE_PER_HOST)
            .pool_idle_timeout(POOL_IDLE_TIMEOUT)
            .tcp_keepalive(TCP_KEEPALIVE)
            .build()?;

        let media_headers = Self::build_media_headers();
        let media_http = reqwest::Client::builder()
            .default_headers(media_headers)
            .connect_timeout(API_CONNECT_TIMEOUT)
            .timeout(MEDIA_REQUEST_TIMEOUT)
            .pool_max_idle_per_host(MEDIA_POOL_MAX_IDLE_PER_HOST)
            .pool_idle_timeout(POOL_IDLE_TIMEOUT)
            .tcp_keepalive(TCP_KEEPALIVE)
            .build()?;

        Ok(Self {
            http,
            media_http,
            username,
            cache,
            in_flight_images: Arc::new(Mutex::new(HashMap::new())),
        })
    }

    pub fn build_media_request(&self, url: &str) -> Result<reqwest::Request> {
        Ok(self.media_http.get(url).build()?)
    }
}
