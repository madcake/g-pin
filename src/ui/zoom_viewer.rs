use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub fn render_zoom_viewer(tab: &OpenPinTab, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let display_img = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
    let zoom = tab.zoom;
    let is_zoomed = zoom > 1.01;
    let is_dragging = tab.drag_anchor.is_some();
    let target_width = px(620.0 * zoom);
    // В обычном режиме (not is_zoomed) задаём img(path).w_full().max_h(px(680.0))
    let zoom_percent = format!("{}%", (zoom * 100.0).round() as i32);

    div()
        .v_flex()
        .w_full()
        .gap_2()
        .when_some(display_img, |col, path| {
            let image_el = if is_zoomed {
                img(path)
                    .w(target_width)
                    .flex_none()
                    .ml(px(tab.pan_x))
                    .mt(px(tab.pan_y))
                    .rounded_lg()
                    .object_fit(ObjectFit::Contain)
            } else {
                img(path)
                    .w_full()
                    .max_h(px(680.0))
                    .rounded_lg()
                    .object_fit(ObjectFit::Contain)
            };


            let viewport = if is_zoomed {
                div()
                    .id("zoomed-image-viewport")
                    .w_full()
                    .h(px(540.0))
                    .overflow_hidden()
                    .rounded_lg()
                    .border_1()
                    .border_color(cx.theme().primary)
                    .bg(cx.theme().secondary)
                    .child(image_el)
                    .into_any_element()
            } else {
                div()
                    .id("normal-image-viewport")
                    .w_full()
                    .flex()
                    .justify_center()
                    .child(image_el)
                    .into_any_element()
            };

            col.child(
                div()
                    .id("image-zoom-gesture-area")
                    .w_full()
                    .cursor(if is_dragging {
                        CursorStyle::ClosedHand
                    } else if is_zoomed {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::PointingHand
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |state, event: &MouseDownEvent, _, cx| {
                            if event.click_count == 2 {
                                let next = if zoom > 1.05 { 1.0 } else { 2.0 };
                                state.adjust_active_tab_zoom(0.0, Some(next), cx);
                            } else if zoom > 1.01 {
                                state.start_image_pan(event.position, cx);
                            }
                        }),
                    )
                    .on_mouse_move(cx.listener(|state, event: &MouseMoveEvent, _, cx| {
                        if event.pressed_button == Some(MouseButton::Left) {
                            state.update_image_pan(event.position, cx);
                        } else {
                            state.end_image_pan(cx);
                        }
                    }))
                    .on_mouse_up(
                        MouseButton::Left,
                        cx.listener(|state, _, _, cx| state.end_image_pan(cx)),
                    )
                    .on_scroll_wheel(cx.listener(|state, event: &ScrollWheelEvent, _, cx| {
                        if event.modifiers.platform || event.modifiers.control {
                            cx.stop_propagation();
                            let delta_y = match event.delta {
                                ScrollDelta::Pixels(p) => f32::from(p.y),
                                ScrollDelta::Lines(l) => l.y * 20.0,
                            };
                            if delta_y != 0.0 {
                                let step = if delta_y > 0.0 { 0.25 } else { -0.25 };
                                state.adjust_active_tab_zoom(step, None, cx);
                            }
                        }
                    }))
                    .child(viewport),
            )
        })
        // Строка статуса качества и кнопки масштаба
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(if tab.is_loading_orig {
                            "Загрузка оригинала..."
                        } else if is_zoomed {
                            "Зажмите ЛКМ для перетаскивания"
                        } else if tab.orig_path.is_some() {
                            "Оригинал (orig)"
                        } else {
                            "Превью"
                        }),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("btn-zoom-out")
                                .outline()
                                .xsmall()
                                .label("−")
                                .on_click(cx.listener(|state, _, _, cx| {
                                    state.adjust_active_tab_zoom(-0.25, None, cx);
                                })),
                        )
                        .child(
                            Button::new("btn-zoom-reset")
                                .ghost()
                                .xsmall()
                                .label(zoom_percent)
                                .on_click(cx.listener(|state, _, _, cx| {
                                    state.adjust_active_tab_zoom(0.0, Some(1.0), cx);
                                })),
                        )
                        .child(
                            Button::new("btn-zoom-in")
                                .outline()
                                .xsmall()
                                .label("+")
                                .on_click(cx.listener(|state, _, _, cx| {
                                    state.adjust_active_tab_zoom(0.25, None, cx);
                                })),
                        )
                        .child(
                            Button::new("btn-zoom-200")
                                .outline()
                                .xsmall()
                                .label("200%")
                                .on_click(cx.listener(move |state, _, _, cx| {
                                    let target = if zoom >= 1.95 { 1.0 } else { 2.0 };
                                    state.adjust_active_tab_zoom(0.0, Some(target), cx);
                                })),
                        ),
                ),
        )
}