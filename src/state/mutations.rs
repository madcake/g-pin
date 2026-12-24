use super::PinterestApp;
use gpui_kit::*;

impl PinterestApp {
    pub fn submit_new_pin(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.add_form.is_submitting {
            return;
        }
        let (Some(client), Some(board)) = (self.client.clone(), self.selected_board()) else {
            self.status_text = "Сначала войдите и выберите доску.".into();
            cx.notify();
            return;
        };

        let image_url = self.add_form.image_url.read(cx).value().trim().to_string();
        let title = self.add_form.title.read(cx).value().trim().to_string();
        let description = self.add_form.description.read(cx).value().trim().to_string();
        let link = self.add_form.link.read(cx).value().trim().to_string();

        if image_url.is_empty() {
            self.status_text = "Укажите URL изображения для нового пина.".into();
            cx.notify();
            return;
        }

        self.add_form.is_submitting = true;
        self.status_text = format!("Публикация пина в «{}»...", board.name);
        cx.notify();

        let rt = self.rt.clone();
        let cache = self.cache.clone();
        let board_id = board.id.clone();
        let board_name = board.name.clone();

        cx.spawn_in(window, async move |this, cx| {
            let board_id_req = board_id.clone();
            let res = rt
                .spawn(async move {
                    client
                        .create_pin_from_url(&board_id_req, &image_url, &title, &description, &link)
                        .await
                })
                .await;

            let _ = this.update_in(cx, |state, window, cx| {
                state.add_form.is_submitting = false;
                match res {
                    Ok(Ok(())) => {
                        state.show_add_modal = false;
                        state.add_form.image_url.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.title.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.description.update(cx, |f, cx| f.set_value("", window, cx));
                        state.add_form.link.update(cx, |f, cx| f.set_value("", window, cx));
                        cache.clear_feed(&board_id, "pins");
                        state.status_text = format!("Пин добавлен в «{}»!", board_name);
                        state.start_new_feed(true, cx);
                    }
                    Ok(Err(e)) => state.status_text = format!("Ошибка публикации: {}", e),
                    Err(e) => state.status_text = format!("Сбой задачи: {}", e),
                }
                cx.notify();
            });
        })
            .detach();
    }
}
