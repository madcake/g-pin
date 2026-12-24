use gpui_kit::component::IndexPath;
use grab_pinterest::models::Board;
use grab_pinterest::ui::boards_list::BoardsListDelegate;

fn sample_boards() -> Vec<Board> {
    vec![
        Board {
            id: "b1".into(),
            name: "Minimal Posters".into(),
            pin_count: 120,
        },
        Board {
            id: "b2".into(),
            name: "UI Architecture".into(),
            pin_count: 45,
        },
        Board {
            id: "b3".into(),
            name: "Nordic Interiors".into(),
            pin_count: 88,
        },
    ]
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
