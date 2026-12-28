use gpui_kit::component::scroll::{Scrollbar, ScrollbarMode};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;

pub const BACK_TO_TOP_SCROLL_THRESHOLD: f32 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollMetrics {
    pub offset_y: f32,
    pub max_offset_y: f32,
    pub progress: f32,
    pub percent: u8,
    pub is_scrollable: bool,
    pub show_back_to_top: bool,
}

pub fn compute_scroll_metrics(offset_y: f32, max_offset_y: f32) -> ScrollMetrics {
    let safe_max = if max_offset_y.is_finite() && max_offset_y > 1.0 {
        max_offset_y
    } else {
        0.0
    };
    let safe_offset = if offset_y.is_finite() && safe_max > 0.0 {
        offset_y.clamp(0.0, safe_max)
    } else {
        0.0
    };
    let is_scrollable = safe_max > 1.0;
    let progress = if is_scrollable {
        (safe_offset / safe_max).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let percent = if is_scrollable {
        (progress * 100.0).round().clamp(0.0, 100.0) as u8
    } else {
        0
    };
    let show_back_to_top = is_scrollable && safe_offset >= BACK_TO_TOP_SCROLL_THRESHOLD;

    ScrollMetrics {
        offset_y: safe_offset,
        max_offset_y: safe_max,
        progress,
        percent,
        is_scrollable,
        show_back_to_top,
    }
}

pub fn scroll_offsets_from_handle<H: gpui_kit::component::scroll::ScrollbarHandle>(
    handle: &H,
) -> (f32, f32) {
    let offset_y = (-f32::from(handle.offset().y)).max(0.0);
    let max_offset_y = (f32::from(handle.content_size().height)
        - f32::from(handle.viewport_bounds().size.height))
    .max(0.0);
    (offset_y, max_offset_y)
}

#[allow(clippy::too_many_arguments)]
pub fn render_scroll_overlay<H, FObs, FTop>(
    scrollbar_id: impl Into<ElementId>,
    top_btn_id: impl Into<ElementId>,
    scroll_handle: &H,
    last_observed: Rc<Cell<(f32, f32)>>,
    back_to_top_tooltip: &'static str,
    on_scroll_change: FObs,
    on_back_to_top: FTop,
    cx: &App,
) -> impl IntoElement
where
    H: gpui_kit::component::scroll::ScrollbarHandle + Clone + 'static,
    FObs: Fn(f32, f32, ScrollMetrics, ScrollMetrics, &mut Window, &mut App) + 'static,
    FTop: Fn(&mut Window, &mut App) + 'static,
{
    let (init_offset_y, init_max_y) = scroll_offsets_from_handle(scroll_handle);
    let rendered_metrics = compute_scroll_metrics(init_offset_y, init_max_y);
    let progress_track_bg = cx.theme().border.opacity(0.35);
    let progress_fill_bg = cx.theme().primary;
    let scrollbar_track_bg = cx.theme().background;
    let scrollbar_border = cx.theme().border;
    let scrollbar_muted = cx.theme().muted_foreground;
    let scrollbar_primary = cx.theme().primary;
    let handle_for_canvas = scroll_handle.clone();

    div()
        .absolute()
        .inset_0()
        .child(
            canvas(
                |_, _, _| (),
                move |bounds, _, window, cx| {
                    let (offset_y, max_offset_y) = scroll_offsets_from_handle(&handle_for_canvas);
                    let live_metrics = compute_scroll_metrics(offset_y, max_offset_y);
                    if live_metrics.is_scrollable {
                        window.paint_quad(fill(bounds, progress_track_bg));
                        let total_w = f32::from(bounds.size.width);
                        let fill_w = (total_w * live_metrics.progress)
                            .max(if live_metrics.offset_y > 0.0 { 2.0 } else { 0.0 })
                            .min(total_w);
                        if fill_w > 0.0 {
                            window.paint_quad(fill(
                                Bounds::new(bounds.origin, size(px(fill_w), bounds.size.height)),
                                progress_fill_bg,
                            ));
                        }
                    }

                    let (prev_off, prev_max) = last_observed.get();
                    if (offset_y - prev_off).abs() > 0.5 || (max_offset_y - prev_max).abs() > 0.5
                    {
                        last_observed.set((offset_y, max_offset_y));
                        on_scroll_change(
                            offset_y,
                            max_offset_y,
                            rendered_metrics,
                            live_metrics,
                            window,
                            cx,
                        );
                    }
                },
            )
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(3.0)),
        )
        .child(
            Scrollbar::vertical(scroll_handle)
                .id(scrollbar_id)
                .viewport_from_layout()
                .mode(ScrollbarMode::Always)
                .styles(move |s| {
                    s.track(|t| {
                        t.width(px(12.0))
                            .bg(scrollbar_track_bg.opacity(0.65))
                            .border_color(scrollbar_border.opacity(0.45))
                    })
                    .track_hover(|t| {
                        t.width(px(12.0))
                            .bg(scrollbar_track_bg.opacity(0.85))
                            .border_color(scrollbar_border.opacity(0.75))
                    })
                    .thumb(|t| {
                        t.width(px(6.0))
                            .inset(px(3.0))
                            .radius(px(999.0))
                            .min_length(px(28.0))
                            .bg(scrollbar_muted.opacity(0.55))
                    })
                    .thumb_hover(|t| {
                        t.width(px(8.0))
                            .inset(px(2.0))
                            .radius(px(999.0))
                            .min_length(px(28.0))
                            .bg(scrollbar_muted.opacity(0.85))
                    })
                    .thumb_active(|t| {
                        t.width(px(8.0))
                            .inset(px(2.0))
                            .radius(px(999.0))
                            .min_length(px(28.0))
                            .bg(scrollbar_primary)
                    })
                }),
        )
        .when(rendered_metrics.show_back_to_top, |el| {
            let pct_label = format!("{}%", rendered_metrics.percent);
            el.child(
                div()
                    .id(top_btn_id)
                    .absolute()
                    .bottom_3()
                    .right_4()
                    .h_flex()
                    .items_center()
                    .gap_1()
                    .px_2p5()
                    .py_1()
                    .rounded_full()
                    .bg(cx.theme().secondary.opacity(0.94))
                    .border_1()
                    .border_color(cx.theme().border)
                    .shadow_sm()
                    .cursor_pointer()
                    .hover(|s| {
                        s.bg(cx.theme().accent)
                            .border_color(cx.theme().primary.opacity(0.6))
                    })
                    .text_xs()
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(cx.theme().foreground)
                    .tooltip(move |window, cx| {
                        Tooltip::new(back_to_top_tooltip).build(window, cx)
                    })
                    .on_click(move |_, window, cx| {
                        cx.stop_propagation();
                        on_back_to_top(window, cx);
                    })
                    .child(Icon::new(IconName::ArrowUp).xsmall())
                    .child(pct_label),
            )
        })
}
