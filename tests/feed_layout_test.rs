use gpui_kit::{px, size};
use gpin::models::{FeedType, PinData};
use gpin::state::feed::{
    MAX_SAVED_FEED_SCROLL_POSITIONS, feed_scroll_state_key, record_feed_scroll_position,
    sanitize_feed_scroll_positions,
};
use gpin::ui::feed_delegate::{
    BACK_TO_TOP_SCROLL_THRESHOLD, CARD_BORDER_V, CARD_GAP, CARD_MARGIN_V, CARD_PADDING_H,
    CARD_PADDING_V, DEFAULT_IMAGE_HEIGHT, FeedItemEntry, FeedLayoutCache, LOADING_CARD_HEIGHT,
    TITLE_HEIGHT, TITLE_LINE_HEIGHT_PX, TITLE_MAX_LINES, compute_feed_item_sizes,
    compute_feed_scroll_metrics, feed_card_width,
};
use std::collections::BTreeMap;
use std::path::PathBuf;
use std::rc::Rc;

fn sample_pin(id: &str, title: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "author".into(),
        author_username: None,
        board: "board".into(),
        link: String::new(),
        pin_url: format!("https://pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 1,
    }
}

fn write_temp_png(name: &str, width: u32, height: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("gpin_feed_tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    let img = image::RgbaImage::new(width, height);
    img.save(&path).expect("save temp png");
    path
}

#[test]
fn feed_item_entry_computes_dynamic_height_from_image_aspect_ratio() {
    let wide_path = write_temp_png("wide.png", 400, 200);
    let tall_path = write_temp_png("tall.png", 200, 600);

    let wide = FeedItemEntry::from_pin(sample_pin("1", "Wide"), Some(wide_path.clone()));
    let tall = FeedItemEntry::from_pin(sample_pin("2", "Tall"), Some(tall_path.clone()));
    let no_img = FeedItemEntry::from_pin(sample_pin("3", "NoImage"), None);

    let card_width = 368.0; // 400 - 32
    let expected_img_w = card_width - CARD_PADDING_H; // 352.0

    assert_eq!(wide.image_dims, Some((400, 200)));
    assert_eq!(
        wide.image_height_for_width(card_width),
        (expected_img_w * 0.5).ceil()
    );

    assert_eq!(tall.image_dims, Some((200, 600)));
    assert_eq!(
        tall.image_height_for_width(card_width),
        (expected_img_w * 3.0).ceil()
    );

    assert_eq!(no_img.image_height_for_width(card_width), 0.0);
    assert!(tall.card_height_for_width(card_width) > wide.card_height_for_width(card_width));

    let sizes = compute_feed_item_sizes(&[wide, tall, no_img], card_width, true);
    assert_eq!(sizes.len(), 4);
    assert_eq!(sizes[3], size(px(card_width), px(LOADING_CARD_HEIGHT)));

    let _ = std::fs::remove_file(wide_path);
    let _ = std::fs::remove_file(tall_path);
}

#[test]
fn feed_item_entry_handles_missing_and_invalid_image_files_gracefully() {
    let missing = PathBuf::from("/nonexistent/gpin/missing.png");
    let entry_missing = FeedItemEntry::from_pin(sample_pin("4", "Missing"), Some(missing));
    assert_eq!(entry_missing.image_dims, None);
    assert_eq!(
        entry_missing.image_height_for_width(368.0),
        DEFAULT_IMAGE_HEIGHT
    );

    let dir = std::env::temp_dir().join("gpin_feed_tests");
    let _ = std::fs::create_dir_all(&dir);
    let corrupt = dir.join("corrupt.png");
    std::fs::write(&corrupt, b"not an image").unwrap();
    let entry_corrupt = FeedItemEntry::from_pin(sample_pin("5", "Corrupt"), Some(corrupt.clone()));
    assert_eq!(entry_corrupt.image_dims, None);
    assert_eq!(
        entry_corrupt.card_height_for_width(368.0),
        CARD_PADDING_V
            + CARD_BORDER_V
            + DEFAULT_IMAGE_HEIGHT
            + CARD_GAP
            + TITLE_HEIGHT
            + CARD_MARGIN_V
    );
    const {
        assert!(TITLE_HEIGHT >= TITLE_LINE_HEIGHT_PX * TITLE_MAX_LINES as f32);
        assert!(TITLE_LINE_HEIGHT_PX >= 18.0);
    }
    let _ = std::fs::remove_file(corrupt);
}

#[test]
fn compute_feed_item_sizes_scales_with_column_width_and_loading_flag() {
    let square_path = write_temp_png("square.png", 300, 300);
    let entry = FeedItemEntry::from_pin(sample_pin("6", "Square"), Some(square_path.clone()));

    let narrow_sizes = compute_feed_item_sizes(std::slice::from_ref(&entry), 260.0, false);
    let wide_sizes = compute_feed_item_sizes(std::slice::from_ref(&entry), 500.0, false);
    assert_eq!(narrow_sizes.len(), 1);
    assert_eq!(wide_sizes.len(), 1);
    assert!(wide_sizes[0].height > narrow_sizes[0].height);

    let empty_idle = compute_feed_item_sizes(&[], 368.0, false);
    let empty_loading = compute_feed_item_sizes(&[], 368.0, true);
    assert!(empty_idle.is_empty());
    assert_eq!(empty_loading.len(), 1);
    assert_eq!(empty_loading[0], size(px(368.0), px(LOADING_CARD_HEIGHT)));

    let _ = std::fs::remove_file(square_path);
}

#[test]
fn feed_layout_cache_reuses_rc_and_invalidates_on_relevant_changes() {
    let entries = vec![
        FeedItemEntry::from_pin(sample_pin("1", "Nordic Chair"), None),
        FeedItemEntry::from_pin(sample_pin("2", "Swiss Poster"), None),
    ];
    let mut cache = FeedLayoutCache::default();

    let (vis1, sizes1) = cache.get_or_compute(&entries, 1, "", 368.0, false, false);
    assert_eq!(*vis1, vec![0, 1]);
    assert_eq!(sizes1.len(), 2);

    // Повторный вызов с теми же параметрами возвращает те же Rc без перерасчёта
    let (vis2, sizes2) = cache.get_or_compute(&entries, 1, "", 368.0, false, false);
    assert!(Rc::ptr_eq(&vis1, &vis2));
    assert!(Rc::ptr_eq(&sizes1, &sizes2));

    // Смена версии, фильтра, ширины, loading или retry_card сбрасывает кэш
    let (vis_filtered, sizes_filtered) =
        cache.get_or_compute(&entries, 1, "swiss", 368.0, false, false);
    assert_eq!(*vis_filtered, vec![1]);
    assert_eq!(sizes_filtered.len(), 1);
    assert!(!Rc::ptr_eq(&vis1, &vis_filtered));

    let (vis_retry, sizes_retry) =
        cache.get_or_compute(&entries, 1, "swiss", 368.0, false, true);
    assert_eq!(*vis_retry, vec![1]);
    assert_eq!(sizes_retry.len(), 2);
    assert_eq!(sizes_retry[1], size(px(368.0), px(LOADING_CARD_HEIGHT)));

    let (_vis_ver, sizes_ver) = cache.get_or_compute(&entries, 2, "", 420.0, false, false);
    assert_eq!(sizes_ver.len(), 2);
    assert_eq!(sizes_ver[0].width, px(420.0));
}

#[test]
fn feed_card_width_fits_panel_without_overflowing_at_min_and_narrow_widths() {
    assert_eq!(feed_card_width(380.0), 348.0);
    assert_eq!(feed_card_width(280.0), 248.0);
    assert_eq!(feed_card_width(180.0), 148.0);
    assert_eq!(feed_card_width(100.0), 88.0);
}

#[test]
fn compute_feed_scroll_metrics_handles_progress_clamping_and_back_to_top() {
    let non_scrollable = compute_feed_scroll_metrics(150.0, 0.5);
    assert!(!non_scrollable.is_scrollable);
    assert_eq!(non_scrollable.progress, 0.0);
    assert_eq!(non_scrollable.percent, 0);
    assert!(!non_scrollable.show_back_to_top);

    let top = compute_feed_scroll_metrics(0.0, 1000.0);
    assert!(top.is_scrollable);
    assert_eq!(top.progress, 0.0);
    assert_eq!(top.percent, 0);
    assert!(!top.show_back_to_top);

    let below_threshold = compute_feed_scroll_metrics(BACK_TO_TOP_SCROLL_THRESHOLD - 1.0, 1000.0);
    assert!(!below_threshold.show_back_to_top);

    let mid = compute_feed_scroll_metrics(500.0, 1000.0);
    assert!(mid.is_scrollable);
    assert!((mid.progress - 0.5).abs() < 1e-6);
    assert_eq!(mid.percent, 50);
    assert!(mid.show_back_to_top);

    let overflowed = compute_feed_scroll_metrics(2500.0, 1000.0);
    assert_eq!(overflowed.offset_y, 1000.0);
    assert_eq!(overflowed.progress, 1.0);
    assert_eq!(overflowed.percent, 100);
    assert!(overflowed.show_back_to_top);

    let invalid = compute_feed_scroll_metrics(f32::NAN, 800.0);
    assert!(invalid.is_scrollable);
    assert_eq!(invalid.offset_y, 0.0);
    assert_eq!(invalid.progress, 0.0);
    assert!(!invalid.show_back_to_top);
}

#[test]
fn feed_scroll_state_key_and_recording_preserve_and_sanitize_positions() {
    assert_eq!(
        feed_scroll_state_key(FeedType::Homefeed, Some("b1"), None, None).as_deref(),
        Some("homefeed")
    );
    assert_eq!(
        feed_scroll_state_key(FeedType::BoardPins, Some("b1"), None, None).as_deref(),
        Some("pins:b1")
    );
    assert_eq!(
        feed_scroll_state_key(FeedType::Recommendations, Some("b1"), None, None).as_deref(),
        Some("recs:b1")
    );
    assert_eq!(
        feed_scroll_state_key(FeedType::SectionPins, Some("b1"), Some("sec_9"), None).as_deref(),
        Some("section:sec_9")
    );
    assert_eq!(
        feed_scroll_state_key(FeedType::Search, Some("b1"), None, Some("  Bauhaus Lamp ")).as_deref(),
        Some("search:q_bauhaus_lamp")
    );
    assert_eq!(feed_scroll_state_key(FeedType::BoardPins, None, None, None), None);

    let mut positions = BTreeMap::new();
    assert!(!record_feed_scroll_position(&mut positions, "pins:b1", 0.5));
    assert!(positions.is_empty());

    assert!(record_feed_scroll_position(&mut positions, "pins:b1", 345.67));
    assert_eq!(positions.get("pins:b1"), Some(&345.7));
    assert!(!record_feed_scroll_position(&mut positions, "pins:b1", 345.72));

    // Сброс обратно к началу удаляет сохранённую позицию
    assert!(record_feed_scroll_position(&mut positions, "pins:b1", 0.0));
    assert!(!positions.contains_key("pins:b1"));

    // Проверка санитизации и ограничения числа записей
    let mut raw = BTreeMap::new();
    raw.insert("".to_string(), 100.0);
    raw.insert("tiny".to_string(), 0.4);
    raw.insert("nan".to_string(), f32::NAN);
    for i in 0..(MAX_SAVED_FEED_SCROLL_POSITIONS + 20) {
        raw.insert(format!("pins:{i:03}"), (i as f32) + 10.0);
    }
    let sanitized = sanitize_feed_scroll_positions(raw);
    assert_eq!(sanitized.len(), MAX_SAVED_FEED_SCROLL_POSITIONS);
    assert!(!sanitized.contains_key("tiny"));
    assert!(!sanitized.contains_key("nan"));
}
