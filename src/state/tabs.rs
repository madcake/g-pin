use super::PinterestApp;
use crate::cache::CacheBucket;
use crate::models::{ClosedTabEntry, OpenPinTab, PinData, PinRecsSource, SavedTabState};
use crate::ui::recs_grid::{RECS_GRID_COLS, build_recs_grid_areas_for_panel_width};
use gpui_kit::component::grid_layout::GridLayoutState;
use gpui_kit::{AppContext as _, Context, Pixels, Point, ScrollHandle, ScrollStrategy};
use std::collections::HashSet;
use std::future::Future;
use std::path::{Path, PathBuf};

const MAX_CLOSED_TABS_HISTORY: usize = 20;

const PIN_RECS_PAGE_SIZE: usize = 25;
pub const MIN_ZOOM: f32 = 0.5;
pub const MAX_ZOOM: f32 = 8.0;
const DEFAULT_FALLBACK_ASPECT: f32 = 1.4;
const ZOOM_LERP_RATE_PER_SEC: f32 = 18.0;
const ZOOM_SETTLE_EPSILON: f32 = 0.002;
const PAN_SETTLE_EPSILON: f32 = 0.5;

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
    last_save_dir: Option<&Path>,
) -> (PathBuf, String) {
    let dir = last_save_dir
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
    /// Одиночный клик / навигация: обновляет текущий preview-таб (не плодит вкладки)
    Preview,
    /// Двойной щелчок по пину: создаёт новую закреплённую вкладку и переключается на неё
    NewPinnedTab,
    /// СКМ или CMD+ЛКМ (Ctrl+ЛКМ на Linux/Windows): создаёт новую закреплённую вкладку в фоне, без переключения
    NewPinnedTabBackground,
}

impl TabOpenMode {
    pub fn should_activate(self) -> bool {
        !matches!(self, TabOpenMode::NewPinnedTabBackground)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OpenTabAction {
    /// Заменить содержимое существующего preview-таба по индексу
    ReplacePreviewAt(usize),
    /// Создать новую вкладку в конце списка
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

/// Определяет, куда должен быть открыт пин:
/// - При `Preview`: если уже есть открытый закреплённый таб с таким же пином, он активируется;
///   иначе, если есть текущий `preview`-таб, заменяет его; иначе создаёт новый `preview`-таб.
/// - При `NewPinnedTab` (двойной щелчок по пину) / `NewPinnedTabBackground` (СКМ или CMD+ЛКМ):
///   всегда создаёт новую закреплённую вкладку.
pub fn resolve_tab_open_action(
    tabs: &[TabMetaState],
    mode: TabOpenMode,
) -> OpenTabAction {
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

/// Вычисляет новый `active_tab_idx` после открытия вкладки по индексу `opened_idx`.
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

/// Разрешает действие открытия пина с учётом дедупликации уже открытых вкладок
/// и защиты от двойной вкладки `[preview X, pinned X]` при двойном щелчке.
pub fn resolve_pin_open_decision(
    tabs: &[TabLookupMeta<'_>],
    pin_id: &str,
    mode: TabOpenMode,
) -> PinTabAction {
    // 1. Закреплённый (locked или обычный non-preview) таб с таким pin_id уже открыт -> не плодим дубль
    if let Some(pos) = tabs
        .iter()
        .position(|t| !t.is_preview && t.pin_id == pin_id)
    {
        return PinTabAction::FocusExisting(pos);
    }

    // 2. Preview-таб с этим же пином уже открыт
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

    // 3. Обычное открытие: замена preview или добавление новой вкладки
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

/// Чистая модель списка вкладок (без GPUI `Entity`), применяющая те же правила,
/// что и `PinterestApp::open_pin_with_mode` / `duplicate_tab` / `pin_tab` / `reorder_tabs`.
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

/// Перемещает элемент с позиции `from` в позицию `to` и возвращает новый активный индекс.
pub fn reorder_tabs_vec<T>(items: &mut Vec<T>, active_idx: Option<usize>, from: usize, to: usize) -> Option<usize> {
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

/// Возвращает новый активный индекс после закрытия всех вкладок, кроме `keep_idx`
/// и защищённых вкладок (`is_locked == true`).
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

/// Возвращает новый активный индекс после закрытия всех вкладок, кроме `keep_idx`.
pub fn retain_only_tab_idx<T>(items: &mut Vec<T>, keep_idx: usize) -> Option<usize> {
    retain_tab_idx_preserving_locked(items, keep_idx, |_| false)
}

/// Закрывает незафиксированные вкладки слева от `pivot_idx` и корректирует активный индекс.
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

/// Закрывает вкладки справа от `pivot_idx` (сохраняя `is_locked`) и корректирует активный индекс.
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

/// Возвращает новый активный индекс после закрытия всех вкладок справа от `pivot_idx`.
pub fn close_tabs_to_right_vec<T>(
    items: &mut Vec<T>,
    active_idx: Option<usize>,
    pivot_idx: usize,
) -> Option<usize> {
    close_tabs_to_right_preserving_locked(items, active_idx, pivot_idx, |_| false)
}

/// Закрывает дубликаты вкладок по `pin_id`, оставляя первое вхождение (предпочитая закреплённую/активную).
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
    let active_pin_id = active_idx.and_then(|i| items.get(i)).map(|t| pin_id_of(t).to_string());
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

/// Вычисляет индекс вкладки при циклическом переключении (`step = +1` / `-1`).
pub fn cycle_tab_index(
    active_idx: Option<usize>,
    total_tabs: usize,
    step: isize,
) -> Option<usize> {
    if total_tabs == 0 {
        return None;
    }
    if total_tabs == 1 {
        return Some(0);
    }
    let cur = active_idx.unwrap_or(0).min(total_tabs - 1) as isize;
    Some((cur + step).rem_euclid(total_tabs as isize) as usize)
}

/// Вычисляет индекс вкладки для шортката `Cmd/Ctrl + 1..9` (`slot = 9` -> последняя вкладка).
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

/// Находит индекс восстановления вкладки при смешении locked и обычных вкладок.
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

/// Поддерживает инвариант: все `is_locked` вкладки располагаются блоком слева.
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

/// Сбрасывает `selected_index` после завершения перестановки, если `target` пересекает границу locked/unlocked.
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

pub fn resolve_active_tab_index(open_tabs: &[OpenPinTab], active_pin_id: Option<&str>) -> Option<usize> {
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

pub fn compute_next_zoom(current_zoom: f32, delta: f32, reset_to: Option<f32>) -> f32 {
    if let Some(exact) = reset_to {
        exact.clamp(MIN_ZOOM, MAX_ZOOM)
    } else {
        (current_zoom + delta).clamp(MIN_ZOOM, MAX_ZOOM)
    }
}

/// Плавно интерполирует `zoom`, `pan_x` и `pan_y` к целевым значениям на основе `dt_secs`
/// по экспоненциальному затуханию (`1 - e^(-rate * dt)`), независимому от частоты кадров.
/// Возвращает `true`, если анимация ещё продолжается и нужен следующий кадр.
pub fn step_smooth_zoom(
    zoom: &mut f32,
    target_zoom: f32,
    pan_x: &mut f32,
    target_pan_x: f32,
    pan_y: &mut f32,
    target_pan_y: f32,
    dt_secs: f32,
) -> bool {
    let dt = dt_secs.clamp(0.0, 0.05);
    let alpha = if dt <= 0.0 {
        0.0
    } else {
        1.0 - (-ZOOM_LERP_RATE_PER_SEC * dt).exp()
    };

    *zoom += (target_zoom - *zoom) * alpha;
    *pan_x += (target_pan_x - *pan_x) * alpha;
    *pan_y += (target_pan_y - *pan_y) * alpha;

    let zoom_done = (target_zoom - *zoom).abs() < ZOOM_SETTLE_EPSILON;
    let pan_done = (target_pan_x - *pan_x).abs() < PAN_SETTLE_EPSILON
        && (target_pan_y - *pan_y).abs() < PAN_SETTLE_EPSILON;

    if zoom_done && pan_done {
        *zoom = target_zoom;
        *pan_x = target_pan_x;
        *pan_y = target_pan_y;
        false
    } else {
        true
    }
}

const DEFAULT_VIEWPORT_WIDTH: f32 = 620.0;
const DEFAULT_VIEWPORT_HEIGHT: f32 = 540.0;

pub fn fit_image_size(
    viewport_width: f32,
    viewport_height: f32,
    image_size: Option<(u32, u32)>,
) -> (f32, f32) {
    let vw = viewport_width.max(1.0);
    let vh = viewport_height.max(1.0);
    let (img_w, img_h) = match image_size {
        Some((w, h)) if w > 0 && h > 0 => (w as f32, h as f32),
        _ => (1000.0, 1000.0 * DEFAULT_FALLBACK_ASPECT),
    };
    let scale = (vw / img_w).min(vh / img_h);
    ((img_w * scale).max(1.0), (img_h * scale).max(1.0))
}

pub fn rendered_image_size(
    zoom: f32,
    viewport_width: f32,
    viewport_height: f32,
    image_size: Option<(u32, u32)>,
) -> (f32, f32) {
    let (fit_w, fit_h) = fit_image_size(viewport_width, viewport_height, image_size);
    (fit_w * zoom, fit_h * zoom)
}

pub fn image_top_left_in_viewport(
    rendered_w: f32,
    rendered_h: f32,
    pan_x: f32,
    pan_y: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32) {
    (
        (viewport_width - rendered_w) * 0.5 + pan_x,
        (viewport_height - rendered_h) * 0.5 + pan_y,
    )
}

pub fn can_pan_image_in_viewport(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
) -> bool {
    let (rw, rh) = rendered_image_size(zoom, viewport_width, viewport_height, image_size);
    rw > viewport_width + 1.0 || rh > viewport_height + 1.0
}

pub fn native_1to1_zoom_for_image(
    orig_image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
    scale_factor: f32,
) -> Option<f32> {
    let (img_w, img_h) = orig_image_size.filter(|&(w, h)| w > 0 && h > 0)?;
    if viewport_width <= 0.0 || viewport_height <= 0.0 {
        return None;
    }
    let (fit_w, _) = fit_image_size(viewport_width, viewport_height, Some((img_w, img_h)));
    let logical_native_w = img_w as f32 / scale_factor.max(1.0);
    Some((logical_native_w / fit_w.max(1.0)).clamp(MIN_ZOOM, MAX_ZOOM))
}

pub fn is_zoom_above_native(
    zoom: f32,
    orig_image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
    scale_factor: f32,
) -> bool {
    let Some((img_w, _)) = orig_image_size.filter(|&(w, h)| w > 0 && h > 0) else {
        return false;
    };
    if viewport_width <= 0.0 || viewport_height <= 0.0 {
        return false;
    }
    let (rw, _) = rendered_image_size(zoom, viewport_width, viewport_height, orig_image_size);
    let logical_native_w = img_w as f32 / scale_factor.max(1.0);
    rw > logical_native_w + 1.0
}

/// Вычисляет целевые `(pan_x, pan_y)` (смещение от центра) при смене масштаба `old_zoom -> new_zoom`,
/// удерживая точку под курсором (в локальных координатах viewport) на том же месте изображения.
#[allow(clippy::too_many_arguments)]
pub fn compute_focal_pan_after_zoom(
    old_zoom: f32,
    new_zoom: f32,
    pan_x: f32,
    pan_y: f32,
    cursor_local: Option<(f32, f32)>,
    image_size: Option<(u32, u32)>,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32) {
    let (old_rw, old_rh) =
        rendered_image_size(old_zoom.max(MIN_ZOOM), viewport_width, viewport_height, image_size);
    let (new_rw, new_rh) =
        rendered_image_size(new_zoom.max(MIN_ZOOM), viewport_width, viewport_height, image_size);
    let (fx, fy) = cursor_local.unwrap_or((viewport_width * 0.5, viewport_height * 0.5));
    let (old_left, old_top) = image_top_left_in_viewport(
        old_rw,
        old_rh,
        pan_x,
        pan_y,
        viewport_width,
        viewport_height,
    );
    let ratio_x = new_rw / old_rw.max(1.0);
    let ratio_y = new_rh / old_rh.max(1.0);
    let next_left = fx - (fx - old_left) * ratio_x;
    let next_top = fy - (fy - old_top) * ratio_y;
    let next_pan_x = next_left - (viewport_width - new_rw) * 0.5;
    let next_pan_y = next_top - (viewport_height - new_rh) * 0.5;

    compute_clamped_pan_in_viewport(
        new_zoom,
        image_size,
        next_pan_x,
        next_pan_y,
        viewport_width,
        viewport_height,
    )
}

pub fn compute_clamped_pan_in_viewport(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    pan_x: f32,
    pan_y: f32,
    viewport_width: f32,
    viewport_height: f32,
) -> (f32, f32) {
    let (rw, rh) = rendered_image_size(zoom, viewport_width, viewport_height, image_size);
    let max_x = ((rw - viewport_width) * 0.5).max(0.0);
    let max_y = ((rh - viewport_height) * 0.5).max(0.0);
    (pan_x.clamp(-max_x, max_x), pan_y.clamp(-max_y, max_y))
}

pub fn compute_clamped_pan(
    zoom: f32,
    image_size: Option<(u32, u32)>,
    pan_x: f32,
    pan_y: f32,
) -> (f32, f32) {
    compute_clamped_pan_in_viewport(
        zoom,
        image_size,
        pan_x,
        pan_y,
        DEFAULT_VIEWPORT_WIDTH,
        DEFAULT_VIEWPORT_HEIGHT,
    )
}

pub fn next_active_tab_after_close(tab_count_after_remove: usize, closed_idx: usize) -> Option<usize> {
    if tab_count_after_remove == 0 {
        None
    } else {
        Some(closed_idx.min(tab_count_after_remove - 1))
    }
}

pub fn append_unique_recommendations(
    recommendations: &mut Vec<(PinData, Option<PathBuf>)>,
    incoming: Vec<(PinData, Option<PathBuf>)>,
    source_pin_id: &str,
) {
    for (p, path) in incoming {
        if p.id != source_pin_id
            && !recommendations
                .iter()
                .any(|(existing, _)| existing.id == p.id)
        {
            recommendations.push((p, path));
        }
    }
}

pub fn should_reuse_preview_as_original(pin: &PinData, preview_path: Option<&PathBuf>) -> bool {
    preview_path.is_some() && (pin.orig_url.trim().is_empty() || pin.orig_url == pin.preview_url)
}

impl PinterestApp {
    fn sync_feed_selection_with_active_tab(&mut self) {
        let Some(active_pin_id) = self
            .active_tab_idx
            .and_then(|idx| self.open_tabs.get(idx))
            .map(|t| t.pin.id.as_str())
        else {
            return;
        };
        if let Some(feed_idx) = self
            .feed_items
            .iter()
            .position(|entry| entry.pin.id == active_pin_id)
        {
            self.selected_feed_idx = Some(feed_idx);
        }
    }

    fn scroll_active_tab_into_view(&self) {
        if let Some(idx) = self.active_tab_idx {
            if idx < self.open_tabs.len() {
                self.tab_bar_scroll.scroll_to_item(idx);
            }
        }
    }

    fn record_closed_tabs(&mut self, removed: impl IntoIterator<Item = (usize, OpenPinTab)>) {
        for (original_index, tab) in removed {
            self.closed_tabs.push(ClosedTabEntry {
                pin: tab.pin,
                is_board_pin: tab.is_board_pin,
                is_locked: tab.is_locked,
                original_index,
                zoom: tab.target_zoom,
                pan_x: tab.target_pan_x,
                pan_y: tab.target_pan_y,
            });
        }
        if self.closed_tabs.len() > MAX_CLOSED_TABS_HISTORY {
            let excess = self.closed_tabs.len() - MAX_CLOSED_TABS_HISTORY;
            self.closed_tabs.drain(0..excess);
        }
    }

    fn build_restored_tab(
        &self,
        saved: SavedTabState,
        cx: &mut Context<Self>,
    ) -> OpenPinTab {
        let pin = saved.pin;
        let is_board_pin = saved.is_board_pin || self.cache.is_board_pin_cached(&pin);
        let preview_path = self.cache.existing_cached_image(&pin.preview_url);
        let orig_path = if !pin.orig_url.trim().is_empty() {
            self.cache.existing_cached_image(&pin.orig_url)
        } else {
            None
        }
        .or_else(|| {
            if should_reuse_preview_as_original(&pin, preview_path.as_ref()) {
                preview_path.clone()
            } else {
                None
            }
        });
        let orig_dims = orig_path
            .as_deref()
            .and_then(|p| image::image_dimensions(p).ok())
            .or(pin.orig_size);
        let image_size = orig_dims.or_else(|| {
            preview_path
                .as_deref()
                .and_then(|p| image::image_dimensions(p).ok())
        });
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });
        let clamped_zoom = saved.zoom.clamp(MIN_ZOOM, MAX_ZOOM);
        let (safe_pan_x, safe_pan_y) = if clamped_zoom <= 1.0 {
            (0.0, 0.0)
        } else {
            (saved.pan_x, saved.pan_y)
        };

        OpenPinTab {
            pin,
            is_preview: saved.is_preview && !saved.is_locked,
            is_board_pin,
            is_locked: saved.is_locked,
            preview_path,
            orig_path,
            image_size,
            orig_image_size: orig_dims,
            is_loading_orig: false,
            zoom: clamped_zoom,
            target_zoom: clamped_zoom,
            pan_x: safe_pan_x,
            target_pan_x: safe_pan_x,
            pan_y: safe_pan_y,
            target_pan_y: safe_pan_y,
            zoom_anim_last_tick_ms: None,
            drag_anchor: None,
            recommendations: Vec::new(),
            recs_grid_state,
            recs_scroll_handle: ScrollHandle::new(),
            rec_bookmark: None,
            rec_source: PinRecsSource::RelatedPinFeed,
            is_loading_recs: false,
            recs_error: None,
        }
    }

    pub fn restore_open_pins(
        &mut self,
        pins: Vec<PinData>,
        active_pin_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.restore_open_tabs(Vec::new(), pins, None, active_pin_id, cx);
    }

    pub fn restore_open_tabs(
        &mut self,
        saved_tabs: Vec<SavedTabState>,
        legacy_pins: Vec<PinData>,
        saved_active_idx: Option<usize>,
        active_pin_id: Option<&str>,
        cx: &mut Context<Self>,
    ) {
        self.open_tabs.clear();
        if !saved_tabs.is_empty() {
            for saved in saved_tabs {
                let tab = self.build_restored_tab(saved, cx);
                self.open_tabs.push(tab);
            }
        } else {
            for pin in legacy_pins {
                if self.open_tabs.iter().any(|t| t.pin.id == pin.id) {
                    continue;
                }
                let tab = self.build_restored_tab(
                    SavedTabState {
                        pin,
                        is_preview: false,
                        is_board_pin: false,
                        is_locked: false,
                        zoom: 1.0,
                        pan_x: 0.0,
                        pan_y: 0.0,
                    },
                    cx,
                );
                self.open_tabs.push(tab);
            }
        }
        let resolved_active =
            resolve_active_tab_index_with_saved(&self.open_tabs, saved_active_idx, active_pin_id);
        self.active_tab_idx =
            enforce_locked_tab_order(&mut self.open_tabs, resolved_active, |t| t.is_locked);
        self.scroll_active_tab_into_view();
        self.sync_feed_selection_with_active_tab();
        cx.notify();
    }

    pub fn load_active_tab_if_needed(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let Some(client) = self.client.clone() else {
            return;
        };

        let pin = tab.pin.clone();
        let pin_id = pin.id.clone();
        let orig_bucket = if tab.is_board_pin {
            CacheBucket::BoardPins
        } else {
            CacheBucket::General
        };
        let needs_orig = tab.orig_path.is_none()
            && !tab.is_loading_orig
            && !should_reuse_preview_as_original(&pin, tab.preview_path.as_ref());
        let needs_recs = tab.recommendations.is_empty() && !tab.is_loading_recs;

        if needs_orig {
            tab.is_loading_orig = true;
            let client_orig = client.clone();
            let rt_orig = self.rt.clone();
            let pin_id_orig = pin_id.clone();
            let orig_url = pin.orig_url.clone();

            cx.spawn(async move |this, cx| {
                let orig_res = rt_orig
                    .spawn(async move {
                        let path = client_orig
                            .download_cached_image_in(orig_bucket, &orig_url)
                            .await
                            .ok()?;
                        let dims = image::image_dimensions(&path).ok();
                        Some((path, dims))
                    })
                    .await
                    .unwrap_or(None);

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id_orig) {
                        if let Some((path, dims)) = orig_res {
                            t.orig_path = Some(path);
                            if let Some(dims) = dims {
                                t.image_size = Some(dims);
                                t.orig_image_size = Some(dims);
                            }
                        }
                        t.is_loading_orig = false;
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if needs_recs {
            tab.is_loading_recs = true;
            let rt_recs = self.rt.clone();
            let pin_for_recs = pin;
            let pin_id_recs = pin_id;

            cx.spawn(async move |this, cx| {
                let recs_res = rt_recs
                    .spawn(async move {
                        let (pins, bm, source) = client
                            .pin_recommendations_initial(&pin_for_recs, PIN_RECS_PAGE_SIZE)
                            .await?;
                        let items = client.download_pin_previews(pins).await;
                        Ok::<_, anyhow::Error>((items, bm, source))
                    })
                    .await;

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id_recs) {
                        t.is_loading_recs = false;
                        match recs_res {
                            Ok(Ok((items, bm, source))) => {
                                t.recommendations = items;
                                t.rec_bookmark = bm;
                                t.rec_source = source;
                                t.recs_error = None;
                                let areas = build_recs_grid_areas_for_panel_width(
                                &t.recommendations,
                                state.recs_panel_width,
                            );
                                t.recs_grid_state.update(cx, |grid, cx| {
                                    grid.set_areas(areas, cx);
                                });
                            }
                            Ok(Err(e)) => {
                                t.recs_error = Some(e.to_string());
                            }
                            Err(e) => {
                                t.recs_error = Some(format!("Сбой задачи: {}", e));
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if needs_orig || needs_recs {
            cx.notify();
        }
    }

    pub fn set_active_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.open_tabs.len() {
            return;
        }
        self.active_tab_idx = Some(idx);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn pin_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if let Some(tab) = self.open_tabs.get_mut(idx) {
            if tab.is_preview {
                tab.is_preview = false;
                self.persist_state();
                cx.notify();
            }
        }
    }

    pub fn toggle_lock_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        tab.is_locked = !tab.is_locked;
        if tab.is_locked {
            tab.is_preview = false;
        }
        self.active_tab_idx =
            enforce_locked_tab_order(&mut self.open_tabs, self.active_tab_idx, |t| t.is_locked);
        self.scroll_active_tab_into_view();
        self.persist_state();
        cx.notify();
    }

    pub fn reveal_tab_pin_in_feed(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(pin_id) = self.open_tabs.get(idx).map(|t| t.pin.id.clone()) else {
            return;
        };
        if let Some(feed_idx) = self.feed_items.iter().position(|e| e.pin.id == pin_id) {
            self.selected_feed_idx = Some(feed_idx);
            self.feed_scroll_handle
                .scroll_to_item(feed_idx, ScrollStrategy::Center);
            self.set_status("Пин найден и выделен в ленте");
        } else {
            self.set_status("Этого пина нет в текущей загруженной ленте");
        }
        cx.notify();
    }

    pub fn duplicate_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        let Some(src) = self.open_tabs.get(idx).cloned() else {
            return;
        };
        let recs_grid_state = cx.new(|cx| {
            let areas = build_recs_grid_areas_for_panel_width(
                &src.recommendations,
                self.recs_panel_width,
            );
            let mut grid = GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false);
            grid.set_areas(areas, cx);
            grid
        });

        let cloned_tab = OpenPinTab {
            pin: src.pin.clone(),
            is_preview: false,
            is_board_pin: src.is_board_pin,
            is_locked: false,
            preview_path: src.preview_path.clone(),
            orig_path: src.orig_path.clone(),
            image_size: src.image_size,
            orig_image_size: src.orig_image_size,
            is_loading_orig: src.is_loading_orig,
            zoom: 1.0,
            target_zoom: 1.0,
            pan_x: 0.0,
            target_pan_x: 0.0,
            pan_y: 0.0,
            target_pan_y: 0.0,
            zoom_anim_last_tick_ms: None,
            drag_anchor: None,
            recommendations: src.recommendations.clone(),
            recs_grid_state,
            recs_scroll_handle: ScrollHandle::new(),
            rec_bookmark: src.rec_bookmark.clone(),
            rec_source: src.rec_source.clone(),
            is_loading_recs: false,
            recs_error: src.recs_error.clone(),
        };

        let locked_count = self.open_tabs.iter().take_while(|t| t.is_locked).count();
        let insert_idx = (idx + 1).max(locked_count).min(self.open_tabs.len());
        self.open_tabs.insert(insert_idx, cloned_tab);
        self.active_tab_idx = Some(insert_idx);
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn reorder_tabs(&mut self, from: usize, to: usize, cx: &mut Context<Self>) {
        let clamped_to = clamp_reorder_destination(&self.open_tabs, from, to, |t| t.is_locked);
        let next_active = reorder_tabs_vec(&mut self.open_tabs, self.active_tab_idx, from, clamped_to);
        self.active_tab_idx = next_active;
        self.scroll_active_tab_into_view();
        self.persist_state();
        cx.notify();
    }

    pub fn close_other_tabs(&mut self, keep_idx: usize, cx: &mut Context<Self>) {
        if keep_idx >= self.open_tabs.len() {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx != keep_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            retain_tab_idx_preserving_locked(&mut self.open_tabs, keep_idx, |t| t.is_locked);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_tabs_to_left(&mut self, pivot_idx: usize, cx: &mut Context<Self>) {
        if pivot_idx >= self.open_tabs.len() || pivot_idx == 0 {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx < pivot_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            close_tabs_to_left_vec(&mut self.open_tabs, self.active_tab_idx, pivot_idx, |t| {
                t.is_locked
            });
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_tabs_to_right(&mut self, pivot_idx: usize, cx: &mut Context<Self>) {
        if pivot_idx >= self.open_tabs.len() {
            return;
        }
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if idx > pivot_idx && !tab.is_locked {
                closed.push((idx, tab.clone()));
            }
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx = close_tabs_to_right_preserving_locked(
            &mut self.open_tabs,
            self.active_tab_idx,
            pivot_idx,
            |t| t.is_locked,
        );
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_duplicate_tabs(&mut self, cx: &mut Context<Self>) {
        let mut seen = HashSet::new();
        let mut closed = Vec::new();
        for (idx, tab) in self.open_tabs.iter().enumerate() {
            if !seen.insert(tab.pin.id.clone()) {
                closed.push((idx, tab.clone()));
            }
        }
        if closed.is_empty() {
            return;
        }
        self.record_closed_tabs(closed);
        self.active_tab_idx =
            close_duplicate_tabs_vec(&mut self.open_tabs, self.active_tab_idx, |t| t.pin.id.as_str());
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_all_tabs(&mut self, cx: &mut Context<Self>) {
        let unlocked_closed: Vec<(usize, OpenPinTab)> = self
            .open_tabs
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.is_locked)
            .map(|(idx, t)| (idx, t.clone()))
            .collect();
        self.record_closed_tabs(unlocked_closed);
        self.open_tabs.retain(|t| t.is_locked);
        self.active_tab_idx = if self.open_tabs.is_empty() {
            None
        } else {
            Some(0)
        };
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn reopen_closed_tab(&mut self, cx: &mut Context<Self>) {
        let Some(entry) = self.closed_tabs.pop() else {
            return;
        };
        if let Some(existing_idx) = self
            .open_tabs
            .iter()
            .position(|t| t.pin.id == entry.pin.id)
        {
            self.set_active_tab(existing_idx, cx);
            return;
        }
        let tab = self.build_restored_tab(
            SavedTabState {
                pin: entry.pin,
                is_preview: false,
                is_board_pin: entry.is_board_pin,
                is_locked: entry.is_locked,
                zoom: entry.zoom,
                pan_x: entry.pan_x,
                pan_y: entry.pan_y,
            },
            cx,
        );
        let insert_idx = locked_boundary_insert_index(
            &self.open_tabs,
            entry.original_index,
            entry.is_locked,
            |t| t.is_locked,
        );
        self.open_tabs.insert(insert_idx, tab);
        self.set_active_tab(insert_idx, cx);
    }

    pub fn purge_tabs_for_deleted_pin(&mut self, pin_id: &str, cx: &mut Context<Self>) {
        let mut removed = false;
        while let Some(pos) = self.open_tabs.iter().position(|t| t.pin.id == pin_id) {
            self.open_tabs.remove(pos);
            self.active_tab_idx = next_active_tab_after_close(self.open_tabs.len(), pos);
            removed = true;
        }
        self.closed_tabs.retain(|e| e.pin.id != pin_id);
        if removed {
            self.sync_feed_selection_with_active_tab();
            self.scroll_active_tab_into_view();
            self.persist_state();
            self.load_active_tab_if_needed(cx);
            cx.notify();
        }
    }

    pub fn open_pin_in_tab(
        &mut self,
        pin: PinData,
        preview_path: Option<PathBuf>,
        is_board_pin: bool,
        cx: &mut Context<Self>,
    ) {
        self.open_pin_with_mode(pin, preview_path, is_board_pin, TabOpenMode::Preview, cx);
    }

    pub fn open_pin_with_mode(
        &mut self,
        pin: PinData,
        preview_path: Option<PathBuf>,
        is_board_pin: bool,
        mode: TabOpenMode,
        cx: &mut Context<Self>,
    ) {
        let lookup: Vec<TabLookupMeta<'_>> = self
            .open_tabs
            .iter()
            .map(|t| TabLookupMeta {
                pin_id: t.pin.id.as_str(),
                is_preview: t.is_preview,
                is_locked: t.is_locked,
            })
            .collect();
        let decision = resolve_pin_open_decision(&lookup, &pin.id, mode);

        match decision {
            PinTabAction::FocusExisting(pos) => {
                if is_board_pin && !self.open_tabs[pos].is_board_pin {
                    self.open_tabs[pos].is_board_pin = true;
                    if let Some(promoted_preview) =
                        self.cache.promote_image_to_board_pins(&pin.preview_url)
                    {
                        self.open_tabs[pos].preview_path = Some(promoted_preview);
                    }
                    if let Some(promoted_orig) =
                        self.cache.promote_image_to_board_pins(&pin.orig_url)
                    {
                        self.open_tabs[pos].orig_path = Some(promoted_orig);
                    }
                    self.persist_state();
                }
                if mode.should_activate() || self.active_tab_idx.is_none() {
                    self.set_active_tab(pos, cx);
                } else {
                    cx.notify();
                }
                return;
            }
            PinTabAction::PromotePreviewAt(pos) => {
                self.open_tabs[pos].is_preview = false;
                if is_board_pin && !self.open_tabs[pos].is_board_pin {
                    self.open_tabs[pos].is_board_pin = true;
                    if let Some(promoted_preview) =
                        self.cache.promote_image_to_board_pins(&pin.preview_url)
                    {
                        self.open_tabs[pos].preview_path = Some(promoted_preview);
                    }
                    if let Some(promoted_orig) =
                        self.cache.promote_image_to_board_pins(&pin.orig_url)
                    {
                        self.open_tabs[pos].orig_path = Some(promoted_orig);
                    }
                }
                if mode.should_activate() || self.active_tab_idx.is_none() {
                    self.set_active_tab(pos, cx);
                } else {
                    self.persist_state();
                    cx.notify();
                }
                return;
            }
            PinTabAction::ReplacePreviewAt(_) | PinTabAction::AppendNew { .. } => {}
        }

        let action = match decision {
            PinTabAction::ReplacePreviewAt(idx) => OpenTabAction::ReplacePreviewAt(idx),
            PinTabAction::AppendNew { is_preview } => OpenTabAction::AppendNew { is_preview },
            PinTabAction::FocusExisting(_) | PinTabAction::PromotePreviewAt(_) => unreachable!(),
        };

        let orig_bucket = if is_board_pin {
            CacheBucket::BoardPins
        } else {
            CacheBucket::General
        };
        let preview_path = if is_board_pin {
            self.cache
                .promote_image_to_board_pins(&pin.preview_url)
                .or(preview_path)
        } else {
            preview_path
        };
        let cached_orig_path = if !pin.orig_url.trim().is_empty() {
            if is_board_pin {
                self.cache.promote_image_to_board_pins(&pin.orig_url)
            } else {
                self.cache.existing_cached_image(&pin.orig_url)
            }
        } else {
            None
        };
        let reuse_preview_as_orig = cached_orig_path.is_none()
            && should_reuse_preview_as_original(&pin, preview_path.as_ref());
        let initial_orig_path = cached_orig_path.or_else(|| {
            if reuse_preview_as_orig {
                preview_path.clone()
            } else {
                None
            }
        });
        let needs_orig_download = initial_orig_path.is_none();
        let orig_dims = initial_orig_path
            .as_deref()
            .and_then(|p| image::image_dimensions(p).ok())
            .or(pin.orig_size);
        let initial_size = orig_dims.or_else(|| {
            preview_path
                .as_deref()
                .and_then(|p| image::image_dimensions(p).ok())
        });
        let recs_grid_state = cx.new(|cx| {
            GridLayoutState::new(cx)
                .cols(RECS_GRID_COLS)
                .draggable(false)
                .resizable(false)
        });

        let locked_count = self.open_tabs.iter().take_while(|t| t.is_locked).count();
        let should_fetch_recs_now = mode.should_activate() || self.active_tab_idx.is_none();

        let tab_idx = match action {
            OpenTabAction::ReplacePreviewAt(replace_idx) => {
                let new_tab = OpenPinTab {
                    pin: pin.clone(),
                    is_preview: true,
                    is_board_pin,
                    is_locked: false,
                    preview_path,
                    orig_path: initial_orig_path,
                    image_size: initial_size,
                    orig_image_size: orig_dims,
                    is_loading_orig: needs_orig_download,
                    zoom: 1.0,
                    target_zoom: 1.0,
                    pan_x: 0.0,
                    target_pan_x: 0.0,
                    pan_y: 0.0,
                    target_pan_y: 0.0,
                    zoom_anim_last_tick_ms: None,
                    drag_anchor: None,
                    recommendations: Vec::new(),
                    recs_grid_state,
                    recs_scroll_handle: ScrollHandle::new(),
                    rec_bookmark: None,
                    rec_source: PinRecsSource::RelatedPinFeed,
                    is_loading_recs: should_fetch_recs_now,
                    recs_error: None,
                };
                self.open_tabs[replace_idx] = new_tab;
                replace_idx
            }
            OpenTabAction::AppendNew { is_preview } => {
                let new_tab = OpenPinTab {
                    pin: pin.clone(),
                    is_preview,
                    is_board_pin,
                    is_locked: false,
                    preview_path,
                    orig_path: initial_orig_path,
                    image_size: initial_size,
                    orig_image_size: orig_dims,
                    is_loading_orig: needs_orig_download,
                    zoom: 1.0,
                    target_zoom: 1.0,
                    pan_x: 0.0,
                    target_pan_x: 0.0,
                    pan_y: 0.0,
                    target_pan_y: 0.0,
                    zoom_anim_last_tick_ms: None,
                    drag_anchor: None,
                    recommendations: Vec::new(),
                    recs_grid_state,
                    recs_scroll_handle: ScrollHandle::new(),
                    rec_bookmark: None,
                    rec_source: PinRecsSource::RelatedPinFeed,
                    is_loading_recs: should_fetch_recs_now,
                    recs_error: None,
                };
                let insert_pos = self.open_tabs.len().max(locked_count);
                self.open_tabs.insert(insert_pos, new_tab);
                insert_pos
            }
        };
        self.active_tab_idx = next_active_tab_after_open(self.active_tab_idx, tab_idx, mode);
        if mode.should_activate() || self.open_tabs.len() == 1 {
            self.sync_feed_selection_with_active_tab();
            self.scroll_active_tab_into_view();
        }
        self.persist_state();
        cx.notify();

        let Some(client) = self.client.clone() else {
            if let Some(tab) = self.open_tabs.get_mut(tab_idx) {
                tab.is_loading_orig = false;
                tab.is_loading_recs = false;
            }
            return;
        };
        let rt = self.rt.clone();
        let pin_for_recs = pin.clone();
        let pin_id_recs = pin.id.clone();

        if needs_orig_download {
            let client_orig = client.clone();
            let rt_orig = rt.clone();
            let pin_id_orig = pin.id;
            let orig_url = pin.orig_url;

            cx.spawn(async move |this, cx| {
                let orig_res = rt_orig
                    .spawn(async move {
                        let path = client_orig
                            .download_cached_image_in(orig_bucket, &orig_url)
                            .await
                            .ok()?;
                        let dims = image::image_dimensions(&path).ok();
                        Some((path, dims))
                    })
                    .await
                    .unwrap_or(None);

                let _ = this.update(cx, |state, cx| {
                    if let Some(t) = state.open_tabs.get_mut(tab_idx).filter(|t| t.pin.id == pin_id_orig) {
                        if let Some((path, dims)) = orig_res {
                            t.orig_path = Some(path);
                            if let Some(dims) = dims {
                                t.image_size = Some(dims);
                                t.orig_image_size = Some(dims);
                            }
                        }
                        t.is_loading_orig = false;
                    } else {
                        for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_orig) {
                            if let Some((ref path, dims)) = orig_res {
                                t.orig_path = Some(path.clone());
                                if let Some(dims) = dims {
                                    t.image_size = Some(dims);
                                    t.orig_image_size = Some(dims);
                                }
                            }
                            t.is_loading_orig = false;
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }

        if should_fetch_recs_now {
            cx.spawn(async move |this, cx| {
                let recs_res = rt
                    .spawn(async move {
                        let (pins, bm, source) = client
                            .pin_recommendations_initial(&pin_for_recs, PIN_RECS_PAGE_SIZE)
                            .await?;
                        let items = client.download_pin_previews(pins).await;
                        Ok::<_, anyhow::Error>((items, bm, source))
                    })
                    .await;

                let _ = this.update(cx, |state, cx| {
                    match recs_res {
                        Ok(Ok((items, bm, source))) => {
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
                                t.is_loading_recs = false;
                                t.recommendations = items.clone();
                                t.rec_bookmark = bm.clone();
                                t.rec_source = source.clone();
                                t.recs_error = None;
                                let areas = build_recs_grid_areas_for_panel_width(
                                    &t.recommendations,
                                    state.recs_panel_width,
                                );
                                t.recs_grid_state.update(cx, |grid, cx| {
                                    grid.set_areas(areas, cx);
                                });
                            }
                        }
                        Ok(Err(e)) => {
                            let msg = e.to_string();
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
                                t.is_loading_recs = false;
                                t.recs_error = Some(msg.clone());
                            }
                        }
                        Err(e) => {
                            let msg = format!("Сбой задачи: {}", e);
                            for t in state.open_tabs.iter_mut().filter(|t| t.pin.id == pin_id_recs) {
                                t.is_loading_recs = false;
                                t.recs_error = Some(msg.clone());
                            }
                        }
                    }
                    cx.notify();
                });
            })
            .detach();
        }
    }

    pub fn refresh_active_tab_recs(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if tab.is_loading_recs {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        tab.is_loading_recs = true;
        tab.recs_error = None;
        tab.recommendations.clear();
        tab.rec_bookmark = None;
        tab.recs_scroll_handle = ScrollHandle::new();
        tab.recs_grid_state.update(cx, |grid, cx| {
            grid.set_areas(Vec::new(), cx);
        });
        let pin = tab.pin.clone();
        let pin_id = pin.id.clone();
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let recs_res = rt
                .spawn(async move {
                    let (pins, bm, source) = client
                        .pin_recommendations_initial(&pin, PIN_RECS_PAGE_SIZE)
                        .await?;
                    let items = client.download_pin_previews(pins).await;
                    Ok::<_, anyhow::Error>((items, bm, source))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.is_loading_recs = false;
                    match recs_res {
                        Ok(Ok((items, bm, source))) => {
                            t.recommendations = items;
                            t.rec_bookmark = bm;
                            t.rec_source = source;
                            t.recs_error = None;
                            let areas = build_recs_grid_areas_for_panel_width(
                                &t.recommendations,
                                state.recs_panel_width,
                            );
                            t.recs_grid_state.update(cx, |grid, cx| {
                                grid.set_areas(areas, cx);
                            });
                        }
                        Ok(Err(e)) => {
                            t.recs_error = Some(e.to_string());
                        }
                        Err(e) => {
                            t.recs_error = Some(format!("Сбой задачи: {}", e));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn load_more_tab_recs(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        if tab.is_loading_recs || tab.rec_bookmark.is_none() {
            return;
        }
        let Some(client) = self.client.clone() else {
            return;
        };

        tab.is_loading_recs = true;
        tab.recs_error = None;
        let pin_id = tab.pin.id.clone();
        let source = tab.rec_source.clone();
        let bm = tab.rec_bookmark.clone();
        let rt = self.rt.clone();
        cx.notify();

        cx.spawn(async move |this, cx| {
            let pin_id_req = pin_id.clone();
            let res = rt
                .spawn(async move {
                    let (pins, next_bm) = client
                        .pin_recommendations_page(&pin_id_req, &source, PIN_RECS_PAGE_SIZE, bm)
                        .await?;
                    let items = client.download_pin_previews(pins).await;
                    Ok::<_, anyhow::Error>((items, next_bm))
                })
                .await;

            let _ = this.update(cx, |state, cx| {
                if let Some(t) = state.open_tabs.iter_mut().find(|t| t.pin.id == pin_id) {
                    t.is_loading_recs = false;
                    match res {
                        Ok(Ok((items, next_bm))) => {
                            append_unique_recommendations(&mut t.recommendations, items, &pin_id);
                            t.rec_bookmark = next_bm;
                            let areas = build_recs_grid_areas_for_panel_width(
                                &t.recommendations,
                                state.recs_panel_width,
                            );
                            t.recs_grid_state.update(cx, |grid, cx| {
                                grid.set_areas(areas, cx);
                            });
                        }
                        Ok(Err(e)) => {
                            t.recs_error = Some(e.to_string());
                        }
                        Err(e) => {
                            t.recs_error = Some(format!("Сбой задачи: {}", e));
                        }
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    pub fn adjust_active_tab_zoom(
        &mut self,
        delta: f32,
        reset_to: Option<f32>,
        cx: &mut Context<Self>,
    ) {
        self.adjust_active_tab_zoom_at(delta, reset_to, None, false, cx);
    }

    pub fn adjust_active_tab_zoom_at(
        &mut self,
        delta: f32,
        reset_to: Option<f32>,
        cursor_local: Option<(f32, f32)>,
        proportional_scroll: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        let old_target = tab.target_zoom;
        let next_target = if let Some(exact) = reset_to {
            exact.clamp(MIN_ZOOM, MAX_ZOOM)
        } else if proportional_scroll {
            (old_target * (1.0 + delta)).clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            compute_next_zoom(old_target, delta, None)
        };

        tab.target_zoom = next_target;
        let (vw, vh) = viewport
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let (next_px, next_py) = compute_focal_pan_after_zoom(
            old_target,
            next_target,
            tab.target_pan_x,
            tab.target_pan_y,
            cursor_local,
            tab.image_size,
            vw,
            vh,
        );
        tab.target_pan_x = next_px;
        tab.target_pan_y = next_py;
        if !can_pan_image_in_viewport(next_target, tab.image_size, vw, vh) {
            tab.drag_anchor = None;
        }
        tab.zoom_anim_last_tick_ms = Some(now_millis());

        self.notify_editor_zoom_only(cx);
        self.schedule_debounced_zoom_persist(cx);
    }

    pub fn apply_active_tab_pinch_zoom(
        &mut self,
        delta: f32,
        cursor_local: Option<(f32, f32)>,
        is_gesture_end: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };

        let factor = (1.0 + delta).clamp(0.5, 2.0);
        if (factor - 1.0).abs() > f32::EPSILON {
            let old_zoom = tab.zoom;
            let next_zoom = (old_zoom * factor).clamp(MIN_ZOOM, MAX_ZOOM);
            let (vw, vh) = viewport
                .filter(|(w, h)| *w > 0.0 && *h > 0.0)
                .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
            let (next_px, next_py) = compute_focal_pan_after_zoom(
                old_zoom,
                next_zoom,
                tab.pan_x,
                tab.pan_y,
                cursor_local,
                tab.image_size,
                vw,
                vh,
            );
            tab.zoom = next_zoom;
            tab.target_zoom = next_zoom;
            tab.pan_x = next_px;
            tab.target_pan_x = next_px;
            tab.pan_y = next_py;
            tab.target_pan_y = next_py;
            tab.zoom_anim_last_tick_ms = None;
            if !can_pan_image_in_viewport(next_zoom, tab.image_size, vw, vh) {
                tab.drag_anchor = None;
            }
            self.notify_editor_zoom_only(cx);
        }

        if is_gesture_end {
            self.persist_state();
        } else {
            self.schedule_debounced_zoom_persist(cx);
        }
    }

    pub fn zoom_active_tab_to_native(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let scale_factor = self.editor_scale_factor.max(1.0);
        let native_zoom = self
            .open_tabs
            .get(idx)
            .and_then(|tab| {
                let dims = tab.orig_image_size.or(tab.pin.orig_size).or(tab.image_size);
                native_1to1_zoom_for_image(dims, vw, vh, scale_factor)
            })
            .unwrap_or(1.0);
        let current_target = self
            .open_tabs
            .get(idx)
            .map(|tab| tab.target_zoom)
            .unwrap_or(1.0);
        let target = if (current_target - native_zoom).abs() < 0.02 {
            1.0
        } else {
            native_zoom
        };
        self.adjust_active_tab_zoom_at(0.0, Some(target), None, false, cx);
    }

    pub fn pan_active_tab_to_image_fraction(
        &mut self,
        frac_x: f32,
        frac_y: f32,
        persist_now: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return;
        };
        let (rw, rh) = rendered_image_size(tab.zoom, vw, vh, tab.image_size);
        let raw_pan_x = (0.5 - frac_x.clamp(0.0, 1.0)) * rw;
        let raw_pan_y = (0.5 - frac_y.clamp(0.0, 1.0)) * rh;
        let (clamped_x, clamped_y) = compute_clamped_pan_in_viewport(
            tab.zoom,
            tab.image_size,
            raw_pan_x,
            raw_pan_y,
            vw,
            vh,
        );
        tab.zoom = tab.target_zoom;
        tab.pan_x = clamped_x;
        tab.target_pan_x = clamped_x;
        tab.pan_y = clamped_y;
        tab.target_pan_y = clamped_y;
        tab.zoom_anim_last_tick_ms = None;
        self.notify_editor_zoom_only(cx);
        if persist_now {
            self.persist_state();
        } else {
            self.schedule_debounced_zoom_persist(cx);
        }
    }

    pub fn advance_active_tab_zoom_animation(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(idx) = self.active_tab_idx else {
            return false;
        };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else {
            return false;
        };

        let is_animating = (tab.target_zoom - tab.zoom).abs() >= ZOOM_SETTLE_EPSILON
            || (tab.target_pan_x - tab.pan_x).abs() >= PAN_SETTLE_EPSILON
            || (tab.target_pan_y - tab.pan_y).abs() >= PAN_SETTLE_EPSILON;
        if !is_animating {
            let changed = (tab.zoom - tab.target_zoom).abs() > f32::EPSILON
                || (tab.pan_x - tab.target_pan_x).abs() > f32::EPSILON
                || (tab.pan_y - tab.target_pan_y).abs() > f32::EPSILON
                || tab.zoom_anim_last_tick_ms.is_some();
            tab.zoom = tab.target_zoom;
            tab.pan_x = tab.target_pan_x;
            tab.pan_y = tab.target_pan_y;
            tab.zoom_anim_last_tick_ms = None;
            if changed {
                self.notify_editor_zoom_only(cx);
            }
            return false;
        }

        let now = now_millis();
        let prev = tab.zoom_anim_last_tick_ms.replace(now).unwrap_or(now);
        let dt_secs = (now.saturating_sub(prev) as f32 / 1000.0).max(1.0 / 120.0);

        let still_running = step_smooth_zoom(
            &mut tab.zoom,
            tab.target_zoom,
            &mut tab.pan_x,
            tab.target_pan_x,
            &mut tab.pan_y,
            tab.target_pan_y,
            dt_secs,
        );
        clamp_tab_pan(tab, viewport);
        if !still_running {
            tab.zoom_anim_last_tick_ms = None;
        }
        self.notify_editor_zoom_only(cx);
        still_running
    }

    pub fn start_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let (vw, vh) = self
            .editor_viewport_size
            .filter(|(w, h)| *w > 0.0 && *h > 0.0)
            .unwrap_or((DEFAULT_VIEWPORT_WIDTH, DEFAULT_VIEWPORT_HEIGHT));
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if can_pan_image_in_viewport(tab.zoom, tab.image_size, vw, vh)
            || can_pan_image_in_viewport(tab.target_zoom, tab.image_size, vw, vh)
        {
            tab.zoom = tab.target_zoom;
            tab.pan_x = tab.target_pan_x;
            tab.pan_y = tab.target_pan_y;
            tab.zoom_anim_last_tick_ms = None;
            clamp_tab_pan(tab, Some((vw, vh)));
            tab.target_pan_x = tab.pan_x;
            tab.target_pan_y = tab.pan_y;
            tab.drag_anchor = Some((f32::from(pos.x) - tab.pan_x, f32::from(pos.y) - tab.pan_y));
            self.notify_editor_zoom_only(cx);
        }
    }

    pub fn update_image_pan(&mut self, pos: Point<Pixels>, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else { return };
        let viewport = self.editor_viewport_size;
        let Some(tab) = self.open_tabs.get_mut(idx) else { return };
        if let Some((anchor_x, anchor_y)) = tab.drag_anchor {
            tab.pan_x = f32::from(pos.x) - anchor_x;
            tab.pan_y = f32::from(pos.y) - anchor_y;
            clamp_tab_pan(tab, viewport);
            tab.target_pan_x = tab.pan_x;
            tab.target_pan_y = tab.pan_y;
            self.notify_editor_zoom_only(cx);
        }
    }

    pub fn end_image_pan(&mut self, cx: &mut Context<Self>) {
        let had_drag = self
            .active_tab_idx
            .and_then(|idx| self.open_tabs.get_mut(idx))
            .is_some_and(|tab| tab.drag_anchor.take().is_some());
        if had_drag {
            self.persist_state();
            self.notify_editor_zoom_only(cx);
        }
    }

    pub fn close_tab(&mut self, idx: usize, cx: &mut Context<Self>) {
        if idx >= self.open_tabs.len() {
            return;
        }
        let removed = self.open_tabs.remove(idx);
        self.record_closed_tabs([(idx, removed)]);
        self.active_tab_idx = next_active_tab_after_close(self.open_tabs.len(), idx);
        self.sync_feed_selection_with_active_tab();
        self.scroll_active_tab_into_view();
        self.persist_state();
        self.load_active_tab_if_needed(cx);
        cx.notify();
    }

    pub fn close_active_tab_by_shortcut(&mut self, cx: &mut Context<Self>) {
        let Some(idx) = self.active_tab_idx else {
            return;
        };
        if self.open_tabs.get(idx).is_some_and(|t| t.is_locked) {
            return;
        }
        self.close_tab(idx, cx);
    }

    pub fn update_recs_panel_width(&mut self, measured_width: f32, cx: &mut Context<Self>) {
        if measured_width <= 120.0 || (self.recs_panel_width - measured_width).abs() <= 4.0 {
            return;
        }
        self.recs_panel_width = measured_width;
        for tab in &self.open_tabs {
            if !tab.recommendations.is_empty() {
                let areas = build_recs_grid_areas_for_panel_width(
                    &tab.recommendations,
                    measured_width,
                );
                tab.recs_grid_state.update(cx, |grid, cx| {
                    grid.set_areas(areas, cx);
                });
            }
        }
        cx.notify();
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
            prepare_pin_save_prompt_args_with_dir(&pin_id, &src_path, self.last_save_dir.as_deref());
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

fn now_millis() -> u64 {
    static START: std::sync::OnceLock<std::time::Instant> = std::sync::OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn clamp_tab_pan(tab: &mut OpenPinTab, viewport: Option<(f32, f32)>) {
    let (pan_x, pan_y) = match viewport {
        Some((vw, vh)) if vw > 0.0 && vh > 0.0 => compute_clamped_pan_in_viewport(
            tab.zoom,
            tab.image_size,
            tab.pan_x,
            tab.pan_y,
            vw,
            vh,
        ),
        _ => compute_clamped_pan(tab.zoom, tab.image_size, tab.pan_x, tab.pan_y),
    };
    tab.pan_x = pan_x;
    tab.pan_y = pan_y;
}
