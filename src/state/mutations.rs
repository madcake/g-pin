use super::{DeletePinFeedback, PinterestApp, RepinFeedback};
use crate::api::mutations::image_mime_for_path;
use crate::models::{Board, FeedType};
use crate::state::feed::remove_pin_from_feed_items;
use gpui_kit::component::IndexPath;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariant;
use gpui_kit::*;
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NewPinImageSource {
    Url(String),
    LocalFile(PathBuf),
}

pub fn format_delete_pin_dialog_copy(
    pin_title: Option<&str>,
    board_name: &str,
) -> (String, String) {
    let clean_title = pin_title.map(str::trim).filter(|t| !t.is_empty());
    let description = match clean_title {
        Some(title) => {
            format!("Удалить пин «{title}» с доски «{board_name}»? Это действие нельзя отменить.")
        }
        None => format!("Удалить выбранный пин с доски «{board_name}»? Это действие нельзя отменить."),
    };
    ("Удалить пин с доски?".to_string(), description)
}

pub fn validate_new_pin_image_url(image_url: &str) -> std::result::Result<String, &'static str> {
    let trimmed = image_url.trim();
    if trimmed.is_empty() {
        return Err("Укажите URL изображения для нового пина.");
    }
    Ok(trimmed.to_string())
}

pub fn validate_new_pin_source(
    image_url: &str,
    local_file: Option<&Path>,
) -> std::result::Result<NewPinImageSource, String> {
    if let Some(path) = local_file {
        if !path.is_file() {
            return Err("Выбранный файл изображения больше не существует.".to_string());
        }
        image_mime_for_path(path).map_err(|e| e.to_string())?;
        return Ok(NewPinImageSource::LocalFile(path.to_path_buf()));
    }
    let url = validate_new_pin_image_url(image_url).map_err(|_| {
        "Укажите URL изображения или выберите файл с диска для нового пина.".to_string()
    })?;
    Ok(NewPinImageSource::Url(url))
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
                self.set_error_status(msg);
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
        let section_id = self.selected_repin_section_id(cx);
        let section_title = section_id.as_deref().and_then(|sid| {
            self.repin_section_select
                .read(cx)
                .selected_value()
                .filter(|v| *v == sid)
                .and_then(|_| {
                    self.cached_board_sections
                        .get(&board_id)
                        .and_then(|list| list.iter().find(|s| s.id == sid))
                        .map(|s| s.title.clone())
                })
        });
        let target_label = match section_title {
            Some(ref sec_title) => format!("{board_name} / {sec_title}"),
            None => board_name.clone(),
        };
        let rt = self.rt.clone();
        let cache = self.cache.clone();

        self.repinning_pin_id = Some(pin_id.clone());
        self.repin_feedback = None;
        self.set_status(format!("Сохранение в «{}»...", target_label));
        cx.notify();

        cx.spawn(async move |this, cx| {
            let board_id_req = board_id.clone();
            let section_id_req = section_id.clone();
            let pin_id_req = pin_id.clone();
            let res = rt
                .spawn(async move {
                    client
                        .repin_to_section(&board_id_req, section_id_req.as_deref(), &pin_id_req)
                        .await
                })
                .await;

            let outcome: anyhow::Result<()> = match res {
                Ok(inner) => inner,
                Err(e) => Err(anyhow::anyhow!("Сбой задачи: {}", e)),
            };
            if outcome.is_ok() {
                cache.clear_feed(&board_id, FeedType::BoardPins.as_str());
                if let Some(ref sec_id) = section_id {
                    cache.clear_feed(&format!("section_{sec_id}"), FeedType::SectionPins.as_str());
                }
            }
            let feedback = format_repin_result(&pin_id, &target_label, &outcome);

            let _ = this.update(cx, |s, cx| {
                s.repinning_pin_id = None;
                let active_section_id = s.selected_section().map(|sec| sec.id);
                let will_refresh = should_refresh_feed_after_repin(
                    outcome.is_ok(),
                    s.selected_board_id.as_deref(),
                    s.feed_type,
                    &board_id,
                ) || (outcome.is_ok()
                    && s.feed_type == FeedType::SectionPins
                    && section_id.is_some()
                    && active_section_id == section_id);
                if feedback.is_error {
                    s.set_error_status(feedback.message.clone());
                } else if will_refresh {
                    s.set_sticky_status(feedback.message.clone());
                } else {
                    s.set_status(feedback.message.clone());
                }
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
                if will_refresh {
                    s.start_new_feed_preserving_status(true, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn request_delete_pin_confirmation(
        &mut self,
        pin_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
                self.set_error_status(msg);
                self.delete_feedback = Some(DeletePinFeedback {
                    pin_id,
                    is_error: true,
                    message: msg.into(),
                });
                cx.notify();
                return;
            }
        };

        let pin_title = self
            .open_tabs
            .iter()
            .find(|t| t.pin.id == pin_id)
            .map(|t| t.pin.display_title(false));
        let (title, description) = format_delete_pin_dialog_copy(pin_title.as_deref(), &board.name);

        self.delete_feedback = None;
        let weak_app = cx.entity().downgrade();
        window.open_alert_dialog(cx, move |alert, _, _| {
            let weak_ok = weak_app.clone();
            let pin_id_ok = pin_id.clone();
            alert
                .confirm()
                .centered()
                .title(title.clone())
                .description(description.clone())
                .ok_text("Удалить")
                .ok_variant(ButtonVariant::Danger)
                .cancel_text("Отмена")
                .on_ok(move |_, _, cx| {
                    let pin_id = pin_id_ok.clone();
                    _ = weak_ok.update(cx, |state, cx| {
                        state.delete_pin_from_board(pin_id.clone(), cx);
                    });
                    true
                })
        });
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
                self.set_error_status(msg);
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

        self.deleting_pin_id = Some(pin_id.clone());
        self.delete_feedback = None;
        self.set_status(format!("Удаление с «{}»...", board_name));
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
                if outcome.is_ok() {
                    s.delete_feedback = None;
                    let will_top_up = s.selected_board_id.as_deref() == Some(board_id.as_str())
                        && matches!(s.feed_type, FeedType::BoardPins | FeedType::SectionPins);
                    if will_top_up {
                        s.set_sticky_status(feedback.message.clone());
                    } else {
                        s.set_status(feedback.message.clone());
                    }
                    s.purge_tabs_for_deleted_pin(&pin_id, cx);
                    if will_top_up {
                        let (_, next_selected) = remove_pin_from_feed_items(
                            &mut s.feed_items,
                            s.selected_feed_idx,
                            &mut s.cache_offset,
                            &pin_id,
                        );
                        s.feed_items_version = s.feed_items_version.wrapping_add(1);
                        s.selected_feed_idx = next_selected;
                        if s.feed_items.len() < 4 && s.has_more && !s.is_loading_feed {
                            s.load_next_batch(cx);
                        }
                    }
                } else {
                    s.set_error_status(feedback.message.clone());
                    s.delete_feedback = Some(feedback);
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn pick_local_pin_image(&mut self, cx: &mut Context<Self>) {
        if self.add_form.is_submitting {
            return;
        }
        let prompt_rx = cx.prompt_for_paths(PathPromptOptions {
            files: true,
            directories: false,
            multiple: false,
            prompt: Some("Выберите изображение для пина".into()),
        });

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt_rx.await else {
                return;
            };
            let Some(path) = paths.into_iter().next() else {
                return;
            };
            if let Err(err) = image_mime_for_path(&path) {
                let msg = err.to_string();
                let _ = this.update(cx, |state, cx| {
                    state.add_form.error_message = Some(msg.clone());
                    state.set_error_status(msg);
                    cx.notify();
                });
                return;
            }

            let _ = this.update(cx, |state, cx| {
                state.add_form.local_image_path = Some(path);
                state.add_form.error_message = None;
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_local_pin_image(&mut self, cx: &mut Context<Self>) {
        self.add_form.local_image_path = None;
        self.add_form.error_message = None;
        cx.notify();
    }

    pub fn open_add_pin_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(board) = self.selected_own_board() else {
            self.set_error_status("Сначала войдите и выберите свою доску.");
            cx.notify();
            return;
        };
        if self.client.is_none() {
            self.set_error_status("Сначала войдите и выберите свою доску.");
            cx.notify();
            return;
        }
        self.add_form.error_message = None;
        let section_items = self.sections_select_items_for_board(&board.id);
        let active_sec_id = self.selected_section().map(|s| s.id);
        self.add_section_select.update(cx, |sel, cx| {
            sel.set_items(section_items.clone(), window, cx);
            if let Some(ref sec_id) = active_sec_id {
                if section_items.iter().any(|it| it.section_id == *sec_id) {
                    sel.set_selected_value(sec_id, window, cx);
                    return;
                }
            }
            sel.set_selected_index(Some(IndexPath::default()), window, cx);
        });
        if !self.cached_board_sections.contains_key(&board.id) {
            self.ensure_board_sections_loaded_for_selects(board.id.clone(), window, cx);
        }
        if let Some(prev_id) = self.add_pin_dialog_id.take() {
            window.close_dialog_by_id(prev_id, cx);
        }
        let app_entity = cx.entity();
        let dialog_id = crate::ui::add_pin_modal::open_add_pin_dialog_window(&app_entity, window, cx);
        self.add_pin_dialog_id = Some(dialog_id);
        cx.notify();
    }

    pub fn close_add_pin_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.add_pin_dialog_id.take() {
            window.close_dialog_by_id(id, cx);
        } else {
            window.close_dialog(cx);
        }
        cx.notify();
    }

    pub fn submit_new_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.add_form.is_submitting {
            return;
        }
        let (Some(client), Some(board)) = (self.client.clone(), self.selected_own_board()) else {
            self.add_form.error_message = Some("Сначала войдите и выберите свою доску.".into());
            self.set_error_status("Сначала войдите и выберите свою доску.");
            cx.notify();
            return;
        };

        let raw_image_url = self.add_form.image_url.read(cx).value().to_string();
        let local_path = self.add_form.local_image_path.clone();
        let title = self.add_form.title.read(cx).value().trim().to_string();
        let description = self.add_form.description.read(cx).value().trim().to_string();
        let link = self.add_form.link.read(cx).value().trim().to_string();

        let source = match validate_new_pin_source(&raw_image_url, local_path.as_deref()) {
            Ok(source) => source,
            Err(msg) => {
                self.add_form.error_message = Some(msg.clone());
                self.set_error_status(msg);
                cx.notify();
                return;
            }
        };

        self.add_form.is_submitting = true;
        self.add_form.error_message = None;
        self.set_status(match &source {
            NewPinImageSource::LocalFile(_) => {
                format!("Загрузка изображения и публикация в «{}»...", board.name)
            }
            NewPinImageSource::Url(_) => format!("Публикация пина в «{}»...", board.name),
        });
        cx.notify();

        let rt = self.rt.clone();
        let cache = self.cache.clone();
        let board_id = board.id.clone();
        let board_name = board.name.clone();
        let section_id = self.selected_add_pin_section_id(cx);
        let section_title = section_id.as_deref().and_then(|sid| {
            self.cached_board_sections
                .get(&board_id)
                .and_then(|list| list.iter().find(|s| s.id == sid))
                .map(|s| s.title.clone())
        });
        let target_label = match section_title {
            Some(ref title_sec) => format!("{board_name} / {title_sec}"),
            None => board_name.clone(),
        };

        cx.spawn_in(window, async move |this, cx| {
            let board_id_req = board_id.clone();
            let section_id_req = section_id.clone();
            let res = rt
                .spawn(async move {
                    match source {
                        NewPinImageSource::LocalFile(path) => {
                            client
                                .create_pin_to_section_from_local_file(
                                    &board_id_req,
                                    section_id_req.as_deref(),
                                    &path,
                                    &title,
                                    &description,
                                    &link,
                                )
                                .await
                        }
                        NewPinImageSource::Url(image_url) => {
                            client
                                .create_pin_to_section_from_url(
                                    &board_id_req,
                                    section_id_req.as_deref(),
                                    &image_url,
                                    &title,
                                    &description,
                                    &link,
                                )
                                .await
                        }
                    }
                })
                .await;

            let _ = this.update_in(cx, |state, window, cx| {
                state.add_form.is_submitting = false;
                match res {
                    Ok(Ok(())) => {
                        state.add_form.error_message = None;
                        state.add_form.local_image_path = None;
                        state.add_form.image_url.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.title.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.description.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.link.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_section_select.update(cx, |sel, cx| {
                            sel.set_selected_index(Some(IndexPath::default()), window, cx);
                        });
                        if let Some(dialog_id) = state.add_pin_dialog_id.take() {
                            window.close_dialog_by_id(dialog_id, cx);
                        } else {
                            window.close_dialog(cx);
                        }
                        cache.clear_feed(&board_id, FeedType::BoardPins.as_str());
                        if let Some(ref sec_id) = section_id {
                            cache.clear_feed(
                                &format!("section_{sec_id}"),
                                FeedType::SectionPins.as_str(),
                            );
                        }
                        state.set_sticky_status(format!("Пин добавлен в «{}»!", target_label));
                        let should_reload = matches!(
                            state.feed_type,
                            FeedType::BoardPins | FeedType::SectionPins
                        ) && state.selected_board_id.as_deref() == Some(board_id.as_str());
                        if should_reload {
                            state.start_new_feed_preserving_status(true, cx);
                        }
                    }
                    Ok(Err(e)) => {
                        let msg = format!("Ошибка публикации: {}", e);
                        state.add_form.error_message = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                    Err(e) => {
                        let msg = format!("Сбой задачи: {}", e);
                        state.add_form.error_message = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
