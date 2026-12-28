use crate::api::parser::{dedupe_related_pins, parse_pin_list, parse_related_pins_data};
use crate::models::{Board, BoardSection, FollowedUser, PinData};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};

pub fn parse_authenticated_user_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<String> {
    if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
        return Err(anyhow!(
            "Сессия недействительна или истекла (HTTP {}). Обновите Cookie.",
            status
        ));
    }
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при проверке сессии Pinterest", status));
    }

    let resp: Value = serde_json::from_str(body).map_err(|_| {
        anyhow!(
            "Cookie недействительны или сессия истекла (HTTP {}, получен не-JSON ответ)",
            status
        )
    })?;

    if let Some(err_msg) = resp["resource_response"]["error"]["message"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        return Err(anyhow!("Ошибка авторизации Pinterest: {}", err_msg));
    }
    if resp["resource_response"]["status"].as_str() == Some("failure") {
        return Err(anyhow!(
            "Pinterest отклонил проверку сессии (status=failure)"
        ));
    }
    if resp["client_context"]["user"]["is_anonymous"].as_bool() == Some(true)
        || resp["resource"]["context"]["user"]["is_anonymous"].as_bool() == Some(true)
    {
        return Err(anyhow!(
            "Сессия анонимна или истекла. Войдите в Pinterest в браузере и скопируйте свежие Cookie."
        ));
    }

    let candidates = [
        resp["resource_response"]["data"]["username"].as_str(),
        resp["resource_response"]["data"]["user"]["username"].as_str(),
        resp["resource"]["context"]["user"]["username"].as_str(),
        resp["client_context"]["user"]["username"].as_str(),
    ];

    let username = candidates
        .into_iter()
        .flatten()
        .map(|s| s.trim().trim_start_matches('@').trim())
        .find(|s| !s.is_empty())
        .ok_or_else(|| {
            anyhow!(
                "Не удалось определить @username по Cookie — возможно, сессия истекла."
            )
        })?;

    Ok(username.to_string())
}

pub fn parse_board_object(item: &Value, default_owner_username: Option<&str>) -> Option<Board> {
    let id = item["id"].as_str()?;
    let owner_username = item["owner"]["username"]
        .as_str()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string)
        .or_else(|| {
            default_owner_username
                .map(str::trim)
                .filter(|u| !u.is_empty())
                .map(str::to_string)
        });

    Some(Board {
        id: id.to_string(),
        name: item["name"].as_str().unwrap_or("Без названия").to_string(),
        pin_count: item["pin_count"].as_u64().unwrap_or(0) as usize,
        section_count: item["section_count"].as_u64().unwrap_or(0) as usize,
        owner_username,
    })
}

pub fn parse_boards_response(
    status: reqwest::StatusCode,
    body: &str,
    default_owner_username: Option<&str>,
) -> Result<Vec<Board>> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке досок", status));
    }

    let resp: Value = serde_json::from_str(body)
        .map_err(|_| anyhow!("HTTP {}: не JSON-ответ ({})", status, &body[..body.len().min(120)]))?;

    let arr = resp["resource_response"]["data"]
        .as_array()
        .ok_or_else(|| anyhow!("Не удалось получить список досок (HTTP {})", status))?;

    Ok(arr
        .iter()
        .filter_map(|item| parse_board_object(item, default_owner_username))
        .collect())
}

pub fn parse_followed_user_object(item: &Value) -> Option<FollowedUser> {
    let username = item["username"]
        .as_str()
        .map(str::trim)
        .filter(|u| !u.is_empty())?;
    let id = item["id"]
        .as_str()
        .map(str::to_string)
        .unwrap_or_else(|| username.to_string());
    let full_name = item["full_name"]
        .as_str()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .unwrap_or(username)
        .to_string();

    Some(FollowedUser {
        id,
        username: username.to_string(),
        full_name,
        pin_count: item["pin_count"].as_u64().unwrap_or(0) as usize,
        board_count: item["board_count"].as_u64().unwrap_or(0) as usize,
    })
}

pub fn parse_user_following_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<FollowedUser>, Vec<Board>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке подписок", status));
    }

    let resp: Value = serde_json::from_str(body)
        .map_err(|_| anyhow!("HTTP {}: не JSON-ответ ({})", status, &body[..body.len().min(120)]))?;

    let arr = resp["resource_response"]["data"]
        .as_array()
        .ok_or_else(|| anyhow!("Не удалось получить список подписок (HTTP {})", status))?;

    let mut users = Vec::new();
    let mut boards = Vec::new();

    for item in arr {
        let item_type = item["type"].as_str().unwrap_or("");
        if item_type == "board"
            || (item_type.is_empty() && item["name"].is_string() && item["username"].is_null())
        {
            if let Some(board) = parse_board_object(item, None) {
                boards.push(board);
            }
        } else if let Some(user) = parse_followed_user_object(item) {
            users.push(user);
        }
    }

    Ok((users, boards, extract_bookmark(&resp)))
}

pub fn parse_board_following_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<Board>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке отслеживаемых досок", status));
    }

    let resp: Value = serde_json::from_str(body)
        .map_err(|_| anyhow!("HTTP {}: не JSON-ответ ({})", status, &body[..body.len().min(120)]))?;

    let arr = resp["resource_response"]["data"]
        .as_array()
        .ok_or_else(|| anyhow!("Не удалось получить список отслеживаемых досок (HTTP {})", status))?;

    let boards = arr
        .iter()
        .filter_map(|item| parse_board_object(item, None))
        .collect();
    Ok((boards, extract_bookmark(&resp)))
}

pub fn parse_board_sections_response(
    status: reqwest::StatusCode,
    body: &str,
    board_id: &str,
) -> Result<(Vec<BoardSection>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке поддосок", status));
    }

    let resp: Value = serde_json::from_str(body)
        .map_err(|_| anyhow!("HTTP {}: не JSON-ответ ({})", status, &body[..body.len().min(120)]))?;

    let arr = resp["resource_response"]["data"]
        .as_array()
        .ok_or_else(|| anyhow!("Не удалось получить список поддосок (HTTP {})", status))?;

    let sections = arr
        .iter()
        .filter_map(|item| {
            let id = item["id"].as_str()?;
            let title = item["title"]
                .as_str()
                .or_else(|| item["name"].as_str())
                .unwrap_or("Без названия")
                .trim()
                .to_string();
            Some(BoardSection {
                id: id.to_string(),
                board_id: board_id.to_string(),
                title: if title.is_empty() {
                    format!("Поддоска {id}")
                } else {
                    title
                },
                pin_count: item["pin_count"].as_u64().unwrap_or(0) as usize,
            })
        })
        .collect();

    Ok((sections, extract_bookmark(&resp)))
}

pub fn parse_board_feed_response(
    status: reqwest::StatusCode,
    body: &str,
    board_name: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке ленты доски", status));
    }

    let resp: Value =
        serde_json::from_str(body).map_err(|e| anyhow!("Ошибка разбора ленты: {}", e))?;

    let next_bm = extract_bookmark(&resp);
    let pins = parse_pin_list(&resp["resource_response"]["data"], board_name);
    Ok((pins, next_bm))
}

pub fn parse_homefeed_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при загрузке домашней ленты", status));
    }

    let resp: Value = serde_json::from_str(body)
        .map_err(|e| anyhow!("Ошибка разбора домашней ленты: {}", e))?;

    let next_bm = extract_bookmark(&resp);
    let data = if resp["resource_response"]["data"]["results"].is_array() {
        &resp["resource_response"]["data"]["results"]
    } else {
        &resp["resource_response"]["data"]
    };
    let pins = parse_pin_list(data, "Главная");
    Ok((pins, next_bm))
}

pub fn parse_search_pins_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при поиске пинов", status));
    }

    let resp: Value =
        serde_json::from_str(body).map_err(|e| anyhow!("Ошибка разбора поиска: {}", e))?;

    let next_bm = extract_bookmark(&resp);
    let results = if resp["resource_response"]["data"]["results"].is_array() {
        &resp["resource_response"]["data"]["results"]
    } else {
        &resp["resource_response"]["data"]
    };

    Ok((parse_pin_list(results, "Рекомендации"), next_bm))
}

pub fn parse_board_recommendations_response(
    status: reqwest::StatusCode,
    body: &str,
) -> Result<(Vec<PinData>, Option<String>)> {
    if !status.is_success() {
        return Err(anyhow!("HTTP {} при получении рекомендаций доски", status));
    }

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
        return Err(anyhow!("HTTP {} при получении похожих пинов", status));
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
