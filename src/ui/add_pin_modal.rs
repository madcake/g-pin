use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::*;
use gpui_kit::*;

pub struct AddPinForm {
    pub image_url: Entity<InputState>,
    pub title: Entity<InputState>,
    pub description: Entity<InputState>,
    pub link: Entity<InputState>,
    pub is_submitting: bool,
}

impl AddPinForm {
    pub fn new(window: &mut Window, cx: &mut App) -> Self {
        Self {
            image_url: cx.new(|cx| InputState::new(window, cx).placeholder("URL изображения (https://...)")),
            title: cx.new(|cx| InputState::new(window, cx).placeholder("Название пина")),
            description: cx.new(|cx| InputState::new(window, cx).placeholder("Описание пина")),
            link: cx.new(|cx| InputState::new(window, cx).placeholder("Ссылка на источник (необязательно)")),
            is_submitting: false,
        }
    }
}

pub fn render_add_pin_modal(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let board_name = app
        .selected_board()
        .map(|b| b.name)
        .unwrap_or_else(|| "Не выбрана".into());
    let weak_close = app_entity.downgrade();
    let weak_publish = app_entity.downgrade();

    div()
        .v_flex()
        .gap_2()
        .p_3()
        .bg(cx.theme().popover)
        .border_b_1()
        .border_color(cx.theme().border)
        .child(
            div()
                .h_flex()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Новый пин в доску «{}»", board_name)),
                )
                .child(
                    Button::new("btn-close-modal")
                        .ghost()
                        .xsmall()
                        .icon(IconName::Close)
                        .on_click(move |_, _, cx| {
                            _ = weak_close.update(cx, |state, cx| {
                                state.show_add_modal = false;
                                cx.notify();
                            });
                        }),
                ),
        )
        .child(Input::new(&app.add_form.image_url).small())
        .child(Input::new(&app.add_form.title).small())
        .child(Input::new(&app.add_form.description).small())
        .child(Input::new(&app.add_form.link).small())
        .child(
            div().h_flex().justify_end().child(
                Button::new("btn-publish-pin")
                    .danger()
                    .small()
                    .loading(app.add_form.is_submitting)
                    .label("Опубликовать пин")
                    .on_click(move |_, window, cx| {
                        _ = weak_publish.update(cx, |state, cx| state.submit_new_pin(window, cx));
                    }),
            ),
        )
}
