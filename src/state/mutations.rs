use super::{DeletePinFeedback, PinterestApp, RepinFeedback};
use crate::models::{Board, FeedType};
use crate::state::feed::remove_pin_from_feed_items;
use gpui_kit::*;

pub fn validate_new_pin_image_url(image_url: &str) -> std::result::Result<String, &'static str> {
    let trimmed = image_url.trim();
    if trimmed.is_empty() {
        return Err("Укажите URL изображения для нового пина.");
    }
    Ok(trimmed.to_string())
}

pub fn validate_repin_target(
    has_client: bool,
    selected_board: Option<Board>,
    pin_id: &str,
) -> std::result::Result<Board, &'static str> {
    if !has_client {
        return Err("Сначала войдите в аккаунт Pinterest.");
    }
    if pin_id.trim().is_empty() {
        return Err("Некорректный ID пина для сохранения.");
    }
    selected_board.ok_or("Выберите доску для сохранения пина.")
}

pub fn format_repin_result(
    pin_id: &str,
    board_name: &str,
    result: &anyhow::Result<()>,
) -> RepinFeedback {
    match result {
        Ok(()) => RepinFeedback {
            pin_id: pin_id.to_string(),
            is_error: false,
            message: format!("Репин сохранён в «{}»", board_name),
        },
        Err(e) => RepinFeedback {
            pin_id: pin_id.to_string(),
            is_error: true,
            message: format!("{}", e),
        },
    }
}

pub fn should_refresh_feed_after_repin(
    repin_succeeded: bool,
    selected_board_id: Option<&str>,
    feed_type: FeedType,
    target_board_id: &str,
) -> bool {
    repin_succeeded
        && feed_type == FeedType::BoardPins
        && selected_board_id == Some(target_board_id)
}

pub fn validate_delete_pin_target(
    has_client: bool,
    is_board_pin: bool,
    selected_board: Option<Board>,
    pin_id: &str,
) -> std::result::Result<Board, &'static str> {
    if !has_client {
        return Err("Сначала войдите в аккаунт Pinterest.");
    }
    if pin_id.trim().is_empty() {
        return Err("Некорректный ID пина для удаления.");
    }
    if !is_board_pin {
        return Err("Удалять с доски можно только пины, открытые из доски.");
    }
    selected_board.ok_or("Выберите доску, с которой нужно удалить пин.")
}

pub fn format_delete_pin_result(
    pin_id: &str,
    board_name: &str,
    result: &anyhow::Result<()>,
) -> DeletePinFeedback {
    match result {
        Ok(()) => DeletePinFeedback {
            pin_id: pin_id.to_string(),
            is_error: false,
            message: format!("Пин удалён с доски «{}»", board_name),
        },
        Err(e) => DeletePinFeedback {
            pin_id: pin_id.to_string(),
            is_error: true,
            message: format!("{}", e),
        },
    }
}

impl PinterestApp {
    pub fn repin_pin(&mut self, pin_id: String, cx: &mut Context<Self>) {
        if self.repinning_pin_id.is_some() {
            return;
        }

        let board = match validate_repin_target(
            self.client.is_some(),
            self.selected_repin_board(cx),
            &pin_id,
        ) {
            Ok(board) => board,
            Err(msg) => {
                self.status_text = msg.into();
                self.repin_feedback = Some(RepinFeedback {
                    pin_id,
                    is_error: true,
                    message: msg.into(),
                });
                cx.notify();
                return;
            }
        };

        let Some(client) = self.client.clone() else {
            return;
        };

        let board_id = board.id;
        let board_name = board.name;
        let rt = self.rt.clone();
        let cache = self.cache.clone();

        self.repinning_pin_id = Some(pin_id.clone());
        self.repin_feedback = None;
        self.status_text = format!("Сохранение в «{}»...", board_name);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let board_id_req = board_id.clone();
            let pin_id_req = pin_id.clone();
            let res = rt
                .spawn(async move { client.repin(&board_id_req, &pin_id_req).await })
                .await;

            let outcome: anyhow::Result<()> = match res {
                Ok(inner) => inner,
                Err(e) => Err(anyhow::anyhow!("Сбой задачи: {}", e)),
            };
            if outcome.is_ok() {
                cache.clear_feed(&board_id, "pins");
            }
            let feedback = format_repin_result(&pin_id, &board_name, &outcome);

            let _ = this.update(cx, |s, cx| {
                s.repinning_pin_id = None;
                s.status_text = feedback.message.clone();
                s.repin_feedback = Some(feedback);
                if outcome.is_ok() {
                    if let Some(tab) = s.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                        tab.is_board_pin = true;
                        if let Some(promoted_preview) =
                            s.cache.promote_image_to_board_pins(&tab.pin.preview_url)
                        {
                            tab.preview_path = Some(promoted_preview);
                        }
                        if let Some(promoted_orig) =
                            s.cache.promote_image_to_board_pins(&tab.pin.orig_url)
                        {
                            tab.orig_path = Some(promoted_orig);
                        }
                    }
                }
                if should_refresh_feed_after_repin(
                    outcome.is_ok(),
                    s.selected_board_id.as_deref(),
                    s.feed_type,
                    &board_id,
                ) {
                    s.start_new_feed(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn request_delete_pin_confirmation(&mut self, pin_id: String, cx: &mut Context<Self>) {
        if self.deleting_pin_id.is_some() {
            return;
        }
        self.delete_feedback = None;
        self.confirm_delete_pin_id = Some(pin_id);
        cx.notify();
    }

    pub fn cancel_delete_pin(&mut self, cx: &mut Context<Self>) {
        self.confirm_delete_pin_id = None;
        cx.notify();
    }

    pub fn delete_pin_from_board(&mut self, pin_id: String, cx: &mut Context<Self>) {
        if self.deleting_pin_id.is_some() {
            return;
        }

        let is_board_pin = self
            .open_tabs
            .iter()
            .find(|t| t.pin.id == pin_id)
            .map(|t| t.is_board_pin)
            .unwrap_or(false);

        let board = match validate_delete_pin_target(
            self.client.is_some(),
            is_board_pin,
            self.selected_own_board(),
            &pin_id,
        ) {
            Ok(board) => board,
            Err(msg) => {
                self.confirm_delete_pin_id = None;
                self.status_text = msg.into();
                self.delete_feedback = Some(DeletePinFeedback {
                    pin_id,
                    is_error: true,
                    message: msg.into(),
                });
                cx.notify();
                return;
            }
        };

        let Some(client) = self.client.clone() else {
            return;
        };

        let board_id = board.id;
        let board_name = board.name;
        let section_id = self.selected_section().map(|s| s.id);
        let rt = self.rt.clone();
        let cache = self.cache.clone();

        self.confirm_delete_pin_id = None;
        self.deleting_pin_id = Some(pin_id.clone());
        self.delete_feedback = None;
        self.status_text = format!("Удаление с «{}»...", board_name);
        cx.notify();

        cx.spawn(async move |this, cx| {
            let board_id_req = board_id.clone();
            let pin_id_req = pin_id.clone();
            let res = rt
                .spawn(async move { client.delete_pin(&pin_id_req, Some(&board_id_req)).await })
                .await;

            let outcome: anyhow::Result<()> = match res {
                Ok(inner) => inner,
                Err(e) => Err(anyhow::anyhow!("Сбой задачи: {}", e)),
            };
            if outcome.is_ok() {
                cache.remove_pin_from_feed(&board_id, FeedType::BoardPins.as_str(), &pin_id);
                if let Some(sec_id) = &section_id {
                    cache.remove_pin_from_feed(
                        &format!("section_{sec_id}"),
                        FeedType::SectionPins.as_str(),
                        &pin_id,
                    );
                }
            }
            let feedback = format_delete_pin_result(&pin_id, &board_name, &outcome);

            let _ = this.update(cx, |s, cx| {
                s.deleting_pin_id = None;
                s.status_text = feedback.message.clone();
                if outcome.is_ok() {
                    s.delete_feedback = None;
                    while let Some(pos) = s.open_tabs.iter().position(|t| t.pin.id == pin_id) {
                        s.close_tab(pos, cx);
                    }
                    if s.selected_board_id.as_deref() == Some(board_id.as_str())
                        && matches!(s.feed_type, FeedType::BoardPins | FeedType::SectionPins)
                    {
                        let (_, next_selected) = remove_pin_from_feed_items(
                            &mut s.feed_items,
                            s.selected_feed_idx,
                            &mut s.cache_offset,
                            &pin_id,
                        );
                        s.selected_feed_idx = next_selected;
                        if s.feed_items.len() < 4 && s.has_more && !s.is_loading_feed {
                            s.load_next_batch(cx);
                        }
                    }
                } else {
                    s.delete_feedback = Some(feedback);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn submit_new_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.add_form.is_submitting {
            return;
        }
        let (Some(client), Some(board)) = (self.client.clone(), self.selected_own_board()) else {
            self.status_text = "Сначала войдите и выберите свою доску.".into();
            cx.notify();
            return;
        };

        let raw_image_url = self.add_form.image_url.read(cx).value().to_string();
        let title = self.add_form.title.read(cx).value().trim().to_string();
        let description = self.add_form.description.read(cx).value().trim().to_string();
        let link = self.add_form.link.read(cx).value().trim().to_string();

        let image_url = match validate_new_pin_image_url(&raw_image_url) {
            Ok(url) => url,
            Err(msg) => {
                self.status_text = msg.into();
                cx.notify();
                return;
            }
        };

        self.add_form.is_submitting = true;
        self.status_text = format!("Публикация пина в «{}»...", board.name);
        cx.notify();

        let rt = self.rt.clone();
        let cache = self.cache.clone();
        let board_id = board.id.clone();
        let board_name = board.name.clone();

        cx.spawn_in(window, async move |this, cx| {
            let board_id_req = board_id.clone();
            let res = rt
                .spawn(async move {
                    client
                        .create_pin_from_url(&board_id_req, &image_url, &title, &description, &link)
                        .await
                })
                .await;

            let _ = this.update_in(cx, |state, window, cx| {
                state.add_form.is_submitting = false;
                match res {
                    Ok(Ok(())) => {
                        state.show_add_modal = false;
                        state.add_form.image_url.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.title.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.description.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.link.update(cx, |f, cx| f.set_value("", window, cx));
                        cache.clear_feed(&board_id, "pins");
                        state.status_text = format!("Пин добавлен в «{}»!", board_name);
                        state.start_new_feed(true, cx);
                    }
                    Ok(Err(e)) => state.status_text = format!("Ошибка публикации: {}", e),
                    Err(e) => state.status_text = format!("Сбой задачи: {}", e),
                }
                cx.notify();
            });
        })
            .detach();
    }
}
