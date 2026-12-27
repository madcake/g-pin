use crate::models::{FeedType, PinData};
use crate::state::PinterestApp;
use crate::state::tabs::tab_open_mode_for_mouse_down;
use gpui_kit::component::scroll::Scrollbar;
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

pub fn render_feed_virtual_list(
    app: &PinterestApp,
    app_entity: &Entity<PinterestApp>,
    cx: &App,
) -> impl IntoElement {
    let card_width = (app.col2_width - 32.0).max(220.0);
    let item_sizes = compute_feed_item_sizes(&app.feed_items, card_width, app.is_loading_feed);
    let selected_idx = app.selected_feed_idx;

    if app.feed_items.is_empty() && !app.is_loading_feed {
        return div()
            .flex_1()
            .w_full()
            .min_h_0()
            .v_flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child("Нет пинов")
            .into_any_element();
    }

    div()
        .relative()
        .flex_1()
        .w_full()
        .min_h_0()
        .child(
            gpui_kit::component::v_virtual_list(
                app_entity.clone(),
                "pins-feed",
                item_sizes,
                move |this, range: std::ops::Range<usize>, _window, cx| {
                    if !this.is_loading_feed
                        && this.has_more
                        && range.end + 4 >= this.feed_items.len()
                    {
                        cx.spawn(async move |this, cx| {
                            let _ = this.update(cx, |app, cx| {
                                app.load_next_batch(cx);
                            });
                        })
                        .detach();
                    }

                    range
                        .map(|idx| {
                            if idx >= this.feed_items.len() {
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
            .px_2(),
        )
        .child(Scrollbar::vertical(&app.feed_scroll_handle).viewport_from_layout())
        .into_any_element()
}

