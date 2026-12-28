use gpui_kit::component::dock::{
    DockAreaState, DockLayout, DockPlacement, DockSizing, DockState, PaneTree, PanelBuilder,
    PanelId, PanelInfo, PanelSource, PanelState, RootKind,
};
use gpui_kit::{Bounds, px, point, size};
use gpin::cache::AppCache;
use gpin::state::tabs::{compute_clamped_pan, compute_clamped_pan_in_viewport, fit_image_size};
use gpin::models::BoardsSidebarTab;
use gpin::ui::dock_panels::{
    CENTER_MIN_HEIGHT, CENTER_MIN_WIDTH, DEFAULT_BOTTOM_DOCK_HEIGHT, DEFAULT_FEED_PANEL_WIDTH,
    DEFAULT_LEFT_DOCK_WIDTH, DEFAULT_RIGHT_DOCK_WIDTH, EDITOR_PANEL_MIN_WIDTH,
    FEED_PANEL_MIN_WIDTH, LEFT_DOCK_MIN_WIDTH, PIN_DETAILS_PANEL_MIN_WIDTH,
    RIGHT_DOCK_MIN_WIDTH, WORKSPACE_DOCK_SPECS, WORKSPACE_DOCK_VERSION,
    WORKSPACE_WINDOW_MIN_HEIGHT, WORKSPACE_WINDOW_MIN_WIDTH, boards_panel_title,
    boards_panel_title_for_tab, clamp_split_sizes_to_mins, clamp_workspace_dock_state,
    default_workspace_dock_state, editor_panel_title,
    extract_restored_panel_widths, min_width_for_panel, min_width_for_panel_state,
    pin_details_panel_title, recommendations_panel_title, resolve_horizontal_split_update,
    should_update_feed_panel_width, validate_workspace_dock_state,
};
use std::path::PathBuf;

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
        assert!(LEFT_DOCK_MIN_WIDTH >= 200.0);
        assert!(FEED_PANEL_MIN_WIDTH >= 240.0);
        assert!(EDITOR_PANEL_MIN_WIDTH >= 260.0);
        assert!(PIN_DETAILS_PANEL_MIN_WIDTH >= 260.0);
        assert!(RIGHT_DOCK_MIN_WIDTH >= 240.0);
        assert!(DEFAULT_LEFT_DOCK_WIDTH >= LEFT_DOCK_MIN_WIDTH);
        assert!(DEFAULT_FEED_PANEL_WIDTH >= FEED_PANEL_MIN_WIDTH);
        assert!(DEFAULT_BOTTOM_DOCK_HEIGHT >= 180.0);
        assert!(DEFAULT_RIGHT_DOCK_WIDTH >= RIGHT_DOCK_MIN_WIDTH);
        assert!(CENTER_MIN_WIDTH >= FEED_PANEL_MIN_WIDTH + EDITOR_PANEL_MIN_WIDTH);
        assert!(CENTER_MIN_HEIGHT >= 180.0);
        assert!(WORKSPACE_WINDOW_MIN_WIDTH >= CENTER_MIN_WIDTH + LEFT_DOCK_MIN_WIDTH);
        assert!(WORKSPACE_WINDOW_MIN_HEIGHT >= CENTER_MIN_HEIGHT + DEFAULT_BOTTOM_DOCK_HEIGHT);
    }

    assert_eq!(min_width_for_panel("BoardsPanel"), Some(LEFT_DOCK_MIN_WIDTH));
    assert_eq!(min_width_for_panel("FeedPanel"), Some(FEED_PANEL_MIN_WIDTH));
    assert_eq!(min_width_for_panel("EditorPanel"), Some(EDITOR_PANEL_MIN_WIDTH));
    assert_eq!(
        min_width_for_panel("PinDetailsPanel"),
        Some(PIN_DETAILS_PANEL_MIN_WIDTH)
    );
    assert_eq!(
        min_width_for_panel("RecommendationsPanel"),
        Some(RIGHT_DOCK_MIN_WIDTH)
    );
    assert_eq!(min_width_for_panel("UnknownPanel"), None);
}

#[test]
fn dock_panel_titles_format_counts_active_pin_and_fallbacks() {
    assert_eq!(boards_panel_title(0), "Доски");
    assert_eq!(boards_panel_title(12), "Доски (12)");
    assert_eq!(
        boards_panel_title_for_tab(BoardsSidebarTab::MyBoards, 12, 4),
        "Доски (12)"
    );
    assert_eq!(
        boards_panel_title_for_tab(BoardsSidebarTab::Following, 12, 0),
        "Подписки"
    );
    assert_eq!(
        boards_panel_title_for_tab(BoardsSidebarTab::Following, 12, 4),
        "Подписки (4)"
    );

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

    // Единый Fit масштабирует изображение в центр viewport с сохранением пропорций
    assert_eq!(fit_image_size(800.0, 600.0, Some((1000, 1000))), (600.0, 600.0));
    assert_eq!(fit_image_size(400.0, 600.0, Some((1000, 1000))), (400.0, 400.0));

    // Ограничение панорамирования внутри центрального viewport (смещение от центра)
    let pan_zero = compute_clamped_pan_in_viewport(1.0, Some((1200, 1200)), -150.0, -150.0, 800.0, 600.0);
    assert_eq!(pan_zero, (0.0, 0.0));

    let (px_clamped, py_clamped) = compute_clamped_pan_in_viewport(
        2.0,
        Some((1000, 1000)),
        -2000.0,
        100.0,
        800.0,
        600.0,
    );
    // rendered = 1200x1200, viewport = 800x600 -> max_x = 200, max_y = 300
    assert_eq!(px_clamped, -200.0);
    assert_eq!(py_clamped, 100.0);

    // Fallback compute_clamped_pan использует размер 620x540
    assert_eq!(
        compute_clamped_pan(2.0, Some((1000, 1000)), -999.0, -999.0),
        (-230.0, -270.0)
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

fn temp_dock_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_dock_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    (AppCache::with_root(&root), root)
}

#[derive(Default)]
struct RecordingDockPanels {
    states: Vec<PanelState>,
    names: Vec<&'static str>,
}

impl PanelBuilder for RecordingDockPanels {
    fn build(&mut self, state: &PanelState, _: &PanelInfo) -> PanelId {
        self.states.push(state.clone());
        let leaked_name: &'static str = Box::leak(state.panel_name.clone().into_boxed_str());
        self.names.push(leaked_name);
        PanelId::from_u64(self.states.len() as u64)
    }
}

impl PanelSource for RecordingDockPanels {
    fn panel_name(&self, id: PanelId) -> &'static str {
        self.names[id.as_u64() as usize - 1]
    }

    fn is_visible(&self, _: PanelId) -> bool {
        true
    }

    fn dump(&self, id: PanelId) -> PanelState {
        self.states[id.as_u64() as usize - 1].clone()
    }
}

#[test]
fn dock_state_persistence_roundtrip_preserves_sizes_collapsed_flags_and_split_widths() {
    let (cache, root) = temp_dock_cache("roundtrip");

    let mut state = default_workspace_dock_state();
    state.center.info = PanelInfo::stack(vec![px(440.0), px(760.0)], gpui_kit::Axis::Horizontal);
    state.left_dock = Some(DockState::new(
        state.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Left,
        px(310.0),
        false,
    ));
    state.right_dock = Some(DockState::new(
        state.right_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Right,
        px(420.0),
        true,
    ));
    state.bottom_dock = Some(DockState::new(
        state.bottom_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Bottom,
        px(190.0),
        false,
    ));

    assert!(validate_workspace_dock_state(&state));
    cache.save_dock_state(&state).unwrap();
    assert!(cache.dock_state_file().is_file());

    let loaded = cache.load_dock_state().expect("dock state should load");
    assert_eq!(loaded, state);
    assert_eq!(
        extract_restored_panel_widths(&loaded),
        (Some(440.0), Some(420.0))
    );

    cache.clear_dock_state();
    assert_eq!(cache.load_dock_state(), None);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn dock_state_load_defaults_to_none_when_missing_or_corrupted() {
    let (cache, root) = temp_dock_cache("corrupted");
    assert_eq!(cache.load_dock_state(), None);

    std::fs::write(cache.dock_state_file(), "{invalid dock json").unwrap();
    assert_eq!(cache.load_dock_state(), None);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn validate_workspace_dock_state_accepts_valid_layouts_and_rejects_invalid_ones() {
    let valid = default_workspace_dock_state();
    assert!(validate_workspace_dock_state(&valid));
    assert_eq!(valid.version, Some(WORKSPACE_DOCK_VERSION));

    // Свернуть все скрываемые доки — валидно
    let mut collapsed = valid.clone();
    collapsed.left_dock = Some(DockState::new(
        valid.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Left,
        px(280.0),
        false,
    ));
    collapsed.right_dock = Some(DockState::new(
        valid.right_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Right,
        px(360.0),
        false,
    ));
    collapsed.bottom_dock = Some(DockState::new(
        valid.bottom_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Bottom,
        px(160.0),
        false,
    ));
    assert!(validate_workspace_dock_state(&collapsed));

    // Неверная или отсутствующая версия — отклоняется
    let mut wrong_version = valid.clone();
    wrong_version.version = None;
    assert!(!validate_workspace_dock_state(&wrong_version));
    wrong_version.version = Some(999);
    assert!(!validate_workspace_dock_state(&wrong_version));

    // Потеря одной из обязательных панелей (RecommendationsPanel) — отклоняется
    let mut missing_panel = valid.clone();
    missing_panel.right_dock = None;
    assert!(!validate_workspace_dock_state(&missing_panel));

    // Дублирование панели — отклоняется
    let mut duplicate_panel = valid.clone();
    duplicate_panel.right_dock = Some(DockState::new(
        valid.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Right,
        px(340.0),
        true,
    ));
    assert!(!validate_workspace_dock_state(&duplicate_panel));

    // Несоответствие placement слоту — отклоняется
    let mut wrong_placement = valid.clone();
    wrong_placement.left_dock = Some(DockState::new(
        valid.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Right,
        px(240.0),
        true,
    ));
    assert!(!validate_workspace_dock_state(&wrong_placement));

    // Нулевой или NaN размер дока — отклоняется
    let mut zero_dock_size = valid.clone();
    zero_dock_size.bottom_dock = Some(DockState::new(
        valid.bottom_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Bottom,
        px(0.0),
        true,
    ));
    assert!(!validate_workspace_dock_state(&zero_dock_size));

    let mut nan_dock_size = valid.clone();
    nan_dock_size.left_dock = Some(DockState::new(
        valid.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Left,
        px(f32::NAN),
        true,
    ));
    assert!(!validate_workspace_dock_state(&nan_dock_size));

    // Выход active_index за пределы вкладок — отклоняется
    let mut bad_tab_ix = valid.clone();
    bad_tab_ix.center.children[0].info = PanelInfo::tabs(5);
    assert!(!validate_workspace_dock_state(&bad_tab_ix));
}

#[test]
fn dock_area_state_pane_tree_conversion_roundtrips_workspace_panels() {
    let mut state = default_workspace_dock_state();
    state.center.info = PanelInfo::stack(vec![px(415.0), px(785.0)], gpui_kit::Axis::Horizontal);
    state.left_dock = Some(DockState::new(
        state.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Left,
        px(275.0),
        false,
    ));

    let mut panels = RecordingDockPanels::default();
    let center_tree = PaneTree::from_state(&state.center, RootKind::Split, &mut panels);
    let left_tree = PaneTree::from_state(
        state.left_dock.as_ref().unwrap().panel(),
        RootKind::Any,
        &mut panels,
    );
    let right_tree = PaneTree::from_state(
        state.right_dock.as_ref().unwrap().panel(),
        RootKind::Any,
        &mut panels,
    );
    let bottom_tree = PaneTree::from_state(
        state.bottom_dock.as_ref().unwrap().panel(),
        RootKind::Any,
        &mut panels,
    );

    assert_eq!(
        panels.names,
        vec![
            "FeedPanel",
            "EditorPanel",
            "BoardsPanel",
            "RecommendationsPanel",
            "PinDetailsPanel",
        ]
    );

    let rebuilt = DockAreaState {
        version: state.version,
        center: center_tree.to_state(&panels),
        left_dock: Some(DockState::new(
            left_tree.to_state(&panels),
            DockPlacement::Left,
            state.left_dock.as_ref().unwrap().size(),
            state.left_dock.as_ref().unwrap().open(),
        )),
        right_dock: Some(DockState::new(
            right_tree.to_state(&panels),
            DockPlacement::Right,
            state.right_dock.as_ref().unwrap().size(),
            state.right_dock.as_ref().unwrap().open(),
        )),
        bottom_dock: Some(DockState::new(
            bottom_tree.to_state(&panels),
            DockPlacement::Bottom,
            state.bottom_dock.as_ref().unwrap().size(),
            state.bottom_dock.as_ref().unwrap().open(),
        )),
    };

    assert_eq!(rebuilt, state);
    assert!(validate_workspace_dock_state(&rebuilt));
}

#[test]
fn dock_min_widths_clamp_restored_docks_and_center_splits_accurately() {
    // Вычисление минимальной ширины по дереву панелей
    let default_state = default_workspace_dock_state();
    assert_eq!(min_width_for_panel_state(&default_state.center), CENTER_MIN_WIDTH);
    assert_eq!(
        min_width_for_panel_state(default_state.left_dock.as_ref().unwrap().panel()),
        LEFT_DOCK_MIN_WIDTH
    );
    assert_eq!(
        min_width_for_panel_state(default_state.right_dock.as_ref().unwrap().panel()),
        RIGHT_DOCK_MIN_WIDTH
    );

    // Слишком узкий слот расширяется за счёт свободного соседа с сохранением общей ширины
    let clamped_left_too_small =
        clamp_split_sizes_to_mins(&[120.0, 780.0], &[FEED_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH]);
    assert_eq!(
        clamped_left_too_small,
        vec![FEED_PANEL_MIN_WIDTH, 900.0 - FEED_PANEL_MIN_WIDTH]
    );

    let clamped_right_too_small =
        clamp_split_sizes_to_mins(&[760.0, 140.0], &[FEED_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH]);
    assert_eq!(
        clamped_right_too_small,
        vec![900.0 - EDITOR_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH]
    );

    // Когда 0.0 означает гибкий второй слот, зажимается только первый
    let clamped_unconstrained =
        clamp_split_sizes_to_mins(&[150.0, 0.0], &[FEED_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH]);
    assert_eq!(clamped_unconstrained, vec![FEED_PANEL_MIN_WIDTH, 0.0]);

    // Слишком узкое окно пропорционально делит доступную ширину, не выходя за границы
    let narrow_total = clamp_split_sizes_to_mins(
        &[100.0, 170.0],
        &[FEED_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH],
    );
    assert!((narrow_total.iter().sum::<f32>() - 270.0).abs() < 0.01);
    assert!(narrow_total[0] > 0.0 && narrow_total[1] > 0.0);

    // Восстановленное состояние с заниженными размерами всех панелей выправляется к минимумам
    let mut cramped = default_state.clone();
    cramped.center.info = PanelInfo::stack(vec![px(140.0), px(760.0)], gpui_kit::Axis::Horizontal);
    cramped.left_dock = Some(DockState::new(
        default_state.left_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Left,
        px(110.0),
        true,
    ));
    cramped.right_dock = Some(DockState::new(
        default_state.right_dock.as_ref().unwrap().panel().clone(),
        DockPlacement::Right,
        px(130.0),
        true,
    ));

    clamp_workspace_dock_state(&mut cramped);
    assert_eq!(cramped.left_dock.as_ref().unwrap().size(), px(LEFT_DOCK_MIN_WIDTH));
    assert_eq!(
        cramped.right_dock.as_ref().unwrap().size(),
        px(RIGHT_DOCK_MIN_WIDTH)
    );
    assert_eq!(
        cramped.center.info.sizes().cloned().unwrap(),
        vec![
            px(FEED_PANEL_MIN_WIDTH),
            px(900.0 - FEED_PANEL_MIN_WIDTH)
        ]
    );
    assert_eq!(
        extract_restored_panel_widths(&cramped),
        (Some(FEED_PANEL_MIN_WIDTH), Some(RIGHT_DOCK_MIN_WIDTH))
    );
}

#[test]
fn live_horizontal_split_enforces_min_widths_even_with_flex_slot_or_silent_rescale() {
    let mins = [FEED_PANEL_MIN_WIDTH, EDITOR_PANEL_MIN_WIDTH];

    // 1. Стартовый layout [Some(380), None] до первого измерения (area_center_width = 0)
    // не должен превращать None в Some(px(0.0)).
    assert_eq!(
        resolve_horizontal_split_update(&[Some(px(380.0)), None], None, &mins, 0.0),
        None
    );

    // 2. Если дерево хранит гибкий второй слот (None), а на экране лента сжалась ниже 280px,
    // обновление выправляет живые размеры без потери ширины контейнера.
    let shrunk_feed = resolve_horizontal_split_update(
        &[Some(px(380.0)), None],
        Some(&[180.0, 520.0]),
        &mins,
        700.0,
    )
    .expect("shrunk live feed width should be clamped");
    assert_eq!(
        shrunk_feed,
        (
            vec![Some(px(FEED_PANEL_MIN_WIDTH)), Some(px(700.0 - FEED_PANEL_MIN_WIDTH))],
            false,
        )
    );

    // 3. Если ResizableState сохранил неактуальные размеры и не успел отдать контейнер целиком,
    // остаток (590 - 380 = 210 < 280) распределяется и зажимается к [310, 280].
    let cramped_flex_editor = resolve_horizontal_split_update(
        &[Some(px(380.0)), None],
        Some(&[380.0, 100.0]),
        &mins,
        590.0,
    )
    .expect("under-allocated flex editor should borrow from feed down to min width");
    assert_eq!(
        cramped_flex_editor,
        (
            vec![
                Some(px(590.0 - EDITOR_PANEL_MIN_WIDTH)),
                Some(px(EDITOR_PANEL_MIN_WIDTH)),
            ],
            false,
        )
    );

    // 4. Если после adjust_to_container_size живой ResizableState сжался,
    // а PaneTree уже совпадает с target [280, 320], возвращается флаг сброса кэша = true.
    let silent_rescale = resolve_horizontal_split_update(
        &[Some(px(FEED_PANEL_MIN_WIDTH)), Some(px(320.0))],
        Some(&[190.0, 410.0]),
        &mins,
        600.0,
    )
    .expect("silent rescale below min width must force reconcile");
    assert_eq!(
        silent_rescale,
        (
            vec![Some(px(FEED_PANEL_MIN_WIDTH)), Some(px(320.0))],
            true,
        )
    );

    // 5. Когда обе панели в пределах минимумов, лишних обновлений нет.
    assert_eq!(
        resolve_horizontal_split_update(
            &[Some(px(380.0)), Some(px(420.0))],
            Some(&[380.0, 420.0]),
            &mins,
            800.0,
        ),
        None
    );
}
