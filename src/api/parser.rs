use crate::models::PinData;
use serde_json::Value;

pub fn parse_pin_list(arr_val: &Value, default_board: &str) -> Vec<PinData> {
    let Some(arr) = arr_val.as_array() else {
        return Vec::new();
    };

    let mut out = Vec::new();
    for item in arr {
        let Some(id) = item["id"].as_str() else { continue };
        let images = &item["images"];
        let preview_url = images["474x"]["url"]
            .as_str()
            .or_else(|| images["736x"]["url"].as_str())
            .or_else(|| images["orig"]["url"].as_str())
            .unwrap_or("");
        if preview_url.is_empty() {
            continue;
        }
        let orig_url = images["orig"]["url"]
            .as_str()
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

        out.push(PinData {
            id: id.to_string(),
            title: item["title"].as_str().unwrap_or("").to_string(),
            description: item["description"]
                .as_str()
                .or_else(|| item["grid_description"].as_str())
                .unwrap_or("")
                .to_string(),
            author,
            board,
            link: item["link"].as_str().unwrap_or("").to_string(),
            pin_url: format!("https://pinterest.com{}/", id),
            preview_url: preview_url.to_string(),
            orig_url,
            repin_count: item["repin_count"].as_u64().unwrap_or(0),
        });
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
