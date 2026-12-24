use crate::models::FeedType;
use crate::state::PinterestApp;
use crate::ui::add_pin_modal::render_add_pin_modal;
use gpui_kit::component::button::*;
use gpui_kit::component::list::List;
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
            div()
                .flex_1()
                .w_full()
                .min_h_0()
                .child(List::new(&app.feed_list).p_2()),
        )
}
