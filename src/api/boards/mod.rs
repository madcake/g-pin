mod endpoints;
mod parsers;
mod recommendations;

pub use parsers::*;

use super::retry::{RetryConfig, execute_request_with_retry};
use super::PinterestClient;
use anyhow::Result;
use serde_json::{json, Value};

pub(super) fn endpoint_with_base(base_url: &str, resource: &str, action: &str) -> String {
    format!(
        "{}/resource/{}/{}/",
        base_url.trim_end_matches('/'),
        resource,
        action
    )
}

pub fn normalize_bookmark(bookmark: Option<&str>) -> Option<&str> {
    bookmark
        .map(str::trim)
        .filter(|b| !b.is_empty() && *b != "-end-")
}

pub(super) fn is_end_bookmark(bookmark: Option<&str>) -> bool {
    bookmark.map(str::trim) == Some("-end-")
}

impl PinterestClient {
    pub(super) async fn execute_text_request(
        &self,
        request: reqwest::Request,
    ) -> Result<(reqwest::StatusCode, String)> {
        let response =
            execute_request_with_retry(&self.http, request, &RetryConfig::default()).await?;
        let status = response.status();
        let body = response.text().await?;
        Ok((status, body))
    }

    pub fn build_resource_get_request(
        &self,
        base_url: &str,
        resource: &str,
        action: &str,
        source_url: &str,
        options: Value,
        context: Value,
    ) -> Result<reqwest::Request> {
        let data_param = json!({ "options": options, "context": context });
        let url = endpoint_with_base(base_url, resource, action);
        Ok(self
            .http
            .get(&url)
            .query(&[("source_url", source_url), ("data", &data_param.to_string())])
            .build()?)
    }
}
