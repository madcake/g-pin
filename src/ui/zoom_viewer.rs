use crate::models::OpenPinTab;
use crate::state::PinterestApp;
use crate::ui::dock_panels::editor_base_image_width;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DetailImageStatus {
    LoadingOriginal,
    Original,
    Preview,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedDetailImage<T> {
    pub image: Option<T>,
    pub status: DetailImageStatus,
}

pub fn resolve_detail_image<T>(
    is_downloading_orig: bool,
    has_orig_path: bool,
    orig_asset: Option<std::result::Result<T, ()>>,
    preview_asset: Option<T>,
) -> ResolvedDetailImage<T> {
    match orig_asset {
        Some(Ok(orig_img)) => ResolvedDetailImage {
            image: Some(orig_img),
            status: DetailImageStatus::Original,
        },
        None if has_orig_path => ResolvedDetailImage {
            image: preview_asset,
            status: DetailImageStatus::LoadingOriginal,
        },
        Some(Err(())) | None => ResolvedDetailImage {
            image: preview_asset,
            status: if is_downloading_orig {
                DetailImageStatus::LoadingOriginal
            } else {
                DetailImageStatus::Preview
            },
        },
    }
}

pub fn detail_image_status_label(status: DetailImageStatus, is_zoomed: bool) -> &'static str {
    match status {
        DetailImageStatus::LoadingOriginal => "Загрузка оригинала...",
        _ if is_zoomed => "Колёсико — масштаб, зажмите ЛКМ для перетаскивания",
        DetailImageStatus::Original => "Оригинал (orig)",
        DetailImageStatus::Preview => "Превью",
    }
}

pub fn format_original_resolution_label(orig_size: Option<(u32, u32)>) -> Option<String> {
    orig_size
        .filter(|&(w, h)| w > 0 && h > 0)
        .map(|(w, h)| format!("{w} × {h} px"))
}

pub fn detail_image_status_with_resolution(
    status: DetailImageStatus,
    is_zoomed: bool,
    orig_size: Option<(u32, u32)>,
) -> String {
    let base = detail_image_status_label(status, is_zoomed);
    match format_original_resolution_label(orig_size) {
        Some(res) => match status {
            DetailImageStatus::Original if !is_zoomed => format!("Оригинал ({res})"),
            _ => format!("{base} · {res}"),
        },
        None => base.to_string(),
    }
}

pub fn zoom_delta_from_scroll(delta: ScrollDelta) -> Option<f32> {
    let step = match delta {
        ScrollDelta::Pixels(p) => {
            let y = f32::from(p.y);
            if y.abs() < 0.05 {
                return None;
            }
            (y * 0.0045).clamp(-0.18, 0.18)
        }
        ScrollDelta::Lines(l) => {
            if l.y.abs() < f32::EPSILON {
                return None;
            }
            (l.y * 0.08).clamp(-0.3, 0.3)
        }
    };
    Some(step)
}

pub fn render_zoom_viewer(
    tab: &OpenPinTab,
    app_entity: &Entity<PinterestApp>,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let orig_asset = tab.orig_path.as_ref().and_then(|path| {
        window
            .use_asset::<ImgResourceLoader>(&Resource::from(path.clone()), cx)
            .map(|res| res.map_err(|_| ()))
    });
    let preview_asset = if matches!(orig_asset, Some(Ok(_))) {
        None
    } else {
        tab.preview_path.as_ref().and_then(|path| {
            window
                .use_asset::<ImgResourceLoader>(&Resource::from(path.clone()), cx)
                .and_then(|res| res.ok())
        })
    };
    let resolved = resolve_detail_image(
        tab.is_loading_orig,
        tab.orig_path.is_some(),
        orig_asset,
        preview_asset,
    );
    let zoom = tab.zoom;
    let target_zoom = tab.target_zoom;
    let is_animating = (target_zoom - zoom).abs() >= 0.002
        || (tab.target_pan_x - tab.pan_x).abs() >= 0.5
        || (tab.target_pan_y - tab.pan_y).abs() >= 0.5;
    let is_zoomed = zoom > 1.01;
    let is_dragging = tab.drag_anchor.is_some();
    let viewport_w = app_entity
        .read(cx)
        .editor_viewport_size
        .map(|(w, _)| w);
    let target_width = px(editor_base_image_width(viewport_w) * zoom);
    let zoom_percent = format!("{}%", (target_zoom * 100.0).round() as i32);
    let detail_img_id = SharedString::from(format!("detail-pin-img-{}", tab.pin.id));
    let orig_resolution = tab.orig_image_size.or(tab.pin.orig_size);
    let status_label = detail_image_status_with_resolution(
        resolved.status,
        is_zoomed || target_zoom > 1.01,
        orig_resolution,
    );

    let weak_measure = app_entity.downgrade();
    let weak_down = app_entity.downgrade();
    let weak_move = app_entity.downgrade();
    let weak_up = app_entity.downgrade();
    let weak_scroll = app_entity.downgrade();
    let weak_zoom_out = app_entity.downgrade();
    let weak_zoom_reset = app_entity.downgrade();
    let weak_zoom_in = app_entity.downgrade();
    let weak_zoom_200 = app_entity.downgrade();

    if is_animating {
        let weak_anim = app_entity.downgrade();
        window.on_next_frame(move |window, cx| {
            window.refresh();
            _ = weak_anim.update(cx, |state, cx| {
                state.advance_active_tab_zoom_animation(cx);
            });
        });
    }

    div()
        .v_flex()
        .size_full()
        .min_h_0()
        .gap_2()
        .when_some(resolved.image, |col, render_image| {
            let image_el = if is_zoomed {
                img(ImageSource::Render(render_image))
                    .id(detail_img_id)
                    .w(target_width)
                    .flex_none()
                    .ml(px(tab.pan_x))
                    .mt(px(tab.pan_y))
                    .rounded_lg()
                    .object_fit(ObjectFit::Contain)
            } else {
                img(ImageSource::Render(render_image))
                    .id(detail_img_id)
                    .size_full()
                    .rounded_lg()
                    .object_fit(ObjectFit::Contain)
            };

            let viewport = if is_zoomed {
                div()
                    .id("zoomed-image-viewport")
                    .size_full()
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
                    .size_full()
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(image_el)
                    .into_any_element()
            };

            col.child(
                div()
                    .id("image-zoom-gesture-area")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .on_prepaint(move |bounds, _, cx| {
                        let x = f32::from(bounds.origin.x);
                        let y = f32::from(bounds.origin.y);
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        if w > 0.0 && h > 0.0 {
                            _ = weak_measure.update(cx, |state, _| {
                                state.editor_viewport_size = Some((w, h));
                                state.editor_viewport_bounds = Some((x, y, w, h));
                            });
                        }
                    })
                    .cursor(if is_dragging {
                        CursorStyle::ClosedHand
                    } else if is_zoomed {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::PointingHand
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        move |event: &MouseDownEvent, _, cx| {
                            _ = weak_down.update(cx, |state, cx| {
                                if event.click_count == 2 {
                                    let next = if target_zoom > 1.05 { 1.0 } else { 2.0 };
                                    let cursor_local = state.editor_viewport_bounds.map(|(bx, by, _, _)| {
                                        (f32::from(event.position.x) - bx, f32::from(event.position.y) - by)
                                    });
                                    state.adjust_active_tab_zoom_at(0.0, Some(next), cursor_local, false, cx);
                                } else if zoom > 1.01 || target_zoom > 1.01 {
                                    state.start_image_pan(event.position, cx);
                                }
                            });
                        },
                    )
                    .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                        _ = weak_move.update(cx, |state, cx| {
                            if event.pressed_button == Some(MouseButton::Left) {
                                state.update_image_pan(event.position, cx);
                            } else {
                                state.end_image_pan(cx);
                            }
                        });
                    })
                    .on_mouse_up(
                        MouseButton::Left,
                        move |_, _, cx| {
                            _ = weak_up.update(cx, |state, cx| state.end_image_pan(cx));
                        },
                    )
                    .on_scroll(move |event: &ScrollEvent, _, cx| {
                        if let Some(step) = zoom_delta_from_scroll(event.delta) {
                            cx.stop_propagation();
                            _ = weak_scroll.update(cx, |state, cx| {
                                let cursor_local = state.editor_viewport_bounds.map(|(bx, by, _, _)| {
                                    (f32::from(event.position.x) - bx, f32::from(event.position.y) - by)
                                });
                                state.adjust_active_tab_zoom_at(step, None, cursor_local, true, cx);
                            });
                        }
                    })
                    .child(viewport),
            )
        })
        // Строка статуса качества и кнопки масштаба
        .child(
            div()
                .flex_none()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child(status_label),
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
                                .on_click(move |_, _, cx| {
                                    _ = weak_zoom_out.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(-0.25, None, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-zoom-reset")
                                .ghost()
                                .xsmall()
                                .label(zoom_percent)
                                .on_click(move |_, _, cx| {
                                    _ = weak_zoom_reset.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(0.0, Some(1.0), cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-zoom-in")
                                .outline()
                                .xsmall()
                                .label("+")
                                .on_click(move |_, _, cx| {
                                    _ = weak_zoom_in.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(0.25, None, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-zoom-200")
                                .outline()
                                .xsmall()
                                .label("200%")
                                .on_click(move |_, _, cx| {
                                    let target = if target_zoom >= 1.95 { 1.0 } else { 2.0 };
                                    _ = weak_zoom_200.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(0.0, Some(target), cx);
                                    });
                                }),
                        ),
                ),
        )
}