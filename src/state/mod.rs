pub mod auth;
pub mod feed;
pub mod mutations;
pub mod tabs;

use crate::api::PinterestClient;
use crate::cache::AppCache;
use crate::models::{
    Board, BoardSection, BoardSelectionTarget, BoardsSidebarTab, ClosedTabEntry, FeedType,
    FollowedUser, OpenPinTab, SavedAppState, SavedTabState,
};
use crate::ui::add_pin_modal::AddPinForm;
use crate::ui::boards_list::BoardsListDelegate;
use crate::ui::dock_panels::{
    DEFAULT_FEED_PANEL_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, build_workspace_dock_with_state,
    clamp_workspace_dock_state, enforce_workspace_dock_min_sizes, extract_restored_panel_widths,
    validate_workspace_dock_state,
};
use crate::ui::feed_delegate::FeedItemEntry;
use gpui_kit::component::dock::{DockArea, DockEvent, DockSkin};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::list::{ListEvent, ListState};
use gpui_kit::component::select::{SelectItem, SelectState};
use gpui_kit::component::VirtualListScrollHandle;
use gpui_kit::component::WindowExt as _;
use gpui_kit::*;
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

pub struct PinterestApp {
    pub cache: AppCache,
    pub client: Option<PinterestClient>,
    pub rt: tokio::runtime::Handle,
    pub focus_handle: FocusHandle,
    _focus_lost_subscription: Subscription,
    _unfocused_shortcuts_subscription: Subscription,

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
    pub active_search_query: Option<String>,
    _search_input_subscription: Subscription,
    pub feed_items: Vec<FeedItemEntry>,
    pub selected_feed_idx: Option<usize>,
    pub is_loading_feed: bool,
    pub feed_generation: u64,
    pub current_bookmark: Option<String>,
    pub cache_offset: usize,
    pub feed_cache_exhausted: bool,
    pub has_more: bool,
    pub feed_scroll_handle: VirtualListScrollHandle,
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
    pub repinning_pin_id: Option<String>,
    pub repin_feedback: Option<RepinFeedback>,
    pub deleting_pin_id: Option<String>,
    pub delete_feedback: Option<DeletePinFeedback>,
    pub open_tabs: Vec<OpenPinTab>,
    pub active_tab_idx: Option<usize>,
    pub closed_tabs: Vec<ClosedTabEntry>,
    pub tab_bar_scroll: ScrollHandle,

    // Модальное окно добавления пина
    pub show_add_modal: bool,
    pub add_form: AddPinForm,

    // Сохранённое состояние (последний каталог диалога сохранения)
    pub last_save_dir: Option<PathBuf>,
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
        open_pins,
        open_tabs: saved_tabs,
        active_pin_id,
        active_tab_idx,
        last_save_dir,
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
            cx.new(|cx| InputState::new(window, cx).placeholder("Поиск пинов по ключевым словам..."));
        let search_input_subscription =
            cx.subscribe_in(&search_input, window, |this, _input, event, window, cx| {
                if let InputEvent::PressEnter { .. } = event {
                    this.submit_global_search(window, cx);
                }
            });
        let repin_board_select =
            cx.new(|cx| SelectState::new(Vec::new(), None, window, cx).searchable(true));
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

        let mut app = Self {
            cache: cache.clone(),
            client: None,
            rt,
            focus_handle,
            _focus_lost_subscription: focus_lost_subscription,
            _unfocused_shortcuts_subscription: unfocused_shortcuts_subscription,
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
            feed_type: FeedType::BoardPins,
            board_feed_type: FeedType::BoardPins,
            search_input,
            active_search_query: None,
            _search_input_subscription: search_input_subscription,
            feed_items: Vec::new(),
            selected_feed_idx: None,
            is_loading_feed: false,
            feed_generation: 0,
            current_bookmark: None,
            cache_offset: 0,
            feed_cache_exhausted: false,
            has_more: false,
            feed_scroll_handle: VirtualListScrollHandle::new(),
            col2_width,
            editor_viewport_size: None,
            editor_viewport_bounds: None,
            editor_scale_factor: window.scale_factor().max(1.0),
            space_pan_held: false,
            zoom_redraw_token,
            zoom_persist_generation: 0,
            recs_panel_width,
            repin_board_select,
            repinning_pin_id: None,
            repin_feedback: None,
            deleting_pin_id: None,
            delete_feedback: None,
            open_tabs: Vec::new(),
            active_tab_idx: None,
            closed_tabs: Vec::new(),
            tab_bar_scroll: ScrollHandle::new(),
            show_add_modal: false,
            add_form,
            last_save_dir: AppCache::normalize_existing_dir(persisted.last_save_dir.as_deref()),
        };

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

    pub fn persist_state(&self) {
        let snapshot = build_saved_app_state(
            self.selected_board_id.clone(),
            &self.open_tabs,
            self.active_tab_idx,
            self.last_save_dir.clone(),
        );
        let _ = self.cache.save_app_state(&snapshot);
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

    pub fn save_dock_state(&mut self, dock_area: &Entity<DockArea>, cx: &App) {
        let mut state = dock_area.read(cx).dump(cx);
        if validate_workspace_dock_state(&state) {
            clamp_workspace_dock_state(&mut state);
            if self.last_saved_dock_state.as_ref() == Some(&state) {
                return;
            }
            if self.cache.save_dock_state(&state).is_ok() {
                self.last_saved_dock_state = Some(state);
            }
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
}
