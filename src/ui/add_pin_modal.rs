use crate::state::PinterestApp;
use crate::ui::text_input::TextInput;
use gpui::*;

pub struct AddPinForm {
    pub image_url: Entity<TextInput>,
    pub title: Entity<TextInput>,
    pub description: Entity<TextInput>,
    pub link: Entity<TextInput>,
    pub is_submitting: bool,
}

impl AddPinForm {
    pub fn new(cx: &mut App) -> Self {
        Self {
            image_url: cx.new(|cx| TextInput::new("URL изображения (https://...)", false, cx)),
            title: cx.new(|cx| TextInput::new("Название пина", false, cx)),
            description: cx.new(|cx| TextInput::new("Описание пина", false, cx)),
            link: cx.new(|cx| TextInput::new("Ссылка на источник (необязательно)", false, cx)),
            is_submitting: false,
        }
    }
}

pub fn render_add_pin_modal(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let board_name = app
        .boards
        .get(app.selected_board_idx)
        .map(|b| b.name.clone())
        .unwrap_or_else(|| "Не выбрана".into());

    div()
        .p_3()
        .bg(rgb(0xfff8f8))
        .border_b_1()
        .border_color(rgb(0xe60023))
        .flex()
        .flex_col()
        .gap_2()
        .child(
            div()
                .flex()
                .justify_between()
                .items_center()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::BOLD)
                        .child(format!("Новый пин в доску «{}»", board_name)),
                )
                .child(
                    div()
                        .text_xs()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|state, _, _, cx| {
                                state.show_add_modal = false;
                                cx.notify();
                            }),
                        )
                        .child("✕ Закрыть"),
                ),
        )
        .child(app.add_form.image_url.clone())
        .child(app.add_form.title.clone())
        .child(app.add_form.description.clone())
        .child(app.add_form.link.clone())
        .child(
            div()
                .flex()
                .justify_end()
                .child(
                    div()
                        .px_3()
                        .py_1()
                        .rounded_md()
                        .bg(rgb(0xe60023))
                        .text_color(rgb(0xffffff))
                        .text_sm()
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|state, _, _, cx| state.submit_new_pin(cx)),
                        )
                        .child(if app.add_form.is_submitting {
                            "Публикация..."
                        } else {
                            "Опубликовать пин"
                        }),
                ),
        )
}
