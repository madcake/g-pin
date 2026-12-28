use gpui_kit::{Point, ScrollHandle, point, px};
use gpin::models::{PinData, RecPinEntry};
use gpin::ui::dock_panels::should_update_recs_panel_width;
use gpin::ui::recs_grid::{
    RECS_CARD_CHROME_HEIGHT, RECS_CARD_TEXT_ONLY_HEIGHT, RECS_DEFAULT_PANEL_WIDTH, RECS_GRID_COLS,
    RECS_GRID_GAP_PX, RECS_MIN_ROW_SPAN, RECS_ROW_HEIGHT_PX, build_recs_grid_areas,
    build_recs_grid_areas_for_panel_width, rec_grid_item_id, recs_image_width_for_panel,
    recs_row_span_for_dims, recs_row_span_for_dims_and_width, recs_scroll_element_id,
    should_auto_load_more_recs,
};
use std::path::PathBuf;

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
    let dir = std::env::temp_dir().join("gpin_recs_grid_tests");
    let _ = std::fs::create_dir_all(&dir);
    let path = dir.join(name);
    let img = image::RgbaImage::new(width, height);
    img.save(&path).expect("save temp png");
    path
}

fn item_pixel_height(row_span: usize) -> f32 {
    RECS_ROW_HEIGHT_PX * row_span as f32 + RECS_GRID_GAP_PX * row_span.saturating_sub(1) as f32
}

#[test]
fn recs_row_span_scales_with_aspect_ratio_and_panel_width_without_excess_padding() {
    let wide = recs_row_span_for_dims(Some((600, 300)), true);
    let tall = recs_row_span_for_dims(Some((300, 600)), true);
    let no_img = recs_row_span_for_dims(None, false);
    let default_img = recs_row_span_for_dims(None, true);

    assert!(tall > wide);
    assert!(default_img > no_img);
    assert_eq!(no_img, RECS_MIN_ROW_SPAN);
    assert!(item_pixel_height(no_img) >= RECS_CARD_TEXT_ONLY_HEIGHT);

    // В правой dock-панели (~340px) ширина картинки ~136px:
    // карточка 1000x1500 должна иметь высоту ~204px (картинка) + 78px (хром) ≈ 282px,
    // а не ~520px, как при фиксированных 300px.
    let img_w_340 = recs_image_width_for_panel(RECS_DEFAULT_PANEL_WIDTH);
    assert!((img_w_340 - 136.0).abs() < 1.0);
    let span_340 = recs_row_span_for_dims_and_width(Some((1000, 1500)), true, img_w_340);
    let px_h_340 = item_pixel_height(span_340);
    let expected_content_h = img_w_340 * 1.5 + RECS_CARD_CHROME_HEIGHT;
    assert!(
        (px_h_340 - expected_content_h).abs() <= RECS_ROW_HEIGHT_PX + RECS_GRID_GAP_PX,
        "item height {px_h_340} should closely match content height {expected_content_h}"
    );

    // При расширении правой dock-панели (например до 640px) row_span динамически растёт
    let img_w_640 = recs_image_width_for_panel(640.0);
    let span_640 = recs_row_span_for_dims_and_width(Some((1000, 1500)), true, img_w_640);
    assert!(span_640 > span_340);
}

#[test]
fn build_recs_grid_areas_packs_two_columns_without_overlaps_and_adapts_to_panel_width() {
    let tall_path = write_temp_png("rec_tall.png", 200, 500);
    let wide_path = write_temp_png("rec_wide.png", 500, 200);
    let square_path = write_temp_png("rec_square.png", 300, 300);

    let recs = vec![
        RecPinEntry::from_pin(sample_pin("1", "Tall"), Some(tall_path.clone())),
        RecPinEntry::from_pin(sample_pin("2", "Wide"), Some(wide_path.clone())),
        RecPinEntry::from_pin(sample_pin("1", "DuplicateId"), Some(square_path.clone())),
        RecPinEntry::from_pin(sample_pin("4", "NoImg"), None),
    ];

    assert_eq!(recs[0].image_dims, Some((200, 500)));
    assert_eq!(recs[1].image_dims, Some((500, 200)));
    assert_eq!(recs[2].image_dims, Some((300, 300)));
    assert_eq!(recs[3].image_dims, None);

    // Кешированные размеры позволяют перестраивать сетку даже без повторного обращения к диску
    let _ = std::fs::remove_file(&tall_path);
    let _ = std::fs::remove_file(&wide_path);
    let _ = std::fs::remove_file(&square_path);

    let areas_narrow = build_recs_grid_areas(&recs);
    let areas_wide = build_recs_grid_areas_for_panel_width(&recs, 620.0);
    assert_eq!(areas_narrow.len(), 4);
    assert_eq!(areas_wide.len(), 4);

    // Первый элемент в колонке 0, второй в колонке 1, третий должен попасть в более короткую колонку 1
    assert_eq!((areas_narrow[0].col, areas_narrow[0].row, areas_narrow[0].col_span), (0, 0, 1));
    assert_eq!((areas_narrow[1].col, areas_narrow[1].row, areas_narrow[1].col_span), (1, 0, 1));
    assert_eq!(areas_narrow[2].col, 1);
    assert_eq!(areas_narrow[2].row, areas_narrow[1].row_span);
    assert!(areas_narrow.iter().all(|a| a.col < RECS_GRID_COLS));

    // В широкой панели высота итемов пропорционально больше
    assert!(areas_wide[0].row_span > areas_narrow[0].row_span);
    assert!(areas_wide[2].row_span > areas_narrow[2].row_span);

    // Уникальные ID даже при совпадении pin.id
    assert_eq!(areas_narrow[0].id, rec_grid_item_id(0, "1"));
    assert_eq!(areas_narrow[2].id, rec_grid_item_id(2, "1"));
    assert_ne!(areas_narrow[0].id, areas_narrow[2].id);

    // Фильтр дребезга ширины панели рекомендаций
    assert!(!should_update_recs_panel_width(340.0, 0.0));
    assert!(!should_update_recs_panel_width(340.0, 343.0));
    assert!(should_update_recs_panel_width(340.0, 420.0));

    // Порог автоматической подгрузки рекомендаций при приближении к низу
    assert!(!should_auto_load_more_recs(0.0, 0.0, true, false));
    assert!(!should_auto_load_more_recs(500.0, 1000.0, true, false));
    assert!(should_auto_load_more_recs(820.0, 1000.0, true, false));
    assert!(!should_auto_load_more_recs(820.0, 1000.0, false, false));
    assert!(!should_auto_load_more_recs(820.0, 1000.0, true, true));
}

#[test]
fn recs_scroll_state_and_element_id_are_isolated_per_tab_and_pin() {
    assert_ne!(
        recs_scroll_element_id(0, "pin_a"),
        recs_scroll_element_id(1, "pin_b")
    );
    assert_ne!(
        recs_scroll_element_id(0, "pin_a"),
        recs_scroll_element_id(1, "pin_a")
    );
    assert_ne!(
        recs_scroll_element_id(0, "pin_a"),
        recs_scroll_element_id(0, "pin_b")
    );

    let scroll_pin_a = ScrollHandle::new();
    let scroll_pin_b = ScrollHandle::new();
    scroll_pin_a.set_offset(point(px(0.0), px(-320.0)));
    scroll_pin_b.set_offset(point(px(0.0), px(-48.0)));

    assert_eq!(scroll_pin_a.offset(), Point::new(px(0.0), px(-320.0)));
    assert_eq!(scroll_pin_b.offset(), Point::new(px(0.0), px(-48.0)));
}
