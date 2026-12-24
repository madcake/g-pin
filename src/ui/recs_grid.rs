use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use gpui::prelude::FluentBuilder;
use gpui::*;

pub fn render_recs_section(tab: &OpenPinTab, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    div()
        .flex()
        .flex_col()
        .gap_2()
        .mt_2()
        .child(div().text_sm().font_weight(FontWeight::BOLD).child("Похожие пины"))
        .children(tab.recommendations.chunks(2).map(|pair| {
            div()
                .w_full()
                .flex()
                .flex_row()
                .gap_2()
                .children(pair.iter().cloned().map(|(rec_pin, rec_path)| {
                    let rec_title: String = rec_pin.display_title(true).chars().take(55).collect();
                    let click_pin = rec_pin.clone();
                    let click_path = rec_path.clone();

                    div()
                        .w_1_2()
                        .overflow_hidden()
                        .p_2()
                        .rounded_md()
                        .bg(rgb(0xf4f4f4))
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |state, _, _, cx| {
                                state.open_pin_in_tab(click_pin.clone(), click_path.clone(), cx);
                            }),
                        )
                        .when_some(rec_path, |card, p| {
                            card.child(
                                img(p)
                                    .w_full()
                                    .rounded_sm()
                                    .object_fit(ObjectFit::Contain),
                            )
                        })
                        .child(
                            div()
                                .text_xs()
                                .mt_1()
                                .text_color(rgb(0x222222))
                                .child(rec_title),
                        )
                }))
        }))
        .when(tab.rec_bookmark.is_some() || tab.is_loading_recs, |col| {
            col.child(
                div()
                    .p_2()
                    .rounded_md()
                    .bg(rgb(0xeeeeee))
                    .text_xs()
                    .font_weight(FontWeight::BOLD)
                    .flex()
                    .justify_center()
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|state, _, _, cx| state.load_more_tab_recs(cx)),
                    )
                    .child(if tab.is_loading_recs {
                        "Загрузка похожих пинов..."
                    } else {
                        "Ещё похожие пины"
                    }),
            )
        })
}
