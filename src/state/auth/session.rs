use super::{build_board_select_items, validate_login_credentials};
use crate::api::PinterestClient;
use crate::models::{Board, BoardsSidebarTab};
use crate::state::{PinterestApp, resolve_selected_board_id};
use gpui_kit::component::select::SelectState;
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
            Some(gpui_kit::component::IndexPath::default())
        };
        self.repin_board_select =
            cx.new(|cx| SelectState::new(items, first_idx, window, cx).searchable(true));

        let restored_board_id =
            resolve_selected_board_id(&boards, self.selected_board_id.as_deref());
        self.boards = boards.clone();
        self.selected_board_id = restored_board_id.clone();
        self.selected_target = restored_board_id
            .as_deref()
            .and_then(|id| boards.iter().find(|b| b.id == id))
            .cloned()
            .map(crate::models::BoardSelectionTarget::Board);
        self.following_loaded = false;
        self.followed_users.clear();
        self.followed_boards.clear();
        self.following_error = None;
        self.boards_list.update(cx, |list, cx| {
            let target_key = self.selected_target.as_ref().map(|t| match t {
                crate::models::BoardSelectionTarget::Board(b) => {
                    format!("board:{}", b.id)
                }
                crate::models::BoardSelectionTarget::Section { section, .. } => {
                    format!("section:{}", section.id)
                }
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

        self.persist_state();
        if self.selected_board_id.is_some() {
            self.start_new_feed(false, cx);
        }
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
        self.active_search_query = None;
        self.repin_feedback = None;
        self.delete_feedback = None;

        self.repin_board_select =
            cx.new(|cx| SelectState::new(Vec::new(), None, window, cx).searchable(true));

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
