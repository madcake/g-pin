use crate::models::{BoardSelectionTarget, BoardsSidebarTab};
use crate::state::PinterestApp;
use crate::ui::feed::{feed_header_title, render_feed_column};
use crate::ui::pin_actions::render_pin_actions_and_meta;
use crate::ui::recs_grid::{recs_scroll_element_id, render_recs_section};
use crate::ui::sidebar::render_sidebar;
use crate::ui::tab_bar::render_tab_bar;
use crate::ui::zoom_viewer::render_zoom_viewer;
use gpui_kit::component::dock::{
    BasePanel, BasePanelView, DockArea, DockAreaState, DockLayout, DockPlacement, DockSkin,
    DockState, Panel, PanelControl, PanelEvent, PanelInfo, PanelState, panel_handle,
    register_panel,
};
use gpui_kit::component::*;
use gpui_kit::*;
use std::rc::Rc;
use std::sync::Arc;

pub const WORKSPACE_DOCK_VERSION: usize = 1;
pub const DEFAULT_LEFT_DOCK_WIDTH: f32 = 240.0;
pub const DEFAULT_FEED_PANEL_WIDTH: f32 = 380.0;
pub const DEFAULT_BOTTOM_DOCK_HEIGHT: f32 = 230.0;
pub const DEFAULT_RIGHT_DOCK_WIDTH: f32 = 340.0;

pub const LEFT_DOCK_MIN_WIDTH: f32 = 220.0;
pub const FEED_PANEL_MIN_WIDTH: f32 = 260.0;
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
                let weight = if *min_w > 0.0 { *min_w } else { DOCK_LAYOUT_HARD_MIN_SIZE };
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

struct WorkspaceDockAppContext {
    active_build_app: Option<Entity<PinterestApp>>,
    weak_app: WeakEntity<PinterestApp>,
    zoom_redraw_token: Entity<u64>,
}

impl Global for WorkspaceDockAppContext {}

fn resolve_workspace_app(cx: &App) -> Option<Entity<PinterestApp>> {
    let ctx = cx.try_global::<WorkspaceDockAppContext>()?;
    ctx.active_build_app
        .clone()
        .or_else(|| ctx.weak_app.upgrade())
}

fn resolve_workspace_app_and_zoom_token(cx: &App) -> Option<(Entity<PinterestApp>, Entity<u64>)> {
    let ctx = cx.try_global::<WorkspaceDockAppContext>()?;
    let app = ctx
        .active_build_app
        .clone()
        .or_else(|| ctx.weak_app.upgrade())?;
    Some((app, ctx.zoom_redraw_token.clone()))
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
            info: PanelInfo::stack(vec![px(DEFAULT_FEED_PANEL_WIDTH), px(0.0)], Axis::Horizontal),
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

pub fn register_workspace_panels(
    app: Entity<PinterestApp>,
    zoom_redraw_token: Entity<u64>,
    cx: &mut App,
) {
    cx.set_global(WorkspaceDockAppContext {
        active_build_app: Some(app.clone()),
        weak_app: app.downgrade(),
        zoom_redraw_token,
    });

    register_panel(cx, "BoardsPanel", |_, _, cx| {
        let app = resolve_workspace_app(cx).expect("WorkspaceDockAppContext missing for BoardsPanel");
        panel_handle(cx.new(|cx| BoardsPanel::new(app, cx))) as Arc<dyn BasePanelView>
    });
    register_panel(cx, "FeedPanel", |_, _, cx| {
        let app = resolve_workspace_app(cx).expect("WorkspaceDockAppContext missing for FeedPanel");
        panel_handle(cx.new(|cx| FeedPanel::new(app, cx))) as Arc<dyn BasePanelView>
    });
    register_panel(cx, "EditorPanel", |_, _, cx| {
        let (app, zoom_token) = resolve_workspace_app_and_zoom_token(cx)
            .expect("WorkspaceDockAppContext missing for EditorPanel");
        panel_handle(cx.new(|cx| EditorPanel::new(app, zoom_token, cx))) as Arc<dyn BasePanelView>
    });
    register_panel(cx, "PinDetailsPanel", |_, _, cx| {
        let app =
            resolve_workspace_app(cx).expect("WorkspaceDockAppContext missing for PinDetailsPanel");
        panel_handle(cx.new(|cx| PinDetailsPanel::new(app, cx))) as Arc<dyn BasePanelView>
    });
    register_panel(cx, "RecommendationsPanel", |_, _, cx| {
        let app = resolve_workspace_app(cx)
            .expect("WorkspaceDockAppContext missing for RecommendationsPanel");
        panel_handle(cx.new(|cx| RecommendationsPanel::new(app, cx))) as Arc<dyn BasePanelView>
    });
}

fn apply_default_workspace_dock(
    dock_area: &Entity<DockArea>,
    app: Entity<PinterestApp>,
    zoom_redraw_token: Entity<u64>,
    window: &mut Window,
    cx: &mut App,
) {
    let boards_panel = cx.new(|cx| BoardsPanel::new(app.clone(), cx));
    let feed_panel = cx.new(|cx| FeedPanel::new(app.clone(), cx));
    let editor_panel = cx.new(|cx| EditorPanel::new(app.clone(), zoom_redraw_token, cx));
    let details_panel = cx.new(|cx| PinDetailsPanel::new(app.clone(), cx));
    let recs_panel = cx.new(|cx| RecommendationsPanel::new(app, cx));

    dock_area.update(cx, |area, cx| {
        area.set_center_min_size(size(px(CENTER_MIN_WIDTH), px(CENTER_MIN_HEIGHT)), cx);

        area.set_dock(
            DockPlacement::Left,
            DockLayout::tabs().panel_view(panel_handle(boards_panel), cx),
            window,
            cx,
        );
        area.set_dock_size(DockPlacement::Left, px(DEFAULT_LEFT_DOCK_WIDTH), window, cx);

        area.set_center(
            DockLayout::h_split()
                .child(
                    DockLayout::tabs().panel_view(panel_handle(feed_panel), cx),
                    Some(px(DEFAULT_FEED_PANEL_WIDTH)),
                )
                .child(
                    DockLayout::tabs().panel_view(panel_handle(editor_panel), cx),
                    None,
                ),
            window,
            cx,
        );

        area.set_dock(
            DockPlacement::Bottom,
            DockLayout::tabs().panel_view(panel_handle(details_panel), cx),
            window,
            cx,
        );
        area.set_dock_size(
            DockPlacement::Bottom,
            px(DEFAULT_BOTTOM_DOCK_HEIGHT),
            window,
            cx,
        );

        area.set_dock(
            DockPlacement::Right,
            DockLayout::tabs().panel_view(panel_handle(recs_panel), cx),
            window,
            cx,
        );
        area.set_dock_size(
            DockPlacement::Right,
            px(DEFAULT_RIGHT_DOCK_WIDTH),
            window,
            cx,
        );
    });
}

pub fn build_workspace_dock(
    app: Entity<PinterestApp>,
    zoom_redraw_token: Entity<u64>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Rc<DockSkin>) {
    build_workspace_dock_with_state(app, zoom_redraw_token, None, window, cx)
}

pub fn build_workspace_dock_with_state(
    app: Entity<PinterestApp>,
    zoom_redraw_token: Entity<u64>,
    saved_state: Option<&DockAreaState>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Rc<DockSkin>) {
    let (dock_area, dock_skin) =
        DockSkin::dock_area("main-dock", Some(WORKSPACE_DOCK_VERSION), window, cx);

    register_workspace_panels(app.clone(), zoom_redraw_token.clone(), cx);

    let restored = if let Some(state) = saved_state {
        if validate_workspace_dock_state(state) {
            let mut clamped_state = state.clone();
            clamp_workspace_dock_state(&mut clamped_state);
            dock_area
                .update(cx, |area, cx| {
                    area.set_center_min_size(
                        size(px(CENTER_MIN_WIDTH), px(CENTER_MIN_HEIGHT)),
                        cx,
                    );
                    area.load(clamped_state, window, cx)
                })
                .is_ok()
        } else {
            false
        }
    } else {
        false
    };

    if !restored {
        apply_default_workspace_dock(&dock_area, app, zoom_redraw_token, window, cx);
    }

    if cx.try_global::<WorkspaceDockAppContext>().is_some() {
        cx.global_mut::<WorkspaceDockAppContext>().active_build_app = None;
    }

    (dock_area, dock_skin)
}

pub struct BoardsPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    _app_observer: Subscription,
}

impl BoardsPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
        }
    }
}

impl EventEmitter<PanelEvent> for BoardsPanel {}

impl Focusable for BoardsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for BoardsPanel {
    fn panel_name(&self) -> &'static str {
        "BoardsPanel"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for BoardsPanel {
    fn title(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        boards_panel_title_for_tab(
            app.boards_sidebar_tab,
            app.boards.len(),
            app.followed_users.len() + app.followed_boards.len(),
        )
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn zoom_control(&self, _cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Menu)
    }
}

impl Render for BoardsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app_entity = self.app.clone();
        let app = self.app.read(cx);
        render_sidebar(app, &app_entity, cx)
    }
}

pub struct FeedPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    _app_observer: Subscription,
}

impl FeedPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
        }
    }
}

impl EventEmitter<PanelEvent> for FeedPanel {}

impl Focusable for FeedPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for FeedPanel {
    fn panel_name(&self) -> &'static str {
        "FeedPanel"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for FeedPanel {
    fn title(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let board_name = app
            .selected_target
            .as_ref()
            .map(BoardSelectionTarget::display_name)
            .or_else(|| app.selected_board().map(|b| b.name));
        feed_header_title(
            app.feed_type,
            app.active_search_query.as_deref(),
            board_name.as_deref(),
        )
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn zoom_control(&self, _cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Menu)
    }
}

impl Render for FeedPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app_entity = self.app.clone();
        let weak_app = app_entity.downgrade();
        let content = {
            let app = self.app.read(cx);
            render_feed_column(app, &app_entity, cx).into_any_element()
        };

        div()
            .id("feed-dock-panel")
            .size_full()
            .min_w(px(FEED_PANEL_MIN_WIDTH))
            .on_prepaint(move |bounds, _, cx| {
                let measured_w = f32::from(bounds.size.width);
                _ = weak_app.update(cx, |app, cx| {
                    if should_update_feed_panel_width(app.col2_width, measured_w) {
                        app.col2_width = measured_w;
                        cx.notify();
                    }
                });
            })
            .child(content)
    }
}

pub struct EditorPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    _app_observer: Subscription,
    _zoom_observer: Subscription,
}

impl EditorPanel {
    pub fn new(
        app: Entity<PinterestApp>,
        zoom_token: Entity<u64>,
        cx: &mut Context<Self>,
    ) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        let _zoom_observer = cx.observe(&zoom_token, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
            _zoom_observer,
        }
    }
}

impl EventEmitter<PanelEvent> for EditorPanel {}

impl Focusable for EditorPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for EditorPanel {
    fn panel_name(&self) -> &'static str {
        "EditorPanel"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for EditorPanel {
    fn title(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let title = app
            .active_tab_idx
            .and_then(|idx| app.open_tabs.get(idx))
            .map(|tab| tab.pin.display_title(true));
        editor_panel_title(title.as_deref())
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn zoom_control(&self, _cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Toolbar)
    }
}

impl Render for EditorPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app_entity = self.app.clone();
        let app = self.app.read(cx);
        let active_idx = app.active_tab_idx.unwrap_or(0);
        let active_tab = app.open_tabs.get(active_idx).cloned();
        let tab_bar = render_tab_bar(app, &app_entity, cx);

        div()
            .id("editor-dock-panel")
            .v_flex()
            .size_full()
            .min_w(px(EDITOR_PANEL_MIN_WIDTH))
            .min_h_0()
            .bg(cx.theme().background)
            .child(tab_bar)
            .child(if let Some(tab) = active_tab {
                div()
                    .v_flex()
                    .flex_1()
                    .w_full()
                    .min_h_0()
                    .p_3()
                    .child(render_zoom_viewer(&tab, &app_entity, window, cx))
                    .into_any_element()
            } else {
                div()
                    .v_flex()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .px_4()
                    .text_sm()
                    .text_color(cx.theme().muted_foreground)
                    .child("Выберите пин в списке пинов слева или используйте стрелки ↑ / ↓")
                    .into_any_element()
            })
    }
}

pub struct PinDetailsPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    _app_observer: Subscription,
}

impl PinDetailsPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
        }
    }
}

impl EventEmitter<PanelEvent> for PinDetailsPanel {}

impl Focusable for PinDetailsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for PinDetailsPanel {
    fn panel_name(&self) -> &'static str {
        "PinDetailsPanel"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for PinDetailsPanel {
    fn title(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let title = app
            .active_tab_idx
            .and_then(|idx| app.open_tabs.get(idx))
            .map(|tab| tab.pin.display_title(true));
        pin_details_panel_title(title.as_deref())
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn zoom_control(&self, _cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Menu)
    }
}

impl Render for PinDetailsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app_entity = self.app.clone();
        let app = self.app.read(cx);
        let active_idx = app.active_tab_idx.unwrap_or(0);
        let active_tab = app.open_tabs.get(active_idx).cloned();

        if let Some(tab) = active_tab {
            div()
                .id("pin-details-panel-scroll")
                .v_flex()
                .size_full()
                .min_w(px(PIN_DETAILS_PANEL_MIN_WIDTH))
                .overflow_y_scroll()
                .p_3()
                .bg(cx.theme().background)
                .child(render_pin_actions_and_meta(app, &app_entity, &tab, cx))
                .into_any_element()
        } else {
            div()
                .v_flex()
                .size_full()
                .min_w(px(PIN_DETAILS_PANEL_MIN_WIDTH))
                .items_center()
                .justify_center()
                .px_4()
                .bg(cx.theme().background)
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Выберите пин, чтобы увидеть описание и действия")
                .into_any_element()
        }
    }
}

pub struct RecommendationsPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    _app_observer: Subscription,
}

impl RecommendationsPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
        }
    }
}

impl EventEmitter<PanelEvent> for RecommendationsPanel {}

impl Focusable for RecommendationsPanel {
    fn focus_handle(&self, _cx: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for RecommendationsPanel {
    fn panel_name(&self) -> &'static str {
        "RecommendationsPanel"
    }

    fn closable(&self, _cx: &App) -> bool {
        false
    }
}

impl Panel for RecommendationsPanel {
    fn title(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app = self.app.read(cx);
        let count = app
            .active_tab_idx
            .and_then(|idx| app.open_tabs.get(idx))
            .map(|tab| tab.recommendations.len());
        recommendations_panel_title(count)
    }

    fn inner_padding(&self, _cx: &App) -> bool {
        false
    }

    fn zoom_control(&self, _cx: &App) -> Option<PanelControl> {
        Some(PanelControl::Menu)
    }
}

impl Render for RecommendationsPanel {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let app_entity = self.app.clone();
        let weak_app = app_entity.downgrade();
        let (active_idx, active_tab, content) = {
            let app = self.app.read(cx);
            let active_idx = app.active_tab_idx.unwrap_or(0);
            let active_tab = app.open_tabs.get(active_idx).cloned();
            let content = active_tab
                .as_ref()
                .map(|tab| render_recs_section(tab, &app_entity, cx).into_any_element());
            (active_idx, active_tab, content)
        };

        let body = if let (Some(tab), Some(section)) = (active_tab, content) {
            div()
                .id(recs_scroll_element_id(active_idx, &tab.pin.id))
                .v_flex()
                .size_full()
                .overflow_y_scroll()
                .track_scroll(&tab.recs_scroll_handle)
                .p_3()
                .bg(cx.theme().background)
                .child(section)
                .into_any_element()
        } else {
            div()
                .v_flex()
                .size_full()
                .items_center()
                .justify_center()
                .px_4()
                .bg(cx.theme().background)
                .text_sm()
                .text_color(cx.theme().muted_foreground)
                .child("Откройте пин, чтобы увидеть похожие пины")
                .into_any_element()
        };

        div()
            .id("recs-dock-panel")
            .size_full()
            .min_w(px(RIGHT_DOCK_MIN_WIDTH))
            .on_prepaint(move |bounds, _, cx| {
                let measured_w = f32::from(bounds.size.width);
                _ = weak_app.update(cx, |app, cx| {
                    if should_update_recs_panel_width(app.recs_panel_width, measured_w) {
                        app.update_recs_panel_width(measured_w, cx);
                    }
                });
            })
            .child(body)
    }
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

fn collect_clamped_horizontal_splits(
    node: &gpui_kit::component::dock::PaneNode,
    area: &DockArea,
    cx: &App,
    updates: &mut Vec<(gpui_kit::component::dock::NodeId, Vec<Pixels>)>,
) {
    use gpui_kit::component::dock::PaneRef;

    if let PaneRef::Split {
        axis,
        children,
        sizes,
    } = node.kind()
    {
        for child in children {
            collect_clamped_horizontal_splits(child, area, cx, updates);
        }

        if axis == Axis::Horizontal && children.len() == sizes.len() && sizes.iter().all(Option::is_some) {
            let current: Vec<f32> = sizes
                .iter()
                .filter_map(|s| s.map(f32::from))
                .collect();
            let mins: Vec<f32> = children
                .iter()
                .map(|child| pane_node_min_width(child, area, cx).max(DOCK_LAYOUT_HARD_MIN_SIZE))
                .collect();
            let clamped = clamp_split_sizes_to_mins(&current, &mins);
            if current
                .iter()
                .zip(clamped.iter())
                .any(|(cur, next)| (*cur - *next).abs() > 0.5)
            {
                updates.push((node.id(), clamped.into_iter().map(px).collect()));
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

        let left_open_w = if area.is_dock_open(DockPlacement::Left) {
            area.dock_size(DockPlacement::Left).map(f32::from).unwrap_or(0.0)
        } else {
            0.0
        };
        let right_open_w = if area.is_dock_open(DockPlacement::Right) {
            area.dock_size(DockPlacement::Right).map(f32::from).unwrap_or(0.0)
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
                area.dock_size(DockPlacement::Left).map(f32::from).unwrap_or(left_open_w)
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

        let mut split_updates = Vec::new();
        if let Some(center_tree) = area.layout(DockPlacement::Center) {
            collect_clamped_horizontal_splits(center_tree.root(), area, cx, &mut split_updates);
        }
        for (node_id, sizes) in split_updates {
            area.set_split_sizes(node_id, sizes, window, cx);
            changed = true;
        }
    });

    changed
}
