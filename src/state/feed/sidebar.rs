use crate::models::{Board, BoardSelectionTarget, BoardsSidebarTab, FeedType, FollowedUser};
use crate::state::PinterestApp;
use crate::ui::boards_list::BoardsListEntry;
use gpui_kit::component::dock::DockPlacement;
use gpui_kit::*;

impl PinterestApp {
    pub fn switch_boards_sidebar_tab(&mut self, tab: BoardsSidebarTab, cx: &mut Context<Self>) {
        if self.boards_sidebar_tab == tab {
            return;
        }
        self.boards_sidebar_tab = tab;
        self.boards_list.update(cx, |list, cx| {
            let query = list.delegate().last_query().to_string();
            list.delegate_mut().set_mode(tab, &query);
            cx.notify();
        });
        if tab == BoardsSidebarTab::Following && !self.following_loaded && !self.is_loading_following
        {
            self.load_following(false, cx);
        }
        cx.notify();
    }

    pub fn load_following(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        if self.is_loading_following {
            return;
        }
        let Some(client) = self.client.clone() else {
            self.following_error = Some("Сначала войдите в аккаунт Pinterest.".into());
            cx.notify();
            return;
        };
        if self.following_loaded && !force_refresh {
            return;
        }

        self.is_loading_following = true;
        self.following_error = None;
        let auth_gen = self.auth_generation;
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt.spawn(async move { client.fetch_following().await }).await;
            let _ = this.update(cx, |state, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                state.is_loading_following = false;
                match res {
                    Ok(Ok((users, boards))) => {
                        state.following_loaded = true;
                        state.followed_users = users.clone();
                        state.followed_boards = boards.clone();
                        state.following_error = None;
                        state.boards_list.update(cx, |list, cx| {
                            let query = list.delegate().last_query().to_string();
                            list.delegate_mut().set_following(users, boards, &query);
                            cx.notify();
                        });
                    }
                    Ok(Err(e)) => {
                        let msg = format!("Ошибка загрузки подписок: {}", e);
                        state.following_error = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                    Err(e) => {
                        let msg = format!("Сбой задачи: {}", e);
                        state.following_error = Some(msg.clone());
                        state.set_error_status(msg);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn activate_boards_list_entry(&mut self, entry: BoardsListEntry, cx: &mut Context<Self>) {
        match entry {
            BoardsListEntry::FollowedUser { user, .. } => {
                let (expanded, needs_load) = self.boards_list.update(cx, |list, cx| {
                    let query = list.delegate().last_query().to_string();
                    let expanded = list.delegate_mut().toggle_user_expanded(&user.username, &query);
                    let needs_load =
                        expanded && !list.delegate().has_loaded_user_boards(&user.username);
                    if needs_load {
                        list.delegate_mut()
                            .set_user_boards_loading(&user.username, true, &query);
                    }
                    cx.notify();
                    (expanded, needs_load)
                });
                if expanded && needs_load {
                    self.load_followed_user_boards(user.username, cx);
                }
            }
            BoardsListEntry::Board {
                board,
                expanded,
                has_sections,
                ..
            } => {
                let target_changed = self.selected_target.as_ref()
                    != Some(&BoardSelectionTarget::Board(board.clone()));
                if target_changed {
                    self.select_board_target(BoardSelectionTarget::Board(board.clone()), cx);
                } else {
                    if has_sections {
                        let (now_expanded, needs_load) = self.boards_list.update(cx, |list, cx| {
                            let query = list.delegate().last_query().to_string();
                            let next =
                                list.delegate_mut().toggle_board_expanded(&board.id, &query);
                            let needs_load =
                                next && !list.delegate().has_loaded_board_sections(&board.id);
                            if needs_load {
                                list.delegate_mut()
                                    .set_board_sections_loading(&board.id, true, &query);
                            }
                            cx.notify();
                            (next, needs_load)
                        });
                        if now_expanded && needs_load {
                            self.load_board_sections(board.id, cx);
                        }
                    }
                    return;
                }

                if has_sections && !expanded {
                    let needs_load = self.boards_list.update(cx, |list, cx| {
                        let query = list.delegate().last_query().to_string();
                        list.delegate_mut()
                            .set_board_expanded(&board.id, true, &query);
                        let needs_load = !list.delegate().has_loaded_board_sections(&board.id);
                        if needs_load {
                            list.delegate_mut()
                                .set_board_sections_loading(&board.id, true, &query);
                        }
                        cx.notify();
                        needs_load
                    });
                    if needs_load {
                        self.load_board_sections(board.id, cx);
                    }
                }
            }
            BoardsListEntry::Section { board, section, .. } => {
                self.select_board_target(BoardSelectionTarget::Section { board, section }, cx);
            }
            BoardsListEntry::InfoRow { .. } => {}
        }
    }

    pub fn load_followed_user_boards(&mut self, username: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let auth_gen = self.auth_generation;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let req_user = username.clone();
            let res = rt
                .spawn(async move { client.fetch_user_boards(&req_user).await })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                state.boards_list.update(cx, |list, cx| {
                    let query = list.delegate().last_query().to_string();
                    match &res {
                        Ok(Ok(boards)) => {
                            list.delegate_mut()
                                .set_user_boards(&username, boards.clone(), &query);
                        }
                        _ => {
                            list.delegate_mut()
                                .set_user_boards_loading(&username, false, &query);
                        }
                    }
                    cx.notify();
                });
                if let Ok(Err(e)) = res {
                    state.set_error_status(format!(
                        "Не удалось загрузить доски @{}: {}",
                        username, e
                    ));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_board_sections(&mut self, board_id: String, cx: &mut Context<Self>) {
        let Some(client) = self.client.clone() else {
            return;
        };
        let auth_gen = self.auth_generation;
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let req_board_id = board_id.clone();
            let res = rt
                .spawn(async move { client.fetch_board_sections(&req_board_id).await })
                .await;
            let _ = this.update(cx, |state, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                if let Ok(Ok(ref sections)) = res {
                    state
                        .cached_board_sections
                        .insert(board_id.clone(), sections.clone());
                }
                state.boards_list.update(cx, |list, cx| {
                    let query = list.delegate().last_query().to_string();
                    match &res {
                        Ok(Ok(sections)) => {
                            list.delegate_mut().set_board_sections(
                                &board_id,
                                sections.clone(),
                                &query,
                            );
                        }
                        _ => {
                            list.delegate_mut()
                                .set_board_sections_loading(&board_id, false, &query);
                        }
                    }
                    cx.notify();
                });
                if let Ok(Err(e)) = res {
                    state.set_error_status(format!("Ошибка загрузки поддосок: {}", e));
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn select_board(&mut self, board_id: String, cx: &mut Context<Self>) {
        let board = self
            .boards
            .iter()
            .chain(self.followed_boards.iter())
            .find(|b| b.id == board_id)
            .cloned()
            .or_else(|| {
                self.boards_list
                    .read(cx)
                    .delegate()
                    .find_board(&board_id)
                    .cloned()
            })
            .unwrap_or(Board {
                id: board_id,
                name: "Доска".into(),
                pin_count: 0,
                section_count: 0,
                owner_username: None,
            });
        self.select_board_target(BoardSelectionTarget::Board(board), cx);
    }

    pub fn select_board_target(&mut self, target: BoardSelectionTarget, cx: &mut Context<Self>) {
        let is_same = self.selected_target.as_ref() == Some(&target)
            && !matches!(self.feed_type, FeedType::Search | FeedType::Homefeed)
            && !self.feed_items.is_empty();
        if is_same {
            return;
        }

        let scroll_changed = self.capture_current_feed_scroll_position();

        let target_key = match &target {
            BoardSelectionTarget::Board(b) => format!("board:{}", b.id),
            BoardSelectionTarget::Section { section, .. } => format!("section:{}", section.id),
        };
        let board_id = target.board().id.clone();

        self.selected_board_id = Some(board_id.clone());
        self.selected_target = Some(target.clone());
        self.persisted_selected_section_id = target.section().map(|s| s.id.clone());

        self.boards_list.update(cx, |list, cx| {
            list.delegate_mut().set_active_target_key(Some(target_key));
            cx.notify();
        });

        match &target {
            BoardSelectionTarget::Section { .. } => {
                self.feed_type = FeedType::SectionPins;
            }
            BoardSelectionTarget::Board(_) => {
                if matches!(
                    self.feed_type,
                    FeedType::Search | FeedType::Homefeed | FeedType::SectionPins
                ) {
                    self.feed_type = if self.board_feed_type == FeedType::Recommendations {
                        FeedType::Recommendations
                    } else {
                        FeedType::BoardPins
                    };
                }
            }
        }

        if self.boards.iter().any(|b| b.id == board_id) || scroll_changed {
            self.persist_state();
        }
        self.start_new_feed(false, cx);
    }

    pub fn open_author_boards(
        &mut self,
        username: &str,
        full_name: Option<&str>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.client.is_none() {
            self.set_error_status("Сначала войдите в аккаунт Pinterest.");
            cx.notify();
            return;
        }
        let clean_user = username.trim().trim_start_matches('@').to_string();
        if clean_user.is_empty() {
            return;
        }
        let clean_name = full_name
            .map(str::trim)
            .filter(|s| !s.is_empty() && *s != "Неизвестен")
            .unwrap_or(&clean_user)
            .to_string();

        self.dock_area.update(cx, |area, cx| {
            if !area.is_dock_open(DockPlacement::Left) {
                area.toggle_dock(DockPlacement::Left, window, cx);
            }
        });

        self.boards_sidebar_tab = BoardsSidebarTab::Following;
        if let Some(existing) = self
            .followed_users
            .iter_mut()
            .find(|u| u.username.eq_ignore_ascii_case(&clean_user))
        {
            if existing.full_name.is_empty() {
                existing.full_name = clean_name.clone();
            }
        } else {
            self.followed_users.push(FollowedUser {
                id: clean_user.clone(),
                username: clean_user.clone(),
                full_name: clean_name.clone(),
                pin_count: 0,
                board_count: 0,
            });
        }

        let (needs_load, user_ix) = self.boards_list.update(cx, |list, cx| {
            let query = list.delegate().last_query().to_string();
            let delegate = list.delegate_mut();
            delegate.set_mode(BoardsSidebarTab::Following, &query);
            delegate.ensure_followed_user(
                FollowedUser {
                    id: clean_user.clone(),
                    username: clean_user.clone(),
                    full_name: clean_name.clone(),
                    pin_count: 0,
                    board_count: 0,
                },
                &query,
            );
            delegate.set_user_expanded(&clean_user, true, &query);
            let needs_load = !delegate.has_loaded_user_boards(&clean_user);
            if needs_load {
                delegate.set_user_boards_loading(&clean_user, true, &query);
            }
            let ix = delegate.index_of_user(&clean_user);
            if ix.is_none() && !query.trim().is_empty() {
                delegate.apply_filter("");
            }
            let ix = delegate.index_of_user(&clean_user);
            if let Some(idx) = ix {
                list.set_selected_index(Some(idx), window, cx);
                list.scroll_to_item(idx, gpui_kit::ScrollStrategy::Top, window, cx);
            }
            cx.notify();
            (needs_load, ix)
        });
        let _ = user_ix;

        self.set_status(format!("Открыты доски автора @{}", clean_user));
        if needs_load {
            self.load_followed_user_boards(clean_user, cx);
        }
        cx.notify();
    }
}
