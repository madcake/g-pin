use crate::state::PinterestApp;
use gpui::*;
use gpui::prelude::FluentBuilder;

pub fn render_tab_bar(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);

    div()
        .id("tabs-bar-scroll")
        .flex()
        .items_center()
        .gap_1()
        .p_2()
        .bg(rgb(0xf3f4f6))
        .border_b_1()
        .border_color(rgb(0xdddddd))
        .overflow_x_scroll()
        .track_scroll(&app.tab_bar_scroll)
        .children(app.open_tabs.iter().enumerate().map(|(idx, tab)| {
            let is_active = idx == active_idx;
            let thumb = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
            let short_title: String = tab.pin.display_title(true).chars().take(16).collect();

            div()
                .flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(if is_active { rgb(0xffffff) } else { rgb(0xe5e7eb) })
                .border_1()
                .border_color(if is_active { rgb(0xe60023) } else { rgb(0xd1d5db) })
                .cursor_pointer()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |state, _, _, cx| {
                        state.active_tab_idx = Some(idx);
                        cx.notify();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(move |state, _, _, cx| state.close_tab(idx, cx)),
                )
                .when_some(thumb, |el, path| {
                    el.child(
                        img(path)
                            .w(px(48.0))
                            .h(px(48.0))
                            .rounded_md()
                            .object_fit(ObjectFit::Cover),
                    )
                })
                .child(div().text_xs().font_weight(FontWeight::MEDIUM).child(short_title))
                .child(
                    div()
                        .px_1()
                        .text_xs()
                        .text_color(rgb(0x666666))
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |state, _, _, cx| {
                                cx.stop_propagation();
                                state.close_tab(idx, cx);
                            }),
                        )
                        .child("✕"),
                )
        }))
}
