use gpin::api::boards::{
    build_pin_recommendations_fallback_query, build_related_modules_options,
    build_related_pin_feed_options, parse_related_pins_response,
};
use gpin::api::parser::parse_pin_object;
use gpin::api::PinterestClient;
use gpin::cache::AppCache;
use gpin::models::PinData;
use serde_json::{json, Value};

fn sample_pin(id: &str, title: &str, description: &str, board: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: description.into(),
        author: "Alice".into(),
        author_username: None,
        board: board.into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        orig_size: None,
        repin_count: 3,
    }
}

#[test]
fn related_pin_feed_and_modules_options_handle_bookmarks() {
    let feed_initial = build_related_pin_feed_options("777", 25, None);
    assert_eq!(feed_initial["pin"], json!("777"));
    assert_eq!(feed_initial["add_vase"], json!(true));
    assert_eq!(feed_initial["field_set_key"], json!("react_grid_pin"));
    assert_eq!(feed_initial["page_size"], json!(25));
    assert!(feed_initial.get("bookmarks").is_none());

    let feed_next = build_related_pin_feed_options("777", 25, Some("bm_cursor"));
    assert_eq!(feed_next["bookmarks"], json!(["bm_cursor"]));

    let mod_initial = build_related_modules_options("777", 25, None);
    assert_eq!(mod_initial["pin_id"], json!("777"));
    assert_eq!(mod_initial["field_set_key"], json!("grid_item"));
    assert_eq!(mod_initial["page_size"], json!(25));
    assert!(mod_initial.get("bookmarks").is_none());

    let mod_end = build_related_modules_options("777", 25, Some("-end-"));
    assert!(mod_end.get("bookmarks").is_none());
}

#[test]
fn related_pin_requests_use_pin_source_url_and_resource_paths() {
    let temp_root = std::env::temp_dir().join(format!(
        "gpin_pin_recs_test_{}",
        std::process::id()
    ));
    let client = PinterestClient::new(
        "testuser".to_string(),
        "csrftoken=abc".to_string(),
        AppCache::with_root(&temp_root),
    )
    .unwrap();

    let req_feed = client
        .build_related_pin_feed_request("https://www.pinterest.com", "555111", 25, None)
        .unwrap()
        .expect("related pin feed request must be built");
    assert_eq!(req_feed.url().path(), "/resource/RelatedPinFeedResource/get/");
    let source_url = req_feed
        .url()
        .query_pairs()
        .find(|(k, _)| k == "source_url")
        .unwrap()
        .1;
    assert_eq!(source_url, "/pin/555111/");

    let req_modules = client
        .build_related_modules_request("https://www.pinterest.com", "555111", 25, Some("cur_2"))
        .unwrap()
        .expect("related modules request must be built");
    assert_eq!(
        req_modules.url().path(),
        "/resource/RelatedModulesResource/get/"
    );
    let data_mod: Value = serde_json::from_str(
        &req_modules
            .url()
            .query_pairs()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert_eq!(data_mod["options"]["pin_id"], json!("555111"));
    assert_eq!(data_mod["options"]["bookmarks"], json!(["cur_2"]));

    assert!(client
        .build_related_pin_feed_request("https://www.pinterest.com", "555111", 25, Some("-end-"))
        .unwrap()
        .is_none());
}

#[test]
fn parse_related_pins_supports_direct_and_module_payloads_and_dedupes() {
    let direct_body = json!({
        "resource_response": {
            "bookmark": "bm_page_2",
            "data": [
                {
                    "id": "100",
                    "title": "Source Pin",
                    "images": { "474x": { "url": "https://i.pinimg.com/474x/100.jpg" } }
                },
                {
                    "id": "101",
                    "grid_title": "Similar Poster",
                    "images": {
                        "474x": { "url": "https://i.pinimg.com/474x/101.jpg" },
                        "orig": { "url": "https://i.pinimg.com/originals/101.jpg" }
                    },
                    "pinner": { "username": "bob" },
                    "board": { "name": "Design" },
                    "repin_count": 12
                },
                {
                    "id": "101",
                    "title": "Duplicate",
                    "images": { "474x": { "url": "https://i.pinimg.com/474x/101.jpg" } }
                }
            ]
        }
    });

    let (pins, bm) =
        parse_related_pins_response(reqwest::StatusCode::OK, &direct_body.to_string(), "100")
            .unwrap();
    assert_eq!(pins.len(), 1);
    assert_eq!(pins[0].id, "101");
    assert_eq!(pins[0].title, "Similar Poster");
    assert_eq!(pins[0].pin_url, "https://www.pinterest.com/pin/101/");
    assert_eq!(bm.as_deref(), Some("bm_page_2"));

    let module_body = json!({
        "resource_response": {
            "bookmark": "-end-",
            "data": [
                {
                    "type": "module",
                    "name": "related_pins",
                    "items": [
                        {
                            "id": "201",
                            "title": "From Module Items",
                            "images": { "236x": { "url": "https://i.pinimg.com/236x/201.jpg" } }
                        }
                    ]
                },
                {
                    "type": "related_modules",
                    "pins": [
                        {
                            "id": "202",
                            "title": "From Module Pins",
                            "images": { "736x": { "url": "https://i.pinimg.com/736x/202.jpg" } }
                        }
                    ]
                }
            ]
        }
    });

    let (mod_pins, mod_bm) =
        parse_related_pins_response(reqwest::StatusCode::OK, &module_body.to_string(), "100")
            .unwrap();
    assert_eq!(mod_pins.len(), 2);
    assert_eq!(mod_pins[0].id, "201");
    assert_eq!(mod_pins[1].id, "202");
    assert_eq!(mod_bm, None);
}

#[test]
fn fallback_query_prioritizes_meaningful_fields_and_skips_placeholders() {
    let p_title = sample_pin(
        "1",
        "Minimalist Nordic Poster Art",
        "Some desc",
        "Wallpapers",
    );
    assert_eq!(
        build_pin_recommendations_fallback_query(&p_title).as_deref(),
        Some("Minimalist Nordic Poster Art")
    );

    let p_desc = sample_pin("2", "   ", "Vintage typography print black white", "Inspo");
    assert_eq!(
        build_pin_recommendations_fallback_query(&p_desc).as_deref(),
        Some("Vintage typography print black white")
    );

    let p_placeholder = sample_pin("3", "Пин 3", "", "Рекомендации");
    assert_eq!(build_pin_recommendations_fallback_query(&p_placeholder), None);

    let parsed = parse_pin_object(
        &json!({
            "id": "42",
            "title": "Test",
            "images": { "474x": { "url": "https://i.pinimg.com/474x/42.jpg" } }
        }),
        "Board",
    )
    .unwrap();
    assert_eq!(parsed.pin_url, "https://www.pinterest.com/pin/42/");
}
