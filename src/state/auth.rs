use super::PinterestApp;
use crate::api::PinterestClient;
use gpui::Context;

impl PinterestApp {
    pub fn login(&mut self, cx: &mut Context<Self>) {
        let user = self.username_field.read(cx).text().trim().to_string();
        let cookie = self.cookie_field.read(cx).text().trim().to_string();

        if user.is_empty() || cookie.is_empty() {
            self.status_text = "Укажите Username и вставьте строку Cookie.".into();
            cx.notify();
            return;
        }

        let Ok(client) = PinterestClient::new(user.clone(), cookie.clone(), self.cache.clone()) else {
            self.status_text = "Ошибка инициализации HTTP-клиента.".into();
            cx.notify();
            return;
        };

        let _ = self.cache.save_session(&user, &cookie);
        self.client = Some(client.clone());
        self.status_text = "Загрузка списка досок...".into();
        cx.notify();

        let rt = self.rt.clone();
        cx.spawn(async move |this, cx| {
            let res = rt.spawn(async move { client.fetch_boards().await }).await;
            let _ = this.update(cx, |state, cx| {
                match res {
                    Ok(Ok(boards)) => {
                        state.status_text = format!("Вход выполнен. Досок: {}", boards.len());
                        state.boards = boards;
                        state.selected_board_idx = 0;
                    }
                    Ok(Err(e)) => state.status_text = format!("Ошибка входа: {}", e),
                    Err(e) => state.status_text = format!("Сбой задачи: {}", e),
                }
                cx.notify();
            });
        })
            .detach();
    }
}
