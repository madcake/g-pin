use crate::models::BoardsSidebarTab;
use gpui_kit::component::dock::{
    DockArea, DockAreaState, DockPlacement, DockState, PanelInfo, PanelState,
};
use gpui_kit::*;

pub const WORKSPACE_DOCK_VERSION: usize = 1;
pub const DEFAULT_LEFT_DOCK_WIDTH: f32 = 240.0;
pub const DEFAULT_FEED_PANEL_WIDTH: f32 = 380.0;
pub const DEFAULT_BOTTOM_DOCK_HEIGHT: f32 = 230.0;
pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 340.0;

pub const LEFT_DOCK_MIN_WIDTH: f32 = 220.0;
pub const FEED_PANEL_MIN_WIDTH: f32 = 280.0;
pub const EDITOR_PANEL_MIN_WIDTH: f32 = 280.0;
pub const PIN_DETAILS_PANEL_MIN_WIDTH: f32 = 280.0;
pub const RIGHT_DOCK_MIN_WIDTH: f32 = 260.0;

pub const CENTER_MIN_WIDTH: f32 = FEED_PANEL_MIN_WIDTH + EDITOR_PANEL_MIN_WIDTH;
pub const CENTER_MIN_HEIGHT: f32 = 200.0;

pub const WORKSPACE_WINDOW_MIN_WIDTH: f32 = 960.0;
pub const WORKSPACE_WINDOW_MIN_HEIGHT: f32 = 600.0;

const DOCK_LAYOUT_HARD_MIN_SIZE: f32 = 100.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockPanelSpec {
    pub panel_name: &'static str,
    pub placement: DockPlacement,
    pub collapsible: bool,
    pub closable: bool,
    pub min_width: f32,
}

pub const WORKSPACE_DOCK_SPECS: [DockPanelSpec; 5] = [
    DockPanelSpec {
        panel_name: "BoardsPanel",
        placement: DockPlacement::Left,
        collapsible: true,
        closable: false,
        min_width: LEFT_DOCK_MIN_WIDTH,
    },
    DockPanelSpec {
        panel_name: "FeedPanel",
        placement: DockPlacement::Center,
        collapsible: false,
        closable: false,
        min_width: FEED_PANEL_MIN_WIDTH,
    },
    DockPanelSpec {
        panel_name: "EditorPanel",
        placement: DockPlacement::Center,
        collapsible: false,
        closable: false,
        min_width: EDITOR_PANEL_MIN_WIDTH,
    },
    DockPanelSpec {
        panel_name: "PinDetailsPanel",
        placement: DockPlacement::Bottom,
        collapsible: true,
        closable: false,
        min_width: PIN_DETAILS_PANEL_MIN_WIDTH,
    },
    DockPanelSpec {
        panel_name: "RecommendationsPanel",
        placement: DockPlacement::Right,
        collapsible: true,
        closable: false,
        min_width: RIGHT_DOCK_MIN_WIDTH,
    },
];

pub fn min_width_for_panel(panel_name: &str) -> Option<f32> {
    WORKSPACE_DOCK_SPECS
        .iter()
        .find(|spec| spec.panel_name == panel_name)
        .map(|spec| spec.min_width)
}

pub fn min_width_for_panel_state(node: &PanelState) -> f32 {
    match &node.info {
        PanelInfo::Panel(_) => min_width_for_panel(&node.panel_name).unwrap_or(0.0),
        PanelInfo::Tabs { .. } => node
            .children
            .iter()
            .map(min_width_for_panel_state)
            .fold(0.0_f32, f32::max),
        PanelInfo::Stack { axis, .. } => {
            if *axis == 0 {
                node.children.iter().map(min_width_for_panel_state).sum()
            } else {
                node.children
                    .iter()
                    .map(min_width_for_panel_state)
                    .fold(0.0_f32, f32::max)
            }
        }
    }
}

pub fn clamp_split_sizes_to_mins(sizes: &[f32], min_widths: &[f32]) -> Vec<f32> {
    if sizes.len() != min_widths.len() || sizes.is_empty() {
        return sizes.to_vec();
    }

    let mut out = sizes.to_vec();
    let has_unconstrained = out.iter().any(|s| !s.is_finite() || *s <= 0.0);
    if has_unconstrained {
        for (slot, min_w) in out.iter_mut().zip(min_widths.iter()) {
            if slot.is_finite() && *slot > 0.0 && *min_w > 0.0 {
                *slot = slot.max(*min_w);
            }
        }
        return out;
    }

    let total: f32 = out.iter().sum();
    let total_min: f32 = min_widths.iter().copied().filter(|m| *m > 0.0).sum();
    if total <= 0.0 || total_min <= 0.0 {
        return out;
    }

    if total < total_min {
        return min_widths
            .iter()
            .map(|min_w| {
                let weight = if *min_w > 0.0 {
                    *min_w
                } else {
                    DOCK_LAYOUT_HARD_MIN_SIZE
                };
                (total * (weight / total_min)).max(1.0)
            })
            .collect();
    }

    let mut deficit = 0.0_f32;
    for (slot, min_w) in out.iter_mut().zip(min_widths.iter()) {
        if *slot < *min_w {
            deficit += *min_w - *slot;
            *slot = *min_w;
        }
    }

    if deficit > 0.0 {
        let total_surplus: f32 = out
            .iter()
            .zip(min_widths.iter())
            .map(|(slot, min_w)| (*slot - *min_w).max(0.0))
            .sum();
        if total_surplus > 0.0 {
            let take_ratio = (deficit / total_surplus).min(1.0);
            for (slot, min_w) in out.iter_mut().zip(min_widths.iter()) {
                let surplus = (*slot - *min_w).max(0.0);
                *slot -= surplus * take_ratio;
            }
        }
    }

    out
}

fn clamp_panel_state_split_widths(node: &mut PanelState) {
    for child in &mut node.children {
        clamp_panel_state_split_widths(child);
    }

    let child_mins: Vec<f32> = node
        .children
        .iter()
        .map(min_width_for_panel_state)
        .map(|m| m.max(DOCK_LAYOUT_HARD_MIN_SIZE))
        .collect();

    if let PanelInfo::Stack { sizes, axis } = &mut node.info {
        if *axis == 0 && sizes.len() == child_mins.len() {
            let current: Vec<f32> = sizes.iter().map(|s| f32::from(*s)).collect();
            let clamped = clamp_split_sizes_to_mins(&current, &child_mins);
            *sizes = clamped.into_iter().map(px).collect();
        }
    }
}

pub fn clamp_workspace_dock_state(state: &mut DockAreaState) {
    clamp_panel_state_split_widths(&mut state.center);

    if let Some(left) = state.left_dock.take() {
        let mut panel = left.panel().clone();
        clamp_panel_state_split_widths(&mut panel);
        let min_w = min_width_for_panel_state(&panel).max(LEFT_DOCK_MIN_WIDTH);
        let clamped_size = px(f32::from(left.size()).max(min_w));
        state.left_dock = Some(DockState::new(
            panel,
            left.placement(),
            clamped_size,
            left.open(),
        ));
    }

    if let Some(right) = state.right_dock.take() {
        let mut panel = right.panel().clone();
        clamp_panel_state_split_widths(&mut panel);
        let min_w = min_width_for_panel_state(&panel).max(RIGHT_DOCK_MIN_WIDTH);
        let clamped_size = px(f32::from(right.size()).max(min_w));
        state.right_dock = Some(DockState::new(
            panel,
            right.placement(),
            clamped_size,
            right.open(),
        ));
    }

    if let Some(bottom) = state.bottom_dock.take() {
        let mut panel = bottom.panel().clone();
        clamp_panel_state_split_widths(&mut panel);
        state.bottom_dock = Some(DockState::new(
            panel,
            bottom.placement(),
            bottom.size(),
            bottom.open(),
        ));
    }
}

pub fn boards_panel_title(boards_count: usize) -> String {
    if boards_count > 0 {
        format!("Доски ({boards_count})")
    } else {
        "Доски".to_string()
    }
}

pub fn boards_panel_title_for_tab(
    tab: BoardsSidebarTab,
    boards_count: usize,
    following_count: usize,
) -> String {
    match tab {
        BoardsSidebarTab::MyBoards => boards_panel_title(boards_count),
        BoardsSidebarTab::Following => {
            if following_count > 0 {
                format!("Подписки ({following_count})")
            } else {
                "Подписки".to_string()
            }
        }
    }
}

pub fn editor_panel_title(active_tab_title: Option<&str>) -> String {
    match active_tab_title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(title) => {
            let short_title: String = title.chars().take(40).collect();
            format!("Изображение · {short_title}")
        }
        None => "Изображение".to_string(),
    }
}

pub fn pin_details_panel_title(active_tab_title: Option<&str>) -> String {
    match active_tab_title.map(str::trim).filter(|t| !t.is_empty()) {
        Some(title) => {
            let short_title: String = title.chars().take(40).collect();
            format!("Описание пина · {short_title}")
        }
        None => "Описание пина".to_string(),
    }
}

pub fn recommendations_panel_title(recs_count: Option<usize>) -> String {
    match recs_count {
        Some(count) if count > 0 => format!("Рекомендации ({count})"),
        _ => "Рекомендации".to_string(),
    }
}

pub fn should_update_feed_panel_width(current_width: f32, measured_width: f32) -> bool {
    measured_width > 120.0 && (current_width - measured_width).abs() > 4.0
}

pub fn should_update_recs_panel_width(current_width: f32, measured_width: f32) -> bool {
    measured_width > 120.0 && (current_width - measured_width).abs() > 4.0
}

fn tabs_panel_state(panel_name: &str) -> PanelState {
    PanelState {
        panel_name: "TabPanel".to_string(),
        children: vec![PanelState::new(panel_name)],
        info: PanelInfo::tabs(0),
    }
}

pub fn default_workspace_dock_state() -> DockAreaState {
    DockAreaState {
        version: Some(WORKSPACE_DOCK_VERSION),
        center: PanelState {
            panel_name: "StackPanel".to_string(),
            children: vec![
                tabs_panel_state("FeedPanel"),
                tabs_panel_state("EditorPanel"),
            ],
            info: PanelInfo::stack(
                vec![px(DEFAULT_FEED_PANEL_WIDTH), px(0.0)],
                Axis::Horizontal,
            ),
        },
        left_dock: Some(DockState::new(
            tabs_panel_state("BoardsPanel"),
            DockPlacement::Left,
            px(DEFAULT_LEFT_DOCK_WIDTH),
            true,
        )),
        right_dock: Some(DockState::new(
            tabs_panel_state("RecommendationsPanel"),
            DockPlacement::Right,
            px(DEFAULT_RIGHT_DOCK_WIDTH),
            true,
        )),
        bottom_dock: Some(DockState::new(
            tabs_panel_state("PinDetailsPanel"),
            DockPlacement::Bottom,
            px(DEFAULT_BOTTOM_DOCK_HEIGHT),
            true,
        )),
    }
}

fn collect_panel_names_and_validate(node: &PanelState, found_names: &mut Vec<String>) -> bool {
    match &node.info {
        PanelInfo::Stack { sizes, axis } => {
            if *axis > 1 || node.children.is_empty() || sizes.len() != node.children.len() {
                return false;
            }
            if sizes.iter().any(|s| {
                let val = f32::from(*s);
                !val.is_finite() || val < 0.0
            }) {
                return false;
            }
            node.children
                .iter()
                .all(|child| collect_panel_names_and_validate(child, found_names))
        }
        PanelInfo::Tabs { active_index } => {
            if node.children.is_empty() || *active_index >= node.children.len() {
                return false;
            }
            node.children
                .iter()
                .all(|child| collect_panel_names_and_validate(child, found_names))
        }
        PanelInfo::Panel(_) => {
            if node.panel_name == "StackPanel"
                || node.panel_name == "TabPanel"
                || node.panel_name.trim().is_empty()
            {
                return false;
            }
            found_names.push(node.panel_name.clone());
            true
        }
    }
}

fn validate_dock_slot(
    dock: Option<&DockState>,
    expected_placement: DockPlacement,
    found_names: &mut Vec<String>,
) -> bool {
    let Some(dock) = dock else {
        return true;
    };
    let size = f32::from(dock.size());
    if dock.placement() != expected_placement || !size.is_finite() || size <= 0.0 {
        return false;
    }
    collect_panel_names_and_validate(dock.panel(), found_names)
}

pub fn validate_workspace_dock_state(state: &DockAreaState) -> bool {
    if state.version != Some(WORKSPACE_DOCK_VERSION) {
        return false;
    }

    let mut found_names = Vec::new();
    if !collect_panel_names_and_validate(&state.center, &mut found_names) {
        return false;
    }
    if !validate_dock_slot(state.left_dock.as_ref(), DockPlacement::Left, &mut found_names) {
        return false;
    }
    if !validate_dock_slot(
        state.right_dock.as_ref(),
        DockPlacement::Right,
        &mut found_names,
    ) {
        return false;
    }
    if !validate_dock_slot(
        state.bottom_dock.as_ref(),
        DockPlacement::Bottom,
        &mut found_names,
    ) {
        return false;
    }

    if found_names.len() != WORKSPACE_DOCK_SPECS.len() {
        return false;
    }

    WORKSPACE_DOCK_SPECS.iter().all(|spec| {
        found_names
            .iter()
            .filter(|name| name.as_str() == spec.panel_name)
            .count()
            == 1
    })
}

fn panel_tree_contains(node: &PanelState, target_name: &str) -> bool {
    if node.panel_name == target_name && matches!(node.info, PanelInfo::Panel(_)) {
        return true;
    }
    node.children
        .iter()
        .any(|child| panel_tree_contains(child, target_name))
}

fn find_panel_width_in_split(node: &PanelState, target_name: &str) -> Option<f32> {
    match &node.info {
        PanelInfo::Stack { sizes, axis } => {
            if *axis == 0 {
                for (ix, child) in node.children.iter().enumerate() {
                    if panel_tree_contains(child, target_name) {
                        if let Some(nested) = find_panel_width_in_split(child, target_name) {
                            return Some(nested);
                        }
                        if let Some(size) = sizes.get(ix) {
                            let w = f32::from(*size);
                            if w.is_finite() && w > 120.0 {
                                return Some(w);
                            }
                        }
                    }
                }
            } else {
                for child in &node.children {
                    if panel_tree_contains(child, target_name) {
                        if let Some(nested) = find_panel_width_in_split(child, target_name) {
                            return Some(nested);
                        }
                    }
                }
            }
            None
        }
        PanelInfo::Tabs { .. } | PanelInfo::Panel(_) => None,
    }
}

pub fn extract_restored_panel_widths(state: &DockAreaState) -> (Option<f32>, Option<f32>) {
    let feed_width = find_panel_width_in_split(&state.center, "FeedPanel");
    let recs_width = state
        .right_dock
        .as_ref()
        .map(|dock| f32::from(dock.size()))
        .filter(|w| w.is_finite() && *w > 120.0);
    (feed_width, recs_width)
}

fn pane_node_min_width(
    node: &gpui_kit::component::dock::PaneNode,
    area: &DockArea,
    cx: &App,
) -> f32 {
    use gpui_kit::component::dock::PaneRef;

    match node.kind() {
        PaneRef::Tabs { panels, .. } => panels
            .iter()
            .filter_map(|id| area.panel(*id))
            .filter_map(|view| min_width_for_panel(view.panel_name(cx)))
            .fold(0.0_f32, f32::max),
        PaneRef::Split { axis, children, .. } => {
            if axis == Axis::Horizontal {
                children
                    .iter()
                    .map(|child| pane_node_min_width(child, area, cx))
                    .sum()
            } else {
                children
                    .iter()
                    .map(|child| pane_node_min_width(child, area, cx))
                    .fold(0.0_f32, f32::max)
            }
        }
    }
}

pub fn resolve_horizontal_split_update(
    tree_sizes: &[Option<Pixels>],
    live_stack_sizes: Option<&[f32]>,
    mins: &[f32],
    area_center_width: f32,
) -> Option<(Vec<Option<Pixels>>, bool)> {
    if tree_sizes.is_empty() || tree_sizes.len() != mins.len() {
        return None;
    }

    let has_unconstrained_in_tree = tree_sizes.iter().any(Option::is_none);
    let live_looks_laid_out = area_center_width > 10.0
        && live_stack_sizes.is_some_and(|ls| {
            ls.len() == tree_sizes.len() && {
                let sum: f32 = ls.iter().sum();
                sum.is_finite()
                    && (!has_unconstrained_in_tree || (sum - area_center_width).abs() < 32.0)
            }
        });

    if !live_looks_laid_out && has_unconstrained_in_tree && area_center_width <= 10.0 {
        return None;
    }

    let current: Vec<f32> = if live_looks_laid_out {
        live_stack_sizes?.to_vec()
    } else if has_unconstrained_in_tree {
        let mut resolved: Vec<f32> = tree_sizes
            .iter()
            .map(|s| s.map(f32::from).unwrap_or(0.0))
            .collect();
        let known_sum: f32 = resolved.iter().copied().filter(|w| *w > 0.0).sum();
        let flex_min_sum: f32 = resolved
            .iter()
            .zip(mins.iter())
            .filter(|(w, _)| **w <= 0.0)
            .map(|(_, min_w)| *min_w)
            .sum();
        let leftover = (area_center_width - known_sum).max(1.0);
        if flex_min_sum > 0.0 {
            for (slot, min_w) in resolved.iter_mut().zip(mins.iter()) {
                if *slot <= 0.0 {
                    *slot = (leftover * (*min_w / flex_min_sum)).max(1.0);
                }
            }
        }
        resolved
    } else {
        tree_sizes
            .iter()
            .map(|s| s.map(f32::from).unwrap_or(DOCK_LAYOUT_HARD_MIN_SIZE))
            .collect()
    };

    if current.len() != tree_sizes.len() {
        return None;
    }

    let clamped = clamp_split_sizes_to_mins(&current, mins);
    if current
        .iter()
        .zip(clamped.iter())
        .any(|(cur, next)| (*cur - *next).abs() > 0.5)
    {
        let next_opts: Vec<Option<Pixels>> = clamped
            .into_iter()
            .map(|val| Some(px(val.max(1.0))))
            .collect();
        let tree_already_matches = tree_sizes == next_opts.as_slice();
        Some((next_opts, tree_already_matches))
    } else {
        None
    }
}

fn collect_clamped_horizontal_splits(
    node: &gpui_kit::component::dock::PaneNode,
    live_node: Option<&PanelState>,
    area_center_width: f32,
    area: &DockArea,
    cx: &App,
    updates: &mut Vec<(gpui_kit::component::dock::NodeId, Vec<Option<Pixels>>, bool)>,
) {
    use gpui_kit::component::dock::PaneRef;

    if let PaneRef::Split {
        axis,
        children,
        sizes,
    } = node.kind()
    {
        let live_children = live_node.map(|n| n.children.as_slice()).unwrap_or(&[]);
        for (ix, child) in children.iter().enumerate() {
            let child_live = live_children.get(ix);
            collect_clamped_horizontal_splits(
                child,
                child_live,
                area_center_width,
                area,
                cx,
                updates,
            );
        }

        if axis == Axis::Horizontal && children.len() == sizes.len() && !children.is_empty() {
            let live_stack_sizes: Option<Vec<f32>> = live_node.and_then(|ln| match &ln.info {
                PanelInfo::Stack {
                    sizes: s,
                    axis: live_axis,
                } if *live_axis == 0 && s.len() == children.len() => {
                    Some(s.iter().map(|v| f32::from(*v)).collect())
                }
                _ => None,
            });

            let mins: Vec<f32> = children
                .iter()
                .map(|child| pane_node_min_width(child, area, cx).max(DOCK_LAYOUT_HARD_MIN_SIZE))
                .collect();

            if let Some((next_opts, tree_already_matches)) = resolve_horizontal_split_update(
                sizes,
                live_stack_sizes.as_deref(),
                &mins,
                area_center_width,
            ) {
                updates.push((node.id(), next_opts, tree_already_matches));
            }
        }
    }
}

/// Удерживает минимальную ширину всех боковых и центральных панелей при ресайзе или восстановлении.
pub fn enforce_workspace_dock_min_sizes(
    dock_area: &Entity<DockArea>,
    window: &mut Window,
    cx: &mut App,
) -> bool {
    let mut changed = false;

    dock_area.update(cx, |area, cx| {
        let area_width = f32::from(area.bounds().size.width);
        let live_center_state = area.dump(cx).center;

        let left_open_w = if area.is_dock_open(DockPlacement::Left) {
            area.dock_size(DockPlacement::Left)
                .map(f32::from)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let right_open_w = if area.is_dock_open(DockPlacement::Right) {
            area.dock_size(DockPlacement::Right)
                .map(f32::from)
                .unwrap_or(0.0)
        } else {
            0.0
        };

        let left_min = area
            .layout(DockPlacement::Left)
            .map(|tree| pane_node_min_width(tree.root(), area, cx))
            .unwrap_or(LEFT_DOCK_MIN_WIDTH)
            .max(LEFT_DOCK_MIN_WIDTH);
        let right_min = area
            .layout(DockPlacement::Right)
            .map(|tree| pane_node_min_width(tree.root(), area, cx))
            .unwrap_or(RIGHT_DOCK_MIN_WIDTH)
            .max(RIGHT_DOCK_MIN_WIDTH);

        let center_min_w = area
            .layout(DockPlacement::Center)
            .map(|tree| pane_node_min_width(tree.root(), area, cx))
            .unwrap_or(CENTER_MIN_WIDTH)
            .max(CENTER_MIN_WIDTH);
        if (f32::from(area.center_min_size().width) - center_min_w).abs() > 0.5 {
            area.set_center_min_size(size(px(center_min_w), px(CENTER_MIN_HEIGHT)), cx);
        }

        if area.is_dock_open(DockPlacement::Left) {
            if let Some(cur) = area.dock_size(DockPlacement::Left).map(f32::from) {
                let max_left = if area_width > 0.0 {
                    (area_width - center_min_w - right_open_w).max(DOCK_LAYOUT_HARD_MIN_SIZE)
                } else {
                    f32::MAX
                };
                let target = left_min.min(max_left);
                if cur + 0.5 < target {
                    area.set_dock_size(DockPlacement::Left, px(target), window, cx);
                    changed = true;
                }
            }
        }

        if area.is_dock_open(DockPlacement::Right) {
            let current_left_open_w = if area.is_dock_open(DockPlacement::Left) {
                area.dock_size(DockPlacement::Left)
                    .map(f32::from)
                    .unwrap_or(left_open_w)
            } else {
                0.0
            };
            if let Some(cur) = area.dock_size(DockPlacement::Right).map(f32::from) {
                let max_right = if area_width > 0.0 {
                    (area_width - center_min_w - current_left_open_w).max(DOCK_LAYOUT_HARD_MIN_SIZE)
                } else {
                    f32::MAX
                };
                let target = right_min.min(max_right);
                if cur + 0.5 < target {
                    area.set_dock_size(DockPlacement::Right, px(target), window, cx);
                    changed = true;
                }
            }
        }

        let updated_left_w = if area.is_dock_open(DockPlacement::Left) {
            area.dock_size(DockPlacement::Left)
                .map(f32::from)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let updated_right_w = if area.is_dock_open(DockPlacement::Right) {
            area.dock_size(DockPlacement::Right)
                .map(f32::from)
                .unwrap_or(0.0)
        } else {
            0.0
        };
        let center_available_w = if area_width > 0.0 {
            (area_width - updated_left_w - updated_right_w).max(0.0)
        } else {
            0.0
        };

        let mut split_updates = Vec::new();
        if let Some(center_tree) = area.layout(DockPlacement::Center) {
            collect_clamped_horizontal_splits(
                center_tree.root(),
                Some(&live_center_state),
                center_available_w,
                area,
                cx,
                &mut split_updates,
            );
        }
        for (node_id, next_opts, tree_already_matches) in split_updates {
            if tree_already_matches {
                // `PaneTree` уже содержит нужное значение (например, после `adjust_to_container_size`),
                // поэтому сначала сбрасываем кэш в `None`, чтобы `reconcile` обновил `ResizableState`.
                let reset: Vec<Pixels> = vec![px(0.0); next_opts.len()];
                area.set_split_sizes(node_id, reset, window, cx);
            }
            let concrete: Vec<Pixels> = next_opts
                .into_iter()
                .map(|opt| opt.unwrap_or(px(0.0)))
                .collect();
            area.set_split_sizes(node_id, concrete, window, cx);
            changed = true;
        }
    });

    changed
}
