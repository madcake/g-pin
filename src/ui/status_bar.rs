use crate::state::PinterestApp;
use crate::state::feed::filtered_feed_indices;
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
    format_status_bar_shown_label_with_filter(feed_count, feed_count, false, is_authenticated, is_loading_feed)
}

pub fn format_status_bar_shown_label_with_filter(
    visible_count: usize,
    total_count: usize,
    filter_active: bool,
    is_authenticated: bool,
    is_loading_feed: bool,
) -> String {
    if !is_authenticated && total_count == 0 {
        return "Не авторизован".to_string();
    }
    if is_loading_feed && total_count == 0 {
        return "Загрузка ленты...".to_string();
    }
    if filter_active {
        return format!("Фильтр: {visible_count} из {total_count}");
    }
    format!("Показано: {total_count}")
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

    let total_count = app.feed_items.len();
    let filter_active = !app.local_filter_query.trim().is_empty();
    let visible_count = if filter_active {
        filtered_feed_indices(&app.feed_items, &app.local_filter_query).len()
    } else {
        total_count
    };
    let shown_label = format_status_bar_shown_label_with_filter(
        visible_count,
        total_count,
        filter_active,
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
