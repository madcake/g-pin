use crate::models::FeedType;
use crate::state::PinterestApp;
use crate::state::feed::{FeedExportFormat, filtered_feed_indices};
use crate::ui::feed_delegate::render_feed_virtual_list;
use gpui_kit::component::button::*;
use gpui_kit::component::input::Input;
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn feed_mode_label(feed_type: FeedType) -> &'static str {
    match feed_type {
        FeedType::BoardPins => "Пины доски",
        FeedType::SectionPins => "Поддоска",
        FeedType::Homefeed => "Главная",
        FeedType::Recommendations => "Рекомендации",
        FeedType::Search => "Поиск пинов",
    }
}

pub fn toggle_feed_type(feed_type: FeedType) -> FeedType {
    match feed_type {
        FeedType::BoardPins => FeedType::Recommendations,
        FeedType::SectionPins
        | FeedType::Homefeed
        | FeedType::Recommendations
        | FeedType::Search => FeedType::BoardPins,
    }
}

pub fn feed_header_title(
    feed_type: FeedType,
    active_search_query: Option<&str>,
    selected_board_name: Option<&str>,
) -> String {
    if feed_type == FeedType::Homefeed {
        return "Главная лента".to_string();
    }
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
    let is_search_mode = app.feed_type == FeedType::Search;
    let mode_label = match app.feed_type {
        FeedType::Search | FeedType::SectionPins | FeedType::Homefeed => "К доске",
        other => feed_mode_label(other),
    };
    let can_add_pin = app.is_selected_board_owned();
    let can_clear_search =
        is_search_mode || !app.search_input.read(cx).value().trim().is_empty();
    let filter_active = !app.local_filter_query.trim().is_empty();
    let total_loaded = app.feed_items.len();
    let visible_count = if filter_active {
        filtered_feed_indices(&app.feed_items, &app.local_filter_query).len()
    } else {
        total_loaded
    };
    let search_history = app.search_history.clone();

    let weak_search = app_entity.downgrade();
    let weak_history = app_entity.downgrade();
    let weak_clear = app_entity.downgrade();
    let weak_clear_filter = app_entity.downgrade();
    let weak_mode = app_entity.downgrade();
    let weak_refresh = app_entity.downgrade();
    let weak_export = app_entity.downgrade();
    let weak_add = app_entity.downgrade();

    div()
        .v_flex()
        .size_full()
        .min_w_0()
        .min_h_0()
        .overflow_hidden()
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
                // 1. Глобальный поиск по Pinterest + выпадающая история запросов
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
                            Button::new("btn-search-history")
                                .outline()
                                .xsmall()
                                .icon(IconName::ChevronDown)
                                .dropdown_menu_with_anchor(Anchor::TopRight, move |mut menu, _, _| {
                                    if search_history.is_empty() {
                                        menu = menu.item(
                                            PopupMenuItem::new("История поиска пуста")
                                                .disabled(true),
                                        );
                                    } else {
                                        menu = menu.label("Недавние запросы");
                                        for query in &search_history {
                                            let run_q = query.clone();
                                            let weak_run = weak_history.clone();
                                            menu = menu.item(
                                                PopupMenuItem::new(query.clone())
                                                    .icon(IconName::Search)
                                                    .on_click(move |_, window, cx| {
                                                        let q = run_q.clone();
                                                        _ = weak_run.update(cx, |this, cx| {
                                                            this.run_search_query(&q, window, cx);
                                                        });
                                                    }),
                                            );
                                        }
                                        let weak_clear_hist = weak_history.clone();
                                        menu = menu.separator().item(
                                            PopupMenuItem::new("Очистить историю")
                                                .icon(IconName::Delete)
                                                .danger()
                                                .on_click(move |_, _, cx| {
                                                    _ = weak_clear_hist.update(cx, |this, cx| {
                                                        this.clear_search_history(cx);
                                                    });
                                                }),
                                        );
                                    }
                                    menu
                                }),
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
                // 2. Мгновенный локальный фильтр уже загруженных пинов
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .child(Input::new(&app.local_filter_input).small()),
                        )
                        .when(filter_active, |row| {
                            row.child(
                                div()
                                    .flex_none()
                                    .px_1()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(format!("{visible_count}/{total_loaded}")),
                            )
                            .child(
                                Button::new("btn-clear-local-filter")
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::Close)
                                    .on_click(move |_, window, cx| {
                                        _ = weak_clear_filter.update(cx, |this, cx| {
                                            this.clear_local_filter(window, cx);
                                        });
                                    }),
                            )
                        }),
                )
                // 3. Режим ленты / обновление / экспорт / + Пин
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
                                .tooltip("Переключить режим ленты (Пины / Рекомендации / К доске)")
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
                                .tooltip("Обновить ленту")
                                .on_click(move |_, _, cx| {
                                    _ = weak_refresh.update(cx, |this, cx| {
                                        this.start_new_feed(true, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-export-feed")
                                .outline()
                                .xsmall()
                                .icon(IconName::ArrowDown)
                                .label("Экспорт")
                                .disabled(visible_count == 0)
                                .tooltip("Экспортировать загруженные пины")
                                .dropdown_menu_with_anchor(Anchor::TopLeft, move |menu, _, _| {
                                    let weak_json = weak_export.clone();
                                    let weak_txt = weak_export.clone();
                                    menu.item(
                                        PopupMenuItem::new("Экспорт JSON...")
                                            .icon(IconName::ArrowDown)
                                            .on_click(move |_, _, cx| {
                                                _ = weak_json.update(cx, |this, cx| {
                                                    this.export_current_feed(
                                                        FeedExportFormat::Json,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                    .item(
                                        PopupMenuItem::new("Экспорт URL оригиналов (.txt)...")
                                            .icon(IconName::Copy)
                                            .on_click(move |_, _, cx| {
                                                _ = weak_txt.update(cx, |this, cx| {
                                                    this.export_current_feed(
                                                        FeedExportFormat::UrlsTxt,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                }),
                        )
                        .when(can_add_pin, |row| {
                            row.child(
                                Button::new("btn-add-pin")
                                    .danger()
                                    .xsmall()
                                    .icon(IconName::Plus)
                                    .label("Пин")
                                    .tooltip("Добавить новый пин на выбранную доску")
                                    .on_click(move |_, window, cx| {
                                        _ = weak_add.update(cx, |this, cx| {
                                            this.open_add_pin_dialog(window, cx);
                                        });
                                    }),
                            )
                        }),
                ),
        )
        // --- Бесконечная лента пинов ---
        .child(render_feed_virtual_list(app, app_entity, cx))
}
