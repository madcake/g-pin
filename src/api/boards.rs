use super::parser::parse_pin_list;
use super::PinterestClient;
use crate::models::{Board, PinData};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

fn endpoint(resource: &str, action: &str) -> String {
    format!(
        "https://www.{}/{}/{}/{}/",
        "pinterest.com", "resource", resource, action
    )
}

impl PinterestClient {
    pub async fn fetch_boards(&self) -> Result<Vec<Board>> {
        let data_param = json!({
            "options": {
                "username": self.username,
                "page_size": 100,
                "field_set_key": "detailed"
            },
            "context": {}
        });

        let source_url = format!("/{}/", self.username);
        let url = endpoint("BoardsResource", "get");
        let response = self
            .http
            .get(&url)
            .query(&[
                ("source_url", source_url),
                ("data", data_param.to_string()),
            ])
            .send()
            .await?;


        let status = response.status();
        let body = response.text().await?;
        let resp: Value = serde_json::from_str(&body)
            .map_err(|_| anyhow!("HTTP {}: не JSON-ответ ({})", status, &body[..body.len().min(120)]))?;

        let arr = resp["resource_response"]["data"]
            .as_array()
            .ok_or_else(|| anyhow!("Не удалось получить список досок (HTTP {})", status))?;

        Ok(arr
            .iter()
            .filter_map(|item| {
                item["id"].as_str().map(|id| Board {
                    id: id.to_string(),
                    name: item["name"].as_str().unwrap_or("Без названия").to_string(),
                    pin_count: item["pin_count"].as_u64().unwrap_or(0) as usize,
                })
            })
            .collect())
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
        let url = endpoint("BoardFeedResource", "get");
        let response = self
            .http
            .get(&url)
            .query(&[
                ("source_url", "/".to_string()),
                ("data", data_param.to_string()),
            ])
            .send()
            .await?;


        let body = response.text().await?;
        let resp: Value = serde_json::from_str(&body)
            .map_err(|e| anyhow!("Ошибка разбора ленты: {}", e))?;

        let next_bm = extract_bookmark(&resp);
        let pins = parse_pin_list(&resp["resource_response"]["data"], board_name);
        Ok((pins, next_bm))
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
        let url = endpoint("BaseSearchResource", "get");
        let response = self
            .http
            .get(&url)
            .query(&[
                ("source_url", "/search/pins/".to_string()),
                ("data", data_param.to_string()),
            ])
            .send()
            .await?;

        let body = response.text().await?;
        let resp: Value = serde_json::from_str(&body)
            .map_err(|e| anyhow!("Ошибка разбора поиска: {}", e))?;

        let next_bm = extract_bookmark(&resp);
        let results = if resp["resource_response"]["data"]["results"].is_array() {
            &resp["resource_response"]["data"]["results"]
        } else {
            &resp["resource_response"]["data"]
        };

        Ok((parse_pin_list(results, "Рекомендации"), next_bm))
    }
}

fn extract_bookmark(resp: &Value) -> Option<String> {
    resp["resource_response"]["bookmark"]
        .as_str()
        .filter(|b| !b.is_empty() && *b != "-end-")
        .map(str::to_string)
}
