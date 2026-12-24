use crate::models::FeedType;
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::*;

pub fn render_controls(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let mode_label = match app.feed_type {
        FeedType::BoardPins => "Пины доски",
        FeedType::Recommendations => "Рекомендации",
    };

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
                .gap_2()
                .child(div().w(px(160.0)).child(Input::new(&app.username_input).small()))
                .child(div().flex_1().child(Input::new(&app.cookie_input).small()))
                .child(
                    Button::new("btn-login")
                        .primary()
                        .small()
                        .label("Войти")
                        .on_click(cx.listener(|this, _, window, cx| this.login(window, cx))),
                ),
        )
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    div().w(px(230.0)).child(
                        Select::new(&app.board_select)
                            .small()
                            .placeholder("Выберите доску"),
                    ),
                )
                .child(
                    Button::new("btn-mode")
                        .outline()
                        .small()
                        .label(mode_label)
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.feed_type = match this.feed_type {
                                FeedType::BoardPins => FeedType::Recommendations,
                                FeedType::Recommendations => FeedType::BoardPins,
                            };
                            cx.notify();
                        })),
                )
                .child(
                    Button::new("btn-show")
                        .primary()
                        .small()
                        .label("Показать")
                        .on_click(cx.listener(|this, _, _, cx| this.start_new_feed(false, cx))),
                )
                .child(
                    Button::new("btn-refresh")
                        .outline()
                        .small()
                        .icon(IconName::RefreshCw)
                        .on_click(cx.listener(|this, _, _, cx| this.start_new_feed(true, cx))),
                )
                .child(
                    Button::new("btn-add-pin")
                        .danger()
                        .small()
                        .icon(IconName::Plus)
                        .label("Пин")
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.show_add_modal = !this.show_add_modal;
                            cx.notify();
                        })),
                ),
        )
        .child(
            div()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(app.status_text.clone()),
        )
}
