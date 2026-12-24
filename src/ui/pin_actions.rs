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
    let repin_pin_id = tab.pin.id.clone();
    let save_pin_id = tab.pin.id.clone();
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let open_pin_url = tab.pin.pin_url.clone();
    let is_repinning = app.repinning_pin_id.as_deref() == Some(tab.pin.id.as_str());
    let any_repinning = app.repinning_pin_id.is_some();
    let repin_feedback = app
        .repin_feedback
        .as_ref()
        .filter(|fb| fb.pin_id == tab.pin.id)
        .cloned();
    let repin_btn_id: SharedString = format!("btn-repin-{}", tab.pin.id).into();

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
                        .disabled(any_repinning)
                        .label(if is_repinning {
                            "Сохранение..."
                        } else {
                            "Сохранить на доску"
                        })
                        .on_click(cx.listener(move |state, _, _, cx| {
                            state.repin_pin(repin_pin_id.clone(), cx);
                        })),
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
                        .on_click(cx.listener(move |state, _, _, cx| {
                            state.save_pin_original(save_pin_id.clone(), display_img.clone(), cx);
                        })),
                )
                .child(
                    Button::new("btn-open-browser")
                        .outline()
                        .small()
                        .icon(IconName::ExternalLink)
                        .label("В браузере")
                        .on_click(cx.listener(move |_, _, _, cx| {
                            cx.open_url(&open_pin_url);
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
