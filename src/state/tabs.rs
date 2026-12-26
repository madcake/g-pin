use super::PinterestApp;
use crate::cache::CacheBucket;
use crate::models::{OpenPinTab, PinData, PinRecsSource};
use crate::ui::recs_grid::{RECS_GRID_COLS, build_recs_grid_areas_for_panel_width};
use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{AppContext as _, Context, Pixels, Point, ScrollHandle};
use std::future::Future;
use std::path::{Path, PathBuf};

const BASE_IMAGE_WIDTH: f32 = 460.0;
const VIEWPORT_WIDTH: f32 = 496.0;
const VIEWPORT_HEIGHT: f32 = 540.0;
const PIN_RECS_PAGE_SIZE: usize = 25;
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 4.0;
const ZOOM_LERP_RATE_PER_SEC: f32 = 18.0;
const ZOOM_SETTLE_EPSILON: f32 = 0.002;
const PAN_SETTLE_EPSILON: f32 = 0.5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavePinOutcome {
    Saved(PathBuf),
    Cancelled,
    MissingSource,
}

pub fn default_pin_save_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    if let Some(home) = home {
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn suggested_pin_filename(pin_id: &str, src: &Path) -> String {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif"))
        .unwrap_or_else(|| "jpg".to_string());
    let safe_id: String = pin_id
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let base = if safe_id.is_empty() {
        "image"
    } else {
        safe_id.as_str()
    };
    format!("pin_{}.{}", base, ext)
}

pub fn prepare_pin_save_prompt_args_with_dir(
    pin_id: &str,
    src: &Path,
    last_save_dir: Option<&Path>,
) -> (PathBuf, String) {
    let dir = last_save_dir
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .unwrap_or_else(default_pin_save_dir);
    (dir, suggested_pin_filename(pin_id, src))
}

pub fn prepare_pin_save_prompt_args(pin_id: &str, src: &Path) -> (PathBuf, String) {
    prepare_pin_save_prompt_args_with_dir(pin_id, src, None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabOpenMode {
    /// Одиночный клик / навигация: обновляет текущий preview-таб (не плодит вкладки)
    Preview,
    /// Двойной щелчок по пину: создаёт новую закреплённую вкладку и переключается на неё
    NewPinnedTab,
    /// СКМ или CMD+ЛКМ (Ctrl+ЛКМ на Linux/Windows): создаёт новую закреплённую вкладку в фоне, без переключения
    NewPinnedTabBackground,
}

impl TabOpenMode {
    pub fn should_activate(self) -> bool {
        !matches!(self, TabOpenMode::NewPinnedTabBackground)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenTabAction {
    /// Заменить содержимое существующего preview-таба по индексу
    ReplacePreviewAt(usize),
    /// Создать новую вкладку в конце списка
    AppendNew { is_preview: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabMetaState {
    pub is_preview: bool,
}

pub fn tab_open_mode_for_click(click_count: usize, platform_modifier: bool) -> TabOpenMode {
    if platform_modifier {
        TabOpenMode::NewPinnedTabBackground
    } else if click_count >= 2 {
        TabOpenMode::NewPinnedTab
    } else {
        TabOpenMode::Preview
    }
}

pub fn tab_open_mode_for_click_count(click_count: usize) -> TabOpenMode {
    tab_open_mode_for_click(click_count, false)
}

pub fn tab_open_mode_for_mouse_down(event: &gpui_kit::MouseDownEvent) -> Option<TabOpenMode> {
    match event.button {
        gpui_kit::MouseButton::Middle => Some(TabOpenMode::NewPinnedTabBackground),
        gpui_kit::MouseButton::Left => {
            let new_tab_modifier = event.modifiers.platform
                || (cfg!(not(target_os = "macos")) && event.modifiers.control);
            Some(tab_open_mode_for_click(event.click_count, new_tab_modifier))
        }
        _ => None,
    }
}

/// Определяет, куда должен быть открыт пин:
/// - При `Preview`: если уже есть открытый закреплённый таб с таким же пином, он активируется;
///   иначе, если есть текущий `preview`-таб, заменяет его; иначе создаёт новый `preview`-таб.
/// - При `NewPinnedTab` (двойной щелчок по пину) / `NewPinnedTabBackground` (СКМ или CMD+ЛКМ):
///   всегда создаёт новую закреплённую вкладку.
pub fn resolve_tab_open_action(
    tabs: &[TabMetaState],
    mode: TabOpenMode,
) -> OpenTabAction {
    match mode {
        TabOpenMode::NewPinnedTab | TabOpenMode::NewPinnedTabBackground => {
            OpenTabAction::AppendNew { is_preview: false }
        }
        TabOpenMode::Preview => {
            if let Some(preview_idx) = tabs.iter().position(|t| t.is_preview) {
                OpenTabAction::ReplacePreviewAt(preview_idx)
            } else {
                OpenTabAction::AppendNew { is_preview: true }
            }
        }
    }
}

/// Вычисляет новый `active_tab_idx` после открытия вкладки по индексу `opened_idx`.
pub fn next_active_tab_after_open(
    current_active_idx: Option<usize>,
    opened_idx: usize,
    mode: TabOpenMode,
) -> Option<usize> {
    if mode.should_activate() || current_active_idx.is_none() {
        Some(opened_idx)
    } else {
        current_active_idx
    }
}

/// Чистая модель списка вкладок (без GPUI `Entity`), применяющая те же правила,
/// что и `PinterestApp::open_pin_with_mode` / `duplicate_tab` / `pin_tab` / `reorder_tabs`.
pub fn apply_open_pin_preview_or_new<T>(
    tabs: &mut Vec<(String, bool, T)>,
    active_idx: Option<usize>,
    pin_id: &str,
    mode: TabOpenMode,
    make_item: impl FnOnce(bool) -> T,
) -> Option<usize> {
    if mode == TabOpenMode::Preview {
        if let Some(pos) = tabs
            .iter()
            .position(|(id, is_preview, _)| !*is_preview && id == pin_id)
        {
            return Some(pos);
        }
    }
    let metas: Vec<TabMetaState> = tabs
        .iter()
        .map(|(_, is_preview, _)| TabMetaState {
            is_preview: *is_preview,
        })
        .collect();
    match resolve_tab_open_action(&metas, mode) {
        OpenTabAction::ReplacePreviewAt(idx) => {
            tabs[idx] = (pin_id.to_string(), true, make_item(true));
            next_active_tab_after_open(active_idx, idx, mode)
        }
        OpenTabAction::AppendNew { is_preview } => {
            tabs.push((pin_id.to_string(), is_preview, make_item(is_preview)));
            let opened_idx = tabs.len() - 1;
            next_active_tab_after_open(active_idx, opened_idx, mode)
        }
    }
}

/// Перемещает элемент с позиции `from` в позицию `to` и возвращает новый активный индекс.
pub fn reorder_tabs_vec<T>(items: &mut Vec<T>, active_idx: Option<usize>, from: usize, to: usize) -> Option<usize> {
    if from >= items.len() || to >= items.len() || from == to {
        return active_idx;
    }
    let moved = items.remove(from);
    items.insert(to, moved);

    active_idx.map(|cur| {
        if cur == from {
            to
        } else if from < cur && cur <= to {
            cur - 1
        } else if to <= cur && cur < from {
            cur + 1
        } else {
            cur
        }
    })
}

/// Возвращает новый активный индекс после закрытия всех вкладок, кроме `keep_idx`.
pub fn retain_only_tab_idx<T>(items: &mut Vec<T>, keep_idx: usize) -> Option<usize> {
    if keep_idx >= items.len() {
        return None;
    }
    let kept = items.remove(keep_idx);
    items.clear();
    items.push(kept);
    Some(0)
}

/// Возвращает новый активный индекс после закрытия всех вкладок справа от `pivot_idx`.
pub fn close_tabs_to_right_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pivot_idx: usize,
) -> Option<usize> {
    if items.is_empty() || pivot_idx >= items.len() {
        return active_idx;
    }
    items.truncate(pivot_idx + 1);
    active_idx.map(|cur| cur.min(items.len() - 1))
}

pub fn resolve_active_tab_index(open_tabs: &[OpenPinTab], active_pin_id: Option<&str>) -> Option<usize> {
    if open_tabs.is_empty() {
        return None;
    }
    if let Some(pin_id) = active_pin_id {
        if let Some(idx) = open_tabs.iter().position(|t| t.pin.id == pin_id) {
            return Some(idx);
        }
    }
    Some(0)
}

pub async fn execute_pin_save<F>(
    src: Option<PathBuf>,
    prompt_future: F,
    rt: tokio::runtime::Handle,
) -> anyhow::Result<SavePinOutcome>
where
    F: Future<Output = anyhow::Result<Option<PathBuf>>>,
{
    let Some(src_path) = src else {
        return Ok(SavePinOutcome::MissingSource);
    };
    let Some(dest_path) = prompt_future.await? else {
        return Ok(SavePinOutcome::Cancelled);
    };
    let dest_for_copy = dest_path.clone();
    rt.spawn(async move {
        tokio::fs::copy(&src_path, &dest_for_copy).await?;
        Ok::<_, anyhow::Error>(())
    })
    .await??;

    Ok(SavePinOutcome::Saved(dest_path))
}

pub fn pin_save_status_message(result: &anyhow::Result<SavePinOutcome>) -> Option<String> {
    match result {
        Ok(SavePinOutcome::Saved(dest)) => {
            let name = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("файл");
            Some(format!("Сохранено: {}", name))
        }
        Ok(SavePinOutcome::Cancelled) => None,
        Ok(SavePinOutcome::MissingSource) => Some("Изображение ещё не загружено".to_string()),
        Err(e) => Some(format!("Ошибка сохранения: {}", e)),
    }
}

pub fn compute_next_zoom(current_zoom: f32, delta: f32, reset_to: Option<f32>) -> f32 {
    if let Some(exact) = reset_to {
        exact.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        (current_zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

/// Плавно интерполирует `zoom`, `pan_x` и `pan_y` к целевым значениям на основе `dt_secs`
/// по экспоненциальному затуханию (`1 - e^(-rate * dt)`), независимому от частоты кадров.
/// Возвращает `true`, если анимация ещё продолжается и нужен следующий кадр.
pub fn step_smooth_zoom(
    zoom: &mut f32,
    target_zoom: f32,
    pan_x: &mut f32,
    target_pan_x: f32,
    pan_y: &mut f32,
    target_pan_y: f32,
    dt_secs: f32,
) -> bool {
    let dt = dt_secs.clamp(0.0, 0.05);
    let alpha = if dt <= 0.0 {
        0.0
    } else {
        1.0 - (-ZOOM_LERP_RATE_PER_SEC * dt).exp()
    };

    *zoom += (target_zoom - *zoom) * alpha;
    *pan_x += (target_pan_x - *pan_x) * alpha;
    *pan_y += (target_pan_y - *pan_y) * alpha;

    let zoom_done = (target_zoom - *zoom).abs() < ZOOM_SETTLE_EPSILON;
    let pan_done = (target_pan_x - *pan_x).abs() < PAN_SETTLE_EPSILON
        && (target_pan_y - *pan_y).abs() < PAN_SETTLE_EPSILON;

    if zoom_done && pan_done {
        *zoom = target_zoom;
        *pan_x = target_pan_x;
        *pan_y = target_pan_y;
        false
    } else {
        true
    }
}

/// Вычисляет целевые `(pan_x, pan_y)` при смене масштаба `old_zoom -> new_zoom`,
/// удерживая точку под курсором (в локальных координатах viewport) на том же месте изображения.
#[allow(clippy::too_many_arguments)]
pub fn compute_focal_pan_after_zoom(
    old_zoom: f32,
    new_zoom: f32,
    pan_x: f32,
    pan_y: f32,
    cursor_local: Option<(f32, f32)>,
    image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
    base_image_width: f32,
) -> (f32, f32) {
    if new_zoom <= 1.01 {
        return (0.0, 0.0);
    }

    let safe_old = old_zoom.max(MIN_ZOOM);
    let ratio = new_zoom / safe_old;

    let aspect = match image_size {
        Some((w, h)) if w > 0 => h as f32 / w as f32,
        _ => 1.4,
    };

    // Если переходим из fit-режима (old_zoom <= 1.01), ориентируемся от центра вьюпорта или курсора
    let (fx, fy) = cursor_local.unwrap_or((viewport_width * 0.5, viewport_height * 0.5));
    let (start_pan_x, start_pan_y) = if old_zoom <= 1.01 {
        let fit_w = base_image_width;
        let fit_h = fit_w * aspect;
        let centered_x = ((viewport_width - fit_w) * 0.5).min(0.0);
        let centered_y = ((viewport_height - fit_h) * 0.5).min(0.0);
        (centered_x, centered_y)
    } else {
        (pan_x, pan_y)
    };

    let next_pan_x = fx - (fx - start_pan_x) * ratio;
    let next_pan_y = fy - (fy - start_pan_y) * ratio;

    compute_clamped_pan_in_viewport(
        new_zoom,
        image_size,
        next_pan_x,
        next_pan_y,
        viewport_width,
        viewport_height,
        base_image_width,
    )
}

pub fn compute_clamped_pan_in_viewport(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    pan_x: f32,
    pan_y: f32,
    viewport_width: f32,
    viewport_height: f32,
    base_image_width: f32,
) -> (f32, f32) {
    if zoom <= 1.01 {
        return (0.0, 0.0);
    }
    let rendered_w = base_image_width * zoom;
    let rendered_h = match image_size {
        Some((w, h)) if w > 0 => rendered_w * (h as f32 / w as f32),
        _ => rendered_w * 1.4,
    };

    let min_x = (viewport_width - rendered_w).min(0.0);
    let min_y = (viewport_height - rendered_h).min(0.0);

    (pan_x.clamp(min_x, 0.0), pan_y.clamp(min_y, 0.0))
}

pub fn compute_clamped_pan(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    pan_x: f32,
    pan_y: f32,
) -> (f32, f32) {
    compute_clamped_pan_in_viewport(
        zoom,
        image_size,
        pan_x,
        pan_y,
        VIEWPORT_WIDTH,
        VIEWPORT_HEIGHT,
        BASE_IMAGE_WIDTH,
    )
}

pub fn next_active_tab_after_close(tab_count_after_remove: usize, closed_idx: usize) -> Option<usize> {
    if tab_count_after_remove == 0 {
        None
    } else {
        Some(closed_idx.min(tab_count_after_remove - 1))
    }
}

pub fn append_unique_recommendations(
    recommendations: &mut Vec<(PinData, Option<PathBuf>)>,
    incoming: Vec<(PinData, Option<PathBuf>)>,
    source_pin_id: &str,
) {
    for (p, path) in incoming {
        if p.id != source_pin_id
            && !recommendations
                .iter()
                .any(|(existing, _)| existing.id == p.id)
        {
            recommendations.push((p, path));
        }
    }
}

pub fn should_reuse_preview_as_original(pin: &PinData, preview_path: Option<&PathBuf>) -> bool {
    preview_path.is_some() && (pin.orig_url.trim().is_empty() || pin.orig_url == pin.preview_url)
}

impl PinterestApp {
    pub fn restore_open_pins(
        &mut self,
        pins: Vec<PinData>,
        active_pin_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.open_tabs.clear();
        for pin in pins {
            if self.open_tabs.iter().any(|t| t.pin.id == pin.id) {
                continue;
            }
            let is_board_pin = self.cache.is_board_pin_cached(&pin);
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

            self.open_tabs.push(OpenPinTab {
                pin,
                is_preview: false,
                is_board_pin,
                preview_path,
                orig_path,
                image_size,
                orig_image_size: orig_dims,
                is_loading_orig: false,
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
                is_loading_recs: false,
                recs_error: None,
            });
        }
        self.active_tab_idx = resolve_active_tab_index(&self.open_tabs, active_pin_id);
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
                        let items = client.download_pin_previews(pins).await;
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
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn pin_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.open_tabs.get_mut(idx) {
            if tab.is_preview {
                tab.is_preview = false;
                cx.notify();
            }
        }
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

        let insert_idx = (idx + 1).min(self.open_tabs.len());
        self.open_tabs.insert(insert_idx, cloned_tab);
        self.active_tab_idx = Some(insert_idx);
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn reorder_tabs(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let next_active = reorder_tabs_vec(&mut self.open_tabs, self.active_tab_idx, from, to);
        self.active_tab_idx = next_active;
        self.persist_state();
        cx.notify();
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize, cx: &mut Context<Self>) {
        if keep_idx >= self.open_tabs.len() {
            return;
        }
        self.active_tab_idx = retain_only_tab_idx(&mut self.open_tabs, keep_idx);
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_tabs_to_right(&mut self, pivot_idx: usize, cx: &mut Context<Self>) {
        if pivot_idx >= self.open_tabs.len() {
            return;
        }
        self.active_tab_idx = close_tabs_to_right_vec(&mut self.open_tabs, self.active_tab_idx, pivot_idx);
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        self.open_tabs.clear();
        self.active_tab_idx = None;
        self.persist_state();
        cx.notify();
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
        if mode == TabOpenMode::Preview {
            // Если закреплённый таб с таким же пином уже открыт — переключаемся на него,
            // не затирая отдельный preview-таб.
            if let Some(pos) = self
                .open_tabs
                .iter()
                .position(|t| !t.is_preview && t.pin.id == pin.id)
            {
                if is_board_pin {
                    self.open_tabs[pos].is_board_pin = true;
                }
                self.set_active_tab(pos, cx);
                return;
            }
        }

        let metas: Vec<TabMetaState> = self
            .open_tabs
            .iter()
            .map(|t| TabMetaState {
                is_preview: t.is_preview,
            })
            .collect();
        let action = resolve_tab_open_action(&metas, mode);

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

        let tab_idx = match action {
            OpenTabAction::ReplacePreviewAt(replace_idx) => {
                let new_tab = OpenPinTab {
                    pin: pin.clone(),
                    is_preview: true,
                    is_board_pin,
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
                    is_loading_recs: true,
                    recs_error: None,
                };
                self.open_tabs[replace_idx] = new_tab;
                replace_idx
            }
            OpenTabAction::AppendNew { is_preview } => {
                self.open_tabs.push(OpenPinTab {
                    pin: pin.clone(),
                    is_preview,
                    is_board_pin,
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
                    is_loading_recs: true,
                    recs_error: None,
                });
                self.open_tabs.len() - 1
            }
        };
        self.active_tab_idx = next_active_tab_after_open(self.active_tab_idx, tab_idx, mode);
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
                    if let Some(t) = state.open_tabs.get_mut(tab_idx).filter(|t| t.pin.id == pin_id_orig) {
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

        cx.spawn(async move |this, cx| {
            let recs_res = rt
                .spawn(async move {
                    let (pins, bm, source) = client
                        .pin_recommendations_initial(&pin_for_recs, PIN_RECS_PAGE_SIZE)
                        .await?;
                    let items = client.download_pin_previews(pins).await;
                    Ok::<_, anyhow::Error>((items, bm, source))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                match recs_res {
                    Ok(Ok((items, bm, source))) => {
                        for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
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
                        for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
                            t.is_loading_recs = false;
                            t.recs_error = Some(msg.clone());
                        }
                    }
                    Err(e) => {
                        let msg = format!("Сбой задачи: {}", e);
                        for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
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

    pub fn refresh_active_tab_recs(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if tab.is_loading_recs {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        tab.is_loading_recs = true;
        tab.recs_error = None;
        tab.recommendations.clear();
        tab.rec_bookmark = None;
        tab.recs_scroll_handle = ScrollHandle::new();
        tab.recs_grid_state.update(cx, |grid, cx| {
            grid.set_areas(Vec::new(), cx);
        });
        let pin = tab.pin.clone();
        let pin_id = pin.id.clone();
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let recs_res = rt
                .spawn(async move {
                    let (pins, bm, source) = client
                        .pin_recommendations_initial(&pin, PIN_RECS_PAGE_SIZE)
                        .await?;
                    let items = client.download_pin_previews(pins).await;
                    Ok::<_, anyhow::Error>((items, bm, source))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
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

    pub fn load_more_tab_recs(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if tab.is_loading_recs || tab.rec_bookmark.is_none() {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        tab.is_loading_recs = true;
        tab.recs_error = None;
        let pin_id = tab.pin.id.clone();
        let source = tab.rec_source.clone();
        let bm = tab.rec_bookmark.clone();
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let pin_id_req = pin_id.clone();
            let res = rt
                .spawn(async move {
                    let (pins, next_bm) = client
                        .pin_recommendations_page(&pin_id_req, &source, PIN_RECS_PAGE_SIZE, bm)
                        .await?;
                    let items = client.download_pin_previews(pins).await;
                    Ok::<_, anyhow::Error>((items, next_bm))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.is_loading_recs = false;
                    match res {
                        Ok(Ok((items, next_bm))) => {
                            append_unique_recommendations(&mut t.recommendations, items, &pin_id);
                            t.rec_bookmark = next_bm;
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

    pub fn adjust_active_tab_zoom(
        &mut self,
        delta: f32,
        reset_to: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        self.adjust_active_tab_zoom_at(delta, reset_to, None, false, cx);
    }

    pub fn adjust_active_tab_zoom_at(
        &mut self,
        delta: f32,
        reset_to: Option<f32>,
        cursor_local: Option<(f32, f32)>,
        proportional_scroll: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        let old_target = tab.target_zoom;
        let next_target = if let Some(exact) = reset_to {
            exact.clamp(MIN_ZOOM, MAX_ZOOM)
        } else if proportional_scroll {
            (old_target * (1.0 + delta)).clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            compute_next_zoom(old_target, delta, None)
        };

        tab.target_zoom = next_target;

        if next_target <= 1.01 {
            tab.target_pan_x = 0.0;
            tab.target_pan_y = 0.0;
            tab.drag_anchor = None;
        } else {
            let (vw, vh) = viewport
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .unwrap_or((VIEWPORT_WIDTH, VIEWPORT_HEIGHT));
            let base_w = crate::ui::dock_panels::editor_base_image_width(Some(vw));
            let (next_px, next_py) = compute_focal_pan_after_zoom(
                old_target,
                next_target,
                tab.target_pan_x,
                tab.target_pan_y,
                cursor_local,
                tab.image_size,
                vw,
                vh,
                base_w,
            );
            tab.target_pan_x = next_px;
            tab.target_pan_y = next_py;
        }

        tab.zoom_anim_last_tick_ms = Some(now_millis());
        cx.notify();
    }

    pub fn advance_active_tab_zoom_animation(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(idx) = self.active_tab_idx else {
            return false;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return false;
        };

        let is_animating = (tab.target_zoom - tab.zoom).abs() >= ZOOM_SETTLE_EPSILON
            || (tab.target_pan_x - tab.pan_x).abs() >= PAN_SETTLE_EPSILON
            || (tab.target_pan_y - tab.pan_y).abs() >= PAN_SETTLE_EPSILON;
        if !is_animating {
            let changed = (tab.zoom - tab.target_zoom).abs() > f32::EPSILON
                || (tab.pan_x - tab.target_pan_x).abs() > f32::EPSILON
                || (tab.pan_y - tab.target_pan_y).abs() > f32::EPSILON
                || tab.zoom_anim_last_tick_ms.is_some();
            tab.zoom = tab.target_zoom;
            tab.pan_x = tab.target_pan_x;
            tab.pan_y = tab.target_pan_y;
            tab.zoom_anim_last_tick_ms = None;
            if changed {
                cx.notify();
            }
            return false;
        }

        let now = now_millis();
        let prev = tab.zoom_anim_last_tick_ms.replace(now).unwrap_or(now);
        let dt_secs = (now.saturating_sub(prev) as f32 / 1000.0).max(1.0 / 120.0);

        let still_running = step_smooth_zoom(
            &mut tab.zoom,
            tab.target_zoom,
            &mut tab.pan_x,
            tab.target_pan_x,
            &mut tab.pan_y,
            tab.target_pan_y,
            dt_secs,
        );
        if tab.zoom > 1.01 {
            clamp_tab_pan(tab, viewport);
        }
        if !still_running {
            tab.zoom_anim_last_tick_ms = None;
        }
        cx.notify();
        still_running
    }

    pub fn start_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if tab.zoom > 1.01 || tab.target_zoom > 1.01 {
            tab.zoom = tab.target_zoom;
            tab.pan_x = tab.target_pan_x;
            tab.pan_y = tab.target_pan_y;
            tab.zoom_anim_last_tick_ms = None;
            tab.drag_anchor = Some((f32::from(pos.x) - tab.pan_x, f32::from(pos.y) - tab.pan_y));
            cx.notify();
        }
    }

    pub fn update_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if let Some((anchor_x, anchor_y)) = tab.drag_anchor {
            tab.pan_x = f32::from(pos.x) - anchor_x;
            tab.pan_y = f32::from(pos.y) - anchor_y;
            clamp_tab_pan(tab, viewport);
            tab.target_pan_x = tab.pan_x;
            tab.target_pan_y = tab.pan_y;
            cx.notify();
        }
    }

    pub fn end_image_pan(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if tab.drag_anchor.is_some() {
            tab.drag_anchor = None;
            cx.notify();
        }
    }

    pub fn close_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.open_tabs.len() {
            return;
        }
        self.open_tabs.remove(idx);
        self.active_tab_idx = next_active_tab_after_close(self.open_tabs.len(), idx);
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn update_recs_panel_width(&mut self, measured_width: f32, cx: &mut Context<Self>) {
        if measured_width <= 120.0 || (self.recs_panel_width - measured_width).abs() <= 4.0 {
            return;
        }
        self.recs_panel_width = measured_width;
        for tab in &self.open_tabs {
            if !tab.recommendations.is_empty() {
                let areas = build_recs_grid_areas_for_panel_width(
                    &tab.recommendations,
                    measured_width,
                );
                tab.recs_grid_state.update(cx, |grid, cx| {
                    grid.set_areas(areas, cx);
                });
            }
        }
        cx.notify();
    }

    pub fn save_pin_original(
        &mut self,
        pin_id: String,
        src: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(src_path) = src else {
            if let Some(msg) = pin_save_status_message(&Ok(SavePinOutcome::MissingSource)) {
                self.set_error_status(msg);
                cx.notify();
            }
            return;
        };

        let (dir, suggested_name) =
            prepare_pin_save_prompt_args_with_dir(&pin_id, &src_path, self.last_save_dir.as_deref());
        let prompt_rx = cx.prompt_for_new_path(&dir, Some(&suggested_name));
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let res = execute_pin_save(
                Some(src_path),
                async move {
                    prompt_rx
                        .await
                        .map_err(|_| anyhow::anyhow!("Диалог сохранения был прерван"))?
                },
                rt,
            )
            .await;

            let saved_dir = match &res {
                Ok(SavePinOutcome::Saved(dest)) => dest.parent().map(Path::to_path_buf),
                _ => None,
            };
            let is_save_err = res.is_err();
            let msg = pin_save_status_message(&res);

            if saved_dir.is_some() || msg.is_some() {
                let _ = this.update(cx, |state, cx| {
                    if let Some(parent_dir) = saved_dir {
                        if parent_dir.is_dir() {
                            state.last_save_dir = Some(parent_dir);
                            state.persist_state();
                        }
                    }
                    if let Some(status) = msg {
                        if is_save_err {
                            state.set_error_status(status);
                        } else {
                            state.set_status(status);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}

fn now_millis() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn clamp_tab_pan(tab: &mut OpenPinTab, viewport: Option<(f32, f32)>) {
    let (pan_x, pan_y) = match viewport {
        Some((vw, vh)) if vw > 0.0 && vh > 0.0 => {
            let base_w = (vw * 0.92).max(BASE_IMAGE_WIDTH);
            compute_clamped_pan_in_viewport(
                tab.zoom,
                tab.image_size,
                tab.pan_x,
                tab.pan_y,
                vw,
                vh,
                base_w,
            )
        }
        _ => compute_clamped_pan(tab.zoom, tab.image_size, tab.pan_x, tab.pan_y),
    };
    tab.pan_x = pan_x;
    tab.pan_y = pan_y;
}
