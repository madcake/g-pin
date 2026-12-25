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

impl PinterestApp {
    pub fn select_board(&mut self, board_id: String, cx: &mut Context<Self>) {
        if self.selected_board_id.as_deref() == Some(board_id.as_str()) && !self.feed_items.is_empty()
        {
            return;
        }
        self.selected_board_id = Some(board_id);
        self.persist_state();
        self.start_new_feed(false, cx);
    }

    pub fn start_new_feed(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        let Some(board) = self.selected_board() else {
            self.status_text = "Выберите доску в левой колонке.".into();
            cx.notify();
            return;
        };

        if force_refresh {
            self.cache.clear_feed(&board.id, self.feed_type.as_str());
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
        let (Some(client), Some(board)) = (self.client.clone(), self.selected_board()) else {
            return;
        };

        self.is_loading_feed = true;
        self.status_text = format!("Загрузка: {}...", board.name);
        cx.notify();

        let feed_type = self.feed_type;
        let feed_generation = self.feed_generation;
        let image_bucket = match feed_type {
            FeedType::BoardPins => CacheBucket::BoardPins,
            FeedType::Recommendations => CacheBucket::General,
        };
        let cache = self.cache.clone();
        let offset = self.cache_offset;
        let bookmark = self.current_bookmark.clone();
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let task_res = rt
                .spawn(async move {
                    let cached = cache.load_feed(&board.id, feed_type.as_str());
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
                            client.fetch_board_feed(&board.id, &board.name, bookmark).await?
                        }
                        FeedType::Recommendations => {
                            let reset_bookmark = bookmark.is_none();
                            client
                                .board_recommendations(&board.id, 50, bookmark, reset_bookmark)
                                .await?
                        }
                    };

                    cache.append_feed(&board.id, feed_type.as_str(), &pins);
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
        self.open_pin_in_tab(entry.pin, entry.preview_path, is_board_pin, cx);
    }
}
