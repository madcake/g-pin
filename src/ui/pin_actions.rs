use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use crate::ui::zoom_viewer::format_original_resolution_label;
use gpui_kit::component::button::*;
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn can_delete_pin_in_details(app: &PinterestApp, tab: &OpenPinTab) -> bool {
    tab.is_board_pin && app.selected_own_board().is_some()
}

pub fn format_pin_metadata_line(tab: &OpenPinTab) -> String {
    let resolution = format_original_resolution_label(tab.orig_image_size.or(tab.pin.orig_size))
        .unwrap_or_else(|| "определяется...".to_string());
    format!(
        "Оригинал: {} | ID: {} | Автор: {} | Доска: {} | Сохранений: {}",
        resolution, tab.pin.id, tab.pin.author, tab.pin.board, tab.pin.repin_count
    )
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
    let repin_pin_id = tab.pin.id.clone();
    let delete_pin_id = tab.pin.id.clone();
    let save_pin_id = tab.pin.id.clone();
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let open_pin_url = tab.pin.pin_url.clone();
    let is_repinning = app.repinning_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_repinning = app.repinning_pin_id.is_some();
    let is_deleting = app.deleting_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_deleting = app.deleting_pin_id.is_some();
    let show_delete_btn = can_delete_pin_in_details(app, tab);
    let repin_btn_id: SharedString = format!("btn-repin-{}", tab.pin.id).into();
    let delete_btn_id: SharedString = format!("btn-delete-pin-{}", tab.pin.id).into();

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
                .when(show_delete_btn, |row| {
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
                            .on_click(move |_, window, cx| {
                                let pin_id = delete_pin_id.clone();
                                _ = weak_req_del.update(cx, |state, cx| {
                                    state.request_delete_pin_confirmation(
                                        pin_id.clone(),
                                        window,
                                        cx,
                                    );
                                });
                            }),
                    )
                }),
        )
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
                .child(format_pin_metadata_line(tab)),
        )
}
