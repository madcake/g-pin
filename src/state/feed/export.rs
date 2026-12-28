use crate::models::{FeedType, PinData};
use crate::state::PinterestApp;
use crate::state::tabs::prepare_pin_save_prompt_args_with_dir;
use crate::ui::feed::feed_header_title;
use gpui_kit::Context;
use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FeedExportFormat {
    Json,
    UrlsTxt,
}

impl FeedExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            FeedExportFormat::Json => "json",
            FeedExportFormat::UrlsTxt => "txt",
        }
    }
}

#[derive(Serialize)]
struct FeedExportDocument<'a> {
    title: &'a str,
    mode: &'a str,
    count: usize,
    pins: &'a [PinData],
}

pub fn build_board_export_json(
    title: &str,
    feed_type: FeedType,
    pins: &[PinData],
) -> anyhow::Result<String> {
    let doc = FeedExportDocument {
        title,
        mode: feed_type.as_str(),
        count: pins.len(),
        pins,
    };
    Ok(serde_json::to_string_pretty(&doc)?)
}

pub fn build_board_export_urls(pins: &[PinData]) -> String {
    let mut lines = Vec::with_capacity(pins.len());
    for pin in pins {
        let candidate = if !pin.orig_url.trim().is_empty() {
            pin.orig_url.trim()
        } else if !pin.preview_url.trim().is_empty() {
            pin.preview_url.trim()
        } else {
            continue;
        };
        lines.push(candidate);
    }
    if lines.is_empty() {
        String::new()
    } else {
        format!("{}\n", lines.join("\n"))
    }
}

pub fn suggested_export_filename(title: &str, format: FeedExportFormat) -> String {
    let safe: String = title
        .trim()
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = safe.trim_matches('_');
    let base = if trimmed.is_empty() {
        "pinterest_export"
    } else {
        trimmed
    };
    let short: String = base.chars().take(48).collect();
    format!("{short}.{}", format.extension())
}

impl PinterestApp {
    pub fn export_current_feed(&mut self, format: FeedExportFormat, cx: &mut Context<Self>) {
        if self.feed_items.is_empty() {
            self.set_error_status("Нет загруженных пинов для экспорта.");
            cx.notify();
            return;
        }

        let visible_indices =
            super::filtered_feed_indices(&self.feed_items, &self.local_filter_query);
        let pins: Vec<PinData> = visible_indices
            .into_iter()
            .filter_map(|idx| self.feed_items.get(idx).map(|e| e.pin.clone()))
            .collect();
        if pins.is_empty() {
            self.set_error_status("Текущий фильтр скрыл все пины — нечего экспортировать.");
            cx.notify();
            return;
        }

        let target_name = self.selected_target.as_ref().map(|t| t.display_name());
        let header_title = feed_header_title(
            self.feed_type,
            self.active_search_query.as_deref(),
            target_name.as_deref(),
        );

        let content = match format {
            FeedExportFormat::Json => match build_board_export_json(&header_title, self.feed_type, &pins) {
                Ok(json) => json,
                Err(e) => {
                    self.set_error_status(format!("Ошибка подготовки JSON: {e}"));
                    cx.notify();
                    return;
                }
            },
            FeedExportFormat::UrlsTxt => build_board_export_urls(&pins),
        };

        let filename = suggested_export_filename(&header_title, format);
        let (dir, _) = prepare_pin_save_prompt_args_with_dir(
            "export",
            std::path::Path::new(&filename),
            self.preferred_pin_save_dir(),
        );
        let prompt_rx = cx.prompt_for_new_path(&dir, Some(&filename));
        let rt = self.rt.clone();
        let exported_count = pins.len();

        cx.spawn(async move |this, cx| {
            let Ok(Ok(Some(dest))) = prompt_rx.await else {
                return;
            };
            let dest_write = dest.clone();
            let res = rt
                .spawn(async move { tokio::fs::write(&dest_write, content.as_bytes()).await })
                .await;

            let _ = this.update(cx, |state, cx| {
                match res {
                    Ok(Ok(())) => {
                        if let Some(parent) = dest.parent() {
                            if parent.is_dir() {
                                state.last_save_dir = Some(parent.to_path_buf());
                                state.persist_state();
                            }
                        }
                        let file_label = dest
                            .file_name()
                            .and_then(|n| n.to_str())
                            .unwrap_or("экспорт");
                        state.set_status(format!(
                            "Экспортировано пинов: {} → {}",
                            exported_count, file_label
                        ));
                    }
                    Ok(Err(e)) => {
                        state.set_error_status(format!("Ошибка записи файла: {e}"));
                    }
                    Err(e) => {
                        state.set_error_status(format!("Сбой задачи экспорта: {e}"));
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}
