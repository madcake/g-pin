use gpin::cache::{AppCache, CacheBucket, CacheLimits, format_bytes_human};
use gpin::models::{
    AppThemePreference, Board, BoardSection, BoardSelectionTarget, BoardsSidebarTab, FeedType,
    PinData, SavedAppState,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

fn temp_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_mc_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    (AppCache::with_root(&root), root)
}

fn set_mtime_secs_ago(path: &Path, secs_ago: u64) {
    let file = std::fs::OpenOptions::new().write(true).open(path).unwrap();
    let ts = SystemTime::now() - Duration::from_secs(secs_ago);
    file.set_modified(ts).unwrap();
}

fn make_pin(id: &str, title: &str, description: &str, board: &str, author: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        author: author.into(),
        author_username: None,
        board: board.into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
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
    assert_eq!(FeedType::SectionPins.as_str(), "section_pins");
    assert_eq!(FeedType::Homefeed.as_str(), "homefeed");
    assert_eq!(FeedType::Recommendations.as_str(), "recs");
    assert_eq!(FeedType::Search.as_str(), "search");

    let encoded = serde_json::to_string(&FeedType::Recommendations).unwrap();
    let decoded: FeedType = serde_json::from_str(&encoded).unwrap();
    assert_eq!(decoded, FeedType::Recommendations);

    let encoded_hf = serde_json::to_string(&FeedType::Homefeed).unwrap();
    let decoded_hf: FeedType = serde_json::from_str(&encoded_hf).unwrap();
    assert_eq!(decoded_hf, FeedType::Homefeed);

    let encoded_theme = serde_json::to_string(&AppThemePreference::Light).unwrap();
    let decoded_theme: AppThemePreference = serde_json::from_str(&encoded_theme).unwrap();
    assert_eq!(decoded_theme, AppThemePreference::Light);

    let encoded_sec = serde_json::to_string(&FeedType::SectionPins).unwrap();
    let decoded_sec: FeedType = serde_json::from_str(&encoded_sec).unwrap();
    assert_eq!(decoded_sec, FeedType::SectionPins);

    let partial: SavedAppState = serde_json::from_str("{}").unwrap();
    assert_eq!(partial, SavedAppState::default());

    let board = Board {
        id: "b1".into(),
        name: "Interiors".into(),
        pin_count: 10,
        section_count: 2,
        owner_username: Some("alice".into()),
    };
    let section = BoardSection {
        id: "sec1".into(),
        board_id: "b1".into(),
        title: "Kitchen".into(),
        pin_count: 4,
    };
    let board_target = BoardSelectionTarget::Board(board.clone());
    assert_eq!(board_target.board().id, "b1");
    assert_eq!(board_target.section(), None);
    assert_eq!(board_target.cache_key(), "b1");
    assert_eq!(board_target.display_name(), "Interiors");

    let section_target = BoardSelectionTarget::Section {
        board,
        section,
    };
    assert_eq!(section_target.board().id, "b1");
    assert_eq!(section_target.section().map(|s| s.id.as_str()), Some("sec1"));
    assert_eq!(section_target.cache_key(), "section_sec1");
    assert_eq!(section_target.display_name(), "Interiors / Kitchen");
    assert_ne!(BoardsSidebarTab::MyBoards, BoardsSidebarTab::Following);
}

#[test]
fn session_persistence_validates_trims_sets_0600_and_clears() {
    let (cache, root) = temp_cache("session");
    assert_eq!(cache.load_session(), None);

    cache
        .save_session("  alice  ", "  csrftoken=xyz; _pinterest_sess=1  ")
        .unwrap();
    assert!(cache.session_file().is_file());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(cache.session_file())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(mode, 0o600);
    }
    assert_eq!(
        cache.load_session(),
        Some((
            "alice".to_string(),
            "csrftoken=xyz; _pinterest_sess=1".to_string()
        ))
    );

    cache.clear_session().unwrap();
    assert!(!cache.session_file().exists());
    assert_eq!(cache.load_session(), None);

    cache.save_session("   ", "csrftoken=xyz").unwrap();
    assert_eq!(cache.load_session(), None);

    cache.save_session("alice", "   ").unwrap();
    assert_eq!(cache.load_session(), None);

    std::fs::write(cache.session_file(), "{invalid").unwrap();
    assert_eq!(cache.load_session(), None);

    // Проверка config_dir-пути, прав 0600 и миграции легаси cred_root/rust_session.json
    let (migrated_base, migrated_root) = temp_cache("session_config_dir");
    let config_session = migrated_root.join("cfg_home").join("gpin").join("session.json");
    let cfg_cache = migrated_base.with_config_session_path(&config_session);

    std::fs::write(
        cfg_cache.session_file(),
        serde_json::json!({
            "username": "legacy_user",
            "cookie": "csrftoken=tok; _pinterest_sess=sess"
        })
        .to_string(),
    )
    .unwrap();

    assert_eq!(
        cfg_cache.load_session(),
        Some((
            "legacy_user".to_string(),
            "csrftoken=tok; _pinterest_sess=sess".to_string()
        ))
    );
    assert!(config_session.is_file());
    assert!(!cfg_cache.session_file().exists());
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let file_mode = std::fs::metadata(&config_session)
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(file_mode, 0o600);
        let dir_mode = std::fs::metadata(config_session.parent().unwrap())
            .unwrap()
            .permissions()
            .mode()
            & 0o777;
        assert_eq!(dir_mode, 0o700);
    }

    cfg_cache.clear_session().unwrap();
    assert!(!config_session.exists());
    assert_eq!(cfg_cache.load_session(), None);

    let _ = std::fs::remove_dir_all(migrated_root);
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

    // Пины досок сохраняются отдельно в board_feeds_dir, а рекомендации — в feeds_dir
    assert!(cache.board_feeds_dir.join("board42_pins.json").is_file());
    assert!(!cache.feeds_dir.join("board42_pins.json").is_file());
    assert!(cache.feeds_dir.join("board42_recs.json").is_file());

    assert_eq!(cache.load_feed("../board/42", "pins"), vec![p1, p2]);
    assert_eq!(cache.load_feed("../board/42", "recs"), vec![p3.clone()]);

    // Очистка ленты pins не должна затрагивать recs
    cache.clear_feed("../board/42", "pins");
    assert!(cache.load_feed("../board/42", "pins").is_empty());
    assert_eq!(cache.load_feed("../board/42", "recs"), vec![p3]);

    // Повреждённый JSON возвращается как пустой вектор
    std::fs::write(cache.board_feeds_dir.join("board42_pins.json"), "broken").unwrap();
    assert!(cache.load_feed("../board/42", "pins").is_empty());

    // Легаси-файл pins из feeds_dir мигрируется в board_feeds_dir при загрузке
    let p_legacy = make_pin("99", "Legacy", "", "B", "A");
    std::fs::write(
        cache.feeds_dir.join("board77_pins.json"),
        serde_json::to_string(&vec![p_legacy.clone()]).unwrap(),
    )
    .unwrap();
    assert_eq!(cache.load_feed("board77", "pins"), vec![p_legacy]);
    assert!(cache.board_feeds_dir.join("board77_pins.json").is_file());
    assert!(!cache.feeds_dir.join("board77_pins.json").is_file());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn cache_enforces_size_and_count_limits_with_lru_eviction_and_separate_board_bucket() {
    let (mut cache, root) = temp_cache("eviction");
    cache = cache.with_limits(CacheLimits {
        max_general_images_bytes: 1000,
        max_general_images_count: 3,
        max_general_feeds_bytes: 10_000,
        max_general_feeds_count: 2,
        max_board_images_bytes: 900,
        max_board_images_count: 2,
        max_board_feeds_bytes: 10_000,
        max_board_feeds_count: 2,
        max_pins_per_feed: 2,
        max_pins_per_board_feed: 3,
    });

    // 1. Вытеснение изображений по LRU и размеру в общем кэше
    let u1 = "https://i.pinimg.com/474x/lru_1.jpg";
    let u2 = "https://i.pinimg.com/474x/lru_2.jpg";
    let u3 = "https://i.pinimg.com/474x/lru_3.jpg";
    let u4 = "https://i.pinimg.com/474x/lru_4.jpg";

    let p1 = cache.image_path_for_url_in(CacheBucket::General, u1);
    let p2 = cache.image_path_for_url_in(CacheBucket::General, u2);
    let p3 = cache.image_path_for_url_in(CacheBucket::General, u3);
    let p4 = cache.image_path_for_url_in(CacheBucket::General, u4);

    std::fs::write(&p1, vec![1u8; 400]).unwrap();
    std::fs::write(&p2, vec![2u8; 400]).unwrap();
    std::fs::write(&p3, vec![3u8; 400]).unwrap();
    set_mtime_secs_ago(&p1, 120);
    set_mtime_secs_ago(&p2, 90);
    set_mtime_secs_ago(&p3, 60);

    // Обращение к u1 обновляет mtime (делает его свежее, чем u2 и u3)
    assert_eq!(cache.existing_cached_image_in(CacheBucket::General, u1), Some(p1.clone()));

    // Добавляем u4 (400 байт). Итого было бы 1600 > 1000 байт и 4 > 3 файлов.
    // Должны вытесниться самые старые u2 и u3, чтобы осталось <= 1000 байт (u1 + u4 = 800 байт).
    std::fs::write(&p4, vec![4u8; 400]).unwrap();
    let report = cache.enforce_image_limits(CacheBucket::General, Some(&p4));
    assert_eq!(report.evicted_files, 2);
    assert!(p1.is_file());
    assert!(!p2.is_file());
    assert!(!p3.is_file());
    assert!(p4.is_file());

    // 2. Раздельный кэш пинов досок имеет собственные файлы и лимиты и не вытесняется общим кэшем
    let bu1 = "https://i.pinimg.com/originals/b_1.jpg";
    let bu2 = "https://i.pinimg.com/originals/b_2.jpg";
    let bu3 = "https://i.pinimg.com/originals/b_3.jpg";
    let bp1 = cache.image_path_for_url_in(CacheBucket::BoardPins, bu1);
    let bp2 = cache.image_path_for_url_in(CacheBucket::BoardPins, bu2);
    let bp3 = cache.image_path_for_url_in(CacheBucket::BoardPins, bu3);

    std::fs::write(&bp1, vec![5u8; 400]).unwrap();
    std::fs::write(&bp2, vec![6u8; 400]).unwrap();
    set_mtime_secs_ago(&bp1, 100);
    set_mtime_secs_ago(&bp2, 50);

    // Повторное вытеснение в General не трогает BoardPins
    cache.enforce_image_limits(CacheBucket::General, None);
    assert!(bp1.is_file() && bp2.is_file());

    // Перенос изображения из общего кэша в кэш досок при сохранении пина
    let promoted = cache.promote_image_to_board_pins(u1).unwrap();
    assert_eq!(promoted.parent(), Some(cache.board_images_dir.as_path()));
    assert!(!p1.exists());

    // Добавление 3-го файла в BoardPins вытесняет самый старый bp1 (лимит 900 байт / 2 файла)
    std::fs::write(&bp3, vec![7u8; 400]).unwrap();
    cache.enforce_image_limits(CacheBucket::BoardPins, Some(&bp3));
    assert!(!bp1.is_file());
    assert_eq!(cache.dir_stats(&cache.board_images_dir).files, 2);

    // 3. Ограничение числа пинов в одной ленте и вытеснение старых файлов лент
    let pins: Vec<PinData> = (1..=5)
        .map(|i| make_pin(&i.to_string(), &format!("P{i}"), "", "B", "A"))
        .collect();
    cache.append_feed("b_cap", "recs", &pins);
    assert_eq!(cache.load_feed("b_cap", "recs").len(), 2);

    cache.append_feed("b_cap", "pins", &pins);
    assert_eq!(cache.load_feed("b_cap", "pins").len(), 3);

    cache.append_feed("r_old", "recs", &[make_pin("1", "R1", "", "B", "A")]);
    set_mtime_secs_ago(&cache.feed_path("b_cap", "recs"), 200);
    set_mtime_secs_ago(&cache.feed_path("r_old", "recs"), 100);
    cache.append_feed("r_new", "recs", &[make_pin("2", "R2", "", "B", "A")]);

    // max_general_feeds_count = 2 -> самый старый файл b_cap_recs.json вытеснен, board_pins не тронут
    assert!(!cache.feed_path("b_cap", "recs").is_file());
    assert!(cache.feed_path("r_old", "recs").is_file());
    assert!(cache.feed_path("r_new", "recs").is_file());
    assert!(cache.feed_path("b_cap", "pins").is_file());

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

#[test]
fn os_storage_dirs_resolve_per_platform_and_migrate_legacy_files() {
    // 1. macOS -> ~/.gpin (данные, cache/ и session.json внутри ~/.gpin)
    let mac_dirs = AppCache::resolve_os_storage_dirs_for(
        true,
        Some(PathBuf::from("/Users/alice")),
        Some(PathBuf::from("/Users/alice/Library/Application Support")),
        Some(PathBuf::from("/Users/alice/Library/Caches")),
        Some(PathBuf::from("/Users/alice/Library/Application Support")),
    );
    assert_eq!(mac_dirs.data_dir, PathBuf::from("/Users/alice/.gpin"));
    assert_eq!(
        mac_dirs.cache_dir,
        PathBuf::from("/Users/alice/.gpin/cache")
    );
    assert_eq!(
        mac_dirs.session_file,
        PathBuf::from("/Users/alice/.gpin/session.json")
    );

    // 2. Linux / Windows -> системные XDG / LocalAppData каталоги
    let other_dirs = AppCache::resolve_os_storage_dirs_for(
        false,
        Some(PathBuf::from("/home/alice")),
        Some(PathBuf::from("/home/alice/.local/share")),
        Some(PathBuf::from("/home/alice/.cache")),
        Some(PathBuf::from("/home/alice/.config")),
    );
    assert_eq!(
        other_dirs.data_dir,
        PathBuf::from("/home/alice/.local/share/gpin")
    );
    assert_eq!(other_dirs.cache_dir, PathBuf::from("/home/alice/.cache/gpin"));
    assert_eq!(
        other_dirs.session_file,
        PathBuf::from("/home/alice/.config/gpin/session.json")
    );

    // 3. Миграция легаси ./cred_root и ./cache в новую целевую директорию ОС
    let nanos = SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let sandbox = std::env::temp_dir().join(format!(
        "gpin_os_migrate_{}_{}",
        std::process::id(),
        nanos
    ));
    let legacy_base = sandbox.join("legacy_cwd");
    let target_root = sandbox.join("home_gpin");
    let legacy_cred = legacy_base.join("cred_root");
    let legacy_cache = legacy_base.join("cache");
    std::fs::create_dir_all(&legacy_cred).unwrap();
    std::fs::create_dir_all(legacy_cache.join("images")).unwrap();
    std::fs::create_dir_all(legacy_cache.join("board_pins").join("feeds")).unwrap();

    let state = SavedAppState {
        selected_board_id: Some("b_legacy".into()),
        ..Default::default()
    };
    std::fs::write(
        legacy_cred.join("app_state.json"),
        serde_json::to_string(&state).unwrap(),
    )
    .unwrap();
    std::fs::write(legacy_cred.join("dock_layout.json"), "{\"version\":1}").unwrap();
    std::fs::write(
        legacy_cred.join("rust_session.json"),
        serde_json::json!({
            "username": "migrated",
            "cookie": "csrftoken=c1; _pinterest_sess=s1"
        })
        .to_string(),
    )
    .unwrap();
    std::fs::write(legacy_cache.join("images").join("sample.jpg"), vec![1u8; 300]).unwrap();
    std::fs::write(
        legacy_cache.join("board_pins").join("feeds").join("b1_pins.json"),
        "[]",
    )
    .unwrap();

    let migrated_cache = AppCache::with_storage_dirs(
        &target_root,
        target_root.join("cache"),
        Some(target_root.join("session.json")),
        false,
    );
    migrated_cache.migrate_legacy_dir_if_needed(&legacy_base);

    assert_eq!(
        migrated_cache.load_app_state().selected_board_id.as_deref(),
        Some("b_legacy")
    );
    assert!(migrated_cache.dock_state_file().is_file());
    assert_eq!(
        migrated_cache.load_session(),
        Some(("migrated".into(), "csrftoken=c1; _pinterest_sess=s1".into()))
    );
    assert!(!legacy_cred.join("rust_session.json").exists());
    assert!(migrated_cache.images_dir.join("sample.jpg").is_file());
    assert!(migrated_cache.board_feeds_dir.join("b1_pins.json").is_file());

    let _ = std::fs::remove_dir_all(sandbox);
}

#[test]
fn keychain_policy_disables_keychain_in_debug_and_respects_env_override() {
    // Release на macOS/Windows использует связку ключей, debug — нет (без диалога пароля).
    assert!(!AppCache::should_use_os_keychain_for(true, true, None));
    assert!(AppCache::should_use_os_keychain_for(true, false, None));
    assert!(!AppCache::should_use_os_keychain_for(false, false, None));

    // Явный env-переопределитель GPIN_USE_KEYCHAIN управляет в обоих режимах на поддерживаемых ОС.
    assert!(AppCache::should_use_os_keychain_for(true, true, Some("1")));
    assert!(AppCache::should_use_os_keychain_for(
        true,
        true,
        Some("true")
    ));
    assert!(AppCache::should_use_os_keychain_for(true, true, Some("yes")));
    assert!(!AppCache::should_use_os_keychain_for(
        true,
        false,
        Some("0")
    ));
    assert!(!AppCache::should_use_os_keychain_for(
        true,
        false,
        Some("false")
    ));
    assert!(!AppCache::should_use_os_keychain_for(
        true,
        false,
        Some("no")
    ));
    assert!(!AppCache::should_use_os_keychain_for(
        false,
        false,
        Some("1")
    ));
}

#[test]
fn cache_summary_and_selective_clear_operations_work() {
    let (cache, root) = temp_cache("summary_clear");

    assert_eq!(format_bytes_human(512), "512 Б");
    assert_eq!(format_bytes_human(2048), "2.0 КБ");
    assert_eq!(format_bytes_human(5 * 1024 * 1024), "5.0 МБ");

    let gen_img = cache.image_path_for_url("https://i.pinimg.com/474x/gen.jpg");
    std::fs::write(&gen_img, vec![1u8; 400]).unwrap();
    let board_img = cache.image_path_for_url_in(
        CacheBucket::BoardPins,
        "https://i.pinimg.com/474x/board.jpg",
    );
    std::fs::write(&board_img, vec![2u8; 500]).unwrap();

    let rec_pin = make_pin("r1", "Rec", "", "B", "A");
    let board_pin = make_pin("b1", "Board", "", "B", "A");
    cache.append_feed("b_main", FeedType::Recommendations.as_str(), &[rec_pin]);
    cache.append_feed("b_main", FeedType::BoardPins.as_str(), &[board_pin]);
    // BoardPins кэш также загружается; clear_general_cache не должен удалять ни board_images, ни board_feeds
    let summary = cache.cache_summary();
    assert_eq!(summary.general_images.files, 1);
    assert_eq!(summary.general_images.bytes, 400);
    assert_eq!(summary.general_feeds.files, 1);
    assert_eq!(summary.board_images.files, 1);
    assert_eq!(summary.board_images.bytes, 500);
    assert_eq!(summary.board_feeds.files, 1);
    assert_eq!(summary.total_files(), 4);

    // Очистка общего кэша удаляет рекомендации и общий кэш, но не трогает кэш досок
    let report_gen = cache.clear_general_cache();
    assert_eq!(report_gen.evicted_files, 2);
    let after_gen = cache.cache_summary();
    assert_eq!(after_gen.total_general_bytes(), 0);
    assert_eq!(after_gen.board_images.files, 1);
    assert_eq!(after_gen.board_feeds.files, 1);

    // Очистка всего кэша удаляет и кэш досок
    let report_all = cache.clear_all_caches();
    assert_eq!(report_all.evicted_files, 2);
    let after_all = cache.cache_summary();
    assert_eq!(after_all.total_files(), 0);
    assert_eq!(after_all.total_bytes(), 0);

    let _ = std::fs::remove_dir_all(root);
}
