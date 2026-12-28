use super::{PinterestApp, PIN_RECS_PAGE_SIZE};
use crate::models::{PinData, RecPinEntry};
use crate::ui::recs_grid::build_recs_grid_areas_for_panel_width;
use gpui_kit::{Context, ScrollHandle};
use std::path::PathBuf;

pub fn recs_from_pin_pairs(pairs: Vec<(PinData, Option<PathBuf>)>) -> Vec<RecPinEntry> {
    pairs
        .into_iter()
        .map(|(pin, preview_path)| RecPinEntry::from_pin(pin, preview_path))
        .collect()
}

pub fn append_unique_recommendations(
    recommendations: &mut Vec<RecPinEntry>,
    incoming: Vec<RecPinEntry>,
    source_pin_id: &str,
) {
    for entry in incoming {
        if entry.pin.id != source_pin_id
            && !recommendations
                .iter()
                .any(|existing| existing.pin.id == entry.pin.id)
        {
            recommendations.push(entry);
        }
    }
}

impl PinterestApp {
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
                    let pairs = client.download_pin_previews(pins).await;
                    let items = recs_from_pin_pairs(pairs);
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
                    let pairs = client.download_pin_previews(pins).await;
                    let items = recs_from_pin_pairs(pairs);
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

    pub fn scroll_active_tab_recs_to_top(&mut self, cx: &mut Context<Self>) {
        if let Some(tab) = self.active_tab_idx.and_then(|idx| self.open_tabs.get(idx)) {
            tab.recs_scroll_handle
                .set_offset(gpui_kit::point(gpui_kit::px(0.0), gpui_kit::px(0.0)));
            cx.notify();
        }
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
}
