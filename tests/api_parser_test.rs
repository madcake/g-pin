use gpin::api::parser::{
    dedupe_related_pins, parse_image_dimensions, parse_pin_list, parse_pin_object,
    parse_related_pins_data,
};
use gpin::models::PinData;
use serde_json::json;

#[test]
fn parse_image_dimensions_validates_positive_values() {
    assert_eq!(
        parse_image_dimensions(&json!({ "width": 1920, "height": 1080 })),
        Some((1920, 1080))
    );
    assert_eq!(
        parse_image_dimensions(&json!({ "width": 0, "height": 1080 })),
        None
    );
    assert_eq!(
        parse_image_dimensions(&json!({ "width": 1920, "height": 0 })),
        None
    );
    assert_eq!(parse_image_dimensions(&json!({ "width": 1920 })), None);
    assert_eq!(parse_image_dimensions(&json!("invalid")), None);
}

#[test]
fn parse_pin_object_handles_fallbacks_and_rejects_invalid_items() {
    assert!(parse_pin_object(&json!({ "title": "no id" }), "Board").is_none());
    assert!(
        parse_pin_object(&json!({ "id": "1", "images": {} }), "Board").is_none()
    );

    let p = parse_pin_object(
        &json!({
            "id": "123",
            "grid_title": "Grid Title",
            "grid_description": "Grid Desc",
            "link": "https://example.com/item",
            "repin_count": 42,
            "pinner": { "username": "alice_u" },
            "images": {
                "236x": { "url": "https://i.pinimg.com/236x/123.jpg", "width": 236, "height": 354 },
                "736x": { "url": "https://i.pinimg.com/736x/123.jpg", "width": 736, "height": 1104 }
            }
        }),
        "Default Board",
    )
    .expect("valid pin should parse");

    assert_eq!(p.id, "123");
    assert_eq!(p.title, "Grid Title");
    assert_eq!(p.description, "Grid Desc");
    assert_eq!(p.author, "alice_u");
    assert_eq!(p.author_username.as_deref(), Some("alice_u"));
    assert_eq!(p.board, "Default Board");
    assert_eq!(p.link, "https://example.com/item");
    assert_eq!(p.preview_url, "https://i.pinimg.com/736x/123.jpg");
    assert_eq!(p.orig_url, "https://i.pinimg.com/736x/123.jpg");
    assert_eq!(p.orig_size, Some((736, 1104)));
    assert_eq!(p.repin_count, 42);

    let p_orig_only = parse_pin_object(
        &json!({
            "id": "124",
            "images": {
                "orig": { "url": "https://i.pinimg.com/originals/124.png", "width": 2400, "height": 3600 }
            }
        }),
        "Fallback Board",
    )
    .unwrap();
    assert_eq!(p_orig_only.author, "Неизвестен");
    assert_eq!(p_orig_only.author_username, None);
    assert_eq!(
        p_orig_only.preview_url,
        "https://i.pinimg.com/originals/124.png"
    );
    assert_eq!(
        p_orig_only.orig_url,
        "https://i.pinimg.com/originals/124.png"
    );
    assert_eq!(p_orig_only.orig_size, Some((2400, 3600)));
}

#[test]
fn parse_pin_list_and_related_pins_data_support_all_shapes() {
    assert!(parse_pin_list(&json!({ "not": "array" }), "Board").is_empty());

    let list = parse_pin_list(
        &json!([
            { "id": "bad_no_img" },
            { "id": "ok1", "title": "First", "images": { "474x": { "url": "https://a/1.jpg" } } },
            { "id": "ok2", "images": { "236x": { "url": "https://a/2.jpg" } } },
            { "id": "ok1", "title": "Duplicate", "images": { "474x": { "url": "https://a/1_dup.jpg" } } }
        ]),
        "B",
    );
    assert_eq!(list.len(), 2);
    assert_eq!(list[0].id, "ok1");
    assert_eq!(list[0].title, "First");
    assert_eq!(list[1].id, "ok2");

    // Формат { "results": [...] }
    let from_results = parse_related_pins_data(
        &json!({
            "results": [
                { "id": "r1", "images": { "474x": { "url": "https://a/r1.jpg" } } }
            ]
        }),
        "Recs",
    );
    assert_eq!(from_results.len(), 1);
    assert_eq!(from_results[0].id, "r1");

    // Смешанные вложенные массивы (items, pins, objects, data)
    let nested = parse_related_pins_data(
        &json!([
            { "items": [{ "id": "m1", "images": { "474x": { "url": "https://a/m1.jpg" } } }] },
            { "pins": [{ "id": "m2", "images": { "474x": { "url": "https://a/m2.jpg" } } }] },
            { "objects": [{ "id": "m3", "images": { "474x": { "url": "https://a/m3.jpg" } } }] },
            { "data": [{ "id": "m4", "images": { "474x": { "url": "https://a/m4.jpg" } } }] }
        ]),
        "Recs",
    );
    let ids: Vec<_> = nested.iter().map(|p| p.id.as_str()).collect();
    assert_eq!(ids, vec!["m1", "m2", "m3", "m4"]);

    assert!(parse_related_pins_data(&json!({ "other": [] }), "Recs").is_empty());
}

#[test]
fn dedupe_related_pins_excludes_source_and_preserves_first_seen_order() {
    let mk = |id: &str, title: &str| PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "A".into(),
        author_username: None,
        board: "B".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: format!("https://a/{id}.jpg"),
        orig_url: format!("https://a/{id}_orig.jpg"),
        orig_size: None,
        repin_count: 0,
    };

    let deduped = dedupe_related_pins(
        vec![
            mk("src", "Source"),
            mk("2", "First 2"),
            mk("1", "First 1"),
            mk("2", "Second 2"),
            mk("src", "Source Again"),
            mk("3", "Third"),
        ],
        "src",
    );
    assert_eq!(deduped.len(), 3);
    assert_eq!(deduped[0].id, "2");
    assert_eq!(deduped[0].title, "First 2");
    assert_eq!(deduped[1].id, "1");
    assert_eq!(deduped[2].id, "3");
}
