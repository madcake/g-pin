use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_tab_bar(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);

    div()
        .id("open-pins-tabs-scroll")
        .h_flex()
        .w_full()
        .gap_1()
        .p_2()
        .bg(cx.theme().secondary)
        .border_b_1()
        .border_color(cx.theme().border)
        .overflow_x_scroll()
        .track_scroll(&app.tab_bar_scroll)
        .children(app.open_tabs.iter().enumerate().map(|(idx, tab)| {
            let is_active = idx == active_idx;
            let thumb = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
            let short_title: String = tab.pin.display_title(true).chars().take(16).collect();

            div()
                .h_flex()
                .items_center()
                .gap_2()
                .px_2()
                .py_1()
                .rounded_md()
                .bg(if is_active {
                    cx.theme().background
                } else {
                    cx.theme().secondary
                })
                .border_1()
                .border_color(if is_active {
                    cx.theme().primary
                } else {
                    cx.theme().border
                })
                .cursor_pointer()
                // ЛКМ — переключение вкладки
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(move |state, _, _, cx| {
                        state.active_tab_idx = Some(idx);
                        cx.notify();
                    }),
                )
                // СКМ (колёсико) — закрытие вкладки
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
                .child(
                    div()
                        .text_xs()
                        .font_weight(if is_active {
                            FontWeight::SEMIBOLD
                        } else {
                            FontWeight::NORMAL
                        })
                        .child(short_title),
                )
                .child(
                    Button::new(("close-tab", idx))
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(cx.listener(move |state, _, _, cx| {
                            cx.stop_propagation();
                            state.close_tab(idx, cx);
                        })),
                )
        }))
}
