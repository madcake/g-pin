use crate::models::{Board, BoardSection, BoardSelectionTarget, BoardsSidebarTab, FollowedUser};
use gpui_kit::component::list::{ListDelegate, ListItem, ListState};
use gpui_kit::component::*;
use gpui_kit::*;
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BoardsListEntry {
    FollowedUser {
        user: FollowedUser,
        expanded: bool,
        is_loading: bool,
        board_count_loaded: Option<usize>,
    },
    Board {
        board: Board,
        indent_level: u8,
        expanded: bool,
        is_loading_sections: bool,
        has_sections: bool,
    },
    Section {
        board: Board,
        section: BoardSection,
        indent_level: u8,
    },
    InfoRow {
        key: String,
        message: String,
        indent_level: u8,
    },
}

impl BoardsListEntry {
    pub fn selection_key(&self) -> String {
        match self {
            Self::FollowedUser { user, .. } => format!("user:{}", user.username),
            Self::Board { board, .. } => format!("board:{}", board.id),
            Self::Section { section, .. } => format!("section:{}", section.id),
            Self::InfoRow { key, .. } => format!("info:{key}"),
        }
    }

    pub fn matches_query(&self, needle: &str) -> bool {
        if needle.is_empty() {
            return true;
        }
        match self {
            Self::FollowedUser { user, .. } => {
                user.full_name.to_lowercase().contains(needle)
                    || user.username.to_lowercase().contains(needle)
            }
            Self::Board { board, .. } => {
                board.name.to_lowercase().contains(needle)
                    || board
                        .owner_username
                        .as_deref()
                        .is_some_and(|u| u.to_lowercase().contains(needle))
            }
            Self::Section { board, section, .. } => {
                section.title.to_lowercase().contains(needle)
                    || board.name.to_lowercase().contains(needle)
            }
            Self::InfoRow { message, .. } => message.to_lowercase().contains(needle),
        }
    }

    pub fn as_selection_target(&self) -> Option<BoardSelectionTarget> {
        match self {
            Self::Board { board, .. } => Some(BoardSelectionTarget::Board(board.clone())),
            Self::Section { board, section, .. } => Some(BoardSelectionTarget::Section {
                board: board.clone(),
                section: section.clone(),
            }),
            Self::FollowedUser { .. } | Self::InfoRow { .. } => None,
        }
    }
}

pub struct BoardsListDelegate {
    mode: BoardsSidebarTab,
    my_boards: Vec<Board>,
    followed_users: Vec<FollowedUser>,
    followed_boards: Vec<Board>,
    user_boards: HashMap<String, Vec<Board>>,
    board_sections: HashMap<String, Vec<BoardSection>>,
    expanded_users: HashSet<String>,
    expanded_boards: HashSet<String>,
    loading_users: HashSet<String>,
    loading_sections: HashSet<String>,
    selected_target_key: Option<String>,
    visible_entries: Vec<BoardsListEntry>,
    selected_index: Option<IndexPath>,
    last_query: String,
}

impl BoardsListDelegate {
    pub fn new(boards: Vec<Board>) -> Self {
        let mut delegate = Self {
            mode: BoardsSidebarTab::MyBoards,
            my_boards: boards,
            followed_users: Vec::new(),
            followed_boards: Vec::new(),
            user_boards: HashMap::new(),
            board_sections: HashMap::new(),
            expanded_users: HashSet::new(),
            expanded_boards: HashSet::new(),
            loading_users: HashSet::new(),
            loading_sections: HashSet::new(),
            selected_target_key: None,
            visible_entries: Vec::new(),
            selected_index: None,
            last_query: String::new(),
        };
        delegate.rebuild_entries("");
        if !delegate.visible_entries.is_empty() {
            delegate.selected_index = Some(IndexPath::default());
        }
        delegate
    }

    pub fn mode(&self) -> BoardsSidebarTab {
        self.mode
    }

    pub fn set_mode(&mut self, mode: BoardsSidebarTab, query: &str) {
        self.mode = mode;
        self.rebuild_entries(query);
    }

    pub fn set_boards(&mut self, boards: Vec<Board>, query: &str) {
        self.my_boards = boards;
        self.rebuild_entries(query);
        if self.selected_index.is_none() && !self.visible_entries.is_empty() {
            self.selected_index = Some(IndexPath::default());
        }
    }

    pub fn set_following(&mut self, users: Vec<FollowedUser>, boards: Vec<Board>, query: &str) {
        self.followed_users = users;
        self.followed_boards = boards;
        self.rebuild_entries(query);
    }

    pub fn set_user_boards(&mut self, username: &str, boards: Vec<Board>, query: &str) {
        self.loading_users.remove(username);
        self.user_boards.insert(username.to_string(), boards);
        self.rebuild_entries(query);
    }

    pub fn set_user_boards_loading(&mut self, username: &str, loading: bool, query: &str) {
        if loading {
            self.loading_users.insert(username.to_string());
        } else {
            self.loading_users.remove(username);
        }
        self.rebuild_entries(query);
    }

    pub fn set_board_sections(&mut self, board_id: &str, sections: Vec<BoardSection>, query: &str) {
        self.loading_sections.remove(board_id);
        self.board_sections.insert(board_id.to_string(), sections);
        self.rebuild_entries(query);
    }

    pub fn set_board_sections_loading(&mut self, board_id: &str, loading: bool, query: &str) {
        if loading {
            self.loading_sections.insert(board_id.to_string());
        } else {
            self.loading_sections.remove(board_id);
        }
        self.rebuild_entries(query);
    }

    pub fn is_user_expanded(&self, username: &str) -> bool {
        self.expanded_users.contains(username)
    }

    pub fn set_user_expanded(&mut self, username: &str, expanded: bool, query: &str) {
        if expanded {
            self.expanded_users.insert(username.to_string());
        } else {
            self.expanded_users.remove(username);
        }
        self.rebuild_entries(query);
    }

    pub fn toggle_user_expanded(&mut self, username: &str, query: &str) -> bool {
        let next = !self.expanded_users.contains(username);
        self.set_user_expanded(username, next, query);
        next
    }

    pub fn is_board_expanded(&self, board_id: &str) -> bool {
        self.expanded_boards.contains(board_id)
    }

    pub fn set_board_expanded(&mut self, board_id: &str, expanded: bool, query: &str) {
        if expanded {
            self.expanded_boards.insert(board_id.to_string());
        } else {
            self.expanded_boards.remove(board_id);
        }
        self.rebuild_entries(query);
    }

    pub fn toggle_board_expanded(&mut self, board_id: &str, query: &str) -> bool {
        let next = !self.expanded_boards.contains(board_id);
        self.set_board_expanded(board_id, next, query);
        next
    }

    pub fn has_loaded_user_boards(&self, username: &str) -> bool {
        self.user_boards.contains_key(username)
    }

    pub fn has_loaded_board_sections(&self, board_id: &str) -> bool {
        self.board_sections.contains_key(board_id)
    }

    pub fn find_board(&self, board_id: &str) -> Option<&Board> {
        self.my_boards
            .iter()
            .chain(self.followed_boards.iter())
            .chain(self.user_boards.values().flat_map(|v| v.iter()))
            .find(|b| b.id == board_id)
    }

    pub fn find_section(&self, board_id: &str, section_id: &str) -> Option<&BoardSection> {
        self.board_sections
            .get(board_id)
            .and_then(|sections| sections.iter().find(|s| s.id == section_id))
    }

    pub fn set_active_target_key(&mut self, key: Option<String>) {
        self.selected_target_key = key;
        self.sync_selected_index();
    }

    pub fn apply_filter(&mut self, query: &str) {
        self.rebuild_entries(query);
    }

    pub fn entry_at(&self, ix: IndexPath) -> Option<&BoardsListEntry> {
        self.visible_entries.get(ix.row)
    }

    pub fn board_at(&self, ix: IndexPath) -> Option<&Board> {
        match self.entry_at(ix)? {
            BoardsListEntry::Board { board, .. } => Some(board),
            _ => None,
        }
    }

    pub fn index_of_board(&self, board_id: &str) -> Option<IndexPath> {
        let key = format!("board:{board_id}");
        self.visible_entries
            .iter()
            .position(|entry| entry.selection_key() == key)
            .map(|row| IndexPath::default().row(row))
    }

    pub fn index_of_section(&self, section_id: &str) -> Option<IndexPath> {
        let key = format!("section:{section_id}");
        self.visible_entries
            .iter()
            .position(|entry| entry.selection_key() == key)
            .map(|row| IndexPath::default().row(row))
    }

    pub fn filtered_len(&self) -> usize {
        self.visible_entries.len()
    }

    pub fn last_query(&self) -> &str {
        &self.last_query
    }

    fn sync_selected_index(&mut self) {
        if let Some(target_key) = self.selected_target_key.as_deref() {
            self.selected_index = self
                .visible_entries
                .iter()
                .position(|entry| entry.selection_key() == target_key)
                .map(|row| IndexPath::default().row(row));
        }
    }

    fn push_board_with_sections(
        &self,
        out: &mut Vec<BoardsListEntry>,
        board: &Board,
        indent_level: u8,
        needle: &str,
    ) {
        let sections = self.board_sections.get(&board.id);
        let has_sections = board.section_count > 0 || sections.is_some_and(|s| !s.is_empty());
        let is_loading_sections = self.loading_sections.contains(&board.id);
        let expanded = self.expanded_boards.contains(&board.id);

        if needle.is_empty() {
            out.push(BoardsListEntry::Board {
                board: board.clone(),
                indent_level,
                expanded,
                is_loading_sections,
                has_sections,
            });
            if expanded {
                if is_loading_sections {
                    out.push(BoardsListEntry::InfoRow {
                        key: format!("loading-sections:{}", board.id),
                        message: "Загрузка поддосок...".to_string(),
                        indent_level: indent_level + 1,
                    });
                } else if let Some(sections) = sections {
                    if sections.is_empty() {
                        out.push(BoardsListEntry::InfoRow {
                            key: format!("empty-sections:{}", board.id),
                            message: "Нет поддосок".to_string(),
                            indent_level: indent_level + 1,
                        });
                    } else {
                        for section in sections {
                            out.push(BoardsListEntry::Section {
                                board: board.clone(),
                                section: section.clone(),
                                indent_level: indent_level + 1,
                            });
                        }
                    }
                }
            }
            return;
        }

        let matching_sections: Vec<&BoardSection> = sections
            .map(|list| {
                list.iter()
                    .filter(|s| s.title.to_lowercase().contains(needle))
                    .collect()
            })
            .unwrap_or_default();
        let board_matches = board.name.to_lowercase().contains(needle)
            || board
                .owner_username
                .as_deref()
                .is_some_and(|u| u.to_lowercase().contains(needle));

        if board_matches || !matching_sections.is_empty() {
            out.push(BoardsListEntry::Board {
                board: board.clone(),
                indent_level,
                expanded: expanded || !matching_sections.is_empty(),
                is_loading_sections,
                has_sections,
            });
            let sections_to_show = if !matching_sections.is_empty() {
                matching_sections
            } else if expanded {
                sections.map(|list| list.iter().collect()).unwrap_or_default()
            } else {
                Vec::new()
            };
            for section in sections_to_show {
                out.push(BoardsListEntry::Section {
                    board: board.clone(),
                    section: section.clone(),
                    indent_level: indent_level + 1,
                });
            }
        }
    }

    fn rebuild_entries(&mut self, query: &str) {
        self.last_query = query.to_string();
        let needle = query.trim().to_lowercase();
        let mut entries = Vec::new();

        match self.mode {
            BoardsSidebarTab::MyBoards => {
                for board in &self.my_boards {
                    self.push_board_with_sections(&mut entries, board, 0, &needle);
                }
            }
            BoardsSidebarTab::Following => {
                for user in &self.followed_users {
                    let expanded = self.expanded_users.contains(&user.username);
                    let is_loading = self.loading_users.contains(&user.username);
                    let boards = self.user_boards.get(&user.username);
                    let user_matches = needle.is_empty()
                        || user.full_name.to_lowercase().contains(&needle)
                        || user.username.to_lowercase().contains(&needle);

                    let mut matching_boards = Vec::new();
                    if let Some(boards) = boards {
                        for board in boards {
                            self.push_board_with_sections(&mut matching_boards, board, 1, &needle);
                        }
                    }

                    if user_matches || !matching_boards.is_empty() {
                        entries.push(BoardsListEntry::FollowedUser {
                            user: user.clone(),
                            expanded: expanded || (!needle.is_empty() && !matching_boards.is_empty()),
                            is_loading,
                            board_count_loaded: boards.map(Vec::len),
                        });
                        if expanded || (!needle.is_empty() && !matching_boards.is_empty()) {
                            if is_loading {
                                entries.push(BoardsListEntry::InfoRow {
                                    key: format!("loading-user:{}", user.username),
                                    message: "Загрузка досок...".to_string(),
                                    indent_level: 1,
                                });
                            } else if let Some(boards) = boards {
                                if boards.is_empty() {
                                    entries.push(BoardsListEntry::InfoRow {
                                        key: format!("empty-user:{}", user.username),
                                        message: "Нет доступных досок".to_string(),
                                        indent_level: 1,
                                    });
                                } else if !needle.is_empty() {
                                    entries.extend(matching_boards);
                                } else {
                                    for board in boards {
                                        self.push_board_with_sections(&mut entries, board, 1, "");
                                    }
                                }
                            }
                        }
                    }
                }

                for board in &self.followed_boards {
                    self.push_board_with_sections(&mut entries, board, 0, &needle);
                }
            }
        }

        self.visible_entries = entries;
        self.sync_selected_index();
        if self.selected_target_key.is_none()
            && self
                .selected_index
                .is_some_and(|ix| ix.row >= self.visible_entries.len())
        {
            self.selected_index = None;
        }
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
        self.visible_entries.len()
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
                                            .child(format!("{} (@{})", user.full_name, user.username)),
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
                        .filter(|owner| self.mode == BoardsSidebarTab::Following && !owner.is_empty())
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
