use crate::cache::format_bytes_human;
use crate::models::AppThemePreference;
use crate::state::PinterestApp;
use crate::state::tabs::default_pin_save_dir;
use gpui_kit::component::button::*;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn theme_preference_label(pref: AppThemePreference) -> &'static str {
    match pref {
        AppThemePreference::System => "Система",
        AppThemePreference::Light => "Светлая",
        AppThemePreference::Dark => "Тёмная",
    }
}

pub fn open_settings_dialog_window(
    app_entity: &Entity<PinterestApp>,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let dialog_app = app_entity.clone();
    window.open_dialog(cx, move |dialog, _, cx| {
        let app = dialog_app.read(cx);
        let current_theme = app.theme_preference;
        let summary = app.cache.cache_summary();
        let default_dir_label = app
            .default_save_dir
            .as_ref()
            .map(|p| p.display().to_string())
            .unwrap_or_else(|| format!("По умолчанию ({})", default_pin_save_dir().display()));
        let has_custom_default_dir = app.default_save_dir.is_some();

        let weak_theme_sys = dialog_app.downgrade();
        let weak_theme_light = dialog_app.downgrade();
        let weak_theme_dark = dialog_app.downgrade();
        let weak_pick_dir = dialog_app.downgrade();
        let weak_clear_dir = dialog_app.downgrade();
        let weak_clear_general = dialog_app.downgrade();
        let weak_clear_all = dialog_app.downgrade();
        let weak_close = dialog_app.downgrade();

        dialog
            .title("Настройки и кэш")
            .w(px(520.0))
            .overlay_closable(true)
            .child(
                div()
                    .v_flex()
                    .w_full()
                    .gap_4()
                    // 1. Тема оформления
                    .child(
                        div()
                            .v_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(Icon::new(IconName::Palette).xsmall())
                                    .child("Тема интерфейса"),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("btn-theme-system")
                                            .small()
                                            .map(|b| {
                                                if current_theme == AppThemePreference::System {
                                                    b.primary()
                                                } else {
                                                    b.outline()
                                                }
                                            })
                                            .label(theme_preference_label(
                                                AppThemePreference::System,
                                            ))
                                            .on_click(move |_, window, cx| {
                                                _ = weak_theme_sys.update(cx, |this, cx| {
                                                    this.set_theme_preference(
                                                        AppThemePreference::System,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("btn-theme-light")
                                            .small()
                                            .icon(IconName::Sun)
                                            .map(|b| {
                                                if current_theme == AppThemePreference::Light {
                                                    b.primary()
                                                } else {
                                                    b.outline()
                                                }
                                            })
                                            .label(theme_preference_label(
                                                AppThemePreference::Light,
                                            ))
                                            .on_click(move |_, window, cx| {
                                                _ = weak_theme_light.update(cx, |this, cx| {
                                                    this.set_theme_preference(
                                                        AppThemePreference::Light,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("btn-theme-dark")
                                            .small()
                                            .icon(IconName::Moon)
                                            .map(|b| {
                                                if current_theme == AppThemePreference::Dark {
                                                    b.primary()
                                                } else {
                                                    b.outline()
                                                }
                                            })
                                            .label(theme_preference_label(
                                                AppThemePreference::Dark,
                                            ))
                                            .on_click(move |_, window, cx| {
                                                _ = weak_theme_dark.update(cx, |this, cx| {
                                                    this.set_theme_preference(
                                                        AppThemePreference::Dark,
                                                        window,
                                                        cx,
                                                    );
                                                });
                                            }),
                                    ),
                            ),
                    )
                    // 2. Папка сохранения пинов по умолчанию
                    .child(
                        div()
                            .v_flex()
                            .gap_1p5()
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .gap_1p5()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child(Icon::new(IconName::FolderOpen).xsmall())
                                    .child("Папка сохранения оригиналов по умолчанию"),
                            )
                            .child(
                                div()
                                    .p_2()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(cx.theme().border)
                                    .bg(cx.theme().secondary)
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .truncate()
                                    .child(default_dir_label),
                            )
                            .child(
                                div()
                                    .h_flex()
                                    .gap_2()
                                    .child(
                                        Button::new("btn-settings-pick-save-dir")
                                            .outline()
                                            .xsmall()
                                            .icon(IconName::Folder)
                                            .label("Выбрать папку...")
                                            .on_click(move |_, _, cx| {
                                                _ = weak_pick_dir.update(cx, |this, cx| {
                                                    this.pick_default_save_dir(cx);
                                                });
                                            }),
                                    )
                                    .when(has_custom_default_dir, |row| {
                                        row.child(
                                            Button::new("btn-settings-reset-save-dir")
                                                .ghost()
                                                .xsmall()
                                                .icon(IconName::Close)
                                                .label("Сбросить")
                                                .on_click(move |_, _, cx| {
                                                    _ = weak_clear_dir.update(cx, |this, cx| {
                                                        this.clear_default_save_dir(cx);
                                                    });
                                                }),
                                        )
                                    }),
                            ),
                    )
                    // 3. Размеры и очистка дискового кэша
                    .child(
                        div()
                            .v_flex()
                            .gap_2()
                            .p_3()
                            .rounded_md()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().secondary)
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .child("Дисковый кэш"),
                            )
                            .child(cache_stat_row(
                                "Временный кэш (ленты, поиск, похожие):",
                                format!(
                                    "{} файлов · {}",
                                    summary.general_images.files + summary.general_feeds.files,
                                    format_bytes_human(summary.total_general_bytes())
                                ),
                                cx,
                            ))
                            .child(cache_stat_row(
                                "Закреплённый кэш ваших досок:",
                                format!(
                                    "{} файлов · {}",
                                    summary.board_images.files + summary.board_feeds.files,
                                    format_bytes_human(summary.total_board_bytes())
                                ),
                                cx,
                            ))
                            .child(cache_stat_row(
                                "Итого на диске:",
                                format!(
                                    "{} файлов · {}",
                                    summary.total_files(),
                                    format_bytes_human(summary.total_bytes())
                                ),
                                cx,
                            ))
                            .child(
                                div()
                                    .h_flex()
                                    .flex_wrap()
                                    .gap_2()
                                    .pt_1()
                                    .child(
                                        Button::new("btn-settings-clear-general")
                                            .outline()
                                            .xsmall()
                                            .icon(IconName::Delete)
                                            .label("Очистить временный кэш")
                                            .disabled(summary.total_general_bytes() == 0)
                                            .tooltip(
                                                "Удаляет кэш поиска, рекомендаций и чужих досок, сохраняя кэш ваших досок",
                                            )
                                            .on_click(move |_, _, cx| {
                                                _ = weak_clear_general.update(cx, |this, cx| {
                                                    this.clear_general_cache_action(cx);
                                                });
                                            }),
                                    )
                                    .child(
                                        Button::new("btn-settings-clear-all")
                                            .danger()
                                            .xsmall()
                                            .icon(IconName::Delete)
                                            .label("Очистить весь кэш")
                                            .disabled(summary.total_bytes() == 0)
                                            .on_click(move |_, _, cx| {
                                                _ = weak_clear_all.update(cx, |this, cx| {
                                                    this.clear_all_caches_action(cx);
                                                });
                                            }),
                                    ),
                            ),
                    ),
            )
            .footer(
                div().h_flex().w_full().justify_end().child(
                    Button::new("btn-settings-close")
                        .primary()
                        .small()
                        .label("Готово")
                        .on_click(move |_, window, cx| {
                            _ = weak_close.update(cx, |this, cx| {
                                this.close_settings_dialog(window, cx);
                            });
                        }),
                ),
            )
    })
}

fn cache_stat_row(label: &str, value: String, cx: &App) -> impl IntoElement {
    div()
        .h_flex()
        .items_center()
        .justify_between()
        .gap_2()
        .text_xs()
        .child(
            div()
                .text_color(cx.theme().muted_foreground)
                .child(label.to_string()),
        )
        .child(div().font_weight(FontWeight::MEDIUM).child(value))
}
