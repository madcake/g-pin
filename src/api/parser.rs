use crate::models::PinData;
use serde_json::Value;
use std::collections::HashSet;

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

    let orig_url = images["orig"]["url"]
        .as_str()
        .or_else(|| images["736x"]["url"].as_str())
        .unwrap_or(preview_url)
        .to_string();

    let author = item["pinner"]["full_name"]
        .as_str()
        .or_else(|| item["pinner"]["username"].as_str())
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
        board,
        link: item["link"].as_str().unwrap_or("").to_string(),
        pin_url: format!("https://www.pinterest.com/pin/{}/", id),
        preview_url: preview_url.to_string(),
        orig_url,
        repin_count: item["repin_count"].as_u64().unwrap_or(0),
    })
}

pub fn parse_pin_list(arr_val: &Value, default_board: &str) -> Vec<PinData> {
    let Some(arr) = arr_val.as_array() else {
        return Vec::new();
    };

    arr.iter()
        .filter_map(|item| parse_pin_object(item, default_board))
        .collect()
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

pub fn url_encode(input: &str) -> String {
    let mut out = String::with_capacity(input.len() * 2);
    for b in input.bytes() {
        match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(b as char);
            }
            _ => out.push_str(&format!("%{:02X}", b)),
        }
    }
    out
}
