use super::PinterestApp;
use crate::models::FeedType;
use gpui::{Context, ScrollStrategy};

impl PinterestApp {
    pub fn start_new_feed(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        let Some(board) = self.boards.get(self.selected_board_idx).cloned() else {
            return;
        };
        if force_refresh {
            self.cache.clear_feed(&board.id, self.feed_type.as_str());
        }

        self.feed_items.clear();
        self.selected_feed_idx = None;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.has_more = true;
        self.load_next_batch(cx);
    }

    pub fn load_next_batch(&mut self, cx: &mut Context<Self>) {
        if self.is_loading_feed || !self.has_more {
            return;
        }
        let (Some(client), Some(board)) = (
            self.client.clone(),
            self.boards.get(self.selected_board_idx).cloned(),
        ) else {
            return;
        };

        self.is_loading_feed = true;
        self.status_text = format!("Загрузка пинов (показано: {})...", self.feed_items.len());
        cx.notify();

        let feed_type = self.feed_type;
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
                        let mut loaded = Vec::with_capacity(end - offset);
                        for pin in &cached[offset..end] {
                            let path = client.download_cached_image(&pin.preview_url).await.ok();
                            loaded.push((pin.clone(), path));
                        }
                        return Ok((loaded, None, end, true));
                    }

                    let (pins, next_bm) = match feed_type {
                        FeedType::BoardPins => {
                            client.fetch_board_feed(&board.id, &board.name, bookmark).await?
                        }
                        FeedType::Recommendations => client.search_pins(&board.name, bookmark).await?,
                    };

                    cache.append_feed(&board.id, feed_type.as_str(), &pins);
                    let has_more = next_bm.is_some() && !pins.is_empty();
                    let mut loaded = Vec::with_capacity(pins.len());
                    for pin in pins {
                        let path = client.download_cached_image(&pin.preview_url).await.ok();
                        loaded.push((pin, path));
                    }
                    let new_offset = offset + loaded.len();
                    Ok::<_, anyhow::Error>((loaded, next_bm, new_offset, has_more))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                state.is_loading_feed = false;
                match task_res {
                    Ok(Ok((items, next_bm, new_offset, has_more))) => {
                        state.feed_items.extend(items);
                        state.current_bookmark = next_bm;
                        state.cache_offset = new_offset;
                        state.has_more = has_more;
                        state.status_text = format!("Показано пинов: {}", state.feed_items.len());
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
        if self.feed_items.is_empty() {
            return;
        }
        let next = match self.selected_feed_idx {
            Some(i) => (i as isize + step).clamp(0, self.feed_items.len() as isize - 1) as usize,
            None => 0,
        };
        self.selected_feed_idx = Some(next);
        self.list_scroll_handle.scroll_to_item(next, ScrollStrategy::Center);
        let (pin, path) = self.feed_items[next].clone();
        self.open_pin_in_tab(pin, path, cx);
    }
}
