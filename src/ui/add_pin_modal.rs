use crate::state::PinterestApp;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::*;
use gpui_kit::component::dialog::{DialogFooter, DialogId};
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::cell::Cell;
use std::path::PathBuf;

pub struct AddPinForm {
    pub image_url: Entity<InputState>,
    pub title: Entity<InputState>,
    pub description: Entity<InputState>,
    pub link: Entity<InputState>,
    pub local_image_path: Option<PathBuf>,
    pub error_message: Option<String>,
    pub is_submitting: bool,
}

impl AddPinForm {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            image_url: cx.new(|cx| {
                InputState::new(window, cx).placeholder("URL изображения (https://...)")
            }),
            title: cx.new(|cx| InputState::new(window, cx).placeholder("Название пина")),
            description: cx.new(|cx| InputState::new(window, cx).placeholder("Описание пина")),
            link: cx.new(|cx| {
                InputState::new(window, cx).placeholder("Ссылка на источник (необязательно)")
            }),
            local_image_path: None,
            error_message: None,
            is_submitting: false,
        }
    }
}

pub fn open_add_pin_dialog_window(
    app_entity: &Entity<PinterestApp>,
    window: &mut Window,
    cx: &mut App,
) -> DialogId {
    let weak_app = app_entity.downgrade();
    let initial_focus = Cell::new(true);

    window.open_dialog(cx, move |dialog, window, cx| {
        let Some(app_entity) = weak_app.upgrade() else {
            return dialog.title("Новый пин");
        };
        let (
            image_url,
            title_input,
            description_input,
            link_input,
            local_path,
            error_message,
            is_submitting,
            board_name,
            add_section_select,
            has_sections,
        ) = {
            let app = app_entity.read(cx);
            let has_sections = app
                .selected_own_board()
                .is_some_and(|b| app.sections_select_items_for_board(&b.id).len() > 1);
            (
                app.add_form.image_url.clone(),
                app.add_form.title.clone(),
                app.add_form.description.clone(),
                app.add_form.link.clone(),
                app.add_form.local_image_path.clone(),
                app.add_form.error_message.clone(),
                app.add_form.is_submitting,
                app.selected_own_board()
                    .map(|b| b.name)
                    .unwrap_or_else(|| "Не выбрана".into()),
                app.add_section_select.clone(),
                has_sections,
            )
        };

        if initial_focus.replace(false) {
            image_url.focus_handle(cx).focus(window, cx);
        }

        let has_local_file = local_path.is_some();
        let file_label = local_path
            .as_ref()
            .and_then(|p| p.file_name().and_then(|n| n.to_str()))
            .map(|name| format!("Файл: {name}"))
            .unwrap_or_else(|| "Файл не выбран (JPG, PNG, WEBP, GIF)".to_string());

        let weak_pick = app_entity.downgrade();
        let weak_clear_file = app_entity.downgrade();
        let weak_cancel = app_entity.downgrade();
        let weak_publish = app_entity.downgrade();
        let weak_ok = app_entity.downgrade();

        dialog
            .title(format!("Новый пин в «{}»", board_name))
            .width(px(480.0))
            .centered()
            .overlay_closable(!is_submitting)
            .close_button(!is_submitting)
            .on_ok(move |_, window, cx| {
                _ = weak_ok.update(cx, |state, cx| {
                    state.submit_new_pin(window, cx);
                });
                false
            })
            .content(move |content, _, cx| {
                let weak_pick = weak_pick.clone();
                let weak_clear_file = weak_clear_file.clone();
                let error_message = error_message.clone();
                let file_label = file_label.clone();

                content
                    .v_flex()
                    .gap_2p5()
                    .child(
                        div()
                            .v_flex()
                            .gap_1p5()
                            .p_2()
                            .rounded_md()
                            .bg(cx.theme().secondary)
                            .border_1()
                            .border_color(cx.theme().border)
                            .child(
                                div()
                                    .h_flex()
                                    .items_center()
                                    .justify_between()
                                    .gap_2()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_xs()
                                            .text_color(if has_local_file {
                                                cx.theme().foreground
                                            } else {
                                                cx.theme().muted_foreground
                                            })
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(file_label),
                                    )
                                    .child(
                                        div()
                                            .h_flex()
                                            .gap_1()
                                            .child(
                                                Button::new("btn-pick-pin-image")
                                                    .outline()
                                                    .xsmall()
                                                    .icon(IconName::FolderOpen)
                                                    .disabled(is_submitting)
                                                    .label("Выбрать файл…")
                                                    .on_click(move |_, _, cx| {
                                                        _ = weak_pick.update(cx, |state, cx| {
                                                            state.pick_local_pin_image(cx);
                                                        });
                                                    }),
                                            )
                                            .when(has_local_file, |row| {
                                                row.child(
                                                    Button::new("btn-clear-pin-image")
                                                        .ghost()
                                                        .xsmall()
                                                        .icon(IconName::Close)
                                                        .disabled(is_submitting)
                                                        .on_click(move |_, _, cx| {
                                                            _ = weak_clear_file.update(
                                                                cx,
                                                                |state, cx| {
                                                                    state.clear_local_pin_image(cx);
                                                                },
                                                            );
                                                        }),
                                                )
                                            }),
                                    ),
                            )
                            .when(!has_local_file, |col| {
                                col.child(Input::new(&image_url).small().disabled(is_submitting))
                            }),
                    )
                    .child(Input::new(&title_input).small().disabled(is_submitting))
                    .child(Input::new(&description_input).small().disabled(is_submitting))
                    .child(Input::new(&link_input).small().disabled(is_submitting))
                    .when(has_sections, |col| {
                        col.child(
                            div()
                                .v_flex()
                                .gap_1()
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(cx.theme().muted_foreground)
                                        .child("Поддоска"),
                                )
                                .child(
                                    Select::new(&add_section_select)
                                        .small()
                                        .disabled(is_submitting)
                                        .placeholder("Всю доску (без поддоски)"),
                                ),
                        )
                    })
                    .when_some(error_message, |col, err| {
                        col.child(
                            div()
                                .text_xs()
                                .text_color(cx.theme().danger)
                                .child(err),
                        )
                    })
            })
            .footer(
                DialogFooter::new()
                    .child(
                        Button::new("btn-cancel-add-pin")
                            .outline()
                            .small()
                            .disabled(is_submitting)
                            .label("Отмена")
                            .on_click(move |_, window, cx| {
                                _ = weak_cancel.update(cx, |state, cx| {
                                    state.close_add_pin_dialog(window, cx);
                                });
                            }),
                    )
                    .child(
                        Button::new("btn-publish-pin")
                            .danger()
                            .small()
                            .loading(is_submitting)
                            .disabled(is_submitting)
                            .label(if is_submitting {
                                "Публикация..."
                            } else {
                                "Опубликовать пин"
                            })
                            .on_click(move |_, window, cx| {
                                _ = weak_publish.update(cx, |state, cx| {
                                    state.submit_new_pin(window, cx);
                                });
                            }),
                    ),
            )
    })
}
