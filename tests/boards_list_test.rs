use gpui_kit::component::IndexPath;
use grab_pinterest::models::{
    Board, BoardSection, BoardSelectionTarget, BoardsSidebarTab, FollowedUser,
};
use grab_pinterest::ui::boards_list::{BoardsListDelegate, BoardsListEntry};

fn sample_boards() -> Vec<Board> {
    vec![
        Board {
            id: "b1".into(),
            name: "Minimal Posters".into(),
            pin_count: 120,
            section_count: 2,
            owner_username: Some("alice".into()),
        },
        Board {
            id: "b2".into(),
            name: "UI Architecture".into(),
            pin_count: 45,
            section_count: 0,
            owner_username: Some("alice".into()),
        },
        Board {
            id: "b3".into(),
            name: "Nordic Interiors".into(),
            pin_count: 88,
            section_count: 0,
            owner_username: Some("alice".into()),
        },
    ]
}

fn sample_followed_users() -> Vec<FollowedUser> {
    vec![FollowedUser {
        id: "u1".into(),
        username: "nordic_studio".into(),
        full_name: "Nordic Studio".into(),
        pin_count: 420,
        board_count: 2,
    }]
}

fn sample_followed_boards() -> Vec<Board> {
    vec![Board {
        id: "fb1".into(),
        name: "Editorial Layouts".into(),
        pin_count: 65,
        section_count: 1,
        owner_username: Some("mag_editor".into()),
    }]
}

#[test]
fn boards_list_delegate_filters_case_insensitively_and_maps_indices() {
    let mut delegate = BoardsListDelegate::new(sample_boards());
    assert_eq!(delegate.filtered_len(), 3);
    assert_eq!(
        delegate.board_at(IndexPath::default().row(1)).map(|b| b.id.as_str()),
        Some("b2")
    );
    assert_eq!(
        delegate.index_of_board("b3"),
        Some(IndexPath::default().row(2))
    );

    delegate.apply_filter("  nordic ");
    assert_eq!(delegate.filtered_len(), 1);
    assert_eq!(
        delegate.board_at(IndexPath::default().row(0)).map(|b| b.id.as_str()),
        Some("b3")
    );
    assert_eq!(
        delegate.index_of_board("b3"),
        Some(IndexPath::default().row(0))
    );
    assert_eq!(delegate.index_of_board("b1"), None);

    delegate.apply_filter("");
    assert_eq!(delegate.filtered_len(), 3);
}

#[test]
fn boards_list_delegate_set_boards_reapplies_filter_and_handles_empty() {
    let mut delegate = BoardsListDelegate::new(Vec::new());
    assert_eq!(delegate.filtered_len(), 0);
    assert!(delegate.board_at(IndexPath::default().row(0)).is_none());

    delegate.set_boards(sample_boards(), "ui");
    assert_eq!(delegate.filtered_len(), 1);
    assert_eq!(
        delegate.board_at(IndexPath::default().row(0)).map(|b| b.name.as_str()),
        Some("UI Architecture")
    );
}

#[test]
fn boards_list_delegate_expands_own_board_sections_and_filters_by_section_title() {
    let mut delegate = BoardsListDelegate::new(sample_boards());
    delegate.set_board_sections_loading("b1", true, "");
    assert!(delegate.toggle_board_expanded("b1", ""));
    assert_eq!(delegate.filtered_len(), 4);
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(1)),
        Some(BoardsListEntry::InfoRow { key, .. }) if key == "loading-sections:b1"
    ));

    delegate.set_board_sections(
        "b1",
        vec![
            BoardSection {
                id: "s1".into(),
                board_id: "b1".into(),
                title: "Swiss Typography".into(),
                pin_count: 14,
            },
            BoardSection {
                id: "s2".into(),
                board_id: "b1".into(),
                title: "Bauhaus Archive".into(),
                pin_count: 22,
            },
        ],
        "",
    );
    assert_eq!(delegate.filtered_len(), 5);
    assert_eq!(
        delegate.index_of_section("s2"),
        Some(IndexPath::default().row(2))
    );

    let target = delegate
        .entry_at(IndexPath::default().row(2))
        .and_then(|e| e.as_selection_target())
        .unwrap();
    assert_eq!(target.cache_key(), "section_s2");
    assert_eq!(target.display_name(), "Minimal Posters / Bauhaus Archive");

    // Сворачиваем доску и фильтруем по названию поддоски — родитель автоматически раскрывается
    assert!(!delegate.toggle_board_expanded("b1", ""));
    assert_eq!(delegate.filtered_len(), 3);

    delegate.apply_filter("bauhaus");
    assert_eq!(delegate.filtered_len(), 2);
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(0)),
        Some(BoardsListEntry::Board { board, expanded: true, .. }) if board.id == "b1"
    ));
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(1)),
        Some(BoardsListEntry::Section { section, .. }) if section.id == "s2"
    ));
}

#[test]
fn boards_list_delegate_handles_following_users_boards_sections_and_filters() {
    let mut delegate = BoardsListDelegate::new(sample_boards());
    delegate.set_following(sample_followed_users(), sample_followed_boards(), "");
    delegate.set_mode(BoardsSidebarTab::Following, "");

    assert_eq!(delegate.mode(), BoardsSidebarTab::Following);
    assert_eq!(delegate.filtered_len(), 2);
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(0)),
        Some(BoardsListEntry::FollowedUser { user, expanded: false, .. }) if user.username == "nordic_studio"
    ));
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(1)),
        Some(BoardsListEntry::Board { board, indent_level: 0, .. }) if board.id == "fb1"
    ));

    // Раскрываем подписку на пользователя -> видим его доски, а затем поддоски его доски
    assert!(delegate.toggle_user_expanded("nordic_studio", ""));
    delegate.set_user_boards(
        "nordic_studio",
        vec![Board {
            id: "ub1".into(),
            name: "Ceramic Lamps".into(),
            pin_count: 30,
            section_count: 1,
            owner_username: Some("nordic_studio".into()),
        }],
        "",
    );
    assert_eq!(delegate.filtered_len(), 3);
    assert_eq!(
        delegate.index_of_board("ub1"),
        Some(IndexPath::default().row(1))
    );

    assert!(delegate.toggle_board_expanded("ub1", ""));
    delegate.set_board_sections(
        "ub1",
        vec![BoardSection {
            id: "us1".into(),
            board_id: "ub1".into(),
            title: "Tabletop Clay".into(),
            pin_count: 8,
        }],
        "",
    );
    assert_eq!(delegate.filtered_len(), 4);
    assert_eq!(
        delegate.index_of_section("us1"),
        Some(IndexPath::default().row(2))
    );

    // Активная цель выделения по ключу поддоски
    delegate.set_active_target_key(Some("section:us1".into()));
    assert!(matches!(
        delegate
            .entry_at(IndexPath::default().row(2))
            .and_then(|e| e.as_selection_target()),
        Some(BoardSelectionTarget::Section { board, section })
            if board.id == "ub1" && section.id == "us1"
    ));

    // Поиск по владельцу отдельной подписанной доски
    delegate.apply_filter("mag_editor");
    assert_eq!(delegate.filtered_len(), 1);
    assert_eq!(
        delegate.board_at(IndexPath::default().row(0)).map(|b| b.id.as_str()),
        Some("fb1")
    );

    // Поиск по названию вложенной поддоски автора автоматически раскрывает цепочку Автор -> Доска -> Поддоска
    delegate.set_user_expanded("nordic_studio", false, "");
    delegate.set_board_expanded("ub1", false, "");
    delegate.apply_filter("tabletop");
    assert_eq!(delegate.filtered_len(), 3);
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(0)),
        Some(BoardsListEntry::FollowedUser { user, expanded: true, .. }) if user.username == "nordic_studio"
    ));
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(1)),
        Some(BoardsListEntry::Board { board, indent_level: 1, expanded: true, .. }) if board.id == "ub1"
    ));
    assert!(matches!(
        delegate.entry_at(IndexPath::default().row(2)),
        Some(BoardsListEntry::Section { section, indent_level: 2, .. }) if section.id == "us1"
    ));

    assert_eq!(
        delegate.find_section("ub1", "us1").map(|s| s.title.as_str()),
        Some("Tabletop Clay")
    );
}
