use super::parser::parse_pin_list;
use super::PinterestClient;
use crate::models::{Board, PinData};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

fn endpoint_with_base(base_url: &str, resource: &str, action: &str) -> String {
    format!(
        "{}/resource/{}/{}/",
        base_url.trim_end_matches('/'),
        resource,
        action
    )
}

fn endpoint(resource: &str, action: &str) -> String {
    endpoint_with_base("https://www.pinterest.com", resource, action)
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

    pub async fn board_recommendations(
        &self,
        board_id: &str,
        page_size: usize,
        bookmark: Option<String>,
        reset_bookmark: bool,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.board_recommendations_with_base(
            "https://www.pinterest.com",
            board_id,
            page_size,
            bookmark,
            reset_bookmark,
        )
        .await
    }

    pub(crate) async fn board_recommendations_with_base(
        &self,
        base_url: &str,
        board_id: &str,
        page_size: usize,
        bookmark: Option<String>,
        reset_bookmark: bool,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        let Some(request) = self.build_board_recommendations_request(
            base_url,
            board_id,
            page_size,
            bookmark,
            reset_bookmark,
        )?
        else {
            return Ok((Vec::new(), None));
        };

        let response = self.http.execute(request).await?;
        let status = response.status();
        let body = response.text().await?;
        parse_board_recommendations_response(status, &body)
    }

    pub fn build_board_recommendations_request(
        &self,
        base_url: &str,
        board_id: &str,
        page_size: usize,
        bookmark: Option<String>,
        reset_bookmark: bool,
    ) -> Result<Option<reqwest::Request>> {
        let active_bookmark = if reset_bookmark { None } else { bookmark };
        if active_bookmark.as_deref() == Some("-end-") {
            return Ok(None);
        }

        let options =
            build_board_recommendations_options(board_id, page_size, active_bookmark.as_deref());
        let data_param = json!({ "options": options, "context": Value::Null });
        let url = endpoint_with_base(base_url, "BoardContentRecommendationResource", "get");
        let request = self
            .http
            .get(&url)
            .query(&[
                ("source_url", "/".to_string()),
                ("data", data_param.to_string()),
            ])
            .build()?;
        Ok(Some(request))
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

pub fn parse_board_recommendations_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    let resp: Value = serde_json::from_str(body).map_err(|e| {
        anyhow!(
            "HTTP {}: ошибка разбора рекомендаций доски: {} ({})",
            status,
            e,
            &body[..body.len().min(120)]
        )
    })?;

    let next_bm = extract_bookmark(&resp);
    let pins = parse_pin_list(&resp["resource_response"]["data"], "Рекомендации");
    Ok((pins, next_bm))
}

pub fn build_board_recommendations_options(
    board_id: &str,
    page_size: usize,
    bookmark: Option<&str>,
) -> Value {
    json!({
        "isPrefetch": false,
        "type": "board",
        "id": board_id,
        "page_size": page_size,
        "bookmarks": [bookmark],
    })
}

pub fn extract_bookmark(resp: &Value) -> Option<String> {
    resp["resource_response"]["bookmark"]
        .as_str()
        .or_else(|| resp["resource"]["options"]["bookmarks"][0].as_str())
        .filter(|b| !b.is_empty() && *b != "-end-")
        .map(str::to_string)
}
