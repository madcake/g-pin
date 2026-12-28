use super::layout::{
    boards_panel_title_for_tab, clamp_workspace_dock_state, editor_panel_title,
    enforce_workspace_dock_min_sizes, pin_details_panel_title, recommendations_panel_title,
    should_update_feed_panel_width, should_update_recs_panel_width, validate_workspace_dock_state,
    CENTER_MIN_HEIGHT, CENTER_MIN_WIDTH, DEFAULT_BOTTOM_DOCK_HEIGHT, DEFAULT_FEED_PANEL_WIDTH,
    DEFAULT_LEFT_DOCK_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, EDITOR_PANEL_MIN_WIDTH,
    FEED_PANEL_MIN_WIDTH, WORKSPACE_DOCK_VERSION,
};
use crate::models::BoardSelectionTarget;
use crate::state::PinterestApp;
use crate::ui::feed::{feed_header_title, render_feed_column};
use crate::ui::pin_actions::render_pin_actions_and_meta;
use crate::ui::recs_grid::{
    recs_scroll_element_id, render_recs_section, should_auto_load_more_recs,
};
use crate::ui::scroll_indicator::render_scroll_overlay;
use crate::ui::sidebar::render_sidebar;
use crate::ui::tab_bar::render_tab_bar;
use crate::ui::zoom_viewer::render_zoom_viewer;
use gpui_kit::component::dock::{
    panel_handle, register_panel, BasePanel, BasePanelView, DockArea, DockAreaState, DockLayout,
    DockPlacement, DockSkin, Panel, PanelControl, PanelEvent,
};
use gpui_kit::component::*;
use gpui_kit::*;
use std::cell::Cell;
use std::rc::Rc;
use std::sync::Arc;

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
        let app =
            resolve_workspace_app(cx).expect("WorkspaceDockAppContext missing for BoardsPanel");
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
        let app = resolve_workspace_app(cx)
            .expect("WorkspaceDockAppContext missing for PinDetailsPanel");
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
    last_enforced_width: Rc<Cell<f32>>,
    _app_observer: Subscription,
}

impl FeedPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            last_enforced_width: Rc::new(Cell::new(0.0)),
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
        let last_enforced_w = Rc::clone(&self.last_enforced_width);
        let (dock_area, content) = {
            let app = self.app.read(cx);
            (
                app.dock_area.downgrade(),
                render_feed_column(app, &app_entity, cx).into_any_element(),
            )
        };

        div()
            .id("feed-dock-panel")
            .size_full()
            .min_w_0()
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let measured_w = f32::from(bounds.size.width);
                let mut should_enforce = false;
                let prev_w = last_enforced_w.get();
                if measured_w > 10.0 && (prev_w - measured_w).abs() > 0.5 {
                    last_enforced_w.set(measured_w);
                    should_enforce = measured_w + 0.5 < FEED_PANEL_MIN_WIDTH;
                }
                _ = weak_app.update(cx, |app, cx| {
                    if should_update_feed_panel_width(app.col2_width, measured_w) {
                        app.col2_width = measured_w;
                        cx.notify();
                    }
                });
                if should_enforce {
                    let dock_area = dock_area.clone();
                    window.defer(cx, move |window, cx| {
                        if let Some(dock_area) = dock_area.upgrade() {
                            let _ = enforce_workspace_dock_min_sizes(&dock_area, window, cx);
                        }
                    });
                }
            })
            .child(content)
    }
}

pub struct EditorPanel {
    app: Entity<PinterestApp>,
    focus_handle: FocusHandle,
    last_enforced_width: Rc<Cell<f32>>,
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
            last_enforced_width: Rc::new(Cell::new(0.0)),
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
        let last_enforced_w = Rc::clone(&self.last_enforced_width);
        let app = self.app.read(cx);
        let dock_area = app.dock_area.downgrade();
        let active_idx = app.active_tab_idx.unwrap_or(0);
        let active_tab = app.open_tabs.get(active_idx).cloned();
        let tab_bar = render_tab_bar(app, &app_entity, cx);

        div()
            .id("editor-dock-panel")
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .overflow_hidden()
            .on_prepaint(move |bounds, window, cx| {
                let measured_w = f32::from(bounds.size.width);
                if measured_w > 10.0 && (last_enforced_w.get() - measured_w).abs() > 0.5 {
                    last_enforced_w.set(measured_w);
                    if measured_w + 0.5 < EDITOR_PANEL_MIN_WIDTH {
                        let dock_area = dock_area.clone();
                        window.defer(cx, move |window, cx| {
                            if let Some(dock_area) = dock_area.upgrade() {
                                let _ = enforce_workspace_dock_min_sizes(&dock_area, window, cx);
                            }
                        });
                    }
                }
            })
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
                .min_w_0()
                .overflow_y_scroll()
                .p_3()
                .bg(cx.theme().background)
                .child(render_pin_actions_and_meta(app, &app_entity, &tab, cx))
                .into_any_element()
        } else {
            div()
                .v_flex()
                .size_full()
                .min_w_0()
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
    last_observed_scroll: Rc<Cell<(f32, f32)>>,
    _app_observer: Subscription,
}

impl RecommendationsPanel {
    pub fn new(app: Entity<PinterestApp>, cx: &mut Context<Self>) -> Self {
        let _app_observer = cx.observe(&app, |_, _, cx| cx.notify());
        Self {
            app,
            focus_handle: cx.focus_handle(),
            last_observed_scroll: Rc::new(Cell::new((0.0, 0.0))),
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
            let weak_obs = app_entity.downgrade();
            let weak_top = app_entity.downgrade();
            let has_bookmark = tab.rec_bookmark.is_some();
            let is_loading_recs = tab.is_loading_recs;
            let last_observed = Rc::clone(&self.last_observed_scroll);

            div()
                .relative()
                .size_full()
                .bg(cx.theme().background)
                .child(
                    div()
                        .id(recs_scroll_element_id(active_idx, &tab.pin.id))
                        .v_flex()
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&tab.recs_scroll_handle)
                        .pt_3()
                        .pb_3()
                        .pl_3()
                        .pr_4()
                        .child(section),
                )
                .child(render_scroll_overlay(
                    "recs-scrollbar",
                    "btn-recs-scroll-top",
                    &tab.recs_scroll_handle,
                    last_observed,
                    "Вернуться к началу рекомендаций",
                    move |offset_y, max_offset_y, rendered_metrics, live_metrics, window, cx| {
                        let needs_more = should_auto_load_more_recs(
                            offset_y,
                            max_offset_y,
                            has_bookmark,
                            is_loading_recs,
                        );
                        let visibility_changed = live_metrics.show_back_to_top
                            != rendered_metrics.show_back_to_top
                            || (live_metrics.show_back_to_top
                                && live_metrics.percent != rendered_metrics.percent);
                        if needs_more || visibility_changed {
                            let weak_sync = weak_obs.clone();
                            window.defer(cx, move |_, cx| {
                                _ = weak_sync.update(cx, |state, cx| {
                                    if needs_more {
                                        state.load_more_tab_recs(cx);
                                    } else {
                                        cx.notify();
                                    }
                                });
                            });
                        }
                    },
                    move |_, cx| {
                        _ = weak_top.update(cx, |state, cx| {
                            state.scroll_active_tab_recs_to_top(cx);
                        });
                    },
                    cx,
                ))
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
            .min_w_0()
            .overflow_hidden()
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
