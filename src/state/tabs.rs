use super::PinterestApp;
use crate::models::{OpenPinTab, PinData};
use gpui::Context;
use std::path::PathBuf;

impl PinterestApp {
    pub fn open_pin_in_tab(&mut self, pin: PinData, preview_path: Option<PathBuf>, cx: &mut Context<Self>) {
        if let Some(pos) = self.open_tabs.iter().position(|t| t.pin.id == pin.id) {
            self.active_tab_idx = Some(pos);
            cx.notify();
            return;
        }

        self.open_tabs.push(OpenPinTab {
            pin: pin.clone(),
            preview_path,
            orig_path: None,
            is_loading_orig: true,
            recommendations: Vec::new(),
            rec_bookmark: None,
            is_loading_recs: true,
            repin_status: None,
        });
        self.active_tab_idx = Some(self.open_tabs.len() - 1);
        cx.notify();

        let Some(client) = self.client.clone() else { return };
        let rt = self.rt.clone();
        let pin_id = pin.id.clone();
        let orig_url = pin.orig_url.clone();
        let query = pin.display_title(true);

        cx.spawn(async move |this, cx| {
            let client_orig = client.clone();
            let orig_res = rt
                .spawn(async move { client_orig.download_cached_image(&orig_url).await.ok() })
                .await
                .unwrap_or(None);

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.orig_path = orig_res;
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
                    }
                }
                cx.notify();
            });
        })
            .detach();
    }

    pub fn load_more_tab_recs(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if tab.is_loading_recs {
            return;
        }
        let Some(client) = self.client.clone() else { return };

        tab.is_loading_recs = true;
        let pin_id = tab.pin.id.clone();
        let query = tab.pin.display_title(true);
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
                        t.recommendations.extend(items);
                        t.rec_bookmark = next_bm;
                    }
                }
                cx.notify();
            });
        })
            .detach();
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
