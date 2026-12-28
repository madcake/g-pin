use gpin::cache::AppCache;
use gpin::models::{AppThemePreference, Board, FeedType, PinData, SavedAppState, SavedTabState};
use gpin::state::resolve_selected_board_id;
use gpin::state::tabs::{
    SavePinOutcome, default_pin_save_dir, execute_pin_save,
    prepare_pin_save_prompt_args_with_dir, resolve_preferred_pin_save_dir,
};
use std::collections::BTreeMap;
use std::path::PathBuf;

fn temp_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_state_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    (AppCache::with_root(&root), root)
}

fn sample_pin(id: &str) -> PinData {
    PinData {
        id: id.into(),
        title: format!("Pin {id}"),
        description: "Desc".into(),
        author: "Alice".into(),
        author_username: None,
        board: "Board".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 5,
    }
}

#[test]
fn app_state_roundtrip_saves_board_open_pins_active_pin_and_dialog_dir() {
    let (cache, root) = temp_cache("roundtrip");
    let save_dir = root.join("custom_exports");
    std::fs::create_dir_all(&save_dir).unwrap();

    let state = SavedAppState {
        selected_board_id: Some("board_2".into()),
        selected_section_id: Some("sec_99".into()),
        selected_feed_type: Some(FeedType::SectionPins),
        active_search_query: Some("bauhaus chair".into()),
        open_pins: vec![sample_pin("101"), sample_pin("202")],
        open_tabs: vec![
            SavedTabState {
                pin: sample_pin("101"),
                is_preview: false,
                is_board_pin: true,
                is_locked: true,
                zoom: 1.5,
                pan_x: -20.0,
                pan_y: 12.0,
            },
            SavedTabState {
                pin: sample_pin("202"),
                is_preview: true,
                is_board_pin: false,
                is_locked: false,
                zoom: 1.0,
                pan_x: 0.0,
                pan_y: 0.0,
            },
        ],
        active_pin_id: Some("202".into()),
        active_tab_idx: Some(1),
        last_save_dir: Some(save_dir.clone()),
        default_save_dir: Some(save_dir.clone()),
        theme_preference: gpin::models::AppThemePreference::Dark,
        search_history: vec!["bauhaus".into(), "ceramic lamp".into()],
        feed_scroll_positions: BTreeMap::from([
            ("pins:board_2".to_string(), 642.5),
            ("homefeed".to_string(), 1200.0),
        ]),
    };

    cache.save_app_state(&state).unwrap();
    let loaded = cache.load_app_state();
    assert_eq!(loaded, state);

    let legacy_empty: SavedAppState = serde_json::from_str("{}").unwrap();
    assert!(legacy_empty.feed_scroll_positions.is_empty());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn load_app_state_defaults_gracefully_when_missing_or_corrupted() {
    let (cache, root) = temp_cache("corrupted");
    assert_eq!(cache.load_app_state(), SavedAppState::default());

    std::fs::write(cache.app_state_file(), "{broken json").unwrap();
    assert_eq!(cache.load_app_state(), SavedAppState::default());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn resolve_selected_board_id_prefers_saved_and_falls_back_to_first() {
    let boards = vec![
        Board {
            id: "b1".into(),
            name: "First".into(),
            pin_count: 10,
            section_count: 0,
            owner_username: None,
        },
        Board {
            id: "b2".into(),
            name: "Second".into(),
            pin_count: 20,
            section_count: 2,
            owner_username: Some("alice".into()),
        },
    ];

    assert_eq!(
        resolve_selected_board_id(&boards, Some("b2")).as_deref(),
        Some("b2")
    );
    assert_eq!(
        resolve_selected_board_id(&boards, Some("deleted_board")).as_deref(),
        Some("b1")
    );
    assert_eq!(resolve_selected_board_id(&boards, None).as_deref(), Some("b1"));
    assert_eq!(resolve_selected_board_id(&[], Some("b2")), None);
}

#[test]
fn dialog_save_dir_uses_last_existing_dir_and_falls_back_when_removed() {
    let (cache, root) = temp_cache("dialog_dir");
    let custom_dir = root.join("exports");
    let src = root.join("orig.png");
    let dest = custom_dir.join("pin_77.png");
    std::fs::create_dir_all(&custom_dir).unwrap();
    std::fs::write(&src, b"png-bytes").unwrap();

    let (chosen_dir, suggested_name) =
        prepare_pin_save_prompt_args_with_dir("77", &src, Some(&custom_dir));
    assert_eq!(chosen_dir, custom_dir);
    assert_eq!(suggested_name, "pin_77.png");

    // Сохранение через execute_pin_save возвращает путь внутри выбранного каталога
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let dest_for_prompt = dest.clone();
    let outcome = rt
        .block_on(execute_pin_save(
            Some(src.clone()),
            async move { Ok(Some(dest_for_prompt)) },
            rt.handle().clone(),
        ))
        .unwrap();
    assert_eq!(outcome, SavePinOutcome::Saved(dest.clone()));
    assert_eq!(
        AppCache::normalize_existing_dir(dest.parent()).as_deref(),
        Some(custom_dir.as_path())
    );

    // Если сохранённый каталог удалён, используется каталог по умолчанию
    std::fs::remove_dir_all(&custom_dir).unwrap();
    assert_eq!(AppCache::normalize_existing_dir(Some(&custom_dir)), None);
    let (fallback_dir, _) = prepare_pin_save_prompt_args_with_dir("77", &src, Some(&custom_dir));
    assert_eq!(fallback_dir, default_pin_save_dir());

    // existing_cached_image распознаёт валидные закэшированные превью при восстановлении вкладок
    let url = "https://i.pinimg.com/474x/cached_restore.jpg";
    let cached_path = cache.image_path_for_url(url);
    std::fs::write(&cached_path, vec![1u8; 300]).unwrap();
    assert_eq!(cache.existing_cached_image(url), Some(cached_path));
    assert_eq!(
        cache.existing_cached_image("https://i.pinimg.com/474x/missing.jpg"),
        None
    );

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn preferred_pin_save_dir_prioritizes_default_save_dir_over_last_save_dir() {
    let (_cache, root) = temp_cache("preferred_dir");
    let default_dir = root.join("default_exports");
    let last_dir = root.join("last_exports");
    let src = root.join("orig.png");
    std::fs::create_dir_all(&default_dir).unwrap();
    std::fs::create_dir_all(&last_dir).unwrap();
    std::fs::write(&src, b"png").unwrap();

    assert_eq!(
        resolve_preferred_pin_save_dir(Some(&default_dir), Some(&last_dir)),
        Some(default_dir.as_path())
    );
    assert_eq!(
        resolve_preferred_pin_save_dir(None, Some(&last_dir)),
        Some(last_dir.as_path())
    );

    let (chosen1, _) = prepare_pin_save_prompt_args_with_dir(
        "77",
        &src,
        resolve_preferred_pin_save_dir(Some(&default_dir), Some(&last_dir)),
    );
    assert_eq!(chosen1, default_dir);

    std::fs::remove_dir_all(&default_dir).unwrap();
    assert_eq!(
        resolve_preferred_pin_save_dir(Some(&default_dir), Some(&last_dir)),
        Some(last_dir.as_path())
    );

    std::fs::remove_dir_all(&last_dir).unwrap();
    let (chosen_fallback, _) = prepare_pin_save_prompt_args_with_dir(
        "77",
        &src,
        resolve_preferred_pin_save_dir(Some(&default_dir), Some(&last_dir)),
    );
    assert_eq!(chosen_fallback, default_pin_save_dir());
    assert_eq!(
        serde_json::from_str::<SavedAppState>("{}").unwrap().theme_preference,
        AppThemePreference::System
    );

    let _ = std::fs::remove_dir_all(root);
}
