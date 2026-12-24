use grab_pinterest::cache::AppCache;
use grab_pinterest::models::{FeedType, PinData, SavedAppState};
use std::path::PathBuf;

fn temp_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "grab_pinterest_mc_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    let cred_dir = root.join("cred");
    let feeds_dir = root.join("feeds");
    let images_dir = root.join("images");
    std::fs::create_dir_all(&cred_dir).unwrap();
    std::fs::create_dir_all(&feeds_dir).unwrap();
    std::fs::create_dir_all(&images_dir).unwrap();
    (
        AppCache {
            cred_dir,
            feeds_dir,
            images_dir,
        },
        root,
    )
}

fn make_pin(id: &str, title: &str, description: &str, board: &str, author: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        author: author.into(),
        board: board.into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        repin_count: 1,
    }
}

#[test]
fn pin_display_title_follows_priority_and_include_description_flag() {
    let full = make_pin("1", "  Hero Title  ", "Detailed desc", "Posters", "Alice");
    assert_eq!(full.display_title(false), "Hero Title");
    assert_eq!(full.display_title(true), "Hero Title");

    let desc_only = make_pin("2", "   ", "  Clean description  ", "Posters", "Alice");
    assert_eq!(desc_only.display_title(true), "Clean description");
    assert_eq!(desc_only.display_title(false), "Posters");

    let board_only = make_pin("3", "", "", "  Architecture  ", "Alice");
    assert_eq!(board_only.display_title(true), "Architecture");

    let author_only = make_pin("4", "", "", "—", "  Bob  ");
    assert_eq!(author_only.display_title(true), "Bob");

    let placeholders_only = make_pin("55", "", "   ", "", "Неизвестен");
    assert_eq!(placeholders_only.display_title(true), "Пин 55");
    assert_eq!(placeholders_only.display_title(false), "Пин 55");
}

#[test]
fn feed_type_and_saved_app_state_serde_work_cleanly() {
    assert_eq!(FeedType::BoardPins.as_str(), "pins");
    assert_eq!(FeedType::Recommendations.as_str(), "recs");

    let encoded = serde_json::to_string(&FeedType::Recommendations).unwrap();
    let decoded: FeedType = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, FeedType::Recommendations);

    let partial: SavedAppState = serde_json::from_str("{}").unwrap();
    assert_eq!(partial, SavedAppState::default());
}

#[test]
fn session_persistence_validates_and_trims_credentials() {
    let (cache, root) = temp_cache("session");
    assert_eq!(cache.load_session(), None);

    cache
        .save_session("  alice  ", "  csrftoken=xyz; _pinterest_sess=1  ")
        .unwrap();
    assert!(cache.session_file().is_file());
    assert_eq!(
        cache.load_session(),
        Some((
            "alice".to_string(),
            "csrftoken=xyz; _pinterest_sess=1".to_string()
        ))
    );

    cache.save_session("   ", "csrftoken=xyz").unwrap();
    assert_eq!(cache.load_session(), None);

    cache.save_session("alice", "   ").unwrap();
    assert_eq!(cache.load_session(), None);

    std::fs::write(cache.session_file(), "{invalid").unwrap();
    assert_eq!(cache.load_session(), None);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn feed_cache_sanitizes_ids_handles_empty_corrupt_and_clears_selectively() {
    let (cache, root) = temp_cache("feeds");

    // Пустой срез не создаёт файл кэша
    cache.append_feed("../board/42", FeedType::BoardPins.as_str(), &[]);
    assert!(cache.load_feed("../board/42", "pins").is_empty());
    assert_eq!(std::fs::read_dir(&cache.feeds_dir).unwrap().count(), 0);

    let p1 = make_pin("1", "One", "", "B", "A");
    let p2 = make_pin("2", "Two", "", "B", "A");
    let p3 = make_pin("3", "Three", "", "B", "A");

    cache.append_feed("../board/42", "pins", &[p1.clone(), p2.clone()]);
    cache.append_feed("../board/42", "recs", std::slice::from_ref(&p3));

    // Путь должен быть строго внутри feeds_dir с очищенным board_id ("board42_pins.json")
    assert!(cache.feeds_dir.join("board42_pins.json").is_file());
    assert!(cache.feeds_dir.join("board42_recs.json").is_file());

    assert_eq!(cache.load_feed("../board/42", "pins"), vec![p1, p2]);
    assert_eq!(cache.load_feed("../board/42", "recs"), vec![p3.clone()]);

    // Очистка ленты pins не должна затрагивать recs
    cache.clear_feed("../board/42", "pins");
    assert!(cache.load_feed("../board/42", "pins").is_empty());
    assert_eq!(cache.load_feed("../board/42", "recs"), vec![p3]);

    // Повреждённый JSON возвращается как пустой вектор
    std::fs::write(cache.feeds_dir.join("board42_pins.json"), "broken").unwrap();
    assert!(cache.load_feed("../board/42", "pins").is_empty());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn image_path_and_existing_cached_image_handle_extensions_and_min_size() {
    let (cache, root) = temp_cache("images");

    let png_path = cache.image_path_for_url("https://i.pinimg.com/474x/sample.png?auto=webp&v=2");
    let webp_path = cache.image_path_for_url("https://i.pinimg.com/474x/sample.webp");
    let unknown_ext_path = cache.image_path_for_url("https://i.pinimg.com/474x/blob?fmt=raw");

    assert_eq!(png_path.parent(), Some(cache.images_dir.as_path()));
    assert_eq!(png_path.extension().and_then(|e| e.to_str()), Some("png"));
    assert_eq!(webp_path.extension().and_then(|e| e.to_str()), Some("webp"));
    assert_eq!(
        unknown_ext_path.extension().and_then(|e| e.to_str()),
        Some("jpg")
    );
    assert_eq!(
        png_path,
        cache.image_path_for_url("https://i.pinimg.com/474x/sample.png?auto=webp&v=2")
    );

    let tiny_url = "https://i.pinimg.com/474x/tiny.png";
    let tiny_path = cache.image_path_for_url(tiny_url);
    std::fs::write(&tiny_path, vec![1u8; 255]).unwrap();
    assert_eq!(cache.existing_cached_image(tiny_url), None);

    let valid_url = "https://i.pinimg.com/474x/valid.jpg";
    let valid_path = cache.image_path_for_url(valid_url);
    std::fs::write(&valid_path, vec![2u8; 256]).unwrap();
    assert_eq!(
        cache.existing_cached_image(valid_url),
        Some(valid_path.clone())
    );

    let file_not_dir = root.join("not_a_dir.txt");
    std::fs::write(&file_not_dir, b"abc").unwrap();
    assert_eq!(AppCache::normalize_existing_dir(Some(&file_not_dir)), None);
    assert_eq!(
        AppCache::normalize_existing_dir(Some(&cache.images_dir)),
        Some(cache.images_dir.clone())
    );
    assert_eq!(AppCache::normalize_existing_dir(None), None);

    let _ = std::fs::remove_dir_all(root);
}
