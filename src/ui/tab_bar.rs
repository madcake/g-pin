use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_tab_bar(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);
    let weak_tabs = app_entity.downgrade();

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
            let thumb = tab.preview_path.clone().or_else(|| tab.orig_path.clone());
            let short_title: String = tab.pin.display_title(true).chars().take(16).collect();
            let weak_select = weak_tabs.clone();
            let weak_middle = weak_tabs.clone();
            let weak_close = weak_tabs.clone();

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
                    move |_, _, cx| {
                        _ = weak_select.update(cx, |state, cx| {
                            state.set_active_tab(idx, cx);
                        });
                    },
                )
                // СКМ (колёсико) — закрытие вкладки
                .on_mouse_down(
                    MouseButton::Middle,
                    move |_, _, cx| {
                        _ = weak_middle.update(cx, |state, cx| state.close_tab(idx, cx));
                    },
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
                        .on_click(move |_, _, cx| {
                            cx.stop_propagation();
                            _ = weak_close.update(cx, |state, cx| state.close_tab(idx, cx));
                        }),
                )
        }))
}
