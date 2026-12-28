use crate::state::tabs::{cycle_tab_index, select_tab_shortcut_index};
use crate::state::*;
use crate::ui::status_bar::render_app_status_bar;
use gpui_kit::component::dock::DockPlacement;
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
                this.close_active_tab_by_shortcut(cx);
            }))
            .on_action(cx.listener(|this, _: &CloseAllTabs, _, cx| {
                this.close_all_tabs(cx);
            }))
            .on_action(cx.listener(|this, _: &ReopenClosedTab, _, cx| {
                this.reopen_closed_tab(cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, _, cx| {
                if let Some(next) = cycle_tab_index(this.active_tab_idx, this.open_tabs.len(), 1) {
                    this.set_active_tab(next, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &PrevTab, _, cx| {
                if let Some(prev) = cycle_tab_index(this.active_tab_idx, this.open_tabs.len(), -1)
                {
                    this.set_active_tab(prev, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab1, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 1) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab2, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 2) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab3, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 3) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab4, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 4) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab5, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 5) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab6, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 6) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab7, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 7) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTab8, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 8) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &SelectTabLast, _, cx| {
                if let Some(idx) = select_tab_shortcut_index(this.open_tabs.len(), 9) {
                    this.set_active_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &ZoomIn, _, cx| {
                this.adjust_active_tab_zoom(0.25, None, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomOut, _, cx| {
                this.adjust_active_tab_zoom(-0.25, None, cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomReset, _, cx| {
                this.adjust_active_tab_zoom(0.0, Some(1.0), cx);
            }))
            .on_action(cx.listener(|this, _: &ZoomActualSize, _, cx| {
                this.zoom_active_tab_to_native(cx);
            }))
            .on_action(cx.listener(|this, _: &SaveActivePin, _, cx| {
                if let Some(tab) = this.active_tab_idx.and_then(|idx| this.open_tabs.get(idx)) {
                    let pin_id = tab.pin.id.clone();
                    let src = tab.orig_path.clone().or_else(|| tab.preview_path.clone());
                    this.save_pin_original(pin_id, src, cx);
                } else {
                    this.set_error_status("Нет активного пина для сохранения.");
                    cx.notify();
                }
            }))
            .on_action(cx.listener(|this, _: &FocusFeedSearch, window, cx| {
                let search_input = this.search_input.clone();
                search_input.update(cx, |input, cx| input.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &FocusLocalFilter, window, cx| {
                let filter_input = this.local_filter_input.clone();
                filter_input.update(cx, |input, cx| input.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &FocusBoardsSearch, window, cx| {
                if !this.is_authenticated {
                    return;
                }
                let dock_area = this.dock_area.clone();
                let is_open = dock_area.read(cx).is_dock_open(DockPlacement::Left);
                if !is_open {
                    dock_area.update(cx, |area, cx| {
                        area.toggle_dock(DockPlacement::Left, window, cx);
                    });
                }
                let boards_list = this.boards_list.clone();
                boards_list.update(cx, |list, cx| list.focus(window, cx));
            }))
            .on_action(cx.listener(|this, _: &DeleteActivePin, window, cx| {
                if let Some(tab) = this.active_tab_idx.and_then(|idx| this.open_tabs.get(idx)) {
                    let pin_id = tab.pin.id.clone();
                    this.request_delete_pin_confirmation(pin_id, window, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &OpenActivePinInBrowser, _, cx| {
                if let Some(tab) = this.active_tab_idx.and_then(|idx| this.open_tabs.get(idx)) {
                    let url = tab.pin.pin_url.trim();
                    if !url.is_empty() {
                        cx.open_url(url);
                    }
                }
            }))
            .on_action(cx.listener(|this, _: &RefreshBoard, _, cx| this.start_new_feed(true, cx)))
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                if event.keystroke.key == "space"
                    && event.keystroke.modifiers == Modifiers::none()
                    && !event.is_held
                    && !window.has_active_dialog(cx)
                    && !window.has_active_sheet(cx)
                {
                    this.set_space_pan_held(true, cx);
                }
            }))
            .on_key_up(cx.listener(|this, event: &KeyUpEvent, _, cx| {
                if event.keystroke.key == "space" {
                    this.set_space_pan_held(false, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &EscapePressed, window, cx| {
                if !this.focus_handle.is_focused(window) {
                    window.focus(&this.focus_handle, cx);
                } else if let Some(idx) = this.active_tab_idx {
                    this.close_tab(idx, cx);
                }
            }))
            .on_action(cx.listener(|this, _: &Quit, _, cx| {
                this.flush_feed_scroll_state_and_persist();
                cx.quit();
            }))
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
