use gpin::api::boards::{
    parse_authenticated_user_response, parse_board_feed_response, parse_board_following_response,
    parse_board_sections_response, parse_boards_response, parse_homefeed_response,
    parse_search_pins_response, parse_user_following_response,
};
use gpin::api::mutations::{
    image_mime_for_path, parse_mutation_response, parse_upload_image_response, CREATE_PIN_ENDPOINT,
    DELETE_PIN_ENDPOINT, REPIN_ENDPOINT, UPLOAD_IMAGE_ENDPOINT,
};
use gpin::api::PinterestClient;
use gpin::cache::AppCache;
use gpin::models::{PinData, PinRecsSource};
use reqwest::StatusCode;
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

fn temp_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "gpin_api_e2e_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    (AppCache::with_root(&root), root)
}

fn sample_pin(id: &str, title: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "Alice".into(),
        author_username: None,
        board: "Inspo".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 2,
    }
}

fn pin_json(id: &str, title: &str) -> Value {
    json!({
        "id": id,
        "title": title,
        "images": {
            "474x": { "url": format!("https://i.pinimg.com/474x/{id}.jpg") },
            "orig": { "url": format!("https://i.pinimg.com/originals/{id}.jpg") }
        },
        "pinner": { "full_name": "Alice" },
        "board": { "name": "Board" },
        "repin_count": 3
    })
}

#[test]
fn boards_feed_recommendations_and_search_execute_full_request_pipeline() {
    let (cache, root) = temp_cache("boards_and_feeds");
    let client = PinterestClient::new(
        "alice".into(),
        "csrftoken=csrf123; _pinterest_sess=abc".into(),
        cache,
    )
    .unwrap();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let called_paths = Arc::new(Mutex::new(Vec::<String>::new()));

        let boards = client
            .fetch_boards_with("https://mock.pinterest.local", "alice", {
                let paths = Arc::clone(&called_paths);
                move |req| async move {
                    assert_eq!(req.method(), reqwest::Method::GET);
                    assert_eq!(req.url().path(), "/resource/BoardsResource/get/");
                    let source_url = req
                        .url()
                        .query_pairs()
                        .find(|(k, _)| k == "source_url")
                        .unwrap()
                        .1;
                    assert_eq!(source_url, "/alice/");
                    paths.lock().unwrap().push(req.url().path().to_string());
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "data": [
                                    {
                                        "id": "b1",
                                        "name": "Design",
                                        "pin_count": 12,
                                        "section_count": 3,
                                        "owner": { "username": "alice" }
                                    },
                                    { "id": "b2" }
                                ]
                            }
                        })
                        .to_string(),
                    ))
                }
            })
            .await
            .unwrap();

        assert_eq!(boards.len(), 2);
        assert_eq!(
            (
                boards[0].id.as_str(),
                boards[0].name.as_str(),
                boards[0].pin_count,
                boards[0].section_count,
                boards[0].owner_username.as_deref()
            ),
            ("b1", "Design", 12, 3, Some("alice"))
        );
        assert_eq!(
            (
                boards[1].id.as_str(),
                boards[1].name.as_str(),
                boards[1].pin_count,
                boards[1].section_count,
                boards[1].owner_username.as_deref()
            ),
            ("b2", "Без названия", 0, 0, Some("alice"))
        );

        let (feed_pins, feed_bm) = client
            .fetch_board_feed_with(
                "https://mock.pinterest.local",
                "b1",
                "Design",
                None,
                move |req| async move {
                    assert_eq!(req.url().path(), "/resource/BoardFeedResource/get/");
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "bookmark": "feed_bm_2",
                                "data": [pin_json("p1", "Poster")]
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap();
        assert_eq!(feed_pins.len(), 1);
        assert_eq!(feed_pins[0].id, "p1");
        assert_eq!(feed_bm.as_deref(), Some("feed_bm_2"));

        // При "-end-" запрос не доходит до executor
        let (end_pins, end_bm) = client
            .fetch_board_feed_with(
                "https://mock.pinterest.local",
                "b1",
                "Design",
                Some("-end-".into()),
                |_req| async move { panic!("executor must not run for -end- bookmark") },
            )
            .await
            .unwrap();
        assert!(end_pins.is_empty());
        assert_eq!(end_bm, None);

        let (recs, recs_bm) = client
            .board_recommendations_with(
                "https://mock.pinterest.local",
                "b1",
                50,
                Some("stale".into()),
                true,
                move |req| async move {
                    assert_eq!(
                        req.url().path(),
                        "/resource/BoardContentRecommendationResource/get/"
                    );
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource": { "options": { "bookmarks": ["rec_bm_2"] } },
                            "resource_response": {
                                "data": [pin_json("r1", "Rec")]
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap();
        assert_eq!(recs.len(), 1);
        assert_eq!(recs[0].id, "r1");
        assert_eq!(recs_bm.as_deref(), Some("rec_bm_2"));

        let (search_pins, search_bm) = client
            .search_pins_with(
                "https://mock.pinterest.local",
                "nordic art",
                None,
                move |req| async move {
                    assert_eq!(req.url().path(), "/resource/BaseSearchResource/get/");
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "bookmark": "-end-",
                                "data": { "results": [pin_json("s1", "Search Hit")] }
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap();
        assert_eq!(search_pins.len(), 1);
        assert_eq!(search_pins[0].id, "s1");
        assert_eq!(search_bm, None);
    });

    assert!(parse_boards_response(StatusCode::UNAUTHORIZED, "{}", None).is_err());
    assert!(parse_boards_response(StatusCode::OK, "<html>not json</html>", None).is_err());
    assert!(parse_boards_response(StatusCode::OK, r#"{"resource_response":{}}"#, None).is_err());
    assert!(parse_board_feed_response(StatusCode::BAD_GATEWAY, "{}", "B").is_err());
    assert!(parse_board_feed_response(StatusCode::OK, "bad json", "B").is_err());
    assert!(parse_search_pins_response(StatusCode::TOO_MANY_REQUESTS, "{}").is_err());
    assert!(parse_search_pins_response(StatusCode::OK, "bad json").is_err());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn following_user_boards_and_board_sections_execute_full_pipeline() {
    let (cache, root) = temp_cache("following_and_sections");
    let client = PinterestClient::new(
        "alice".into(),
        "csrftoken=csrf123; _pinterest_sess=abc".into(),
        cache,
    )
    .unwrap();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let user_pages = Arc::new(Mutex::new(0usize));
        let (users, followed_boards) = client
            .fetch_following_with("https://mock.pinterest.local", "alice", {
                let pages = Arc::clone(&user_pages);
                move |req| {
                    let pages = Arc::clone(&pages);
                    async move {
                        match req.url().path() {
                            "/resource/UserFollowingResource/get/" => {
                                let mut guard = pages.lock().unwrap();
                                *guard += 1;
                                if *guard == 1 {
                                    Ok((
                                        StatusCode::OK,
                                        json!({
                                            "resource_response": {
                                                "bookmark": "uf_page_2",
                                                "data": [
                                                    {
                                                        "type": "user",
                                                        "id": "u1",
                                                        "username": "studio_a",
                                                        "full_name": "Studio A",
                                                        "pin_count": 300,
                                                        "board_count": 5
                                                    },
                                                    {
                                                        "type": "board",
                                                        "id": "fb_dup",
                                                        "name": "Duplicate Board",
                                                        "pin_count": 10,
                                                        "section_count": 1,
                                                        "owner": { "username": "creator_b" }
                                                    }
                                                ]
                                            }
                                        })
                                        .to_string(),
                                    ))
                                } else {
                                    Ok((
                                        StatusCode::OK,
                                        json!({
                                            "resource_response": {
                                                "bookmark": "-end-",
                                                "data": [
                                                    {
                                                        "type": "user",
                                                        "id": "u2",
                                                        "username": "studio_b",
                                                        "full_name": ""
                                                    }
                                                ]
                                            }
                                        })
                                        .to_string(),
                                    ))
                                }
                            }
                            "/resource/BoardFollowingResource/get/" => Ok((
                                StatusCode::OK,
                                json!({
                                    "resource_response": {
                                        "bookmark": "-end-",
                                        "data": [
                                            {
                                                "id": "fb_dup",
                                                "name": "Duplicate Board",
                                                "pin_count": 10,
                                                "section_count": 1,
                                                "owner": { "username": "creator_b" }
                                            },
                                            {
                                                "id": "fb_2",
                                                "name": "Poster Archive",
                                                "pin_count": 42,
                                                "section_count": 2,
                                                "owner": { "username": "archivist" }
                                            }
                                        ]
                                    }
                                })
                                .to_string(),
                            )),
                            _ => Ok((StatusCode::NOT_FOUND, "missing".into())),
                        }
                    }
                }
            })
            .await
            .unwrap();

        assert_eq!(users.len(), 2);
        assert_eq!(users[0].username, "studio_a");
        assert_eq!(users[0].full_name, "Studio A");
        assert_eq!(users[0].board_count, 5);
        assert_eq!(users[1].username, "studio_b");
        assert_eq!(users[1].full_name, "studio_b");

        assert_eq!(followed_boards.len(), 2);
        assert_eq!(followed_boards[0].id, "fb_dup");
        assert_eq!(followed_boards[1].id, "fb_2");
        assert_eq!(followed_boards[1].section_count, 2);
        assert_eq!(
            followed_boards[1].owner_username.as_deref(),
            Some("archivist")
        );

        // Загрузка досок выбранного автора
        let author_boards = client
            .fetch_boards_with("https://mock.pinterest.local", "studio_a", |req| async move {
                assert_eq!(req.url().path(), "/resource/BoardsResource/get/");
                let source_url = req
                    .url()
                    .query_pairs()
                    .find(|(k, _)| k == "source_url")
                    .unwrap()
                    .1;
                assert_eq!(source_url, "/studio_a/");
                Ok((
                    StatusCode::OK,
                    json!({
                        "resource_response": {
                            "data": [{ "id": "ab1", "name": "Light", "pin_count": 9, "section_count": 1 }]
                        }
                    })
                    .to_string(),
                ))
            })
            .await
            .unwrap();
        assert_eq!(author_boards.len(), 1);
        assert_eq!(author_boards[0].owner_username.as_deref(), Some("studio_a"));
        assert_eq!(author_boards[0].section_count, 1);

        // Загрузка поддосок доски и пинов поддоски
        let sections = client
            .fetch_board_sections_with(
                "https://mock.pinterest.local",
                "ab1",
                |req| async move {
                    assert_eq!(req.url().path(), "/resource/BoardSectionsResource/get/");
                    let data = req
                        .url()
                        .query_pairs()
                        .find(|(k, _)| k == "data")
                        .unwrap()
                        .1;
                    assert!(data.contains("ab1"));
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "bookmark": "-end-",
                                "data": [
                                    { "id": "sec1", "title": "Desk Lamps", "pin_count": 4 },
                                    { "id": "sec2", "name": "Floor Lamps", "pin_count": 5 }
                                ]
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap();
        assert_eq!(sections.len(), 2);
        assert_eq!(sections[0].title, "Desk Lamps");
        assert_eq!(sections[0].board_id, "ab1");
        assert_eq!(sections[1].title, "Floor Lamps");

        let (sec_pins, sec_bm) = client
            .fetch_board_section_pins_with(
                "https://mock.pinterest.local",
                "sec1",
                "Desk Lamps",
                None,
                |req| async move {
                    assert_eq!(req.url().path(), "/resource/BoardSectionPinsResource/get/");
                    Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "bookmark": "sec_bm_2",
                                "data": [pin_json("sp1", "Brass Lamp")]
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap();
        assert_eq!(sec_pins.len(), 1);
        assert_eq!(sec_pins[0].id, "sp1");
        assert_eq!(sec_bm.as_deref(), Some("sec_bm_2"));

        let (sec_end_pins, sec_end_bm) = client
            .fetch_board_section_pins_with(
                "https://mock.pinterest.local",
                "sec1",
                "Desk Lamps",
                Some("-end-".into()),
                |_req| async move { panic!("executor must not run for -end- bookmark") },
            )
            .await
            .unwrap();
        assert!(sec_end_pins.is_empty());
        assert_eq!(sec_end_bm, None);

        // Если один из endpoints подписок падает, второй всё ещё отдаёт данные
        let (partial_users, partial_boards) = client
            .fetch_following_with("https://mock.pinterest.local", "alice", |req| async move {
                match req.url().path() {
                    "/resource/UserFollowingResource/get/" => {
                        Ok((StatusCode::BAD_GATEWAY, "{}".into()))
                    }
                    _ => Ok((
                        StatusCode::OK,
                        json!({
                            "resource_response": {
                                "bookmark": "-end-",
                                "data": [{ "id": "fb_only", "name": "Only Board", "pin_count": 3 }]
                            }
                        })
                        .to_string(),
                    )),
                }
            })
            .await
            .unwrap();
        assert!(partial_users.is_empty());
        assert_eq!(partial_boards.len(), 1);

        // Если оба endpoints подписок падают — возвращается ошибка
        let both_err = client
            .fetch_following_with("https://mock.pinterest.local", "alice", |_req| async move {
                Ok((StatusCode::UNAUTHORIZED, "{}".into()))
            })
            .await
            .unwrap_err();
        assert!(both_err.to_string().contains("401"));
    });

    assert!(parse_user_following_response(StatusCode::UNAUTHORIZED, "{}").is_err());
    assert!(parse_board_following_response(StatusCode::INTERNAL_SERVER_ERROR, "{}").is_err());
    assert!(parse_board_sections_response(StatusCode::OK, "bad json", "ab1").is_err());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn pin_recommendations_fallback_cascade_and_pagination_work_end_to_end() {
    let (cache, root) = temp_cache("pin_recs_cascade");
    let client = PinterestClient::new("alice".into(), "csrftoken=1".into(), cache).unwrap();

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let pin = sample_pin("100", "Nordic Minimalism");

        // 1. RelatedPinFeed успешен -> не делает лишних fallback-запросов
        let primary_calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let (pins, bm, src) = client
            .pin_recommendations_initial_with("https://mock.pinterest.local", &pin, 25, {
                let calls = Arc::clone(&primary_calls);
                move |req| {
                    let calls = Arc::clone(&calls);
                    async move {
                        calls.lock().unwrap().push(req.url().path().to_string());
                        if req.url().path() == "/resource/RelatedPinFeedResource/get/" {
                            Ok((
                                StatusCode::OK,
                                json!({
                                    "resource_response": {
                                        "bookmark": "p_bm",
                                        "data": [pin_json("201", "Primary Hit")]
                                    }
                                })
                                .to_string(),
                            ))
                        } else {
                            Ok((StatusCode::INTERNAL_SERVER_ERROR, "unexpected".into()))
                        }
                    }
                }
            })
            .await
            .unwrap();
        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].id, "201");
        assert_eq!(bm.as_deref(), Some("p_bm"));
        assert_eq!(src, PinRecsSource::RelatedPinFeed);
        assert_eq!(
            primary_calls.lock().unwrap().as_slice(),
            &["/resource/RelatedPinFeedResource/get/"]
        );

        // 2. RelatedPinFeed пуст -> fallback в RelatedModules
        let (m_pins, m_bm, m_src) = client
            .pin_recommendations_initial_with("https://mock.pinterest.local", &pin, 25, |req| {
                async move {
                    if req.url().path() == "/resource/RelatedPinFeedResource/get/" {
                        Ok((
                            StatusCode::OK,
                            json!({ "resource_response": { "data": [] } }).to_string(),
                        ))
                    } else if req.url().path() == "/resource/RelatedModulesResource/get/" {
                        Ok((
                            StatusCode::OK,
                            json!({
                                "resource_response": {
                                    "bookmark": "mod_bm",
                                    "data": [{ "items": [pin_json("301", "Module Hit")] }]
                                }
                            })
                            .to_string(),
                        ))
                    } else {
                        Ok((StatusCode::INTERNAL_SERVER_ERROR, "unexpected".into()))
                    }
                }
            })
            .await
            .unwrap();
        assert_eq!(m_pins.len(), 1);
        assert_eq!(m_pins[0].id, "301");
        assert_eq!(m_bm.as_deref(), Some("mod_bm"));
        assert_eq!(m_src, PinRecsSource::RelatedModules);

        // 3. RelatedPinFeed падает, RelatedModules пуст -> fallback в BaseSearchResource,
        // исходный пин фильтруется, а пагинация продолжает использовать SearchFallback
        let search_exec = |req: reqwest::Request| async move {
            match req.url().path() {
                "/resource/RelatedPinFeedResource/get/" => {
                    Ok((StatusCode::INTERNAL_SERVER_ERROR, r#"{"err":1}"#.into()))
                }
                "/resource/RelatedModulesResource/get/" => Ok((
                    StatusCode::OK,
                    json!({ "resource_response": { "data": [] } }).to_string(),
                )),
                "/resource/BaseSearchResource/get/" => Ok((
                    StatusCode::OK,
                    json!({
                        "resource_response": {
                            "bookmark": "s_page_2",
                            "data": {
                                "results": [
                                    pin_json("100", "Self Pin Should Be Filtered"),
                                    pin_json("401", "Search Match")
                                ]
                            }
                        }
                    })
                    .to_string(),
                )),
                _ => Ok((StatusCode::NOT_FOUND, "missing".into())),
            }
        };

        let (s_pins, s_bm, s_src) = client
            .pin_recommendations_initial_with(
                "https://mock.pinterest.local",
                &pin,
                25,
                search_exec,
            )
            .await
            .unwrap();
        assert_eq!(s_pins.len(), 1);
        assert_eq!(s_pins[0].id, "401");
        assert_eq!(s_bm.as_deref(), Some("s_page_2"));
        assert_eq!(
            s_src,
            PinRecsSource::SearchFallback("Nordic Minimalism".into())
        );

        let (page2_pins, page2_bm) = client
            .pin_recommendations_page_with(
                "https://mock.pinterest.local",
                &pin.id,
                &s_src,
                25,
                s_bm,
                search_exec,
            )
            .await
            .unwrap();
        assert_eq!(page2_pins.len(), 1);
        assert_eq!(page2_pins[0].id, "401");
        assert_eq!(page2_bm.as_deref(), Some("s_page_2"));

        // 4. Все источники падают и нет осмысленного текста для поиска -> возвращается ошибка
        let mut bare_pin = sample_pin("999", "Пин 999");
        bare_pin.board = "Рекомендации".into();
        let err = client
            .pin_recommendations_initial_with(
                "https://mock.pinterest.local",
                &bare_pin,
                25,
                |_| async move { Ok((StatusCode::BAD_GATEWAY, r#"{"err":"down"}"#.into())) },
            )
            .await
            .unwrap_err();
        assert!(err.to_string().contains("502"));
    });

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn mutations_build_expected_requests_and_handle_status_codes() {
    let (cache, root) = temp_cache("mutations");
    let client = PinterestClient::new(
        "alice".into(),
        "csrftoken=\"tok99\"; _pinterest_sess=sess99".into(),
        cache,
    )
    .unwrap();

    assert_eq!(
        REPIN_ENDPOINT,
        "https://www.pinterest.com/resource/RepinResource/create/"
    );
    assert_eq!(
        CREATE_PIN_ENDPOINT,
        "https://www.pinterest.com/resource/PinResource/create/"
    );
    assert_eq!(
        DELETE_PIN_ENDPOINT,
        "https://www.pinterest.com/resource/PinResource/delete/"
    );

    assert!(client
        .build_delete_pin_request(DELETE_PIN_ENDPOINT, "   ", Some("board_7"))
        .is_err());

    let api_headers = PinterestClient::build_api_headers("csrftoken=\"tok99\"; _sess=1").unwrap();
    assert_eq!(api_headers["origin"], "https://www.pinterest.com");
    assert_eq!(api_headers["referer"], "https://www.pinterest.com/");
    assert_eq!(api_headers["x-csrftoken"], "tok99");

    let real_repin_req = client
        .build_repin_request(REPIN_ENDPOINT, "board_7", "pin_55")
        .unwrap();
    assert_eq!(real_repin_req.method(), reqwest::Method::POST);
    assert_eq!(
        real_repin_req.url().as_str(),
        "https://www.pinterest.com/resource/RepinResource/create/"
    );
    assert!(client
        .build_repin_request(REPIN_ENDPOINT, "   ", "pin_55")
        .is_err());
    assert!(client
        .build_repin_request(REPIN_ENDPOINT, "board_7", "")
        .is_err());

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        client
            .repin_with(
                "https://mock.pinterest.local/resource/RepinResource/create/",
                "board_7",
                "pin_55",
                |req| async move {
                    assert_eq!(req.method(), reqwest::Method::POST);
                    assert_eq!(req.url().path(), "/resource/RepinResource/create/");
                    let body =
                        std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
                    assert!(body.contains("source_url=%2Fpin%2Fpin_55%2F"));
                    assert!(body.contains("board_7"));
                    assert!(body.contains("pin_55"));
                    Ok((
                        StatusCode::OK,
                        json!({ "resource_response": { "data": { "id": "pin_55" } } }).to_string(),
                    ))
                },
            )
            .await
            .unwrap();

        // HTML redirect page c HTTP 200 не должен считаться успешным репином
        let html_err = client
            .repin_with(
                REPIN_ENDPOINT,
                "board_7",
                "pin_55",
                |_| async move { Ok((StatusCode::OK, "<!DOCTYPE html><html></html>".into())) },
            )
            .await
            .unwrap_err();
        assert!(html_err.to_string().contains("не-JSON"));

        // Ошибка в resource_response.error при HTTP 200 тоже должна возвращать Err
        let api_err = client
            .repin_with(REPIN_ENDPOINT, "board_7", "pin_55", |_| async move {
                Ok((
                    StatusCode::OK,
                    json!({
                        "resource_response": {
                            "error": { "message": "CSRF verification failed" }
                        }
                    })
                    .to_string(),
                ))
            })
            .await
            .unwrap_err();
        assert!(api_err.to_string().contains("CSRF verification failed"));

        let repin_err = client
            .repin_with(REPIN_ENDPOINT, "board_7", "pin_55", |_| async move {
                Ok((
                    StatusCode::FORBIDDEN,
                    json!({
                        "resource_response": {
                            "error": { "message": "Authorization failed" }
                        }
                    })
                    .to_string(),
                ))
            })
            .await
            .unwrap_err();
        assert!(repin_err.to_string().contains("403"));
        assert!(repin_err.to_string().contains("Authorization failed"));

        client
            .create_pin_from_url_with(
                CREATE_PIN_ENDPOINT,
                "board_7",
                "https://example.com/pic.jpg",
                "My Pin",
                "Desc",
                "https://example.com",
                |req| async move {
                    assert_eq!(req.method(), reqwest::Method::POST);
                    assert_eq!(req.url().path(), "/resource/PinResource/create/");
                    let body =
                        std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
                    assert!(body.contains("scraped"));
                    assert!(body.contains("My+Pin"));
                    assert!(body.contains("board_7"));
                    Ok((
                        StatusCode::OK,
                        json!({ "resource_response": { "data": { "id": "new_1" } } }).to_string(),
                    ))
                },
            )
            .await
            .unwrap();

        let create_err = client
            .create_pin_from_url_with(
                CREATE_PIN_ENDPOINT,
                "board_7",
                "https://example.com/pic.jpg",
                "My Pin",
                "Desc",
                "https://example.com",
                |_| async move { Ok((StatusCode::INTERNAL_SERVER_ERROR, "{}".into())) },
            )
            .await
            .unwrap_err();
        assert!(create_err.to_string().contains("500"));

        client
            .delete_pin_with(
                DELETE_PIN_ENDPOINT,
                "pin_55",
                Some("board_7"),
                |req| async move {
                    assert_eq!(req.method(), reqwest::Method::POST);
                    assert_eq!(req.url().path(), "/resource/PinResource/delete/");
                    let body =
                        std::str::from_utf8(req.body().unwrap().as_bytes().unwrap()).unwrap();
                    assert!(body.contains("source_url=%2Fpin%2Fpin_55%2F"));
                    assert!(body.contains("pin_55"));
                    assert!(body.contains("board_7"));
                    Ok((
                        StatusCode::OK,
                        json!({ "resource_response": { "status": "success" } }).to_string(),
                    ))
                },
            )
            .await
            .unwrap();

        let delete_err = client
            .delete_pin_with(
                DELETE_PIN_ENDPOINT,
                "pin_55",
                Some("board_7"),
                |_| async move {
                    Ok((
                        StatusCode::FORBIDDEN,
                        json!({
                            "resource_response": {
                                "error": { "message": "Pin delete denied" }
                            }
                        })
                        .to_string(),
                    ))
                },
            )
            .await
            .unwrap_err();
        assert!(delete_err.to_string().contains("403"));
        assert!(delete_err.to_string().contains("Pin delete denied"));
    });

    assert!(parse_mutation_response(StatusCode::OK, "", "репина").is_err());
    assert!(parse_mutation_response(
        StatusCode::OK,
        r#"{"resource_response":{"status":"failure"}}"#,
        "репина"
    )
    .is_err());

    // Локальная загрузка изображения и создание пина с method="uploaded"
    assert_eq!(UPLOAD_IMAGE_ENDPOINT, "https://www.pinterest.com/upload-image/");
    assert_eq!(image_mime_for_path(&root.join("a.JPG")).unwrap(), "image/jpeg");
    assert_eq!(image_mime_for_path(&root.join("a.png")).unwrap(), "image/png");
    assert_eq!(image_mime_for_path(&root.join("a.webp")).unwrap(), "image/webp");
    assert_eq!(image_mime_for_path(&root.join("a.gif")).unwrap(), "image/gif");
    assert!(image_mime_for_path(&root.join("a.svg")).is_err());

    assert_eq!(
        parse_upload_image_response(
            StatusCode::OK,
            r#"{"success":true,"image_url":"https://i.pinimg.com/uploaded/abc.jpg"}"#
        )
        .unwrap(),
        "https://i.pinimg.com/uploaded/abc.jpg"
    );
    assert!(parse_upload_image_response(
        StatusCode::UNAUTHORIZED,
        r#"{"error":"Authentication failed"}"#
    )
    .is_err());
    assert!(parse_upload_image_response(StatusCode::OK, r#"{"success":false}"#).is_err());

    std::fs::create_dir_all(&root).unwrap();
    let local_img = root.join("upload_sample.png");
    std::fs::write(&local_img, b"\x89PNG\r\n\x1a\nfake_png_payload").unwrap();

    rt.block_on(async {
        let mut step = 0usize;
        client
            .create_pin_from_local_file_with(
                UPLOAD_IMAGE_ENDPOINT,
                CREATE_PIN_ENDPOINT,
                "board_7",
                &local_img,
                "Local Title",
                "Local Desc",
                "",
                move |req| {
                    step += 1;
                    let current = step;
                    async move {
                        if current == 1 {
                            assert_eq!(req.method(), reqwest::Method::POST);
                            assert_eq!(req.url().path(), "/upload-image/");
                            assert_eq!(req.headers()["x-upload-source"], "partner_uploader");
                            let ct = req.headers()[reqwest::header::CONTENT_TYPE]
                                .to_str()
                                .unwrap();
                            assert!(ct.starts_with("multipart/form-data"));
                            Ok((
                                StatusCode::OK,
                                json!({
                                    "success": true,
                                    "image_url": "https://i.pinimg.com/uploaded/xyz.png"
                                })
                                .to_string(),
                            ))
                        } else {
                            assert_eq!(req.url().path(), "/resource/PinResource/create/");
                            let body =
                                std::str::from_utf8(req.body().unwrap().as_bytes().unwrap())
                                    .unwrap();
                            assert!(body.contains("uploaded"));
                            assert!(body.contains("https%3A%2F%2Fi.pinimg.com%2Fuploaded%2Fxyz.png"));
                            assert!(body.contains("Local+Title"));
                            Ok((
                                StatusCode::OK,
                                json!({ "resource_response": { "data": { "id": "local_pin_1" } } })
                                    .to_string(),
                            ))
                        }
                    }
                },
            )
            .await
            .unwrap();
    });

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn session_verification_and_username_autodetect_work_end_to_end() {
    let (cache, root) = temp_cache("session_verify");
    let client = PinterestClient::new(
        String::new(),
        "csrftoken=csrf123; _pinterest_sess=sess123".into(),
        cache.clone(),
    )
    .unwrap();

    // build_api_headers должен отвергать CRLF/null инъекции и корректно ставить X-CSRFToken
    assert!(PinterestClient::build_api_headers("csrftoken=1\r\nX-Test: 2").is_err());
    assert!(PinterestClient::build_api_headers("   ").is_err());

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let called_paths = Arc::new(Mutex::new(Vec::<String>::new()));

        let (verified_user, boards) = client
            .verify_session_and_boards_with("https://mock.pinterest.local", None, {
                let paths = Arc::clone(&called_paths);
                move |req| {
                    let paths = Arc::clone(&paths);
                    async move {
                        let path = req.url().path().to_string();
                        paths.lock().unwrap().push(path.clone());
                        match path.as_str() {
                            "/resource/UserSettingsResource/get/" => Ok((
                                StatusCode::OK,
                                json!({
                                    "resource_response": {
                                        "data": { "username": "auto_alice" }
                                    }
                                })
                                .to_string(),
                            )),
                            "/resource/BoardsResource/get/" => {
                                let source_url = req
                                    .url()
                                    .query_pairs()
                                    .find(|(k, _)| k == "source_url")
                                    .unwrap()
                                    .1;
                                assert_eq!(source_url, "/auto_alice/");
                                Ok((
                                    StatusCode::OK,
                                    json!({
                                        "resource_response": {
                                            "data": [
                                                { "id": "b1", "name": "Refs", "pin_count": 7 }
                                            ]
                                        }
                                    })
                                    .to_string(),
                                ))
                            }
                            _ => Ok((StatusCode::NOT_FOUND, "missing".into())),
                        }
                    }
                }
            })
            .await
            .unwrap();

        assert_eq!(verified_user, "auto_alice");
        assert_eq!(boards.len(), 1);
        assert_eq!(boards[0].id, "b1");
        assert_eq!(
            called_paths.lock().unwrap().as_slice(),
            &[
                "/resource/UserSettingsResource/get/",
                "/resource/BoardsResource/get/"
            ]
        );

        // При невалидной сессии (401) проверка падает до загрузки досок и ничего не сохраняет
        let failed_calls = Arc::new(Mutex::new(Vec::<String>::new()));
        let err = client
            .verify_session_and_boards_with("https://mock.pinterest.local", Some("alice"), {
                let calls = Arc::clone(&failed_calls);
                move |req| {
                    let calls = Arc::clone(&calls);
                    async move {
                        calls.lock().unwrap().push(req.url().path().to_string());
                        Ok((StatusCode::UNAUTHORIZED, "{}".into()))
                    }
                }
            })
            .await
            .unwrap_err();
        assert!(err.to_string().contains("401"));
        assert_eq!(
            failed_calls.lock().unwrap().as_slice(),
            &["/resource/UserSettingsResource/get/"]
        );
        assert_eq!(cache.load_session(), None);
    });

    // Варианты ответа UserSettingsResource и отказы
    assert_eq!(
        parse_authenticated_user_response(
            StatusCode::OK,
            r#"{"client_context":{"user":{"username":"@ctx_bob"}}}"#
        )
        .unwrap(),
        "ctx_bob"
    );
    assert!(parse_authenticated_user_response(
        StatusCode::OK,
        "<!DOCTYPE html><html>login</html>"
    )
    .is_err());
    assert!(parse_authenticated_user_response(
        StatusCode::OK,
        r#"{"client_context":{"user":{"is_anonymous":true,"username":"anon"}}}"#
    )
    .is_err());
    assert!(parse_authenticated_user_response(
        StatusCode::OK,
        r#"{"resource_response":{"error":{"message":"Not authenticated"}}}"#
    )
    .is_err());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn homefeed_request_and_response_handle_bookmarks_and_skip_end() {
    let (cache, root) = temp_cache("homefeed_e2e");
    let client = PinterestClient::new(
        "alice".into(),
        "csrftoken=csrf123; _pinterest_sess=abc".into(),
        cache,
    )
    .unwrap();

    assert!(
        client
            .build_homefeed_request("https://mock.pinterest.local", Some("-end-"))
            .unwrap()
            .is_none()
    );

    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();

    rt.block_on(async {
        let (pins, next_bm) = client
            .fetch_homefeed_with("https://mock.pinterest.local", Some("bm_1".to_string()), |req| async move {
                assert_eq!(req.method(), reqwest::Method::GET);
                assert_eq!(req.url().path(), "/resource/UserHomefeedResource/get/");
                let data_param = req
                    .url()
                    .query_pairs()
                    .find(|(k, _)| k == "data")
                    .unwrap()
                    .1;
                let data_json: Value = serde_json::from_str(&data_param).unwrap();
                assert_eq!(data_json["options"]["bookmarks"][0], "bm_1");
                assert_eq!(data_json["options"]["page_size"], 25);

                Ok((
                    StatusCode::OK,
                    json!({
                        "resource_response": {
                            "bookmark": "bm_2",
                            "data": [
                                pin_json("hf1", "Home Pin 1"),
                                { "type": "story", "id": "ignored_without_images" }
                            ]
                        }
                    })
                    .to_string(),
                ))
            })
            .await
            .unwrap();

        assert_eq!(pins.len(), 1);
        assert_eq!(pins[0].id, "hf1");
        assert_eq!(next_bm.as_deref(), Some("bm_2"));
    });

    let parsed = parse_homefeed_response(
        StatusCode::OK,
        &json!({
            "resource_response": {
                "bookmark": "-end-",
                "data": [pin_json("hf2", "Home Pin 2")]
            }
        })
        .to_string(),
    )
    .unwrap();
    assert_eq!(parsed.0.len(), 1);
    assert_eq!(parsed.1, None);

    let _ = std::fs::remove_dir_all(root);
}
