use gpui_kit::component::tab::{Tab, TabBar, TabVariant};
use gpui_kit::component::{Selectable as _, Sizable as _, Size};
use gpui_kit::{KeyContext, Keymap, Keystroke, Modifiers, px};
use gpin::models::{PinData, SavedTabState};
use gpin::state::{
    DeleteActivePin, FocusBoardsSearch, FocusFeedSearch, FocusLocalFilter, NextTab,
    OpenActivePinInBrowser, PrevTab, Quit, SaveActivePin, ZoomActualSize, ZoomIn, ZoomOut,
    ZoomReset, context_stack_allows_viewer_fallback, is_pinterest_viewer_action,
    pinterest_viewer_keybindings,
};
use gpin::state::tabs::{
    OpenTabAction, PinTabAction, TabLookupMeta, TabMetaState, TabOpenMode,
    apply_open_pin_preview_or_new, clamp_reorder_destination, close_duplicate_tabs_vec,
    close_tabs_to_left_vec, close_tabs_to_right_preserving_locked, close_tabs_to_right_vec,
    cycle_tab_index, enforce_locked_tab_order, locked_boundary_insert_index,
    next_active_tab_after_open, reorder_tabs_vec, resolve_pin_open_decision,
    resolve_tab_open_action, retain_only_tab_idx, retain_tab_idx_preserving_locked,
    select_tab_shortcut_index, tab_open_mode_for_click, tab_open_mode_for_click_count,
    tab_open_mode_for_mouse_down,
};
use gpin::ui::tab_bar::{
    TAB_LABEL_MAX_CHARS, TAB_MAX_WIDTH, TabDoubleClickAction, format_pin_tab_title,
    format_tab_tooltip_from_saved, format_tab_zoom_badge, tab_double_click_action,
};

fn sample_pin(id: &str, title: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "Alice".into(),
        author_username: None,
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

    // 6. Повторный Cmd+Click по уже открытой закреплённой P1 и двойной клик по preview P2
    //    не плодят дубликаты: первый фокусирует P1 (без переключения, если фоновый), второй переводит preview P2 -> pinned
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p1.id,
        tab_open_mode_for_click(1, true),
        |_| unreachable!("already open P1 must not spawn a duplicate"),
    );
    assert_eq!(tabs.len(), 3);
    assert_eq!(active, Some(1));

    // Первый клик по P2 переводит фокус на существующий preview P2, а второй (click_count = 2) закрепляет его на месте
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p2.id,
        tab_open_mode_for_click_count(1),
        |_| unreachable!("existing preview P2 should be focused"),
    );
    assert_eq!(active, Some(0));
    active = apply_open_pin_preview_or_new(
        &mut tabs,
        active,
        &p2.id,
        tab_open_mode_for_click_count(2),
        |_| unreachable!("double click on same preview pin should promote it in place"),
    );
    assert_eq!(tabs.len(), 3);
    assert_eq!((tabs[0].0.as_str(), tabs[0].1), ("2", false));
    assert_eq!(active, Some(0));

    // 7. Двойной щелчок по самой вкладке в TabBar закрепляет preview-вкладку и ничего не дублирует на уже закреплённой
    assert_eq!(tab_double_click_action(true), TabDoubleClickAction::PinPreview);
    assert_eq!(tab_double_click_action(false), TabDoubleClickAction::None);
}

#[test]
fn tab_dedupe_navigation_close_left_locked_and_tooltip_helpers_work() {
    // 1. Дедупликация и промоут preview при двойном клике по карточке
    let lookup = vec![
        TabLookupMeta {
            pin_id: "p1",
            is_preview: false,
            is_locked: true,
        },
        TabLookupMeta {
            pin_id: "p2",
            is_preview: true,
            is_locked: false,
        },
    ];
    assert_eq!(
        resolve_pin_open_decision(&lookup, "p1", TabOpenMode::NewPinnedTabBackground),
        PinTabAction::FocusExisting(0)
    );
    assert_eq!(
        resolve_pin_open_decision(&lookup, "p2", TabOpenMode::NewPinnedTab),
        PinTabAction::PromotePreviewAt(1)
    );
    assert_eq!(
        resolve_pin_open_decision(&lookup, "p3", TabOpenMode::Preview),
        PinTabAction::ReplacePreviewAt(1)
    );

    // 2. Циклическая навигация и Cmd/Ctrl+1..9
    assert_eq!(cycle_tab_index(Some(0), 3, -1), Some(2));
    assert_eq!(cycle_tab_index(Some(2), 3, 1), Some(0));
    assert_eq!(cycle_tab_index(None, 0, 1), None);
    assert_eq!(select_tab_shortcut_index(5, 1), Some(0));
    assert_eq!(select_tab_shortcut_index(5, 4), Some(3));
    assert_eq!(select_tab_shortcut_index(5, 8), None);
    assert_eq!(select_tab_shortcut_index(5, 9), Some(4));
    assert_eq!(select_tab_shortcut_index(0, 1), None);

    // 3. Защита locked-вкладок при закрытии слева/справа/остальных, дубликатов и перетаскивании
    #[derive(Clone, Debug, PartialEq, Eq)]
    struct Item(&'static str, bool);
    let mut tabs = vec![
        Item("p1", true),
        Item("p2", false),
        Item("p2", false),
        Item("p3", false),
        Item("p4", false),
    ];

    let active_left = close_tabs_to_left_vec(&mut tabs, Some(3), 3, |t| t.1);
    assert_eq!(tabs, vec![Item("p1", true), Item("p3", false), Item("p4", false)]);
    assert_eq!(active_left, Some(1));

    let mut dup_tabs = vec![
        Item("p1", true),
        Item("p2", false),
        Item("p3", false),
        Item("p2", false),
    ];
    let active_dups = close_duplicate_tabs_vec(&mut dup_tabs, Some(3), |t| t.0);
    assert_eq!(dup_tabs, vec![Item("p1", true), Item("p2", false), Item("p3", false)]);
    assert_eq!(active_dups, Some(1));

    let active_right = close_tabs_to_right_preserving_locked(&mut dup_tabs, Some(2), 0, |t| t.1);
    assert_eq!(dup_tabs, vec![Item("p1", true)]);
    assert_eq!(active_right, Some(0));

    let mut keep_locked = vec![Item("p1", true), Item("p2", false), Item("p3", false)];
    let active_others = retain_tab_idx_preserving_locked(&mut keep_locked, 2, |t| t.1);
    assert_eq!(keep_locked, vec![Item("p1", true), Item("p3", false)]);
    assert_eq!(active_others, Some(1));

    // Порядок и границы перестановки locked/unlocked
    let mut mixed = vec![Item("u1", false), Item("l1", true), Item("u2", false)];
    let fixed_active = enforce_locked_tab_order(&mut mixed, Some(0), |t| t.1);
    assert_eq!(mixed, vec![Item("l1", true), Item("u1", false), Item("u2", false)]);
    assert_eq!(fixed_active, Some(1));
    assert_eq!(clamp_reorder_destination(&mixed, 1, 0, |t| t.1), 1);
    assert_eq!(clamp_reorder_destination(&mixed, 0, 2, |t| t.1), 0);
    assert_eq!(locked_boundary_insert_index(&mixed, 0, false, |t| t.1), 1);
    assert_eq!(locked_boundary_insert_index(&mixed, 2, true, |t| t.1), 1);

    // 4. Форматирование zoom-бейджа и tooltip для вкладки
    assert_eq!(format_tab_zoom_badge(1.0), None);
    assert_eq!(format_tab_zoom_badge(1.5), Some("150%".to_string()));

    let pin = sample_pin("99", "Arch Study");
    let tip = format_tab_tooltip_from_saved(
        &SavedTabState {
            pin,
            is_preview: false,
            is_board_pin: true,
            is_locked: true,
            zoom: 1.5,
            pan_x: 0.0,
            pan_y: 0.0,
        },
        Some((1200, 1800)),
    );
    assert!(tip.contains("Arch Study"));
    assert!(tip.contains("Закреплена постоянно"));
    assert!(tip.contains("На вашей доске"));
    assert!(tip.contains("1200 × 1800 px"));
    assert!(tip.contains("Масштаб: 150%"));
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

#[test]
fn tab_navigation_shortcuts_match_macos_and_nested_contexts() {
    let keymap = Keymap::new(pinterest_viewer_keybindings());
    let root_ctx = KeyContext::parse("Root").unwrap();
    let viewer_ctx = KeyContext::parse("PinterestViewer").unwrap();
    let input_ctx = KeyContext::parse("Input").unwrap();

    let viewer_stack = vec![root_ctx.clone(), viewer_ctx.clone()];
    let nested_input_stack = vec![root_ctx.clone(), viewer_ctx.clone(), input_ctx.clone()];

    // На macOS GPUI преобразует Cmd+Shift+[ / Cmd+Shift+] в cmd-{ / cmd-} (shift=false).
    let macos_cmd_shift_lbracket = Keystroke {
        modifiers: Modifiers::command(),
        key: "{".into(),
        key_char: None,
    };
    let macos_cmd_shift_rbracket = Keystroke {
        modifiers: Modifiers::command(),
        key: "}".into(),
        key_char: None,
    };
    let explicit_cmd_shift_lbracket = Keystroke::parse("cmd-shift-[").unwrap();
    let explicit_cmd_shift_rbracket = Keystroke::parse("cmd-shift-]").unwrap();
    let cmd_alt_left = Keystroke {
        modifiers: Modifiers {
            alt: true,
            platform: true,
            ..Default::default()
        },
        key: "left".into(),
        key_char: None,
    };
    let cmd_alt_right = Keystroke {
        modifiers: Modifiers {
            alt: true,
            platform: true,
            ..Default::default()
        },
        key: "right".into(),
        key_char: None,
    };
    let ctrl_shift_tab = Keystroke::parse("ctrl-shift-tab").unwrap();
    let ctrl_tab = Keystroke::parse("ctrl-tab").unwrap();
    let ctrl_lbrace = Keystroke::parse("ctrl-{").unwrap();
    let ctrl_rbrace = Keystroke::parse("ctrl-}").unwrap();

    for stack in [&viewer_stack, &nested_input_stack] {
        for prev_key in [
            &macos_cmd_shift_lbracket,
            &explicit_cmd_shift_lbracket,
            &cmd_alt_left,
            &ctrl_shift_tab,
            &ctrl_lbrace,
        ] {
            let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(prev_key), stack);
            assert!(
                bindings
                    .iter()
                    .any(|b| b.action().as_any().is::<PrevTab>()),
                "expected PrevTab match for {:?} in {:?}",
                prev_key,
                stack
            );
        }

        for next_key in [
            &macos_cmd_shift_rbracket,
            &explicit_cmd_shift_rbracket,
            &cmd_alt_right,
            &ctrl_tab,
            &ctrl_rbrace,
        ] {
            let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(next_key), stack);
            assert!(
                bindings
                    .iter()
                    .any(|b| b.action().as_any().is::<NextTab>()),
                "expected NextTab match for {:?} in {:?}",
                next_key,
                stack
            );
        }
    }

    // Когда фокус потерян на уровне Root, фоллбэк разрешён и находит действие через контекст PinterestViewer.
    assert!(context_stack_allows_viewer_fallback(&[]));
    assert!(context_stack_allows_viewer_fallback(std::slice::from_ref(&root_ctx)));
    assert!(!context_stack_allows_viewer_fallback(&viewer_stack));
    assert!(!context_stack_allows_viewer_fallback(&nested_input_stack));
    assert!(!context_stack_allows_viewer_fallback(&[
        root_ctx.clone(),
        KeyContext::parse("Dialog").unwrap(),
    ]));
    assert!(!context_stack_allows_viewer_fallback(&[
        root_ctx,
        KeyContext::parse("PopupMenu").unwrap(),
    ]));

    assert!(is_pinterest_viewer_action(&PrevTab));
    assert!(is_pinterest_viewer_action(&NextTab));
    assert!(is_pinterest_viewer_action(&ZoomIn));
    assert!(is_pinterest_viewer_action(&ZoomOut));
    assert!(is_pinterest_viewer_action(&ZoomReset));
    assert!(is_pinterest_viewer_action(&ZoomActualSize));
    assert!(is_pinterest_viewer_action(&SaveActivePin));
    assert!(is_pinterest_viewer_action(&FocusFeedSearch));
    assert!(is_pinterest_viewer_action(&FocusLocalFilter));
    assert!(is_pinterest_viewer_action(&FocusBoardsSearch));
    assert!(is_pinterest_viewer_action(&DeleteActivePin));
    assert!(is_pinterest_viewer_action(&OpenActivePinInBrowser));
    assert!(!is_pinterest_viewer_action(&Quit));

    // Шорткаты масштаба (Cmd+= / Cmd+- / Cmd+0 / Cmd+Option+0) распознаются во всех контекстах.
    let zoom_in_eq = Keystroke::parse("cmd-=").unwrap();
    let zoom_in_plus = Keystroke::parse("cmd-+").unwrap();
    let zoom_out = Keystroke::parse("cmd--").unwrap();
    let zoom_reset = Keystroke::parse("cmd-0").unwrap();
    let zoom_native = Keystroke::parse("cmd-alt-0").unwrap();

    for key in [&zoom_in_eq, &zoom_in_plus] {
        let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(key), &viewer_stack);
        assert!(
            bindings.iter().any(|b| b.action().as_any().is::<ZoomIn>()),
            "expected ZoomIn for {:?}",
            key
        );
    }
    let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(&zoom_out), &viewer_stack);
    assert!(bindings.iter().any(|b| b.action().as_any().is::<ZoomOut>()));
    let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(&zoom_reset), &viewer_stack);
    assert!(bindings.iter().any(|b| b.action().as_any().is::<ZoomReset>()));
    let (bindings, _) = keymap.bindings_for_input(std::slice::from_ref(&zoom_native), &viewer_stack);
    assert!(bindings.iter().any(|b| b.action().as_any().is::<ZoomActualSize>()));

    // Новые шорткаты: Cmd+S, Cmd+F (локальный фильтр), Cmd+K (глобальный поиск), Cmd+Shift+F, Cmd+Backspace/Delete, Cmd+L.
    let cmd_s = Keystroke::parse("cmd-s").unwrap();
    let cmd_f = Keystroke::parse("cmd-f").unwrap();
    let cmd_k = Keystroke::parse("cmd-k").unwrap();
    let cmd_shift_f = Keystroke::parse("cmd-shift-f").unwrap();
    let cmd_backspace = Keystroke::parse("cmd-backspace").unwrap();
    let delete_key = Keystroke::parse("delete").unwrap();
    let cmd_l = Keystroke::parse("cmd-l").unwrap();

    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_s), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<SaveActivePin>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_f), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<FocusLocalFilter>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_k), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<FocusFeedSearch>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_shift_f), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<FocusBoardsSearch>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_backspace), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<DeleteActivePin>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&delete_key), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<DeleteActivePin>())
    );
    assert!(
        keymap
            .bindings_for_input(std::slice::from_ref(&cmd_l), &viewer_stack)
            .0
            .iter()
            .any(|b| b.action().as_any().is::<OpenActivePinInBrowser>())
    );
}
