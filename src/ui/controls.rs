use crate::models::FeedType;
use crate::state::PinterestApp;
use gpui::*;

pub fn render_controls(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let board_label = app
        .boards
        .get(app.selected_board_idx)
        .map(|b| format!("Доска: {} ({}) ▾", b.name, b.pin_count))
        .unwrap_or_else(|| "Доски не загружены".to_string());

    let mode_label = match app.feed_type {
        FeedType::BoardPins => "Режим: Пины доски ⇄",
        FeedType::Recommendations => "Режим: Рекомендации ⇄",
    };

    div()
        .flex()
        .flex_col()
        .gap_2()
        .p_3()
        .bg(rgb(0xf8f9fa))
        .border_b_1()
        .border_color(rgb(0xe0e0e0))
        // Строка 1: Поля авторизации (Username + Cookie) и кнопка входа
        .child(
            div()
                .flex()
                .flex_row()
                .items_center()
                .gap_2()
                .child(div().w(px(170.0)).child(app.username_field.clone()))
                .child(div().flex_1().child(app.cookie_field.clone()))
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(0xe60023))
                        .text_color(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.login(cx)),
                        )
                        .child("Войти"),
                ),
        )
        // Строка 2: Выбор доски, режима и кнопки действий
        .child(
            div()
                .flex()
                .flex_wrap()
                .items_center()
                .gap_2()
                // Селектор доски
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0xcccccc))
                        .bg(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                if !this.boards.is_empty() {
                                    this.selected_board_idx =
                                        (this.selected_board_idx + 1) % this.boards.len();
                                    cx.notify();
                                }
                            }),
                        )
                        .child(board_label),
                )
                // Переключатель режима (Пины доски / Рекомендации)
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0xcccccc))
                        .bg(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.feed_type = match this.feed_type {
                                    FeedType::BoardPins => FeedType::Recommendations,
                                    FeedType::Recommendations => FeedType::BoardPins,
                                };
                                cx.notify();
                            }),
                        )
                        .child(mode_label),
                )
                // Кнопка «Показать»
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(0x111111))
                        .text_color(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.start_new_feed(false, cx)),
                        )
                        .child("Показать"),
                )
                // Кнопка сброса кэша доски «↻»
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .border_1()
                        .border_color(rgb(0xcccccc))
                        .bg(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| this.start_new_feed(true, cx)),
                        )
                        .child("↻"),
                )
                // Кнопка открытия модального окна добавления пина
                .child(
                    div()
                        .px_2()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(0xe60023))
                        .text_color(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|this, _, _, cx| {
                                this.show_add_modal = !this.show_add_modal;
                                cx.notify();
                            }),
                        )
                        .child("+ Пин"),
                ),
        )
        // Строка 3: Текстовый статус
        .child(
            div()
                .text_xs()
                .text_color(rgb(0x555555))
                .child(app.status_text.clone()),
        )
}
