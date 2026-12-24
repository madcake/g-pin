use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_sidebar(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let username = app.username_input.read(cx).value().trim().to_string();
    let is_logged_in = app.client.is_some() && !app.boards.is_empty();
    let show_auth_form = app.is_editing_auth || !is_logged_in;
    let selected_id = app.selected_board_id.clone();

    div()
        .v_flex()
        .w(px(240.0))
        .h_full()
        .flex_none()
        .bg(cx.theme().secondary)
        .border_r_1()
        .border_color(cx.theme().border)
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
                                        .on_click(cx.listener(|this, _, window, cx| {
                                            this.login(window, cx);
                                        })),
                                )
                                .when(is_logged_in, |row| {
                                    row.child(
                                        Button::new("btn-cancel-auth")
                                            .ghost()
                                            .small()
                                            .label("Отмена")
                                            .on_click(cx.listener(|this, _, _, cx| {
                                                this.is_editing_auth = false;
                                                cx.notify();
                                            })),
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
                                        .on_click(cx.listener(|this, _, _, cx| {
                                            this.is_editing_auth = true;
                                            cx.notify();
                                        })),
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
        // --- Прокручиваемый список досок ---
        .child(
            div()
                .id("boards-vertical-list")
                .v_flex()
                .flex_1()
                .overflow_y_scroll()
                .track_scroll(&app.boards_scroll_handle)
                .px_2()
                .pb_2()
                .gap_1()
                .children(app.boards.iter().map(|board| {
                    let is_active = selected_id.as_deref() == Some(board.id.as_str());
                    let b_id = board.id.clone();

                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .px_2()
                        .py_1p5()
                        .rounded_md()
                        .cursor_pointer()
                        .bg(if is_active {
                            cx.theme().primary
                        } else {
                            transparent_black()
                        })
                        .text_color(if is_active {
                            cx.theme().primary_foreground
                        } else {
                            cx.theme().foreground
                        })
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |state, _, _, cx| {
                                state.select_board(b_id.clone(), cx);
                            }),
                        )
                        .child(
                            div()
                                .text_xs()
                                .font_weight(if is_active {
                                    FontWeight::SEMIBOLD
                                } else {
                                    FontWeight::NORMAL
                                })
                                .overflow_hidden()
                                .child(board.name.clone()),
                        )
                        .child(
                            div()
                                .text_xs()
                                .opacity(0.75)
                                .child(board.pin_count.to_string()),
                        )
                })),
        )
}
