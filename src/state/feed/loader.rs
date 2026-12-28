use super::helpers::{
    FeedBatchCursor, MIN_SAVED_FEED_SCROLL_OFFSET, append_unique_feed_items,
    feed_scroll_state_key, filtered_feed_indices, next_feed_index, normalize_search_query,
    record_feed_scroll_position, record_search_history, remove_search_history_item,
    resolve_next_feed_pins, search_cache_board_key,
};
use crate::cache::CacheBucket;
use crate::models::{BoardSelectionTarget, FeedType};
use crate::state::{PendingFeedScrollRestore, PinterestApp};
use crate::ui::feed_delegate::{FeedItemEntry, compute_feed_scroll_metrics};
use gpui_kit::*;
use std::collections::HashSet;
use std::time::Duration;

impl PinterestApp {
    pub fn current_feed_scroll_key(&self) -> Option<String> {
        let section_id = self
            .selected_target
            .as_ref()
            .and_then(|t| t.section())
            .map(|s| s.id.as_str());
        feed_scroll_state_key(
            self.feed_type,
            self.selected_board_id.as_deref(),
            section_id,
            self.active_search_query.as_deref(),
        )
    }

    pub fn cancel_pending_feed_scroll_restore(&mut self) {
        self.pending_feed_scroll_restore = None;
    }

    pub fn capture_current_feed_scroll_position(&mut self) -> bool {
        if self.feed_items.is_empty()
            || !self.local_filter_query.trim().is_empty()
            || self.pending_feed_scroll_restore.is_some()
        {
            return false;
        }
        let Some(key) = self.current_feed_scroll_key() else {
            return false;
        };
        let offset_y = (-f32::from(self.feed_scroll_handle.offset().y)).max(0.0);
        record_feed_scroll_position(&mut self.feed_scroll_positions, &key, offset_y)
    }

    pub fn schedule_debounced_feed_scroll_persist(&mut self, cx: &mut Context<Self>) {
        self.feed_scroll_persist_generation = self.feed_scroll_persist_generation.wrapping_add(1);
        let generation = self.feed_scroll_persist_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(380))
                .await;
            let _ = this.update(cx, |state, _| {
                if state.feed_scroll_persist_generation == generation {
                    state.persist_state();
                }
            });
        })
        .detach();
    }

    pub fn flush_feed_scroll_state_and_persist(&mut self) {
        self.feed_scroll_persist_generation = self.feed_scroll_persist_generation.wrapping_add(1);
        self.capture_current_feed_scroll_position();
        self.persist_state_sync();
        self.flush_dock_state_sync();
    }

    pub fn sync_feed_scroll_observation(
        &mut self,
        offset_y: f32,
        max_offset_y: f32,
        rendered_metrics: crate::ui::feed_delegate::FeedScrollMetrics,
        cx: &mut Context<Self>,
    ) {
        if self.feed_items.is_empty() || !self.local_filter_query.trim().is_empty() {
            return;
        }

        if let Some(pending) = self.pending_feed_scroll_restore.clone() {
            if pending.feed_generation == self.feed_generation
                && pending.applied_once
                && max_offset_y > 0.0
            {
                let expected_y = pending.target_offset_y.min(max_offset_y);
                let user_moved_away = (offset_y - expected_y).abs() > 8.0;
                let restore_reached_target = max_offset_y + 2.0 >= pending.target_offset_y
                    || (!self.is_loading_feed && (!self.has_more || self.feed_error.is_some()));
                if user_moved_away || restore_reached_target {
                    self.pending_feed_scroll_restore = None;
                    if record_feed_scroll_position(
                        &mut self.feed_scroll_positions,
                        &pending.feed_key,
                        offset_y,
                    ) {
                        self.schedule_debounced_feed_scroll_persist(cx);
                    }
                } else if !self.is_loading_feed && self.has_more && self.feed_error.is_none() {
                    self.load_next_batch(cx);
                }
            }
        } else if let Some(key) = self.current_feed_scroll_key() {
            if record_feed_scroll_position(&mut self.feed_scroll_positions, &key, offset_y) {
                self.schedule_debounced_feed_scroll_persist(cx);
            }
        }

        let live_metrics = compute_feed_scroll_metrics(offset_y, max_offset_y);
        if live_metrics.show_back_to_top != rendered_metrics.show_back_to_top
            || (live_metrics.show_back_to_top && live_metrics.percent != rendered_metrics.percent)
        {
            cx.notify();
        }
    }

    pub fn scroll_feed_to_top(&mut self, cx: &mut Context<Self>) {
        self.pending_feed_scroll_restore = None;
        self.feed_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        let prev_max = self.feed_last_observed_scroll.get().1;
        self.feed_last_observed_scroll.set((0.0, prev_max));
        if self.local_filter_query.trim().is_empty() {
            if let Some(key) = self.current_feed_scroll_key() {
                if record_feed_scroll_position(&mut self.feed_scroll_positions, &key, 0.0) {
                    self.persist_state();
                }
            }
        }
        cx.notify();
    }

    pub fn set_local_filter_query(&mut self, query: String, cx: &mut Context<Self>) {
        if self.local_filter_query == query {
            return;
        }
        let was_unfiltered = self.local_filter_query.trim().is_empty();
        let will_be_unfiltered = query.trim().is_empty();
        if was_unfiltered && !will_be_unfiltered {
            if self.capture_current_feed_scroll_position() {
                self.schedule_debounced_feed_scroll_persist(cx);
            }
            self.pending_feed_scroll_restore = None;
        }
        self.local_filter_query = query;
        if will_be_unfiltered {
            let saved_y = self
                .current_feed_scroll_key()
                .and_then(|key| self.feed_scroll_positions.get(&key).copied())
                .filter(|&y| y > MIN_SAVED_FEED_SCROLL_OFFSET)
                .unwrap_or(0.0);
            self.feed_scroll_handle
                .set_offset(point(px(0.0), px(-saved_y)));
        } else {
            self.feed_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        }
        cx.notify();
    }

    pub fn clear_local_filter(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.local_filter_input
            .update(cx, |input, cx| input.set_value("", window, cx));
        if !self.local_filter_query.is_empty() {
            self.set_local_filter_query(String::new(), cx);
        }
    }

    pub fn switch_to_homefeed(&mut self, cx: &mut Context<Self>) {
        if self.client.is_none() {
            self.set_error_status("Сначала войдите в аккаунт Pinterest.");
            cx.notify();
            return;
        }
        if self.feed_type == FeedType::Homefeed && !self.feed_items.is_empty() {
            return;
        }
        if self.capture_current_feed_scroll_position() {
            self.persist_state();
        }
        if !matches!(self.feed_type, FeedType::Search | FeedType::Homefeed) {
            self.board_feed_type = self.feed_mode_non_search();
        }
        self.feed_type = FeedType::Homefeed;
        self.persist_state();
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
        self.capture_current_feed_scroll_position();
        record_search_history(&mut self.search_history, &query);
        self.persist_state();

        if !matches!(self.feed_type, FeedType::Search | FeedType::Homefeed) {
            self.board_feed_type = self.feed_mode_non_search();
        }
        self.active_search_query = Some(query);
        self.feed_type = FeedType::Search;
        self.persist_state();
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
        if self.feed_type == FeedType::Search {
            if self.capture_current_feed_scroll_position() {
                self.persist_state();
            }
            self.active_search_query = None;
            self.feed_type = self.board_feed_type;
            self.persist_state();
            if self.selected_board().is_some() {
                self.start_new_feed(false, cx);
            } else {
                self.feed_generation = self.feed_generation.wrapping_add(1);
                self.pending_feed_scroll_restore = None;
                self.is_loading_feed = false;
                self.feed_error = None;
                self.feed_items.clear();
                self.feed_items_version = self.feed_items_version.wrapping_add(1);
                self.selected_feed_idx = None;
                self.current_bookmark = None;
                self.cache_offset = 0;
                self.feed_cache_exhausted = false;
                self.has_more = false;
                self.feed_scroll_handle.set_offset(point(px(0.0), px(0.0)));
                self.set_status("Поиск сброшен");
                cx.notify();
            }
        } else {
            self.active_search_query = None;
            self.persist_state();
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
        if self.capture_current_feed_scroll_position() {
            self.persist_state();
        }
        match self.feed_type {
            FeedType::Search | FeedType::Homefeed => {
                self.feed_type = self.board_feed_type;
                self.persist_state();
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
                self.persisted_selected_section_id = None;
                self.feed_type = FeedType::BoardPins;
                self.board_feed_type = FeedType::BoardPins;
                self.persist_state();
                self.start_new_feed(false, cx);
            }
            other => {
                let next = crate::ui::feed::toggle_feed_type(other);
                self.board_feed_type = next;
                self.feed_type = next;
                self.persisted_selected_section_id = None;
                self.persist_state();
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
            if let Some(key) = self.current_feed_scroll_key() {
                if self.feed_scroll_positions.remove(&key).is_some() {
                    self.persist_state();
                }
            }
        }

        self.feed_generation = self.feed_generation.wrapping_add(1);
        self.pending_feed_scroll_restore = if !force_refresh {
            self.current_feed_scroll_key().and_then(|feed_key| {
                self.feed_scroll_positions
                    .get(&feed_key)
                    .copied()
                    .filter(|&offset_y| offset_y > MIN_SAVED_FEED_SCROLL_OFFSET)
                    .map(|target_offset_y| PendingFeedScrollRestore {
                        feed_key,
                        feed_generation: self.feed_generation,
                        target_offset_y,
                        applied_once: false,
                    })
            })
        } else {
            None
        };
        self.is_loading_feed = false;
        self.feed_error = None;
        self.feed_items.clear();
        self.feed_items_version = self.feed_items_version.wrapping_add(1);
        self.selected_feed_idx = None;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.feed_cache_exhausted = false;
        self.has_more = true;
        self.feed_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.feed_last_observed_scroll.set((0.0, 0.0));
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
                        let added = append_unique_feed_items(&mut state.feed_items, items);
                        state.feed_items_version = state.feed_items_version.wrapping_add(1);
                        state.current_bookmark = next_cursor.bookmark;
                        state.cache_offset = next_cursor.cache_offset;
                        state.feed_cache_exhausted = next_cursor.cache_exhausted;
                        state.has_more = has_more;
                        if let Some(pending) = state.pending_feed_scroll_restore.as_mut() {
                            if pending.feed_generation == feed_generation
                                && state.local_filter_query.trim().is_empty()
                            {
                                if added > 0 {
                                    let target_y = pending.target_offset_y;
                                    pending.applied_once = true;
                                    state
                                        .feed_scroll_handle
                                        .set_offset(point(px(0.0), px(-target_y)));
                                } else if !has_more {
                                    state.pending_feed_scroll_restore = None;
                                }
                            }
                        }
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
                        state.pending_feed_scroll_restore = None;
                        state.feed_error = Some(msg.clone());
                        state.set_error_status(format!("Ошибка: {}", msg));
                    }
                    Err(e) => {
                        let msg = format!("Ошибка потока: {}", e);
                        state.has_more = false;
                        state.pending_feed_scroll_restore = None;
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
        self.pending_feed_scroll_restore = None;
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
