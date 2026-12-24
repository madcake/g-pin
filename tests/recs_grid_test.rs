use grab_pinterest::models::PinData;
use grab_pinterest::ui::recs_grid::{
    RECS_GRID_COLS, RECS_MIN_ROW_SPAN, build_recs_grid_areas, rec_grid_item_id,
    recs_row_span_for_dims,
};
use std::path::PathBuf;

fn sample_pin(id: &str, title: &str) -> PinData {
    PinData {
        id: id.into(),
        title: title.into(),
        description: String::new(),
        author: "author".into(),
        board: "board".into(),
        link: String::new(),
        pin_url: format!("https://pinterest.com/pin/{id}/"),
        preview_url: format!("https://i.pinimg.com/474x/{id}.jpg"),
        orig_url: format!("https://i.pinimg.com/originals/{id}.jpg"),
        repin_count: 1,
    }
}

fn write_temp_png(name: &str, width: u32, height: u32) -> PathBuf {
    let dir = std::env::temp_dir().join("grab_pinterest_recs_grid_tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    let img = image::RgbaImage::new(width, height);
    img.save(&path).expect("save temp png");
    path
}

#[test]
fn recs_row_span_scales_with_aspect_ratio_and_fallbacks() {
    let wide = recs_row_span_for_dims(Some((600, 300)), true);
    let tall = recs_row_span_for_dims(Some((300, 600)), true);
    let no_img = recs_row_span_for_dims(None, false);
    let default_img = recs_row_span_for_dims(None, true);

    assert!(tall > wide);
    assert!(default_img > no_img);
    assert_eq!(no_img, RECS_MIN_ROW_SPAN);
}

#[test]
fn build_recs_grid_areas_packs_two_columns_without_overlaps_and_unique_ids() {
    let tall_path = write_temp_png("rec_tall.png", 200, 500);
    let wide_path = write_temp_png("rec_wide.png", 500, 200);
    let square_path = write_temp_png("rec_square.png", 300, 300);

    let recs = vec![
        (sample_pin("1", "Tall"), Some(tall_path.clone())),
        (sample_pin("2", "Wide"), Some(wide_path.clone())),
        (sample_pin("1", "DuplicateId"), Some(square_path.clone())),
        (sample_pin("4", "NoImg"), None),
    ];

    let areas = build_recs_grid_areas(&recs);
    assert_eq!(areas.len(), 4);

    // Первый элемент в колонке 0, второй в колонке 1, третий должен попасть в более короткую колонку 1
    assert_eq!((areas[0].col, areas[0].row, areas[0].col_span), (0, 0, 1));
    assert_eq!((areas[1].col, areas[1].row, areas[1].col_span), (1, 0, 1));
    assert_eq!(areas[2].col, 1);
    assert_eq!(areas[2].row, areas[1].row_span);
    assert!(areas.iter().all(|a| a.col < RECS_GRID_COLS));

    // Уникальные ID даже при совпадении pin.id
    assert_eq!(areas[0].id, rec_grid_item_id(0, "1"));
    assert_eq!(areas[2].id, rec_grid_item_id(2, "1"));
    assert_ne!(areas[0].id, areas[2].id);

    let _ = std::fs::remove_file(tall_path);
    let _ = std::fs::remove_file(wide_path);
    let _ = std::fs::remove_file(square_path);
}
