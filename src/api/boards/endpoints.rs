use super::{
    is_end_bookmark, normalize_bookmark, parse_authenticated_user_response,
    parse_board_feed_response, parse_board_following_response, parse_board_sections_response,
    parse_boards_response, parse_homefeed_response, parse_search_pins_response,
    parse_user_following_response,
};
use crate::api::PinterestClient;
use crate::models::{Board, BoardSection, FollowedUser, PinData};
use anyhow::Result;
use serde_json::json;
use std::collections::HashSet;

impl PinterestClient {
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
                Ok((status, body)) => match parse_user_following_response(status, &body) {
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
                },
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

    pub fn build_homefeed_request(
        &self,
        base_url: &str,
        bookmark: Option<&str>,
    ) -> Result<Option<reqwest::Request>> {
        if is_end_bookmark(bookmark) {
            return Ok(None);
        }

        let mut options = json!({
            "page_size": 25,
            "field_set_key": "react_grid_pin",
            "in_nux": false
        });
        if let Some(bm) = normalize_bookmark(bookmark) {
            options["bookmarks"] = json!([bm]);
        }

        Ok(Some(self.build_resource_get_request(
            base_url,
            "UserHomefeedResource",
            "get",
            "/",
            options,
            json!({}),
        )?))
    }

    pub async fn fetch_homefeed(
        &self,
        bookmark: Option<String>,
    ) -> Result<(Vec<PinData>, Option<String>)> {
        self.fetch_homefeed_with("https://www.pinterest.com", bookmark, |req| {
            let client = self.clone();
            async move { client.execute_text_request(req).await }
        })
        .await
    }

    pub async fn fetch_homefeed_with<F, Fut>(
        &self,
        base_url: &str,
        bookmark: Option<String>,
        executor: F,
    ) -> Result<(Vec<PinData>, Option<String>)>
    where
        F: FnOnce(reqwest::Request) -> Fut,
        Fut: std::future::Future<Output = Result<(reqwest::StatusCode, String)>>,
    {
        let Some(request) = self.build_homefeed_request(base_url, bookmark.as_deref())? else {
            return Ok((Vec::new(), None));
        };

        let (status, body) = executor(request).await?;
        parse_homefeed_response(status, &body)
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
