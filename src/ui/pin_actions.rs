use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use crate::ui::zoom_viewer::format_original_resolution_label;
use gpui_kit::component::button::*;
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::{ClipboardItem, Image, ImageFormat};
use gpui_kit::*;
use std::path::Path;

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

pub fn sanitize_external_http_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let parsed = reqwest::Url::parse(trimmed).ok()?;
    matches!(parsed.scheme(), "http" | "https").then(|| parsed.to_string())
}

pub fn format_source_domain(raw_link: &str) -> Option<(String, String)> {
    let normalized = sanitize_external_http_url(raw_link)?;
    let parsed = reqwest::Url::parse(&normalized).ok()?;
    let host = parsed.host_str()?.trim_start_matches("www.");
    if host.is_empty() {
        None
    } else {
        Some((normalized, host.to_string()))
    }
}

pub fn image_format_from_bytes_and_path(bytes: &[u8], path: &Path) -> ImageFormat {
    if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
        return ImageFormat::Png;
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return ImageFormat::Jpeg;
    }
    if bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP") {
        return ImageFormat::Webp;
    }
    if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
        return ImageFormat::Gif;
    }
    match path
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .as_deref()
    {
        Some("png") => ImageFormat::Png,
        Some("webp") => ImageFormat::Webp,
        Some("gif") => ImageFormat::Gif,
        _ => ImageFormat::Jpeg,
    }
}

fn copy_text_to_clipboard(
    text: String,
    feedback: &'static str,
    weak_app: &WeakEntity<PinterestApp>,
    cx: &mut App,
) {
    cx.write_to_clipboard(ClipboardItem::new_string(text));
    _ = weak_app.update(cx, |state, cx| {
        state.set_status(feedback);
        cx.notify();
    });
}

fn copy_image_file_to_clipboard(
    path: &Path,
    weak_app: &WeakEntity<PinterestApp>,
    cx: &mut App,
) {
    match std::fs::read(path) {
        Ok(bytes) if !bytes.is_empty() => {
            let format = image_format_from_bytes_and_path(&bytes, path);
            let image = Image::from_bytes(format, bytes);
            cx.write_to_clipboard(ClipboardItem::new_image(&image));
            _ = weak_app.update(cx, |state, cx| {
                state.set_status("Изображение скопировано в буфер обмена");
                cx.notify();
            });
        }
        Ok(_) => {
            _ = weak_app.update(cx, |state, cx| {
                state.set_error_status("Файл изображения пуст");
                cx.notify();
            });
        }
        Err(err) => {
            _ = weak_app.update(cx, |state, cx| {
                state.set_error_status(format!("Не удалось прочитать изображение: {err}"));
                cx.notify();
            });
        }
    }
}

pub fn render_pin_actions_and_meta(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    tab: &OpenPinTab,
    cx: &App,
) -> impl IntoElement {
    let weak_repin = app_entity.downgrade();
    let weak_save = app_entity.downgrade();
    let weak_copy_img = app_entity.downgrade();
    let weak_copy_url = app_entity.downgrade();
    let weak_copy_id = app_entity.downgrade();
    let weak_req_del = app_entity.downgrade();
    let weak_author = app_entity.downgrade();
    let repin_pin_id = tab.pin.id.clone();
    let delete_pin_id = tab.pin.id.clone();
    let save_pin_id = tab.pin.id.clone();
    let copy_pin_id = tab.pin.id.clone();
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let copy_img_path = display_img.clone();
    let open_pin_url = tab.pin.pin_url.clone();
    let copy_pin_url = tab.pin.pin_url.clone();
    let source_link = format_source_domain(&tab.pin.link);
    let is_repinning = app.repinning_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_repinning = app.repinning_pin_id.is_some();
    let is_deleting = app.deleting_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_deleting = app.deleting_pin_id.is_some();
    let show_delete_btn = can_delete_pin_in_details(app, tab);
    let has_repin_sections = app
        .repin_sections_board_id
        .as_deref()
        .is_some_and(|bid| app.sections_select_items_for_board(bid).len() > 1);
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
    let author_username = tab
        .pin
        .author_username
        .as_deref()
        .map(str::trim)
        .filter(|u| !u.is_empty())
        .map(str::to_string);
    let author_display = tab.pin.author.clone();
    let repin_btn_id: SharedString = format!("btn-repin-{}", tab.pin.id).into();
    let delete_btn_id: SharedString = format!("btn-delete-pin-{}", tab.pin.id).into();
    let author_btn_id: SharedString = format!("btn-author-boards-{}", tab.pin.id).into();

    div()
        .v_flex()
        .w_full()
        .gap_3()
        // Выбор доски + поддоски (если есть) + кнопка Репин
        .child(
            div()
                .h_flex()
                .flex_wrap()
                .gap_2()
                .child(
                    div().flex_1().min_w(px(150.0)).child(
                        Select::new(&app.repin_board_select)
                            .small()
                            .placeholder("Выберите доску для репина"),
                    ),
                )
                .when(has_repin_sections, |row| {
                    row.child(
                        div().flex_1().min_w(px(140.0)).child(
                            Select::new(&app.repin_section_select)
                                .small()
                                .placeholder("Поддоска (необязательно)"),
                        ),
                    )
                })
                .child(
                    Button::new(repin_btn_id)
                        .danger()
                        .small()
                        .icon(IconName::Plus)
                        .loading(is_repinning)
                        .disabled(any_repinning || any_deleting)
                        .tooltip("Сохранить пин на выбранную доску или поддоску")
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
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(if fb.is_error {
                        cx.theme().danger.opacity(0.45)
                    } else {
                        cx.theme().primary.opacity(0.45)
                    })
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(if fb.is_error {
                        cx.theme().danger
                    } else {
                        cx.theme().primary
                    })
                    .child(
                        Icon::new(if fb.is_error {
                            IconName::TriangleAlert
                        } else {
                            IconName::Check
                        })
                        .xsmall(),
                    )
                    .child(fb.message),
            )
        })
        .when_some(delete_feedback, |col, fb| {
            col.child(
                div()
                    .h_flex()
                    .items_center()
                    .gap_1p5()
                    .px_2p5()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().danger.opacity(0.45))
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(Icon::new(IconName::TriangleAlert).xsmall())
                    .child(fb.message),
            )
        })
        // Действия: Скачать / Копировать фото / В браузере / Копировать URL / Источник / Удалить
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
                        .tooltip("Сохранить файл на диск (⌘S)")
                        .on_click(move |_, _, cx| {
                            let pin_id = save_pin_id.clone();
                            let src = display_img.clone();
                            _ = weak_save.update(cx, |state, cx| {
                                state.save_pin_original(pin_id.clone(), src.clone(), cx);
                            });
                        }),
                )
                .child(
                    Button::new("btn-copy-image")
                        .outline()
                        .small()
                        .icon(IconName::Copy)
                        .label("Копировать фото")
                        .disabled(copy_img_path.is_none())
                        .tooltip("Скопировать изображение пина в буфер обмена")
                        .on_click(move |_, _, cx| {
                            if let Some(ref path) = copy_img_path {
                                copy_image_file_to_clipboard(path, &weak_copy_img, cx);
                            }
                        }),
                )
                .child(
                    Button::new("btn-open-browser")
                        .outline()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label("В браузере")
                        .tooltip("Открыть страницу пина на Pinterest")
                        .on_click(move |_, _, cx| {
                            cx.open_url(&open_pin_url);
                        }),
                )
                .child(
                    Button::new("btn-copy-pin-url")
                        .outline()
                        .small()
                        .icon(IconName::Copy)
                        .label("Копировать URL")
                        .tooltip("Скопировать ссылку на пин")
                        .on_click(move |_, _, cx| {
                            copy_text_to_clipboard(
                                copy_pin_url.clone(),
                                "Ссылка на пин скопирована",
                                &weak_copy_url,
                                cx,
                            );
                        }),
                )
                .when_some(source_link, |row, (source_url, domain)| {
                    row.child(
                        Button::new("btn-open-source-link")
                            .outline()
                            .small()
                            .icon(IconName::Globe)
                            .label(format!("Источник: {}", domain))
                            .tooltip(source_url.clone())
                            .on_click(move |_, _, cx| {
                                cx.open_url(&source_url);
                            }),
                    )
                })
                .when(show_delete_btn, |row| {
                    row.child(
                        Button::new(delete_btn_id)
                            .outline()
                            .small()
                            .icon(IconName::Delete)
                            .loading(is_deleting)
                            .disabled(any_deleting || any_repinning)
                            .tooltip("Удалить пин с текущей доски (⌘⌫)")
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
                .h_flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_2()
                .p_2()
                .rounded_md()
                .bg(cx.theme().secondary)
                .child(
                    div()
                        .flex_1()
                        .min_w_0()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(format_pin_metadata_line(tab)),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .when_some(author_username, |row, username| {
                            row.child(
                                Button::new(author_btn_id)
                                    .ghost()
                                    .xsmall()
                                    .icon(IconName::LayoutDashboard)
                                    .label(format!("Доски @{}", username))
                                    .tooltip(format!(
                                        "Открыть доски автора {} (@{}) в левой колонке",
                                        author_display, username
                                    ))
                                    .on_click(move |_, window, cx| {
                                        let u = username.clone();
                                        let name = author_display.clone();
                                        _ = weak_author.update(cx, |state, cx| {
                                            state.open_author_boards(
                                                &u,
                                                Some(name.as_str()),
                                                window,
                                                cx,
                                            );
                                        });
                                    }),
                            )
                        })
                        .child(
                            Button::new("btn-copy-pin-id")
                                .ghost()
                                .xsmall()
                                .icon(IconName::Copy)
                                .label(format!("ID: {}", copy_pin_id))
                                .tooltip("Скопировать ID пина")
                                .on_click(move |_, _, cx| {
                                    copy_text_to_clipboard(
                                        copy_pin_id.clone(),
                                        "ID пина скопирован",
                                        &weak_copy_id,
                                        cx,
                                    );
                                }),
                        ),
                ),
        )
}
