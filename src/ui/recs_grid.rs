use crate::models::{OpenPinTab, PinRecsSource, RecPinEntry};
use crate::state::PinterestApp;
use crate::state::tabs::tab_open_mode_for_mouse_down;
use gpui_kit::component::button::*;
use gpui_kit::component::grid_layout::{GridArea, GridItem, grid_layout};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;

pub const RECS_GRID_COLS: usize = 2;
pub const RECS_ROW_HEIGHT_REMS: f32 = 0.5;
pub const RECS_ROW_HEIGHT_PX: f32 = RECS_ROW_HEIGHT_REMS * 16.0;
pub const RECS_GRID_GAP_PX: f32 = 8.0;
pub const RECS_PANEL_PADDING_H: f32 = 24.0;
pub const RECS_CARD_CHROME_WIDTH: f32 = 18.0;
pub const RECS_DEFAULT_PANEL_WIDTH: f32 = 340.0;
pub const RECS_CARD_CHROME_HEIGHT: f32 = 90.0;
pub const RECS_CARD_TEXT_ONLY_HEIGHT: f32 = 86.0;
pub const RECS_DEFAULT_IMAGE_HEIGHT: f32 = 170.0;
pub const RECS_TITLE_LINE_HEIGHT_PX: f32 = 18.0;
pub const RECS_TITLE_MAX_LINES: usize = 2;
pub const RECS_TITLE_HEIGHT: f32 = RECS_TITLE_LINE_HEIGHT_PX * RECS_TITLE_MAX_LINES as f32;
pub const RECS_META_LINE_HEIGHT_PX: f32 = 18.0;
pub const RECS_META_HEIGHT: f32 = RECS_META_LINE_HEIGHT_PX;
pub const RECS_MIN_ROW_SPAN: usize = 6;

pub fn recs_scroll_element_id(tab_idx: usize, pin_id: &str) -> SharedString {
    SharedString::from(format!("recs-panel-scroll-{tab_idx}-{pin_id}"))
}

pub fn rec_grid_item_id(idx: usize, pin_id: &str) -> SharedString {
    SharedString::from(format!("rec-{idx}-{pin_id}"))
}

pub fn recs_image_width_for_panel(panel_width: f32) -> f32 {
    let total_gaps = RECS_GRID_GAP_PX * (RECS_GRID_COLS.saturating_sub(1) as f32);
    let col_width =
        ((panel_width - RECS_PANEL_PADDING_H - total_gaps) / RECS_GRID_COLS as f32).max(100.0);
    (col_width - RECS_CARD_CHROME_WIDTH).max(80.0)
}

pub fn recs_row_span_for_dims_and_width(
    dims: Option<(u32, u32)>,
    has_preview: bool,
    image_width: f32,
) -> usize {
    let img_h = match dims {
        Some((w, h)) if w > 0 && h > 0 => {
            (image_width * (h as f32 / w as f32)).clamp(80.0, 420.0)
        }
        _ if has_preview => (image_width * 1.25).clamp(100.0, RECS_DEFAULT_IMAGE_HEIGHT),
        _ => 0.0,
    };
    let total_h = if img_h > 0.0 {
        img_h + RECS_CARD_CHROME_HEIGHT
    } else {
        RECS_CARD_TEXT_ONLY_HEIGHT
    };
    let step = RECS_ROW_HEIGHT_PX + RECS_GRID_GAP_PX;
    ((total_h + RECS_GRID_GAP_PX) / step)
        .ceil()
        .max(RECS_MIN_ROW_SPAN as f32) as usize
}

pub fn recs_row_span_for_dims(dims: Option<(u32, u32)>, has_preview: bool) -> usize {
    recs_row_span_for_dims_and_width(
        dims,
        has_preview,
        recs_image_width_for_panel(RECS_DEFAULT_PANEL_WIDTH),
    )
}

pub fn should_auto_load_more_recs(
    offset_y: f32,
    max_offset_y: f32,
    has_bookmark: bool,
    is_loading: bool,
) -> bool {
    has_bookmark
        && !is_loading
        && max_offset_y.is_finite()
        && max_offset_y > 1.0
        && offset_y + 200.0 >= max_offset_y
}

pub fn build_recs_grid_areas_for_panel_width(
    recommendations: &[RecPinEntry],
    panel_width: f32,
) -> Vec<GridArea> {
    let image_width = recs_image_width_for_panel(panel_width);
    let mut col_rows = [0usize; RECS_GRID_COLS];
    let mut areas = Vec::with_capacity(recommendations.len());

    for (idx, entry) in recommendations.iter().enumerate() {
        let col = if col_rows[0] <= col_rows[1] { 0 } else { 1 };
        let row = col_rows[col];
        let row_span = recs_row_span_for_dims_and_width(
            entry.image_dims,
            entry.preview_path.is_some(),
            image_width,
        );

        areas.push(
            GridArea::new(rec_grid_item_id(idx, &entry.pin.id))
                .col(col)
                .row(row)
                .col_span(1)
                .row_span(row_span),
        );
        col_rows[col] += row_span;
    }

    areas
}

pub fn build_recs_grid_areas(recommendations: &[RecPinEntry]) -> Vec<GridArea> {
    build_recs_grid_areas_for_panel_width(recommendations, RECS_DEFAULT_PANEL_WIDTH)
}

pub fn recs_source_label(source: &PinRecsSource) -> &'static str {
    match source {
        PinRecsSource::RelatedPinFeed => "визуально похожие",
        PinRecsSource::RelatedModules => "связанные модули",
        PinRecsSource::SearchFallback(_) => "поиск по метаданным",
    }
}

pub fn render_recs_section(
    tab: &OpenPinTab,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let grid_id = SharedString::from(format!("recs-grid-{}", tab.pin.id));
    let weak_refresh = app_entity.downgrade();
    let weak_cards = app_entity.downgrade();
    let weak_more = app_entity.downgrade();
    let count_label = if tab.recommendations.is_empty() {
        String::new()
    } else {
        format!(
            " ({} · {})",
            tab.recommendations.len(),
            recs_source_label(&tab.rec_source)
        )
    };

    div()
        .v_flex()
        .gap_2()
        .child(
            div()
                .h_flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .gap_1()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::BOLD)
                                .text_color(cx.theme().foreground)
                                .child("Похожие пины"),
                        )
                        .when(!count_label.is_empty(), |row| {
                            row.child(
                                div()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(count_label),
                            )
                        }),
                )
                .child(
                    Button::new("btn-refresh-recs")
                        .ghost()
                        .xsmall()
                        .icon(IconName::RefreshCw)
                        .disabled(tab.is_loading_recs)
                        .on_click(move |_, _, cx| {
                            _ = weak_refresh.update(cx, |state, cx| {
                                state.refresh_active_tab_recs(cx);
                            });
                        }),
                ),
        )
        .when(
            tab.recommendations.is_empty() && tab.is_loading_recs,
            |col| {
                col.child(
                    div()
                        .p_4()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .h_flex()
                        .justify_center()
                        .child("Подбираем похожие пины..."),
                )
            },
        )
        .when_some(tab.recs_error.clone(), |col, err| {
            col.child(
                div()
                    .p_3()
                    .rounded_md()
                    .border_1()
                    .border_color(cx.theme().danger)
                    .bg(cx.theme().secondary)
                    .text_xs()
                    .text_color(cx.theme().danger)
                    .child(format!("Не удалось загрузить рекомендации: {}", err)),
            )
        })
        .when(
            tab.recommendations.is_empty() && !tab.is_loading_recs && tab.recs_error.is_none(),
            |col| {
                col.child(
                    div()
                        .p_3()
                        .rounded_md()
                        .border_1()
                        .border_color(cx.theme().border)
                        .bg(cx.theme().secondary)
                        .text_xs()
                        .text_color(cx.theme().muted_foreground)
                        .child("Похожие пины не найдены"),
                )
            },
        )
        .when(!tab.recommendations.is_empty(), |col| {
            col.child(
                grid_layout(grid_id, &tab.recs_grid_state, cx)
                    .row_height(rems(RECS_ROW_HEIGHT_REMS))
                    .gap_2()
                    .items(
                        tab.recommendations
                            .iter()
                            .enumerate()
                            .map(|(idx, entry)| {
                                let rec_pin = &entry.pin;
                                let rec_path = &entry.preview_path;
                                let rec_title: String =
                                    rec_pin.display_title(true).chars().take(55).collect();
                                let meta_text = if rec_pin.repin_count > 0 {
                                    format!("{} · ↻ {}", rec_pin.author, rec_pin.repin_count)
                                } else {
                                    rec_pin.author.clone()
                                };
                                let click_pin = rec_pin.clone();
                                let click_path = rec_path.clone();
                                let item_id = rec_grid_item_id(idx, &rec_pin.id);
                                let hover_border = cx.theme().primary;
                                let weak_open = weak_cards.clone();

                                GridItem::new(item_id)
                                    .rounded_md()
                                    .bg(cx.theme().secondary)
                                    .overflow_hidden()
                                    .cursor_pointer()
                                    .child(
                                        div()
                                            .v_flex()
                                            .size_full()
                                            .p_2()
                                            .gap_1()
                                            .rounded_md()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .hover(move |s| s.border_color(hover_border))
                                            .on_any_mouse_down(
                                                move |event: &MouseDownEvent, _, cx| {
                                                    let Some(mode) =
                                                        tab_open_mode_for_mouse_down(event)
                                                    else {
                                                        return;
                                                    };
                                                    cx.stop_propagation();
                                                    let pin = click_pin.clone();
                                                    let path = click_path.clone();
                                                    _ = weak_open.update(cx, |state, cx| {
                                                        state.open_pin_with_mode(
                                                            pin.clone(),
                                                            path.clone(),
                                                            false,
                                                            mode,
                                                            cx,
                                                        );
                                                    });
                                                },
                                            )
                                            .when_some(rec_path.clone(), |card, p| {
                                                card.child(
                                                    img(p)
                                                        .w_full()
                                                        .flex_1()
                                                        .min_h_0()
                                                        .rounded_sm()
                                                        .object_fit(ObjectFit::Contain),
                                                )
                                            })
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_xs()
                                                    .line_height(px(RECS_TITLE_LINE_HEIGHT_PX))
                                                    .h(px(RECS_TITLE_HEIGHT))
                                                    .line_clamp(RECS_TITLE_MAX_LINES)
                                                    .text_color(cx.theme().foreground)
                                                    .child(rec_title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_xs()
                                                    .line_height(px(RECS_META_LINE_HEIGHT_PX))
                                                    .h(px(RECS_META_HEIGHT))
                                                    .line_clamp(1)
                                                    .text_color(cx.theme().muted_foreground)
                                                    .child(meta_text),
                                            ),
                                    )
                            }),
                    ),
            )
        })
        .when(
            tab.rec_bookmark.is_some()
                || (!tab.recommendations.is_empty() && tab.is_loading_recs),
            |col| {
                col.child(
                    Button::new("btn-load-more-recs")
                        .outline()
                        .small()
                        .loading(tab.is_loading_recs)
                        .label(if tab.is_loading_recs {
                            "Загрузка похожих пинов..."
                        } else {
                            "Ещё похожие пины"
                        })
                        .on_click(move |_, _, cx| {
                            _ = weak_more.update(cx, |state, cx| {
                                state.load_more_tab_recs(cx);
                            });
                        }),
                )
            },
        )
}
