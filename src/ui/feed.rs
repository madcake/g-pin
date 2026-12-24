use crate::state::PinterestApp;
use gpui::prelude::FluentBuilder;
use gpui::*;

pub fn render_feed(app: &PinterestApp, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let total = app.feed_items.len() + usize::from(app.is_loading_feed);
    let selected_idx = app.selected_feed_idx;

    uniform_list(
        "pins-feed",
        total,
        cx.processor(move |this, range: std::ops::Range<usize>, _window, cx| {
            if !this.is_loading_feed && this.has_more && range.end + 4 >= this.feed_items.len() {
                this.load_next_batch(cx);
            }

            range
                .map(|idx| {
                    if idx >= this.feed_items.len() {
                        return div()
                            .w(px(450.0))
                            .mx_auto()
                            .p_4()
                            .my_2()
                            .rounded_lg()
                            .border_1()
                            .border_color(rgb(0xcccccc))
                            .bg(rgb(0xf8f9fa))
                            .flex()
                            .justify_center()
                            .text_sm()
                            .text_color(rgb(0x444444))
                            .child("⏳ Загрузка следующей порции пинов...")
                            .into_any_element();
                    }

                    let (pin, preview_path) = this.feed_items[idx].clone();
                    let click_path = preview_path.clone();
                    let is_selected = selected_idx == Some(idx);
                    let title = pin.display_title(true);

                    div()
                        .w(px(450.0))
                        .mx_auto()
                        .my_2()
                        .p_2()
                        .rounded_lg()
                        .bg(if is_selected { rgb(0xe8f0fe) } else { rgb(0xf4f4f4) })
                        .border_2()
                        .border_color(if is_selected { rgb(0xe60023) } else { rgb(0xf4f4f4) })
                        .cursor_pointer()
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(move |state, _, _, cx| {
                                state.selected_feed_idx = Some(idx);
                                state.open_pin_in_tab(pin.clone(), click_path.clone(), cx);
                            }),
                        )
                        .child(
                            div()
                                .flex()
                                .flex_col()
                                .gap_2()
                                .when_some(preview_path, |el, path| {
                                    el.child(
                                        img(path)
                                            .w(px(430.0))
                                            .rounded_md()
                                            .object_fit(ObjectFit::Contain),
                                    )
                                })
                                .child(div().text_sm().text_color(rgb(0x222222)).child(title)),
                        )
                        .into_any_element()
                })
                .collect()
        }),
    )
        .track_scroll(&app.list_scroll_handle)
        .flex_1()
        .p_2()
}
