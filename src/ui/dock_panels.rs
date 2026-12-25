use crate::state::PinterestApp;
use crate::ui::feed::{feed_header_title, render_feed_column};
use crate::ui::pin_actions::render_pin_actions_and_meta;
use crate::ui::recs_grid::render_recs_section;
use crate::ui::sidebar::render_sidebar;
use crate::ui::tab_bar::render_tab_bar;
use crate::ui::zoom_viewer::render_zoom_viewer;
use gpui_kit::component::dock::{
    BasePanel, DockArea, DockLayout, DockPlacement, DockSkin, Panel, PanelControl, PanelEvent,
    panel_handle,
};
use gpui_kit::component::*;
use gpui_kit::*;
use std::rc::Rc;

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

pub fn build_workspace_dock(
    app: Entity<PinterestApp>,
    window: &mut Window,
    cx: &mut App,
) -> (Entity<DockArea>, Rc<DockSkin>) {
    let (dock_area, dock_skin) = DockSkin::dock_area("main-dock", Some(1), window, cx);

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
        boards_panel_title(self.app.read(cx).boards.len())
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
        let board_name = app.selected_board().map(|b| b.name);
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
