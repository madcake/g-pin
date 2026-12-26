use crate::state::PinterestApp;
use gpui_kit::component::spinner::Spinner;
use gpui_kit::component::status_bar::StatusBar;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn format_status_bar_shown_label(
    feed_count: usize,
    is_authenticated: bool,
    is_loading_feed: bool,
) -> String {
    if !is_authenticated && feed_count == 0 {
        return "Не авторизован".to_string();
    }
    if is_loading_feed && feed_count == 0 {
        return "Загрузка ленты...".to_string();
    }
    format!("Показано: {feed_count}")
}

pub fn render_app_status_bar(app: &PinterestApp, cx: &App) -> impl IntoElement {
    let is_busy = app.is_loading_feed
        || app.is_logging_in
        || app.is_webview_login_open
        || app.add_form.is_submitting
        || app.repinning_pin_id.is_some()
        || app.deleting_pin_id.is_some();

    let message = app.status_text.trim();
    let left_text = if message.is_empty() {
        "Готово".to_string()
    } else {
        message.to_string()
    };
    let text_color = if app.status_is_error {
        cx.theme().danger
    } else {
        cx.theme().foreground
    };

    let shown_label = format_status_bar_shown_label(
        app.feed_items.len(),
        app.is_authenticated,
        app.is_loading_feed,
    );

    StatusBar::new()
        .flex_none()
        .w_full()
        .px_3()
        .left(
            div()
                .h_flex()
                .items_center()
                .gap_2()
                .min_w_0()
                .when(is_busy, |row| row.child(Spinner::new().xsmall()))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(text_color)
                        .child(left_text),
                ),
        )
        .right(
            div()
                .flex_none()
                .whitespace_nowrap()
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(shown_label),
        )
}
