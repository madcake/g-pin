use crate::models::{BoardSelectionTarget, BoardsSidebarTab};
use crate::state::PinterestApp;
use crate::ui::feed::{feed_header_title, render_feed_column};
use crate::ui::pin_actions::render_pin_actions_and_meta;
use crate::ui::recs_grid::render_recs_section;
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
pub const CENTER_MIN_WIDTH: f32 = 420.0;
pub const CENTER_MIN_HEIGHT: f32 = 200.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DockPanelSpec {
    pub panel_name: &'static str,
    pub placement: DockPlacement,
    pub collapsible: bool,
    pub closable: bool,
}

pub const WORKSPACE_DOCK_SPECS: [DockPanelSpec; 5] = [
    DockPanelSpec {
        panel_name: "BoardsPanel",
        placement: DockPlacement::Left,
        collapsible: true,
        closable: false,
    },
    DockPanelSpec {
        panel_name: "FeedPanel",
        placement: DockPlacement::Center,
        collapsible: false,
        closable: false,
    },
    DockPanelSpec {
        panel_name: "EditorPanel",
        placement: DockPlacement::Center,
        collapsible: false,
        closable: false,
    },
    DockPanelSpec {
        panel_name: "PinDetailsPanel",
        placement: DockPlacement::Bottom,
        collapsible: true,
        closable: false,
    },
    DockPanelSpec {
        panel_name: "RecommendationsPanel",
        placement: DockPlacement::Right,
        collapsible: true,
        closable: false,
    },
];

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

pub fn editor_base_image_width(viewport_width: Option<f32>) -> f32 {
    match viewport_width {
        Some(w) if w > 0.0 => (w * 0.92).max(460.0),
        _ => 620.0,
    }
}

struct WorkspaceDockAppContext {
    active_build_app: Option<Entity<PinterestApp>>,
    weak_app: WeakEntity<PinterestApp>,
}

impl Global for WorkspaceDockAppContext {}

fn resolve_workspace_app(cx: &App) -> Option<Entity<PinterestApp>> {
    let ctx = cx.try_global::<WorkspaceDockAppContext>()?;
    ctx.active_build_app
        .clone()
        .or_else(|| ctx.weak_app.upgrade())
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

pub fn register_workspace_panels(app: Entity<PinterestApp>, cx: &mut App) {
    cx.set_global(WorkspaceDockAppContext {
        active_build_app: Some(app.clone()),
        weak_app: app.downgrade(),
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
        let app = resolve_workspace_app(cx).expect("WorkspaceDockAppContext missing for EditorPanel");
        panel_handle(cx.new(|cx| EditorPanel::new(app, cx))) as Arc<dyn BasePanelView>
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
    window: &mut Window,
    cx: &mut App,
) {
    let boards_panel = cx.new(|cx| BoardsPanel::new(app.clone(), cx));
    let feed_panel = cx.new(|cx| FeedPanel::new(app.clone(), cx));
    let editor_panel = cx.new(|cx| EditorPanel::new(app.clone(), cx));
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
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Rc<DockSkin>) {
    build_workspace_dock_with_state(app, None, window, cx)
}

pub fn build_workspace_dock_with_state(
    app: Entity<PinterestApp>,
    saved_state: Option<&DockAreaState>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Rc<DockSkin>) {
    let (dock_area, dock_skin) =
        DockSkin::dock_area("main-dock", Some(WORKSPACE_DOCK_VERSION), window, cx);

    register_workspace_panels(app.clone(), cx);

    let restored = if let Some(state) = saved_state {
        if validate_workspace_dock_state(state) {
            dock_area
                .update(cx, |area, cx| {
                    area.set_center_min_size(
                        size(px(CENTER_MIN_WIDTH), px(CENTER_MIN_HEIGHT)),
                        cx,
                    );
                    area.load(state.clone(), window, cx)
                })
                .is_ok()
        } else {
            false
        }
    } else {
        false
    };

    if !restored {
        apply_default_workspace_dock(&dock_area, app, window, cx);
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
}

impl EditorPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            _app_observer,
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
                .overflow_y_scroll()
                .p_3()
                .bg(cx.theme().background)
                .child(render_pin_actions_and_meta(app, &app_entity, &tab, cx))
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
        let (active_tab, content) = {
            let app = self.app.read(cx);
            let active_idx = app.active_tab_idx.unwrap_or(0);
            let active_tab = app.open_tabs.get(active_idx).cloned();
            let content = active_tab
                .as_ref()
                .map(|tab| render_recs_section(tab, &app_entity, cx).into_any_element());
            (active_tab, content)
        };

        let body = if let Some(section) = content {
            let _ = active_tab;
            div()
                .id("recs-panel-scroll")
                .v_flex()
                .size_full()
                .overflow_y_scroll()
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
