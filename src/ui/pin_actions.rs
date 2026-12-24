use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::select::Select;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_pin_actions_and_meta(
    app: &PinterestApp,
    tab: &OpenPinTab,
    cx: &mut Context<PinterestApp>,
) -> impl IntoElement {
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let repin_pin_id = tab.pin.id.clone();
    let save_pin_id = tab.pin.id.clone();
    let open_pin_url = tab.pin.pin_url.clone();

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
                    div().flex_1().child(
                        Select::new(&app.repin_board_select)
                            .small()
                            .placeholder("Выберите доску для репина"),
                    ),
                )
                .child(
                    Button::new("btn-repin")
                        .danger()
                        .small()
                        .icon(IconName::Plus)
                        .label("Сохранить на доску")
                        .on_click(cx.listener(move |state, _, _, cx| {
                            let (Some(client), Some(board)) =
                                (state.client.clone(), state.selected_repin_board(cx))
                            else {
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
                                    .spawn(async move { client.repin(&board_id_req, &pin_id).await })
                                    .await;
                                if let Ok(Ok(())) = res {
                                    cache.clear_feed(&board_id, "pins");
                                    let _ = this.update(cx, |s, cx| {
                                        s.status_text = format!("Репин сохранён в «{}»", board_name);
                                        cx.notify();
                                    });
                                }
                            })
                                .detach();
                        })),
                ),
        )
        // Скачать оригинал / Открыть в браузере
        .child(
            div()
                .h_flex()
                .gap_2()
                .child(
                    Button::new("btn-download-orig")
                        .primary()
                        .small()
                        .icon(IconName::ArrowDown)
                        .label("Скачать оригинал")
                        .on_click(cx.listener(move |_, _, _, _| {
                            if let Some(src) = &display_img {
                                if let Some(dest) = rfd::FileDialog::new()
                                    .set_file_name(format!("pin_{}.jpg", save_pin_id))
                                    .save_file()
                                {
                                    let _ = std::fs::copy(src, dest);
                                }
                            }
                        })),
                )
                .child(
                    Button::new("btn-open-browser")
                        .outline()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label("В браузере")
                        .on_click(cx.listener(move |_, _, _, _| {
                            let _ = open::that(&open_pin_url);
                        })),
                ),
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
                .child(format!(
                    "ID: {} | Автор: {} | Доска: {} | Сохранений: {}",
                    tab.pin.id, tab.pin.author, tab.pin.board, tab.pin.repin_count
                )),
        )
}
