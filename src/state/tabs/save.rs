use super::{
    PinterestApp, SavePinOutcome, execute_pin_save, pin_save_status_message,
    prepare_pin_save_prompt_args_with_dir, resolve_preferred_pin_save_dir,
};
use gpui_kit::Context;
use std::path::{Path, PathBuf};

impl PinterestApp {
    pub fn preferred_pin_save_dir(&self) -> Option<&Path> {
        resolve_preferred_pin_save_dir(
            self.default_save_dir.as_deref(),
            self.last_save_dir.as_deref(),
        )
    }

    pub fn save_pin_original(
        &mut self,
        pin_id: String,
        src: Option<PathBuf>,
        cx: &mut Context<Self>,
    ) {
        let Some(src_path) = src else {
            if let Some(msg) = pin_save_status_message(&Ok(SavePinOutcome::MissingSource)) {
                self.set_error_status(msg);
                cx.notify();
            }
            return;
        };

        let (dir, suggested_name) =
            prepare_pin_save_prompt_args_with_dir(&pin_id, &src_path, self.preferred_pin_save_dir());
        let prompt_rx = cx.prompt_for_new_path(&dir, Some(&suggested_name));
        let rt = self.rt.clone();

        cx.spawn(async move |this, cx| {
            let res = execute_pin_save(
                Some(src_path),
                async move {
                    prompt_rx
                        .await
                        .map_err(|_| anyhow::anyhow!("Диалог сохранения был прерван"))?
                },
                rt,
            )
            .await;

            let saved_dir = match &res {
                Ok(SavePinOutcome::Saved(dest)) => dest.parent().map(Path::to_path_buf),
                _ => None,
            };
            let is_save_err = res.is_err();
            let msg = pin_save_status_message(&res);

            if saved_dir.is_some() || msg.is_some() {
                let _ = this.update(cx, |state, cx| {
                    if let Some(parent_dir) = saved_dir {
                        if parent_dir.is_dir() {
                            state.last_save_dir = Some(parent_dir);
                            state.persist_state();
                        }
                    }
                    if let Some(status) = msg {
                        if is_save_err {
                            state.set_error_status(status);
                        } else {
                            state.set_status(status);
                        }
                    }
                    cx.notify();
                });
            }
        })
        .detach();
    }
}
