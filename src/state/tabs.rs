use super::PinterestApp;
use crate::models::{OpenPinTab, PinData};
use crate::ui::recs_grid::{RECS_GRID_COLS, build_recs_grid_areas};
use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{AppContext as _, Context, Point, Pixels};
use std::path::PathBuf;

const BASE_IMAGE_WIDTH: f32 = 460.0;
const VIEWPORT_WIDTH: f32 = 496.0;
const VIEWPORT_HEIGHT: f32 = 540.0;

impl PinterestApp {
    pub fn open_pin_in_tab(
        &mut self,
        pin: PinData,
        preview_path: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        if let Some(pos) = self.open_tabs.iter().position(|t| t.pin.id == pin.id) {
            self.active_tab_idx = Some(pos);
            cx.notify();
            return;
        }

        let initial_size = preview_path
            .as_ref()
            .and_then(|p| image::image_dimensions(p).ok());
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });

        self.open_tabs.push(OpenPinTab {
            pin: pin.clone(),
            preview_path,
            orig_path: None,
            image_size: initial_size,
            is_loading_orig: true,
            zoom: 1.0,
            pan_x: 0.0,
            pan_y: 0.0,
            drag_anchor: None,
            recommendations: Vec::new(),
            recs_grid_state,
            rec_bookmark: None,
            is_loading_recs: true,
            repin_status: None,
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
        cx.notify();

        let Some(client) = self.client.clone() else {
            return;
        };
        let rt = self.rt.clone();
        let pin_id = pin.id.clone();
        let orig_url = pin.orig_url.clone();
        let query = pin.display_title(true);

        cx.spawn(async move |this, cx| {
            let client_orig = client.clone();
            let orig_res = rt
                .spawn(async move {
                    let path = client_orig.download_cached_image(&orig_url).await.ok()?;
                    let dims = image::image_dimensions(&path).ok();
                    Some((path, dims))
                })
                .await
                .unwrap_or(None);

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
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

            let pin_id_recs = pin_id.clone();
            let recs_res = rt
                .spawn(async move {
                    let (pins, bm) = client.search_pins(&query, None).await?;
                    let mut items = Vec::new();
                    for p in pins.into_iter().filter(|p| p.id != pin_id_recs).take(12) {
                        let path = client.download_cached_image(&p.preview_url).await.ok();
                        items.push((p, path));
                    }
                    Ok::<_, anyhow::Error>((items, bm))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.is_loading_recs = false;
                    if let Ok(Ok((items, bm))) = recs_res {
                        t.recommendations = items;
                        t.rec_bookmark = bm;
                        let areas = build_recs_grid_areas(&t.recommendations);
                        t.recs_grid_state.update(cx, |grid, cx| {
                            grid.set_areas(areas, cx);
                        });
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
        if tab.is_loading_recs {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        tab.is_loading_recs = true;
        let pin_id = tab.pin.id.clone();
        let query = tab.pin.board.clone();
        let bm = tab.rec_bookmark.clone();
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let res = rt
                .spawn(async move {
                    let (pins, next_bm) = client.search_pins(&query, bm).await?;
                    let mut items = Vec::new();
                    for p in pins.into_iter().take(12) {
                        let path = client.download_cached_image(&p.preview_url).await.ok();
                        items.push((p, path));
                    }
                    Ok::<_, anyhow::Error>((items, next_bm))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.is_loading_recs = false;
                    if let Ok(Ok((items, next_bm))) = res {
                        for (p, path) in items {
                            if p.id != pin_id
                                && !t
                                    .recommendations
                                    .iter()
                                    .any(|(existing, _)| existing.id == p.id)
                            {
                                t.recommendations.push((p, path));
                            }
                        }
                        t.rec_bookmark = next_bm;
                        let areas = build_recs_grid_areas(&t.recommendations);
                        t.recs_grid_state.update(cx, |grid, cx| {
                            grid.set_areas(areas, cx);
                        });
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
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        if let Some(exact) = reset_to {
            tab.zoom = exact.clamp(0.5, 4.0);
        } else {
            tab.zoom = (tab.zoom + delta).clamp(0.5, 4.0);
        }

        if tab.zoom <= 1.01 {
            tab.pan_x = 0.0;
            tab.pan_y = 0.0;
            tab.drag_anchor = None;
        } else {
            clamp_tab_pan(tab);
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
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if let Some((anchor_x, anchor_y)) = tab.drag_anchor {
            tab.pan_x = f32::from(pos.x) - anchor_x;
            tab.pan_y = f32::from(pos.y) - anchor_y;
            clamp_tab_pan(tab);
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
        self.active_tab_idx = if self.open_tabs.is_empty() {
            None
        } else {
            Some(idx.min(self.open_tabs.len() - 1))
        };
        cx.notify();
    }
}

fn clamp_tab_pan(tab: &mut OpenPinTab) {
    let rendered_w = BASE_IMAGE_WIDTH * tab.zoom;
    let rendered_h = match tab.image_size {
        Some((w, h)) if w > 0 => rendered_w * (h as f32 / w as f32),
        _ => rendered_w * 1.4,
    };

    let min_x = (VIEWPORT_WIDTH - rendered_w).min(0.0);
    let min_y = (VIEWPORT_HEIGHT - rendered_h).min(0.0);

    tab.pan_x = tab.pan_x.clamp(min_x, 0.0);
    tab.pan_y = tab.pan_y.clamp(min_y, 0.0);
}
