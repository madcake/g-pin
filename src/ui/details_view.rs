use super::recs_grid::render_recs_section;
use super::tab_bar::render_tab_bar;
use crate::state::PinterestApp;
use gpui::*;
use gpui::prelude::FluentBuilder;

pub fn render_details_panel(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let active_idx = app.active_tab_idx.unwrap_or(0);

    div()
        .w(px(520.0))
        .h_full()
        .border_l_1()
        .border_color(rgb(0xdddddd))
        .bg(rgb(0xffffff))
        .flex()
        .flex_col()
        .child(render_tab_bar(app, cx))
        .when_some(app.open_tabs.get(active_idx).cloned(), |el, tab| {
            let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
            let target_board_name = app
                .boards
                .get(app.repin_target_board_idx)
                .map(|b| b.name.clone())
                .unwrap_or_else(|| "Выберите доску".into());

            // Клонируем строки заранее, чтобы ни одно move-замыкание не забирало поля у `tab.pin`
            let repin_pin_id = tab.pin.id.clone();
            let save_pin_id = tab.pin.id.clone();
            let open_pin_url = tab.pin.pin_url.clone();

            el.child(
                div()
                    .id("details-scroll-body")
                    .flex_1()
                    .overflow_y_scroll()
                    .p_3()
                    .when_some(display_img.clone(), |body, path| {
                        body.child(
                            div()
                                .w_full()
                                .flex()
                                .justify_center()
                                .flex_shrink_0()
                                .child(
                                    img(path)
                                        .w(px(460.0))
                                        .max_h(px(620.0))
                                        .rounded_lg()
                                        .object_fit(ObjectFit::Contain),
                                ),
                        )
                    })
                    .when_some(display_img.clone(), |body, path| {
                        body.child(img(path).w(px(460.0)).rounded_lg().object_fit(ObjectFit::Contain))
                    })
                    .child(div().text_xs().text_color(rgb(0x666666)).child(
                        if tab.is_loading_orig {
                            "Загрузка оригинала..."
                        } else if tab.orig_path.is_some() {
                            "Загружен оригинал (orig)"
                        } else {
                            "Показано превью"
                        },
                    ))
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_2()
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .border_1()
                                    .border_color(rgb(0xcccccc))
                                    .rounded_md()
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(|state, _, _, cx| {
                                            if !state.boards.is_empty() {
                                                state.repin_target_board_idx =
                                                    (state.repin_target_board_idx + 1) % state.boards.len();
                                                cx.notify();
                                            }
                                        }),
                                    )
                                    .child(format!("В доску: {} ▾", target_board_name)),
                            )
                            .child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(0xe60023))
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |state, _, _, cx| {
                                            let (Some(client), Some(board)) = (
                                                state.client.clone(),
                                                state.boards.get(state.repin_target_board_idx).cloned(),
                                            ) else {
                                                return;
                                            };

                                            let pin_id = repin_pin_id.clone();
                                            let board_id = board.id.clone();
                                            let board_name = board.name.clone();
                                            let rt = state.rt.clone();
                                            let cache = state.cache.clone();

                                            cx.spawn(async move |this, cx| {
                                                let board_id_req = board_id.clone();
                                                let res = rt
                                                    .spawn(async move {
                                                        client.repin(&board_id_req, &pin_id).await
                                                    })
                                                    .await;
                                                if let Ok(Ok(())) = res {
                                                    cache.clear_feed(&board_id, "pins");
                                                    let _ = this.update(cx, |s, cx| {
                                                        s.status_text = format!(
                                                            "Репин сохранён в «{}»",
                                                            board_name
                                                        );
                                                        cx.notify();
                                                    });
                                                }
                                            })
                                                .detach();
                                        }),
                                    )
                                    .child("Сохранить на доску"),
                            )
                            .child(
                                div()
                                    .px_3()
                                    .py_1()
                                    .rounded_md()
                                    .bg(rgb(0x222222))
                                    .text_color(rgb(0xffffff))
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |_, _, _, _| {
                                            if let Some(src) = &display_img {
                                                if let Some(dest) = rfd::FileDialog::new()
                                                    .set_file_name(format!("pin_{}.jpg", save_pin_id))
                                                    .save_file()
                                                {
                                                    let _ = std::fs::copy(src, dest);
                                                }
                                            }
                                        }),
                                    )
                                    .child("Скачать оригинал"),
                            )
                            .child(
                                div()
                                    .px_2()
                                    .py_1()
                                    .rounded_md()
                                    .border_1()
                                    .border_color(rgb(0xcccccc))
                                    .text_xs()
                                    .cursor_pointer()
                                    .on_mouse_down(
                                        MouseButton::Left,
                                        cx.listener(move |_, _, _, _| {
                                            let _ = open::that(&open_pin_url);
                                        }),
                                    )
                                    .child("В браузере"),
                            ),
                    )
                    .child(
                        div()
                            .text_base()
                            .font_weight(FontWeight::BOLD)
                            .child(tab.pin.display_title(false)),
                    )
                    .when(!tab.pin.description.is_empty(), |body| {
                        body.child(
                            div()
                                .text_sm()
                                .text_color(rgb(0x333333))
                                .child(tab.pin.description.clone()),
                        )
                    })
                    .child(
                        div()
                            .p_2()
                            .rounded_md()
                            .bg(rgb(0xf7f7f7))
                            .text_xs()
                            .text_color(rgb(0x555555))
                            .child(format!(
                                "ID: {} | Автор: {} | Доска: {} | Сохранений: {}",
                                tab.pin.id, tab.pin.author, tab.pin.board, tab.pin.repin_count
                            )),
                    )
                    .child(render_recs_section(&tab, cx)),
            )
        })
}
