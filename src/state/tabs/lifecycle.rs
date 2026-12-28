use super::{
    OpenTabAction, PIN_RECS_PAGE_SIZE, PinTabAction, PinterestApp, TabLookupMeta, TabOpenMode,
    MAX_ZOOM, MIN_ZOOM, close_duplicate_tabs_vec, close_tabs_to_left_vec,
    close_tabs_to_right_preserving_locked, clamp_reorder_destination, enforce_locked_tab_order,
    locked_boundary_insert_index, next_active_tab_after_close, next_active_tab_after_open,
    reorder_tabs_vec, resolve_active_tab_index_with_saved, resolve_pin_open_decision,
    retain_tab_idx_preserving_locked, should_reuse_preview_as_original,
};
use crate::cache::CacheBucket;
use crate::models::{OpenPinTab, PinData, PinRecsSource, SavedTabState};
use crate::state::tabs::recs::recs_from_pin_pairs;
use crate::ui::recs_grid::{RECS_GRID_COLS, build_recs_grid_areas_for_panel_width};
use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{AppContext as _, Context, ScrollHandle, ScrollStrategy};
use std::collections::HashSet;
use std::path::PathBuf;

impl PinterestApp {
    fn build_restored_tab(&self, saved: SavedTabState, cx: &mut Context<Self>) -> OpenPinTab {
        let pin = saved.pin;
        let is_board_pin = saved.is_board_pin || self.cache.is_board_pin_cached(&pin);
        let preview_path = self.cache.existing_cached_image(&pin.preview_url);
        let orig_path = if !pin.orig_url.trim().is_empty() {
            self.cache.existing_cached_image(&pin.orig_url)
        } else {
            None
        }
        .or_else(|| {
            if should_reuse_preview_as_original(&pin, preview_path.as_ref()) {
                preview_path.clone()
            } else {
                None
            }
        });
        let orig_dims = orig_path
            .as_deref()
            .and_then(|p| image::image_dimensions(p).ok())
            .or(pin.orig_size);
        let image_size = orig_dims.or_else(|| {
            preview_path
                .as_deref()
                .and_then(|p| image::image_dimensions(p).ok())
        });
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });
        let clamped_zoom = saved.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let (safe_pan_x, safe_pan_y) = if clamped_zoom <= 1.0 {
            (0.0, 0.0)
        } else {
            (saved.pan_x, saved.pan_y)
        };

        OpenPinTab {
            pin,
            is_preview: saved.is_preview && !saved.is_locked,
            is_board_pin,
            is_locked: saved.is_locked,
            preview_path,
            orig_path,
            image_size,
            orig_image_size: orig_dims,
            is_loading_orig: false,
            zoom: clamped_zoom,
            target_zoom: clamped_zoom,
            pan_x: safe_pan_x,
            target_pan_x: safe_pan_x,
            pan_y: safe_pan_y,
            target_pan_y: safe_pan_y,
            zoom_anim_last_tick_ms: None,
            drag_anchor: None,
            recommendations: Vec::new(),
            recs_grid_state,
            recs_scroll_handle: ScrollHandle::new(),
            rec_bookmark: None,
            rec_source: PinRecsSource::RelatedPinFeed,
            is_loading_recs: false,
            recs_error: None,
        }
    }

    pub fn restore_open_pins(
        &mut self,
        pins: Vec<PinData>,
        active_pin_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.restore_open_tabs(Vec::new(), pins, None, active_pin_id, cx);
    }

    pub fn restore_open_tabs(
        &mut self,
        saved_tabs: Vec<SavedTabState>,
        legacy_pins: Vec<PinData>,
        saved_active_idx: Option<usize>,
        active_pin_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.open_tabs.clear();
        if !saved_tabs.is_empty() {
            for saved in saved_tabs {
                let tab = self.build_restored_tab(saved, cx);
                self.open_tabs.push(tab);
            }
        } else {
            for pin in legacy_pins {
                if self.open_tabs.iter().any(|t| t.pin.id == pin.id) {
                    continue;
                }
                let tab = self.build_restored_tab(
                    SavedTabState {
                        pin,
                        is_preview: false,
                        is_board_pin: false,
                        is_locked: false,
                        zoom: 1.0,
                        pan_x: 0.0,
                        pan_y: 0.0,
                    },
                    cx,
                );
                self.open_tabs.push(tab);
            }
        }
        let resolved_active =
            resolve_active_tab_index_with_saved(&self.open_tabs, saved_active_idx, active_pin_id);
        self.active_tab_idx =
            enforce_locked_tab_order(&mut self.open_tabs, resolved_active, |t| t.is_locked);
        self.scroll_active_tab_into_view();
        self.sync_feed_selection_with_active_tab();
        cx.notify();
    }

    pub fn load_active_tab_if_needed(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let Some(client) = self.client.clone() else {
            return;
        };

        let pin = tab.pin.clone();
        let pin_id = pin.id.clone();
        let orig_bucket = if tab.is_board_pin {
            CacheBucket::BoardPins
        } else {
            CacheBucket::General
        };
        let needs_orig = tab.orig_path.is_none()
            && !tab.is_loading_orig
            && !should_reuse_preview_as_original(&pin, tab.preview_path.as_ref());
        let needs_recs = tab.recommendations.is_empty() && !tab.is_loading_recs;

        if needs_orig {
            tab.is_loading_orig = true;
            let client_orig = client.clone();
            let rt_orig = self.rt.clone();
            let pin_id_orig = pin_id.clone();
            let orig_url = pin.orig_url.clone();

            cx.spawn(async move |this, cx| {
                let orig_res = rt_orig
                    .spawn(async move {
                        let path = client_orig
                            .download_cached_image_in(orig_bucket, &orig_url)
                            .await
                            .ok()?;
                        let dims = image::image_dimensions(&path).ok();
                        Some((path, dims))
                    })
                    .await
                    .unwrap_or(None);

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id_orig) {
                        if let Some((path, dims)) = orig_res {
                            t.orig_path = Some(path);
                            if let Some(dims) = dims {
                                t.image_size = Some(dims);
                                t.orig_image_size = Some(dims);
                            }
                        }
                        t.is_loading_orig = false;
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if needs_recs {
            tab.is_loading_recs = true;
            let rt_recs = self.rt.clone();
            let pin_for_recs = pin;
            let pin_id_recs = pin_id;

            cx.spawn(async move |this, cx| {
                let recs_res = rt_recs
                    .spawn(async move {
                        let (pins, bm, source) = client
                            .pin_recommendations_initial(&pin_for_recs, PIN_RECS_PAGE_SIZE)
                            .await?;
                        let pairs = client.download_pin_previews(pins).await;
                        let items = recs_from_pin_pairs(pairs);
                        Ok::<_, anyhow::Error>((items, bm, source))
                    })
                    .await;

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id_recs) {
                        t.is_loading_recs = false;
                        match recs_res {
                            Ok(Ok((items, bm, source))) => {
                                t.recommendations = items;
                                t.rec_bookmark = bm;
                                t.rec_source = source;
                                t.recs_error = None;
                                let areas = build_recs_grid_areas_for_panel_width(
                                    &t.recommendations,
                                    state.recs_panel_width,
                                );
                                t.recs_grid_state.update(cx, |grid, cx| {
                                    grid.set_areas(areas, cx);
                                });
                            }
                            Ok(Err(e)) => {
                                t.recs_error = Some(e.to_string());
                            }
                            Err(e) => {
                                t.recs_error = Some(format!("Сбой задачи: {}", e));
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if needs_orig || needs_recs {
            cx.notify();
        }
    }

    pub fn set_active_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.open_tabs.len() {
            return;
        }
        self.active_tab_idx = Some(idx);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn pin_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.open_tabs.get_mut(idx) {
            if tab.is_preview {
                tab.is_preview = false;
                self.persist_state();
                cx.notify();
            }
        }
    }

    pub fn toggle_lock_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        tab.is_locked = !tab.is_locked;
        if tab.is_locked {
            tab.is_preview = false;
        }
        self.active_tab_idx =
            enforce_locked_tab_order(&mut self.open_tabs, self.active_tab_idx, |t| t.is_locked);
        self.scroll_active_tab_into_view();
        self.persist_state();
        cx.notify();
    }

    pub fn reveal_tab_pin_in_feed(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(pin_id) = self.open_tabs.get(idx).map(|t| t.pin.id.clone()) else {
            return;
        };
        if let Some(feed_idx) = self.feed_items.iter().position(|e| e.pin.id == pin_id) {
            let visible = crate::state::feed::filtered_feed_indices(
                &self.feed_items,
                &self.local_filter_query,
            );
            if let Some(vis_pos) = visible.iter().position(|&idx_item| idx_item == feed_idx) {
                self.pending_feed_scroll_restore = None;
                self.selected_feed_idx = Some(feed_idx);
                self.feed_scroll_handle
                    .scroll_to_item(vis_pos, ScrollStrategy::Center);
                self.set_status("Пин найден и выделен в ленте");
            } else {
                self.selected_feed_idx = Some(feed_idx);
                self.set_status("Пин есть в ленте, но скрыт текущим локальным фильтром");
            }
        } else {
            self.set_status("Этого пина нет в текущей загруженной ленте");
        }
        cx.notify();
    }

    pub fn duplicate_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(src) = self.open_tabs.get(idx).cloned() else {
            return;
        };
        let recs_grid_state = cx.new(|cx| {
            let areas = build_recs_grid_areas_for_panel_width(
                &src.recommendations,
                self.recs_panel_width,
            );
            let mut grid = GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false);
            grid.set_areas(areas, cx);
            grid
        });

        let cloned_tab = OpenPinTab {
            pin: src.pin.clone(),
            is_preview: false,
            is_board_pin: src.is_board_pin,
            is_locked: false,
            preview_path: src.preview_path.clone(),
            orig_path: src.orig_path.clone(),
            image_size: src.image_size,
            orig_image_size: src.orig_image_size,
            is_loading_orig: src.is_loading_orig,
            zoom: 1.0,
            target_zoom: 1.0,
            pan_x: 0.0,
            target_pan_x: 0.0,
            pan_y: 0.0,
            target_pan_y: 0.0,
            zoom_anim_last_tick_ms: None,
            drag_anchor: None,
            recommendations: src.recommendations.clone(),
            recs_grid_state,
            recs_scroll_handle: ScrollHandle::new(),
            rec_bookmark: src.rec_bookmark.clone(),
            rec_source: src.rec_source.clone(),
            is_loading_recs: false,
            recs_error: src.recs_error.clone(),
        };

        let locked_count = self.open_tabs.iter().take_while(|t| t.is_locked).count();
        let insert_idx = (idx + 1).max(locked_count).min(self.open_tabs.len());
        self.open_tabs.insert(insert_idx, cloned_tab);
        self.active_tab_idx = Some(insert_idx);
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn reorder_tabs(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let clamped_to = clamp_reorder_destination(&self.open_tabs, from, to, |t| t.is_locked);
        let next_active = reorder_tabs_vec(&mut self.open_tabs, self.active_tab_idx, from, clamped_to);
        self.active_tab_idx = next_active;
        self.scroll_active_tab_into_view();
        self.persist_state();
        cx.notify();
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize, cx: &mut Context<Self>) {
        if keep_idx >= self.open_tabs.len() {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx != keep_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            retain_tab_idx_preserving_locked(&mut self.open_tabs, keep_idx, |t| t.is_locked);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_tabs_to_left(&mut self, pivot_idx: usize, cx: &mut Context<Self>) {
        if pivot_idx >= self.open_tabs.len() || pivot_idx == 0 {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx < pivot_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            close_tabs_to_left_vec(&mut self.open_tabs, self.active_tab_idx, pivot_idx, |t| {
                t.is_locked
            });
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_tabs_to_right(&mut self, pivot_idx: usize, cx: &mut Context<Self>) {
        if pivot_idx >= self.open_tabs.len() {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx > pivot_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx = close_tabs_to_right_preserving_locked(
            &mut self.open_tabs,
            self.active_tab_idx,
            pivot_idx,
            |t| t.is_locked,
        );
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_duplicate_tabs(&mut self, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if !seen.insert(tab.pin.id.clone()) {
                closed.push((idx, tab.clone()));
            }
        }
        if closed.is_empty() {
            return;
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            close_duplicate_tabs_vec(&mut self.open_tabs, self.active_tab_idx, |t| {
                t.pin.id.as_str()
            });
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        let unlocked_closed: Vec<(usize, OpenPinTab)> = self
            .open_tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_locked)
            .map(|(idx, t)| (idx, t.clone()))
            .collect();
        self.record_closed_tabs(unlocked_closed);
        self.open_tabs.retain(|t| t.is_locked);
        self.active_tab_idx = if self.open_tabs.is_empty() {
            None
        } else {
            Some(0)
        };
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn reopen_closed_tab(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.closed_tabs.pop() else {
            return;
        };
        if let Some(existing_idx) = self
            .open_tabs
            .iter()
            .position(|t| t.pin.id == entry.pin.id)
        {
            self.set_active_tab(existing_idx, cx);
            return;
        }
        let tab = self.build_restored_tab(
            SavedTabState {
                pin: entry.pin,
                is_preview: false,
                is_board_pin: entry.is_board_pin,
                is_locked: entry.is_locked,
                zoom: entry.zoom,
                pan_x: entry.pan_x,
                pan_y: entry.pan_y,
            },
            cx,
        );
        let insert_idx = locked_boundary_insert_index(
            &self.open_tabs,
            entry.original_index,
            entry.is_locked,
            |t| t.is_locked,
        );
        self.open_tabs.insert(insert_idx, tab);
        self.set_active_tab(insert_idx, cx);
    }

    pub fn purge_tabs_for_deleted_pin(&mut self, pin_id: &str, cx: &mut Context<Self>) {
        let mut removed = false;
        while let Some(pos) = self.open_tabs.iter().position(|t| t.pin.id == pin_id) {
            self.open_tabs.remove(pos);
            self.active_tab_idx = next_active_tab_after_close(self.open_tabs.len(), pos);
            removed = true;
        }
        self.closed_tabs.retain(|e| e.pin.id != pin_id);
        if removed {
            self.sync_feed_selection_with_active_tab();
            self.scroll_active_tab_into_view();
            self.persist_state();
            self.load_active_tab_if_needed(cx);
            cx.notify();
        }
    }

    pub fn open_pin_in_tab(
        &mut self,
        pin: PinData,
        preview_path: Option<PathBuf>,
        is_board_pin: bool,
        cx: &mut Context<Self>,
    ) {
        self.open_pin_with_mode(pin, preview_path, is_board_pin, TabOpenMode::Preview, cx);
    }

    pub fn open_pin_with_mode(
        &mut self,
        pin: PinData,
        preview_path: Option<PathBuf>,
        is_board_pin: bool,
        mode: TabOpenMode,
        cx: &mut Context<Self>,
    ) {
        let lookup: Vec<TabLookupMeta<'_>> = self
            .open_tabs
            .iter()
            .map(|t| TabLookupMeta {
                pin_id: t.pin.id.as_str(),
                is_preview: t.is_preview,
                is_locked: t.is_locked,
            })
            .collect();
        let decision = resolve_pin_open_decision(&lookup, &pin.id, mode);

        match decision {
            PinTabAction::FocusExisting(pos) => {
                if is_board_pin && !self.open_tabs[pos].is_board_pin {
                    self.open_tabs[pos].is_board_pin = true;
                    if let Some(promoted_preview) =
                        self.cache.promote_image_to_board_pins(&pin.preview_url)
                    {
                        self.open_tabs[pos].preview_path = Some(promoted_preview);
                    }
                    if let Some(promoted_orig) =
                        self.cache.promote_image_to_board_pins(&pin.orig_url)
                    {
                        self.open_tabs[pos].orig_path = Some(promoted_orig);
                    }
                    self.persist_state();
                }
                if mode.should_activate() || self.active_tab_idx.is_none() {
                    self.set_active_tab(pos, cx);
                } else {
                    cx.notify();
                }
                return;
            }
            PinTabAction::PromotePreviewAt(pos) => {
                self.open_tabs[pos].is_preview = false;
                if is_board_pin && !self.open_tabs[pos].is_board_pin {
                    self.open_tabs[pos].is_board_pin = true;
                    if let Some(promoted_preview) =
                        self.cache.promote_image_to_board_pins(&pin.preview_url)
                    {
                        self.open_tabs[pos].preview_path = Some(promoted_preview);
                    }
                    if let Some(promoted_orig) =
                        self.cache.promote_image_to_board_pins(&pin.orig_url)
                    {
                        self.open_tabs[pos].orig_path = Some(promoted_orig);
                    }
                }
                if mode.should_activate() || self.active_tab_idx.is_none() {
                    self.set_active_tab(pos, cx);
                } else {
                    self.persist_state();
                    cx.notify();
                }
                return;
            }
            PinTabAction::ReplacePreviewAt(_) | PinTabAction::AppendNew { .. } => {}
        }

        let action = match decision {
            PinTabAction::ReplacePreviewAt(idx) => OpenTabAction::ReplacePreviewAt(idx),
            PinTabAction::AppendNew { is_preview } => OpenTabAction::AppendNew { is_preview },
            PinTabAction::FocusExisting(_) | PinTabAction::PromotePreviewAt(_) => unreachable!(),
        };

        let orig_bucket = if is_board_pin {
            CacheBucket::BoardPins
        } else {
            CacheBucket::General
        };
        let preview_path = if is_board_pin {
            self.cache
                .promote_image_to_board_pins(&pin.preview_url)
                .or(preview_path)
        } else {
            preview_path
        };
        let cached_orig_path = if !pin.orig_url.trim().is_empty() {
            if is_board_pin {
                self.cache.promote_image_to_board_pins(&pin.orig_url)
            } else {
                self.cache.existing_cached_image(&pin.orig_url)
            }
        } else {
            None
        };
        let reuse_preview_as_orig = cached_orig_path.is_none()
            && should_reuse_preview_as_original(&pin, preview_path.as_ref());
        let initial_orig_path = cached_orig_path.or_else(|| {
            if reuse_preview_as_orig {
                preview_path.clone()
            } else {
                None
            }
        });
        let needs_orig_download = initial_orig_path.is_none();
        let orig_dims = initial_orig_path
            .as_deref()
            .and_then(|p| image::image_dimensions(p).ok())
            .or(pin.orig_size);
        let initial_size = orig_dims.or_else(|| {
            preview_path
                .as_deref()
                .and_then(|p| image::image_dimensions(p).ok())
        });
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });

        let locked_count = self.open_tabs.iter().take_while(|t| t.is_locked).count();
        let should_fetch_recs_now = mode.should_activate() || self.active_tab_idx.is_none();

        let tab_idx = match action {
            OpenTabAction::ReplacePreviewAt(replace_idx) => {
                let new_tab = OpenPinTab {
                    pin: pin.clone(),
                    is_preview: true,
                    is_board_pin,
                    is_locked: false,
                    preview_path,
                    orig_path: initial_orig_path,
                    image_size: initial_size,
                    orig_image_size: orig_dims,
                    is_loading_orig: needs_orig_download,
                    zoom: 1.0,
                    target_zoom: 1.0,
                    pan_x: 0.0,
                    target_pan_x: 0.0,
                    pan_y: 0.0,
                    target_pan_y: 0.0,
                    zoom_anim_last_tick_ms: None,
                    drag_anchor: None,
                    recommendations: Vec::new(),
                    recs_grid_state,
                    recs_scroll_handle: ScrollHandle::new(),
                    rec_bookmark: None,
                    rec_source: PinRecsSource::RelatedPinFeed,
                    is_loading_recs: should_fetch_recs_now,
                    recs_error: None,
                };
                self.open_tabs[replace_idx] = new_tab;
                replace_idx
            }
            OpenTabAction::AppendNew { is_preview } => {
                let new_tab = OpenPinTab {
                    pin: pin.clone(),
                    is_preview,
                    is_board_pin,
                    is_locked: false,
                    preview_path,
                    orig_path: initial_orig_path,
                    image_size: initial_size,
                    orig_image_size: orig_dims,
                    is_loading_orig: needs_orig_download,
                    zoom: 1.0,
                    target_zoom: 1.0,
                    pan_x: 0.0,
                    target_pan_x: 0.0,
                    pan_y: 0.0,
                    target_pan_y: 0.0,
                    zoom_anim_last_tick_ms: None,
                    drag_anchor: None,
                    recommendations: Vec::new(),
                    recs_grid_state,
                    recs_scroll_handle: ScrollHandle::new(),
                    rec_bookmark: None,
                    rec_source: PinRecsSource::RelatedPinFeed,
                    is_loading_recs: should_fetch_recs_now,
                    recs_error: None,
                };
                let insert_pos = self.open_tabs.len().max(locked_count);
                self.open_tabs.insert(insert_pos, new_tab);
                insert_pos
            }
        };
        self.active_tab_idx = next_active_tab_after_open(self.active_tab_idx, tab_idx, mode);
        if mode.should_activate() || self.open_tabs.len() == 1 {
            self.sync_feed_selection_with_active_tab();
            self.scroll_active_tab_into_view();
        }
        self.persist_state();
        cx.notify();

        let Some(client) = self.client.clone() else {
            if let Some(tab) = self.open_tabs.get_mut(tab_idx) {
                tab.is_loading_orig = false;
                tab.is_loading_recs = false;
            }
            return;
        };
        let rt = self.rt.clone();
        let pin_for_recs = pin.clone();
        let pin_id_recs = pin.id.clone();

        if needs_orig_download {
            let client_orig = client.clone();
            let rt_orig = rt.clone();
            let pin_id_orig = pin.id;
            let orig_url = pin.orig_url;

            cx.spawn(async move |this, cx| {
                let orig_res = rt_orig
                    .spawn(async move {
                        let path = client_orig
                            .download_cached_image_in(orig_bucket, &orig_url)
                            .await
                            .ok()?;
                        let dims = image::image_dimensions(&path).ok();
                        Some((path, dims))
                    })
                    .await
                    .unwrap_or(None);

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state
                        .open_tabs
                        .get_mut(tab_idx)
                        .filter(|t| t.pin.id == pin_id_orig)
                    {
                        if let Some((path, dims)) = orig_res {
                            t.orig_path = Some(path);
                            if let Some(dims) = dims {
                                t.image_size = Some(dims);
                                t.orig_image_size = Some(dims);
                            }
                        }
                        t.is_loading_orig = false;
                    } else {
                        for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_orig) {
                            if let Some((ref path, dims)) = orig_res {
                                t.orig_path = Some(path.clone());
                                if let Some(dims) = dims {
                                    t.image_size = Some(dims);
                                    t.orig_image_size = Some(dims);
                                }
                            }
                            t.is_loading_orig = false;
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if should_fetch_recs_now {
            cx.spawn(async move |this, cx| {
                let recs_res = rt
                    .spawn(async move {
                        let (pins, bm, source) = client
                            .pin_recommendations_initial(&pin_for_recs, PIN_RECS_PAGE_SIZE)
                            .await?;
                        let pairs = client.download_pin_previews(pins).await;
                        let items = recs_from_pin_pairs(pairs);
                        Ok::<_, anyhow::Error>((items, bm, source))
                    })
                    .await;

                let _ = this.update(cx, |state, cx| {
                    match recs_res {
                        Ok(Ok((items, bm, source))) => {
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs)
                            {
                                t.is_loading_recs = false;
                                t.recommendations = items.clone();
                                t.rec_bookmark = bm.clone();
                                t.rec_source = source.clone();
                                t.recs_error = None;
                                let areas = build_recs_grid_areas_for_panel_width(
                                    &t.recommendations,
                                    state.recs_panel_width,
                                );
                                t.recs_grid_state.update(cx, |grid, cx| {
                                    grid.set_areas(areas, cx);
                                });
                            }
                        }
                        Ok(Err(e)) => {
                            let msg = e.to_string();
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs)
                            {
                                t.is_loading_recs = false;
                                t.recs_error = Some(msg.clone());
                            }
                        }
                        Err(e) => {
                            let msg = format!("Сбой задачи: {}", e);
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs)
                            {
                                t.is_loading_recs = false;
                                t.recs_error = Some(msg.clone());
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn close_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.open_tabs.len() {
            return;
        }
        let removed = self.open_tabs.remove(idx);
        self.record_closed_tabs([(idx, removed)]);
        self.active_tab_idx = next_active_tab_after_close(self.open_tabs.len(), idx);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_active_tab_by_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        if self.open_tabs.get(idx).is_some_and(|t| t.is_locked) {
            return;
        }
        self.close_tab(idx, cx);
    }
}
