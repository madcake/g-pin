use super::{BoardSelectItem, PinterestApp, resolve_selected_board_id};
use crate::api::PinterestClient;
use crate::models::Board;
use gpui_kit::component::select::SelectState;
use gpui_kit::*;

pub fn validate_login_credentials(
    username: &str,
    cookie: &str,
) -> std::result::Result<(String, String), &'static str> {
    let user = username.trim();
    let cookie = cookie.trim();
    if user.is_empty() || cookie.is_empty() {
        return Err("Укажите Username и вставьте строку Cookie.");
    }
    Ok((user.to_string(), cookie.to_string()))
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

impl PinterestApp {
    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let raw_user = self.username_input.read(cx).value().to_string();
        let raw_cookie = self.cookie_input.read(cx).value().to_string();
        let (user, cookie) = match validate_login_credentials(&raw_user, &raw_cookie) {
            Ok(creds) => creds,
            Err(msg) => {
                self.status_text = msg.into();
                self.is_editing_auth = true;
                cx.notify();
                return;
            }
        };

        let Ok(client) = PinterestClient::new(user.clone(), cookie.clone(), self.cache.clone())
        else {
            self.status_text = "Ошибка инициализации HTTP-клиента.".into();
            cx.notify();
            return;
        };

        let _ = self.cache.save_session(&user, &cookie);
        self.client = Some(client.clone());
        self.status_text = "Загрузка списка досок...".into();
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn_in(window, async move |this, cx| {
            let res = rt.spawn(async move { client.fetch_boards().await }).await;
            let _ = this.update_in(cx, |state, window, cx| {
                match res {
                    Ok(Ok(boards)) => {
                        state.status_text = format!("Вход выполнен. Досок: {}", boards.len());
                        state.is_editing_auth = false;

                        let items = build_board_select_items(&boards);

                        let first_idx = if items.is_empty() {
                            None
                        } else {
                            Some(gpui_kit::component::IndexPath::default())
                        };
                        state.repin_board_select = cx.new(|cx| {
                            SelectState::new(items, first_idx, window, cx).searchable(true)
                        });

                        let restored_board_id = resolve_selected_board_id(
                            &boards,
                            state.selected_board_id.as_deref(),
                        );
                        state.boards = boards.clone();
                        state.selected_board_id = restored_board_id.clone();
                        state.selected_target = restored_board_id
                            .as_deref()
                            .and_then(|id| boards.iter().find(|b| b.id == id))
                            .cloned()
                            .map(crate::models::BoardSelectionTarget::Board);
                        state.following_loaded = false;
                        state.followed_users.clear();
                        state.followed_boards.clear();
                        state.following_error = None;
                        state.boards_list.update(cx, |list, cx| {
                            let target_key = state
                                .selected_target
                                .as_ref()
                                .map(|t| match t {
                                    crate::models::BoardSelectionTarget::Board(b) => {
                                        format!("board:{}", b.id)
                                    }
                                    crate::models::BoardSelectionTarget::Section {
                                        section, ..
                                    } => format!("section:{}", section.id),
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

                        state.persist_state();
                        if state.selected_board_id.is_some() {
                            state.start_new_feed(false, cx);
                        }
                        state.load_active_tab_if_needed(cx);
                    }
                    Ok(Err(e)) => {
                        state.is_editing_auth = true;
                        state.status_text = format!("Ошибка входа: {}", e);
                    }
                    Err(e) => {
                        state.is_editing_auth = true;
                        state.status_text = format!("Сбой задачи: {}", e);
                    }
                }
                cx.notify();
            });
        })
            .detach();
    }
}
