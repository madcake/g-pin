use crate::models::FeedType;
use crate::state::PinterestApp;
use crate::ui::add_pin_modal::render_add_pin_modal;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_feed_column(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let board_title = app
        .selected_board()
        .map(|b| b.name)
        .unwrap_or_else(|| "Выберите доску".into());

    let mode_label = match app.feed_type {
        FeedType::BoardPins => "Пины доски",
        FeedType::Recommendations => "Рекомендации",
    };

    let total = app.feed_items.len() + usize::from(app.is_loading_feed);
    let selected_idx = app.selected_feed_idx;
    let card_width = (app.col2_width - 32.0).max(220.0);

    div()
        .v_flex()
        .w(px(app.col2_width))
        .h_full()
        .flex_none()
        .bg(cx.theme().background)
        // --- Компактная шапка 2-й колонки ---
        .child(
            div()
                .v_flex()
                .gap_2()
                .p_3()
                .bg(cx.theme().secondary)
                .border_b_1()
                .border_color(cx.theme().border)
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .overflow_hidden()
                                .child(board_title),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(app.status_text.clone()),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .flex_wrap()
                        .gap_1()
                        .child(
                            Button::new("btn-mode")
                                .outline()
                                .xsmall()
                                .label(mode_label)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.feed_type = match this.feed_type {
                                        FeedType::BoardPins => FeedType::Recommendations,
                                        FeedType::Recommendations => FeedType::BoardPins,
                                    };
                                    this.start_new_feed(false, cx);
                                })),
                        )
                        .child(
                            Button::new("btn-refresh")
                                .outline()
                                .xsmall()
                                .icon(IconName::RefreshCw)
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.start_new_feed(true, cx);
                                })),
                        )
                        .child(
                            Button::new("btn-add-pin")
                                .danger()
                                .xsmall()
                                .icon(IconName::Plus)
                                .label("Пин")
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.show_add_modal = !this.show_add_modal;
                                    cx.notify();
                                })),
                        ),
                ),
        )
        // --- Модалка добавления пина (если открыта) ---
        .when(app.show_add_modal, |col| col.child(render_add_pin_modal(app, cx)))
        // --- Бесконечная лента пинов ---
        .child(
            uniform_list(
                "pins-feed",
                total,
                cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
                    if !this.is_loading_feed && this.has_more && range.end + 4 >= this.feed_items.len()
                    {
                        this.load_next_batch(cx);
                    }

                    range
                        .map(|idx| {
                            if idx >= this.feed_items.len() {
                                return div()
                                    .w(px(card_width))
                                    .mx_auto()
                                    .p_4()
                                    .my_2()
                                    .rounded_lg()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().secondary)
                                    .h_flex()
                                    .justify_center()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child("⏳ Загрузка пинов...")
                                    .into_any_element();
                            }

                            let (pin, preview_path) = this.feed_items[idx].clone();
                            let click_path = preview_path.clone();
                            let is_selected = selected_idx == Some(idx);
                            let title = pin.display_title(true);

                            div()
                                .w(px(card_width))
                                .mx_auto()
                                .my_2()
                                .p_2()
                                .rounded_lg()
                                .bg(if is_selected {
                                    cx.theme().accent
                                } else {
                                    cx.theme().secondary
                                })
                                .border_2()
                                .border_color(if is_selected {
                                    cx.theme().primary
                                } else {
                                    cx.theme().border
                                })
                                .cursor_pointer()
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(move |state, _, _, cx| {
                                        state.selected_feed_idx = Some(idx);
                                        state.open_pin_in_tab(pin.clone(), click_path.clone(), cx);
                                    }),
                                )
                                .child(
                                    div()
                                        .v_flex()
                                        .gap_2()
                                        .when_some(preview_path, |el, path| {
                                            el.child(
                                                img(path)
                                                    .w(px(card_width - 16.0))
                                                    .rounded_md()
                                                    .object_fit(ObjectFit::Contain),
                                            )
                                        })
                                        .child(
                                            div()
                                                .text_xs()
                                                .text_color(cx.theme().foreground)
                                                .child(title),
                                        ),
                                )
                                .into_any_element()
                        })
                        .collect()
                }),
            )
                .track_scroll(&app.list_scroll_handle)
                .flex_1()
                .p_2(),
        )
}
