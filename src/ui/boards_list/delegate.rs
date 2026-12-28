use super::{BoardsListDelegate, BoardsListEntry};
use crate::models::BoardsSidebarTab;
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::component::*;
use gpui_kit::*;

impl ListDelegate for BoardsListDelegate {
    type Item = ListItem;

    fn perform_search(
        &mut self,
        query: &str,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Task<()> {
        self.apply_filter(query);
        cx.notify();
        Task::ready(())
    }

    fn items_count(&self, _section: usize, _cx: &App) -> usize {
        self.filtered_len()
    }

    fn item_accessibility_label(&self, ix: IndexPath, _cx: &App) -> Option<SharedString> {
        match self.entry_at(ix)? {
            BoardsListEntry::FollowedUser { user, .. } => {
                Some(format!("{} (@{})", user.full_name, user.username).into())
            }
            BoardsListEntry::Board { board, .. } => {
                Some(format!("{} ({})", board.name, board.pin_count).into())
            }
            BoardsListEntry::Section { section, .. } => {
                Some(format!("Поддоска {} ({})", section.title, section.pin_count).into())
            }
            BoardsListEntry::InfoRow { message, .. } => Some(message.clone().into()),
        }
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let entry = self.entry_at(ix)?.clone();
        let is_selected = self
            .selected_target_key
            .as_deref()
            .is_some_and(|k| k == entry.selection_key())
            || (self.selected_target_key.is_none()
                && self.selected_index.is_some_and(|s| s.eq_row(ix)));

        let row = match entry {
            BoardsListEntry::FollowedUser {
                user,
                expanded,
                is_loading,
                board_count_loaded,
            } => {
                let marker = if is_loading {
                    "⏳"
                } else if expanded {
                    "▾"
                } else {
                    "▸"
                };
                let count_label = board_count_loaded
                    .or((user.board_count > 0).then_some(user.board_count))
                    .map(|c| c.to_string())
                    .unwrap_or_else(|| "…".to_string());
                ListItem::new(("board-list-user", ix.row))
                    .px_2()
                    .py_1p5()
                    .rounded_md()
                    .selected(is_selected)
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_1p5()
                            .child(
                                div()
                                    .h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(marker),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(FontWeight::SEMIBOLD)
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(format!(
                                                "{} (@{})",
                                                user.full_name, user.username
                                            )),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(count_label),
                            ),
                    )
            }
            BoardsListEntry::Board {
                board,
                indent_level,
                expanded,
                is_loading_sections,
                has_sections,
            } => {
                let left_pad = 8.0 + f32::from(indent_level) * 14.0;
                let marker = if is_loading_sections {
                    "⏳"
                } else if !has_sections {
                    "•"
                } else if expanded {
                    "▾"
                } else {
                    "▸"
                };
                let label = if indent_level == 0 {
                    board
                        .owner_username
                        .as_deref()
                        .filter(|owner| {
                            self.mode == BoardsSidebarTab::Following && !owner.is_empty()
                        })
                        .map(|owner| format!("{} · @{}", board.name, owner))
                        .unwrap_or_else(|| board.name.clone())
                } else {
                    board.name.clone()
                };
                ListItem::new(("board-list-item", ix.row))
                    .pl(px(left_pad))
                    .pr_2()
                    .py_1p5()
                    .rounded_md()
                    .selected(is_selected)
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .h_flex()
                                    .flex_1()
                                    .min_w_0()
                                    .items_center()
                                    .gap_1()
                                    .child(
                                        div()
                                            .flex_none()
                                            .text_xs()
                                            .text_color(cx.theme().muted_foreground)
                                            .child(marker),
                                    )
                                    .child(
                                        div()
                                            .text_xs()
                                            .font_weight(if is_selected {
                                                FontWeight::SEMIBOLD
                                            } else {
                                                FontWeight::NORMAL
                                            })
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(label),
                                    ),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(if board.section_count > 0 {
                                        format!("{} ({}п)", board.pin_count, board.section_count)
                                    } else {
                                        board.pin_count.to_string()
                                    }),
                            ),
                    )
            }
            BoardsListEntry::Section {
                section,
                indent_level,
                ..
            } => {
                let left_pad = 8.0 + f32::from(indent_level) * 14.0;
                ListItem::new(("board-list-section", ix.row))
                    .pl(px(left_pad))
                    .pr_2()
                    .py_1()
                    .rounded_md()
                    .selected(is_selected)
                    .child(
                        div()
                            .h_flex()
                            .w_full()
                            .items_center()
                            .justify_between()
                            .gap_2()
                            .child(
                                div()
                                    .text_xs()
                                    .font_weight(if is_selected {
                                        FontWeight::SEMIBOLD
                                    } else {
                                        FontWeight::NORMAL
                                    })
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(format!("↳ {}", section.title)),
                            )
                            .child(
                                div()
                                    .flex_none()
                                    .text_xs()
                                    .text_color(cx.theme().muted_foreground)
                                    .child(section.pin_count.to_string()),
                            ),
                    )
            }
            BoardsListEntry::InfoRow {
                message,
                indent_level,
                ..
            } => {
                let left_pad = 8.0 + f32::from(indent_level) * 14.0;
                ListItem::new(("board-list-info", ix.row))
                    .pl(px(left_pad))
                    .pr_2()
                    .py_1()
                    .disabled(true)
                    .child(
                        div()
                            .text_xs()
                            .text_color(cx.theme().muted_foreground)
                            .child(message),
                    )
            }
        };

        Some(row)
    }

    fn render_empty(
        &mut self,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> impl IntoElement {
        div()
            .v_flex()
            .size_full()
            .items_center()
            .justify_center()
            .p_3()
            .text_xs()
            .text_color(cx.theme().muted_foreground)
            .child(match self.mode {
                BoardsSidebarTab::MyBoards => {
                    if self.my_boards.is_empty() {
                        "Нет досок"
                    } else {
                        "Доски не найдены"
                    }
                }
                BoardsSidebarTab::Following => {
                    if self.followed_users.is_empty() && self.followed_boards.is_empty() {
                        "Нет подписок"
                    } else {
                        "Подписки не найдены"
                    }
                }
            })
    }

    fn set_selected_index(
        &mut self,
        ix: Option<IndexPath>,
        _window: &mut Window,
        _cx: &mut Context<ListState<Self>>,
    ) {
        self.selected_index = ix;
    }

    fn confirm(
        &mut self,
        _secondary: bool,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) {
        cx.notify();
    }
}
