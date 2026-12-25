use crate::models::{BoardSelectionTarget, FeedType};
use crate::state::PinterestApp;
use crate::ui::add_pin_modal::render_add_pin_modal;
use crate::ui::dock_panels::FEED_PANEL_MIN_WIDTH;
use crate::ui::feed_delegate::render_feed_virtual_list;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn feed_mode_label(feed_type: FeedType) -> &'static str {
    match feed_type {
        FeedType::BoardPins => "Пины доски",
        FeedType::SectionPins => "Поддоска",
        FeedType::Recommendations => "Рекомендации",
        FeedType::Search => "Поиск пинов",
    }
}

pub fn toggle_feed_type(feed_type: FeedType) -> FeedType {
    match feed_type {
        FeedType::BoardPins => FeedType::Recommendations,
        FeedType::SectionPins | FeedType::Recommendations | FeedType::Search => FeedType::BoardPins,
    }
}

pub fn feed_header_title(
    feed_type: FeedType,
    active_search_query: Option<&str>,
    selected_board_name: Option<&str>,
) -> String {
    if feed_type == FeedType::Search {
        if let Some(q) = active_search_query.map(str::trim).filter(|q| !q.is_empty()) {
            return format!("Поиск: «{q}»");
        }
        return "Поиск пинов".to_string();
    }
    selected_board_name.unwrap_or("Выберите доску").to_string()
}

pub fn render_feed_column(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let selected_board_name = app
        .selected_target
        .as_ref()
        .map(BoardSelectionTarget::display_name)
        .or_else(|| app.selected_board().map(|b| b.name));
    let header_title = feed_header_title(
        app.feed_type,
        app.active_search_query.as_deref(),
        selected_board_name.as_deref(),
    );

    let is_search_mode = app.feed_type == FeedType::Search;
    let mode_label = match app.feed_type {
        FeedType::Search | FeedType::SectionPins => "К доске",
        other => feed_mode_label(other),
    };
    let can_add_pin = app.is_selected_board_owned();
    let can_clear_search =
        is_search_mode || !app.search_input.read(cx).value().trim().is_empty();

    let weak_search = app_entity.downgrade();
    let weak_clear = app_entity.downgrade();
    let weak_mode = app_entity.downgrade();
    let weak_refresh = app_entity.downgrade();
    let weak_add = app_entity.downgrade();

    div()
        .v_flex()
        .size_full()
        .min_w(px(FEED_PANEL_MIN_WIDTH))
        .min_h_0()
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
                                .child(header_title),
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
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&app.search_input).small()),
                        )
                        .child(
                            Button::new("btn-global-search")
                                .primary()
                                .xsmall()
                                .icon(IconName::Search)
                                .on_click(move |_, window, cx| {
                                    _ = weak_search.update(cx, |this, cx| {
                                        this.submit_global_search(window, cx);
                                    });
                                }),
                        )
                        .when(can_clear_search, |row| {
                            row.child(
                                Button::new("btn-clear-search")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(move |_, window, cx| {
                                        _ = weak_clear.update(cx, |this, cx| {
                                            this.clear_global_search(window, cx);
                                        });
                                    }),
                            )
                        }),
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
                                .on_click(move |_, _, cx| {
                                    _ = weak_mode.update(cx, |this, cx| {
                                        this.toggle_or_return_feed_mode(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-refresh")
                                .outline()
                                .xsmall()
                                .icon(IconName::RefreshCw)
                                .on_click(move |_, _, cx| {
                                    _ = weak_refresh.update(cx, |this, cx| {
                                        this.start_new_feed(true, cx);
                                    });
                                }),
                        )
                        .when(can_add_pin, |row| {
                            row.child(
                                Button::new("btn-add-pin")
                                    .danger()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label("Пин")
                                    .on_click(move |_, _, cx| {
                                        _ = weak_add.update(cx, |this, cx| {
                                            this.show_add_modal = !this.show_add_modal;
                                            cx.notify();
                                        });
                                    }),
                            )
                        }),
                ),
        )
        // --- Модалка добавления пина (если открыта) ---
        .when(app.show_add_modal && can_add_pin, |col| {
            col.child(render_add_pin_modal(app, app_entity, cx))
        })
        // --- Бесконечная лента пинов ---
        .child(render_feed_virtual_list(app, app_entity, cx))
}
