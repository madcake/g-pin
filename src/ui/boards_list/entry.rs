use crate::models::{Board, BoardSection, BoardSelectionTarget, FollowedUser};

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
