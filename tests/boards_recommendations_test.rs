use gpin::api::boards::{
    build_board_recommendations_options, extract_bookmark, parse_board_recommendations_response,
};
use gpin::api::PinterestClient;
use gpin::cache::AppCache;
use serde_json::{json, Value};

#[test]
fn board_recommendations_options_match_py3_pinterest_format() {
    let opts_initial = build_board_recommendations_options("123456", 50, None);
    assert_eq!(opts_initial["isPrefetch"], json!(false));
    assert_eq!(opts_initial["type"], json!("board"));
    assert_eq!(opts_initial["id"], json!("123456"));
    assert_eq!(opts_initial["page_size"], json!(50));
    assert_eq!(opts_initial["bookmarks"], json!([null]));

    let opts_next = build_board_recommendations_options("123456", 25, Some("bm_next"));
    assert_eq!(opts_next["page_size"], json!(25));
    assert_eq!(opts_next["bookmarks"], json!(["bm_next"]));
}

#[test]
fn extract_bookmark_supports_resource_response_and_resource_options() {
    let from_resource_response = json!({
        "resource_response": {
            "bookmark": "cursor_1",
            "data": []
        }
    });
    assert_eq!(
        extract_bookmark(&from_resource_response),
        Some("cursor_1".to_string())
    );

    let from_resource_options = json!({
        "resource": {
            "options": {
                "bookmarks": ["cursor_2"]
            }
        },
        "resource_response": {
            "data": []
        }
    });
    assert_eq!(
        extract_bookmark(&from_resource_options),
        Some("cursor_2".to_string())
    );

    let end_marker = json!({
        "resource": {
            "options": {
                "bookmarks": ["-end-"]
            }
        },
        "resource_response": {
            "bookmark": "-end-"
        }
    });
    assert_eq!(extract_bookmark(&end_marker), None);
}

#[test]
fn board_recommendations_request_and_response_handle_reset_and_pagination() {
    let temp_root = std::env::temp_dir().join(format!(
        "gpin_board_recs_test_{}",
        std::process::id()
    ));
    let client = PinterestClient::new(
        "testuser".to_string(),
        "csrftoken=abc".to_string(),
        AppCache::with_root(&temp_root),
    )
    .unwrap();

    // reset_bookmark = true игнорирует старый bookmark и отправляет bookmarks: [null]
    let req1 = client
        .build_board_recommendations_request(
            "https://www.pinterest.com",
            "board_42",
            50,
            Some("stale_bm".to_string()),
            true,
        )
        .unwrap()
        .expect("request must be built when reset_bookmark=true");
    assert_eq!(req1.method(), reqwest::Method::GET);
    assert_eq!(
        req1.url().path(),
        "/resource/BoardContentRecommendationResource/get/"
    );

    let data1: Value = serde_json::from_str(
        &req1
            .url()
            .query_pairs()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(data1["options"]["id"], json!("board_42"));
    assert_eq!(data1["options"]["type"], json!("board"));
    assert_eq!(data1["options"]["isPrefetch"], json!(false));
    assert_eq!(data1["options"]["page_size"], json!(50));
    assert_eq!(data1["options"]["bookmarks"], json!([null]));
    assert_eq!(data1["context"], Value::Null);

    let body1 = json!({
        "resource": {
            "options": {
                "bookmarks": ["next_page_bm"]
            }
        },
        "resource_response": {
            "data": [{
                "id": "999",
                "title": "Rec Pin",
                "description": "Desc",
                "images": {
                    "474x": { "url": "https://i.pinimg.com/474x/999.jpg" },
                    "orig": { "url": "https://i.pinimg.com/originals/999.jpg" }
                },
                "pinner": { "full_name": "Alice" },
                "board": { "name": "Inspo" },
                "repin_count": 7
            }]
        }
    });
    let (pins1, bm1) =
        parse_board_recommendations_response(reqwest::StatusCode::OK, &body1.to_string()).unwrap();
    assert_eq!(pins1.len(), 1);
    assert_eq!(pins1[0].id, "999");
    assert_eq!(pins1[0].title, "Rec Pin");
    assert_eq!(bm1.as_deref(), Some("next_page_bm"));

    // Следующий вызов с reset_bookmark = false передаёт полученный bookmark
    let req2 = client
        .build_board_recommendations_request(
            "https://www.pinterest.com",
            "board_42",
            50,
            bm1,
            false,
        )
        .unwrap()
        .expect("request must be built for next page");
    let data2: Value = serde_json::from_str(
        &req2
            .url()
            .query_pairs()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(data2["options"]["bookmarks"], json!(["next_page_bm"]));

    let body2 = json!({
        "resource": {
            "options": {
                "bookmarks": ["-end-"]
            }
        },
        "resource_response": {
            "data": [{
                "id": "1000",
                "title": "Rec Pin 2",
                "images": {
                    "474x": { "url": "https://i.pinimg.com/474x/1000.jpg" }
                }
            }]
        }
    });
    let (pins2, bm2) =
        parse_board_recommendations_response(reqwest::StatusCode::OK, &body2.to_string()).unwrap();
    assert_eq!(pins2.len(), 1);
    assert_eq!(pins2[0].id, "1000");
    assert_eq!(bm2, None);

    // При bookmark == "-end-" и reset_bookmark == false запрос не создаётся
    let req3 = client
        .build_board_recommendations_request(
            "https://www.pinterest.com",
            "board_42",
            50,
            Some("-end-".to_string()),
            false,
        )
        .unwrap();
    assert!(req3.is_none());
}
