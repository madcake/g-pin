use super::PinterestApp;
use crate::cache::{AppCache, CacheBucket};
use crate::models::{Board, BoardSelectionTarget, BoardsSidebarTab, FeedType, PinData};
use crate::ui::boards_list::BoardsListEntry;
use crate::ui::feed_delegate::FeedItemEntry;
use gpui_kit::*;
use std::collections::HashSet;
use std::future::Future;

const FEED_CACHE_PAGE_SIZE: usize = 25;
const MAX_SKIP_DUPLICATE_NETWORK_PAGES: usize = 8;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedBatchCursor {
    pub cache_offset: usize,
    pub cache_exhausted: bool,
    pub bookmark: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPinBatch {
    pub pins: Vec<PinData>,
    pub cursor: FeedBatchCursor,
    pub has_more: bool,
}

pub fn filter_unseen_pins(pins: Vec<PinData>, seen_ids: &mut HashSet<String>) -> Vec<PinData> {
    let mut out = Vec::with_capacity(pins.len());
    for pin in pins {
        if seen_ids.insert(pin.id.clone()) {
            out.push(pin);
        }
    }
    out
}

pub fn append_unique_feed_items(
    feed_items: &mut Vec<FeedItemEntry>,
    incoming: Vec<FeedItemEntry>,
) -> usize {
    let mut seen: HashSet<String> = feed_items.iter().map(|e| e.pin.id.clone()).collect();
    let mut added = 0usize;
    for entry in incoming {
        if seen.insert(entry.pin.id.clone()) {
            feed_items.push(entry);
            added += 1;
        }
    }
    added
}

pub fn remove_pin_from_feed_items(
    feed_items: &mut Vec<FeedItemEntry>,
    selected_idx: Option<usize>,
    cache_offset: &mut usize,
    pin_id: &str,
) -> (usize, Option<usize>) {
    let mut removed_before_cache_offset = 0usize;
    let mut removed_positions = Vec::new();
    let mut idx = 0usize;

    feed_items.retain(|entry| {
        let keep = entry.pin.id != pin_id;
        if !keep {
            removed_positions.push(idx);
            if idx < *cache_offset {
                removed_before_cache_offset += 1;
            }
        }
        idx += 1;
        keep
    });

    if removed_positions.is_empty() {
        return (0, selected_idx);
    }

    *cache_offset = cache_offset.saturating_sub(removed_before_cache_offset);

    let next_selected = if feed_items.is_empty() {
        None
    } else {
        selected_idx.map(|sel| {
            let removed_before_sel = removed_positions.iter().filter(|&&pos| pos < sel).count();
            let sel_was_removed = removed_positions.contains(&sel);
            let shifted = sel.saturating_sub(removed_before_sel);
            if sel_was_removed {
                shifted.min(feed_items.len() - 1)
            } else {
                shifted
            }
        })
    };

    (removed_positions.len(), next_selected)
}

pub async fn resolve_next_feed_pins<F, Fut>(
    cache: &AppCache,
    target_key: &str,
    feed_type: FeedType,
    cursor: FeedBatchCursor,
    seen_ids: &mut HashSet<String>,
    mut fetch_page: F,
) -> anyhow::Result<ResolvedPinBatch>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: Future<Output = anyhow::Result<(Vec<PinData>, Option<String>)>>,
{
    let FeedBatchCursor {
        cache_offset: offset,
        cache_exhausted,
        bookmark,
    } = cursor;

    if !cache_exhausted && bookmark.is_none() {
        let cached = cache.load_feed(target_key, feed_type.as_str());
        if offset < cached.len() {
            let end = (offset + FEED_CACHE_PAGE_SIZE).min(cached.len());
            let fresh = filter_unseen_pins(cached[offset..end].to_vec(), seen_ids);
            let done = end >= cached.len();
            if !fresh.is_empty() || !done {
                return Ok(ResolvedPinBatch {
                    pins: fresh,
                    cursor: FeedBatchCursor {
                        cache_offset: end,
                        cache_exhausted: done,
                        bookmark: None,
                    },
                    has_more: true,
                });
            }
        }
    }

    let mut current_bm = bookmark;
    let mut seen_bookmarks = HashSet::new();
    if let Some(bm) = current_bm.as_ref() {
        seen_bookmarks.insert(bm.clone());
    }

    let mut accumulated = Vec::new();
    let mut has_more = false;

    for _ in 0..MAX_SKIP_DUPLICATE_NETWORK_PAGES {
        let (pins, next_bm) = fetch_page(current_bm.clone()).await?;
        cache.append_feed(target_key, feed_type.as_str(), &pins);

        let raw_non_empty = !pins.is_empty();
        accumulated.extend(filter_unseen_pins(pins, seen_ids));

        current_bm = next_bm.filter(|bm| seen_bookmarks.insert(bm.clone()));
        has_more = current_bm.is_some() && raw_non_empty;

        if !accumulated.is_empty() || !has_more {
            break;
        }
    }

    Ok(ResolvedPinBatch {
        pins: accumulated,
        cursor: FeedBatchCursor {
            cache_offset: offset,
            cache_exhausted: true,
            bookmark: current_bm,
        },
        has_more,
    })
}

pub fn next_feed_index(current: Option<usize>, step: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match current {
        Some(i) => (i as isize + step).clamp(0, len as isize - 1) as usize,
        None => 0,
    })
}

pub fn normalize_search_query(raw: &str) -> std::result::Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Введите ключевые слова для поиска пинов.");
    }
    Ok(trimmed.to_string())
}

pub fn search_cache_board_key(query: &str) -> String {
    let normalized: String = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("_");
    let safe: String = normalized
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        "search".to_string()
    } else {
        format!("q_{safe}")
    }
}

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
                    let needs_load = expanded && !list.delegate().has_loaded_user_boards(&user.username);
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
                    // Повторный клик по уже выбранной доске с поддосками сворачивает/разворачивает дерево поддосок.
                    if has_sections {
                        let (now_expanded, needs_load) = self.boards_list.update(cx, |list, cx| {
                            let query = list.delegate().last_query().to_string();
                            let next = list.delegate_mut().toggle_board_expanded(&board.id, &query);
                            let needs_load = next && !list.delegate().has_loaded_board_sections(&board.id);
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
                    state.set_error_status(format!("Не удалось загрузить доски @{}: {}", username, e));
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
            && self.feed_type != FeedType::Search
            && !self.feed_items.is_empty();
        if is_same {
            return;
        }

        let target_key = match &target {
            BoardSelectionTarget::Board(b) => format!("board:{}", b.id),
            BoardSelectionTarget::Section { section, .. } => format!("section:{}", section.id),
        };
        let board_id = target.board().id.clone();

        self.selected_board_id = Some(board_id.clone());
        self.selected_target = Some(target.clone());

        self.boards_list.update(cx, |list, cx| {
            list.delegate_mut().set_active_target_key(Some(target_key));
            cx.notify();
        });

        match &target {
            BoardSelectionTarget::Section { .. } => {
                if self.feed_type == FeedType::BoardPins
                    || self.feed_type == FeedType::Search
                    || self.feed_type == FeedType::Recommendations
                {
                    self.feed_type = FeedType::SectionPins;
                }
            }
            BoardSelectionTarget::Board(_) => {
                if self.feed_type == FeedType::Search || self.feed_type == FeedType::SectionPins {
                    self.feed_type = if self.board_feed_type == FeedType::Recommendations {
                        FeedType::Recommendations
                    } else {
                        FeedType::BoardPins
                    };
                }
            }
        }

        if self.boards.iter().any(|b| b.id == board_id) {
            self.persist_state();
        }
        self.start_new_feed(false, cx);
    }

    pub fn submit_global_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_query = self.search_input.read(cx).value().to_string();
        let query = match normalize_search_query(&raw_query) {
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

        if self.feed_type != FeedType::Search {
            self.board_feed_type = self.feed_feed_non_search();
        }
        self.active_search_query = Some(query);
        self.feed_type = FeedType::Search;
        window.focus(&self.focus_handle, cx);
        self.start_new_feed(false, cx);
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
                self.feed_items.clear();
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

    fn feed_feed_non_search(&self) -> FeedType {
        match self.feed_type {
            FeedType::Search => self.board_feed_type,
            other => other,
        }
    }

    pub fn toggle_or_return_feed_mode(&mut self, cx: &mut Context<Self>) {
        match self.feed_type {
            FeedType::Search => {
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

    fn start_new_feed_inner(&mut self, force_refresh: bool, cx: &mut Context<Self>) {
        let cache_board_id = match self.feed_type {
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
        self.feed_items.clear();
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
                let keep_sticky = std::mem::replace(&mut state.preserve_status_on_feed_load, false);
                match task_res {
                    Ok(Ok((items, next_cursor, has_more))) => {
                        append_unique_feed_items(&mut state.feed_items, items);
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
                        state.has_more = false;
                        state.set_error_status(format!("Ошибка: {}", e));
                    }
                    Err(e) => {
                        state.has_more = false;
                        state.set_error_status(format!("Ошибка потока: {}", e));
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
        let is_board_pin = self.is_selected_board_owned()
            && matches!(
                self.feed_type,
                FeedType::BoardPins | FeedType::SectionPins
            );
        self.open_pin_with_mode(
            entry.pin,
            entry.preview_path,
            is_board_pin,
            crate::state::tabs::TabOpenMode::Preview,
            cx,
        );
    }
}
