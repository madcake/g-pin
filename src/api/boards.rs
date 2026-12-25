use super::parser::{dedupe_related_pins, parse_pin_list, parse_related_pins_data};
use super::PinterestClient;
use crate::models::{Board, BoardSection, FollowedUser, PinData, PinRecsSource};
use anyhow::{anyhow, Result};
use serde_json::{json, Value};
use std::collections::HashSet;

fn endpoint_with_base(base_url: &str, resource: &str, action: &str) -> String {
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

fn is_end_bookmark(bookmark: Option<&str>) -> bool {
    bookmark.map(str::trim) == Some("-end-")
}

impl PinterestClient {
    async fn execute_text_request(&self, request: reqwest::Request) -> Result<(reqwest::StatusCode, String)> {
        let response = self.http.execute(request).await?;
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

    pub fn build_session_user_request(&self, base_url: &str) -> Result<reqwest::Request> {
        self.build_resource_get_request(
            base_url,
            "UserSettingsResource",
            "get",
            "/settings/",
            json!({}),
            json!({}),
        )
    }

    pub async fn fetch_authenticated_username(&self) -> Result<String> {
        self.fetch_authenticated_username_with("https://www.pinterest.com", |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn fetch_authenticated_username_with<F, Fut>(
        &self,
        base_url: &str,
        executor: F,
    ) -> Result<String>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let request = self.build_session_user_request(base_url)?;
        let (status, body) = executor(request).await?;
        parse_authenticated_user_response(status, &body)
    }

    pub async fn verify_session_and_boards(
        &self,
        preferred_username: Option<&str>,
    ) -> Result<(String, Vec<Board>)> {
        self.verify_session_and_boards_with(
            "https://www.pinterest.com",
            preferred_username,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn verify_session_and_boards_with<F, Fut>(
        &self,
        base_url: &str,
        _preferred_username: Option<&str>,
        executor: F,
    ) -> Result<(String, Vec<Board>)>
    where
        F: Fn(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let verified_username = self
            .fetch_authenticated_username_with(base_url, &executor)
            .await?;
        let boards = self
            .fetch_boards_with(base_url, &verified_username, &executor)
            .await?;
        Ok((verified_username, boards))
    }

    pub async fn fetch_boards(&self) -> Result<Vec<Board>> {
        self.fetch_user_boards(&self.username).await
    }

    pub async fn fetch_user_boards(&self, username: &str) -> Result<Vec<Board>> {
        self.fetch_boards_with("https://www.pinterest.com", username, |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn fetch_boards_with<F, Fut>(
        &self,
        base_url: &str,
        username: &str,
        executor: F,
    ) -> Result<Vec<Board>>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let target_user = username.trim();
        let options = json!({
            "username": target_user,
            "page_size": 100,
            "field_set_key": "profile_grid_item"
        });
        let source_url = format!("/{}/", target_user);
        let request = self.build_resource_get_request(
            base_url,
            "BoardsResource",
            "get",
            &source_url,
            options,
            json!({}),
        )?;

        let (status, body) = executor(request).await?;
        parse_boards_response(status, &body, Some(target_user))
    }

    pub fn build_user_following_request(
        &self,
        base_url: &str,
        username: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        let target_user = username.trim();
        if target_user.is_empty() || is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "username": target_user,
            "page_size": 50,
            "field_set_key": "grid_item"
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        let source_url = format!("/{}/following/", target_user);
        Ok(Some(self.build_resource_get_request(
            base_url,
            "UserFollowingResource",
            "get",
            &source_url,
            options,
            json!({}),
        )?))
    }

    pub fn build_board_following_request(
        &self,
        base_url: &str,
        username: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        let target_user = username.trim();
        if target_user.is_empty() || is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "username": target_user,
            "page_size": 50,
            "field_set_key": "board_card"
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        let source_url = format!("/{}/following/", target_user);
        Ok(Some(self.build_resource_get_request(
            base_url,
            "BoardFollowingResource",
            "get",
            &source_url,
            options,
            json!({}),
        )?))
    }

    pub async fn fetch_following(&self) -> Result<(Vec<FollowedUser>, Vec<Board>)> {
        let username = self.username.clone();
        self.fetch_following_with("https://www.pinterest.com", &username, |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn fetch_following_with<F, Fut>(
        &self,
        base_url: &str,
        username: &str,
        executor: F,
    ) -> Result<(Vec<FollowedUser>, Vec<Board>)>
    where
        F: Fn(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let mut users = Vec::new();
        let mut boards = Vec::new();
        let mut seen_users = HashSet::new();
        let mut seen_boards = HashSet::new();

        let mut user_bm: Option<String> = None;
        let mut user_err: Option<anyhow::Error> = None;
        for _ in 0..4 {
            let Some(request) =
                self.build_user_following_request(base_url, username, user_bm.as_deref())?
            else {
                break;
            };
            match executor(request).await {
                Ok((status, body)) => {
                    match parse_user_following_response(status, &body) {
                        Ok((page_users, page_boards, next_bm)) => {
                            for user in page_users {
                                if seen_users.insert(user.username.clone()) {
                                    users.push(user);
                                }
                            }
                            for board in page_boards {
                                if seen_boards.insert(board.id.clone()) {
                                    boards.push(board);
                                }
                            }
                            match next_bm {
                                Some(bm) => user_bm = Some(bm),
                                None => break,
                            }
                        }
                        Err(e) => {
                            user_err = Some(e);
                            break;
                        }
                    }
                }
                Err(e) => {
                    user_err = Some(e);
                    break;
                }
            }
        }

        // Также догружаем явно отслеживаемые доски (BoardFollowingResource).
        let mut board_bm: Option<String> = None;
        let mut board_err: Option<anyhow::Error> = None;
        for _ in 0..4 {
            let Some(request) =
                self.build_board_following_request(base_url, username, board_bm.as_deref())?
            else {
                break;
            };
            match executor(request).await {
                Ok((status, body)) => match parse_board_following_response(status, &body) {
                    Ok((page_boards, next_bm)) => {
                        for board in page_boards {
                            if seen_boards.insert(board.id.clone()) {
                                boards.push(board);
                            }
                        }
                        match next_bm {
                            Some(bm) => board_bm = Some(bm),
                            None => break,
                        }
                    }
                    Err(e) => {
                        board_err = Some(e);
                        break;
                    }
                },
                Err(e) => {
                    board_err = Some(e);
                    break;
                }
            }
        }

        if users.is_empty() && boards.is_empty() {
            if let Some(err) = user_err.or(board_err) {
                return Err(err);
            }
        }

        Ok((users, boards))
    }

    pub fn build_board_sections_request(
        &self,
        base_url: &str,
        board_id: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        let trimmed_id = board_id.trim();
        if trimmed_id.is_empty() || is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "board_id": trimmed_id,
            "field_set_key": "react_board_sections",
            "page_size": 50
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        Ok(Some(self.build_resource_get_request(
            base_url,
            "BoardSectionsResource",
            "get",
            "/",
            options,
            json!({}),
        )?))
    }

    pub async fn fetch_board_sections(&self, board_id: &str) -> Result<Vec<BoardSection>> {
        self.fetch_board_sections_with("https://www.pinterest.com", board_id, |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn fetch_board_sections_with<F, Fut>(
        &self,
        base_url: &str,
        board_id: &str,
        executor: F,
    ) -> Result<Vec<BoardSection>>
    where
        F: Fn(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let mut all_sections = Vec::new();
        let mut seen = HashSet::new();
        let mut bm: Option<String> = None;

        for _ in 0..4 {
            let Some(request) =
                self.build_board_sections_request(base_url, board_id, bm.as_deref())?
            else {
                break;
            };
            let (status, body) = executor(request).await?;
            let (sections, next_bm) = parse_board_sections_response(status, &body, board_id)?;
            for section in sections {
                if seen.insert(section.id.clone()) {
                    all_sections.push(section);
                }
            }
            match next_bm {
                Some(next) => bm = Some(next),
                None => break,
            }
        }

        Ok(all_sections)
    }

    pub fn build_board_section_pins_request(
        &self,
        base_url: &str,
        section_id: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        let trimmed_id = section_id.trim();
        if trimmed_id.is_empty() || is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "section_id": trimmed_id,
            "page_size": 25
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        Ok(Some(self.build_resource_get_request(
            base_url,
            "BoardSectionPinsResource",
            "get",
            "/",
            options,
            json!({}),
        )?))
    }

    pub async fn fetch_board_section_pins(
        &self,
        section_id: &str,
        section_label: &str,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.fetch_board_section_pins_with(
            "https://www.pinterest.com",
            section_id,
            section_label,
            bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn fetch_board_section_pins_with<F, Fut>(
        &self,
        base_url: &str,
        section_id: &str,
        section_label: &str,
        bookmark: Option<String>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) =
            self.build_board_section_pins_request(base_url, section_id, bookmark.as_deref())?
        else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_board_feed_response(status, &body, section_label)
    }

    pub fn build_board_feed_request(
        &self,
        base_url: &str,
        board_id: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "board_id": board_id,
            "page_size": 25,
            "field_set_key": "react_grid_pin"
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        Ok(Some(self.build_resource_get_request(
            base_url,
            "BoardFeedResource",
            "get",
            "/",
            options,
            json!({}),
        )?))
    }

    pub async fn fetch_board_feed(
        &self,
        board_id: &str,
        board_name: &str,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.fetch_board_feed_with(
            "https://www.pinterest.com",
            board_id,
            board_name,
            bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn fetch_board_feed_with<F, Fut>(
        &self,
        base_url: &str,
        board_id: &str,
        board_name: &str,
        bookmark: Option<String>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) =
            self.build_board_feed_request(base_url, board_id, bookmark.as_deref())?
        else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_board_feed_response(status, &body, board_name)
    }

    pub async fn board_recommendations(
        &self,
        board_id: &str,
        page_size: usize,
        bookmark: Option<String>,
        reset_bookmark: bool,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.board_recommendations_with(
            "https://www.pinterest.com",
            board_id,
            page_size,
            bookmark,
            reset_bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn board_recommendations_with<F, Fut>(
        &self,
        base_url: &str,
        board_id: &str,
        page_size: usize,
        bookmark: Option<String>,
        reset_bookmark: bool,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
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

        let (status, body) = executor(request).await?;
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
        if is_end_bookmark(active_bookmark.as_deref()) {
            return Ok(None);
        }

        let options = build_board_recommendations_options(
            board_id,
            page_size,
            normalize_bookmark(active_bookmark.as_deref()),
        );
        Ok(Some(self.build_resource_get_request(
            base_url,
            "BoardContentRecommendationResource",
            "get",
            "/",
            options,
            Value::Null,
        )?))
    }

    pub fn build_related_pin_feed_request(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let options = build_related_pin_feed_options(pin_id, page_size, bookmark);
        let source_url = format!("/pin/{}/", pin_id);
        Ok(Some(self.build_resource_get_request(
            base_url,
            "RelatedPinFeedResource",
            "get",
            &source_url,
            options,
            json!({}),
        )?))
    }

    pub fn build_related_modules_request(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let options = build_related_modules_options(pin_id, page_size, bookmark);
        let source_url = format!("/pin/{}/", pin_id);
        Ok(Some(self.build_resource_get_request(
            base_url,
            "RelatedModulesResource",
            "get",
            &source_url,
            options,
            json!({}),
        )?))
    }

    pub async fn related_pin_feed(
        &self,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.related_pin_feed_with(
            "https://www.pinterest.com",
            pin_id,
            page_size,
            bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn related_pin_feed_with<F, Fut>(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) =
            self.build_related_pin_feed_request(base_url, pin_id, page_size, bookmark)?
        else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_related_pins_response(status, &body, pin_id)
    }

    pub async fn related_modules(
        &self,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.related_modules_with(
            "https://www.pinterest.com",
            pin_id,
            page_size,
            bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn related_modules_with<F, Fut>(
        &self,
        base_url: &str,
        pin_id: &str,
        page_size: usize,
        bookmark: Option<&str>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) =
            self.build_related_modules_request(base_url, pin_id, page_size, bookmark)?
        else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_related_pins_response(status, &body, pin_id)
    }

    pub async fn pin_recommendations_initial(
        &self,
        pin: &PinData,
        page_size: usize,
    ) -> Result<(Vec<PinData>, Option<String>, PinRecsSource)> {
        self.pin_recommendations_initial_with(
            "https://www.pinterest.com",
            pin,
            page_size,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn pin_recommendations_initial_with<F, Fut>(
        &self,
        base_url: &str,
        pin: &PinData,
        page_size: usize,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>, PinRecsSource)>
    where
        F: Fn(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let mut last_err = None;

        match self
            .related_pin_feed_with(base_url, &pin.id, page_size, None, &executor)
            .await
        {
            Ok((pins, bm)) if !pins.is_empty() => {
                return Ok((pins, bm, PinRecsSource::RelatedPinFeed));
            }
            Ok(_) => {}
            Err(e) => last_err = Some(e),
        }

        match self
            .related_modules_with(base_url, &pin.id, page_size, None, &executor)
            .await
        {
            Ok((pins, bm)) if !pins.is_empty() => {
                return Ok((pins, bm, PinRecsSource::RelatedModules));
            }
            Ok(_) => {}
            Err(e) => last_err = Some(e),
        }

        if let Some(query) = build_pin_recommendations_fallback_query(pin) {
            match self.search_pins_with(base_url, &query, None, &executor).await {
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
        self.pin_recommendations_page_with(
            "https://www.pinterest.com",
            pin_id,
            source,
            page_size,
            bookmark,
            |req| {
                let client = self.clone();
                async move { client.execute_text_request(req).await }
            },
        )
        .await
    }

    pub async fn pin_recommendations_page_with<F, Fut>(
        &self,
        base_url: &str,
        pin_id: &str,
        source: &PinRecsSource,
        page_size: usize,
        bookmark: Option<String>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        match source {
            PinRecsSource::RelatedPinFeed => {
                self.related_pin_feed_with(
                    base_url,
                    pin_id,
                    page_size,
                    bookmark.as_deref(),
                    executor,
                )
                .await
            }
            PinRecsSource::RelatedModules => {
                self.related_modules_with(
                    base_url,
                    pin_id,
                    page_size,
                    bookmark.as_deref(),
                    executor,
                )
                .await
            }
            PinRecsSource::SearchFallback(query) => {
                let (pins, bm) = self
                    .search_pins_with(base_url, query, bookmark, executor)
                    .await?;
                Ok((dedupe_related_pins(pins, pin_id), bm))
            }
        }
    }

    pub fn build_search_pins_request(
        &self,
        base_url: &str,
        query: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        let trimmed_query = query.trim();
        if trimmed_query.is_empty() || is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "query": trimmed_query,
            "scope": "pins",
            "page_size": 25
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        Ok(Some(self.build_resource_get_request(
            base_url,
            "BaseSearchResource",
            "get",
            "/search/pins/",
            options,
            json!({}),
        )?))
    }

    pub async fn search_pins(
        &self,
        query: &str,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.search_pins_with("https://www.pinterest.com", query, bookmark, |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn search_pins_with<F, Fut>(
        &self,
        base_url: &str,
        query: &str,
        bookmark: Option<String>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) =
            self.build_search_pins_request(base_url, query, bookmark.as_deref())?
        else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_search_pins_response(status, &body)
    }
}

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
        if item_type == "board" || (item_type.is_empty() && item["name"].is_string() && item["username"].is_null()) {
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
