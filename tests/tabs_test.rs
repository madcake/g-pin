use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::{Selectable as _, Sizable as _, Size};
use gpui_kit::px;
use gpin::models::PinData;
use gpin::state::tabs::{
    OpenTabAction, TabMetaState, TabOpenMode, apply_open_pin_preview_or_new,
    close_tabs_to_right_vec, next_active_tab_after_open, reorder_tabs_vec,
    resolve_tab_open_action, retain_only_tab_idx, tab_open_mode_for_click,
    tab_open_mode_for_click_count, tab_open_mode_for_mouse_down,
};
use gpin::ui::tab_bar::{
    TAB_LABEL_MAX_CHARS, TAB_MAX_WIDTH, format_pin_tab_title, tab_click_should_duplicate_count,
};

fn sample_pin(id: &str, title: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "Alice".into(),
        board: "Design".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 3,
    }
}

#[test]
fn tab_open_mode_distinguishes_single_click_preview_and_double_click_new_tab() {
    assert_eq!(tab_open_mode_for_click_count(0), TabOpenMode::Preview);
    assert_eq!(tab_open_mode_for_click_count(1), TabOpenMode::Preview);
    assert_eq!(tab_open_mode_for_click_count(2), TabOpenMode::NewPinnedTab);
    assert_eq!(tab_open_mode_for_click_count(3), TabOpenMode::NewPinnedTab);
    assert_eq!(
        tab_open_mode_for_click(1, true),
        TabOpenMode::NewPinnedTabBackground
    );
    assert_eq!(
        tab_open_mode_for_click(0, true),
        TabOpenMode::NewPinnedTabBackground
    );
    assert_eq!(tab_open_mode_for_click(1, false), TabOpenMode::Preview);

    let cmd_click_event = gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Left,
        click_count: 1,
        modifiers: gpui_kit::Modifiers::command(),
        ..Default::default()
    };
    assert_eq!(
        tab_open_mode_for_mouse_down(&cmd_click_event),
        Some(TabOpenMode::NewPinnedTabBackground)
    );

    let middle_click_event = gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Middle,
        click_count: 1,
        ..Default::default()
    };
    assert_eq!(
        tab_open_mode_for_mouse_down(&middle_click_event),
        Some(TabOpenMode::NewPinnedTabBackground)
    );

    let ctrl_click_event = gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Left,
        click_count: 1,
        modifiers: gpui_kit::Modifiers::control(),
        ..Default::default()
    };
    assert_eq!(
        tab_open_mode_for_mouse_down(&ctrl_click_event),
        Some(if cfg!(target_os = "macos") {
            TabOpenMode::Preview
        } else {
            TabOpenMode::NewPinnedTabBackground
        })
    );

    let plain_click_event = gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Left,
        click_count: 1,
        ..Default::default()
    };
    assert_eq!(
        tab_open_mode_for_mouse_down(&plain_click_event),
        Some(TabOpenMode::Preview)
    );

    let right_click_event = gpui_kit::MouseDownEvent {
        button: gpui_kit::MouseButton::Right,
        click_count: 1,
        ..Default::default()
    };
    assert_eq!(tab_open_mode_for_mouse_down(&right_click_event), None);

    // 1. Нет открытых вкладок -> одиночный клик создаёт preview-таб
    assert_eq!(
        resolve_tab_open_action(&[], TabOpenMode::Preview),
        OpenTabAction::AppendNew { is_preview: true }
    );

    // 2. Есть preview-таб -> одиночный клик по другому пину заменяет именно preview-таб
    let tabs = vec![
        TabMetaState { is_preview: false },
        TabMetaState { is_preview: true },
    ];
    assert_eq!(
        resolve_tab_open_action(&tabs, TabOpenMode::Preview),
        OpenTabAction::ReplacePreviewAt(1)
    );

    // 3. Все открытые вкладки закреплены -> одиночный клик добавляет один preview-таб в конец
    let pinned_only = vec![
        TabMetaState { is_preview: false },
        TabMetaState { is_preview: false },
    ];
    assert_eq!(
        resolve_tab_open_action(&pinned_only, TabOpenMode::Preview),
        OpenTabAction::AppendNew { is_preview: true }
    );

    // 4. Двойной щелчок (NewPinnedTab) и CMD+ЛКМ (NewPinnedTabBackground) всегда создают новую закреплённую вкладку
    assert_eq!(
        resolve_tab_open_action(&tabs, TabOpenMode::NewPinnedTab),
        OpenTabAction::AppendNew { is_preview: false }
    );
    assert_eq!(
        resolve_tab_open_action(&tabs, TabOpenMode::NewPinnedTabBackground),
        OpenTabAction::AppendNew { is_preview: false }
    );
    assert_eq!(
        resolve_tab_open_action(&[], TabOpenMode::NewPinnedTab),
        OpenTabAction::AppendNew { is_preview: false }
    );

    // 5. Фоновая вкладка (CMD+ЛКМ) не переключает активный индекс, если активная вкладка уже была;
    //    если открытых вкладок ещё не было — активируется первая открытая вкладка.
    assert_eq!(
        next_active_tab_after_open(Some(1), 3, TabOpenMode::NewPinnedTabBackground),
        Some(1)
    );
    assert_eq!(
        next_active_tab_after_open(None, 0, TabOpenMode::NewPinnedTabBackground),
        Some(0)
    );
    assert_eq!(
        next_active_tab_after_open(Some(1), 3, TabOpenMode::NewPinnedTab),
        Some(3)
    );
}

#[test]
fn opening_pins_with_single_and_double_clicks_and_tab_double_click_behave_accurately() {
    let mut tabs: Vec<(String, bool, PinData)> = Vec::new();
    let p1 = sample_pin("1", "Alpha");
    let p2 = sample_pin("2", "Beta");
    let p3 = sample_pin("3", "Gamma");

    // 1. Одиночный клик по P1 -> открывается 1 preview-вкладка
    let mut active = apply_open_pin_preview_or_new(
        &mut tabs,
        None,
        &p1.id,
        tab_open_mode_for_click_count(1),
        |is_preview| {
            assert!(is_preview);
            p1.clone()
        },
    );
    assert_eq!(tabs.len(), 1);
    assert_eq!((tabs[0].0.as_str(), tabs[0].1), ("1", true));
    assert_eq!(active, Some(0));

    // 2. Одиночный клик по P2 -> заменяет существующую preview-вкладку (новая вкладка не плодится)
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p2.id,
        tab_open_mode_for_click_count(1),
        |is_preview| {
            assert!(is_preview);
            p2.clone()
        },
    );
    assert_eq!(tabs.len(), 1);
    assert_eq!((tabs[0].0.as_str(), tabs[0].1), ("2", true));
    assert_eq!(active, Some(0));

    // 3. Двойной щелчок по P3 -> открывает НОВУЮ закреплённую вкладку, не трогая preview P2
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p3.id,
        tab_open_mode_for_click_count(2),
        |is_preview| {
            assert!(!is_preview);
            p3.clone()
        },
    );
    assert_eq!(tabs.len(), 2);
    assert_eq!((tabs[0].0.as_str(), tabs[0].1), ("2", true));
    assert_eq!((tabs[1].0.as_str(), tabs[1].1), ("3", false));
    assert_eq!(active, Some(1));

    // 4. Одиночный клик по уже закреплённой P3 -> переключается на вкладку 1, не трогая preview P2
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p3.id,
        tab_open_mode_for_click_count(1),
        |_| unreachable!("pinned tab P3 must be focused directly"),
    );
    assert_eq!(tabs.len(), 2);
    assert_eq!(active, Some(1));

    // 5. Cmd+левый клик (platform_modifier = true) по P1 -> добавляет новую закреплённую вкладку в конец,
    //    но НЕ переключается на неё (активной остаётся вкладка 1)
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p1.id,
        tab_open_mode_for_click(1, true),
        |is_preview| {
            assert!(!is_preview);
            p1.clone()
        },
    );
    assert_eq!(tabs.len(), 3);
    assert_eq!((tabs[2].0.as_str(), tabs[2].1), ("1", false));
    assert_eq!(active, Some(1));

    // 6. Двойной щелчок по уже открытой вкладке (даже того же пина P3) -> создаёт копию вкладки
    assert!(tab_click_should_duplicate_count(2));
    assert!(!tab_click_should_duplicate_count(1));
    let dup_src = tabs[1].clone();
    tabs.insert(2, (dup_src.0, false, dup_src.2));
    assert_eq!(tabs.len(), 4);
    assert_eq!((tabs[1].0.as_str(), tabs[1].1), ("3", false));
    assert_eq!((tabs[2].0.as_str(), tabs[2].1), ("3", false));
}

#[test]
fn tab_reorder_close_others_and_close_right_preserve_active_index() {
    let mut items = vec!["p1", "p2", "p3", "p4"];

    // Перетаскиваем активный элемент 1 в позицию 3
    let active = reorder_tabs_vec(&mut items, Some(1), 1, 3);
    assert_eq!(items, vec!["p1", "p3", "p4", "p2"]);
    assert_eq!(active, Some(3));

    // Перетаскиваем неактивный элемент 0 в позицию 2 при активном индексе 1 -> активный смещается к 0
    let active_after = reorder_tabs_vec(&mut items, Some(1), 0, 2);
    assert_eq!(items, vec!["p3", "p4", "p1", "p2"]);
    assert_eq!(active_after, Some(0));

    // Граничные / no-op перестановки не меняют вектор и индекс
    assert_eq!(reorder_tabs_vec(&mut items, Some(2), 2, 2), Some(2));
    assert_eq!(reorder_tabs_vec(&mut items, Some(2), 9, 1), Some(2));

    // Закрыть справа от индекса 1 ("p4"): остаются 0..=1, активный 3 зажимается к 1
    let active_right = close_tabs_to_right_vec(&mut items, Some(3), 1);
    assert_eq!(items, vec!["p3", "p4"]);
    assert_eq!(active_right, Some(1));

    // Закрыть остальные, оставив индекс 1 ("p4")
    let active_only = retain_only_tab_idx(&mut items, 1);
    assert_eq!(items, vec!["p4"]);
    assert_eq!(active_only, Some(0));
}

#[test]
fn tab_title_formatting_and_gpui_kit_tab_bar_builders_construct_cleanly() {
    let short_pin = sample_pin("1", "Minimalist");
    assert_eq!(format_pin_tab_title(&short_pin), "Minimalist");

    let long_pin = sample_pin("2", "Очень длинное название пина для вкладки");
    let formatted = format_pin_tab_title(&long_pin);
    assert!(formatted.ends_with('…'));
    assert_eq!(formatted.chars().count(), TAB_LABEL_MAX_CHARS + 1);

    const {
        assert!(TAB_MAX_WIDTH >= 180.0);
    }

    // Проверяем совместимость с gpui-kit TabBar + Tab (Segmented, Small, max_width, menu, on_reorder, context_menu)
    let _bar = TabBar::new("test-open-pins-tab-bar")
        .with_variant(TabVariant::Segmented)
        .with_size(Size::Small)
        .max_width(px(TAB_MAX_WIDTH))
        .menu(true)
        .selected_index(0)
        .on_reorder(|_, _, _, _| {})
        .context_menu(|_, menu, _, _| menu)
        .child(Tab::new().label(format_pin_tab_title(&short_pin)).selected(true))
        .child(Tab::new().label(formatted));
}
