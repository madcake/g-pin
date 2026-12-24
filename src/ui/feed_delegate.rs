use crate::models::PinData;
use crate::state::PinterestApp;
use gpui_kit::base::IndexPath;
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::component::*;
use gpui_kit::prelude::FluentBuilder;
use gpui_kit::*;
use std::path::PathBuf;

pub struct FeedDelegate {
    pub app: WeakEntity<PinterestApp>,
    pub items: Vec<(PinData, Option<PathBuf>)>,
    pub selected_index: Option<IndexPath>,
    pub card_width: f32,
    pub is_loading: bool,
    pub has_more: bool,
}

impl FeedDelegate {
    pub fn new(app: WeakEntity<PinterestApp>, card_width: f32) -> Self {
        Self {
            app,
            items: Vec::new(),
            selected_index: None,
            card_width,
            is_loading: false,
            has_more: false,
        }
    }
}

impl ListDelegate for FeedDelegate {
    type Item = ListItem;

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.items.len() + usize::from(self.is_loading)
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        if ix.row >= self.items.len() {
            return Some(
                ListItem::new(("feed-loading", ix.row))
                    .disabled(true)
                    .px_1()
                    .py_1()
                    .child(
                        div()
                            .w(px(self.card_width))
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
                    ),
            );
        }

        let (pin, preview_path) = self.items[ix.row].clone();
        let is_selected = self.selected_index == Some(ix);
        let title = pin.display_title(true);

        Some(
            ListItem::new(("feed-pin", ix.row))
                .px_1()
                .py_1()
                .rounded_lg()
                .accessibility_label(title.clone())
                .selected(is_selected)
                .child(
                    div()
                        .w(px(self.card_width))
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
                        .child(
                            div()
                                .v_flex()
                                .gap_2()
                                .child(
                                    div()
                                        .w(px(self.card_width - 16.0))
                                        .h(px(220.0))
                                        .rounded_md()
                                        .overflow_hidden()
                                        .bg(cx.theme().background)
                                        .when_some(preview_path, |el, path| {
                                            el.child(
                                                img(path)
                                                    .w_full()
                                                    .h_full()
                                                    .object_fit(ObjectFit::Contain),
                                            )
                                        }),
                                )
                                .child(
                                    div()
                                        .text_xs()
                                        .h(px(32.0))
                                        .overflow_hidden()
                                        .text_color(cx.theme().foreground)
                                        .child(title),
                                ),
                        ),
                ),
        )
    }

    fn is_item_disabled(&self, ix: IndexPath, _cx: &App) -> bool {
        ix.row >= self.items.len()
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .size_full()
            .v_flex()
            .items_center()
            .justify_center()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child("Нет пинов")
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_index = ix;
        cx.notify();
    }

    fn has_more(&self, _cx: &App) -> bool {
        self.has_more && !self.is_loading
    }

    fn load_more_threshold(&self) -> usize {
        4
    }

    fn load_more(&mut self, _window: &mut Window, cx: &mut Context<ListState<Self>>) {
        let _ = self.app.update(cx, |app, cx| {
            app.load_next_batch(cx);
        });
    }
}
