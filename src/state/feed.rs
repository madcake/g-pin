use super::PinterestApp;
use crate::cache::CacheBucket;
use crate::models::FeedType;
use crate::ui::feed_delegate::FeedItemEntry;
use gpui_kit::*;

pub fn next_feed_index(current: Option<usize>, step: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match current {
        Some(i) => (i as isize + step).clamp(0, len as isize - 1) as usize,
        None => 0,
    })
}

pub fn normalize_search_query(raw: &str) -> std::result::Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Введите ключевые слова для поиска пинов.");
    }
    Ok(trimmed.to_string())
}

pub fn search_cache_board_key(query: &str) -> String {
    let normalized: String = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("_");
    let safe: String = normalized
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        "search".to_string()
    } else {
        format!("q_{safe}")
    }
}

impl PinterestApp {
    pub fn select_board(&mut self, board_id: String, cx: &mut Context<Self>) {
        if self.selected_board_id.as_deref() == Some(board_id.as_str())
            && self.feed_type != FeedType::Search
            && !self.feed_items.is_empty()
        {
            return;
        }
        self.selected_board_id = Some(board_id);
        if self.feed_type == FeedType::Search {
            self.feed_type = self.board_feed_type;
        }
        self.persist_state();
        self.start_new_feed(false, cx);
    }

    pub fn submit_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_query = self.search_input.read(cx).value().to_string();
        let query = match normalize_search_query(&raw_query) {
            Ok(q) => q,
            Err(msg) => {
                self.status_text = msg.into();
                cx.notify();
                return;
            }
        };
        if self.client.is_none() {
            self.status_text = "Сначала войдите в аккаунт Pinterest.".into();
            cx.notify();
            return;
        }

        if self.feed_type != FeedType::Search {
            self.board_feed_type = self.feed_feed_non_search();
        }
        self.active_search_query = Some(query);
        self.feed_type = FeedType::Search;
        window.focus(&self.focus_handle, cx);
        self.start_new_feed(false, cx);
    }

    pub fn clear_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        self.active_search_query = None;
        if self.feed_type == FeedType::Search {
            self.feed_type = self.board_feed_type;
            if self.selected_board().is_some() {
                self.start_new_feed(false, cx);
            } else {
                self.feed_generation = self.feed_generation.wrapping_add(1);
                self.is_loading_feed = false;
                self.feed_items.clear();
                self.selected_feed_idx = None;
                self.current_bookmark = None;
                self.cache_offset = 0;
                self.has_more = false;
                self.status_text = "Поиск сброшен".into();
                cx.notify();
            }
        } else {
            cx.notify();
        }
    }

    fn feed_feed_non_search(&self) -> FeedType {
        match self.feed_type {
            FeedType::Search => self.board_feed_type,
            other => other,
        }
    }

    pub fn start_new_feed(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        let cache_board_id = match self.feed_type {
            FeedType::Search => {
                let Some(query) = self
                    .active_search_query
                    .as_deref()
                    .map(str::trim)
                    .filter(|q| !q.is_empty())
                else {
                    self.status_text = "Введите ключевые слова для поиска пинов.".into();
                    cx.notify();
                    return;
                };
                search_cache_board_key(query)
            }
            FeedType::BoardPins | FeedType::Recommendations => {
                let Some(board) = self.selected_board() else {
                    self.status_text = "Выберите доску в левой колонке.".into();
                    cx.notify();
                    return;
                };
                board.id
            }
        };

        if force_refresh {
            self.cache
                .clear_feed(&cache_board_id, self.feed_type.as_str());
        }

        self.feed_generation = self.feed_generation.wrapping_add(1);
        self.is_loading_feed = false;
        self.feed_items.clear();
        self.selected_feed_idx = None;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.has_more = true;
        self.feed_scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        self.load_next_batch(cx);
    }

    pub fn load_next_batch(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_feed || !self.has_more {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        let feed_type = self.feed_type;
        let (target_key, target_label, search_query) = match feed_type {
            FeedType::Search => {
                let Some(query) = self
                    .active_search_query
                    .clone()
                    .map(|q| q.trim().to_string())
                    .filter(|q| !q.is_empty())
                else {
                    return;
                };
                (
                    search_cache_board_key(&query),
                    format!("Поиск: «{}»", query),
                    Some(query),
                )
            }
            FeedType::BoardPins | FeedType::Recommendations => {
                let Some(board) = self.selected_board() else {
                    return;
                };
                (board.id, board.name, None)
            }
        };

        self.is_loading_feed = true;
        self.status_text = format!("Загрузка: {}...", target_label);
        cx.notify();

        let feed_generation = self.feed_generation;
        let image_bucket = match feed_type {
            FeedType::BoardPins => CacheBucket::BoardPins,
            FeedType::Recommendations | FeedType::Search => CacheBucket::General,
        };
        let cache = self.cache.clone();
        let offset = self.cache_offset;
        let bookmark = self.current_bookmark.clone();
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let task_res = rt
                .spawn(async move {
                    let cached = cache.load_feed(&target_key, feed_type.as_str());
                    if offset < cached.len() {
                        let end = (offset + 25).min(cached.len());
                        let batch = cached[offset..end].to_vec();
                        let loaded = client
                            .download_pin_previews_in(image_bucket, batch)
                            .await
                            .into_iter()
                            .map(|(pin, path)| FeedItemEntry::from_pin(pin, path))
                            .collect();
                        return Ok((loaded, None, end, true));
                    }

                    let (pins, next_bm) = match feed_type {
                        FeedType::BoardPins => {
                            client
                                .fetch_board_feed(&target_key, &target_label, bookmark)
                                .await?
                        }
                        FeedType::Recommendations => {
                            let reset_bookmark = bookmark.is_none();
                            client
                                .board_recommendations(&target_key, 50, bookmark, reset_bookmark)
                                .await?
                        }
                        FeedType::Search => {
                            let query = search_query.unwrap_or_default();
                            client.search_pins(&query, bookmark).await?
                        }
                    };

                    cache.append_feed(&target_key, feed_type.as_str(), &pins);
                    let has_more = next_bm.is_some() && !pins.is_empty();
                    let loaded: Vec<FeedItemEntry> = client
                        .download_pin_previews_in(image_bucket, pins)
                        .await
                        .into_iter()
                        .map(|(pin, path)| FeedItemEntry::from_pin(pin, path))
                        .collect();
                    let new_offset = offset + loaded.len();
                    Ok::<_, anyhow::Error>((loaded, next_bm, new_offset, has_more))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if state.feed_generation != feed_generation {
                    return;
                }
                state.is_loading_feed = false;
                match task_res {
                    Ok(Ok((items, next_bm, new_offset, has_more))) => {
                        state.feed_items.extend(items);
                        state.current_bookmark = next_bm;
                        state.cache_offset = new_offset;
                        state.has_more = has_more;
                        state.status_text = format!("Показано: {}", state.feed_items.len());
                    }
                    Ok(Err(e)) => {
                        state.has_more = false;
                        state.status_text = format!("Ошибка: {}", e);
                    }
                    Err(e) => {
                        state.has_more = false;
                        state.status_text = format!("Ошибка потока: {}", e);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn navigate_feed(&mut self, step: isize, cx: &mut Context<Self>) {
        let Some(next) = next_feed_index(self.selected_feed_idx, step, self.feed_items.len())
        else {
            return;
        };
        self.selected_feed_idx = Some(next);
        self.feed_scroll_handle
            .scroll_to_item(next, ScrollStrategy::Center);
        let entry = self.feed_items[next].clone();
        let is_board_pin = self.feed_type == FeedType::BoardPins;
        self.open_pin_with_mode(
            entry.pin,
            entry.preview_path,
            is_board_pin,
            crate::state::tabs::TabOpenMode::Preview,
            cx,
        );
    }
}
