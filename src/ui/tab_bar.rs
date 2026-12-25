use crate::models::{OpenPinTab, PinData};
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::{Size, *};
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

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

pub fn tab_click_should_duplicate(event: &ClickEvent) -> bool {
    event.click_count() >= 2
}

pub fn tab_click_should_duplicate_count(click_count: usize) -> bool {
    click_count >= 2
}

pub fn render_tab_bar(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    _cx: &App,
) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);
    let total_tabs = app.open_tabs.len();
    let weak_tabs = app_entity.downgrade();

    if total_tabs == 0 {
        return div().into_any_element();
    }

    let weak_reorder = weak_tabs.clone();
    let weak_ctx = weak_tabs.clone();

    let preview_flags: Vec<bool> = app.open_tabs.iter().map(|t| t.is_preview).collect();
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
            let weak_dup = weak_ctx.clone();
            let weak_close = weak_ctx.clone();
            let weak_close_others = weak_ctx.clone();
            let weak_close_right = weak_ctx.clone();
            let weak_close_all = weak_ctx.clone();
            let is_last = ix + 1 >= total_tabs;
            let is_preview = preview_flags.get(ix).copied().unwrap_or(false);

            menu.item(
                PopupMenuItem::new("Открыть копию (новая вкладка)").on_click(move |_, _, cx| {
                    _ = weak_dup.update(cx, |state, cx| state.duplicate_tab(ix, cx));
                }),
            )
            .when(is_preview, |menu| {
                menu.item(
                    PopupMenuItem::new("Закрепить вкладку").on_click(move |_, _, cx| {
                        _ = weak_pin.update(cx, |state, cx| state.pin_tab(ix, cx));
                    }),
                )
            })
            .separator()
            .item(
                PopupMenuItem::new("Закрыть вкладку").on_click(move |_, _, cx| {
                    _ = weak_close.update(cx, |state, cx| state.close_tab(ix, cx));
                }),
            )
            .item(
                PopupMenuItem::new("Закрыть остальные")
                    .disabled(total_tabs <= 1)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_others
                            .update(cx, |state, cx| state.close_other_tabs(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Закрыть справа")
                    .disabled(is_last)
                    .on_click(move |_, _, cx| {
                        _ = weak_close_right
                            .update(cx, |state, cx| state.close_tabs_to_right(ix, cx));
                    }),
            )
            .item(
                PopupMenuItem::new("Закрыть все").on_click(move |_, _, cx| {
                    _ = weak_close_all.update(cx, |state, cx| state.close_all_tabs(cx));
                }),
            )
        })
        .children(app.open_tabs.iter().enumerate().map(|(idx, tab)| {
            let thumb = tab.preview_path.clone().or_else(|| tab.orig_path.clone());
            let title = format_tab_title(tab);
            let is_preview = tab.is_preview;
            let weak_click = weak_tabs.clone();
            let weak_middle = weak_tabs.clone();
            let weak_close = weak_tabs.clone();

            Tab::new()
                .label(title)
                .debug_selector(move || format!("pin-tab-{idx}"))
                .aria_label(tab.pin.display_title(true))
                .when(is_preview, |el| el.italic())
                .when_some(thumb, |el, path| {
                    el.prefix(
                        img(path)
                            .w(px(20.0))
                            .h(px(20.0))
                            .rounded_sm()
                            .object_fit(ObjectFit::Cover),
                    )
                })
                .suffix(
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
                .on_aux_click(move |event: &ClickEvent, _, cx| {
                    if event.is_middle_click() {
                        cx.stop_propagation();
                        _ = weak_middle.update(cx, |state, cx| state.close_tab(idx, cx));
                    }
                })
                .on_click(move |event: &ClickEvent, _, cx| {
                    if tab_click_should_duplicate(event) {
                        _ = weak_click.update(cx, |state, cx| {
                            state.duplicate_tab(idx, cx);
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
