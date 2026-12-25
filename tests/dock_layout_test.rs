use gpui_kit::component::dock::{DockLayout, DockPlacement, DockSizing, PaneTree, PanelId, RootKind};
use gpui_kit::{Bounds, px, point, size};
use grab_pinterest::state::tabs::{compute_clamped_pan, compute_clamped_pan_in_viewport};
use grab_pinterest::ui::dock_panels::{
    CENTER_MIN_HEIGHT, CENTER_MIN_WIDTH, DEFAULT_BOTTOM_DOCK_HEIGHT, DEFAULT_FEED_PANEL_WIDTH,
    DEFAULT_LEFT_DOCK_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, WORKSPACE_DOCK_SPECS, boards_panel_title,
    editor_base_image_width, editor_panel_title, pin_details_panel_title,
    recommendations_panel_title, should_update_feed_panel_width,
};

#[test]
fn workspace_dock_specs_match_five_panel_architecture() {
    assert_eq!(WORKSPACE_DOCK_SPECS.len(), 5);

    assert_eq!(WORKSPACE_DOCK_SPECS[0].panel_name, "BoardsPanel");
    assert_eq!(WORKSPACE_DOCK_SPECS[0].placement, DockPlacement::Left);
    assert!(WORKSPACE_DOCK_SPECS[0].collapsible);
    assert!(!WORKSPACE_DOCK_SPECS[0].closable);

    assert_eq!(WORKSPACE_DOCK_SPECS[1].panel_name, "FeedPanel");
    assert_eq!(WORKSPACE_DOCK_SPECS[1].placement, DockPlacement::Center);
    assert!(!WORKSPACE_DOCK_SPECS[1].collapsible);
    assert!(!WORKSPACE_DOCK_SPECS[1].closable);

    assert_eq!(WORKSPACE_DOCK_SPECS[2].panel_name, "EditorPanel");
    assert_eq!(WORKSPACE_DOCK_SPECS[2].placement, DockPlacement::Center);
    assert!(!WORKSPACE_DOCK_SPECS[2].collapsible);
    assert!(!WORKSPACE_DOCK_SPECS[2].closable);

    assert_eq!(WORKSPACE_DOCK_SPECS[3].panel_name, "PinDetailsPanel");
    assert_eq!(WORKSPACE_DOCK_SPECS[3].placement, DockPlacement::Bottom);
    assert!(WORKSPACE_DOCK_SPECS[3].collapsible);
    assert!(!WORKSPACE_DOCK_SPECS[3].closable);

    assert_eq!(WORKSPACE_DOCK_SPECS[4].panel_name, "RecommendationsPanel");
    assert_eq!(WORKSPACE_DOCK_SPECS[4].placement, DockPlacement::Right);
    assert!(WORKSPACE_DOCK_SPECS[4].collapsible);
    assert!(!WORKSPACE_DOCK_SPECS[4].closable);

    // Суммарные размеры по умолчанию оставляют не меньше минимального места для центра
    const {
        assert!(DEFAULT_LEFT_DOCK_WIDTH >= 200.0);
        assert!(DEFAULT_FEED_PANEL_WIDTH >= 300.0);
        assert!(DEFAULT_BOTTOM_DOCK_HEIGHT >= 180.0);
        assert!(DEFAULT_RIGHT_DOCK_WIDTH >= 280.0);
        assert!(CENTER_MIN_WIDTH >= 400.0);
        assert!(CENTER_MIN_HEIGHT >= 180.0);
    }
}

#[test]
fn dock_panel_titles_format_counts_active_pin_and_fallbacks() {
    assert_eq!(boards_panel_title(0), "Доски");
    assert_eq!(boards_panel_title(12), "Доски (12)");

    assert_eq!(editor_panel_title(None), "Изображение");
    assert_eq!(editor_panel_title(Some("   ")), "Изображение");
    assert_eq!(
        editor_panel_title(Some("Scandinavian Interior")),
        "Изображение · Scandinavian Interior"
    );

    let long_title = "Очень длинный заголовок пина который превышает сорок символов по длине";
    let editor_short = editor_panel_title(Some(long_title));
    let expected_prefix: String = long_title.chars().take(40).collect();
    assert_eq!(editor_short, format!("Изображение · {expected_prefix}"));

    assert_eq!(pin_details_panel_title(None), "Описание пина");
    assert_eq!(pin_details_panel_title(Some("")), "Описание пина");
    assert_eq!(
        pin_details_panel_title(Some("Poster Design")),
        "Описание пина · Poster Design"
    );
    assert_eq!(
        pin_details_panel_title(Some(long_title)),
        format!("Описание пина · {expected_prefix}")
    );

    assert_eq!(recommendations_panel_title(None), "Рекомендации");
    assert_eq!(recommendations_panel_title(Some(0)), "Рекомендации");
    assert_eq!(recommendations_panel_title(Some(25)), "Рекомендации (25)");
}

#[test]
fn feed_width_tracking_and_editor_viewport_zoom_helpers_behave_accurately() {
    // Слишком узкие / фиктивные prepaint-ширины и дребезг <= 4px игнорируются
    assert!(!should_update_feed_panel_width(380.0, 0.0));
    assert!(!should_update_feed_panel_width(380.0, 120.0));
    assert!(!should_update_feed_panel_width(380.0, 383.5));
    assert!(should_update_feed_panel_width(380.0, 385.0));
    assert!(should_update_feed_panel_width(380.0, 320.0));

    // Базовая ширина изображения в центральном editor-окне масштабируется с порогом 460px
    assert_eq!(editor_base_image_width(None), 620.0);
    assert_eq!(editor_base_image_width(Some(0.0)), 620.0);
    assert_eq!(editor_base_image_width(Some(400.0)), 460.0);
    assert!((editor_base_image_width(Some(1000.0)) - 920.0).abs() < 0.01);

    // Ограничение панорамирования внутри широкого и высокого центрального viewport
    let pan_zero = compute_clamped_pan_in_viewport(1.0, Some((1200, 1200)), -150.0, -150.0, 800.0, 600.0, 736.0);
    assert_eq!(pan_zero, (0.0, 0.0));

    let (px_clamped, py_clamped) = compute_clamped_pan_in_viewport(
        2.0,
        Some((1000, 1000)),
        -2000.0,
        100.0,
        800.0,
        600.0,
        736.0,
    );
    // rendered_w = 1472, viewport = 800 -> min_x = -672
    assert_eq!(px_clamped, -672.0);
    assert_eq!(py_clamped, 0.0);

    // Fallback compute_clamped_pan сохраняет прежнее поведение
    assert_eq!(
        compute_clamped_pan(2.0, Some((1000, 1000)), -999.0, -999.0),
        (-424.0, -380.0)
    );
}

#[test]
fn dock_sizing_and_pane_tree_enforces_constraints_for_all_edges() {
    let area_bounds = Bounds {
        origin: point(px(0.0), px(0.0)),
        size: size(px(1400.0), px(900.0)),
    };

    // Левый dock не может занять место правого dock и минимального центра
    let left_sizing = DockSizing::new(DockPlacement::Left)
        .with_area_bounds(area_bounds)
        .with_opposite_dock_size(px(DEFAULT_RIGHT_DOCK_WIDTH));
    let max_left = left_sizing.clamp(px(1300.0));
    assert!(max_left < px(1400.0 - DEFAULT_RIGHT_DOCK_WIDTH));
    assert_eq!(
        left_sizing.size_from_pointer(point(px(DEFAULT_LEFT_DOCK_WIDTH), px(200.0))),
        px(DEFAULT_LEFT_DOCK_WIDTH)
    );

    // Правый dock рассчитывается от правого края области
    let right_sizing = DockSizing::new(DockPlacement::Right)
        .with_area_bounds(area_bounds)
        .with_opposite_dock_size(px(DEFAULT_LEFT_DOCK_WIDTH));
    assert_eq!(
        right_sizing.size_from_pointer(point(
            px(1400.0 - DEFAULT_RIGHT_DOCK_WIDTH),
            px(200.0)
        )),
        px(DEFAULT_RIGHT_DOCK_WIDTH)
    );

    // Нижний dock рассчитывается от нижней границы области
    let bottom_sizing = DockSizing::new(DockPlacement::Bottom).with_area_bounds(area_bounds);
    assert_eq!(
        bottom_sizing.size_from_pointer(point(
            px(500.0),
            px(900.0 - DEFAULT_BOTTOM_DOCK_HEIGHT)
        )),
        px(DEFAULT_BOTTOM_DOCK_HEIGHT)
    );

    // PaneTree и DockLayout корректно конструируются без дублирования контейнеров
    let tree = PaneTree::new(RootKind::Split);
    assert_eq!(tree.root_kind(), RootKind::Split);
    assert_eq!(tree.panels().count(), 0);
    let _empty_h_split = DockLayout::h_split();
    let _empty_tabs = DockLayout::tabs();
    let _ = PanelId::from_u64(1);
}
