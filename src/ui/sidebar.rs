use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::list::List;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_sidebar(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let username = app.username_input.read(cx).value().trim().to_string();
    let is_logged_in = app.client.is_some() && !app.boards.is_empty();
    let show_auth_form = app.is_editing_auth || !is_logged_in;
    let weak_login = app_entity.downgrade();
    let weak_cancel = app_entity.downgrade();
    let weak_edit = app_entity.downgrade();

    div()
        .v_flex()
        .size_full()
        .min_h_0()
        .bg(cx.theme().secondary)
        // --- Блок профиля или формы входа ---
        .child(
            div()
                .v_flex()
                .gap_2()
                .p_3()
                .border_b_1()
                .border_color(cx.theme().border)
                .child(if show_auth_form {
                    div()
                        .v_flex()
                        .gap_2()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .child("Авторизация Pinterest"),
                        )
                        .child(Input::new(&app.username_input).small())
                        .child(Input::new(&app.cookie_input).small())
                        .child(
                            div()
                                .h_flex()
                                .gap_1()
                                .child(
                                    Button::new("btn-sidebar-login")
                                        .primary()
                                        .small()
                                        .label("Войти")
                                        .on_click(move |_, window, cx| {
                                            _ = weak_login.update(cx, |this, cx| {
                                                this.login(window, cx);
                                            });
                                        }),
                                )
                                .when(is_logged_in, |row| {
                                    row.child(
                                        Button::new("btn-cancel-auth")
                                            .ghost()
                                            .small()
                                            .label("Отмена")
                                            .on_click(move |_, _, cx| {
                                                _ = weak_cancel.update(cx, |this, cx| {
                                                    this.is_editing_auth = false;
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                }),
                        )
                        .into_any_element()
                } else {
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .child(format!("@{}", username)),
                                )
                                .child(
                                    Button::new("btn-edit-auth")
                                        .ghost()
                                        .xsmall()
                                        .label("Сессия")
                                        .on_click(move |_, _, cx| {
                                            _ = weak_edit.update(cx, |this, cx| {
                                                this.is_editing_auth = true;
                                                cx.notify();
                                            });
                                        }),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(format!("Досок: {}", app.boards.len())),
                        )
                        .into_any_element()
                }),
        )
        // --- Заголовок списка досок ---
        .child(
            div()
                .px_3()
                .pt_2()
                .pb_1()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(cx.theme().muted_foreground)
                .child("МОИ ДОСКИ"),
        )
        // --- Список досок на базе gpui-kit List ---
        .child(
            div().flex_1().w_full().min_h_0().child(
                List::new(&app.boards_list)
                    .small()
                    .search_placeholder("Поиск досок...")
                    .px_1()
                    .pb_2(),
            ),
        )
}
