pub mod auth;
pub mod feed;
pub mod mutations;
pub mod tabs;

use crate::api::PinterestClient;
use crate::cache::AppCache;
use crate::models::{Board, FeedType, OpenPinTab, PinData};
use crate::ui::add_pin_modal::AddPinForm;
use crate::ui::text_input::TextInput;
use gpui::*;
use std::path::PathBuf;

actions!(
    pinterest_viewer,
    [
        MoveUp,
        MoveDown,
        CloseTab,
        CloseAllTabs,
        NextTab,
        PrevTab,
        RefreshBoard,
        EscapePressed
    ]
);

pub struct PinterestApp {
    pub cache: AppCache,
    pub client: Option<PinterestClient>,
    pub rt: tokio::runtime::Handle,
    pub focus_handle: FocusHandle,

    // Поля ввода авторизации
    pub username_field: Entity<TextInput>,
    pub cookie_field: Entity<TextInput>,
    pub status_text: String,
    pub boards: Vec<Board>,
    pub selected_board_idx: usize,
    pub feed_type: FeedType,

    // Бесконечная лента
    pub feed_items: Vec<(PinData, Option<PathBuf>)>,
    pub selected_feed_idx: Option<usize>,
    pub is_loading_feed: bool,
    pub current_bookmark: Option<String>,
    pub cache_offset: usize,
    pub has_more: bool,
    pub list_scroll_handle: UniformListScrollHandle,

    // Правые вкладки
    pub open_tabs: Vec<OpenPinTab>,
    pub active_tab_idx: Option<usize>,
    pub repin_target_board_idx: usize,
    pub tab_bar_scroll: ScrollHandle,

    // Модальное окно добавления пина
    pub show_add_modal: bool,
    pub add_form: AddPinForm,
}

impl PinterestApp {
    pub fn new(rt: tokio::runtime::Handle, cx: &mut Context<Self>) -> Self {
        let cache = AppCache::new();
        let username_field = cx.new(|cx| TextInput::new("Username (из URL)", false, cx));
        let cookie_field = cx.new(|cx| TextInput::new("Вставьте Cookie (Cmd+V)", true, cx));
        let add_form = AddPinForm::new(cx);

        let mut app = Self {
            cache: cache.clone(),
            client: None,
            rt,
            focus_handle: cx.focus_handle(),
            username_field: username_field.clone(),
            cookie_field: cookie_field.clone(),
            status_text: "Введите Username и вставьте Cookie (Cmd+V)".into(),
            boards: Vec::new(),
            selected_board_idx: 0,
            feed_type: FeedType::BoardPins,
            feed_items: Vec::new(),
            selected_feed_idx: None,
            is_loading_feed: false,
            current_bookmark: None,
            cache_offset: 0,
            has_more: false,
            list_scroll_handle: UniformListScrollHandle::new(),
            open_tabs: Vec::new(),
            active_tab_idx: None,
            repin_target_board_idx: 0,
            tab_bar_scroll: ScrollHandle::new(),
            show_add_modal: false,
            add_form,
        };

        // Автовход при наличии сохранённой сессии в cred_root/rust_session.json
        if let Some((user, cookie)) = cache.load_session() {
            username_field.update(cx, |f, cx| f.set_text(user, cx));
            cookie_field.update(cx, |f, cx| f.set_text(cookie, cx));
            app.login(cx);
        }

        app
    }
}