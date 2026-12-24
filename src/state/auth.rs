use super::{BoardSelectItem, PinterestApp};
use crate::api::PinterestClient;
use gpui_kit::component::select::SelectState;
use gpui_kit::*;

impl PinterestApp {
    pub fn login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let user = self.username_input.read(cx).value().trim().to_string();
        let cookie = self.cookie_input.read(cx).value().trim().to_string();

        if user.is_empty() || cookie.is_empty() {
            self.status_text = "Укажите Username и вставьте строку Cookie.".into();
            self.is_editing_auth = true;
            cx.notify();
            return;
        }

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

                        let items: Vec<BoardSelectItem> = boards
                            .iter()
                            .map(|b| BoardSelectItem {
                                label: format!("{} ({})", b.name, b.pin_count).into(),
                                board: b.clone(),
                            })
                            .collect();

                        let first_idx = if items.is_empty() {
                            None
                        } else {
                            Some(gpui_kit::component::IndexPath::default())
                        };
                        state.repin_board_select = cx.new(|cx| {
                            SelectState::new(items, first_idx, window, cx).searchable(true)
                        });

                        let first_board_id = boards.first().map(|b| b.id.clone());
                        state.boards = boards.clone();
                        state.selected_board_id = first_board_id.clone();
                        state.boards_list.update(cx, |list, cx| {
                            list.delegate_mut().set_boards(boards, "");
                            let first = first_board_id
                                .as_deref()
                                .and_then(|id| list.delegate().index_of_board(id));
                            list.set_selected_index(first, window, cx);
                            cx.notify();
                        });

                        if state.selected_board_id.is_some() {
                            state.start_new_feed(false, cx);
                        }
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
