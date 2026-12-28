use crate::state::auth::NormalizedCookie;
use crate::state::auth::parse_and_normalize_cookie;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewCookieRecord<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub domain: Option<&'a str>,
    pub path: Option<&'a str>,
    pub http_only: bool,
    pub secure: bool,
}

pub fn is_pinterest_cookie_domain(domain: Option<&str>) -> bool {
    let Some(raw) = domain.map(str::trim) else {
        return true;
    };
    if raw.is_empty() {
        return true;
    }
    let normalized = raw.trim_start_matches('.').to_ascii_lowercase();
    normalized == "pinterest.com"
        || normalized.ends_with(".pinterest.com")
        || normalized.starts_with("pinterest.")
        || normalized.contains(".pinterest.")
}

fn cookie_domain_specificity(domain: Option<&str>, path: Option<&str>) -> (u8, usize, usize) {
    let norm = domain
        .map(str::trim)
        .unwrap_or_default()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let host_rank = if norm == "www.pinterest.com" {
        3
    } else if norm == "pinterest.com" {
        2
    } else if !norm.is_empty() {
        1
    } else {
        0
    };
    let path_len = path.map(str::trim).map_or(0, str::len);
    (host_rank, norm.len(), path_len)
}

pub fn cookie_header_from_webview_cookies<'a>(
    cookies: impl IntoIterator<Item = WebViewCookieRecord<'a>>,
) -> Option<NormalizedCookie> {
    let mut best_by_name: Vec<(String, String, (u8, usize, usize))> = Vec::new();

    for cookie in cookies {
        let name = cookie.name.trim();
        let value = cookie.value.trim();
        if name.is_empty()
            || value.is_empty()
            || name
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '=' | ';'))
            || value.chars().any(|c| c.is_control())
        {
            continue;
        }
        if !is_pinterest_cookie_domain(cookie.domain) {
            continue;
        }
        let rank = cookie_domain_specificity(cookie.domain, cookie.path);
        if let Some(existing) = best_by_name
            .iter_mut()
            .find(|(existing_name, _, _)| existing_name.eq_ignore_ascii_case(name))
        {
            if rank >= existing.2 {
                existing.0 = name.to_string();
                existing.1 = value.to_string();
                existing.2 = rank;
            }
        } else {
            best_by_name.push((name.to_string(), value.to_string(), rank));
        }
    }

    if best_by_name.is_empty() {
        return None;
    }

    let mut has_csrf = false;
    let mut has_sess = false;
    let mut seen = HashSet::new();
    let mut pairs = Vec::with_capacity(best_by_name.len());
    for (name, value, _) in best_by_name {
        let lower = name.to_ascii_lowercase();
        if lower == "csrftoken" && !value.trim().trim_matches('"').trim().is_empty() {
            has_csrf = true;
        } else if name == "_pinterest_sess" && !value.trim().trim_matches('"').trim().is_empty() {
            has_sess = true;
        }
        if seen.insert(lower) {
            pairs.push(format!("{name}={value}"));
        }
    }

    if !has_csrf || !has_sess {
        return None;
    }

    let header = pairs.join("; ");
    parse_and_normalize_cookie(&header).ok()
}

pub fn extract_normalized_cookie_from_wry(
    cookies: &[wry::cookie::Cookie<'static>],
) -> Option<NormalizedCookie> {
    cookie_header_from_webview_cookies(cookies.iter().map(|cookie| WebViewCookieRecord {
        name: cookie.name(),
        value: cookie.value(),
        domain: cookie.domain(),
        path: cookie.path(),
        http_only: cookie.http_only().unwrap_or(false),
        secure: cookie.secure().unwrap_or(false),
    }))
}

pub fn should_attempt_cookie_verification(
    candidate_header: &str,
    last_failed_header: Option<&str>,
    page_reloaded_since_fail: bool,
    elapsed_since_fail_ms: u128,
) -> bool {
    match last_failed_header {
        None => true,
        Some(prev) if prev != candidate_header => true,
        Some(_) => page_reloaded_since_fail && elapsed_since_fail_ms >= 2500,
    }
}
