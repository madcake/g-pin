use super::PinterestApp;
use crate::models::FeedType;
use gpui_kit::base::IndexPath;
use gpui_kit::*;

impl PinterestApp {
    pub fn sync_feed_list(&mut self, cx: &mut Context<Self>) {
        let items = self.feed_items.clone();
        let is_loading = self.is_loading_feed;
        let has_more = self.has_more;
        let card_width = (self.col2_width - 32.0).max(220.0);
        let selected = self.selected_feed_idx.map(IndexPath::new);

        self.feed_list.update(cx, |list, cx| {
            let delegate = list.delegate_mut();
            delegate.items = items;
            delegate.is_loading = is_loading;
            delegate.has_more = has_more;
            delegate.card_width = card_width;
            delegate.selected_index = selected;
            cx.notify();
        });
    }

    pub fn select_board(&mut self, board_id: String, cx: &mut Context<Self>) {
        if self.selected_board_id.as_deref() == Some(board_id.as_str()) && !self.feed_items.is_empty()
        {
            return;
        }
        self.selected_board_id = Some(board_id);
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

        self.feed_items.clear();
        self.selected_feed_idx = None;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.has_more = true;
        self.feed_list.update(cx, |list, _| {
            list.scroll_handle().scroll_to_item(0, ScrollStrategy::Top);
        });
        self.sync_feed_list(cx);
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
        self.sync_feed_list(cx);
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
                state.sync_feed_list(cx);
                cx.notify();
            });
        })
            .detach();
    }

    pub fn navigate_feed(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        if self.feed_items.is_empty() {
            return;
        }
        let next = match self.selected_feed_idx {
            Some(i) => (i as isize + step).clamp(0, self.feed_items.len() as isize - 1) as usize,
            None => 0,
        };
        self.selected_feed_idx = Some(next);
        self.feed_list.update(cx, |list, cx| {
            list.set_selected_index(Some(IndexPath::new(next)), window, cx);
            list.scroll_handle().scroll_to_item(next, ScrollStrategy::Center);
            cx.notify();
        });
        let (pin, path) = self.feed_items[next].clone();
        self.open_pin_in_tab(pin, path, cx);
    }
}
