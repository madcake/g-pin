use anyhow::Result;
use reqwest::header::RETRY_AFTER;
use std::future::Future;
use std::time::Duration;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RetryConfig {
    pub max_retries: usize,
    pub initial_delay: Duration,
    pub max_delay: Duration,
    pub max_retry_after: Duration,
    pub backoff_factor: u32,
}

impl Default for RetryConfig {
    fn default() -> Self {
        Self {
            max_retries: 2,
            initial_delay: Duration::from_millis(300),
            max_delay: Duration::from_secs(4),
            max_retry_after: Duration::from_secs(15),
            backoff_factor: 2,
        }
    }
}

pub fn should_retry_http_status(status: reqwest::StatusCode) -> bool {
    matches!(status.as_u16(), 408 | 429 | 500 | 502 | 503 | 504)
}

pub fn should_retry_reqwest_error(err: &reqwest::Error) -> bool {
    err.is_timeout() || err.is_connect() || err.is_request()
}

pub fn parse_retry_after_header(value: &str) -> Option<Duration> {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Ok(secs) = trimmed.parse::<u64>() {
        return Some(Duration::from_secs(secs));
    }
    if let Ok(secs_f) = trimmed.parse::<f64>() {
        if secs_f.is_finite() && secs_f >= 0.0 {
            return Some(Duration::from_secs_f64(secs_f));
        }
    }
    None
}

pub fn compute_retry_delay(
    config: &RetryConfig,
    attempt_idx: usize,
    retry_after: Option<Duration>,
) -> Duration {
    let factor = config.backoff_factor.max(1);
    let multiplier = factor.saturating_pow(attempt_idx.min(10) as u32);
    let exp_delay = config
        .initial_delay
        .saturating_mul(multiplier)
        .min(config.max_delay);

    match retry_after {
        Some(ra) => exp_delay.max(ra).min(config.max_retry_after),
        None => exp_delay,
    }
}

pub async fn execute_request_with_retry(
    client: &reqwest::Client,
    request: reqwest::Request,
    config: &RetryConfig,
) -> Result<reqwest::Response> {
    let mut current = Some(request);
    let mut attempt = 0usize;

    loop {
        let req = current.take().expect("retry request available");
        let clone_for_retry = if attempt < config.max_retries {
            req.try_clone()
        } else {
            None
        };

        match client.execute(req).await {
            Ok(resp) => {
                if attempt < config.max_retries
                    && clone_for_retry.is_some()
                    && should_retry_http_status(resp.status())
                {
                    let retry_after = resp
                        .headers()
                        .get(RETRY_AFTER)
                        .and_then(|v| v.to_str().ok())
                        .and_then(parse_retry_after_header);
                    let delay = compute_retry_delay(config, attempt, retry_after);
                    tokio::time::sleep(delay).await;
                    current = clone_for_retry;
                    attempt += 1;
                    continue;
                }
                return Ok(resp);
            }
            Err(err) => {
                if attempt < config.max_retries
                    && clone_for_retry.is_some()
                    && should_retry_reqwest_error(&err)
                {
                    let delay = compute_retry_delay(config, attempt, None);
                    tokio::time::sleep(delay).await;
                    current = clone_for_retry;
                    attempt += 1;
                    continue;
                }
                return Err(err.into());
            }
        }
    }
}

pub async fn execute_with_backoff<T, E, F, Fut>(
    config: &RetryConfig,
    mut op: F,
    classify_retry_after: impl Fn(&Result<T, E>) -> Option<Option<Duration>>,
) -> Result<T, E>
where
    F: FnMut(usize) -> Fut,
    Fut: Future<Output = Result<T, E>>,
{
    let mut attempt = 0usize;
    loop {
        let outcome = op(attempt).await;
        if attempt < config.max_retries {
            if let Some(retry_after) = classify_retry_after(&outcome) {
                let delay = compute_retry_delay(config, attempt, retry_after);
                if !delay.is_zero() {
                    tokio::time::sleep(delay).await;
                }
                attempt += 1;
                continue;
            }
        }
        return outcome;
    }
}
