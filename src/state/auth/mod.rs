mod cookie_parser;
mod session;

pub use cookie_parser::{
    NormalizedCookie, normalize_username_input, parse_and_normalize_cookie,
    validate_login_credentials,
};

use crate::models::Board;
use crate::state::BoardSelectItem;

pub fn build_board_select_items(boards: &[Board]) -> Vec<BoardSelectItem> {
    boards
        .iter()
        .map(|b| BoardSelectItem {
            label: format!("{} ({})", b.name, b.pin_count).into(),
            board: b.clone(),
        })
        .collect()
}

pub fn should_show_auth_form(is_authenticated: bool, is_editing_auth: bool) -> bool {
    !is_authenticated || is_editing_auth
}

pub fn webview_login_button_label(is_webview_open: bool, is_logging_in: bool) -> &'static str {
    if is_webview_open {
        "Окно входа открыто..."
    } else if is_logging_in {
        "Проверка входа..."
    } else {
        "Войти через Pinterest"
    }
}

pub fn manual_auth_toggle_label(show_manual: bool) -> &'static str {
    if show_manual {
        "Скрыть ручной вход"
    } else {
        "Вручную (Cookie / cURL)"
    }
}
