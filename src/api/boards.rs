use super::parser::{dedupe_related_pins, parse_pin_list, parse_related_pins_data};
use super::PinterestClient;
use crate::models::{Board, PinData, PinRecsSource};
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

    pub fn build_related_pin_feed_request(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if bookmark == Some("-end-") {
            return Ok(None);
        }

        let options = build_related_pin_feed_options(pin_id, page_size, bookmark);
        let data_param = json!({ "options": options, "context": {} });
        let url = endpoint_with_base(base_url, "RelatedPinFeedResource", "get");
        let request = self
            .http
            .get(&url)
            .query(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .build()?;
        Ok(Some(request))
    }

    pub fn build_related_modules_request(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if bookmark == Some("-end-") {
            return Ok(None);
        }

        let options = build_related_modules_options(pin_id, page_size, bookmark);
        let data_param = json!({ "options": options, "context": {} });
        let url = endpoint_with_base(base_url, "RelatedModulesResource", "get");
        let request = self
            .http
            .get(&url)
            .query(&[
                ("source_url", format!("/pin/{}/", pin_id)),
                ("data", data_param.to_string()),
            ])
            .build()?;
        Ok(Some(request))
    }

    pub async fn related_pin_feed(
        &self,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        let Some(request) = self.build_related_pin_feed_request(
            "https://www.pinterest.com",
            pin_id,
            page_size,
            bookmark,
        )?
        else {
            return Ok((Vec::new(), None));
        };

        let response = self.http.execute(request).await?;
        let status = response.status();
        let body = response.text().await?;
        parse_related_pins_response(status, &body, pin_id)
    }

    pub async fn related_modules(
        &self,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        let Some(request) = self.build_related_modules_request(
            "https://www.pinterest.com",
            pin_id,
            page_size,
            bookmark,
        )?
        else {
            return Ok((Vec::new(), None));
        };

        let response = self.http.execute(request).await?;
        let status = response.status();
        let body = response.text().await?;
        parse_related_pins_response(status, &body, pin_id)
    }

    pub async fn pin_recommendations_initial(
        &self,
        pin: &PinData,
        page_size: usize,
    ) -> Result<(Vec<PinData>, Option<String>, PinRecsSource)> {
        let mut last_err = None;

        match self.related_pin_feed(&pin.id, page_size, None).await {
            Ok((pins, bm)) if !pins.is_empty() => {
                return Ok((pins, bm, PinRecsSource::RelatedPinFeed));
            }
            Ok(_) => {}
            Err(e) => last_err = Some(e),
        }

        match self.related_modules(&pin.id, page_size, None).await {
            Ok((pins, bm)) if !pins.is_empty() => {
                return Ok((pins, bm, PinRecsSource::RelatedModules));
            }
            Ok(_) => {}
            Err(e) => last_err = Some(e),
        }

        if let Some(query) = build_pin_recommendations_fallback_query(pin) {
            match self.search_pins(&query, None).await {
                Ok((pins, bm)) => {
                    let filtered = dedupe_related_pins(pins, &pin.id);
                    return Ok((filtered, bm, PinRecsSource::SearchFallback(query)));
                }
                Err(e) => last_err = Some(e),
            }
        }

        if let Some(err) = last_err {
            return Err(err);
        }
        Ok((Vec::new(), None, PinRecsSource::RelatedPinFeed))
    }

    pub async fn pin_recommendations_page(
        &self,
        pin_id: &str,
        source: &PinRecsSource,
        page_size: usize,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        match source {
            PinRecsSource::RelatedPinFeed => {
                self.related_pin_feed(pin_id, page_size, bookmark.as_deref())
                    .await
            }
            PinRecsSource::RelatedModules => {
                self.related_modules(pin_id, page_size, bookmark.as_deref())
                    .await
            }
            PinRecsSource::SearchFallback(query) => {
                let (pins, bm) = self.search_pins(query, bookmark).await?;
                Ok((dedupe_related_pins(pins, pin_id), bm))
            }
        }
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

pub fn build_related_pin_feed_options(
    pin_id: &str,
    page_size: usize,
    bookmark: Option<&str>,
) -> Value {
    let mut options = json!({
        "pin": pin_id,
        "add_vase": true,
        "field_set_key": "react_grid_pin",
        "page_size": page_size,
    });
    if let Some(bm) = bookmark.filter(|b| !b.is_empty() && *b != "-end-") {
        options["bookmarks"] = json!([bm]);
    }
    options
}

pub fn build_related_modules_options(
    pin_id: &str,
    page_size: usize,
    bookmark: Option<&str>,
) -> Value {
    let mut options = json!({
        "pin_id": pin_id,
        "field_set_key": "grid_item",
        "page_size": page_size,
    });
    if let Some(bm) = bookmark.filter(|b| !b.is_empty() && *b != "-end-") {
        options["bookmarks"] = json!([bm]);
    }
    options
}

pub fn parse_related_pins_response(
    status: reqwest::StatusCode,
    body: &str,
    exclude_pin_id: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    let resp: Value = serde_json::from_str(body).map_err(|e| {
        anyhow!(
            "HTTP {}: ошибка разбора похожих пинов: {} ({})",
            status,
            e,
            &body[..body.len().min(120)]
        )
    })?;

    if !status.is_success() {
        return Err(anyhow!(
            "HTTP {} при получении похожих пинов",
            status
        ));
    }

    let next_bm = extract_bookmark(&resp);
    let parsed = parse_related_pins_data(&resp["resource_response"]["data"], "Рекомендации");
    let pins = dedupe_related_pins(parsed, exclude_pin_id);
    Ok((pins, next_bm))
}

pub fn build_pin_recommendations_fallback_query(pin: &PinData) -> Option<String> {
    for candidate in [&pin.title, &pin.description, &pin.board] {
        let trimmed = candidate.trim();
        if trimmed.is_empty()
            || trimmed == "—"
            || trimmed == "Рекомендации"
            || trimmed.starts_with("Пин ")
        {
            continue;
        }
        let concise: String = trimmed.split_whitespace().take(8).collect::<Vec<_>>().join(" ");
        if !concise.is_empty() {
            return Some(concise);
        }
    }
    None
}

pub fn extract_bookmark(resp: &Value) -> Option<String> {
    resp["resource_response"]["bookmark"]
        .as_str()
        .or_else(|| resp["resource"]["options"]["bookmarks"][0].as_str())
        .filter(|b| !b.is_empty() && *b != "-end-")
        .map(str::to_string)
}
