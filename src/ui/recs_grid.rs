use crate::models::{OpenPinTab, PinData, PinRecsSource};
use crate::state::PinterestApp;
use gpui_kit::component::button::*;
use gpui_kit::component::grid_layout::{GridArea, GridItem, grid_layout};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::path::PathBuf;

pub const RECS_GRID_COLS: usize = 2;
pub const RECS_ROW_HEIGHT_REMS: f32 = 1.5;
pub const RECS_ROW_HEIGHT_PX: f32 = RECS_ROW_HEIGHT_REMS * 16.0;
pub const RECS_GRID_GAP_PX: f32 = 8.0;
pub const RECS_REF_IMAGE_WIDTH: f32 = 300.0;
pub const RECS_CARD_CHROME_HEIGHT: f32 = 72.0;
pub const RECS_DEFAULT_IMAGE_HEIGHT: f32 = 200.0;
pub const RECS_TITLE_HEIGHT: f32 = 32.0;
pub const RECS_META_HEIGHT: f32 = 16.0;
pub const RECS_MIN_ROW_SPAN: usize = 4;

pub fn rec_grid_item_id(idx: usize, pin_id: &str) -> SharedString {
    SharedString::from(format!("rec-{idx}-{pin_id}"))
}

pub fn recs_row_span_for_dims(dims: Option<(u32, u32)>, has_preview: bool) -> usize {
    let img_h = match dims {
        Some((w, h)) if w > 0 && h > 0 => {
            (RECS_REF_IMAGE_WIDTH * (h as f32 / w as f32)).clamp(120.0, 520.0)
        }
        _ if has_preview => RECS_DEFAULT_IMAGE_HEIGHT,
        _ => 0.0,
    };
    let total_h = img_h + RECS_CARD_CHROME_HEIGHT;
    let step = RECS_ROW_HEIGHT_PX + RECS_GRID_GAP_PX;
    ((total_h + RECS_GRID_GAP_PX) / step)
        .ceil()
        .max(RECS_MIN_ROW_SPAN as f32) as usize
}

pub fn build_recs_grid_areas(recommendations: &[(PinData, Option<PathBuf>)]) -> Vec<GridArea> {
    let mut col_rows = [0usize; RECS_GRID_COLS];
    let mut areas = Vec::with_capacity(recommendations.len());

    for (idx, (pin, preview_path)) in recommendations.iter().enumerate() {
        let col = if col_rows[0] <= col_rows[1] { 0 } else { 1 };
        let row = col_rows[col];
        let dims = preview_path
            .as_ref()
            .and_then(|p| image::image_dimensions(p).ok());
        let row_span = recs_row_span_for_dims(dims, preview_path.is_some());

        areas.push(
            GridArea::new(rec_grid_item_id(idx, &pin.id))
                .col(col)
                .row(row)
                .col_span(1)
                .row_span(row_span),
        );
        col_rows[col] += row_span;
    }

    areas
}

pub fn recs_source_label(source: &PinRecsSource) -> &'static str {
    match source {
        PinRecsSource::RelatedPinFeed => "визуально похожие",
        PinRecsSource::RelatedModules => "связанные модули",
        PinRecsSource::SearchFallback(_) => "поиск по метаданным",
    }
}

pub fn render_recs_section(tab: &OpenPinTab, cx: &mut Context<PinterestApp>) -> impl IntoElement {
    let grid_id = SharedString::from(format!("recs-grid-{}", tab.pin.id));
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
        .mt_2()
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
                        .on_click(cx.listener(|state, _, _, cx| state.refresh_active_tab_recs(cx))),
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
                            .map(|(idx, (rec_pin, rec_path))| {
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
                                            .on_mouse_down(
                                                MouseButton::Left,
                                                cx.listener(move |state, _, _, cx| {
                                                    cx.stop_propagation();
                                                    state.open_pin_in_tab(
                                                        click_pin.clone(),
                                                        click_path.clone(),
                                                        false,
                                                        cx,
                                                    );
                                                }),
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
                                                    .h(px(RECS_TITLE_HEIGHT))
                                                    .overflow_hidden()
                                                    .text_color(cx.theme().foreground)
                                                    .child(rec_title),
                                            )
                                            .child(
                                                div()
                                                    .flex_none()
                                                    .text_xs()
                                                    .h(px(RECS_META_HEIGHT))
                                                    .overflow_hidden()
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
                        .on_click(cx.listener(|state, _, _, cx| state.load_more_tab_recs(cx))),
                )
            },
        )
}
