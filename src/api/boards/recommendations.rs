use super::{
    build_board_recommendations_options, build_pin_recommendations_fallback_query,
    build_related_modules_options, build_related_pin_feed_options, is_end_bookmark,
    normalize_bookmark, parse_board_recommendations_response, parse_related_pins_response,
};
use crate::api::parser::dedupe_related_pins;
use crate::api::PinterestClient;
use crate::models::{PinData, PinRecsSource};
use anyhow::Result;
use serde_json::{json, Value};

impl PinterestClient {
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
}
