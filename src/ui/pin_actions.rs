use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn can_delete_pin_in_details(app: &PinterestApp, tab: &OpenPinTab) -> bool {
    tab.is_board_pin && app.selected_own_board().is_some()
}

pub fn render_pin_actions_and_meta(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    tab: &OpenPinTab,
    cx: &App,
) -> impl IntoElement {
    let weak_repin = app_entity.downgrade();
    let weak_save = app_entity.downgrade();
    let weak_req_del = app_entity.downgrade();
    let weak_confirm_del = app_entity.downgrade();
    let weak_cancel_del = app_entity.downgrade();
    let repin_pin_id = tab.pin.id.clone();
    let delete_pin_id = tab.pin.id.clone();
    let confirm_delete_pin_id = tab.pin.id.clone();
    let save_pin_id = tab.pin.id.clone();
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let open_pin_url = tab.pin.pin_url.clone();
    let is_repinning = app.repinning_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_repinning = app.repinning_pin_id.is_some();
    let is_deleting = app.deleting_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_deleting = app.deleting_pin_id.is_some();
    let is_confirming_delete = app.confirm_delete_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let show_delete_btn = can_delete_pin_in_details(app, tab);
    let board_name = app
        .selected_board()
        .map(|b| b.name)
        .unwrap_or_else(|| "доски".into());
    let repin_feedback = app
        .repin_feedback
        .as_ref()
        .filter(|fb| fb.pin_id == tab.pin.id)
        .cloned();
    let delete_feedback = app
        .delete_feedback
        .as_ref()
        .filter(|fb| fb.pin_id == tab.pin.id)
        .cloned();
    let repin_btn_id: SharedString = format!("btn-repin-{}", tab.pin.id).into();
    let delete_btn_id: SharedString = format!("btn-delete-pin-{}", tab.pin.id).into();
    let confirm_delete_btn_id: SharedString = format!("btn-confirm-delete-pin-{}", tab.pin.id).into();
    let cancel_delete_btn_id: SharedString = format!("btn-cancel-delete-pin-{}", tab.pin.id).into();

    div()
        .v_flex()
        .w_full()
        .gap_3()
        // Выбор доски + кнопка Репин
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(
                    div().flex_1().min_w_0().child(
                        Select::new(&app.repin_board_select)
                            .small()
                            .placeholder("Выберите доску для репина"),
                    ),
                )
                .child(
                    Button::new(repin_btn_id)
                        .danger()
                        .small()
                        .icon(IconName::Plus)
                        .loading(is_repinning)
                        .disabled(any_repinning || any_deleting)
                        .label(if is_repinning {
                            "Сохранение..."
                        } else {
                            "Сохранить на доску"
                        })
                        .on_click(move |_, _, cx| {
                            let pin_id = repin_pin_id.clone();
                            _ = weak_repin.update(cx, |state, cx| {
                                state.repin_pin(pin_id.clone(), cx);
                            });
                        }),
                ),
        )
        .when_some(repin_feedback, |col, fb| {
            col.child(
                div()
                    .text_xs()
                    .text_color(if fb.is_error {
                        cx.theme().danger
                    } else {
                        cx.theme().success
                    })
                    .child(fb.message),
            )
        })
        // Скачать оригинал / Открыть в браузере / Удалить с доски
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    Button::new("btn-download-orig")
                        .primary()
                        .small()
                        .icon(IconName::ArrowDown)
                        .label("Скачать оригинал")
                        .on_click(move |_, _, cx| {
                            let pin_id = save_pin_id.clone();
                            let src = display_img.clone();
                            _ = weak_save.update(cx, |state, cx| {
                                state.save_pin_original(pin_id.clone(), src.clone(), cx);
                            });
                        }),
                )
                .child(
                    Button::new("btn-open-browser")
                        .outline()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label("В браузере")
                        .on_click(move |_, _, cx| {
                            cx.open_url(&open_pin_url);
                        }),
                )
                .when(show_delete_btn && !is_confirming_delete, |row| {
                    row.child(
                        Button::new(delete_btn_id)
                            .outline()
                            .small()
                            .icon(IconName::Delete)
                            .loading(is_deleting)
                            .disabled(any_deleting || any_repinning)
                            .label(if is_deleting {
                                "Удаление..."
                            } else {
                                "Удалить с доски"
                            })
                            .on_click(move |_, _, cx| {
                                let pin_id = delete_pin_id.clone();
                                _ = weak_req_del.update(cx, |state, cx| {
                                    state.request_delete_pin_confirmation(pin_id.clone(), cx);
                                });
                            }),
                    )
                }),
        )
        .when(show_delete_btn && is_confirming_delete, |col| {
            col.child(
                div()
                    .h_flex()
                    .flex_wrap()
                    .items_center()
                    .gap_2()
                    .p_2()
                    .rounded_md()
                    .bg(cx.theme().secondary)
                    .border_1()
                    .border_color(cx.theme().danger)
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_xs()
                            .text_color(cx.theme().foreground)
                            .child(format!("Удалить пин с доски «{}»?", board_name)),
                    )
                    .child(
                        Button::new(confirm_delete_btn_id)
                            .danger()
                            .xsmall()
                            .loading(is_deleting)
                            .disabled(any_deleting)
                            .label("Удалить")
                            .on_click(move |_, _, cx| {
                                let pin_id = confirm_delete_pin_id.clone();
                                _ = weak_confirm_del.update(cx, |state, cx| {
                                    state.delete_pin_from_board(pin_id.clone(), cx);
                                });
                            }),
                    )
                    .child(
                        Button::new(cancel_delete_btn_id)
                            .ghost()
                            .xsmall()
                            .disabled(any_deleting)
                            .label("Отмена")
                            .on_click(move |_, _, cx| {
                                _ = weak_cancel_del.update(cx, |state, cx| {
                                    state.cancel_delete_pin(cx);
                                });
                            }),
                    ),
            )
        })
        .when_some(delete_feedback, |col, fb| {
            col.child(
                div()
                    .text_xs()
                    .text_color(if fb.is_error {
                        cx.theme().danger
                    } else {
                        cx.theme().success
                    })
                    .child(fb.message),
            )
        })
        // Заголовок, описание и метаданные
        .child(
            div()
                .text_base()
                .font_weight(FontWeight::BOLD)
                .child(tab.pin.display_title(false)),
        )
        .when(!tab.pin.description.is_empty(), |col| {
            col.child(div().text_sm().child(tab.pin.description.clone()))
        })
        .child(
            div()
                .p_2()
                .rounded_md()
                .bg(cx.theme().secondary)
                .text_xs()
                .text_color(cx.theme().muted_foreground)
                .child(format!(
                    "ID: {} | Автор: {} | Доска: {} | Сохранений: {}",
                    tab.pin.id, tab.pin.author, tab.pin.board, tab.pin.repin_count
                )),
        )
}
