use super::{BoardSelectItem, PinterestApp, resolve_selected_board_id};
use crate::api::PinterestClient;
use crate::models::{Board, BoardsSidebarTab};
use gpui_kit::component::select::SelectState;
use gpui_kit::*;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NormalizedCookie {
    pub header: String,
    pub csrf_token: String,
    pub pinterest_sess: String,
}

pub fn normalize_username_input(raw: &str) -> std::result::Result<Option<String>, String> {
    let cleaned = raw.trim().trim_start_matches('@').trim();
    if cleaned.is_empty() {
        return Ok(None);
    }
    if cleaned.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Username не должен содержать пробелы или переводы строк.".into());
    }
    Ok(Some(cleaned.to_string()))
}

fn has_forbidden_control_chars(s: &str) -> bool {
    s.chars().any(|c| c == '\0' || c == '\r' || c == '\n' || c.is_control())
}

fn is_valid_cookie_name(name: &str) -> bool {
    !name.is_empty()
        && !name
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || matches!(c, '=' | ';'))
}

fn upsert_cookie_pair(pairs: &mut Vec<(String, String)>, raw_name: &str, raw_value: &str) -> std::result::Result<(), String> {
    let name = raw_name.trim();
    let value = raw_value.trim();
    if name.is_empty() {
        return Ok(());
    }
    if has_forbidden_control_chars(name) || has_forbidden_control_chars(value) {
        return Err("Cookie содержит недопустимые переводы строк или управляющие символы.".into());
    }
    if !is_valid_cookie_name(name) {
        return Err(format!("Некорректное имя cookie: «{}».", name));
    }
    if let Some(existing) = pairs.iter_mut().find(|(k, _)| k == name) {
        existing.1 = value.to_string();
    } else {
        pairs.push((name.to_string(), value.to_string()));
    }
    Ok(())
}

fn strip_matching_quotes(s: &str) -> &str {
    let trimmed = s.trim();
    if trimmed.len() >= 2
        && ((trimmed.starts_with('"') && trimmed.ends_with('"'))
            || (trimmed.starts_with('\'') && trimmed.ends_with('\'')))
    {
        &trimmed[1..trimmed.len() - 1]
    } else {
        trimmed
    }
}

fn strip_cookie_prefix(raw: &str) -> &str {
    let trimmed = raw.trim();
    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("cookie:") {
        trimmed[7..].trim()
    } else if let Some(rest) = lower.strip_prefix("cookie") {
        if rest.starts_with(['\n', '\r', '\t']) {
            trimmed[6..].trim()
        } else {
            trimmed
        }
    } else {
        trimmed
    }
}

fn parse_cookie_header_pairs(
    raw: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let cleaned = strip_matching_quotes(strip_cookie_prefix(raw));
    if cleaned.is_empty() {
        return Ok(());
    }
    if has_forbidden_control_chars(cleaned) {
        return Err("Cookie содержит недопустимые переводы строк или управляющие символы.".into());
    }

    for part in cleaned.split(';') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let Some((name, value)) = part.split_once('=') else {
            continue;
        };
        upsert_cookie_pair(pairs, name, value)?;
    }
    Ok(())
}

fn collect_cookies_from_json_array(
    arr: &[serde_json::Value],
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let has_pinterest_domain = arr.iter().any(|item| {
        item.get("domain")
            .and_then(|d| d.as_str())
            .is_some_and(|d| d.to_ascii_lowercase().contains("pinterest"))
    });

    for item in arr {
        if has_pinterest_domain {
            if let Some(domain) = item.get("domain").and_then(|d| d.as_str()) {
                if !domain.trim().is_empty() && !domain.to_ascii_lowercase().contains("pinterest") {
                    continue;
                }
            }
        }
        let Some(name) = item.get("name").and_then(|v| v.as_str()) else {
            continue;
        };
        let Some(value) = item.get("value").and_then(|v| v.as_str()) else {
            continue;
        };
        upsert_cookie_pair(pairs, name, value)?;
    }
    Ok(())
}

fn parse_json_cookie_pairs(
    trimmed: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let value: serde_json::Value = serde_json::from_str(trimmed)
        .map_err(|_| "Некорректный JSON со списком Cookie.".to_string())?;

    if let Some(arr) = value.as_array() {
        return collect_cookies_from_json_array(arr, pairs);
    }

    if let Some(obj) = value.as_object() {
        if let Some(arr) = obj.get("cookies").and_then(|v| v.as_array()) {
            return collect_cookies_from_json_array(arr, pairs);
        }
        if let Some(cookie_str) = obj
            .get("cookie")
            .or_else(|| obj.get("Cookie"))
            .and_then(|v| v.as_str())
        {
            return parse_cookie_header_pairs(cookie_str, pairs);
        }
        for (name, val) in obj {
            if let Some(s) = val.as_str() {
                upsert_cookie_pair(pairs, name, s)?;
            }
        }
        return Ok(());
    }

    Err("Ожидался JSON-массив или объект с Cookie.".into())
}

fn looks_like_curl_command(trimmed: &str) -> bool {
    let lower = trimmed.to_ascii_lowercase();
    lower == "curl"
        || lower.starts_with("curl ")
        || lower.starts_with("curl\t")
        || lower.starts_with("curl\n")
        || lower.starts_with("curl\r")
}

fn tokenize_shell_words(input: &str) -> std::result::Result<Vec<String>, String> {
    let mut normalized = String::with_capacity(input.len());
    let mut chars = input.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.peek() {
                Some('\n') => {
                    chars.next();
                    continue;
                }
                Some('\r') => {
                    chars.next();
                    if chars.peek() == Some(&'\n') {
                        chars.next();
                    }
                    continue;
                }
                _ => {}
            }
        }
        normalized.push(c);
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Quote {
        None,
        Single,
        AnsiC,
        Double,
    }

    let mut tokens = Vec::new();
    let mut current = String::new();
    let mut in_token = false;
    let mut quote = Quote::None;
    let mut it = normalized.chars().peekable();

    while let Some(c) = it.next() {
        match quote {
            Quote::None => {
                if c.is_whitespace() {
                    if in_token {
                        tokens.push(std::mem::take(&mut current));
                        in_token = false;
                    }
                } else if c == '\'' {
                    quote = Quote::Single;
                    in_token = true;
                } else if c == '"' {
                    quote = Quote::Double;
                    in_token = true;
                } else if c == '$' && it.peek() == Some(&'\'') {
                    it.next();
                    quote = Quote::AnsiC;
                    in_token = true;
                } else if c == '\\' {
                    in_token = true;
                    if let Some(escaped) = it.next() {
                        current.push(escaped);
                    }
                } else {
                    in_token = true;
                    current.push(c);
                }
            }
            Quote::Single => {
                if c == '\'' {
                    quote = Quote::None;
                } else {
                    current.push(c);
                }
            }
            Quote::AnsiC => {
                if c == '\'' {
                    quote = Quote::None;
                } else if c == '\\' {
                    match it.next() {
                        Some('n') => current.push('\n'),
                        Some('r') => current.push('\r'),
                        Some('t') => current.push('\t'),
                        Some('\\') => current.push('\\'),
                        Some('\'') => current.push('\''),
                        Some('"') => current.push('"'),
                        Some(other) => {
                            current.push('\\');
                            current.push(other);
                        }
                        None => return Err("Незакрытая кавычка в команде cURL.".into()),
                    }
                } else {
                    current.push(c);
                }
            }
            Quote::Double => {
                if c == '"' {
                    quote = Quote::None;
                } else if c == '\\' {
                    match it.peek().copied() {
                        Some(next @ ('"' | '\\' | '$' | '`')) => {
                            it.next();
                            current.push(next);
                        }
                        _ => current.push('\\'),
                    }
                } else {
                    current.push(c);
                }
            }
        }
    }

    if quote != Quote::None {
        return Err("Незакрытая кавычка в команде cURL.".into());
    }
    if in_token {
        tokens.push(current);
    }
    Ok(tokens)
}

fn extract_cookie_header_value(header_line: &str) -> Option<&str> {
    let (name, value) = header_line.split_once(':')?;
    name.trim()
        .eq_ignore_ascii_case("cookie")
        .then_some(value.trim())
}

fn parse_curl_cookie_pairs(
    trimmed: &str,
    pairs: &mut Vec<(String, String)>,
) -> std::result::Result<(), String> {
    let tokens = tokenize_shell_words(trimmed)?;
    let mut found_cookie_arg = false;
    let mut idx = 0usize;
    while idx < tokens.len() {
        let tok = &tokens[idx];
        if tok == "-H" || tok == "--header" {
            if let Some(header_val) = tokens.get(idx + 1) {
                if let Some(cookie_val) = extract_cookie_header_value(header_val) {
                    found_cookie_arg = true;
                    parse_cookie_header_pairs(cookie_val, pairs)?;
                }
                idx += 2;
                continue;
            }
        } else if let Some(header_val) = tok.strip_prefix("--header=") {
            if let Some(cookie_val) = extract_cookie_header_value(header_val) {
                found_cookie_arg = true;
                parse_cookie_header_pairs(cookie_val, pairs)?;
            }
        } else if tok == "-b" || tok == "--cookie" {
            if let Some(cookie_val) = tokens.get(idx + 1) {
                found_cookie_arg = true;
                parse_cookie_header_pairs(cookie_val, pairs)?;
                idx += 2;
                continue;
            }
        } else if let Some(cookie_val) = tok.strip_prefix("--cookie=") {
            found_cookie_arg = true;
            parse_cookie_header_pairs(cookie_val, pairs)?;
        }
        idx += 1;
    }

    if !found_cookie_arg {
        return Err(
            "В команде cURL не найден заголовок Cookie (-H 'cookie: ...' или -b '...').".into(),
        );
    }
    Ok(())
}

pub fn parse_and_normalize_cookie(raw: &str) -> std::result::Result<NormalizedCookie, String> {
    let trimmed = raw.trim().trim_start_matches('\u{feff}').trim();
    if trimmed.is_empty() {
        return Err("Вставьте строку Cookie, команду cURL или JSON.".into());
    }
    if trimmed.contains('\0') {
        return Err("Cookie содержит недопустимые символы.".into());
    }

    let mut pairs = Vec::new();
    if trimmed.starts_with('[') || trimmed.starts_with('{') {
        parse_json_cookie_pairs(trimmed, &mut pairs)?;
    } else if looks_like_curl_command(trimmed) {
        parse_curl_cookie_pairs(trimmed, &mut pairs)?;
    } else {
        parse_cookie_header_pairs(trimmed, &mut pairs)?;
    }

    if pairs.is_empty() {
        return Err("Не удалось извлечь пары name=value из введённых Cookie.".into());
    }

    let csrf_token = pairs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case("csrftoken"))
        .map(|(_, v)| v.trim().trim_matches('"').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "В Cookie отсутствует или пуст обязательный параметр csrftoken.".to_string())?;

    let pinterest_sess = pairs
        .iter()
        .find(|(k, _)| k == "_pinterest_sess")
        .map(|(_, v)| v.trim().trim_matches('"').trim().to_string())
        .filter(|v| !v.is_empty())
        .ok_or_else(|| {
            "В Cookie отсутствует или пуст обязательный параметр _pinterest_sess.".to_string()
        })?;

    let header = pairs
        .into_iter()
        .map(|(k, v)| format!("{k}={v}"))
        .collect::<Vec<_>>()
        .join("; ");

    Ok(NormalizedCookie {
        header,
        csrf_token,
        pinterest_sess,
    })
}

pub fn validate_login_credentials(
    username: &str,
    cookie: &str,
) -> std::result::Result<(Option<String>, NormalizedCookie), String> {
    let parsed_user = normalize_username_input(username)?;
    let parsed_cookie = parse_and_normalize_cookie(cookie)?;
    Ok((parsed_user, parsed_cookie))
}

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

impl PinterestApp {
    fn cancel_active_webview_session(&mut self, cx: &mut App) {
        if let Some(session) = self.webview_auth_session.take() {
            session.cancel(cx);
        }
        self.is_webview_login_open = false;
    }

    pub fn toggle_manual_auth(&mut self, cx: &mut Context<Self>) {
        self.show_manual_auth = !self.show_manual_auth;
        cx.notify();
    }

    pub fn open_webview_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_logging_in {
            return;
        }
        if self.is_webview_login_open {
            if let Some(session) = &self.webview_auth_session {
                if let Some(handle) = session.window {
                    let _ = handle.update(cx, |_, auth_window, _| {
                        auth_window.activate_window();
                    });
                }
            }
            return;
        }

        self.auth_generation += 1;
        let auth_gen = self.auth_generation;
        self.is_webview_login_open = true;
        self.auth_error = None;
        self.status_text = "Открыто окно входа Pinterest...".into();
        cx.notify();

        let main_window = window.window_handle();
        let weak_opened = cx.entity().downgrade();
        let weak_finish = cx.entity().downgrade();

        let session = crate::auth_webview::start_webview_auth(
            &self.rt,
            &self.cache,
            cx,
            move |auth_win_handle, cx| {
                let mut keep_open = false;
                let _ = weak_opened.update(cx, |state, _| {
                    if state.auth_generation == auth_gen && state.is_webview_login_open {
                        if let Some(existing) = state.webview_auth_session.as_mut() {
                            existing.window = Some(auth_win_handle);
                        }
                        keep_open = true;
                    }
                });
                if !keep_open {
                    let _ = auth_win_handle.update(cx, |_, auth_window, _| {
                        auth_window.remove_window();
                    });
                }
            },
            move |event, cx| {
                use crate::auth_webview::WebViewAuthEvent;

                match event {
                    WebViewAuthEvent::Authenticated(verified) => {
                        let applied = main_window
                            .update(cx, |_, window, cx| {
                                let _ = weak_finish.update(cx, |state, cx| {
                                    if state.auth_generation != auth_gen {
                                        return;
                                    }
                                    state.is_webview_login_open = false;
                                    state.webview_auth_session = None;
                                    state.apply_authenticated_session(
                                        verified.username,
                                        verified.normalized.header,
                                        verified.boards,
                                        window,
                                        cx,
                                    );
                                    cx.notify();
                                });
                            })
                            .is_ok();
                        if !applied {
                            let _ = weak_finish.update(cx, |state, cx| {
                                if state.auth_generation == auth_gen {
                                    state.is_webview_login_open = false;
                                    state.webview_auth_session = None;
                                    cx.notify();
                                }
                            });
                        }
                    }
                    WebViewAuthEvent::Cancelled => {
                        let _ = weak_finish.update(cx, |state, cx| {
                            if state.auth_generation != auth_gen {
                                return;
                            }
                            state.is_webview_login_open = false;
                            state.webview_auth_session = None;
                            state.status_text = if state.is_authenticated {
                                "Смена аккаунта через браузер отменена.".into()
                            } else {
                                "Вход через браузер отменён. Нажмите кнопку входа или используйте Cookie / cURL.".into()
                            };
                            cx.notify();
                        });
                    }
                    WebViewAuthEvent::Error(msg) => {
                        let _ = weak_finish.update(cx, |state, cx| {
                            if state.auth_generation != auth_gen {
                                return;
                            }
                            state.is_webview_login_open = false;
                            state.webview_auth_session = None;
                            state.is_editing_auth = true;
                            state.show_manual_auth = true;
                            state.auth_error = Some(msg.clone());
                            state.status_text = msg;
                            cx.notify();
                        });
                    }
                }
            },
        );

        self.webview_auth_session = Some(session);
    }

    pub(crate) fn apply_authenticated_session(
        &mut self,
        verified_username: String,
        cookie_header: String,
        boards: Vec<Board>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Ok(authed_client) = PinterestClient::new(
            verified_username.clone(),
            cookie_header.clone(),
            self.cache.clone(),
        ) else {
            let msg = "Ошибка инициализации HTTP-клиента.".to_string();
            self.auth_error = Some(msg.clone());
            self.status_text = msg;
            self.is_editing_auth = true;
            self.show_manual_auth = true;
            return;
        };

        let save_warning = match self.cache.save_session(&verified_username, &cookie_header) {
            Ok(()) => None,
            Err(err) => Some(format!(" (не удалось сохранить на диск: {})", err)),
        };

        self.client = Some(authed_client);
        self.is_authenticated = true;
        self.is_editing_auth = false;
        self.show_manual_auth = false;
        self.auth_error = None;
        self.status_text = format!(
            "Вход выполнен (@{}). Досок: {}{}",
            verified_username,
            boards.len(),
            save_warning.as_deref().unwrap_or("")
        );

        self.username_input
            .update(cx, |s, cx| s.set_value(verified_username, window, cx));
        self.cookie_input
            .update(cx, |s, cx| s.set_value(cookie_header, window, cx));

        let items = build_board_select_items(&boards);
        let first_idx = if items.is_empty() {
            None
        } else {
            Some(gpui_kit::component::IndexPath::default())
        };
        self.repin_board_select =
            cx.new(|cx| SelectState::new(items, first_idx, window, cx).searchable(true));

        let restored_board_id =
            resolve_selected_board_id(&boards, self.selected_board_id.as_deref());
        self.boards = boards.clone();
        self.selected_board_id = restored_board_id.clone();
        self.selected_target = restored_board_id
            .as_deref()
            .and_then(|id| boards.iter().find(|b| b.id == id))
            .cloned()
            .map(crate::models::BoardSelectionTarget::Board);
        self.following_loaded = false;
        self.followed_users.clear();
        self.followed_boards.clear();
        self.following_error = None;
        self.boards_list.update(cx, |list, cx| {
            let target_key = self.selected_target.as_ref().map(|t| match t {
                crate::models::BoardSelectionTarget::Board(b) => {
                    format!("board:{}", b.id)
                }
                crate::models::BoardSelectionTarget::Section { section, .. } => {
                    format!("section:{}", section.id)
                }
            });
            let delegate = list.delegate_mut();
            delegate.set_boards(boards, "");
            delegate.set_active_target_key(target_key);
            let selected_ix = restored_board_id
                .as_deref()
                .and_then(|id| list.delegate().index_of_board(id));
            list.set_selected_index(selected_ix, window, cx);
            cx.notify();
        });

        self.persist_state();
        if self.selected_board_id.is_some() {
            self.start_new_feed(false, cx);
        }
        self.load_active_tab_if_needed(cx);
    }

    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.is_logging_in {
            return;
        }

        let raw_user = self.username_input.read(cx).value().to_string();
        let raw_cookie = self.cookie_input.read(cx).value().to_string();
        let (preferred_user, normalized_cookie) =
            match validate_login_credentials(&raw_user, &raw_cookie) {
                Ok(creds) => creds,
                Err(msg) => {
                    self.auth_error = Some(msg.clone());
                    self.status_text = msg;
                    self.is_editing_auth = true;
                    self.show_manual_auth = true;
                    cx.notify();
                    return;
                }
            };

        self.cancel_active_webview_session(cx);

        let cookie_header = normalized_cookie.header;
        let client_username = preferred_user.clone().unwrap_or_default();
        let Ok(temp_client) = PinterestClient::new(
            client_username,
            cookie_header.clone(),
            self.cache.clone(),
        ) else {
            let msg = "Ошибка инициализации HTTP-клиента.".to_string();
            self.auth_error = Some(msg.clone());
            self.status_text = msg;
            self.is_editing_auth = true;
            self.show_manual_auth = true;
            cx.notify();
            return;
        };

        self.auth_generation += 1;
        let auth_gen = self.auth_generation;
        self.is_logging_in = true;
        self.auth_error = None;
        self.status_text = "Проверка сессии в API и загрузка досок...".into();
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt
                .spawn(async move {
                    temp_client
                        .verify_session_and_boards(preferred_user.as_deref())
                        .await
                })
                .await;

            let _ = this.update_in(cx, |state, window, cx| {
                if state.auth_generation != auth_gen {
                    return;
                }
                state.is_logging_in = false;

                match res {
                    Ok(Ok((verified_username, boards))) => {
                        state.apply_authenticated_session(
                            verified_username,
                            cookie_header,
                            boards,
                            window,
                            cx,
                        );
                    }
                    Ok(Err(e)) => {
                        let msg = format!("Ошибка входа: {}", e);
                        state.is_editing_auth = true;
                        state.show_manual_auth = true;
                        state.auth_error = Some(msg.clone());
                        state.status_text = msg;
                    }
                    Err(e) => {
                        let msg = format!("Сбой задачи авторизации: {}", e);
                        state.is_editing_auth = true;
                        state.show_manual_auth = true;
                        state.auth_error = Some(msg.clone());
                        state.status_text = msg;
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn logout(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.auth_generation += 1;
        self.feed_generation += 1;
        self.cancel_active_webview_session(cx);
        self.is_logging_in = false;
        self.is_authenticated = false;
        self.is_editing_auth = true;
        self.show_manual_auth = false;
        self.auth_error = None;
        self.client = None;

        let _ = self.cache.clear_session();

        self.username_input
            .update(cx, |s, cx| s.set_value("", window, cx));
        self.cookie_input
            .update(cx, |s, cx| s.set_value("", window, cx));

        self.boards.clear();
        self.boards_sidebar_tab = BoardsSidebarTab::MyBoards;
        self.followed_users.clear();
        self.followed_boards.clear();
        self.is_loading_following = false;
        self.following_loaded = false;
        self.following_error = None;

        self.selected_board_id = None;
        self.selected_target = None;
        self.feed_items.clear();
        self.selected_feed_idx = None;
        self.is_loading_feed = false;
        self.current_bookmark = None;
        self.cache_offset = 0;
        self.feed_cache_exhausted = false;
        self.has_more = false;
        self.active_search_query = None;
        self.repin_feedback = None;
        self.delete_feedback = None;
        self.confirm_delete_pin_id = None;

        self.repin_board_select =
            cx.new(|cx| SelectState::new(Vec::new(), None, window, cx).searchable(true));

        self.boards_list.update(cx, |list, cx| {
            let delegate = list.delegate_mut();
            delegate.set_boards(Vec::new(), "");
            delegate.set_active_target_key(None);
            list.set_selected_index(None, window, cx);
            cx.notify();
        });

        self.status_text = "Вы вышли из аккаунта. Войдите через Pinterest или вставьте Cookie.".into();
        self.persist_state();
        cx.notify();
    }
}
