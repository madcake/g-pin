use crate::state::*;
use crate::ui::details_view::render_details_panel;
use crate::ui::feed::render_feed_column;
use crate::ui::sidebar::render_sidebar;
use gpui_kit::component::*;
use gpui_kit::*;

impl Focusable for PinterestApp {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for PinterestApp {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let win_width = f32::from(window.viewport_size().width);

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
            .on_action(cx.listener(|_, _: &Quit, _, cx| cx.quit()))
            // Обработка ресайза 3-й колонки при перетаскивании разделителя
            .on_mouse_move(cx.listener(move |this, event: &MouseMoveEvent, _, cx| {
                if this.is_resizing_details {
                    if event.pressed_button == Some(MouseButton::Left) {
                        // 240.0 — фиксированная ширина 1-й колонки
                        let max_col2 = (win_width - 240.0 - 340.0).max(260.0);
                        this.col2_width = (f32::from(event.position.x) - 240.0).clamp(260.0, max_col2);
                        cx.notify();
                    } else {
                        this.is_resizing_details = false;
                        cx.notify();
                    }
                }
            }))
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|this, _, _, cx| {
                    if this.is_resizing_details {
                        this.is_resizing_details = false;
                        cx.notify();
                    }
                }),
            )
            .h_flex()
            .size_full()
            .bg(cx.theme().background)
            // Колонка 1: Профиль / вход + список досок
            .child(render_sidebar(self, cx))
            // Колонка 2: Пины доски или рекомендации к доске
            .child(render_feed_column(self, cx))
            // Разделитель для ресайза ширины 3-й колонки
            .child(
                div()
                    .id("details-resize-handle")
                    .w(px(6.0))
                    .h_full()
                    .flex_none()
                    .cursor(CursorStyle::ResizeLeftRight)
                    .bg(if self.is_resizing_details {
                        cx.theme().primary
                    } else {
                        cx.theme().border
                    })
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _, _, cx| {
                            this.is_resizing_details = true;
                            cx.notify();
                        }),
                    ),
            )
            // Колонка 3: Детали изображения на всю оставшуюся ширину
            .child(render_details_panel(self, cx))
    }
}
