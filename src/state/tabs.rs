use super::PinterestApp;
use crate::cache::CacheBucket;
use crate::models::{OpenPinTab, PinData, PinRecsSource};
use crate::ui::recs_grid::{RECS_GRID_COLS, build_recs_grid_areas_for_panel_width};
use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{AppContext as _, Context, Pixels, Point};
use std::future::Future;
use std::path::{Path, PathBuf};

const BASE_IMAGE_WIDTH: f32 = 460.0;
const VIEWPORT_WIDTH: f32 = 496.0;
const VIEWPORT_HEIGHT: f32 = 540.0;
const PIN_RECS_PAGE_SIZE: usize = 25;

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
        exact.clamp(0.5, 4.0)
    } else {
        (current_zoom + delta).clamp(0.5, 4.0)
    }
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
            let image_size = orig_path
                .as_ref()
                .or(preview_path.as_ref())
                .and_then(|p| image::image_dimensions(p).ok());
            let recs_grid_state = cx.new(|cx| {
                GridLayoutState::new(cx)
                    .cols(RECS_GRID_COLS)
                    .draggable(false)
                    .resizable(false)
            });

            self.open_tabs.push(OpenPinTab {
                pin,
                is_board_pin,
                preview_path,
                orig_path,
                image_size,
                is_loading_orig: false,
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
                drag_anchor: None,
                recommendations: Vec::new(),
                recs_grid_state,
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
                            if dims.is_some() {
                                t.image_size = dims;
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
        if let Some(pos) = self.open_tabs.iter().position(|t| t.pin.id == pin.id) {
            if is_board_pin {
                self.open_tabs[pos].is_board_pin = true;
            }
            self.set_active_tab(pos, cx);
            return;
        }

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
        let initial_size = initial_orig_path
            .as_ref()
            .or(preview_path.as_ref())
            .and_then(|p| image::image_dimensions(p).ok());
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });

        self.open_tabs.push(OpenPinTab {
            pin: pin.clone(),
            is_board_pin,
            preview_path,
            orig_path: initial_orig_path,
            image_size: initial_size,
            is_loading_orig: needs_orig_download,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            drag_anchor: None,
            recommendations: Vec::new(),
            recs_grid_state,
            rec_bookmark: None,
            rec_source: PinRecsSource::RelatedPinFeed,
            is_loading_recs: true,
            recs_error: None,
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
        self.persist_state();
        cx.notify();

        let Some(client) = self.client.clone() else {
            if let Some(tab) = self.open_tabs.last_mut() {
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
                    if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id_orig) {
                        if let Some((path, dims)) = orig_res {
                            t.orig_path = Some(path);
                            if dims.is_some() {
                                t.image_size = dims;
                            }
                        }
                        t.is_loading_orig = false;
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
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        tab.zoom = compute_next_zoom(tab.zoom, delta, reset_to);

        if tab.zoom <= 1.01 {
            tab.pan_x = 0.0;
            tab.pan_y = 0.0;
            tab.drag_anchor = None;
        } else {
            clamp_tab_pan(tab, viewport);
        }
        cx.notify();
    }

    pub fn start_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if tab.zoom > 1.01 {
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
                self.status_text = msg;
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
                        state.status_text = status;
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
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
