use super::{build_board_select_items, validate_login_credentials};
use crate::api::PinterestClient;
use crate::models::{Board, BoardSelectionTarget, BoardsSidebarTab, FeedType};
use crate::state::{PinterestApp, SectionSelectItem, resolve_selected_board_id};
use gpui_kit::component::IndexPath;
use gpui_kit::*;

impl PinterestApp {
    fn cancel_active_webview_session(&mut self, cx: &mut App) {
        if let Some(session) = self.webview_auth_session.take() {
            session.cancel(cx);
        }
        self.is_webview_login_open = false;
    }

    pub fn toggle_manual_auth(&mut self, cx: &mut Context<Self>) {
        self.show_manual_auth = !self.show_manual_auth;
        cx.notify();
    }

    pub fn open_webview_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_logging_in {
            return;
        }
        if self.is_webview_login_open {
            if let Some(session) = &self.webview_auth_session {
                if let Some(handle) = session.window {
                    let _ = handle.update(cx, |_, auth_window, _| {
                        auth_window.activate_window();
                    });
                }
            }
            return;
        }

        self.auth_generation += 1;
        let auth_gen = self.auth_generation;
        self.is_webview_login_open = true;
        self.auth_error = None;
        self.set_status("Открыто окно входа Pinterest...");
        cx.notify();

        let main_window = window.window_handle();
        let weak_opened = cx.entity().downgrade();
        let weak_finish = cx.entity().downgrade();

        let session = crate::auth_webview::start_webview_auth(
            &self.rt,
            &self.cache,
            cx,
            move |auth_win_handle, cx| {
                let mut keep_open = false;
                let _ = weak_opened.update(cx, |state, _| {
                    if state.auth_generation == auth_gen && state.is_webview_login_open {
                        if let Some(existing) = state.webview_auth_session.as_mut() {
                            existing.window = Some(auth_win_handle);
                        }
                        keep_open = true;
                    }
                });
                if !keep_open {
                    let _ = auth_win_handle.update(cx, |_, auth_window, _| {
                        auth_window.remove_window();
                    });
                }
            },
            move |event, cx| {
                use crate::auth_webview::WebViewAuthEvent;

                match event {
                    WebViewAuthEvent::Authenticated(verified) => {
                        let applied = main_window
                            .update(cx, |_, window, cx| {
                                let _ = weak_finish.update(cx, |state, cx| {
                                    if state.auth_generation != auth_gen {
                                        return;
                                    }
                                    state.is_webview_login_open = false;
                                    state.webview_auth_session = None;
                                    state.apply_authenticated_session(
                                        verified.username,
                                        verified.normalized.header,
                                        verified.boards,
                                        window,
                                        cx,
                                    );
                                    cx.notify();
                                });
                            })
                            .is_ok();
                        if !applied {
                            let _ = weak_finish.update(cx, |state, cx| {
                                if state.auth_generation == auth_gen {
                                    state.is_webview_login_open = false;
                                    state.webview_auth_session = None;
                                    cx.notify();
                                }
                            });
                        }
                    }
                    WebViewAuthEvent::Cancelled => {
                        let _ = weak_finish.update(cx, |state, cx| {
                            if state.auth_generation != auth_gen {
                                return;
                            }
                            state.is_webview_login_open = false;
                            state.webview_auth_session = None;
                            let msg = if state.is_authenticated {
                                "Смена аккаунта через браузер отменена."
                            } else {
                                "Вход через браузер отменён. Нажмите кнопку входа или используйте Cookie / cURL."
                            };
                            state.set_status(msg);
                            cx.notify();
                        });
                    }
                    WebViewAuthEvent::Error(msg) => {
                        let _ = weak_finish.update(cx, |state, cx| {
                            if state.auth_generation != auth_gen {
                                return;
                            }
                            state.is_webview_login_open = false;
                            state.webview_auth_session = None;
                            state.is_editing_auth = true;
                            state.show_manual_auth = true;
                            state.auth_error = Some(msg.clone());
                            state.set_error_status(msg);
                            cx.notify();
                        });
                    }
                }
            },
        );

        self.webview_auth_session = Some(session);
    }

    pub(crate) fn apply_authenticated_session(
        &mut self,
        verified_username: String,
        cookie_header: String,
        boards: Vec<Board>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(authed_client) = PinterestClient::new(
            verified_username.clone(),
            cookie_header.clone(),
            self.cache.clone(),
        ) else {
            let msg = "Ошибка инициализации HTTP-клиента.".to_string();
            self.auth_error = Some(msg.clone());
            self.set_error_status(msg);
            self.is_editing_auth = true;
            self.show_manual_auth = true;
            return;
        };

        let save_warning = match self.cache.save_session(&verified_username, &cookie_header) {
            Ok(()) => None,
            Err(err) => Some(format!(" (не удалось сохранить на диск: {})", err)),
        };

        self.client = Some(authed_client);
        self.is_authenticated = true;
        self.is_editing_auth = false;
        self.show_manual_auth = false;
        self.auth_error = None;
        self.set_status(format!(
            "Вход выполнен (@{}). Досок: {}{}",
            verified_username,
            boards.len(),
            save_warning.as_deref().unwrap_or("")
        ));

        self.username_input
            .update(cx, |s, cx| s.set_value(verified_username, window, cx));
        self.cookie_input
            .update(cx, |s, cx| s.set_value(cookie_header, window, cx));

        let items = build_board_select_items(&boards);
        let first_idx = if items.is_empty() {
            None
        } else {
            Some(IndexPath::default())
        };
        self.repin_board_select.update(cx, |sel, cx| {
            sel.set_items(items, window, cx);
            sel.set_selected_index(first_idx, window, cx);
        });

        self.cached_board_sections.clear();
        self.repin_sections_board_id = None;
        self.repin_sections_loading_board_id = None;
        if let Some(first_board_id) = boards.first().map(|b| b.id.clone()) {
            self.on_repin_board_selected(first_board_id, window, cx);
        } else {
            self.repin_section_select.update(cx, |sel, cx| {
                sel.set_items(vec![SectionSelectItem::none_option()], window, cx);
                sel.set_selected_index(Some(IndexPath::default()), window, cx);
            });
        }
        self.add_section_select.update(cx, |sel, cx| {
            sel.set_items(vec![SectionSelectItem::none_option()], window, cx);
            sel.set_selected_index(Some(IndexPath::default()), window, cx);
        });

        let restored_board_id =
            resolve_selected_board_id(&boards, self.selected_board_id.as_deref());
        let restored_board = restored_board_id
            .as_deref()
            .and_then(|id| boards.iter().find(|b| b.id == id))
            .cloned();
        self.boards = boards.clone();
        self.selected_board_id = restored_board_id.clone();
        self.selected_target = restored_board.clone().map(BoardSelectionTarget::Board);
        self.following_loaded = false;
        self.followed_users.clear();
        self.followed_boards.clear();
        self.following_error = None;
        self.boards_list.update(cx, |list, cx| {
            let target_key = self.selected_target.as_ref().map(|t| match t {
                BoardSelectionTarget::Board(b) => format!("board:{}", b.id),
                BoardSelectionTarget::Section { section, .. } => format!("section:{}", section.id),
            });
            let delegate = list.delegate_mut();
            delegate.set_boards(boards, "");
            delegate.set_active_target_key(target_key);
            let selected_ix = restored_board_id
                .as_deref()
                .and_then(|id| list.delegate().index_of_board(id));
            list.set_selected_index(selected_ix, window, cx);
            cx.notify();
        });

        let restore_feed = self.pending_restore_feed_type.take();
        let restore_section_id = self.persisted_selected_section_id.clone();
        let restored_search_ok = self
            .active_search_query
            .as_deref()
            .is_some_and(|q| !q.trim().is_empty());

        match restore_feed {
            Some(FeedType::Homefeed) => {
                self.feed_type = FeedType::Homefeed;
                self.start_new_feed(false, cx);
            }
            Some(FeedType::Search) if restored_search_ok => {
                self.feed_type = FeedType::Search;
                self.start_new_feed(false, cx);
            }
            Some(FeedType::Recommendations) if restored_board_id.is_some() => {
                self.board_feed_type = FeedType::Recommendations;
                self.feed_type = FeedType::Recommendations;
                self.start_new_feed(false, cx);
            }
            Some(FeedType::SectionPins)
                if restored_board.is_some() && restore_section_id.is_some() =>
            {
                let board = restored_board.expect("checked is_some");
                let sec_id = restore_section_id.expect("checked is_some");
                if let Some(client) = self.client.clone() {
                    let auth_gen = self.auth_generation;
                    let rt = self.rt.clone();
                    let board_id_req = board.id.clone();
                    self.set_status("Восстановление поддоски...");
                    cx.spawn_in(window, async move |this, cx| {
                        let res = rt
                            .spawn(async move { client.fetch_board_sections(&board_id_req).await })
                            .await;
                        let _ = this.update_in(cx, |state, window, cx| {
                            if state.auth_generation != auth_gen {
                                return;
                            }
                            if let Ok(Ok(sections)) = res {
                                state
                                    .cached_board_sections
                                    .insert(board.id.clone(), sections.clone());
                                state.boards_list.update(cx, |list, cx| {
                                    let q = list.delegate().last_query().to_string();
                                    list.delegate_mut().set_board_sections(
                                        &board.id,
                                        sections.clone(),
                                        &q,
                                    );
                                    cx.notify();
                                });
                                if let Some(section) =
                                    sections.into_iter().find(|s| s.id == sec_id)
                                {
                                    state.boards_list.update(cx, |list, cx| {
                                        let q = list.delegate().last_query().to_string();
                                        list.delegate_mut().set_board_expanded(&board.id, true, &q);
                                        if let Some(sec_ix) =
                                            list.delegate().index_of_section(&section.id)
                                        {
                                            list.set_selected_index(Some(sec_ix), window, cx);
                                        }
                                        cx.notify();
                                    });
                                    state.select_board_target(
                                        BoardSelectionTarget::Section { board, section },
                                        cx,
                                    );
                                    return;
                                }
                            }
                            state.persisted_selected_section_id = None;
                            state.feed_type = FeedType::BoardPins;
                            state.board_feed_type = FeedType::BoardPins;
                            state.persist_state();
                            state.start_new_feed(false, cx);
                        });
                    })
                    .detach();
                } else {
                    self.feed_type = FeedType::BoardPins;
                    self.start_new_feed(false, cx);
                }
            }
            _ => {
                if matches!(self.feed_type, FeedType::Search | FeedType::SectionPins)
                    && (self.feed_type != FeedType::Search || !restored_search_ok)
                {
                    self.feed_type = self.board_feed_type;
                }
                if self.selected_board_id.is_some() {
                    self.start_new_feed(false, cx);
                }
            }
        }

        self.persist_state();
        self.load_active_tab_if_needed(cx);
    }

    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_logging_in {
            return;
        }

        let raw_user = self.username_input.read(cx).value().to_string();
        let raw_cookie = self.cookie_input.read(cx).value().to_string();
        let (preferred_user, normalized_cookie) =
            match validate_login_credentials(&raw_user, &raw_cookie) {
                Ok(creds) => creds,
                Err(msg) => {
                    self.auth_error = Some(msg.clone());
                    self.set_error_status(msg);
                    self.is_editing_auth = true;
                    self.show_manual_auth = true;
                    cx.notify();
                    return;
                }
            };

        self.cancel_active_webview_session(cx);

        let cookie_header = normalized_cookie.header;
        let client_username = preferred_user.clone().unwrap_or_default();
        let Ok(temp_client) =
            PinterestClient::new(client_username, cookie_header.clone(), self.cache.clone())
        else {
            let msg = "Ошибка инициализации HTTP-клиента.".to_string();
            self.auth_error = Some(msg.clone());
            self.set_error_status(msg);
            self.is_editing_auth = true;
            self.show_manual_auth = true;
            cx.notify();
            return;
        };

        self.auth_generation += 1;
        let auth_gen = self.auth_generation;
        self.is_logging_in = true;
        self.auth_error = None;
        self.set_status("Проверка сессии в API и загрузка досок...");
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt
                .spawn(async move {
                    temp_client
                        .verify_session_and_boards(preferred_user.as_deref())
                        .await
                })
                .await;

            let _ = this.update_in(cx, |state, window, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                state.is_logging_in = false;

                match res {
                    Ok(Ok((verified_username, boards))) => {
                        state.apply_authenticated_session(
                            verified_username,
                            cookie_header,
                            boards,
                            window,
                            cx,
                        );
                    }
                    Ok(Err(e)) => {
                        let msg = format!("Ошибка входа: {}", e);
                        state.is_editing_auth = true;
                        state.show_manual_auth = true;
                        state.auth_error = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                    Err(e) => {
                        let msg = format!("Сбой задачи авторизации: {}", e);
                        state.is_editing_auth = true;
                        state.show_manual_auth = true;
                        state.auth_error = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auth_generation += 1;
        self.feed_generation += 1;
        self.cancel_active_webview_session(cx);
        self.is_logging_in = false;
        self.is_authenticated = false;
        self.is_editing_auth = true;
        self.show_manual_auth = false;
        self.auth_error = None;
        self.client = None;

        let _ = self.cache.clear_session();

        self.username_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.cookie_input
            .update(cx, |s, cx| s.set_value("", window, cx));

        self.boards.clear();
        self.boards_sidebar_tab = BoardsSidebarTab::MyBoards;
        self.followed_users.clear();
        self.followed_boards.clear();
        self.is_loading_following = false;
        self.following_loaded = false;
        self.following_error = None;

        self.selected_board_id = None;
        self.selected_target = None;
        self.feed_items.clear();
        self.feed_items_version = self.feed_items_version.wrapping_add(1);
        self.feed_error = None;
        self.selected_feed_idx = None;
        self.is_loading_feed = false;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.feed_cache_exhausted = false;
        self.has_more = false;
        self.pending_feed_scroll_restore = None;
        self.feed_scroll_positions.clear();
        self.feed_scroll_handle.set_offset(point(px(0.0), px(0.0)));
        self.feed_last_observed_scroll.set((0.0, 0.0));
        self.active_search_query = None;
        self.repin_feedback = None;
        self.delete_feedback = None;
        self.cached_board_sections.clear();
        self.repin_sections_board_id = None;
        self.repin_sections_loading_board_id = None;
        self.persisted_selected_section_id = None;
        self.pending_restore_feed_type = None;
        self.feed_type = FeedType::BoardPins;
        self.board_feed_type = FeedType::BoardPins;

        self.repin_board_select.update(cx, |sel, cx| {
            sel.set_items(Vec::new(), window, cx);
            sel.set_selected_index(None, window, cx);
        });
        self.repin_section_select.update(cx, |sel, cx| {
            sel.set_items(vec![SectionSelectItem::none_option()], window, cx);
            sel.set_selected_index(Some(IndexPath::default()), window, cx);
        });
        self.add_section_select.update(cx, |sel, cx| {
            sel.set_items(vec![SectionSelectItem::none_option()], window, cx);
            sel.set_selected_index(Some(IndexPath::default()), window, cx);
        });

        self.boards_list.update(cx, |list, cx| {
            let delegate = list.delegate_mut();
            delegate.set_boards(Vec::new(), "");
            delegate.set_active_target_key(None);
            list.set_selected_index(None, window, cx);
            cx.notify();
        });

        self.set_status("Вы вышли из аккаунта. Войдите через Pinterest или вставьте Cookie.");
        self.persist_state();
        cx.notify();
    }
}
