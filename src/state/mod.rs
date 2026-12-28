pub mod auth;
pub mod feed;
pub mod mutations;
pub mod tabs;

use crate::api::PinterestClient;
use crate::cache::AppCache;
use crate::models::{
    AppThemePreference, Board, BoardSection, BoardSelectionTarget, BoardsSidebarTab, ClosedTabEntry,
    FeedType, FollowedUser, OpenPinTab, SavedAppState, SavedTabState,
};
use crate::ui::add_pin_modal::AddPinForm;
use crate::ui::boards_list::BoardsListDelegate;
use crate::ui::dock_panels::{
    DEFAULT_FEED_PANEL_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, build_workspace_dock_with_state,
    clamp_workspace_dock_state, enforce_workspace_dock_min_sizes, extract_restored_panel_widths,
    validate_workspace_dock_state,
};
use crate::ui::feed_delegate::{FeedItemEntry, FeedLayoutCache};
use gpui_kit::component::IndexPath;
use gpui_kit::component::dock::{DockArea, DockEvent, DockSkin};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::list::{ListEvent, ListState};
use gpui_kit::component::select::{SelectItem, SelectState};
use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::dialog::DialogId;
use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::*;
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;
use std::time::Duration;

actions!(
    pinterest_viewer,
    [
        MoveUp,
        MoveDown,
        CloseTab,
        CloseAllTabs,
        ReopenClosedTab,
        NextTab,
        PrevTab,
        SelectTab1,
        SelectTab2,
        SelectTab3,
        SelectTab4,
        SelectTab5,
        SelectTab6,
        SelectTab7,
        SelectTab8,
        SelectTabLast,
        ZoomIn,
        ZoomOut,
        ZoomReset,
        ZoomActualSize,
        SaveActivePin,
        FocusFeedSearch,
        FocusLocalFilter,
        FocusBoardsSearch,
        DeleteActivePin,
        OpenActivePinInBrowser,
        RefreshBoard,
        EscapePressed,
        Quit
    ]
);

pub fn pinterest_viewer_keybindings() -> Vec<KeyBinding> {
    vec![
        KeyBinding::new("cmd-q", Quit, None),
        KeyBinding::new("ctrl-q", Quit, None),
        KeyBinding::new("down", MoveDown, Some("PinterestViewer")),
        KeyBinding::new("up", MoveUp, Some("PinterestViewer")),
        KeyBinding::new("cmd-w", CloseTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-w", CloseTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-w", CloseAllTabs, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-w", CloseAllTabs, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-t", ReopenClosedTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-t", ReopenClosedTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-tab", NextTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-]", NextTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-}", NextTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-]", NextTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-}", NextTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-alt-right", NextTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-tab", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-[", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-{", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-[", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("ctrl-{", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-alt-left", PrevTab, Some("PinterestViewer")),
        KeyBinding::new("cmd-1", SelectTab1, Some("PinterestViewer")),
        KeyBinding::new("ctrl-1", SelectTab1, Some("PinterestViewer")),
        KeyBinding::new("cmd-2", SelectTab2, Some("PinterestViewer")),
        KeyBinding::new("ctrl-2", SelectTab2, Some("PinterestViewer")),
        KeyBinding::new("cmd-3", SelectTab3, Some("PinterestViewer")),
        KeyBinding::new("ctrl-3", SelectTab3, Some("PinterestViewer")),
        KeyBinding::new("cmd-4", SelectTab4, Some("PinterestViewer")),
        KeyBinding::new("ctrl-4", SelectTab4, Some("PinterestViewer")),
        KeyBinding::new("cmd-5", SelectTab5, Some("PinterestViewer")),
        KeyBinding::new("ctrl-5", SelectTab5, Some("PinterestViewer")),
        KeyBinding::new("cmd-6", SelectTab6, Some("PinterestViewer")),
        KeyBinding::new("ctrl-6", SelectTab6, Some("PinterestViewer")),
        KeyBinding::new("cmd-7", SelectTab7, Some("PinterestViewer")),
        KeyBinding::new("ctrl-7", SelectTab7, Some("PinterestViewer")),
        KeyBinding::new("cmd-8", SelectTab8, Some("PinterestViewer")),
        KeyBinding::new("ctrl-8", SelectTab8, Some("PinterestViewer")),
        KeyBinding::new("cmd-9", SelectTabLast, Some("PinterestViewer")),
        KeyBinding::new("ctrl-9", SelectTabLast, Some("PinterestViewer")),
        KeyBinding::new("cmd-=", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("cmd-+", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-=", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("ctrl-=", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("ctrl-+", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-=", ZoomIn, Some("PinterestViewer")),
        KeyBinding::new("cmd--", ZoomOut, Some("PinterestViewer")),
        KeyBinding::new("ctrl--", ZoomOut, Some("PinterestViewer")),
        KeyBinding::new("cmd-0", ZoomReset, Some("PinterestViewer")),
        KeyBinding::new("ctrl-0", ZoomReset, Some("PinterestViewer")),
        KeyBinding::new("cmd-alt-0", ZoomActualSize, Some("PinterestViewer")),
        KeyBinding::new("ctrl-alt-0", ZoomActualSize, Some("PinterestViewer")),
        KeyBinding::new("cmd-s", SaveActivePin, Some("PinterestViewer")),
        KeyBinding::new("ctrl-s", SaveActivePin, Some("PinterestViewer")),
        KeyBinding::new("cmd-f", FocusLocalFilter, Some("PinterestViewer")),
        KeyBinding::new("ctrl-f", FocusLocalFilter, Some("PinterestViewer")),
        KeyBinding::new("cmd-k", FocusFeedSearch, Some("PinterestViewer")),
        KeyBinding::new("ctrl-k", FocusFeedSearch, Some("PinterestViewer")),
        KeyBinding::new("cmd-shift-f", FocusBoardsSearch, Some("PinterestViewer")),
        KeyBinding::new("ctrl-shift-f", FocusBoardsSearch, Some("PinterestViewer")),
        KeyBinding::new("cmd-backspace", DeleteActivePin, Some("PinterestViewer")),
        KeyBinding::new("ctrl-backspace", DeleteActivePin, Some("PinterestViewer")),
        KeyBinding::new("delete", DeleteActivePin, Some("PinterestViewer")),
        KeyBinding::new("cmd-l", OpenActivePinInBrowser, Some("PinterestViewer")),
        KeyBinding::new("ctrl-l", OpenActivePinInBrowser, Some("PinterestViewer")),
        KeyBinding::new("cmd-r", RefreshBoard, Some("PinterestViewer")),
        KeyBinding::new("f5", RefreshBoard, Some("PinterestViewer")),
        KeyBinding::new("escape", EscapePressed, Some("PinterestViewer")),
    ]
}

pub fn context_stack_allows_viewer_fallback(context_stack: &[KeyContext]) -> bool {
    const BLOCKED_CONTEXTS: &[&str] = &[
        "PinterestViewer",
        "Dialog",
        "DialogContent",
        "Sheet",
        "PopupMenu",
        "ContextMenu",
        "DropdownMenu",
        "Popover",
        "PopoverContent",
        "Select",
        "Input",
        "List",
        "Combobox",
    ];
    !context_stack
        .iter()
        .any(|ctx| BLOCKED_CONTEXTS.iter().any(|name| ctx.contains(name)))
}

pub fn is_pinterest_viewer_action(action: &dyn Action) -> bool {
    let type_id = action.as_any().type_id();
    type_id == std::any::TypeId::of::<MoveUp>()
        || type_id == std::any::TypeId::of::<MoveDown>()
        || type_id == std::any::TypeId::of::<CloseTab>()
        || type_id == std::any::TypeId::of::<CloseAllTabs>()
        || type_id == std::any::TypeId::of::<ReopenClosedTab>()
        || type_id == std::any::TypeId::of::<NextTab>()
        || type_id == std::any::TypeId::of::<PrevTab>()
        || type_id == std::any::TypeId::of::<SelectTab1>()
        || type_id == std::any::TypeId::of::<SelectTab2>()
        || type_id == std::any::TypeId::of::<SelectTab3>()
        || type_id == std::any::TypeId::of::<SelectTab4>()
        || type_id == std::any::TypeId::of::<SelectTab5>()
        || type_id == std::any::TypeId::of::<SelectTab6>()
        || type_id == std::any::TypeId::of::<SelectTab7>()
        || type_id == std::any::TypeId::of::<SelectTab8>()
        || type_id == std::any::TypeId::of::<SelectTabLast>()
        || type_id == std::any::TypeId::of::<ZoomIn>()
        || type_id == std::any::TypeId::of::<ZoomOut>()
        || type_id == std::any::TypeId::of::<ZoomReset>()
        || type_id == std::any::TypeId::of::<ZoomActualSize>()
        || type_id == std::any::TypeId::of::<SaveActivePin>()
        || type_id == std::any::TypeId::of::<FocusFeedSearch>()
        || type_id == std::any::TypeId::of::<FocusLocalFilter>()
        || type_id == std::any::TypeId::of::<FocusBoardsSearch>()
        || type_id == std::any::TypeId::of::<DeleteActivePin>()
        || type_id == std::any::TypeId::of::<OpenActivePinInBrowser>()
        || type_id == std::any::TypeId::of::<RefreshBoard>()
        || type_id == std::any::TypeId::of::<EscapePressed>()
}


#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RepinFeedback {
    pub pin_id: String,
    pub is_error: bool,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DeletePinFeedback {
    pub pin_id: String,
    pub is_error: bool,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PendingFeedScrollRestore {
    pub feed_key: String,
    pub feed_generation: u64,
    pub target_offset_y: f32,
    pub applied_once: bool,
}

#[derive(Clone, Debug)]
pub struct BoardSelectItem {
    pub board: Board,
    pub label: SharedString,
}

impl SelectItem for BoardSelectItem {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.board.id
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SectionSelectItem {
    pub section_id: String,
    pub title: String,
    pub label: SharedString,
}

impl SectionSelectItem {
    pub fn none_option() -> Self {
        Self {
            section_id: String::new(),
            title: String::new(),
            label: "Всю доску (без поддоски)".into(),
        }
    }

    pub fn from_section(section: &BoardSection) -> Self {
        Self {
            section_id: section.id.clone(),
            title: section.title.clone(),
            label: format!("↳ {} ({})", section.title, section.pin_count).into(),
        }
    }
}

impl SelectItem for SectionSelectItem {
    type Value = String;

    fn title(&self) -> SharedString {
        self.label.clone()
    }

    fn value(&self) -> &Self::Value {
        &self.section_id
    }
}

pub struct PinterestApp {
    pub cache: AppCache,
    pub client: Option<PinterestClient>,
    pub rt: tokio::runtime::Handle,
    pub focus_handle: FocusHandle,
    _focus_lost_subscription: Subscription,
    _appearance_subscription: Subscription,
    _unfocused_shortcuts_subscription: Subscription,
    _app_quit_subscription: Subscription,

    // Колонка 1: Авторизация и список досок
    pub username_input: Entity<InputState>,
    pub cookie_input: Entity<InputState>,
    _username_input_subscription: Subscription,
    _cookie_input_subscription: Subscription,
    pub is_authenticated: bool,
    pub is_logging_in: bool,
    pub is_editing_auth: bool,
    pub is_webview_login_open: bool,
    pub show_manual_auth: bool,
    pub webview_auth_session: Option<crate::auth_webview::WebViewAuthSessionHandle>,
    pub auth_error: Option<String>,
    pub auth_generation: u64,
    pub boards: Vec<Board>,
    pub boards_sidebar_tab: BoardsSidebarTab,
    pub followed_users: Vec<FollowedUser>,
    pub followed_boards: Vec<Board>,
    pub is_loading_following: bool,
    pub following_loaded: bool,
    pub following_error: Option<String>,
    pub selected_board_id: Option<String>,
    pub selected_target: Option<BoardSelectionTarget>,
    pub boards_list: Entity<ListState<BoardsListDelegate>>,
    _boards_list_subscription: Subscription,

    // Разметка Dock (5 панелей)
    pub dock_area: Entity<DockArea>,
    pub _dock_skin: Rc<DockSkin>,
    _dock_subscription: Subscription,
    _dock_min_size_observer: Subscription,
    last_saved_dock_state: Option<gpui_kit::component::dock::DockAreaState>,

    // Статус-бар и лента пинов
    pub status_text: String,
    pub status_is_error: bool,
    pub preserve_status_on_feed_load: bool,
    pub feed_type: FeedType,
    pub board_feed_type: FeedType,
    pub search_input: Entity<InputState>,
    pub local_filter_input: Entity<InputState>,
    pub local_filter_query: String,
    pub active_search_query: Option<String>,
    pub search_history: Vec<String>,
    _search_input_subscription: Subscription,
    _local_filter_subscription: Subscription,
    pub feed_items: Vec<FeedItemEntry>,
    pub feed_items_version: u64,
    pub feed_error: Option<String>,
    pub feed_layout_cache: RefCell<FeedLayoutCache>,
    pub selected_feed_idx: Option<usize>,
    pub is_loading_feed: bool,
    pub feed_generation: u64,
    pub current_bookmark: Option<String>,
    pub cache_offset: usize,
    pub feed_cache_exhausted: bool,
    pub has_more: bool,
    pub feed_scroll_handle: VirtualListScrollHandle,
    pub feed_scroll_positions: BTreeMap<String, f32>,
    pub pending_feed_scroll_restore: Option<PendingFeedScrollRestore>,
    pub feed_scroll_persist_generation: u64,
    pub feed_last_observed_scroll: Rc<Cell<(f32, f32)>>,
    pub col2_width: f32,

    // Центральный редактор + нижняя панель деталей + правая панель рекомендаций
    pub editor_viewport_size: Option<(f32, f32)>,
    pub editor_viewport_bounds: Option<(f32, f32, f32, f32)>,
    pub editor_scale_factor: f32,
    pub space_pan_held: bool,
    pub zoom_redraw_token: Entity<u64>,
    pub zoom_persist_generation: u64,
    pub recs_panel_width: f32,
    pub repin_board_select: Entity<SelectState<Vec<BoardSelectItem>>>,
    pub repin_section_select: Entity<SelectState<Vec<SectionSelectItem>>>,
    pub repin_sections_board_id: Option<String>,
    pub repin_sections_loading_board_id: Option<String>,
    pub repinning_pin_id: Option<String>,
    pub repin_feedback: Option<RepinFeedback>,
    pub deleting_pin_id: Option<String>,
    pub delete_feedback: Option<DeletePinFeedback>,
    pub open_tabs: Vec<OpenPinTab>,
    pub active_tab_idx: Option<usize>,
    pub closed_tabs: Vec<ClosedTabEntry>,
    pub tab_bar_scroll: ScrollHandle,
    pub add_section_select: Entity<SelectState<Vec<SectionSelectItem>>>,
    pub cached_board_sections: std::collections::HashMap<String, Vec<BoardSection>>,
    pub persisted_selected_section_id: Option<String>,
    pub pending_restore_feed_type: Option<FeedType>,
    pub persist_state_dirty: bool,
    pub persist_state_in_flight: bool,
    pub persist_dock_dirty: bool,
    pub persist_dock_in_flight: bool,
    pub latest_dock_state_to_save: Option<gpui_kit::component::dock::DockAreaState>,
    _repin_board_select_subscription: Subscription,

    // Модальное окно добавления пина и окно настроек/кэша
    pub add_pin_dialog_id: Option<DialogId>,
    pub add_form: AddPinForm,
    pub settings_dialog_id: Option<DialogId>,

    // Сохранённые настройки и состояние
    pub last_save_dir: Option<PathBuf>,
    pub default_save_dir: Option<PathBuf>,
    pub theme_preference: AppThemePreference,
}

#[allow(clippy::too_many_arguments)]
pub fn build_saved_app_state_with_settings(
    selected_board_id: Option<String>,
    open_tabs: &[OpenPinTab],
    active_tab_idx: Option<usize>,
    last_save_dir: Option<PathBuf>,
    default_save_dir: Option<PathBuf>,
    search_history: Vec<String>,
    theme_preference: AppThemePreference,
) -> SavedAppState {
    build_saved_app_state_full(
        selected_board_id,
        open_tabs,
        active_tab_idx,
        last_save_dir,
        default_save_dir,
        search_history,
        theme_preference,
        BTreeMap::new(),
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_saved_app_state_full(
    selected_board_id: Option<String>,
    open_tabs: &[OpenPinTab],
    active_tab_idx: Option<usize>,
    last_save_dir: Option<PathBuf>,
    default_save_dir: Option<PathBuf>,
    search_history: Vec<String>,
    theme_preference: AppThemePreference,
    feed_scroll_positions: BTreeMap<String, f32>,
) -> SavedAppState {
    build_saved_app_state_complete(
        selected_board_id,
        None,
        None,
        None,
        open_tabs,
        active_tab_idx,
        last_save_dir,
        default_save_dir,
        search_history,
        theme_preference,
        feed_scroll_positions,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn build_saved_app_state_complete(
    selected_board_id: Option<String>,
    selected_section_id: Option<String>,
    selected_feed_type: Option<FeedType>,
    active_search_query: Option<String>,
    open_tabs: &[OpenPinTab],
    active_tab_idx: Option<usize>,
    last_save_dir: Option<PathBuf>,
    default_save_dir: Option<PathBuf>,
    search_history: Vec<String>,
    theme_preference: AppThemePreference,
    feed_scroll_positions: BTreeMap<String, f32>,
) -> SavedAppState {
    let mut state = build_saved_app_state(selected_board_id, open_tabs, active_tab_idx, last_save_dir);
    state.selected_section_id = selected_section_id;
    state.selected_feed_type = selected_feed_type;
    state.active_search_query = active_search_query;
    state.default_save_dir = default_save_dir;
    state.search_history = search_history;
    state.theme_preference = theme_preference;
    state.feed_scroll_positions = feed_scroll_positions;
    state
}

pub fn build_saved_app_state_with_history(
    selected_board_id: Option<String>,
    open_tabs: &[OpenPinTab],
    active_tab_idx: Option<usize>,
    last_save_dir: Option<PathBuf>,
    search_history: Vec<String>,
) -> SavedAppState {
    let mut state = build_saved_app_state(selected_board_id, open_tabs, active_tab_idx, last_save_dir);
    state.search_history = search_history;
    state
}

pub fn build_saved_app_state(
    selected_board_id: Option<String>,
    open_tabs: &[OpenPinTab],
    active_tab_idx: Option<usize>,
    last_save_dir: Option<PathBuf>,
) -> SavedAppState {
    let open_pins = open_tabs.iter().map(|t| t.pin.clone()).collect();
    let saved_tabs = open_tabs
        .iter()
        .map(|t| SavedTabState {
            pin: t.pin.clone(),
            is_preview: t.is_preview,
            is_board_pin: t.is_board_pin,
            is_locked: t.is_locked,
            zoom: t.target_zoom,
            pan_x: t.target_pan_x,
            pan_y: t.target_pan_y,
        })
        .collect();
    let active_pin_id = active_tab_idx
        .and_then(|idx| open_tabs.get(idx))
        .map(|t| t.pin.id.clone());
    SavedAppState {
        selected_board_id,
        selected_section_id: None,
        selected_feed_type: None,
        active_search_query: None,
        open_pins,
        open_tabs: saved_tabs,
        active_pin_id,
        active_tab_idx,
        last_save_dir,
        default_save_dir: None,
        search_history: Vec::new(),
        theme_preference: AppThemePreference::System,
        feed_scroll_positions: BTreeMap::new(),
    }
}

pub fn resolve_selected_board_id(
    boards: &[Board],
    preferred_board_id: Option<&str>,
) -> Option<String> {
    if let Some(preferred) = preferred_board_id {
        if boards.iter().any(|b| b.id == preferred) {
            return Some(preferred.to_string());
        }
    }
    boards.first().map(|b| b.id.clone())
}

impl PinterestApp {
    pub fn new(rt: tokio::runtime::Handle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let cache = AppCache::new();
        let username_input = cx.new(|cx| {
            InputState::new(window, cx).placeholder("@username (необязательно)")
        });
        let cookie_input = cx.new(|cx| {
            InputState::new(window, cx)
                .placeholder("Cookie, cURL или JSON (Enter — вход)")
                .masked(true)
        });
        let username_input_subscription =
            cx.subscribe_in(&username_input, window, |this, _input, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.login(window, cx);
                }
            });
        let cookie_input_subscription =
            cx.subscribe_in(&cookie_input, window, |this, _input, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.login(window, cx);
                }
            });
        let search_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Поиск в Pinterest (⌘K)"));
        let search_input_subscription =
            cx.subscribe_in(&search_input, window, |this, _input, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit_global_search(window, cx);
                }
            });
        let local_filter_input =
            cx.new(|cx| InputState::new(window, cx).placeholder("Фильтр в текущей ленте (⌘F)..."));
        let local_filter_subscription =
            cx.subscribe_in(&local_filter_input, window, |this, input, event, _window, cx| {
                if matches!(event, InputEvent::Change) {
                    let query = input.read(cx).value().to_string();
                    this.set_local_filter_query(query, cx);
                }
            });
        let repin_board_select =
            cx.new(|cx| SelectState::new(Vec::new(), None, window, cx).searchable(true));
        let repin_board_select_subscription = cx.subscribe_in(
            &repin_board_select,
            window,
            |this, _, event: &gpui_kit::component::select::SelectEvent<Vec<BoardSelectItem>>, window, cx| {
                if let gpui_kit::component::select::SelectEvent::Confirm(Some(board_id)) = event {
                    this.on_repin_board_selected(board_id.clone(), window, cx);
                }
            },
        );
        let repin_section_select = cx.new(|cx| {
            SelectState::new(
                vec![SectionSelectItem::none_option()],
                Some(IndexPath::default()),
                window,
                cx,
            )
            .searchable(true)
        });
        let add_section_select = cx.new(|cx| {
            SelectState::new(
                vec![SectionSelectItem::none_option()],
                Some(IndexPath::default()),
                window,
                cx,
            )
            .searchable(true)
        });
        let boards_list = cx.new(|cx| {
            ListState::new(BoardsListDelegate::new(Vec::new()), window, cx).searchable(true)
        });
        let boards_list_subscription = cx.subscribe(&boards_list, |_this, list, event, cx| {
            let selected_ix = match event {
                ListEvent::Select(ix) | ListEvent::Confirm(ix) => Some(*ix),
                ListEvent::Cancel => None,
            };
            let Some(ix) = selected_ix else { return };
            let Some(entry) = list.read(cx).delegate().entry_at(ix).cloned() else {
                return;
            };
            cx.spawn(async move |this, cx| {
                let _ = this.update(cx, |app, cx| {
                    app.activate_boards_list_entry(entry, cx);
                });
            })
            .detach();
        });
        let add_form = AddPinForm::new(window, cx);
        let saved = cache.load_session();
        let has_saved = saved.is_some();
        let persisted = cache.load_app_state();
        let saved_dock = cache.load_dock_state().map(|mut state| {
            clamp_workspace_dock_state(&mut state);
            state
        });
        let (restored_feed_w, restored_recs_w) = saved_dock
            .as_ref()
            .filter(|state| validate_workspace_dock_state(state))
            .map(extract_restored_panel_widths)
            .unwrap_or((None, None));
        let col2_width: f32 = restored_feed_w.unwrap_or(DEFAULT_FEED_PANEL_WIDTH);
        let recs_panel_width: f32 = restored_recs_w.unwrap_or(DEFAULT_RIGHT_DOCK_WIDTH);

        let zoom_redraw_token = cx.new(|_| 0u64);
        let (dock_area, dock_skin) = build_workspace_dock_with_state(
            cx.entity(),
            zoom_redraw_token.clone(),
            saved_dock.as_ref(),
            window,
            cx,
        );
        let dock_subscription =
            cx.subscribe_in(&dock_area, window, |this, dock_area, event, window, cx| {
                if matches!(event, DockEvent::LayoutChanged)
                    && !enforce_workspace_dock_min_sizes(dock_area, window, cx)
                {
                    this.save_dock_state(dock_area, cx);
                }
            });
        let dock_min_size_observer = cx.observe_in(&dock_area, window, |_this, dock_area, window, cx| {
            let _ = enforce_workspace_dock_min_sizes(&dock_area, window, cx);
        });

        let focus_handle = cx.focus_handle();
        let focus_lost_subscription = cx.on_focus_lost(window, |this, window, cx| {
            this.set_space_pan_held(false, cx);
            if window.has_active_dialog(cx) || window.has_active_sheet(cx) {
                return;
            }
            if !this.focus_handle.is_rendered(window) {
                return;
            }
            let target = window
                .focus_lost_restore_target(cx)
                .filter(|target| {
                    target.is_rendered(window) && this.focus_handle.contains(target, window)
                })
                .unwrap_or_else(|| this.focus_handle.clone());
            window.focus(&target, cx);
            window.defer(cx, |window, _| window.refresh());
        });
        let appearance_subscription = cx.observe_window_appearance(window, |this, window, cx| {
            if this.theme_preference == AppThemePreference::System {
                apply_theme_preference(AppThemePreference::System, window, cx);
            }
        });
        let weak_app_keys = cx.entity().downgrade();
        let window_handle = window.window_handle();
        let unfocused_shortcuts_subscription =
            App::observe_keystrokes(cx, move |event, window, cx| {
                if event.action.is_some()
                    || window.window_handle() != window_handle
                    || window.has_active_dialog(cx)
                    || window.has_active_sheet(cx)
                    || !context_stack_allows_viewer_fallback(&event.context_stack)
                {
                    return;
                }
                let Some(app_entity) = weak_app_keys.upgrade() else {
                    return;
                };
                let viewer_focus = app_entity.read(cx).focus_handle.clone();
                if !viewer_focus.is_rendered(window) || viewer_focus.contains_focused(window, cx) {
                    return;
                }
                let matched_action = {
                    let viewer_ctx = KeyContext::parse("PinterestViewer").ok();
                    let ctx_slice = viewer_ctx.as_slice();
                    let keymap = cx.key_bindings();
                    let (bindings, _) = keymap
                        .borrow()
                        .bindings_for_input(std::slice::from_ref(&event.keystroke), ctx_slice);
                    bindings
                        .into_iter()
                        .find(|b| is_pinterest_viewer_action(b.action()))
                        .map(|b| b.action().boxed_clone())
                };
                if let Some(action) = matched_action {
                    viewer_focus.dispatch_action(action.as_ref(), window, cx);
                    if !viewer_focus.contains_focused(window, cx) {
                        window.focus(&viewer_focus, cx);
                    }
                }
            });

        let weak_close = cx.entity().downgrade();
        window.on_window_should_close(cx, move |_, cx| {
            if let Some(app) = weak_close.upgrade() {
                app.update(cx, |state, _| {
                    state.flush_feed_scroll_state_and_persist();
                });
            }
            true
        });
        let app_quit_subscription = cx.on_app_quit(|this, _| {
            this.flush_feed_scroll_state_and_persist();
            std::future::ready(())
        });

        let mut app = Self {
            cache: cache.clone(),
            client: None,
            rt,
            focus_handle,
            _focus_lost_subscription: focus_lost_subscription,
            _appearance_subscription: appearance_subscription,
            _unfocused_shortcuts_subscription: unfocused_shortcuts_subscription,
            _app_quit_subscription: app_quit_subscription,
            dock_area,
            _dock_skin: dock_skin,
            _dock_subscription: dock_subscription,
            _dock_min_size_observer: dock_min_size_observer,
            last_saved_dock_state: saved_dock,
            username_input: username_input.clone(),
            cookie_input: cookie_input.clone(),
            _username_input_subscription: username_input_subscription,
            _cookie_input_subscription: cookie_input_subscription,
            is_authenticated: false,
            is_logging_in: false,
            is_editing_auth: !has_saved,
            is_webview_login_open: false,
            show_manual_auth: false,
            webview_auth_session: None,
            auth_error: None,
            auth_generation: 0,
            boards: Vec::new(),
            boards_sidebar_tab: BoardsSidebarTab::MyBoards,
            followed_users: Vec::new(),
            followed_boards: Vec::new(),
            is_loading_following: false,
            following_loaded: false,
            following_error: None,
            selected_board_id: persisted.selected_board_id,
            selected_target: None,
            boards_list,
            _boards_list_subscription: boards_list_subscription,
            status_text: "Войдите через Pinterest или вставьте Cookie / cURL".into(),
            status_is_error: false,
            preserve_status_on_feed_load: false,
            feed_type: persisted.selected_feed_type.unwrap_or(FeedType::BoardPins),
            board_feed_type: match persisted.selected_feed_type {
                Some(FeedType::Recommendations) => FeedType::Recommendations,
                _ => FeedType::BoardPins,
            },
            search_input: search_input.clone(),
            local_filter_input,
            local_filter_query: String::new(),
            active_search_query: persisted
                .active_search_query
                .as_deref()
                .map(str::trim)
                .filter(|q| !q.is_empty())
                .map(str::to_string),
            search_history: crate::state::feed::sanitize_search_history(persisted.search_history),
            _search_input_subscription: search_input_subscription,
            _local_filter_subscription: local_filter_subscription,
            feed_items: Vec::new(),
            feed_items_version: 0,
            feed_error: None,
            feed_layout_cache: RefCell::new(FeedLayoutCache::default()),
            selected_feed_idx: None,
            is_loading_feed: false,
            feed_generation: 0,
            current_bookmark: None,
            cache_offset: 0,
            feed_cache_exhausted: false,
            has_more: false,
            feed_scroll_handle: VirtualListScrollHandle::new(),
            feed_scroll_positions: crate::state::feed::sanitize_feed_scroll_positions(
                persisted.feed_scroll_positions,
            ),
            pending_feed_scroll_restore: None,
            feed_scroll_persist_generation: 0,
            feed_last_observed_scroll: Rc::new(Cell::new((0.0, 0.0))),
            col2_width,
            editor_viewport_size: None,
            editor_viewport_bounds: None,
            editor_scale_factor: window.scale_factor().max(1.0),
            space_pan_held: false,
            zoom_redraw_token,
            zoom_persist_generation: 0,
            recs_panel_width,
            repin_board_select,
            repin_section_select,
            repin_sections_board_id: None,
            repin_sections_loading_board_id: None,
            repinning_pin_id: None,
            repin_feedback: None,
            deleting_pin_id: None,
            delete_feedback: None,
            open_tabs: Vec::new(),
            active_tab_idx: None,
            closed_tabs: Vec::new(),
            tab_bar_scroll: ScrollHandle::new(),
            add_section_select,
            cached_board_sections: std::collections::HashMap::new(),
            persisted_selected_section_id: persisted
                .selected_section_id
                .as_deref()
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string),
            pending_restore_feed_type: persisted.selected_feed_type,
            persist_state_dirty: false,
            persist_state_in_flight: false,
            persist_dock_dirty: false,
            persist_dock_in_flight: false,
            latest_dock_state_to_save: None,
            _repin_board_select_subscription: repin_board_select_subscription,
            add_pin_dialog_id: None,
            add_form,
            settings_dialog_id: None,
            last_save_dir: AppCache::normalize_existing_dir(persisted.last_save_dir.as_deref()),
            default_save_dir: AppCache::normalize_existing_dir(
                persisted.default_save_dir.as_deref(),
            ),
            theme_preference: persisted.theme_preference,
        };

        apply_theme_preference(app.theme_preference, window, cx);
        if let Some(ref restored_query) = app.active_search_query {
            let q = restored_query.clone();
            search_input.update(cx, |input, cx| input.set_value(q, window, cx));
        }

        if !persisted.open_tabs.is_empty() || !persisted.open_pins.is_empty() {
            app.restore_open_tabs(
                persisted.open_tabs,
                persisted.open_pins,
                persisted.active_tab_idx,
                persisted.active_pin_id.as_deref(),
                cx,
            );
        }

        if let Some((user, cookie)) = saved {
            username_input.update(cx, |s, cx| s.set_value(user, window, cx));
            cookie_input.update(cx, |s, cx| s.set_value(cookie, window, cx));
            app.login(window, cx);
        }

        app
    }

    pub fn set_status(&mut self, text: impl Into<String>) {
        self.status_text = text.into();
        self.status_is_error = false;
        self.preserve_status_on_feed_load = false;
    }

    pub fn set_sticky_status(&mut self, text: impl Into<String>) {
        self.status_text = text.into();
        self.status_is_error = false;
        self.preserve_status_on_feed_load = true;
    }

    pub fn set_error_status(&mut self, text: impl Into<String>) {
        self.status_text = text.into();
        self.status_is_error = true;
        self.preserve_status_on_feed_load = false;
    }

    pub fn snapshot_saved_app_state(&self) -> SavedAppState {
        let selected_section_id = self
            .selected_section()
            .map(|s| s.id)
            .or_else(|| self.persisted_selected_section_id.clone());
        let selected_feed_type = Some(self.feed_type);
        let active_search_query = self
            .active_search_query
            .as_deref()
            .map(str::trim)
            .filter(|q| !q.is_empty())
            .map(str::to_string);

        build_saved_app_state_complete(
            self.selected_board_id.clone(),
            selected_section_id,
            selected_feed_type,
            active_search_query,
            &self.open_tabs,
            self.active_tab_idx,
            self.last_save_dir.clone(),
            self.default_save_dir.clone(),
            self.search_history.clone(),
            self.theme_preference,
            self.feed_scroll_positions.clone(),
        )
    }

    pub fn persist_state_sync(&mut self) {
        self.persist_state_dirty = false;
        let snapshot = self.snapshot_saved_app_state();
        let _ = self.cache.save_app_state(&snapshot);
    }

    pub fn persist_state_async(&mut self, cx: &mut Context<Self>) {
        if self.persist_state_in_flight {
            self.persist_state_dirty = true;
            return;
        }
        self.persist_state_dirty = false;
        self.persist_state_in_flight = true;
        let snapshot = self.snapshot_saved_app_state();
        let cache = self.cache.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let _ = rt
                .spawn(async move {
                    let _ = cache.save_app_state(&snapshot);
                })
                .await;
            let _ = this.update(cx, |state, cx| {
                state.persist_state_in_flight = false;
                if state.persist_state_dirty {
                    state.persist_state_async(cx);
                }
            });
        })
        .detach();
    }

    pub fn persist_state(&self) {
        let snapshot = self.snapshot_saved_app_state();
        let cache = self.cache.clone();
        self.rt.spawn(async move {
            let _ = cache.save_app_state(&snapshot);
        });
    }

    pub fn invalidate_cached_paths_in_memory(&mut self, board_bucket_cleared: bool, cx: &mut Context<Self>) {
        let mut feed_changed = false;
        for entry in &mut self.feed_items {
            if let Some(ref p) = entry.preview_path {
                let is_board_file = p.starts_with(&self.cache.board_images_dir);
                if (board_bucket_cleared || !is_board_file) && !p.is_file() {
                    entry.preview_path = None;
                    feed_changed = true;
                }
            }
        }
        if feed_changed {
            self.feed_items_version = self.feed_items_version.wrapping_add(1);
        }

        for tab in &mut self.open_tabs {
            if let Some(ref p) = tab.preview_path {
                let is_board_file = p.starts_with(&self.cache.board_images_dir);
                if (board_bucket_cleared || !is_board_file) && !p.is_file() {
                    tab.preview_path = None;
                }
            }
            if let Some(ref p) = tab.orig_path {
                let is_board_file = p.starts_with(&self.cache.board_images_dir);
                if (board_bucket_cleared || !is_board_file) && !p.is_file() {
                    tab.orig_path = None;
                }
            }
            let mut recs_changed = false;
            for rec in &mut tab.recommendations {
                if let Some(ref p) = rec.preview_path {
                    let is_board_file = p.starts_with(&self.cache.board_images_dir);
                    if (board_bucket_cleared || !is_board_file) && !p.is_file() {
                        rec.preview_path = None;
                        recs_changed = true;
                    }
                }
            }
            if recs_changed && !tab.recommendations.is_empty() {
                let areas = crate::ui::recs_grid::build_recs_grid_areas_for_panel_width(
                    &tab.recommendations,
                    self.recs_panel_width,
                );
                tab.recs_grid_state.update(cx, |grid, cx| {
                    grid.set_areas(areas, cx);
                });
            }
        }
    }

    pub fn set_theme_preference(
        &mut self,
        pref: AppThemePreference,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.theme_preference = pref;
        apply_theme_preference(pref, window, cx);
        self.persist_state();
        cx.notify();
    }

    pub fn open_settings_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(prev_id) = self.settings_dialog_id.take() {
            window.close_dialog_by_id(prev_id, cx);
        }
        let app_entity = cx.entity();
        let dialog_id =
            crate::ui::settings_modal::open_settings_dialog_window(&app_entity, window, cx);
        self.settings_dialog_id = Some(dialog_id);
        cx.notify();
    }

    pub fn close_settings_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(id) = self.settings_dialog_id.take() {
            window.close_dialog_by_id(id, cx);
        } else {
            window.close_dialog(cx);
        }
        cx.notify();
    }

    pub fn pick_default_save_dir(&mut self, cx: &mut Context<Self>) {
        let prompt_rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: Some("Выберите папку сохранения пинов по умолчанию".into()),
        });
        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(paths))) = prompt_rx.await else {
                return;
            };
            let Some(dir) = paths.into_iter().next() else {
                return;
            };
            if !dir.is_dir() {
                return;
            }
            let _ = this.update(cx, |state, cx| {
                state.default_save_dir = Some(dir);
                state.persist_state();
                state.set_status("Папка сохранения по умолчанию обновлена");
                cx.notify();
            });
        })
        .detach();
    }

    pub fn clear_default_save_dir(&mut self, cx: &mut Context<Self>) {
        self.default_save_dir = None;
        self.persist_state();
        self.set_status("Используется папка последнего сохранения / Downloads");
        cx.notify();
    }

    pub fn clear_general_cache_action(&mut self, cx: &mut Context<Self>) {
        let report = self.cache.clear_general_cache();
        self.invalidate_cached_paths_in_memory(false, cx);
        self.set_status(format!(
            "Временный кэш очищен: удалено {} файлов ({})",
            report.evicted_files,
            crate::cache::format_bytes_human(report.evicted_bytes)
        ));
        cx.notify();
    }

    pub fn clear_all_caches_action(&mut self, cx: &mut Context<Self>) {
        let report = self.cache.clear_all_caches();
        self.invalidate_cached_paths_in_memory(true, cx);
        self.set_status(format!(
            "Весь кэш очищен: удалено {} файлов ({})",
            report.evicted_files,
            crate::cache::format_bytes_human(report.evicted_bytes)
        ));
        cx.notify();
    }

    pub fn notify_editor_zoom_only(&mut self, cx: &mut Context<Self>) {
        self.zoom_redraw_token.update(cx, |seq, cx| {
            *seq = seq.wrapping_add(1);
            cx.notify();
        });
    }

    pub fn schedule_debounced_zoom_persist(&mut self, cx: &mut Context<Self>) {
        self.zoom_persist_generation = self.zoom_persist_generation.wrapping_add(1);
        let generation = self.zoom_persist_generation;
        cx.spawn(async move |this, cx| {
            cx.background_executor()
                .timer(Duration::from_millis(280))
                .await;
            let _ = this.update(cx, |state, _| {
                if state.zoom_persist_generation == generation {
                    state.persist_state();
                }
            });
        })
        .detach();
    }

    pub fn set_space_pan_held(&mut self, held: bool, cx: &mut Context<Self>) {
        if self.space_pan_held != held {
            self.space_pan_held = held;
            self.notify_editor_zoom_only(cx);
        }
    }

    pub fn save_dock_state(&mut self, dock_area: &Entity<DockArea>, cx: &mut Context<Self>) {
        let mut state = dock_area.read(cx).dump(cx);
        if validate_workspace_dock_state(&state) {
            clamp_workspace_dock_state(&mut state);
            if self.last_saved_dock_state.as_ref() == Some(&state) {
                return;
            }
            self.last_saved_dock_state = Some(state.clone());
            self.latest_dock_state_to_save = Some(state);
            self.flush_dock_state_async(cx);
        }
    }

    fn flush_dock_state_async(&mut self, cx: &mut Context<Self>) {
        if self.persist_dock_in_flight {
            self.persist_dock_dirty = true;
            return;
        }
        let Some(state) = self.latest_dock_state_to_save.clone() else {
            return;
        };
        self.persist_dock_dirty = false;
        self.persist_dock_in_flight = true;
        let cache = self.cache.clone();
        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let _ = rt
                .spawn(async move {
                    let _ = cache.save_dock_state(&state);
                })
                .await;
            let _ = this.update(cx, |app, cx| {
                app.persist_dock_in_flight = false;
                if app.persist_dock_dirty {
                    app.flush_dock_state_async(cx);
                }
            });
        })
        .detach();
    }

    pub fn flush_dock_state_sync(&mut self) {
        self.persist_dock_dirty = false;
        if let Some(ref state) = self.latest_dock_state_to_save {
            let _ = self.cache.save_dock_state(state);
        }
    }

    pub fn selected_board(&self) -> Option<Board> {
        if let Some(target) = &self.selected_target {
            return Some(target.board().clone());
        }
        let id = self.selected_board_id.as_ref()?;
        self.boards
            .iter()
            .chain(self.followed_boards.iter())
            .find(|b| &b.id == id)
            .cloned()
    }

    pub fn selected_own_board(&self) -> Option<Board> {
        let board = self.selected_board()?;
        self.boards.iter().any(|b| b.id == board.id).then_some(board)
    }

    pub fn selected_section(&self) -> Option<BoardSection> {
        self.selected_target
            .as_ref()
            .and_then(|t| t.section().cloned())
    }

    pub fn is_selected_board_owned(&self) -> bool {
        self.selected_own_board().is_some()
    }

    pub fn selected_repin_board(&self, cx: &App) -> Option<Board> {
        let selected_id = self.repin_board_select.read(cx).selected_value()?;
        self.boards.iter().find(|b| &b.id == selected_id).cloned()
    }

    pub fn selected_repin_section_id(&self, cx: &App) -> Option<String> {
        self.repin_section_select
            .read(cx)
            .selected_value()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
    }

    pub fn selected_add_pin_section_id(&self, cx: &App) -> Option<String> {
        self.add_section_select
            .read(cx)
            .selected_value()
            .map(|id| id.trim().to_string())
            .filter(|id| !id.is_empty())
    }

    pub fn sections_select_items_for_board(&self, board_id: &str) -> Vec<SectionSelectItem> {
        let mut items = vec![SectionSelectItem::none_option()];
        if let Some(sections) = self.cached_board_sections.get(board_id) {
            items.extend(sections.iter().map(SectionSelectItem::from_section));
        }
        items
    }

    pub fn refresh_section_selects_for_board(
        &mut self,
        board_id: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let items = self.sections_select_items_for_board(board_id);
        let default_ix = Some(IndexPath::default());

        if self.repin_sections_board_id.as_deref() == Some(board_id) {
            let prev_val = self.repin_section_select.read(cx).selected_value().cloned();
            self.repin_section_select.update(cx, |sel, cx| {
                sel.set_items(items.clone(), window, cx);
                if let Some(ref val) = prev_val {
                    if items.iter().any(|it| it.section_id == *val) {
                        sel.set_selected_value(val, window, cx);
                        return;
                    }
                }
                sel.set_selected_index(default_ix, window, cx);
            });
        }

        if self.selected_own_board().is_some_and(|b| b.id == board_id) {
            let prev_val = self.add_section_select.read(cx).selected_value().cloned();
            self.add_section_select.update(cx, |sel, cx| {
                sel.set_items(items.clone(), window, cx);
                if let Some(ref val) = prev_val {
                    if items.iter().any(|it| it.section_id == *val) {
                        sel.set_selected_value(val, window, cx);
                        return;
                    }
                }
                sel.set_selected_index(default_ix, window, cx);
            });
        }
    }

    pub fn on_repin_board_selected(
        &mut self,
        board_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.repin_sections_board_id = Some(board_id.clone());
        let items = self.sections_select_items_for_board(&board_id);
        self.repin_section_select.update(cx, |sel, cx| {
            sel.set_items(items, window, cx);
            sel.set_selected_index(Some(IndexPath::default()), window, cx);
        });
        if !self.cached_board_sections.contains_key(&board_id) {
            self.ensure_board_sections_loaded_for_selects(board_id, window, cx);
        }
        cx.notify();
    }

    pub fn ensure_board_sections_loaded_for_selects(
        &mut self,
        board_id: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.cached_board_sections.contains_key(&board_id)
            || self.repin_sections_loading_board_id.as_deref() == Some(board_id.as_str())
        {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };
        let has_sections_hint = self
            .boards
            .iter()
            .find(|b| b.id == board_id)
            .is_some_and(|b| b.section_count > 0);
        if !has_sections_hint {
            self.cached_board_sections
                .insert(board_id.clone(), Vec::new());
            self.refresh_section_selects_for_board(&board_id, window, cx);
            return;
        }

        self.repin_sections_loading_board_id = Some(board_id.clone());
        let auth_gen = self.auth_generation;
        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let req_board_id = board_id.clone();
            let res = rt
                .spawn(async move { client.fetch_board_sections(&req_board_id).await })
                .await;
            let _ = this.update_in(cx, |state, window, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                if state.repin_sections_loading_board_id.as_deref() == Some(board_id.as_str()) {
                    state.repin_sections_loading_board_id = None;
                }
                if let Ok(Ok(sections)) = res {
                    state
                        .cached_board_sections
                        .insert(board_id.clone(), sections.clone());
                    state.boards_list.update(cx, |list, cx| {
                        let query = list.delegate().last_query().to_string();
                        list.delegate_mut()
                            .set_board_sections(&board_id, sections, &query);
                        cx.notify();
                    });
                    state.refresh_section_selects_for_board(&board_id, window, cx);
                }
                cx.notify();
            });
        })
        .detach();
    }
}

pub fn apply_theme_preference(pref: AppThemePreference, window: &mut Window, cx: &mut App) {
    match pref {
        AppThemePreference::System => Theme::sync_system_appearance(Some(window), cx),
        AppThemePreference::Light => Theme::change(ThemeMode::Light, Some(window), cx),
        AppThemePreference::Dark => Theme::change(ThemeMode::Dark, Some(window), cx),
    }
}
