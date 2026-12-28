use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{Entity, ScrollHandle};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::PathBuf;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Board {
    pub id: String,
    pub name: String,
    pub pin_count: usize,
    #[serde(default)]
    pub section_count: usize,
    #[serde(default)]
    pub owner_username: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BoardSection {
    pub id: String,
    pub board_id: String,
    pub title: String,
    pub pin_count: usize,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct FollowedUser {
    pub id: String,
    pub username: String,
    pub full_name: String,
    pub pin_count: usize,
    pub board_count: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardsSidebarTab {
    MyBoards,
    Following,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum BoardSelectionTarget {
    Board(Board),
    Section {
        board: Board,
        section: BoardSection,
    },
}

impl BoardSelectionTarget {
    pub fn board(&self) -> &Board {
        match self {
            Self::Board(board) => board,
            Self::Section { board, .. } => board,
        }
    }

    pub fn section(&self) -> Option<&BoardSection> {
        match self {
            Self::Board(_) => None,
            Self::Section { section, .. } => Some(section),
        }
    }

    pub fn cache_key(&self) -> String {
        match self {
            Self::Board(board) => board.id.clone(),
            Self::Section { section, .. } => format!("section_{}", section.id),
        }
    }

    pub fn display_name(&self) -> String {
        match self {
            Self::Board(board) => board.name.clone(),
            Self::Section { board, section } => format!("{} / {}", board.name, section.title),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PinData {
    pub id: String,
    pub title: String,
    pub description: String,
    pub author: String,
    #[serde(default)]
    pub author_username: Option<String>,
    pub board: String,
    pub link: String,
    pub pin_url: String,
    pub preview_url: String,
    pub orig_url: String,
    #[serde(default)]
    pub orig_size: Option<(u32, u32)>,
    pub repin_count: u64,
}

impl PinData {
    pub fn display_title(&self, include_description: bool) -> String {
        if !self.title.trim().is_empty() {
            return self.title.trim().to_string();
        }
        if include_description && !self.description.trim().is_empty() {
            return self.description.trim().to_string();
        }
        if !self.board.trim().is_empty() && self.board != "—" {
            return self.board.trim().to_string();
        }
        if !self.author.trim().is_empty() && self.author != "Неизвестен" {
            return self.author.trim().to_string();
        }
        format!("Пин {}", self.id)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum FeedType {
    BoardPins,
    SectionPins,
    Homefeed,
    Recommendations,
    Search,
}

impl FeedType {
    pub fn as_str(&self) -> &'static str {
        match self {
            FeedType::BoardPins => "pins",
            FeedType::SectionPins => "section_pins",
            FeedType::Homefeed => "homefeed",
            FeedType::Recommendations => "recs",
            FeedType::Search => "search",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum AppThemePreference {
    #[default]
    System,
    Light,
    Dark,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PinRecsSource {
    RelatedPinFeed,
    RelatedModules,
    SearchFallback(String),
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SavedTabState {
    pub pin: PinData,
    #[serde(default)]
    pub is_preview: bool,
    #[serde(default)]
    pub is_board_pin: bool,
    #[serde(default)]
    pub is_locked: bool,
    #[serde(default = "default_saved_zoom")]
    pub zoom: f32,
    #[serde(default)]
    pub pan_x: f32,
    #[serde(default)]
    pub pan_y: f32,
}

fn default_saved_zoom() -> f32 {
    1.0
}

#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct SavedAppState {
    #[serde(default)]
    pub selected_board_id: Option<String>,
    #[serde(default)]
    pub selected_section_id: Option<String>,
    #[serde(default)]
    pub selected_feed_type: Option<FeedType>,
    #[serde(default)]
    pub active_search_query: Option<String>,
    #[serde(default)]
    pub open_pins: Vec<PinData>,
    #[serde(default)]
    pub open_tabs: Vec<SavedTabState>,
    #[serde(default)]
    pub active_pin_id: Option<String>,
    #[serde(default)]
    pub active_tab_idx: Option<usize>,
    #[serde(default)]
    pub last_save_dir: Option<PathBuf>,
    #[serde(default)]
    pub default_save_dir: Option<PathBuf>,
    #[serde(default)]
    pub search_history: Vec<String>,
    #[serde(default)]
    pub theme_preference: AppThemePreference,
    #[serde(default)]
    pub feed_scroll_positions: BTreeMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClosedTabEntry {
    pub pin: PinData,
    pub is_board_pin: bool,
    pub is_locked: bool,
    pub original_index: usize,
    pub zoom: f32,
    pub pan_x: f32,
    pub pan_y: f32,
}

#[derive(Clone, Debug)]
pub struct RecPinEntry {
    pub pin: PinData,
    pub preview_path: Option<PathBuf>,
    pub image_dims: Option<(u32, u32)>,
}

impl RecPinEntry {
    pub fn from_pin(pin: PinData, preview_path: Option<PathBuf>) -> Self {
        let image_dims = preview_path
            .as_ref()
            .and_then(|p| image::image_dimensions(p).ok());
        Self {
            pin,
            preview_path,
            image_dims,
        }
    }
}

#[derive(Clone, Debug)]
pub struct OpenPinTab {
    pub pin: PinData,
    pub is_preview: bool,
    pub is_board_pin: bool,
    pub is_locked: bool,
    pub preview_path: Option<PathBuf>,
    pub orig_path: Option<PathBuf>,
    pub image_size: Option<(u32, u32)>,
    pub orig_image_size: Option<(u32, u32)>,
    pub is_loading_orig: bool,
    pub zoom: f32,
    pub target_zoom: f32,
    pub pan_x: f32,
    pub target_pan_x: f32,
    pub pan_y: f32,
    pub target_pan_y: f32,
    pub zoom_anim_last_tick_ms: Option<u64>,
    pub drag_anchor: Option<(f32, f32)>,
    pub recommendations: Vec<RecPinEntry>,
    pub recs_grid_state: Entity<GridLayoutState>,
    pub recs_scroll_handle: ScrollHandle,
    pub rec_bookmark: Option<String>,
    pub rec_source: PinRecsSource,
    pub is_loading_recs: bool,
    pub recs_error: Option<String>,
}

