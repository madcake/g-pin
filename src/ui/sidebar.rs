use crate::models::BoardsSidebarTab;
use crate::state::PinterestApp;
use crate::state::auth::{
    manual_auth_toggle_label, should_show_auth_form, webview_login_button_label,
};
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::list::List;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_sidebar(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let username = app
        .username_input
        .read(cx)
        .value()
        .trim()
        .trim_start_matches('@')
        .to_string();
    let is_logged_in = app.is_authenticated;
    let show_auth_form = should_show_auth_form(is_logged_in, app.is_editing_auth);
    let is_busy_auth = app.is_logging_in || app.is_webview_login_open;
    let is_following_tab = app.boards_sidebar_tab == BoardsSidebarTab::Following;
    let following_count = app.followed_users.len() + app.followed_boards.len();
    let my_boards_label = if app.boards.is_empty() {
        "Мои доски".to_string()
    } else {
        format!("Мои ({})", app.boards.len())
    };
    let following_label = if app.following_loaded {
        format!("Подписки ({})", following_count)
    } else {
        "Подписки".to_string()
    };
    let search_placeholder = if is_following_tab {
        "Поиск авторов, досок, поддосок..."
    } else {
        "Поиск досок и поддосок..."
    };

    let weak_webview_login = app_entity.downgrade();
    let weak_toggle_manual = app_entity.downgrade();
    let weak_login = app_entity.downgrade();
    let weak_cancel = app_entity.downgrade();
    let weak_edit = app_entity.downgrade();
    let weak_logout_header = app_entity.downgrade();
    let weak_logout_form = app_entity.downgrade();
    let weak_tab_my = app_entity.downgrade();
    let weak_tab_following = app_entity.downgrade();
    let weak_homefeed = app_entity.downgrade();
    let weak_refresh_following = app_entity.downgrade();
    let weak_settings_form = app_entity.downgrade();
    let weak_settings_header = app_entity.downgrade();
    let is_homefeed_active = app.feed_type == crate::models::FeedType::Homefeed;

    div()
        .v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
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
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .font_weight(FontWeight::BOLD)
                                        .child("Авторизация Pinterest"),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .when(is_busy_auth, |row| {
                                            row.child(
                                                div()
                                                    .h_flex()
                                                    .items_center()
                                                    .gap_1()
                                                    .text_xs()
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(Spinner::new().xsmall())
                                                    .child(if app.is_webview_login_open {
                                                        "Браузер..."
                                                    } else {
                                                        "Проверка API..."
                                                    }),
                                            )
                                        })
                                        .child(
                                            Button::new("btn-sidebar-settings-form")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::Settings)
                                                .tooltip("Настройки и кэш")
                                                .on_click(move |_, window, cx| {
                                                    _ = weak_settings_form.update(cx, |this, cx| {
                                                        this.open_settings_dialog(window, cx);
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            Button::new("btn-webview-login")
                                .primary()
                                .small()
                                .label(webview_login_button_label(
                                    app.is_webview_login_open,
                                    app.is_logging_in,
                                ))
                                .loading(app.is_webview_login_open)
                                .disabled(app.is_logging_in)
                                .on_click(move |_, window, cx| {
                                    _ = weak_webview_login.update(cx, |this, cx| {
                                        this.open_webview_login(window, cx);
                                    });
                                }),
                        )
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    Button::new("btn-toggle-manual-auth")
                                        .ghost()
                                        .xsmall()
                                        .label(manual_auth_toggle_label(app.show_manual_auth))
                                        .on_click(move |_, _, cx| {
                                            _ = weak_toggle_manual.update(cx, |this, cx| {
                                                this.toggle_manual_auth(cx);
                                            });
                                        }),
                                ),
                        )
                        .when(app.show_manual_auth, |col| {
                            col.child(Input::new(&app.username_input).small())
                                .child(Input::new(&app.cookie_input).small())
                                .child(
                                    Button::new("btn-sidebar-login")
                                        .small()
                                        .label(if app.is_logging_in {
                                            "Проверка..."
                                        } else {
                                            "Войти по Cookie / cURL"
                                        })
                                        .loading(app.is_logging_in)
                                        .disabled(app.is_logging_in)
                                        .on_click(move |_, window, cx| {
                                            _ = weak_login.update(cx, |this, cx| {
                                                this.login(window, cx);
                                            });
                                        }),
                                )
                        })
                        .when(is_logged_in, |col| {
                            col.child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        Button::new("btn-cancel-auth")
                                            .ghost()
                                            .xsmall()
                                            .label("Отмена")
                                            .disabled(app.is_logging_in)
                                            .on_click(move |_, _, cx| {
                                                _ = weak_cancel.update(cx, |this, cx| {
                                                    this.is_editing_auth = false;
                                                    this.auth_error = None;
                                                    cx.notify();
                                                });
                                            }),
                                    )
                                    .child(div().flex_1())
                                    .child(
                                        Button::new("btn-logout-form")
                                            .ghost()
                                            .xsmall()
                                            .label("Выйти")
                                            .on_click(move |_, window, cx| {
                                                _ = weak_logout_form.update(cx, |this, cx| {
                                                    this.logout(window, cx);
                                                });
                                            }),
                                    ),
                            )
                        })
                        .when_some(app.auth_error.clone(), |col, err| {
                            col.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().danger)
                                    .child(err),
                            )
                        })
                        .into_any_element()
                } else {
                    let display_user = if username.is_empty() {
                        "Pinterest".to_string()
                    } else {
                        format!("@{}", username)
                    };
                    div()
                        .v_flex()
                        .gap_1()
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .justify_between()
                                .gap_1()
                                .child(
                                    div()
                                        .text_sm()
                                        .font_weight(FontWeight::BOLD)
                                        .truncate()
                                        .child(display_user),
                                )
                                .child(
                                    div()
                                        .h_flex()
                                        .items_center()
                                        .gap_1()
                                        .child(
                                            Button::new("btn-edit-auth")
                                                .ghost()
                                                .xsmall()
                                                .label("Сессия")
                                                .on_click(move |_, _, cx| {
                                                    _ = weak_edit.update(cx, |this, cx| {
                                                        this.is_editing_auth = true;
                                                        this.auth_error = None;
                                                        cx.notify();
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new("btn-logout")
                                                .ghost()
                                                .xsmall()
                                                .label("Выйти")
                                                .on_click(move |_, window, cx| {
                                                    _ = weak_logout_header.update(cx, |this, cx| {
                                                        this.logout(window, cx);
                                                    });
                                                }),
                                        )
                                        .child(
                                            Button::new("btn-sidebar-settings")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::Settings)
                                                .tooltip("Настройки и кэш")
                                                .on_click(move |_, window, cx| {
                                                    _ = weak_settings_header.update(cx, |this, cx| {
                                                        this.open_settings_dialog(window, cx);
                                                    });
                                                }),
                                        ),
                                ),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(if app.following_loaded {
                                    format!(
                                        "Досок: {} · Подписок: {}",
                                        app.boards.len(),
                                        following_count
                                    )
                                } else {
                                    format!("Досок: {}", app.boards.len())
                                }),
                        )
                        .into_any_element()
                }),
        )
        // --- Переключатель «Мои доски» / «Подписки» ---
        .child(
            div()
                .h_flex()
                .items_center()
                .gap_1()
                .px_2()
                .pt_2()
                .pb_1()
                .child(
                    Button::new("btn-boards-tab-my")
                        .map(|b| if !is_following_tab { b.primary() } else { b.ghost() })
                        .xsmall()
                        .label(my_boards_label)
                        .on_click(move |_, _, cx| {
                            _ = weak_tab_my.update(cx, |this, cx| {
                                this.switch_boards_sidebar_tab(BoardsSidebarTab::MyBoards, cx);
                            });
                        }),
                )
                .child(
                    Button::new("btn-boards-tab-following")
                        .map(|b| if is_following_tab { b.primary() } else { b.ghost() })
                        .xsmall()
                        .label(following_label)
                        .on_click(move |_, _, cx| {
                            _ = weak_tab_following.update(cx, |this, cx| {
                                this.switch_boards_sidebar_tab(BoardsSidebarTab::Following, cx);
                            });
                        }),
                )
                .when(app.is_authenticated, |row| {
                    row.child(
                        Button::new("btn-sidebar-homefeed")
                            .map(|b| {
                                if is_homefeed_active {
                                    b.primary()
                                } else {
                                    b.outline()
                                }
                            })
                            .xsmall()
                            .icon(IconName::LayoutDashboard)
                            .tooltip("Домашняя лента Pinterest (Homefeed)")
                            .on_click(move |_, _, cx| {
                                _ = weak_homefeed.update(cx, |this, cx| {
                                    this.switch_to_homefeed(cx);
                                });
                            }),
                    )
                })
                .when(is_following_tab && app.is_authenticated, |row| {
                    row.child(div().flex_1()).child(
                        Button::new("btn-refresh-following")
                            .ghost()
                            .xsmall()
                            .icon(IconName::RefreshCw)
                            .loading(app.is_loading_following)
                            .on_click(move |_, _, cx| {
                                _ = weak_refresh_following.update(cx, |this, cx| {
                                    this.load_following(true, cx);
                                });
                            }),
                    )
                }),
        )
        .when(is_following_tab && app.is_loading_following, |col| {
            col.child(
                div()
                    .px_3()
                    .pb_1()
                    .text_xs()
                    .text_color(cx.theme().muted_foreground)
                    .child("Загрузка подписок..."),
            )
        })
        .when_some(
            is_following_tab
                .then_some(app.following_error.as_ref())
                .flatten()
                .cloned(),
            |col, err| {
                col.child(
                    div()
                        .px_3()
                        .pb_1()
                        .text_xs()
                        .text_color(cx.theme().danger)
                        .child(err),
                )
            },
        )
        // --- Список досок, подписок и поддосок на базе gpui-kit List ---
        .child(
            div().flex_1().w_full().min_h_0().child(
                List::new(&app.boards_list)
                    .small()
                    .search_placeholder(search_placeholder)
                    .px_1()
                    .pb_2(),
            ),
        )
}
