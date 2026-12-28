use crate::models::PinData;
use serde_json::Value;
use std::collections::HashSet;

pub fn parse_image_dimensions(img_val: &Value) -> Option<(u32, u32)> {
    let width = img_val.get("width").and_then(Value::as_u64)?;
    let height = img_val.get("height").and_then(Value::as_u64)?;
    let w = u32::try_from(width).ok().filter(|&v| v > 0)?;
    let h = u32::try_from(height).ok().filter(|&v| v > 0)?;
    Some((w, h))
}

pub fn parse_pin_object(item: &Value, default_board: &str) -> Option<PinData> {
    let id = item["id"].as_str()?;
    let images = &item["images"];
    let preview_url = images["474x"]["url"]
        .as_str()
        .or_else(|| images["736x"]["url"].as_str())
        .or_else(|| images["236x"]["url"].as_str())
        .or_else(|| images["orig"]["url"].as_str())
        .unwrap_or("");
    if preview_url.is_empty() {
        return None;
    }

    let orig_variant = if images["orig"]["url"].as_str().is_some() {
        &images["orig"]
    } else if images["736x"]["url"].as_str().is_some() {
        &images["736x"]
    } else if images["474x"]["url"].as_str().is_some() {
        &images["474x"]
    } else {
        &images["236x"]
    };
    let orig_url = orig_variant["url"]
        .as_str()
        .unwrap_or(preview_url)
        .to_string();
    let orig_size = parse_image_dimensions(orig_variant);

    let author_username = item["pinner"]["username"]
        .as_str()
        .or_else(|| item["origin_pinner"]["username"].as_str())
        .or_else(|| item["native_creator"]["username"].as_str())
        .map(|s| s.trim().trim_start_matches('@').trim().to_string())
        .filter(|s| !s.is_empty());

    let author = item["pinner"]["full_name"]
        .as_str()
        .or_else(|| item["pinner"]["username"].as_str())
        .or_else(|| item["origin_pinner"]["full_name"].as_str())
        .or_else(|| item["origin_pinner"]["username"].as_str())
        .unwrap_or("Неизвестен")
        .to_string();

    let board = item["board"]["name"]
        .as_str()
        .unwrap_or(default_board)
        .to_string();

    let title = item["title"]
        .as_str()
        .or_else(|| item["grid_title"].as_str())
        .unwrap_or("")
        .to_string();

    Some(PinData {
        id: id.to_string(),
        title,
        description: item["description"]
            .as_str()
            .or_else(|| item["grid_description"].as_str())
            .unwrap_or("")
            .to_string(),
        author,
        author_username,
        board,
        link: item["link"].as_str().unwrap_or("").to_string(),
        pin_url: format!("https://www.pinterest.com/pin/{}/", id),
        preview_url: preview_url.to_string(),
        orig_url,
        orig_size,
        repin_count: item["repin_count"].as_u64().unwrap_or(0),
    })
}

pub fn parse_pin_list(arr_val: &Value, default_board: &str) -> Vec<PinData> {
    let Some(arr) = arr_val.as_array() else {
        return Vec::new();
    };

    let mut seen = HashSet::with_capacity(arr.len());
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        if let Some(pin) = parse_pin_object(item, default_board) {
            if seen.insert(pin.id.clone()) {
                out.push(pin);
            }
        }
    }
    out
}

pub fn parse_related_pins_data(data_val: &Value, default_board: &str) -> Vec<PinData> {
    let Some(arr) = data_val.as_array() else {
        if let Some(results) = data_val.get("results").and_then(Value::as_array) {
            return results
                .iter()
                .filter_map(|item| parse_pin_object(item, default_board))
                .collect();
        }
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in arr {
        if let Some(pin) = parse_pin_object(item, default_board) {
            out.push(pin);
            continue;
        }
        for nested_key in ["items", "pins", "objects", "data"] {
            if let Some(nested) = item.get(nested_key).and_then(Value::as_array) {
                for sub in nested {
                    if let Some(pin) = parse_pin_object(sub, default_board) {
                        out.push(pin);
                    }
                }
            }
        }
    }
    out
}

pub fn dedupe_related_pins(pins: Vec<PinData>, exclude_pin_id: &str) -> Vec<PinData> {
    let mut seen = HashSet::new();
    let mut out = Vec::with_capacity(pins.len());
    for pin in pins {
        if pin.id == exclude_pin_id || !seen.insert(pin.id.clone()) {
            continue;
        }
        out.push(pin);
    }
    out
}
