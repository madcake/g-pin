use gpui::*;
use gpui::prelude::FluentBuilder;

pub struct TextInput {
    pub content: String,
    pub placeholder: SharedString,
    pub is_password: bool,
    pub focus_handle: FocusHandle,
}

impl TextInput {
    pub fn new(placeholder: impl Into<SharedString>, is_password: bool, cx: &mut Context<Self>) -> Self {
        Self {
            content: String::new(),
            placeholder: placeholder.into(),
            is_password,
            focus_handle: cx.focus_handle(),
        }
    }

    pub fn set_text(&mut self, text: impl Into<String>, cx: &mut Context<Self>) {
        self.content = text.into();
        cx.notify();
    }

    pub fn text(&self) -> &str {
        &self.content
    }

    fn on_key_down(&mut self, event: &KeyDownEvent, _window: &mut Window, cx: &mut Context<Self>) {
        let key = event.keystroke.key.as_str();
        let mods = &event.keystroke.modifiers;

        if (mods.platform || mods.control) && key.eq_ignore_ascii_case("v") {
            if let Some(item) = cx.read_from_clipboard() {
                if let Some(text) = item.text() {
                    self.content.push_str(&text);
                    cx.notify();
                }
            }
            return;
        }

        if (mods.platform || mods.control) && key == "backspace" {
            self.content.clear();
            cx.notify();
            return;
        }

        match key {
            "backspace" => {
                self.content.pop();
                cx.notify();
            }
            "space" => {
                self.content.push(' ');
                cx.notify();
            }
            _ => {
                if let Some(ch) = &event.keystroke.key_char {
                    if !mods.control && !mods.platform {
                        self.content.push_str(ch);
                        cx.notify();
                    }
                }
            }
        }
    }
}

impl Focusable for TextInput {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl Render for TextInput {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let is_focused = self.focus_handle.is_focused(window);
        let is_empty = self.content.is_empty();

        let display_text = if is_empty {
            self.placeholder.to_string()
        } else if self.is_password {
            "•".repeat(self.content.chars().count().min(32))
        } else if self.content.chars().count() > 54 {
            let tail: String = self
                .content
                .chars()
                .rev()
                .take(54)
                .collect::<String>()
                .chars()
                .rev()
                .collect();
            format!("…{}", tail)
        } else {
            self.content.clone()
        };

        div()
            .track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus_handle, cx);
                    cx.notify();
                }),
            )
            .flex()
            .items_center()
            .px_2()
            .py_1()
            .rounded_md()
            .bg(rgb(0xffffff))
            .border_1()
            .border_color(if is_focused { rgb(0xe60023) } else { rgb(0xcccccc) })
            .text_sm()
            .text_color(if is_empty { rgb(0x999999) } else { rgb(0x111111) })
            .cursor_text()
            .child(display_text)
            .when(is_focused, |el| {
                el.child(div().w(px(1.5)).h(px(14.0)).ml_0p5().bg(rgb(0xe60023)))
            })
    }
}
