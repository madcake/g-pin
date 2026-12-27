use crate::models::{OpenPinTab, PinData};
use crate::state::PinterestApp;
use crate::ui::zoom_viewer::format_original_resolution_label;
use gpui_kit::component::button::*;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Size, *};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::collections::HashSet;

pub const TAB_LABEL_MAX_CHARS: usize = 20;
pub const TAB_MAX_WIDTH: f32 = 220.0;

pub fn format_pin_tab_title(pin: &PinData) -> String {
    let raw = pin.display_title(true);
    let mut chars = raw.chars();
    let short: String = chars.by_ref().take(TAB_LABEL_MAX_CHARS).collect();
    if chars.next().is_some() {
        format!("{short}…")
    } else {
        short
    }
}

pub fn format_tab_title(tab: &OpenPinTab) -> String {
    format_pin_tab_title(&tab.pin)
}

pub fn format_tab_zoom_badge(target_zoom: f32) -> Option<String> {
    if (target_zoom - 1.0).abs() > 0.02 {
        Some(format!("{}%", (target_zoom * 100.0).round() as i32))
    } else {
        None
    }
}

pub fn format_tab_tooltip_from_saved(
    saved: &crate::models::SavedTabState,
    orig_size: Option<(u32, u32)>,
) -> String {
    let title = saved.pin.display_title(false);
    let mut details = Vec::new();
    if saved.is_locked {
        details.push("Закреплена постоянно".to_string());
    } else if saved.is_preview {
        details.push("Предпросмотр (двойной клик — закрепить)".to_string());
    }
    if saved.is_board_pin {
        details.push("На вашей доске".to_string());
    }
    if let Some(res) = format_original_resolution_label(orig_size.or(saved.pin.orig_size)) {
        details.push(res);
    }
    if let Some(zoom_badge) = format_tab_zoom_badge(saved.zoom) {
        details.push(format!("Масштаб: {zoom_badge}"));
    }
    let author = saved.pin.author.trim();
    if !author.is_empty() && author != "Неизвестен" {
        details.push(format!("Автор: {author}"));
    }
    let board = saved.pin.board.trim();
    if !board.is_empty() && board != "—" {
        details.push(format!("Доска: {board}"));
    }
    if details.is_empty() {
        title
    } else {
        format!("{title}\n{}", details.join(" · "))
    }
}

pub fn format_tab_tooltip(tab: &OpenPinTab) -> String {
    let saved = crate::models::SavedTabState {
        pin: tab.pin.clone(),
        is_preview: tab.is_preview,
        is_board_pin: tab.is_board_pin,
        is_locked: tab.is_locked,
        zoom: tab.target_zoom,
        pan_x: tab.target_pan_x,
        pan_y: tab.target_pan_y,
    };
    format_tab_tooltip_from_saved(&saved, tab.orig_image_size)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabDoubleClickAction {
    None,
    PinPreview,
}

pub fn tab_double_click_action(is_preview: bool) -> TabDoubleClickAction {
    if is_preview {
        TabDoubleClickAction::PinPreview
    } else {
        TabDoubleClickAction::None
    }
}

pub fn tab_click_should_pin_preview(event: &ClickEvent, is_preview: bool) -> bool {
    event.click_count() >= 2 && tab_double_click_action(is_preview) == TabDoubleClickAction::PinPreview
}

pub fn has_duplicate_tabs(tabs: &[OpenPinTab]) -> bool {
    let mut seen = HashSet::with_capacity(tabs.len());
    tabs.iter().any(|t| !seen.insert(t.pin.id.as_str()))
}

pub fn render_tab_bar(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);
    let total_tabs = app.open_tabs.len();
    let weak_tabs = app_entity.downgrade();

    if total_tabs == 0 {
        return div().into_any_element();
    }

    let weak_reorder = weak_tabs.clone();
    let weak_ctx = weak_tabs.clone();
    let has_closed_history = !app.closed_tabs.is_empty();
    let has_dups = has_duplicate_tabs(&app.open_tabs);

    let tab_flags: Vec<(bool, bool, String, String)> = app
        .open_tabs
        .iter()
        .map(|t| {
            (
                t.is_preview,
                t.is_locked,
                t.pin.id.clone(),
                t.pin.pin_url.clone(),
            )
        })
        .collect();
    let has_closable_others = tab_flags.iter().filter(|(_, locked, _, _)| !locked).count();
    let tab_srcs: Vec<Option<std::path::PathBuf>> = app
        .open_tabs
        .iter()
        .map(|t| t.orig_path.clone().or_else(|| t.preview_path.clone()))
        .collect();

    TabBar::new("open-pins-tab-bar")
        .with_variant(TabVariant::Segmented)
        .with_size(Size::Small)
        .max_width(px(TAB_MAX_WIDTH))
        .menu(total_tabs > 1)
        .track_scroll(&app.tab_bar_scroll)
        .selected_index(active_idx)
        .on_reorder(move |from, to, _, cx| {
            _ = weak_reorder.update(cx, |state, cx| {
                state.reorder_tabs(from, to, cx);
            });
        })
        .context_menu(move |ix, menu, _, _| {
            let weak_pin = weak_ctx.clone();
            let weak_lock = weak_ctx.clone();
            let weak_dup = weak_ctx.clone();
            let weak_reveal = weak_ctx.clone();
            let weak_save = weak_ctx.clone();
            let weak_reopen = weak_ctx.clone();
            let weak_close = weak_ctx.clone();
            let weak_close_left = weak_ctx.clone();
            let weak_close_others = weak_ctx.clone();
            let weak_close_right = weak_ctx.clone();
            let weak_close_dups = weak_ctx.clone();
            let weak_close_all = weak_ctx.clone();
            let (is_preview, is_locked, pin_id, pin_url) = tab_flags
                .get(ix)
                .cloned()
                .unwrap_or((false, false, String::new(), String::new()));
            let save_src = tab_srcs.get(ix).cloned().flatten();
            let copy_url = pin_url.clone();
            let open_url = pin_url;
            let has_left_closable = tab_flags
                .iter()
                .take(ix)
                .any(|(_, locked, _, _)| !locked);
            let has_right_closable = tab_flags
                .iter()
                .skip(ix + 1)
                .any(|(_, locked, _, _)| !locked);
            let can_close_others = tab_flags
                .iter()
                .enumerate()
                .any(|(i, (_, locked, _, _))| i != ix && !locked);
            let lock_label = if is_locked {
                "Открепить вкладку"
            } else {
                "Зафиксировать слева"
            };

            menu.when(is_preview, |menu| {
                menu.item(
                    PopupMenuItem::new("Закрепить вкладку").on_click(move |_, _, cx| {
                        _ = weak_pin.update(cx, |state, cx| state.pin_tab(ix, cx));
                    }),
                )
            })
            .item(
                PopupMenuItem::new(lock_label)
                    .icon(IconName::Star)
                    .on_click(move |_, _, cx| {
                        _ = weak_lock.update(cx, |state, cx| state.toggle_lock_tab(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Открыть копию (новая вкладка)").on_click(move |_, _, cx| {
                    _ = weak_dup.update(cx, |state, cx| state.duplicate_tab(ix, cx));
                }),
            )
            .item(
                PopupMenuItem::new("Показать в ленте").on_click(move |_, _, cx| {
                    _ = weak_reveal.update(cx, |state, cx| state.reveal_tab_pin_in_feed(ix, cx));
                }),
            )
            .separator()
            .item(
                PopupMenuItem::new("Копировать ссылку")
                    .icon(IconName::Copy)
                    .disabled(copy_url.is_empty())
                    .on_click(move |_, _, cx| {
                        cx.write_to_clipboard(ClipboardItem::new_string(copy_url.clone()));
                    }),
            )
            .item(
                PopupMenuItem::new("Открыть в браузере")
                    .icon(IconName::ExternalLink)
                    .disabled(open_url.is_empty())
                    .on_click(move |_, _, cx| {
                        cx.open_url(&open_url);
                    }),
            )
            .item(
                PopupMenuItem::new("Сохранить изображение...")
                    .icon(IconName::ArrowDown)
                    .disabled(save_src.is_none())
                    .on_click(move |_, _, cx| {
                        let pin_id = pin_id.clone();
                        let src = save_src.clone();
                        _ = weak_save.update(cx, |state, cx| {
                            state.save_pin_original(pin_id.clone(), src.clone(), cx);
                        });
                    }),
            )
            .when(has_closed_history, |menu| {
                menu.item(
                    PopupMenuItem::new("Открыть закрытую вкладку (⌘⇧T)")
                        .icon(IconName::Undo)
                        .on_click(move |_, _, cx| {
                            _ = weak_reopen.update(cx, |state, cx| state.reopen_closed_tab(cx));
                        }),
                )
            })
            .separator()
            .item(
                PopupMenuItem::new("Закрыть вкладку")
                    .disabled(is_locked)
                    .on_click(move |_, _, cx| {
                        _ = weak_close.update(cx, |state, cx| state.close_tab(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Закрыть слева")
                    .disabled(!has_left_closable)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_left
                            .update(cx, |state, cx| state.close_tabs_to_left(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Закрыть остальные")
                    .disabled(!can_close_others)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_others
                            .update(cx, |state, cx| state.close_other_tabs(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Закрыть справа")
                    .disabled(!has_right_closable)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_right
                            .update(cx, |state, cx| state.close_tabs_to_right(ix, cx));
                    }),
            )
            .when(has_dups, |menu| {
                menu.item(
                    PopupMenuItem::new("Закрыть дубликаты").on_click(move |_, _, cx| {
                        _ = weak_close_dups
                            .update(cx, |state, cx| state.close_duplicate_tabs(cx));
                    }),
                )
            })
            .item(
                PopupMenuItem::new("Закрыть все")
                    .disabled(has_closable_others == 0)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_all.update(cx, |state, cx| state.close_all_tabs(cx));
                    }),
            )
        })
        .children(app.open_tabs.iter().enumerate().map(|(idx, tab)| {
            let thumb = tab.preview_path.clone().or_else(|| tab.orig_path.clone());
            let title = format_tab_title(tab);
            let tooltip_text = format_tab_tooltip(tab);
            let is_preview = tab.is_preview;
            let is_locked = tab.is_locked;
            let is_board_pin = tab.is_board_pin;
            let is_loading = tab.is_loading_orig || tab.is_loading_recs;
            let zoom_badge = format_tab_zoom_badge(tab.target_zoom);
            let primary_color = cx.theme().primary;
            let muted_color = cx.theme().muted_foreground;
            let weak_click = weak_tabs.clone();
            let weak_middle = weak_tabs.clone();
            let weak_close = weak_tabs.clone();

            let prefix_el = h_flex()
                .items_center()
                .gap_1()
                .when(is_locked, |row| {
                    row.child(Icon::new(IconName::StarFill).size_3().text_color(primary_color))
                })
                .when_some(thumb, |row, path| {
                    row.child(
                        img(path)
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded_sm()
                            .object_fit(ObjectFit::Cover),
                    )
                })
                .when(!is_locked && is_board_pin, |row| {
                    row.child(
                        div()
                            .w(px(6.0))
                            .h(px(6.0))
                            .rounded_full()
                            .bg(primary_color),
                    )
                });

            let suffix_el = h_flex()
                .items_center()
                .gap_1()
                .when(is_loading, |row| {
                    row.child(Icon::new(IconName::Loader).size_3().text_color(muted_color))
                })
                .when_some(zoom_badge, |row, badge| {
                    row.child(
                        div()
                            .text_xs()
                            .text_color(muted_color)
                            .child(badge),
                    )
                })
                .when(!is_locked, |row| {
                    row.child(
                        Button::new(("close-pin-tab", idx))
                            .debug_selector(move || format!("close-pin-tab-{idx}"))
                            .ghost()
                            .xsmall()
                            .icon(IconName::Close)
                            .tab_stop(false)
                            .on_click(move |_, _, cx| {
                                cx.stop_propagation();
                                _ = weak_close.update(cx, |state, cx| state.close_tab(idx, cx));
                            }),
                    )
                });

            Tab::new()
                .label(if is_locked { String::new() } else { title })
                .debug_selector(move || format!("pin-tab-{idx}"))
                .aria_label(tab.pin.display_title(true))
                .tooltip(move |window, cx| Tooltip::new(tooltip_text.clone()).build(window, cx))
                .when(is_preview, |el| el.italic())
                .prefix(prefix_el)
                .suffix(suffix_el)
                .on_aux_click(move |event: &ClickEvent, _, cx| {
                    if event.is_middle_click() && !is_locked {
                        cx.stop_propagation();
                        _ = weak_middle.update(cx, |state, cx| state.close_tab(idx, cx));
                    }
                })
                .on_click(move |event: &ClickEvent, _, cx| {
                    if tab_click_should_pin_preview(event, is_preview) {
                        _ = weak_click.update(cx, |state, cx| {
                            state.pin_tab(idx, cx);
                            state.set_active_tab(idx, cx);
                        });
                    } else {
                        _ = weak_click.update(cx, |state, cx| {
                            state.set_active_tab(idx, cx);
                        });
                    }
                })
        }))
        .into_any_element()
}
