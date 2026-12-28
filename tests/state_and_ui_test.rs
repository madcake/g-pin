use gpui_kit::component::select::SelectItem;
use gpui_kit::component::IndexPath;
use gpui_kit::ImageFormat;
use gpin::cache::AppCache;
use gpin::models::{
    AppThemePreference, Board, BoardSection, BoardSelectionTarget, FeedType, FollowedUser, PinData,
    PinRecsSource, RecPinEntry,
};
use gpin::state::auth::{
    build_board_select_items, normalize_username_input, parse_and_normalize_cookie,
    validate_login_credentials,
};
use gpin::state::feed::{
    FeedExportFormat, MAX_SEARCH_HISTORY, append_unique_feed_items, build_board_export_json,
    build_board_export_urls, filter_unseen_pins, filtered_feed_indices, next_feed_index,
    normalize_search_query, pin_matches_local_filter, record_search_history,
    remove_pin_from_feed_items, remove_search_history_item, resolve_next_feed_pins,
    sanitize_search_history, search_cache_board_key, suggested_export_filename, FeedBatchCursor,
};
use gpin::state::mutations::{
    format_delete_pin_dialog_copy, format_delete_pin_result, format_repin_result,
    should_refresh_feed_after_repin, validate_delete_pin_target, validate_new_pin_image_url,
    validate_new_pin_source, validate_repin_target, NewPinImageSource,
};
use gpin::state::tabs::{
    append_unique_recommendations, can_pan_image_in_viewport, compute_clamped_pan,
    compute_clamped_pan_in_viewport, compute_focal_pan_after_zoom, compute_next_zoom,
    fit_image_size, is_zoom_above_native, native_1to1_zoom_for_image, next_active_tab_after_close,
    rendered_image_size, step_smooth_zoom,
};
use gpin::state::BoardSelectItem;
use gpin::ui::boards_list::BoardsListDelegate;
use gpin::ui::feed::{feed_header_title, feed_mode_label, toggle_feed_type};
use gpin::ui::feed_delegate::FeedItemEntry;
use gpin::ui::pin_actions::{
    format_source_domain, image_format_from_bytes_and_path, sanitize_external_http_url,
};
use gpin::ui::recs_grid::recs_source_label;
use gpin::ui::settings_modal::theme_preference_label;
use gpin::ui::status_bar::{
    format_status_bar_shown_label, format_status_bar_shown_label_with_filter,
};
use gpin::ui::zoom_viewer::{
    compute_zoom_minimap_geometry, detail_image_status_label, detail_image_status_with_resolution,
    format_original_resolution_label, minimap_fraction_from_window_pos, resolve_detail_image,
    zoom_delta_from_scroll, DetailImageStatus,
};
use std::collections::HashSet;
use std::path::PathBuf;

fn sample_pin(id: &str) -> PinData {
    PinData {
        id: id.into(),
        title: format!("Pin {id}"),
        description: String::new(),
        author: "Alice".into(),
        author_username: Some("alice_dev".into()),
        board: "Board".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 1,
    }
}

#[test]
fn board_select_item_exposes_label_and_board_id() {
    let item = BoardSelectItem {
        board: Board {
            id: "board_99".into(),
            name: "Typography".into(),
            pin_count: 64,
            section_count: 0,
            owner_username: Some("alice".into()),
        },
        label: "Typography (64)".into(),
    };
    assert_eq!(item.title().as_ref(), "Typography (64)");
    assert_eq!(item.value(), "board_99");
}

#[test]
fn next_feed_index_clamps_bounds_and_handles_empty_feed() {
    assert_eq!(next_feed_index(None, 1, 0), None);
    assert_eq!(next_feed_index(Some(0), 1, 0), None);
    assert_eq!(next_feed_index(None, 1, 5), Some(0));
    assert_eq!(next_feed_index(None, -1, 5), Some(0));
    assert_eq!(next_feed_index(Some(0), -1, 5), Some(0));
    assert_eq!(next_feed_index(Some(2), 1, 5), Some(3));
    assert_eq!(next_feed_index(Some(4), 1, 5), Some(4));
    assert_eq!(next_feed_index(Some(4), -2, 5), Some(2));
}

#[test]
fn zoom_and_pan_calculations_clamp_within_viewport_bounds() {
    assert_eq!(compute_next_zoom(1.0, 0.25, None), 1.25);
    assert_eq!(compute_next_zoom(7.8, 0.5, None), 8.0);
    assert_eq!(compute_next_zoom(0.6, -0.5, None), 0.5);
    assert_eq!(compute_next_zoom(2.0, 0.0, Some(1.0)), 1.0);
    assert_eq!(compute_next_zoom(1.0, 0.0, Some(10.0)), 8.0);

    // Единый Fit масштабирует и широкие, и портретные изображения строго в пределы viewport
    assert_eq!(fit_image_size(800.0, 600.0, Some((1000, 1000))), (600.0, 600.0));
    assert_eq!(fit_image_size(800.0, 600.0, Some((500, 1000))), (300.0, 600.0));
    assert_eq!(fit_image_size(400.0, 600.0, Some((2000, 1000))), (400.0, 200.0));
    assert_eq!(rendered_image_size(0.5, 800.0, 600.0, Some((1000, 1000))), (300.0, 300.0));

    // При zoom <= 1.0 сдвиг центрируется к (0, 0) для любой геометрии
    assert_eq!(compute_clamped_pan(1.0, Some((1000, 1000)), -50.0, -50.0), (0.0, 0.0));
    assert_eq!(compute_clamped_pan(0.5, Some((1000, 1000)), 80.0, -80.0), (0.0, 0.0));
    assert!(!can_pan_image_in_viewport(1.0, Some((1000, 1000)), 800.0, 600.0));
    assert!(!can_pan_image_in_viewport(0.5, Some((1000, 1000)), 800.0, 600.0));

    // Портретное фото 500x1000 в viewport 800x600 при zoom = 2.0 имеет размер 600x1200:
    // по X ещё влезает (pan_x = 0), по Y переполняет -> clamp ±(1200-600)/2 = ±300
    assert!(can_pan_image_in_viewport(2.0, Some((500, 1000)), 800.0, 600.0));
    assert_eq!(
        compute_clamped_pan_in_viewport(2.0, Some((500, 1000)), -999.0, 999.0, 800.0, 600.0),
        (0.0, 300.0)
    );
    assert_eq!(
        compute_clamped_pan_in_viewport(2.0, Some((500, 1000)), 25.0, -999.0, 800.0, 600.0),
        (0.0, -300.0)
    );

    // Квадрат 1000x1000 в дефолтном viewport 620x540 при zoom = 2.0: 1080x1080 -> max_x = 230, max_y = 270
    assert_eq!(
        compute_clamped_pan(2.0, Some((1000, 1000)), -999.0, 999.0),
        (-230.0, 270.0)
    );

    // Колёсико мыши / тачпад (без модификаторов) рассчитывает шаг масштаба и игнорирует горизонтальный скролл
    assert_eq!(
        zoom_delta_from_scroll(gpui_kit::ScrollDelta::Lines(gpui_kit::point(3.0, 0.0))),
        None
    );
    assert!(
        zoom_delta_from_scroll(gpui_kit::ScrollDelta::Lines(gpui_kit::point(0.0, 1.0)))
            .is_some_and(|d| (0.0..=0.3).contains(&d) && d > 0.0)
    );
    assert!(
        zoom_delta_from_scroll(gpui_kit::ScrollDelta::Lines(gpui_kit::point(0.0, -1.0)))
            .is_some_and(|d| (-0.3..0.0).contains(&d))
    );
    assert!(
        zoom_delta_from_scroll(gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.0),
            gpui_kit::px(10.0),
        )))
        .is_some_and(|d| (d - 0.045).abs() < 1e-5)
    );
    assert_eq!(
        zoom_delta_from_scroll(gpui_kit::ScrollDelta::Pixels(gpui_kit::point(
            gpui_kit::px(0.0),
            gpui_kit::px(-100.0),
        ))),
        Some(-0.18)
    );

    // Плавная покадровая интерполяция zoom и pan сходится к цели без резких скачков
    let mut z = 1.0;
    let mut px_val = 0.0;
    let mut py_val = 0.0;
    let running_1 = step_smooth_zoom(&mut z, 2.0, &mut px_val, -120.0, &mut py_val, -80.0, 1.0 / 60.0);
    assert!(running_1);
    assert!(z > 1.0 && z < 1.5);
    assert!(px_val < 0.0 && px_val > -120.0);
    assert!(py_val < 0.0 && py_val > -80.0);

    for _ in 0..40 {
        step_smooth_zoom(&mut z, 2.0, &mut px_val, -120.0, &mut py_val, -80.0, 1.0 / 60.0);
    }
    let settled = !step_smooth_zoom(&mut z, 2.0, &mut px_val, -120.0, &mut py_val, -80.0, 1.0 / 60.0);
    assert!(settled);
    assert_eq!((z, px_val, py_val), (2.0, -120.0, -80.0));

    // Фокусный zoom удерживает точку под курсором и плавно центрируется при возврате к 1.0 или < 1.0
    let (fx, fy) = compute_focal_pan_after_zoom(
        1.0,
        2.0,
        0.0,
        0.0,
        Some((400.0, 400.0)),
        Some((1000, 1000)),
        500.0,
        500.0,
    );
    assert!((-250.0..0.0).contains(&fx));
    assert!((-250.0..0.0).contains(&fy));
    assert_eq!(
        compute_focal_pan_after_zoom(
            2.0,
            1.0,
            fx,
            fy,
            Some((400.0, 400.0)),
            Some((1000, 1000)),
            500.0,
            500.0,
        ),
        (0.0, 0.0)
    );
    assert_eq!(
        compute_focal_pan_after_zoom(
            1.0,
            0.5,
            0.0,
            0.0,
            Some((400.0, 100.0)),
            Some((1000, 1000)),
            500.0,
            500.0,
        ),
        (0.0, 0.0)
    );

    // 1:1 нативный зум с учётом Retina (scale_factor = 2.0) и без Retina (1.0)
    // Изображение 2000x2000, fit в 500x500 -> fit_w = 500; при 1x -> 4.0x, при 2x -> 2.0x
    assert_eq!(
        native_1to1_zoom_for_image(Some((2000, 2000)), 500.0, 500.0, 1.0),
        Some(4.0)
    );
    assert_eq!(
        native_1to1_zoom_for_image(Some((2000, 2000)), 500.0, 500.0, 2.0),
        Some(2.0)
    );
    assert!(!is_zoom_above_native(2.0, Some((2000, 2000)), 500.0, 500.0, 2.0));
    assert!(is_zoom_above_native(2.5, Some((2000, 2000)), 500.0, 500.0, 2.0));

    // Миникарта скрыта при отсутствии переполнения и точно рассчитывает рамку viewport при zoom > 1.0
    assert_eq!(
        compute_zoom_minimap_geometry(500.0, 500.0, 0.0, 0.0, 500.0, 500.0, 100.0),
        None
    );
    let mm = compute_zoom_minimap_geometry(1000.0, 1000.0, 0.0, 0.0, 500.0, 500.0, 100.0)
        .expect("minimap should appear when image overflows viewport");
    assert_eq!((mm.img_w, mm.img_h), (100.0, 100.0));
    assert_eq!((mm.rect_x, mm.rect_y, mm.rect_w, mm.rect_h), (25.0, 25.0, 50.0, 50.0));

    let mm_bounds = (100.0, 50.0, 500.0, 500.0);
    // Правый-нижний угол миникарты (margin=8, border=1, w=100) находится на x=100+500-9-50=541, y=50+500-9-50=491
    let (center_fx, center_fy) = minimap_fraction_from_window_pos(541.0, 491.0, mm_bounds, &mm);
    assert!((center_fx - 0.5).abs() < 1e-4);
    assert!((center_fy - 0.5).abs() < 1e-4);
}

#[test]
fn tab_close_index_and_recommendation_append_behave_consistently() {
    assert_eq!(next_active_tab_after_close(0, 0), None);
    assert_eq!(next_active_tab_after_close(2, 0), Some(0));
    assert_eq!(next_active_tab_after_close(2, 1), Some(1));
    assert_eq!(next_active_tab_after_close(2, 2), Some(1));

    let mut recs = vec![RecPinEntry::from_pin(
        sample_pin("10"),
        Some(PathBuf::from("/a/10.jpg")),
    )];
    let incoming = vec![
        RecPinEntry::from_pin(sample_pin("source"), None),
        RecPinEntry::from_pin(sample_pin("10"), None),
        RecPinEntry::from_pin(sample_pin("20"), Some(PathBuf::from("/a/20.jpg"))),
        RecPinEntry::from_pin(sample_pin("30"), None),
    ];
    append_unique_recommendations(&mut recs, incoming, "source");

    let ids: Vec<_> = recs.iter().map(|entry| entry.pin.id.as_str()).collect();
    assert_eq!(ids, vec!["10", "20", "30"]);
}

#[test]
fn boards_list_delegate_handles_unicode_search_and_missing_ids() {
    let boards = vec![
        Board {
            id: "1".into(),
            name: "Интерьеры Сканди".into(),
            pin_count: 15,
            section_count: 0,
            owner_username: None,
        },
        Board {
            id: "2".into(),
            name: "Графика и Плакаты".into(),
            pin_count: 30,
            section_count: 0,
            owner_username: None,
        },
    ];
    let mut delegate = BoardsListDelegate::new(boards.clone());
    delegate.apply_filter("ПЛАКАТ");
    assert_eq!(delegate.filtered_len(), 1);
    assert_eq!(
        delegate.board_at(IndexPath::default().row(0)).map(|b| b.id.as_str()),
        Some("2")
    );
    assert_eq!(delegate.index_of_board("1"), None);
    assert_eq!(delegate.index_of_board("2"), Some(IndexPath::default().row(0)));

    delegate.set_boards(boards, "несуществующая");
    assert_eq!(delegate.filtered_len(), 0);
    assert!(delegate.board_at(IndexPath::default().row(0)).is_none());
}

#[test]
fn auth_and_new_pin_validation_and_ui_labels_work() {
    // @username необязателен: пустой даёт None (автоопределение по API), @alice очищается до alice
    assert_eq!(normalize_username_input(""), Ok(None));
    assert_eq!(normalize_username_input("  @ "), Ok(None));
    assert_eq!(
        normalize_username_input("  @Alice_1 "),
        Ok(Some("Alice_1".to_string()))
    );
    assert!(normalize_username_input("alice smith").is_err());

    // Сырая строка Cookie + обязательные csrftoken и _pinterest_sess
    assert!(validate_login_credentials("", "csrftoken=1").is_err());
    assert!(validate_login_credentials("", "_pinterest_sess=abc").is_err());
    assert!(validate_login_credentials("alice", "   ").is_err());
    let (user_opt, norm_cookie) = validate_login_credentials(
        " @alice ",
        " Cookie: \"csrftoken=tok1; _pinterest_sess=sess1; csrftoken=tok2\" ",
    )
    .unwrap();
    assert_eq!(user_opt, Some("alice".to_string()));
    assert_eq!(norm_cookie.csrf_token, "tok2");
    assert_eq!(norm_cookie.pinterest_sess, "sess1");
    assert_eq!(
        norm_cookie.header,
        "csrftoken=tok2; _pinterest_sess=sess1"
    );

    // Заголовок DevTools (cookie\ncsrftoken=...) и защита от инъекции CRLF в значениях
    let multiline_hdr = parse_and_normalize_cookie(
        "cookie\ncsrftoken=tok3; _pinterest_sess=sess3",
    )
    .unwrap();
    assert_eq!(multiline_hdr.header, "csrftoken=tok3; _pinterest_sess=sess3");
    assert!(parse_and_normalize_cookie("csrftoken=tok3\r\nX-Evil: 1; _pinterest_sess=s").is_err());

    // Формат Copy as cURL (многострочный c -H и -b)
    let curl_cmd = r#"curl 'https://www.pinterest.com/resource/BoardsResource/get/' \
  -H 'accept: application/json' \
  -H 'cookie: csrftoken="csrf_curl"; _auth=1; _pinterest_sess=sess_curl' \
  --compressed"#;
    let parsed_curl = parse_and_normalize_cookie(curl_cmd).unwrap();
    assert_eq!(parsed_curl.csrf_token, "csrf_curl");
    assert_eq!(parsed_curl.pinterest_sess, "sess_curl");
    assert!(parsed_curl.header.contains("_auth=1"));

    let curl_b = r#"curl -b 'csrftoken=b_tok; _pinterest_sess=b_sess' https://www.pinterest.com/"#;
    let parsed_curl_b = parse_and_normalize_cookie(curl_b).unwrap();
    assert_eq!(
        parsed_curl_b.header,
        "csrftoken=b_tok; _pinterest_sess=b_sess"
    );
    assert!(parse_and_normalize_cookie("curl https://www.pinterest.com/").is_err());

    // Формат JSON (массив EditThisCookie / Cookie-Editor с фильтром домена + обёртка cookies + объект)
    let json_arr = r#"[
        {"domain": ".google.com", "name": "csrftoken", "value": "wrong"},
        {"domain": ".pinterest.com", "name": "csrftoken", "value": "json_tok"},
        {"domain": ".pinterest.com", "name": "_pinterest_sess", "value": "json_sess"}
    ]"#;
    let parsed_json_arr = parse_and_normalize_cookie(json_arr).unwrap();
    assert_eq!(
        parsed_json_arr.header,
        "csrftoken=json_tok; _pinterest_sess=json_sess"
    );

    let json_obj = r#"{"csrftoken": "map_tok", "_pinterest_sess": "map_sess"}"#;
    let parsed_json_obj = parse_and_normalize_cookie(json_obj).unwrap();
    assert_eq!(
        parsed_json_obj.header,
        "csrftoken=map_tok; _pinterest_sess=map_sess"
    );

    let boards = vec![Board {
        id: "b10".into(),
        name: "Posters".into(),
        pin_count: 17,
        section_count: 1,
        owner_username: Some("alice".into()),
    }];
    let select_items = build_board_select_items(&boards);
    assert_eq!(select_items.len(), 1);
    assert_eq!(select_items[0].title().as_ref(), "Posters (17)");
    assert_eq!(select_items[0].value(), "b10");

    assert!(validate_new_pin_image_url("   ").is_err());
    assert_eq!(
        validate_new_pin_image_url("  https://example.com/a.jpg  "),
        Ok("https://example.com/a.jpg".to_string())
    );
    assert!(validate_new_pin_source("   ", None).is_err());
    assert_eq!(
        validate_new_pin_source("  https://example.com/a.jpg  ", None),
        Ok(NewPinImageSource::Url("https://example.com/a.jpg".to_string()))
    );
    let tmp_img = std::env::temp_dir().join(format!("gpin_new_pin_src_{}.png", std::process::id()));
    std::fs::write(&tmp_img, b"fake_png").unwrap();
    assert_eq!(
        validate_new_pin_source("", Some(&tmp_img)),
        Ok(NewPinImageSource::LocalFile(tmp_img.clone()))
    );
    let _ = std::fs::remove_file(&tmp_img);
    assert!(validate_new_pin_source("", Some(&tmp_img)).is_err());

    assert_eq!(feed_mode_label(FeedType::BoardPins), "Пины доски");
    assert_eq!(feed_mode_label(FeedType::SectionPins), "Поддоска");
    assert_eq!(feed_mode_label(FeedType::Recommendations), "Рекомендации");
    assert_eq!(feed_mode_label(FeedType::Search), "Поиск пинов");
    assert_eq!(
        toggle_feed_type(FeedType::BoardPins),
        FeedType::Recommendations
    );
    assert_eq!(
        toggle_feed_type(FeedType::SectionPins),
        FeedType::BoardPins
    );
    assert_eq!(
        toggle_feed_type(FeedType::Recommendations),
        FeedType::BoardPins
    );
    assert_eq!(toggle_feed_type(FeedType::Search), FeedType::BoardPins);

    let section_target = BoardSelectionTarget::Section {
        board: boards[0].clone(),
        section: BoardSection {
            id: "sec1".into(),
            board_id: "b10".into(),
            title: "Swiss Grid".into(),
            pin_count: 5,
        },
    };
    assert_eq!(
        feed_header_title(
            FeedType::SectionPins,
            None,
            Some(&section_target.display_name()),
        ),
        "Posters / Swiss Grid"
    );

    assert_eq!(
        feed_header_title(FeedType::Search, Some("  scandi chair "), Some("Posters")),
        "Поиск: «scandi chair»"
    );
    assert_eq!(
        feed_header_title(FeedType::Search, Some("   "), None),
        "Поиск пинов"
    );
    assert_eq!(
        feed_header_title(FeedType::BoardPins, Some("scandi"), Some("Posters")),
        "Posters"
    );
    assert_eq!(
        feed_header_title(FeedType::BoardPins, None, None),
        "Выберите доску"
    );

    assert!(normalize_search_query("   ").is_err());
    assert_eq!(
        normalize_search_query("  nordic  poster  "),
        Ok("nordic  poster".to_string())
    );
    assert_eq!(
        search_cache_board_key("  Nordic   Poster! "),
        "q_nordic_poster_"
    );

    assert_eq!(
        recs_source_label(&PinRecsSource::RelatedPinFeed),
        "визуально похожие"
    );
    assert_eq!(
        recs_source_label(&PinRecsSource::RelatedModules),
        "связанные модули"
    );
    assert_eq!(
        recs_source_label(&PinRecsSource::SearchFallback("posters".into())),
        "поиск по метаданным"
    );

    assert_eq!(
        format_status_bar_shown_label(0, false, false),
        "Не авторизован"
    );
    assert_eq!(
        format_status_bar_shown_label(0, true, true),
        "Загрузка ленты..."
    );
    assert_eq!(
        format_status_bar_shown_label(25, true, false),
        "Показано: 25"
    );
    assert_eq!(
        format_status_bar_shown_label(25, true, true),
        "Показано: 25"
    );
}

#[test]
fn repin_validation_and_feedback_formatting_work() {
    let board = Board {
        id: "b42".into(),
        name: "Architecture".into(),
        pin_count: 11,
        section_count: 0,
        owner_username: None,
    };

    assert!(validate_repin_target(false, Some(board.clone()), "p1").is_err());
    assert!(validate_repin_target(true, Some(board.clone()), "  ").is_err());
    assert!(validate_repin_target(true, None, "p1").is_err());
    let validated = validate_repin_target(true, Some(board), "p1").unwrap();
    assert_eq!(validated.id, "b42");

    let ok_fb = format_repin_result("p1", "Architecture", &Ok(()));
    assert!(!ok_fb.is_error);
    assert_eq!(ok_fb.pin_id, "p1");
    assert!(ok_fb.message.contains("Architecture"));

    let err_fb = format_repin_result(
        "p1",
        "Architecture",
        &Err(anyhow::anyhow!("HTTP 403 Forbidden")),
    );
    assert!(err_fb.is_error);
    assert_eq!(err_fb.pin_id, "p1");
    assert!(err_fb.message.contains("403"));

    // После успешного сохранения на текущую открытую доску лента пинов обновляется
    assert!(should_refresh_feed_after_repin(
        true,
        Some("b42"),
        FeedType::BoardPins,
        "b42"
    ));
    // При ошибке репина, другой выбранной доске или в режиме рекомендаций лента не перезагружается
    assert!(!should_refresh_feed_after_repin(
        false,
        Some("b42"),
        FeedType::BoardPins,
        "b42"
    ));
    assert!(!should_refresh_feed_after_repin(
        true,
        Some("other"),
        FeedType::BoardPins,
        "b42"
    ));
    assert!(!should_refresh_feed_after_repin(
        true,
        None,
        FeedType::BoardPins,
        "b42"
    ));
    assert!(!should_refresh_feed_after_repin(
        true,
        Some("b42"),
        FeedType::Recommendations,
        "b42"
    ));
}

#[test]
fn delete_pin_validation_and_feedback_formatting_work() {
    let board = Board {
        id: "b42".into(),
        name: "Architecture".into(),
        pin_count: 11,
        section_count: 0,
        owner_username: None,
    };

    assert!(validate_delete_pin_target(false, true, Some(board.clone()), "p1").is_err());
    assert!(validate_delete_pin_target(true, false, Some(board.clone()), "p1").is_err());
    assert!(validate_delete_pin_target(true, true, Some(board.clone()), "  ").is_err());
    assert!(validate_delete_pin_target(true, true, None, "p1").is_err());
    let validated = validate_delete_pin_target(true, true, Some(board), "p1").unwrap();
    assert_eq!(validated.id, "b42");

    let ok_fb = format_delete_pin_result("p1", "Architecture", &Ok(()));
    assert!(!ok_fb.is_error);
    assert_eq!(ok_fb.pin_id, "p1");
    assert!(ok_fb.message.contains("Architecture"));

    let err_fb = format_delete_pin_result(
        "p1",
        "Architecture",
        &Err(anyhow::anyhow!("HTTP 403 Forbidden")),
    );
    assert!(err_fb.is_error);
    assert_eq!(err_fb.pin_id, "p1");
    assert!(err_fb.message.contains("403"));

    let (dlg_title, dlg_desc) = format_delete_pin_dialog_copy(Some("Minimal Chair"), "Architecture");
    assert_eq!(dlg_title, "Удалить пин с доски?");
    assert!(dlg_desc.contains("Minimal Chair"));
    assert!(dlg_desc.contains("Architecture"));

    let (_, dlg_desc_empty) = format_delete_pin_dialog_copy(Some("   "), "Architecture");
    assert!(dlg_desc_empty.contains("выбранный пин"));
    assert!(dlg_desc_empty.contains("Architecture"));
}

#[test]
fn remove_pin_from_feed_and_cache_updates_in_place_without_losing_selection() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_delete_feed_preserve_{}_{}",
        std::process::id(),
        nanos
    ));
    let cache = AppCache::with_root(&root);
    let board_id = "board_del";

    let pins: Vec<PinData> = (1..=5).map(|i| sample_pin(&format!("p{i}"))).collect();
    cache.append_feed(board_id, FeedType::BoardPins.as_str(), &pins);

    // 1. В кэше удаляется только целевой пин, остальные сохраняют порядок
    assert!(cache.remove_pin_from_feed(board_id, FeedType::BoardPins.as_str(), "p3"));
    assert!(!cache.remove_pin_from_feed(board_id, FeedType::BoardPins.as_str(), "missing"));
    let remaining_cached: Vec<String> = cache
        .load_feed(board_id, FeedType::BoardPins.as_str())
        .into_iter()
        .map(|p| p.id)
        .collect();
    assert_eq!(remaining_cached, vec!["p1", "p2", "p4", "p5"]);

    // 2. В активной ленте удаляется элемент, смещается cache_offset и корректно корректируется selected_feed_idx
    let mut items: Vec<FeedItemEntry> = pins
        .into_iter()
        .map(|p| FeedItemEntry::from_pin(p, None))
        .collect();
    let mut cache_offset = 4usize;

    // Удаляем элемент до выбранного (p2 при selected = 3 -> p4 сдвигается на индекс 2)
    let (removed, next_sel) = remove_pin_from_feed_items(&mut items, Some(3), &mut cache_offset, "p2");
    assert_eq!(removed, 1);
    assert_eq!(cache_offset, 3);
    assert_eq!(next_sel, Some(2));
    assert_eq!(items[2].pin.id, "p4");

    // Удаляем сам выбранный последний элемент (p5 при selected = 3 -> индекс клампится на новый последний 2)
    let (removed2, next_sel2) = remove_pin_from_feed_items(&mut items, Some(3), &mut cache_offset, "p5");
    assert_eq!(removed2, 1);
    assert_eq!(cache_offset, 3);
    assert_eq!(next_sel2, Some(2));
    let ids: Vec<_> = items.iter().map(|e| e.pin.id.as_str()).collect();
    assert_eq!(ids, vec!["p1", "p3", "p4"]);

    // Удаление оставшихся элементов до пустой ленты обнуляет selected_feed_idx и удаляет пустой файл кэша
    let _ = remove_pin_from_feed_items(&mut items, next_sel2, &mut cache_offset, "p1");
    let _ = remove_pin_from_feed_items(&mut items, Some(1), &mut cache_offset, "p3");
    let (_, empty_sel) = remove_pin_from_feed_items(&mut items, Some(0), &mut cache_offset, "p4");
    assert!(items.is_empty());
    assert_eq!(empty_sel, None);
    assert_eq!(cache_offset, 0);

    for id in ["p1", "p2", "p4", "p5"] {
        cache.remove_pin_from_feed(board_id, FeedType::BoardPins.as_str(), id);
    }
    assert!(!cache.feed_path(board_id, FeedType::BoardPins.as_str()).exists());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn detail_image_keeps_preview_until_original_is_decoded_without_flicker() {
    // 1. Оригинал ещё скачивается -> показываем готовое превью
    let downloading = resolve_detail_image(true, false, None::<Result<&str, ()>>, Some("preview"));
    assert_eq!(downloading.image, Some("preview"));
    assert_eq!(downloading.status, DetailImageStatus::LoadingOriginal);
    assert_eq!(
        detail_image_status_label(downloading.status, false),
        "Загрузка оригинала..."
    );

    // 2. Оригинал скачался на диск, но GPUI ещё декодирует его (orig_asset == None) ->
    //    превью продолжает отображаться, не мигая пустым местом
    let decoding = resolve_detail_image(false, true, None::<Result<&str, ()>>, Some("preview"));
    assert_eq!(decoding.image, Some("preview"));
    assert_eq!(decoding.status, DetailImageStatus::LoadingOriginal);

    // 3. Оригинал полностью декодирован -> мгновенно переключаемся на него
    let ready = resolve_detail_image(false, true, Some(Ok("orig")), Some("preview"));
    assert_eq!(ready.image, Some("orig"));
    assert_eq!(ready.status, DetailImageStatus::Original);
    assert_eq!(detail_image_status_label(ready.status, false), "Оригинал (orig)");
    assert_eq!(
        detail_image_status_label(ready.status, true),
        "Колёсико/пинч — масштаб, ЛКМ/Пробел — панорамирование"
    );

    // 4. Ошибка декодирования оригинала -> остаётся превью и корректный статус
    let failed = resolve_detail_image(false, true, Some(Err(())), Some("preview"));
    assert_eq!(failed.image, Some("preview"));
    assert_eq!(failed.status, DetailImageStatus::Preview);
    assert_eq!(detail_image_status_label(failed.status, false), "Превью");

    // 5. Форматирование разрешения оригинала для панели статуса
    assert_eq!(format_original_resolution_label(None), None);
    assert_eq!(format_original_resolution_label(Some((0, 100))), None);
    assert_eq!(
        format_original_resolution_label(Some((1920, 1080))).as_deref(),
        Some("1920 × 1080 px")
    );
    assert_eq!(
        detail_image_status_with_resolution(DetailImageStatus::Original, false, Some((1920, 1080))),
        "Оригинал (1920 × 1080 px)"
    );
    assert_eq!(
        detail_image_status_with_resolution(DetailImageStatus::LoadingOriginal, false, Some((1920, 1080))),
        "Загрузка оригинала... · 1920 × 1080 px"
    );
    assert_eq!(
        detail_image_status_with_resolution(DetailImageStatus::Original, true, Some((1920, 1080))),
        "Колёсико/пинч — масштаб, ЛКМ/Пробел — панорамирование · 1920 × 1080 px"
    );
}

#[test]
fn feed_dedup_prevents_cached_single_pin_from_rendering_twice() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_feed_dedup_{}_{}",
        std::process::id(),
        nanos
    ));
    let cache = AppCache::with_root(&root);
    let board_id = "board_single";
    let only_pin = sample_pin("pin_only_1");
    cache.append_feed(board_id, FeedType::BoardPins.as_str(), std::slice::from_ref(&only_pin));

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let mut feed_items: Vec<FeedItemEntry> = Vec::new();
        let mut seen_ids = HashSet::new();

        // 1-й батч читает 1 пин из дискового кэша (не зная, есть ли ещё пины на сервере).
        let batch1 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            FeedBatchCursor {
                cache_offset: 0,
                cache_exhausted: false,
                bookmark: None,
            },
            &mut seen_ids,
            |_| async move { panic!("network must not run while serving cached batch") },
        )
        .await
        .unwrap();

        assert_eq!(batch1.pins.len(), 1);
        assert_eq!(batch1.pins[0].id, "pin_only_1");
        assert!(batch1.cursor.cache_exhausted);
        assert!(batch1.has_more);
        append_unique_feed_items(
            &mut feed_items,
            batch1
                .pins
                .into_iter()
                .map(|p| FeedItemEntry::from_pin(p, None))
                .collect(),
        );

        // 2-й батч идёт в сеть с bookmark = None; сервер возвращает тот же 1 пин.
        let batch2 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            batch1.cursor,
            &mut seen_ids,
            |bm| async move {
                assert_eq!(bm, None);
                Ok((vec![sample_pin("pin_only_1")], None))
            },
        )
        .await
        .unwrap();

        assert!(batch2.pins.is_empty());
        assert!(!batch2.has_more);
        append_unique_feed_items(
            &mut feed_items,
            batch2
                .pins
                .into_iter()
                .map(|p| FeedItemEntry::from_pin(p, None))
                .collect(),
        );

        // В ленте должен остаться ровно 1 экземпляр пина.
        assert_eq!(feed_items.len(), 1);
        assert_eq!(feed_items[0].pin.id, "pin_only_1");
    });

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn feed_resolution_skips_cached_overlap_across_multiple_network_pages() {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_feed_multipage_{}_{}",
        std::process::id(),
        nanos
    ));
    let cache = AppCache::with_root(&root);
    let board_id = "board_multi";

    let cached_pins: Vec<PinData> = (1..=30).map(|i| sample_pin(&format!("p{i}"))).collect();
    cache.append_feed(board_id, FeedType::BoardPins.as_str(), &cached_pins);

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let mut feed_items: Vec<FeedItemEntry> = Vec::new();
        let mut seen_ids = HashSet::new();

        // Кэш 1..=25 и 26..=30
        let b1 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            FeedBatchCursor {
                cache_offset: 0,
                cache_exhausted: false,
                bookmark: None,
            },
            &mut seen_ids,
            |_| async { panic!("unexpected network") },
        )
        .await
        .unwrap();
        assert_eq!(b1.pins.len(), 25);
        assert!(!b1.cursor.cache_exhausted);
        append_unique_feed_items(
            &mut feed_items,
            b1.pins
                .into_iter()
                .map(|p| FeedItemEntry::from_pin(p, None))
                .collect(),
        );

        let b2 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            b1.cursor,
            &mut seen_ids,
            |_| async { panic!("unexpected network") },
        )
        .await
        .unwrap();
        assert_eq!(b2.pins.len(), 5);
        assert!(b2.cursor.cache_exhausted);
        append_unique_feed_items(
            &mut feed_items,
            b2.pins
                .into_iter()
                .map(|p| FeedItemEntry::from_pin(p, None))
                .collect(),
        );

        // Переход в сеть: page 1 (1..=25) полностью в кэше, page 2 (26..=35) частично новая.
        let b3 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            b2.cursor,
            &mut seen_ids,
            |bm| async move {
                match bm.as_deref() {
                    None => Ok((
                        (1..=25).map(|i| sample_pin(&format!("p{i}"))).collect(),
                        Some("bm2".into()),
                    )),
                    Some("bm2") => Ok((
                        (26..=35).map(|i| sample_pin(&format!("p{i}"))).collect(),
                        Some("bm3".into()),
                    )),
                    _ => unreachable!(),
                }
            },
        )
        .await
        .unwrap();

        let b3_ids: Vec<_> = b3.pins.iter().map(|p| p.id.as_str()).collect();
        assert_eq!(b3_ids, vec!["p31", "p32", "p33", "p34", "p35"]);
        assert_eq!(b3.cursor.bookmark.as_deref(), Some("bm3"));
        assert!(b3.has_more);
        append_unique_feed_items(
            &mut feed_items,
            b3.pins
                .into_iter()
                .map(|p| FeedItemEntry::from_pin(p, None))
                .collect(),
        );

        // Зациклившийся bookmark от API не вызывает бесконечный цикл и завершает загрузку.
        let b4 = resolve_next_feed_pins(
            &cache,
            board_id,
            FeedType::BoardPins,
            b3.cursor,
            &mut seen_ids,
            |bm| async move {
                assert_eq!(bm.as_deref(), Some("bm3"));
                Ok((vec![sample_pin("p35")], Some("bm3".into())))
            },
        )
        .await
        .unwrap();
        assert!(b4.pins.is_empty());
        assert!(!b4.has_more);

        // Прямая проверка защитных хелперов дедупликации.
        let extra = filter_unseen_pins(
            vec![sample_pin("p1"), sample_pin("p36"), sample_pin("p36")],
            &mut seen_ids,
        );
        assert_eq!(extra.len(), 1);
        assert_eq!(extra[0].id, "p36");

        append_unique_feed_items(
            &mut feed_items,
            vec![
                FeedItemEntry::from_pin(sample_pin("p1"), None),
                FeedItemEntry::from_pin(sample_pin("p36"), None),
                FeedItemEntry::from_pin(sample_pin("p36"), None),
            ],
        );

        let all_ids: Vec<_> = feed_items.iter().map(|e| e.pin.id.as_str()).collect();
        let expected: Vec<String> = (1..=36).map(|i| format!("p{i}")).collect();
        let expected_refs: Vec<&str> = expected.iter().map(String::as_str).collect();
        assert_eq!(all_ids, expected_refs);
    });

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn local_feed_filter_and_search_history_work_as_expected() {
    let mut pin1 = sample_pin("p101");
    pin1.title = "Minimalist Poster".into();
    pin1.description = "Swiss typography grid".into();
    pin1.author = "Elena".into();
    pin1.board = "Print Design".into();

    let mut pin2 = sample_pin("p202");
    pin2.title = "Nordic Chair".into();
    pin2.description = "Oak lounge chair".into();
    pin2.author = "Marcus".into();
    pin2.board = "Interiors".into();

    let entries = vec![
        FeedItemEntry::from_pin(pin1.clone(), None),
        FeedItemEntry::from_pin(pin2.clone(), None),
    ];

    assert_eq!(filtered_feed_indices(&entries, ""), vec![0, 1]);
    assert_eq!(filtered_feed_indices(&entries, "   "), vec![0, 1]);
    assert_eq!(filtered_feed_indices(&entries, "swiss"), vec![0]);
    assert_eq!(filtered_feed_indices(&entries, "MARCUS"), vec![1]);
    assert_eq!(filtered_feed_indices(&entries, "interiors"), vec![1]);
    assert_eq!(filtered_feed_indices(&entries, "p101"), vec![0]);
    assert!(filtered_feed_indices(&entries, "missing").is_empty());
    assert!(pin_matches_local_filter(&pin1, "elena"));

    assert_eq!(
        format_status_bar_shown_label_with_filter(1, 20, true, true, false),
        "Фильтр: 1 из 20"
    );
    assert_eq!(
        format_status_bar_shown_label_with_filter(20, 20, false, true, false),
        "Показано: 20"
    );

    // История поиска: MRU-порядок, дедупликация без учёта регистра и лимит MAX_SEARCH_HISTORY
    let mut history = sanitize_search_history(vec![
        "  ".into(),
        "Nordic Art".into(),
        "nordic art".into(),
        "Typo".into(),
    ]);
    assert_eq!(history, vec!["Nordic Art", "Typo"]);

    record_search_history(&mut history, "  typo  ");
    assert_eq!(history, vec!["typo", "Nordic Art"]);
    record_search_history(&mut history, "   ");
    assert_eq!(history, vec!["typo", "Nordic Art"]);

    for i in 0..(MAX_SEARCH_HISTORY + 5) {
        record_search_history(&mut history, &format!("query_{i}"));
    }
    assert_eq!(history.len(), MAX_SEARCH_HISTORY);
    assert_eq!(history[0], format!("query_{}", MAX_SEARCH_HISTORY + 4));

    assert!(remove_search_history_item(
        &mut history,
        &format!("QUERY_{}", MAX_SEARCH_HISTORY + 4)
    ));
    assert!(!remove_search_history_item(&mut history, "nonexistent"));
}

#[test]
fn export_pin_actions_homefeed_labels_and_theme_helpers_work() {
    // Homefeed и заголовки
    assert_eq!(feed_mode_label(FeedType::Homefeed), "Главная");
    assert_eq!(toggle_feed_type(FeedType::Homefeed), FeedType::BoardPins);
    assert_eq!(
        feed_header_title(FeedType::Homefeed, None, Some("Any")),
        "Главная лента"
    );

    // Тема оформления
    assert_eq!(theme_preference_label(AppThemePreference::System), "Система");
    assert_eq!(theme_preference_label(AppThemePreference::Light), "Светлая");
    assert_eq!(theme_preference_label(AppThemePreference::Dark), "Тёмная");

    // Санитизация внешних ссылок и определение формата изображений
    assert_eq!(
        sanitize_external_http_url("  https://www.behance.net/gallery/123  ").as_deref(),
        Some("https://www.behance.net/gallery/123")
    );
    assert_eq!(sanitize_external_http_url("javascript:alert(1)"), None);
    assert_eq!(sanitize_external_http_url(""), None);
    assert_eq!(
        format_source_domain("https://www.archdaily.com/projects/1"),
        Some((
            "https://www.archdaily.com/projects/1".to_string(),
            "archdaily.com".to_string()
        ))
    );
    assert_eq!(
        image_format_from_bytes_and_path(b"\x89PNG\r\n\x1a\n123", std::path::Path::new("x.bin")),
        ImageFormat::Png
    );
    assert_eq!(
        image_format_from_bytes_and_path(b"\xFF\xD8\xFF\xE0", std::path::Path::new("x.bin")),
        ImageFormat::Jpeg
    );
    assert_eq!(
        image_format_from_bytes_and_path(b"RIFF1234WEBP", std::path::Path::new("x.bin")),
        ImageFormat::Webp
    );

    // Экспорт ленты в JSON и .txt
    let mut p1 = sample_pin("10");
    p1.orig_url = "https://i.pinimg.com/originals/10.jpg".into();
    let mut p2 = sample_pin("20");
    p2.orig_url = "https://i.pinimg.com/originals/10.jpg".into();
    let mut p3 = sample_pin("30");
    p3.orig_url = "".into();
    p3.preview_url = "https://i.pinimg.com/474x/30.jpg".into();

    let json_text = build_board_export_json(
        "Architecture / Minimal",
        FeedType::BoardPins,
        &[p1.clone(), p2.clone()],
    )
    .unwrap();
    let json_val: serde_json::Value = serde_json::from_str(&json_text).unwrap();
    assert_eq!(json_val["title"], "Architecture / Minimal");
    assert_eq!(json_val["mode"], "pins");
    assert_eq!(json_val["count"], 2);
    assert_eq!(json_val["pins"][0]["id"], "10");

    let urls_text = build_board_export_urls(&[p1, p2, p3]);
    assert_eq!(
        urls_text,
        "https://i.pinimg.com/originals/10.jpg\nhttps://i.pinimg.com/originals/10.jpg\nhttps://i.pinimg.com/474x/30.jpg\n"
    );

    assert_eq!(
        suggested_export_filename("Posters / 2026!", FeedExportFormat::Json),
        "Posters___2026.json"
    );
    assert_eq!(
        suggested_export_filename("   ", FeedExportFormat::UrlsTxt),
        "pinterest_export.txt"
    );
}

#[test]
fn repin_and_create_requests_include_optional_section_and_author_boards_delegate_works() {
    use gpin::api::PinterestClient;
    use gpin::api::mutations::CreatePinMethod;
    use gpin::models::BoardsSidebarTab;
    use gpin::state::SectionSelectItem;
    use std::borrow::Cow;

    let cache = AppCache::with_root(std::env::temp_dir().join("gpin_sec_req_test"));
    let client = PinterestClient::new(
        "tester".into(),
        "csrftoken=tok; _pinterest_sess=sess".into(),
        cache,
    )
    .unwrap();

    // Repin с поддоской добавляет options.section
    let repin_req = client
        .build_repin_request_with_section(
            "https://www.pinterest.com/resource/RepinResource/create/",
            "b123",
            Some("sec456"),
            "p789",
        )
        .unwrap();
    let repin_body = repin_req
        .body()
        .and_then(|b| b.as_bytes())
        .map(String::from_utf8_lossy)
        .unwrap_or(Cow::Borrowed(""));
    let repin_pairs: Vec<(String, String)> =
        reqwest::Url::parse(&format!("https://x.local/?{repin_body}"))
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
    let repin_data_str = repin_pairs
        .iter()
        .find(|(k, _)| k == "data")
        .map(|(_, v)| v.as_str())
        .unwrap();
    let repin_data: serde_json::Value = serde_json::from_str(repin_data_str).unwrap();
    assert_eq!(repin_data["options"]["board_id"], "b123");
    assert_eq!(repin_data["options"]["pin_id"], "p789");
    assert_eq!(repin_data["options"]["section"], "sec456");

    // Create pin без поддоски не добавляет section, а с поддоской — добавляет
    let create_no_sec = client
        .build_create_pin_request_with_section(
            "https://www.pinterest.com/resource/PinResource/create/",
            "b123",
            Some("   "),
            "https://example.com/a.jpg",
            "Title",
            "Desc",
            "",
            CreatePinMethod::Scraped,
        )
        .unwrap();
    let create_body_1 = String::from_utf8_lossy(create_no_sec.body().unwrap().as_bytes().unwrap());
    let create_pairs_1: Vec<(String, String)> =
        reqwest::Url::parse(&format!("https://x.local/?{create_body_1}"))
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
    let create_json_1: serde_json::Value = serde_json::from_str(
        &create_pairs_1
            .iter()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert!(create_json_1["options"].get("section").is_none());

    let create_with_sec = client
        .build_create_pin_request_with_section(
            "https://www.pinterest.com/resource/PinResource/create/",
            "b123",
            Some("sec999"),
            "https://example.com/a.jpg",
            "Title",
            "Desc",
            "",
            CreatePinMethod::Uploaded,
        )
        .unwrap();
    let create_body_2 =
        String::from_utf8_lossy(create_with_sec.body().unwrap().as_bytes().unwrap());
    let create_pairs_2: Vec<(String, String)> =
        reqwest::Url::parse(&format!("https://x.local/?{create_body_2}"))
            .unwrap()
            .query_pairs()
            .into_owned()
            .collect();
    let create_json_2: serde_json::Value = serde_json::from_str(
        &create_pairs_2
            .iter()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(create_json_2["options"]["section"], "sec999");

    // SectionSelectItem и BoardsListDelegate::ensure_followed_user + index_of_user
    let sec_item = SectionSelectItem::from_section(&BoardSection {
        id: "s1".into(),
        board_id: "b1".into(),
        title: "Posters".into(),
        pin_count: 14,
    });
    assert_eq!(sec_item.value(), "s1");
    assert_eq!(sec_item.title().as_ref(), "↳ Posters (14)");
    assert_eq!(SectionSelectItem::none_option().value(), "");

    let mut delegate = BoardsListDelegate::new(Vec::new());
    delegate.set_mode(BoardsSidebarTab::Following, "");
    delegate.ensure_followed_user(
        FollowedUser {
            id: "u1".into(),
            username: "artist_one".into(),
            full_name: "Artist One".into(),
            pin_count: 0,
            board_count: 0,
        },
        "",
    );
    assert!(delegate.index_of_user("ARTIST_ONE").is_some());
}
