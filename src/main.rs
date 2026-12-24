mod api;
mod cache;
mod models;
mod state;
mod ui;

use crate::state::*;
use crate::ui::add_pin_modal::render_add_pin_modal;
use crate::ui::controls::render_controls;
use crate::ui::details_view::render_details_panel;
use crate::ui::feed::render_feed;
use gpui::prelude::FluentBuilder;
use gpui::*;

impl Focusable for PinterestApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PinterestApp {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        div()
            .id("pinterest-root")
            .key_context("PinterestViewer")
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(|this, _: &MoveDown, _, cx| this.navigate_feed(1, cx)))
            .on_action(cx.listener(|this, _: &MoveUp, _, cx| this.navigate_feed(-1, cx)))
            .on_action(cx.listener(|this, _: &CloseTab, _, cx| {
                if let Some(idx) = this.active_tab_idx {
                    this.close_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &CloseAllTabs, _, cx| {
                this.open_tabs.clear();
                this.active_tab_idx = None;
                cx.notify();
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if this.open_tabs.len() > 1 {
                    let cur = this.active_tab_idx.unwrap_or(0);
                    this.active_tab_idx = Some((cur + 1) % this.open_tabs.len());
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if this.open_tabs.len() > 1 {
                    let cur = this.active_tab_idx.unwrap_or(0);
                    this.active_tab_idx =
                        Some((cur + this.open_tabs.len() - 1) % this.open_tabs.len());
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &RefreshBoard, _, cx| this.start_new_feed(true, cx)))
            .on_action(cx.listener(|this, _: &EscapePressed, window, cx| {
                if !this.focus_handle.is_focused(window) {
                    window.focus(&this.focus_handle, cx);
                } else if let Some(idx) = this.active_tab_idx {
                    this.close_tab(idx, cx);
                }
            }))
            .size_full()
            .flex()
            .flex_row()
            .bg(rgb(0xffffff))
            // Левая часть: панель управления + модальное окно нового пина + бесконечная лента
            .child(
                div()
                    .flex_1()
                    .h_full()
                    .flex()
                    .flex_col()
                    .child(render_controls(self, cx))
                    .when(self.show_add_modal, |col| {
                        col.child(render_add_pin_modal(self, cx))
                    })
                    .child(render_feed(self, cx)),
            )
            // Правая часть: панель вкладок открытых пинов
            .when(!self.open_tabs.is_empty(), |root| {
                root.child(render_details_panel(self, cx))
            })
    }
}

fn main() {
    let rt = Box::leak(Box::new(
        tokio::runtime::Runtime::new().expect("Не удалось запустить Tokio runtime"),
    ));
    let rt_handle = rt.handle().clone();

    gpui_platform::application().run(move |cx: &mut App| {
        cx.bind_keys([
            KeyBinding::new("down", MoveDown, Some("PinterestViewer")),
            KeyBinding::new("up", MoveUp, Some("PinterestViewer")),
            KeyBinding::new("cmd-w", CloseTab, Some("PinterestViewer")),
            KeyBinding::new("ctrl-w", CloseTab, Some("PinterestViewer")),
            KeyBinding::new("cmd-shift-w", CloseAllTabs, Some("PinterestViewer")),
            KeyBinding::new("ctrl-shift-w", CloseAllTabs, Some("PinterestViewer")),
            KeyBinding::new("ctrl-tab", NextTab, Some("PinterestViewer")),
            KeyBinding::new("ctrl-shift-tab", PrevTab, Some("PinterestViewer")),
            KeyBinding::new("cmd-r", RefreshBoard, Some("PinterestViewer")),
            KeyBinding::new("f5", RefreshBoard, Some("PinterestViewer")),
            KeyBinding::new("escape", EscapePressed, Some("PinterestViewer")),
        ]);

        let bounds = Bounds::centered(None, size(px(1100.0), px(860.0)), cx);
        cx.open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                ..Default::default()
            },
            move |window, cx| {
                cx.new(|cx| {
                    let app = PinterestApp::new(rt_handle.clone(), cx);
                    window.focus(&app.focus_handle, cx);
                    app
                })
            },
        )
            .detach();
    });
}