use crate::models::Board;
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::component::*;
use gpui_kit::*;

pub struct BoardsListDelegate {
    all_boards: Vec<Board>,
    filtered_indices: Vec<usize>,
    selected_index: Option<IndexPath>,
}

impl BoardsListDelegate {
    pub fn new(boards: Vec<Board>) -> Self {
        let filtered_indices = (0..boards.len()).collect();
        let selected_index = if boards.is_empty() {
            None
        } else {
            Some(IndexPath::default())
        };
        Self {
            all_boards: boards,
            filtered_indices,
            selected_index,
        }
    }

    pub fn set_boards(&mut self, boards: Vec<Board>, query: &str) {
        self.all_boards = boards;
        self.apply_filter(query);
        self.selected_index = if self.filtered_indices.is_empty() {
            None
        } else {
            Some(IndexPath::default())
        };
    }

    pub fn apply_filter(&mut self, query: &str) {
        let needle = query.trim().to_lowercase();
        if needle.is_empty() {
            self.filtered_indices = (0..self.all_boards.len()).collect();
        } else {
            self.filtered_indices = self
                .all_boards
                .iter()
                .enumerate()
                .filter(|(_, b)| b.name.to_lowercase().contains(&needle))
                .map(|(idx, _)| idx)
                .collect();
        }
    }

    pub fn board_at(&self, ix: IndexPath) -> Option<&Board> {
        let orig_idx = *self.filtered_indices.get(ix.row)?;
        self.all_boards.get(orig_idx)
    }

    pub fn index_of_board(&self, board_id: &str) -> Option<IndexPath> {
        self.filtered_indices.iter().position(|&orig_idx| {
            self.all_boards
                .get(orig_idx)
                .is_some_and(|b| b.id == board_id)
        }).map(|row| IndexPath::default().row(row))
    }

    pub fn filtered_len(&self) -> usize {
        self.filtered_indices.len()
    }
}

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
        self.filtered_indices.len()
    }

    fn item_accessibility_label(&self, ix: IndexPath, _cx: &App) -> Option<SharedString> {
        let board = self.board_at(ix)?;
        Some(format!("{} ({})", board.name, board.pin_count).into())
    }

    fn render_item(
        &mut self,
        ix: IndexPath,
        _window: &mut Window,
        cx: &mut Context<ListState<Self>>,
    ) -> Option<Self::Item> {
        let board = self.board_at(ix)?;
        let is_selected = self.selected_index.is_some_and(|s| s.eq_row(ix));

        Some(
            ListItem::new(("board-list-item", ix.row))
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
                                .child(board.name.clone()),
                        )
                        .child(
                            div()
                                .flex_none()
                                .text_xs()
                                .text_color(cx.theme().muted_foreground)
                                .child(board.pin_count.to_string()),
                        ),
                ),
        )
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
            .child(if self.all_boards.is_empty() {
                "Нет досок"
            } else {
                "Доски не найдены"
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

    fn confirm(&mut self, _secondary: bool, _window: &mut Window, cx: &mut Context<ListState<Self>>) {
        cx.notify();
    }
}
