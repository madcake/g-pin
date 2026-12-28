use crate::models::{OpenPinTab, PinData};
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};

pub fn resolve_preferred_pin_save_dir<'a>(
    default_save_dir: Option<&'a Path>,
    last_save_dir: Option<&'a Path>,
) -> Option<&'a Path> {
    default_save_dir
        .filter(|p| p.is_dir())
        .or_else(|| last_save_dir.filter(|p| p.is_dir()))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SavePinOutcome {
    Saved(PathBuf),
    Cancelled,
    MissingSource,
}

pub fn default_pin_save_dir() -> PathBuf {
    let home = std::env::var_os("HOME")
        .or_else(|| std::env::var_os("USERPROFILE"))
        .map(PathBuf::from);
    if let Some(home) = home {
        let downloads = home.join("Downloads");
        if downloads.is_dir() {
            return downloads;
        }
        if home.is_dir() {
            return home;
        }
    }
    std::env::current_dir().unwrap_or_else(|_| PathBuf::from("."))
}

pub fn suggested_pin_filename(pin_id: &str, src: &Path) -> String {
    let ext = src
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .filter(|e| matches!(e.as_str(), "jpg" | "jpeg" | "png" | "webp" | "gif"))
        .unwrap_or_else(|| "jpg".to_string());
    let safe_id: String = pin_id
        .chars()
        .filter(|c| c.is_alphanumeric() || *c == '_' || *c == '-')
        .collect();
    let base = if safe_id.is_empty() {
        "image"
    } else {
        safe_id.as_str()
    };
    format!("pin_{}.{}", base, ext)
}

pub fn prepare_pin_save_prompt_args_with_dir(
    pin_id: &str,
    src: &Path,
    preferred_dir: Option<&Path>,
) -> (PathBuf, String) {
    let dir = preferred_dir
        .filter(|p| p.is_dir())
        .map(Path::to_path_buf)
        .unwrap_or_else(default_pin_save_dir);
    (dir, suggested_pin_filename(pin_id, src))
}

pub fn prepare_pin_save_prompt_args(pin_id: &str, src: &Path) -> (PathBuf, String) {
    prepare_pin_save_prompt_args_with_dir(pin_id, src, None)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabOpenMode {
    Preview,
    NewPinnedTab,
    NewPinnedTabBackground,
}

impl TabOpenMode {
    pub fn should_activate(self) -> bool {
        !matches!(self, TabOpenMode::NewPinnedTabBackground)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenTabAction {
    ReplacePreviewAt(usize),
    AppendNew { is_preview: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabMetaState {
    pub is_preview: bool,
}

pub fn tab_open_mode_for_click(click_count: usize, platform_modifier: bool) -> TabOpenMode {
    if platform_modifier {
        TabOpenMode::NewPinnedTabBackground
    } else if click_count >= 2 {
        TabOpenMode::NewPinnedTab
    } else {
        TabOpenMode::Preview
    }
}

pub fn tab_open_mode_for_click_count(click_count: usize) -> TabOpenMode {
    tab_open_mode_for_click(click_count, false)
}

pub fn tab_open_mode_for_mouse_down(event: &gpui_kit::MouseDownEvent) -> Option<TabOpenMode> {
    match event.button {
        gpui_kit::MouseButton::Middle => Some(TabOpenMode::NewPinnedTabBackground),
        gpui_kit::MouseButton::Left => {
            let new_tab_modifier = event.modifiers.platform
                || (cfg!(not(target_os = "macos")) && event.modifiers.control);
            Some(tab_open_mode_for_click(event.click_count, new_tab_modifier))
        }
        _ => None,
    }
}

pub fn resolve_tab_open_action(tabs: &[TabMetaState], mode: TabOpenMode) -> OpenTabAction {
    match mode {
        TabOpenMode::NewPinnedTab | TabOpenMode::NewPinnedTabBackground => {
            OpenTabAction::AppendNew { is_preview: false }
        }
        TabOpenMode::Preview => {
            if let Some(preview_idx) = tabs.iter().position(|t| t.is_preview) {
                OpenTabAction::ReplacePreviewAt(preview_idx)
            } else {
                OpenTabAction::AppendNew { is_preview: true }
            }
        }
    }
}

pub fn next_active_tab_after_open(
    current_active_idx: Option<usize>,
    opened_idx: usize,
    mode: TabOpenMode,
) -> Option<usize> {
    if mode.should_activate() || current_active_idx.is_none() {
        Some(opened_idx)
    } else {
        current_active_idx
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PinTabAction {
    FocusExisting(usize),
    PromotePreviewAt(usize),
    ReplacePreviewAt(usize),
    AppendNew { is_preview: bool },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TabLookupMeta<'a> {
    pub pin_id: &'a str,
    pub is_preview: bool,
    pub is_locked: bool,
}

pub fn resolve_pin_open_decision(
    tabs: &[TabLookupMeta<'_>],
    pin_id: &str,
    mode: TabOpenMode,
) -> PinTabAction {
    if let Some(pos) = tabs
        .iter()
        .position(|t| !t.is_preview && t.pin_id == pin_id)
    {
        return PinTabAction::FocusExisting(pos);
    }

    if let Some(preview_pos) = tabs
        .iter()
        .position(|t| t.is_preview && t.pin_id == pin_id)
    {
        return match mode {
            TabOpenMode::Preview => PinTabAction::FocusExisting(preview_pos),
            TabOpenMode::NewPinnedTab | TabOpenMode::NewPinnedTabBackground => {
                PinTabAction::PromotePreviewAt(preview_pos)
            }
        };
    }

    let metas: Vec<TabMetaState> = tabs
        .iter()
        .map(|t| TabMetaState {
            is_preview: t.is_preview,
        })
        .collect();
    match resolve_tab_open_action(&metas, mode) {
        OpenTabAction::ReplacePreviewAt(idx) => PinTabAction::ReplacePreviewAt(idx),
        OpenTabAction::AppendNew { is_preview } => PinTabAction::AppendNew { is_preview },
    }
}

pub fn apply_open_pin_preview_or_new<T>(
    tabs: &mut Vec<(String, bool, T)>,
    active_idx: Option<usize>,
    pin_id: &str,
    mode: TabOpenMode,
    make_item: impl FnOnce(bool) -> T,
) -> Option<usize> {
    let lookup: Vec<TabLookupMeta<'_>> = tabs
        .iter()
        .map(|(id, is_preview, _)| TabLookupMeta {
            pin_id: id.as_str(),
            is_preview: *is_preview,
            is_locked: false,
        })
        .collect();
    match resolve_pin_open_decision(&lookup, pin_id, mode) {
        PinTabAction::FocusExisting(pos) => next_active_tab_after_open(active_idx, pos, mode),
        PinTabAction::PromotePreviewAt(pos) => {
            tabs[pos].1 = false;
            next_active_tab_after_open(active_idx, pos, mode)
        }
        PinTabAction::ReplacePreviewAt(idx) => {
            tabs[idx] = (pin_id.to_string(), true, make_item(true));
            next_active_tab_after_open(active_idx, idx, mode)
        }
        PinTabAction::AppendNew { is_preview } => {
            tabs.push((pin_id.to_string(), is_preview, make_item(is_preview)));
            let opened_idx = tabs.len() - 1;
            next_active_tab_after_open(active_idx, opened_idx, mode)
        }
    }
}

pub fn reorder_tabs_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    from: usize,
    to: usize,
) -> Option<usize> {
    if from >= items.len() || to >= items.len() || from == to {
        return active_idx;
    }
    let moved = items.remove(from);
    items.insert(to, moved);

    active_idx.map(|cur| {
        if cur == from {
            to
        } else if from < cur && cur <= to {
            cur - 1
        } else if to <= cur && cur < from {
            cur + 1
        } else {
            cur
        }
    })
}

pub fn retain_tab_idx_preserving_locked<T>(
    items: &mut Vec<T>,
    keep_idx: usize,
    is_locked: impl Fn(&T) -> bool,
) -> Option<usize> {
    if keep_idx >= items.len() {
        return None;
    }
    let mut kept_target_pos = None;
    let mut retained = Vec::with_capacity(items.len());
    for (idx, item) in items.drain(..).enumerate() {
        if idx == keep_idx || is_locked(&item) {
            if idx == keep_idx {
                kept_target_pos = Some(retained.len());
            }
            retained.push(item);
        }
    }
    *items = retained;
    kept_target_pos
}

pub fn retain_only_tab_idx<T>(items: &mut Vec<T>, keep_idx: usize) -> Option<usize> {
    retain_tab_idx_preserving_locked(items, keep_idx, |_| false)
}

pub fn close_tabs_to_left_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pivot_idx: usize,
    is_locked: impl Fn(&T) -> bool,
) -> Option<usize> {
    if items.is_empty() || pivot_idx >= items.len() {
        return active_idx;
    }
    let mut next_active = None;
    let mut retained = Vec::with_capacity(items.len());
    for (idx, item) in items.drain(..).enumerate() {
        let keep = idx >= pivot_idx || is_locked(&item);
        if keep {
            if active_idx == Some(idx) {
                next_active = Some(retained.len());
            }
            retained.push(item);
        }
    }
    *items = retained;
    if next_active.is_some() {
        next_active
    } else if items.is_empty() {
        None
    } else {
        active_idx.map(|cur| cur.min(items.len() - 1))
    }
}

pub fn close_tabs_to_right_preserving_locked<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pivot_idx: usize,
    is_locked: impl Fn(&T) -> bool,
) -> Option<usize> {
    if items.is_empty() || pivot_idx >= items.len() {
        return active_idx;
    }
    let mut next_active = None;
    let mut retained = Vec::with_capacity(items.len());
    for (idx, item) in items.drain(..).enumerate() {
        let keep = idx <= pivot_idx || is_locked(&item);
        if keep {
            if active_idx == Some(idx) {
                next_active = Some(retained.len());
            }
            retained.push(item);
        }
    }
    *items = retained;
    if next_active.is_some() {
        next_active
    } else if items.is_empty() {
        None
    } else {
        Some(pivot_idx.min(items.len() - 1))
    }
}

pub fn close_tabs_to_right_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pivot_idx: usize,
) -> Option<usize> {
    close_tabs_to_right_preserving_locked(items, active_idx, pivot_idx, |_| false)
}

pub fn close_duplicate_tabs_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pin_id_of: impl Fn(&T) -> &str,
) -> Option<usize> {
    if items.len() <= 1 {
        return active_idx;
    }
    let mut seen: HashSet<String> = HashSet::new();
    let mut retained = Vec::with_capacity(items.len());
    let mut retained_ids: Vec<String> = Vec::with_capacity(items.len());
    let active_pin_id = active_idx
        .and_then(|i| items.get(i))
        .map(|t| pin_id_of(t).to_string());
    let mut next_active = None;

    for (idx, item) in items.drain(..).enumerate() {
        let id = pin_id_of(&item).to_string();
        if seen.insert(id.clone()) {
            if active_idx == Some(idx) {
                next_active = Some(retained.len());
            }
            retained_ids.push(id);
            retained.push(item);
        }
    }

    if next_active.is_none() {
        if let Some(target_id) = active_pin_id {
            next_active = retained_ids.iter().position(|id| id == &target_id);
        }
    }
    *items = retained;
    if next_active.is_some() {
        next_active
    } else if items.is_empty() {
        None
    } else {
        active_idx.map(|cur| cur.min(items.len() - 1))
    }
}

pub fn cycle_tab_index(active_idx: Option<usize>, total_tabs: usize, step: isize) -> Option<usize> {
    if total_tabs == 0 {
        return None;
    }
    if total_tabs == 1 {
        return Some(0);
    }
    let cur = active_idx.unwrap_or(0).min(total_tabs - 1) as isize;
    Some((cur + step).rem_euclid(total_tabs as isize) as usize)
}

pub fn select_tab_shortcut_index(total_tabs: usize, slot_1_based: usize) -> Option<usize> {
    if total_tabs == 0 || slot_1_based == 0 {
        return None;
    }
    if slot_1_based >= 9 {
        Some(total_tabs - 1)
    } else {
        let idx = slot_1_based - 1;
        (idx < total_tabs).then_some(idx)
    }
}

pub fn locked_boundary_insert_index<T>(
    tabs: &[T],
    raw_idx: usize,
    want_locked: bool,
    is_locked: impl Fn(&T) -> bool,
) -> usize {
    let locked_count = tabs.iter().take_while(|t| is_locked(t)).count();
    if want_locked {
        raw_idx.min(locked_count)
    } else {
        raw_idx.clamp(locked_count, tabs.len())
    }
}

pub fn enforce_locked_tab_order<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    is_locked: impl Fn(&T) -> bool,
) -> Option<usize> {
    if items.is_empty() {
        return None;
    }
    let mut locked = Vec::new();
    let mut unlocked = Vec::new();
    let active_was_locked = active_idx.and_then(|i| items.get(i)).map(&is_locked);
    let mut locked_pos = None;
    let mut unlocked_pos = None;

    for (idx, item) in items.drain(..).enumerate() {
        let item_locked = is_locked(&item);
        if item_locked {
            if active_idx == Some(idx) {
                locked_pos = Some(locked.len());
            }
            locked.push(item);
        } else {
            if active_idx == Some(idx) {
                unlocked_pos = Some(unlocked.len());
            }
            unlocked.push(item);
        }
    }
    let locked_len = locked.len();
    items.extend(locked);
    items.extend(unlocked);
    match active_was_locked {
        Some(true) => locked_pos,
        Some(false) => unlocked_pos.map(|p| locked_len + p),
        None => None,
    }
}

pub fn clamp_reorder_destination<T>(
    items: &[T],
    from: usize,
    to: usize,
    is_locked: impl Fn(&T) -> bool,
) -> usize {
    let Some(moving) = items.get(from) else {
        return to;
    };
    let locked_count = items.iter().take_while(|t| is_locked(t)).count();
    if is_locked(moving) {
        to.min(locked_count.saturating_sub(1))
    } else {
        to.clamp(locked_count, items.len().saturating_sub(1))
    }
}

pub fn resolve_active_tab_index_with_saved(
    open_tabs: &[OpenPinTab],
    saved_active_idx: Option<usize>,
    active_pin_id: Option<&str>,
) -> Option<usize> {
    if open_tabs.is_empty() {
        return None;
    }
    if let Some(idx) = saved_active_idx {
        if let Some(tab) = open_tabs.get(idx) {
            if active_pin_id.is_none_or(|id| tab.pin.id == id) {
                return Some(idx);
            }
        }
    }
    resolve_active_tab_index(open_tabs, active_pin_id)
}

pub fn resolve_active_tab_index(
    open_tabs: &[OpenPinTab],
    active_pin_id: Option<&str>,
) -> Option<usize> {
    if open_tabs.is_empty() {
        return None;
    }
    if let Some(pin_id) = active_pin_id {
        if let Some(idx) = open_tabs.iter().position(|t| t.pin.id == pin_id) {
            return Some(idx);
        }
    }
    Some(0)
}

pub async fn execute_pin_save<F>(
    src: Option<PathBuf>,
    prompt_future: F,
    rt: tokio::runtime::Handle,
) -> anyhow::Result<SavePinOutcome>
where
    F: Future<Output = anyhow::Result<Option<PathBuf>>>,
{
    let Some(src_path) = src else {
        return Ok(SavePinOutcome::MissingSource);
    };
    let Some(dest_path) = prompt_future.await? else {
        return Ok(SavePinOutcome::Cancelled);
    };
    let dest_for_copy = dest_path.clone();
    rt.spawn(async move {
        tokio::fs::copy(&src_path, &dest_for_copy).await?;
        Ok::<_, anyhow::Error>(())
    })
    .await??;

    Ok(SavePinOutcome::Saved(dest_path))
}

pub fn pin_save_status_message(result: &anyhow::Result<SavePinOutcome>) -> Option<String> {
    match result {
        Ok(SavePinOutcome::Saved(dest)) => {
            let name = dest
                .file_name()
                .and_then(|n| n.to_str())
                .unwrap_or("файл");
            Some(format!("Сохранено: {}", name))
        }
        Ok(SavePinOutcome::Cancelled) => None,
        Ok(SavePinOutcome::MissingSource) => Some("Изображение ещё не загружено".to_string()),
        Err(e) => Some(format!("Ошибка сохранения: {}", e)),
    }
}

pub fn next_active_tab_after_close(tab_count_after_remove: usize, closed_idx: usize) -> Option<usize> {
    if tab_count_after_remove == 0 {
        None
    } else {
        Some(closed_idx.min(tab_count_after_remove - 1))
    }
}

pub fn should_reuse_preview_as_original(pin: &PinData, preview_path: Option<&PathBuf>) -> bool {
    preview_path.is_some() && (pin.orig_url.trim().is_empty() || pin.orig_url == pin.preview_url)
}
