use super::pin_actions::render_pin_actions_and_meta;
use super::recs_grid::render_recs_section;
use super::tab_bar::render_tab_bar;
use super::zoom_viewer::render_zoom_viewer;
use crate::state::PinterestApp;
use gpui_kit::component::*;
use gpui_kit::*;

pub fn render_details_panel(
    app: &PinterestApp,
    window: &mut Window,
    cx: &mut Context<PinterestApp>,
) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);

    div()
        .v_flex()
        .flex_1()
        .min_w(px(340.0))
        .h_full()
        .bg(cx.theme().background)
        .child(render_tab_bar(app, cx))
        .child(if let Some(tab) = app.open_tabs.get(active_idx).cloned() {
            div()
                .id("details-scroll-body")
                .v_flex()
                .flex_1()
                .overflow_y_scroll()
                .p_4()
                .gap_3()
                .child(render_zoom_viewer(&tab, window, cx))
                .child(render_pin_actions_and_meta(app, &tab, cx))
                .child(render_recs_section(&tab, cx))
                .into_any_element()
        } else {
            div()
                .v_flex()
                .flex_1()
                .items_center()
                .justify_center()
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Выберите пин во второй колонке или используйте стрелки ↑ / ↓")
                .into_any_element()
        })
}
