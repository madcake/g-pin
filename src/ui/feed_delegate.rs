use crate::models::{FeedType, PinData};
use crate::state::PinterestApp;
use crate::state::feed::filtered_feed_indices;
use crate::state::tabs::tab_open_mode_for_mouse_down;
use crate::ui::scroll_indicator::{
    ScrollMetrics, compute_scroll_metrics, render_scroll_overlay, scroll_offsets_from_handle,
};
use gpui_kit::component::button::*;
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::path::PathBuf;
use std::rc::Rc;

pub const CARD_PADDING_H: f32 = 16.0;
pub const CARD_PADDING_V: f32 = 16.0;
pub const CARD_BORDER_V: f32 = 4.0;
pub const CARD_GAP: f32 = 8.0;
pub const TITLE_LINE_HEIGHT_PX: f32 = 18.0;
pub const TITLE_MAX_LINES: usize = 2;
pub const TITLE_HEIGHT: f32 = TITLE_LINE_HEIGHT_PX * TITLE_MAX_LINES as f32;
pub const CARD_MARGIN_V: f32 = 8.0;
pub const DEFAULT_IMAGE_HEIGHT: f32 = 220.0;
pub const LOADING_CARD_HEIGHT: f32 = 64.0;
pub use crate::ui::scroll_indicator::BACK_TO_TOP_SCROLL_THRESHOLD;

pub type FeedScrollMetrics = ScrollMetrics;

pub fn compute_feed_scroll_metrics(offset_y: f32, max_offset_y: f32) -> FeedScrollMetrics {
    compute_scroll_metrics(offset_y, max_offset_y)
}

pub fn feed_scroll_offsets_from_handle(handle: &VirtualListScrollHandle) -> (f32, f32) {
    scroll_offsets_from_handle(handle)
}

#[derive(Clone)]
pub struct FeedItemEntry {
    pub pin: PinData,
    pub preview_path: Option<PathBuf>,
    pub image_dims: Option<(u32, u32)>,
}

impl FeedItemEntry {
    pub fn from_pin(pin: PinData, preview_path: Option<PathBuf>) -> Self {
        let image_dims = preview_path
            .as_ref()
            .and_then(|p| image::image_dimensions(p).ok());
        Self {
            pin,
            preview_path,
            image_dims,
        }
    }

    pub fn image_height_for_width(&self, card_width: f32) -> f32 {
        let img_w = (card_width - CARD_PADDING_H).max(1.0);
        match self.image_dims {
            Some((w, h)) if w > 0 && h > 0 => (img_w * (h as f32 / w as f32)).ceil(),
            _ if self.preview_path.is_some() => DEFAULT_IMAGE_HEIGHT,
            _ => 0.0,
        }
    }

    pub fn card_height_for_width(&self, card_width: f32) -> f32 {
        let img_h = self.image_height_for_width(card_width);
        let gap = if img_h > 0.0 { CARD_GAP } else { 0.0 };
        CARD_PADDING_V + CARD_BORDER_V + img_h + gap + TITLE_HEIGHT + CARD_MARGIN_V
    }
}

pub fn compute_feed_item_sizes(
    items: &[FeedItemEntry],
    card_width: f32,
    is_loading: bool,
) -> Rc<Vec<gpui_kit::Size<Pixels>>> {
    let mut sizes = Vec::with_capacity(items.len() + usize::from(is_loading));
    for item in items {
        sizes.push(size(
            px(card_width),
            px(item.card_height_for_width(card_width)),
        ));
    }
    if is_loading {
        sizes.push(size(px(card_width), px(LOADING_CARD_HEIGHT)));
    }
    Rc::new(sizes)
}

#[derive(Clone, Default)]
pub struct FeedLayoutCache {
    items_version: u64,
    query: String,
    card_width_bits: u32,
    is_loading: bool,
    has_retry_card: bool,
    visible_indices: Rc<Vec<usize>>,
    item_sizes: Rc<Vec<gpui_kit::Size<Pixels>>>,
}

impl FeedLayoutCache {
    pub fn get_or_compute(
        &mut self,
        items: &[FeedItemEntry],
        items_version: u64,
        query: &str,
        card_width: f32,
        is_loading: bool,
        has_retry_card: bool,
    ) -> (Rc<Vec<usize>>, Rc<Vec<gpui_kit::Size<Pixels>>>) {
        let width_bits = card_width.to_bits();
        let footer = is_loading || has_retry_card;
        let cached_footer = self.is_loading || self.has_retry_card;
        if self.items_version == items_version
            && self.query == query
            && self.card_width_bits == width_bits
            && cached_footer == footer
            && (!items.is_empty() || self.visible_indices.is_empty())
        {
            return (
                Rc::clone(&self.visible_indices),
                Rc::clone(&self.item_sizes),
            );
        }

        let visible_indices = filtered_feed_indices(items, query);
        let mut sizes = Vec::with_capacity(visible_indices.len() + usize::from(footer));
        for &idx in &visible_indices {
            if let Some(item) = items.get(idx) {
                sizes.push(size(
                    px(card_width),
                    px(item.card_height_for_width(card_width)),
                ));
            }
        }
        if footer {
            sizes.push(size(px(card_width), px(LOADING_CARD_HEIGHT)));
        }

        self.items_version = items_version;
        self.query = query.to_string();
        self.card_width_bits = width_bits;
        self.is_loading = is_loading;
        self.has_retry_card = has_retry_card;
        self.visible_indices = Rc::new(visible_indices);
        self.item_sizes = Rc::new(sizes);

        (
            Rc::clone(&self.visible_indices),
            Rc::clone(&self.item_sizes),
        )
    }
}

pub fn feed_card_width(panel_width: f32) -> f32 {
    (panel_width - 32.0).max(88.0)
}

pub fn render_feed_virtual_list(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let card_width = feed_card_width(app.col2_width);
    let filter_active = !app.local_filter_query.trim().is_empty();
    let has_retry_card = !app.is_loading_feed && app.feed_error.is_some();
    let (visible_indices_for_list, item_sizes) = app.feed_layout_cache.borrow_mut().get_or_compute(
        &app.feed_items,
        app.feed_items_version,
        &app.local_filter_query,
        card_width,
        app.is_loading_feed,
        has_retry_card,
    );
    let selected_idx = app.selected_feed_idx;

    if visible_indices_for_list.is_empty() && !app.is_loading_feed {
        if let Some(err) = app.feed_error.clone() {
            let weak_retry = app_entity.downgrade();
            return div()
                .flex_1()
                .w_full()
                .min_h_0()
                .v_flex()
                .items_center()
                .justify_center()
                .gap_3()
                .p_4()
                .child(
                    div()
                        .v_flex()
                        .items_center()
                        .gap_1()
                        .max_w(px(280.0))
                        .p_3()
                        .rounded_lg()
                        .border_1()
                        .border_color(cx.theme().danger.opacity(0.45))
                        .bg(cx.theme().secondary)
                        .child(
                            div()
                                .h_flex()
                                .items_center()
                                .gap_1()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(cx.theme().danger)
                                .child(Icon::new(IconName::TriangleAlert).xsmall())
                                .child("Не удалось загрузить ленту"),
                        )
                        .child(
                            div()
                                .text_xs()
                                .text_center()
                                .text_color(cx.theme().muted_foreground)
                                .child(err),
                        ),
                )
                .child(
                    gpui_kit::component::button::Button::new("btn-feed-retry-empty")
                        .primary()
                        .small()
                        .icon(IconName::RefreshCw)
                        .label("Повторить")
                        .on_click(move |_, _, cx| {
                            _ = weak_retry.update(cx, |state, cx| {
                                state.retry_feed_load(cx);
                            });
                        }),
                )
                .into_any_element();
        }

        return div()
            .flex_1()
            .w_full()
            .min_h_0()
            .v_flex()
            .items_center()
            .justify_center()
            .px_3()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(if filter_active && !app.feed_items.is_empty() {
                "По локальному фильтру ничего не найдено"
            } else {
                "Нет пинов"
            })
            .into_any_element();
    }

    let visible_count = visible_indices_for_list.len();
    let weak_retry_footer = app_entity.downgrade();
    let weak_wheel = app_entity.downgrade();
    let weak_obs = app_entity.downgrade();
    let weak_top = app_entity.downgrade();
    let last_observed_cell = Rc::clone(&app.feed_last_observed_scroll);

    div()
        .id("pins-feed-viewport")
        .relative()
        .flex_1()
        .w_full()
        .min_h_0()
        .on_scroll(move |_, _, cx| {
            _ = weak_wheel.update(cx, |state, _| {
                state.cancel_pending_feed_scroll_restore();
            });
        })
        .child(
            gpui_kit::component::v_virtual_list(
                app_entity.clone(),
                "pins-feed",
                item_sizes,
                move |this, range: std::ops::Range<usize>, _window, cx| {
                    if !this.is_loading_feed
                        && this.has_more
                        && this.feed_error.is_none()
                        && !filter_active
                        && range.end + 4 >= visible_count
                    {
                        cx.spawn(async move |this, cx| {
                            let _ = this.update(cx, |app, cx| {
                                app.load_next_batch(cx);
                            });
                        })
                        .detach();
                    }

                    range
                        .map(|vis_idx| {
                            if vis_idx >= visible_indices_for_list.len() {
                                if !this.is_loading_feed {
                                    if let Some(err) = this.feed_error.as_deref() {
                                        let weak_retry = weak_retry_footer.clone();
                                        return div()
                                            .w_full()
                                            .py_1()
                                            .child(
                                                div()
                                                    .w(px(card_width))
                                                    .mx_auto()
                                                    .p_2()
                                                    .rounded_lg()
                                                    .border_1()
                                                    .border_color(cx.theme().danger.opacity(0.45))
                                                    .bg(cx.theme().secondary)
                                                    .h_flex()
                                                    .items_center()
                                                    .justify_between()
                                                    .gap_2()
                                                    .child(
                                                        div()
                                                            .flex_1()
                                                            .min_w_0()
                                                            .truncate()
                                                            .text_xs()
                                                            .text_color(cx.theme().danger)
                                                            .child(format!("Ошибка: {err}")),
                                                    )
                                                    .child(
                                                        gpui_kit::component::button::Button::new(
                                                            "btn-feed-retry-footer",
                                                        )
                                                        .outline()
                                                        .xsmall()
                                                        .icon(IconName::RefreshCw)
                                                        .label("Повторить")
                                                        .on_click(move |_, _, cx| {
                                                            _ = weak_retry.update(cx, |state, cx| {
                                                                state.retry_feed_load(cx);
                                                            });
                                                        }),
                                                    ),
                                            )
                                            .into_any_element();
                                    }
                                }
                                return div()
                                    .w_full()
                                    .py_1()
                                    .child(
                                        div()
                                            .w(px(card_width))
                                            .mx_auto()
                                            .p_4()
                                            .rounded_lg()
                                            .border_1()
                                            .border_color(cx.theme().border)
                                            .bg(cx.theme().secondary)
                                            .h_flex()
                                            .justify_center()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child("⏳ Загрузка пинов..."),
                                    )
                                    .into_any_element();
                            }

                            let idx = visible_indices_for_list[vis_idx];
                            let entry = &this.feed_items[idx];
                            let pin = entry.pin.clone();
                            let click_path = entry.preview_path.clone();
                            let img_height = entry.image_height_for_width(card_width);
                            let is_selected = selected_idx == Some(idx);
                            let title = pin.display_title(true);

                            div()
                                .id(("feed-pin", idx))
                                .w_full()
                                .py_1()
                                .child(
                                    div()
                                        .w(px(card_width))
                                        .mx_auto()
                                        .p_2()
                                        .rounded_lg()
                                        .bg(if is_selected {
                                            cx.theme().accent
                                        } else {
                                            cx.theme().secondary
                                        })
                                        .border_2()
                                        .border_color(if is_selected {
                                            cx.theme().primary
                                        } else {
                                            cx.theme().border
                                        })
                                        .cursor_pointer()
                                        .on_any_mouse_down(cx.listener(
                                            move |state, event: &MouseDownEvent, _, cx| {
                                                let Some(mode) =
                                                    tab_open_mode_for_mouse_down(event)
                                                else {
                                                    return;
                                                };
                                                state.cancel_pending_feed_scroll_restore();
                                                state.selected_feed_idx = Some(idx);
                                                let is_board_pin = state.is_selected_board_owned()
                                                    && matches!(
                                                        state.feed_type,
                                                        FeedType::BoardPins | FeedType::SectionPins
                                                    );
                                                state.open_pin_with_mode(
                                                    pin.clone(),
                                                    click_path.clone(),
                                                    is_board_pin,
                                                    mode,
                                                    cx,
                                                );
                                            },
                                        ))
                                        .child(
                                            div()
                                                .v_flex()
                                                .gap_2()
                                                .when_some(
                                                    entry.preview_path.clone(),
                                                    |el, path| {
                                                        el.child(
                                                            img(path)
                                                                .w(px(card_width - CARD_PADDING_H))
                                                                .h(px(img_height))
                                                                .rounded_md()
                                                                .object_fit(ObjectFit::Contain),
                                                        )
                                                    },
                                                )
                                                .child(
                                                    div()
                                                        .text_xs()
                                                        .line_height(px(TITLE_LINE_HEIGHT_PX))
                                                        .h(px(TITLE_HEIGHT))
                                                        .line_clamp(TITLE_MAX_LINES)
                                                        .text_color(cx.theme().foreground)
                                                        .child(title),
                                                ),
                                        ),
                                )
                                .into_any_element()
                        })
                        .collect()
                },
            )
            .track_scroll(&app.feed_scroll_handle)
            .pl_2()
            .pr_4(),
        )
        .child(render_scroll_overlay(
            "feed-scrollbar",
            "btn-feed-scroll-top",
            &app.feed_scroll_handle,
            last_observed_cell,
            "Вернуться в начало ленты",
            move |offset_y, max_offset_y, rendered_metrics, _, window, cx| {
                let weak_sync = weak_obs.clone();
                window.defer(cx, move |_, cx| {
                    _ = weak_sync.update(cx, |state, cx| {
                        state.sync_feed_scroll_observation(
                            offset_y,
                            max_offset_y,
                            rendered_metrics,
                            cx,
                        );
                    });
                });
            },
            move |_, cx| {
                _ = weak_top.update(cx, |state, cx| {
                    state.scroll_feed_to_top(cx);
                });
            },
            cx,
        ))
        .into_any_element()
}

