use crate::state::*;
use crate::ui::status_bar::render_app_status_bar;
use gpui_kit::component::*;
use gpui_kit::*;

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
                this.close_all_tabs(cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if this.open_tabs.len() > 1 {
                    let cur = this.active_tab_idx.unwrap_or(0);
                    let next = (cur + 1) % this.open_tabs.len();
                    this.set_active_tab(next, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if this.open_tabs.len() > 1 {
                    let cur = this.active_tab_idx.unwrap_or(0);
                    let prev = (cur + this.open_tabs.len() - 1) % this.open_tabs.len();
                    this.set_active_tab(prev, cx);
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
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            .v_flex()
            .size_full()
            .bg(cx.theme().background)
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .overflow_hidden()
                    .child(self.dock_area.clone()),
            )
            .child(render_app_status_bar(self, cx))
    }
}
