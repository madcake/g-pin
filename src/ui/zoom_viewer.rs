use crate::models::OpenPinTab;
use crate::state::tabs::{
    can_pan_image_in_viewport, compute_clamped_pan_in_viewport, image_top_left_in_viewport,
    is_zoom_above_native, native_1to1_zoom_for_image, rendered_image_size,
};
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

const MINIMAP_MAX_SIZE: f32 = 104.0;
const MINIMAP_MARGIN: f32 = 8.0;
const MINIMAP_BORDER: f32 = 1.0;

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

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ZoomMinimapGeometry {
    pub img_w: f32,
    pub img_h: f32,
    pub rect_x: f32,
    pub rect_y: f32,
    pub rect_w: f32,
    pub rect_h: f32,
}

pub fn compute_zoom_minimap_geometry(
    rendered_w: f32,
    rendered_h: f32,
    pan_x: f32,
    pan_y: f32,
    viewport_w: f32,
    viewport_h: f32,
    max_box_size: f32,
) -> Option<ZoomMinimapGeometry> {
    if rendered_w <= 1.0
        || rendered_h <= 1.0
        || viewport_w <= 1.0
        || viewport_h <= 1.0
        || max_box_size <= 8.0
    {
        return None;
    }
    if rendered_w <= viewport_w + 1.0 && rendered_h <= viewport_h + 1.0 {
        return None;
    }

    let scale = (max_box_size / rendered_w).min(max_box_size / rendered_h);
    let img_w = (rendered_w * scale).max(16.0);
    let img_h = (rendered_h * scale).max(16.0);

    let (left, top) =
        image_top_left_in_viewport(rendered_w, rendered_h, pan_x, pan_y, viewport_w, viewport_h);

    let vis_x0 = ((-left) / rendered_w).clamp(0.0, 1.0);
    let vis_x1 = ((viewport_w - left) / rendered_w).clamp(vis_x0, 1.0);
    let vis_y0 = ((-top) / rendered_h).clamp(0.0, 1.0);
    let vis_y1 = ((viewport_h - top) / rendered_h).clamp(vis_y0, 1.0);

    let rect_x = vis_x0 * img_w;
    let rect_y = vis_y0 * img_h;
    let rect_w = ((vis_x1 - vis_x0) * img_w).max(6.0).min(img_w - rect_x);
    let rect_h = ((vis_y1 - vis_y0) * img_h).max(6.0).min(img_h - rect_y);

    Some(ZoomMinimapGeometry {
        img_w,
        img_h,
        rect_x,
        rect_y,
        rect_w,
        rect_h,
    })
}

pub fn minimap_fraction_from_window_pos(
    window_x: f32,
    window_y: f32,
    viewport_bounds: (f32, f32, f32, f32),
    geom: &ZoomMinimapGeometry,
) -> (f32, f32) {
    let (bx, by, bw, bh) = viewport_bounds;
    let mm_left = bx + bw - MINIMAP_MARGIN - MINIMAP_BORDER - geom.img_w;
    let mm_top = by + bh - MINIMAP_MARGIN - MINIMAP_BORDER - geom.img_h;
    let frac_x = ((window_x - mm_left) / geom.img_w.max(1.0)).clamp(0.0, 1.0);
    let frac_y = ((window_y - mm_top) / geom.img_h.max(1.0)).clamp(0.0, 1.0);
    (frac_x, frac_y)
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
        _ if is_zoomed => "Колёсико/пинч — масштаб, ЛКМ/Пробел — панорамирование",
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
    let is_dragging = tab.drag_anchor.is_some();

    let (viewport_size, space_pan_held, scale_factor) = {
        let app = app_entity.read(cx);
        (
            app.editor_viewport_size,
            app.space_pan_held,
            window.scale_factor().max(1.0),
        )
    };
    let (vw, vh) = viewport_size
        .filter(|(w, h)| *w > 0.0 && *h > 0.0)
        .unwrap_or((620.0, 540.0));
    let (rendered_w, rendered_h) = rendered_image_size(zoom, vw, vh, tab.image_size);
    let (clamped_pan_x, clamped_pan_y) = compute_clamped_pan_in_viewport(
        zoom,
        tab.image_size,
        tab.pan_x,
        tab.pan_y,
        vw,
        vh,
    );
    let (img_left, img_top) = image_top_left_in_viewport(
        rendered_w,
        rendered_h,
        clamped_pan_x,
        clamped_pan_y,
        vw,
        vh,
    );
    let can_pan = can_pan_image_in_viewport(zoom, tab.image_size, vw, vh);
    let can_pan_target = can_pan_image_in_viewport(target_zoom, tab.image_size, vw, vh);
    let is_zoomed_view = (zoom - 1.0).abs() > 0.02 || can_pan;
    let is_zoomed_or_targeting = is_zoomed_view || (target_zoom - 1.0).abs() > 0.02 || can_pan_target;

    let orig_resolution = tab.orig_image_size.or(tab.pin.orig_size);
    let native_zoom =
        native_1to1_zoom_for_image(orig_resolution.or(tab.image_size), vw, vh, scale_factor);
    let is_native_active =
        native_zoom.is_some_and(|nz| (target_zoom - nz).abs() < 0.02);
    let above_native = is_zoom_above_native(target_zoom, orig_resolution, vw, vh, scale_factor);

    let zoom_percent = format!("{}%", (target_zoom * 100.0).round() as i32);
    let detail_img_id = SharedString::from(format!("detail-pin-img-{}", tab.pin.id));
    let mut status_label = detail_image_status_with_resolution(
        resolved.status,
        is_zoomed_or_targeting,
        orig_resolution,
    );
    if above_native {
        status_label.push_str(" · >100% натива");
    }

    let minimap_geom = compute_zoom_minimap_geometry(
        rendered_w,
        rendered_h,
        clamped_pan_x,
        clamped_pan_y,
        vw,
        vh,
        MINIMAP_MAX_SIZE,
    );

    let weak_measure = app_entity.downgrade();
    let weak_down_left = app_entity.downgrade();
    let weak_down_middle = app_entity.downgrade();
    let weak_move = app_entity.downgrade();
    let weak_up_left = app_entity.downgrade();
    let weak_up_middle = app_entity.downgrade();
    let weak_scroll = app_entity.downgrade();
    let weak_pinch = app_entity.downgrade();
    let weak_zoom_out = app_entity.downgrade();
    let weak_zoom_reset = app_entity.downgrade();
    let weak_zoom_in = app_entity.downgrade();
    let weak_zoom_native = app_entity.downgrade();
    let weak_zoom_200 = app_entity.downgrade();
    let weak_minimap_down = app_entity.downgrade();
    let weak_minimap_move = app_entity.downgrade();
    let weak_minimap_up = app_entity.downgrade();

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
            let minimap_img = render_image.clone();
            let image_el = img(ImageSource::Render(render_image))
                .id(detail_img_id)
                .absolute()
                .left(px(img_left))
                .top(px(img_top))
                .w(px(rendered_w))
                .h(px(rendered_h))
                .rounded_lg()
                .object_fit(ObjectFit::Contain);

            let viewport = div()
                .id("zoom-image-viewport")
                .relative()
                .size_full()
                .overflow_hidden()
                .rounded_lg()
                .border_1()
                .border_color(if can_pan || (zoom - 1.0).abs() > 0.02 {
                    cx.theme().primary
                } else {
                    cx.theme().border.opacity(0.45)
                })
                .bg(cx.theme().secondary.opacity(0.35))
                .child(image_el)
                .when_some(minimap_geom, |vp, geom| {
                    let mm_down = weak_minimap_down.clone();
                    let mm_move = weak_minimap_move.clone();
                    let mm_up = weak_minimap_up.clone();
                    vp.child(
                        div()
                            .id("zoom-minimap")
                            .absolute()
                            .right(px(MINIMAP_MARGIN))
                            .bottom(px(MINIMAP_MARGIN))
                            .w(px(geom.img_w + MINIMAP_BORDER * 2.0))
                            .h(px(geom.img_h + MINIMAP_BORDER * 2.0))
                            .rounded_md()
                            .overflow_hidden()
                            .border_1()
                            .border_color(cx.theme().border)
                            .bg(cx.theme().background.opacity(0.88))
                            .shadow_sm()
                            .cursor(CursorStyle::PointingHand)
                            .on_mouse_down(
                                MouseButton::Left,
                                move |event: &MouseDownEvent, _, cx| {
                                    cx.stop_propagation();
                                    _ = mm_down.update(cx, |state, cx| {
                                        if let Some(bounds) = state.editor_viewport_bounds {
                                            let (fx, fy) = minimap_fraction_from_window_pos(
                                                f32::from(event.position.x),
                                                f32::from(event.position.y),
                                                bounds,
                                                &geom,
                                            );
                                            state.pan_active_tab_to_image_fraction(fx, fy, false, cx);
                                        }
                                    });
                                },
                            )
                            .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                                if event.pressed_button == Some(MouseButton::Left) {
                                    cx.stop_propagation();
                                    _ = mm_move.update(cx, |state, cx| {
                                        if let Some(bounds) = state.editor_viewport_bounds {
                                            let (fx, fy) = minimap_fraction_from_window_pos(
                                                f32::from(event.position.x),
                                                f32::from(event.position.y),
                                                bounds,
                                                &geom,
                                            );
                                            state.pan_active_tab_to_image_fraction(fx, fy, false, cx);
                                        }
                                    });
                                }
                            })
                            .on_mouse_up(
                                MouseButton::Left,
                                move |_, _, cx| {
                                    cx.stop_propagation();
                                    _ = mm_up.update(cx, |state, _| {
                                        state.persist_state();
                                    });
                                },
                            )
                            .on_scroll(move |_, _, cx| {
                                cx.stop_propagation();
                            })
                            .child(
                                div()
                                    .relative()
                                    .w(px(geom.img_w))
                                    .h(px(geom.img_h))
                                    .child(
                                        img(ImageSource::Render(minimap_img))
                                            .size_full()
                                            .object_fit(ObjectFit::Fill),
                                    )
                                    .child(
                                        div()
                                            .absolute()
                                            .left(px(geom.rect_x))
                                            .top(px(geom.rect_y))
                                            .w(px(geom.rect_w))
                                            .h(px(geom.rect_h))
                                            .border_1()
                                            .border_color(cx.theme().primary)
                                            .bg(cx.theme().primary.opacity(0.22)),
                                    ),
                            ),
                    )
                });

            col.child(
                div()
                    .id("image-zoom-gesture-area")
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .on_prepaint(move |bounds, window, cx| {
                        let x = f32::from(bounds.origin.x);
                        let y = f32::from(bounds.origin.y);
                        let w = f32::from(bounds.size.width);
                        let h = f32::from(bounds.size.height);
                        let sf = window.scale_factor().max(1.0);
                        if w > 0.0 && h > 0.0 {
                            _ = weak_measure.update(cx, |state, _| {
                                state.editor_viewport_size = Some((w, h));
                                state.editor_viewport_bounds = Some((x, y, w, h));
                                state.editor_scale_factor = sf;
                            });
                        }
                    })
                    .cursor(if is_dragging {
                        CursorStyle::ClosedHand
                    } else if can_pan || (space_pan_held && can_pan_target) {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::PointingHand
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        move |event: &MouseDownEvent, _, cx| {
                            _ = weak_down_left.update(cx, |state, cx| {
                                if event.click_count == 2 && !state.space_pan_held {
                                    let next = if (target_zoom - 1.0).abs() > 0.05 {
                                        1.0
                                    } else {
                                        2.0
                                    };
                                    let cursor_local = state.editor_viewport_bounds.map(|(bx, by, _, _)| {
                                        (f32::from(event.position.x) - bx, f32::from(event.position.y) - by)
                                    });
                                    state.adjust_active_tab_zoom_at(0.0, Some(next), cursor_local, false, cx);
                                } else if can_pan || can_pan_target || state.space_pan_held {
                                    state.start_image_pan(event.position, cx);
                                }
                            });
                        },
                    )
                    .on_mouse_down(
                        MouseButton::Middle,
                        move |event: &MouseDownEvent, _, cx| {
                            _ = weak_down_middle.update(cx, |state, cx| {
                                if can_pan || can_pan_target {
                                    state.start_image_pan(event.position, cx);
                                }
                            });
                        },
                    )
                    .on_mouse_move(move |event: &MouseMoveEvent, _, cx| {
                        _ = weak_move.update(cx, |state, cx| {
                            if matches!(
                                event.pressed_button,
                                Some(MouseButton::Left) | Some(MouseButton::Middle)
                            ) {
                                state.update_image_pan(event.position, cx);
                            } else {
                                state.end_image_pan(cx);
                            }
                        });
                    })
                    .on_mouse_up(
                        MouseButton::Left,
                        move |_, _, cx| {
                            _ = weak_up_left.update(cx, |state, cx| state.end_image_pan(cx));
                        },
                    )
                    .on_mouse_up(
                        MouseButton::Middle,
                        move |_, _, cx| {
                            _ = weak_up_middle.update(cx, |state, cx| state.end_image_pan(cx));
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
                    .on_pinch(move |event: &PinchEvent, _, cx| {
                        cx.stop_propagation();
                        _ = weak_pinch.update(cx, |state, cx| {
                            let cursor_local = state.editor_viewport_bounds.map(|(bx, by, _, _)| {
                                (f32::from(event.position.x) - bx, f32::from(event.position.y) - by)
                            });
                            state.apply_active_tab_pinch_zoom(
                                event.delta,
                                cursor_local,
                                matches!(event.phase, TouchPhase::Ended),
                                cx,
                            );
                        });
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
                .gap_2()
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .text_xs()
                        .text_color(if above_native {
                            cx.theme().warning_foreground
                        } else {
                            cx.theme().muted_foreground
                        })
                        .child(status_label),
                )
                .child(
                    div()
                        .flex_none()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            Button::new("btn-zoom-out")
                                .outline()
                                .xsmall()
                                .label("−")
                                .tooltip("Уменьшить масштаб (⌘-)")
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
                                .tooltip("Сбросить масштаб 100% (⌘0)")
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
                                .tooltip("Увеличить масштаб (⌘+)")
                                .on_click(move |_, _, cx| {
                                    _ = weak_zoom_in.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(0.25, None, cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-zoom-native")
                                .outline()
                                .xsmall()
                                .label("1:1")
                                .disabled(native_zoom.is_none())
                                .tooltip("Нативный масштаб 1:1 (⌘⌥0)")
                                .when(is_native_active, |b| b.primary())
                                .on_click(move |_, _, cx| {
                                    _ = weak_zoom_native.update(cx, |state, cx| {
                                        state.zoom_active_tab_to_native(cx);
                                    });
                                }),
                        )
                        .child(
                            Button::new("btn-zoom-200")
                                .outline()
                                .xsmall()
                                .label("200%")
                                .tooltip("Переключить масштаб 200%")
                                .when((target_zoom - 2.0).abs() < 0.05, |b| b.primary())
                                .on_click(move |_, _, cx| {
                                    let target = if (target_zoom - 2.0).abs() < 0.05 {
                                        1.0
                                    } else {
                                        2.0
                                    };
                                    _ = weak_zoom_200.update(cx, |state, cx| {
                                        state.adjust_active_tab_zoom(0.0, Some(target), cx);
                                    });
                                }),
                        ),
                ),
        )
}
