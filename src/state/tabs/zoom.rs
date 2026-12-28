use super::PinterestApp;
use crate::models::OpenPinTab;
use gpui_kit::{Context, Pixels, Point};

pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 8.0;
const DEFAULT_FALLBACK_ASPECT: f32 = 1.4;
const ZOOM_LERP_RATE_PER_SEC: f32 = 18.0;
const ZOOM_SETTLE_EPSILON: f32 = 0.002;
const PAN_SETTLE_EPSILON: f32 = 0.5;
const DEFAULT_VIEWPORT_WIDTH: f32 = 620.0;
const DEFAULT_VIEWPORT_HEIGHT: f32 = 540.0;

pub fn compute_next_zoom(current_zoom: f32, delta: f32, reset_to: Option<f32>) -> f32 {
    if let Some(exact) = reset_to {
        exact.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        (current_zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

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

pub fn fit_image_size(
    viewport_width: f32,
    viewport_height: f32,
    image_size: Option<(u32, u32)>,
) -> (f32, f32) {
    let vw = viewport_width.max(1.0);
    let vh = viewport_height.max(1.0);
    let (img_w, img_h) = match image_size {
        Some((w, h)) if w > 0 && h > 0 => (w as f32, h as f32),
        _ => (1000.0, 1000.0 * DEFAULT_FALLBACK_ASPECT),
    };
    let scale = (vw / img_w).min(vh / img_h);
    ((img_w * scale).max(1.0), (img_h * scale).max(1.0))
}

pub fn rendered_image_size(
    zoom: f32,
    viewport_width: f32,
    viewport_height: f32,
    image_size: Option<(u32, u32)>,
) -> (f32, f32) {
    let (fit_w, fit_h) = fit_image_size(viewport_width, viewport_height, image_size);
    (fit_w * zoom, fit_h * zoom)
}

pub fn image_top_left_in_viewport(
    rendered_w: f32,
    rendered_h: f32,
    pan_x: f32,
    pan_y: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32) {
    (
        (viewport_width - rendered_w) * 0.5 + pan_x,
        (viewport_height - rendered_h) * 0.5 + pan_y,
    )
}

pub fn can_pan_image_in_viewport(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
) -> bool {
    let (rw, rh) = rendered_image_size(zoom, viewport_width, viewport_height, image_size);
    rw > viewport_width + 1.0 || rh > viewport_height + 1.0
}

pub fn native_1to1_zoom_for_image(
    orig_image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
    scale_factor: f32,
) -> Option<f32> {
    let (img_w, img_h) = orig_image_size.filter(|&(w, h)| w > 0 && h > 0)?;
    if viewport_width <= 0.0 || viewport_height <= 0.0 {
        return None;
    }
    let (fit_w, _) = fit_image_size(viewport_width, viewport_height, Some((img_w, img_h)));
    let logical_native_w = img_w as f32 / scale_factor.max(1.0);
    Some((logical_native_w / fit_w.max(1.0)).clamp(MIN_ZOOM, MAX_ZOOM))
}

pub fn is_zoom_above_native(
    zoom: f32,
    orig_image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
    scale_factor: f32,
) -> bool {
    let Some((img_w, _)) = orig_image_size.filter(|&(w, h)| w > 0 && h > 0) else {
        return false;
    };
    if viewport_width <= 0.0 || viewport_height <= 0.0 {
        return false;
    }
    let (rw, _) = rendered_image_size(zoom, viewport_width, viewport_height, orig_image_size);
    let logical_native_w = img_w as f32 / scale_factor.max(1.0);
    rw > logical_native_w + 1.0
}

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
) -> (f32, f32) {
    let (old_rw, old_rh) =
        rendered_image_size(old_zoom.max(MIN_ZOOM), viewport_width, viewport_height, image_size);
    let (new_rw, new_rh) =
        rendered_image_size(new_zoom.max(MIN_ZOOM), viewport_width, viewport_height, image_size);
    let (fx, fy) = cursor_local.unwrap_or((viewport_width * 0.5, viewport_height * 0.5));
    let (old_left, old_top) = image_top_left_in_viewport(
        old_rw,
        old_rh,
        pan_x,
        pan_y,
        viewport_width,
        viewport_height,
    );
    let ratio_x = new_rw / old_rw.max(1.0);
    let ratio_y = new_rh / old_rh.max(1.0);
    let next_left = fx - (fx - old_left) * ratio_x;
    let next_top = fy - (fy - old_top) * ratio_y;
    let next_pan_x = next_left - (viewport_width - new_rw) * 0.5;
    let next_pan_y = next_top - (viewport_height - new_rh) * 0.5;

    compute_clamped_pan_in_viewport(
        new_zoom,
        image_size,
        next_pan_x,
        next_pan_y,
        viewport_width,
        viewport_height,
    )
}

pub fn compute_clamped_pan_in_viewport(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    pan_x: f32,
    pan_y: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32) {
    let (rw, rh) = rendered_image_size(zoom, viewport_width, viewport_height, image_size);
    let max_x = ((rw - viewport_width) * 0.5).max(0.0);
    let max_y = ((rh - viewport_height) * 0.5).max(0.0);
    (pan_x.clamp(-max_x, max_x), pan_y.clamp(-max_y, max_y))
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
        DEFAULT_VIEWPORT_WIDTH,
        DEFAULT_VIEWPORT_HEIGHT,
    )
}

impl PinterestApp {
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
        let (vw, vh) = viewport
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let (next_px, next_py) = compute_focal_pan_after_zoom(
            old_target,
            next_target,
            tab.target_pan_x,
            tab.target_pan_y,
            cursor_local,
            tab.image_size,
            vw,
            vh,
        );
        tab.target_pan_x = next_px;
        tab.target_pan_y = next_py;
        if !can_pan_image_in_viewport(next_target, tab.image_size, vw, vh) {
            tab.drag_anchor = None;
        }
        tab.zoom_anim_last_tick_ms = Some(now_millis());

        self.notify_editor_zoom_only(cx);
        self.schedule_debounced_zoom_persist(cx);
    }

    pub fn apply_active_tab_pinch_zoom(
        &mut self,
        delta: f32,
        cursor_local: Option<(f32, f32)>,
        is_gesture_end: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        let factor = (1.0 + delta).clamp(0.5, 2.0);
        if (factor - 1.0).abs() > f32::EPSILON {
            let old_zoom = tab.zoom;
            let next_zoom = (old_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            let (vw, vh) = viewport
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
            let (next_px, next_py) = compute_focal_pan_after_zoom(
                old_zoom,
                next_zoom,
                tab.pan_x,
                tab.pan_y,
                cursor_local,
                tab.image_size,
                vw,
                vh,
            );
            tab.zoom = next_zoom;
            tab.target_zoom = next_zoom;
            tab.pan_x = next_px;
            tab.target_pan_x = next_px;
            tab.pan_y = next_py;
            tab.target_pan_y = next_py;
            tab.zoom_anim_last_tick_ms = None;
            if !can_pan_image_in_viewport(next_zoom, tab.image_size, vw, vh) {
                tab.drag_anchor = None;
            }
            self.notify_editor_zoom_only(cx);
        }

        if is_gesture_end {
            self.persist_state();
        } else {
            self.schedule_debounced_zoom_persist(cx);
        }
    }

    pub fn zoom_active_tab_to_native(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let scale_factor = self.editor_scale_factor.max(1.0);
        let native_zoom = self
            .open_tabs
            .get(idx)
            .and_then(|tab| {
                let dims = tab.orig_image_size.or(tab.pin.orig_size).or(tab.image_size);
                native_1to1_zoom_for_image(dims, vw, vh, scale_factor)
            })
            .unwrap_or(1.0);
        let current_target = self
            .open_tabs
            .get(idx)
            .map(|tab| tab.target_zoom)
            .unwrap_or(1.0);
        let target = if (current_target - native_zoom).abs() < 0.02 {
            1.0
        } else {
            native_zoom
        };
        self.adjust_active_tab_zoom_at(0.0, Some(target), None, false, cx);
    }

    pub fn pan_active_tab_to_image_fraction(
        &mut self,
        frac_x: f32,
        frac_y: f32,
        persist_now: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let (rw, rh) = rendered_image_size(tab.zoom, vw, vh, tab.image_size);
        let raw_pan_x = (0.5 - frac_x.clamp(0.0, 1.0)) * rw;
        let raw_pan_y = (0.5 - frac_y.clamp(0.0, 1.0)) * rh;
        let (clamped_x, clamped_y) = compute_clamped_pan_in_viewport(
            tab.zoom,
            tab.image_size,
            raw_pan_x,
            raw_pan_y,
            vw,
            vh,
        );
        tab.zoom = tab.target_zoom;
        tab.pan_x = clamped_x;
        tab.target_pan_x = clamped_x;
        tab.pan_y = clamped_y;
        tab.target_pan_y = clamped_y;
        tab.zoom_anim_last_tick_ms = None;
        self.notify_editor_zoom_only(cx);
        if persist_now {
            self.persist_state();
        } else {
            self.schedule_debounced_zoom_persist(cx);
        }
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
                self.notify_editor_zoom_only(cx);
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
        clamp_tab_pan(tab, viewport);
        if !still_running {
            tab.zoom_anim_last_tick_ms = None;
        }
        self.notify_editor_zoom_only(cx);
        still_running
    }

    pub fn start_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if can_pan_image_in_viewport(tab.zoom, tab.image_size, vw, vh)
            || can_pan_image_in_viewport(tab.target_zoom, tab.image_size, vw, vh)
        {
            tab.zoom = tab.target_zoom;
            tab.pan_x = tab.target_pan_x;
            tab.pan_y = tab.target_pan_y;
            tab.zoom_anim_last_tick_ms = None;
            clamp_tab_pan(tab, Some((vw, vh)));
            tab.target_pan_x = tab.pan_x;
            tab.target_pan_y = tab.pan_y;
            tab.drag_anchor = Some((f32::from(pos.x) - tab.pan_x, f32::from(pos.y) - tab.pan_y));
            self.notify_editor_zoom_only(cx);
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
            self.notify_editor_zoom_only(cx);
        }
    }

    pub fn end_image_pan(&mut self, cx: &mut Context<Self>) {
        let had_drag = self
            .active_tab_idx
            .and_then(|idx| self.open_tabs.get_mut(idx))
            .is_some_and(|tab| tab.drag_anchor.take().is_some());
        if had_drag {
            self.persist_state();
            self.notify_editor_zoom_only(cx);
        }
    }
}

fn now_millis() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn clamp_tab_pan(tab: &mut OpenPinTab, viewport: Option<(f32, f32)>) {
    let (pan_x, pan_y) = match viewport {
        Some((vw, vh)) if vw > 0.0 && vh > 0.0 => compute_clamped_pan_in_viewport(
            tab.zoom,
            tab.image_size,
            tab.pan_x,
            tab.pan_y,
            vw,
            vh,
        ),
        _ => compute_clamped_pan(tab.zoom, tab.image_size, tab.pan_x, tab.pan_y),
    };
    tab.pan_x = pan_x;
    tab.pan_y = pan_y;
}
