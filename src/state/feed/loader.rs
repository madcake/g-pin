use super::helpers::{
    append_unique_feed_items, filtered_feed_indices, next_feed_index, normalize_search_query,
    record_search_history, remove_search_history_item, resolve_next_feed_pins,
    search_cache_board_key, FeedBatchCursor,
};
use crate::cache::CacheBucket;
use crate::models::{BoardSelectionTarget, FeedType};
use crate::state::PinterestApp;
use crate::ui::feed_delegate::FeedItemEntry;
use gpui_kit::*;
use std::collections::HashSet;

impl PinterestApp {
    pub fn set_local_filter_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.local_filter_query == query {
            return;
        }
        self.local_filter_query = query;
        self.feed_scroll_handle
            .scroll_to_item(0, ScrollStrategy::Top);
        cx.notify();
    }

    pub fn clear_local_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.local_filter_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        if !self.local_filter_query.is_empty() {
            self.local_filter_query.clear();
            self.feed_scroll_handle
                .scroll_to_item(0, ScrollStrategy::Top);
            cx.notify();
        }
    }

    pub fn switch_to_homefeed(&mut self, cx: &mut Context<Self>) {
        if self.client.is_none() {
            self.set_error_status("Сначала войдите в аккаунт Pinterest.");
            cx.notify();
            return;
        }
        if !matches!(self.feed_type, FeedType::Search | FeedType::Homefeed) {
            self.board_feed_type = self.feed_mode_non_search();
        }
        self.feed_type = FeedType::Homefeed;
        self.start_new_feed(false, cx);
    }

    pub fn run_search_query(
        &mut self,
        raw_query: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let query = match normalize_search_query(raw_query) {
            Ok(q) => q,
            Err(msg) => {
                self.set_error_status(msg);
                cx.notify();
                return;
            }
        };
        if self.client.is_none() {
            self.set_error_status("Сначала войдите в аккаунт Pinterest.");
            cx.notify();
            return;
        }

        if self.search_input.read(cx).value().as_ref() != query.as_str() {
            self.search_input
                .update(cx, |input, cx| input.set_value(query.clone(), window, cx));
        }
        record_search_history(&mut self.search_history, &query);
        self.persist_state();

        if !matches!(self.feed_type, FeedType::Search | FeedType::Homefeed) {
            self.board_feed_type = self.feed_mode_non_search();
        }
        self.active_search_query = Some(query);
        self.feed_type = FeedType::Search;
        window.focus(&self.focus_handle, cx);
        self.start_new_feed(false, cx);
    }

    pub fn remove_search_history_entry(&mut self, query: &str, cx: &mut Context<Self>) {
        if remove_search_history_item(&mut self.search_history, query) {
            self.persist_state();
            cx.notify();
        }
    }

    pub fn clear_search_history(&mut self, cx: &mut Context<Self>) {
        if self.search_history.is_empty() {
            return;
        }
        self.search_history.clear();
        self.persist_state();
        cx.notify();
    }

    pub fn submit_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_query = self.search_input.read(cx).value().to_string();
        self.run_search_query(&raw_query, window, cx);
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
                self.feed_error = None;
                self.feed_items.clear();
                self.feed_items_version = self.feed_items_version.wrapping_add(1);
                self.selected_feed_idx = None;
                self.current_bookmark = None;
                self.cache_offset = 0;
                self.feed_cache_exhausted = false;
                self.has_more = false;
                self.set_status("Поиск сброшен");
                cx.notify();
            }
        } else {
            cx.notify();
        }
    }

    fn feed_mode_non_search(&self) -> FeedType {
        match self.feed_type {
            FeedType::Search | FeedType::Homefeed => self.board_feed_type,
            other => other,
        }
    }

    pub fn toggle_or_return_feed_mode(&mut self, cx: &mut Context<Self>) {
        match self.feed_type {
            FeedType::Search | FeedType::Homefeed => {
                self.feed_type = self.board_feed_type;
                self.start_new_feed(false, cx);
            }
            FeedType::SectionPins => {
                if let Some(board) = self.selected_board() {
                    self.selected_target = Some(BoardSelectionTarget::Board(board.clone()));
                    self.boards_list.update(cx, |list, cx| {
                        list.delegate_mut()
                            .set_active_target_key(Some(format!("board:{}", board.id)));
                        cx.notify();
                    });
                }
                self.feed_type = FeedType::BoardPins;
                self.board_feed_type = FeedType::BoardPins;
                self.start_new_feed(false, cx);
            }
            other => {
                let next = crate::ui::feed::toggle_feed_type(other);
                self.board_feed_type = next;
                self.feed_type = next;
                self.start_new_feed(false, cx);
            }
        }
    }

    pub fn start_new_feed(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        self.preserve_status_on_feed_load = false;
        self.start_new_feed_inner(force_refresh, cx);
    }

    pub fn start_new_feed_preserving_status(
        &mut self,
        force_refresh: bool,
        cx: &mut Context<Self>,
    ) {
        self.preserve_status_on_feed_load = true;
        self.start_new_feed_inner(force_refresh, cx);
    }

    pub fn retry_feed_load(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_feed {
            return;
        }
        self.feed_error = None;
        if self.feed_items.is_empty() {
            self.start_new_feed(false, cx);
        } else {
            self.has_more = true;
            self.load_next_batch(cx);
        }
    }

    fn start_new_feed_inner(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        let cache_board_id = match self.feed_type {
            FeedType::Homefeed => "homefeed".to_string(),
            FeedType::Search => {
                let Some(query) = self
                    .active_search_query
                    .as_deref()
                    .map(str::trim)
                    .filter(|q| !q.is_empty())
                else {
                    self.set_error_status("Введите ключевые слова для поиска пинов.");
                    cx.notify();
                    return;
                };
                search_cache_board_key(query)
            }
            FeedType::SectionPins => {
                if let Some(section) = self.selected_section() {
                    format!("section_{}", section.id)
                } else if let Some(board) = self.selected_board() {
                    self.feed_type = FeedType::BoardPins;
                    board.id
                } else {
                    self.set_error_status("Выберите доску или поддоску в левой колонке.");
                    cx.notify();
                    return;
                }
            }
            FeedType::BoardPins | FeedType::Recommendations => {
                let Some(board) = self.selected_board() else {
                    self.set_error_status("Выберите доску в левой колонке.");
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
        self.feed_error = None;
        self.feed_items.clear();
        self.feed_items_version = self.feed_items_version.wrapping_add(1);
        self.selected_feed_idx = None;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.feed_cache_exhausted = false;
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
        let (target_key, api_target_id, target_label, search_query) = match feed_type {
            FeedType::Homefeed => (
                "homefeed".to_string(),
                String::new(),
                "Главная лента".to_string(),
                None,
            ),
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
                    String::new(),
                    format!("Поиск: «{}»", query),
                    Some(query),
                )
            }
            FeedType::SectionPins => {
                let Some(section) = self.selected_section() else {
                    return;
                };
                let label = self
                    .selected_target
                    .as_ref()
                    .map(BoardSelectionTarget::display_name)
                    .unwrap_or_else(|| section.title.clone());
                (format!("section_{}", section.id), section.id, label, None)
            }
            FeedType::BoardPins | FeedType::Recommendations => {
                let Some(board) = self.selected_board() else {
                    return;
                };
                (board.id.clone(), board.id, board.name, None)
            }
        };

        self.is_loading_feed = true;
        self.feed_error = None;
        let load_label = target_label.clone();
        if !self.preserve_status_on_feed_load {
            self.set_status(format!("Загрузка: {}...", target_label));
        }
        cx.notify();

        let feed_generation = self.feed_generation;
        let is_own_board = self.is_selected_board_owned();
        let image_bucket = match feed_type {
            FeedType::BoardPins | FeedType::SectionPins if is_own_board => CacheBucket::BoardPins,
            FeedType::BoardPins
            | FeedType::SectionPins
            | FeedType::Homefeed
            | FeedType::Recommendations
            | FeedType::Search => CacheBucket::General,
        };
        let cache = self.cache.clone();
        let cursor = FeedBatchCursor {
            cache_offset: self.cache_offset,
            cache_exhausted: self.feed_cache_exhausted,
            bookmark: self.current_bookmark.clone(),
        };
        let mut seen_ids: HashSet<String> =
            self.feed_items.iter().map(|e| e.pin.id.clone()).collect();
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let task_res = rt
                .spawn(async move {
                    let resolved = resolve_next_feed_pins(
                        &cache,
                        &target_key,
                        feed_type,
                        cursor,
                        &mut seen_ids,
                        |page_bm| {
                            let client = client.clone();
                            let api_target_id = api_target_id.clone();
                            let target_label = target_label.clone();
                            let search_query = search_query.clone();
                            async move {
                                match feed_type {
                                    FeedType::BoardPins => {
                                        client
                                            .fetch_board_feed(
                                                &api_target_id,
                                                &target_label,
                                                page_bm,
                                            )
                                            .await
                                    }
                                    FeedType::SectionPins => {
                                        client
                                            .fetch_board_section_pins(
                                                &api_target_id,
                                                &target_label,
                                                page_bm,
                                            )
                                            .await
                                    }
                                    FeedType::Homefeed => client.fetch_homefeed(page_bm).await,
                                    FeedType::Recommendations => {
                                        let reset_bookmark = page_bm.is_none();
                                        client
                                            .board_recommendations(
                                                &api_target_id,
                                                50,
                                                page_bm,
                                                reset_bookmark,
                                            )
                                            .await
                                    }
                                    FeedType::Search => {
                                        let query = search_query.unwrap_or_default();
                                        client.search_pins(&query, page_bm).await
                                    }
                                }
                            }
                        },
                    )
                    .await?;

                    let loaded: Vec<FeedItemEntry> = client
                        .download_pin_previews_in(image_bucket, resolved.pins)
                        .await
                        .into_iter()
                        .map(|(pin, path)| FeedItemEntry::from_pin(pin, path))
                        .collect();
                    Ok::<_, anyhow::Error>((loaded, resolved.cursor, resolved.has_more))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if state.feed_generation != feed_generation {
                    return;
                }
                state.is_loading_feed = false;
                let keep_sticky =
                    std::mem::replace(&mut state.preserve_status_on_feed_load, false);
                match task_res {
                    Ok(Ok((items, next_cursor, has_more))) => {
                        state.feed_error = None;
                        append_unique_feed_items(&mut state.feed_items, items);
                        state.feed_items_version = state.feed_items_version.wrapping_add(1);
                        state.current_bookmark = next_cursor.bookmark;
                        state.cache_offset = next_cursor.cache_offset;
                        state.feed_cache_exhausted = next_cursor.cache_exhausted;
                        state.has_more = has_more;
                        if let Some(active_pin_id) = state
                            .active_tab_idx
                            .and_then(|idx| state.open_tabs.get(idx))
                            .map(|t| t.pin.id.as_str())
                        {
                            if let Some(feed_idx) = state
                                .feed_items
                                .iter()
                                .position(|e| e.pin.id == active_pin_id)
                            {
                                state.selected_feed_idx = Some(feed_idx);
                            }
                        }
                        if !keep_sticky {
                            let msg = if state.feed_items.is_empty() && !has_more {
                                format!("Пинов не найдено: {}", load_label)
                            } else {
                                format!("Готово: {}", load_label)
                            };
                            state.set_status(msg);
                        }
                    }
                    Ok(Err(e)) => {
                        let msg = e.to_string();
                        state.has_more = false;
                        state.feed_error = Some(msg.clone());
                        state.set_error_status(format!("Ошибка: {}", msg));
                    }
                    Err(e) => {
                        let msg = format!("Ошибка потока: {}", e);
                        state.has_more = false;
                        state.feed_error = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn navigate_feed(&mut self, step: isize, cx: &mut Context<Self>) {
        let visible_indices = filtered_feed_indices(&self.feed_items, &self.local_filter_query);
        let pos_in_visible = self
            .selected_feed_idx
            .and_then(|sel| visible_indices.iter().position(|&idx| idx == sel));
        let Some(next_vis_pos) = next_feed_index(pos_in_visible, step, visible_indices.len())
        else {
            return;
        };
        let next = visible_indices[next_vis_pos];
        self.selected_feed_idx = Some(next);
        self.feed_scroll_handle
            .scroll_to_item(next_vis_pos, ScrollStrategy::Center);
        let entry = self.feed_items[next].clone();
        let is_board_pin = self.is_selected_board_owned()
            && matches!(self.feed_type, FeedType::BoardPins | FeedType::SectionPins);
        self.open_pin_with_mode(
            entry.pin,
            entry.preview_path,
            is_board_pin,
            crate::state::tabs::TabOpenMode::Preview,
            cx,
        );
    }
}
