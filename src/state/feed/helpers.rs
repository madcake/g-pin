use crate::cache::AppCache;
use crate::models::{FeedType, PinData};
use crate::ui::feed_delegate::FeedItemEntry;
use std::collections::HashSet;
use std::future::Future;

const FEED_CACHE_PAGE_SIZE: usize = 25;
const MAX_SKIP_DUPLICATE_NETWORK_PAGES: usize = 8;
pub const MAX_SEARCH_HISTORY: usize = 12;

pub fn sanitize_search_history(items: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for raw in items {
        let trimmed = raw.trim();
        if trimmed.is_empty() {
            continue;
        }
        let lower = trimmed.to_lowercase();
        if out.iter().any(|existing| existing.to_lowercase() == lower) {
            continue;
        }
        out.push(trimmed.to_string());
        if out.len() >= MAX_SEARCH_HISTORY {
            break;
        }
    }
    out
}

pub fn record_search_history(history: &mut Vec<String>, query: &str) {
    let trimmed = query.trim();
    if trimmed.is_empty() {
        return;
    }
    let needle = trimmed.to_lowercase();
    history.retain(|item| item.trim().to_lowercase() != needle);
    history.insert(0, trimmed.to_string());
    if history.len() > MAX_SEARCH_HISTORY {
        history.truncate(MAX_SEARCH_HISTORY);
    }
}

pub fn remove_search_history_item(history: &mut Vec<String>, query: &str) -> bool {
    let needle = query.trim().to_lowercase();
    let before = history.len();
    history.retain(|item| item.trim().to_lowercase() != needle);
    history.len() != before
}

pub fn pin_matches_local_filter(pin: &PinData, normalized_needle: &str) -> bool {
    if normalized_needle.is_empty() {
        return true;
    }
    pin.title.to_lowercase().contains(normalized_needle)
        || pin.description.to_lowercase().contains(normalized_needle)
        || pin.author.to_lowercase().contains(normalized_needle)
        || pin.board.to_lowercase().contains(normalized_needle)
        || pin.id.to_lowercase().contains(normalized_needle)
}

pub fn filtered_feed_indices(items: &[FeedItemEntry], query: &str) -> Vec<usize> {
    let needle = query.trim().to_lowercase();
    if needle.is_empty() {
        return (0..items.len()).collect();
    }
    items
        .iter()
        .enumerate()
        .filter(|(_, entry)| pin_matches_local_filter(&entry.pin, &needle))
        .map(|(idx, _)| idx)
        .collect()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FeedBatchCursor {
    pub cache_offset: usize,
    pub cache_exhausted: bool,
    pub bookmark: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedPinBatch {
    pub pins: Vec<PinData>,
    pub cursor: FeedBatchCursor,
    pub has_more: bool,
}

pub fn filter_unseen_pins(pins: Vec<PinData>, seen_ids: &mut HashSet<String>) -> Vec<PinData> {
    let mut out = Vec::with_capacity(pins.len());
    for pin in pins {
        if seen_ids.insert(pin.id.clone()) {
            out.push(pin);
        }
    }
    out
}

pub fn append_unique_feed_items(
    feed_items: &mut Vec<FeedItemEntry>,
    incoming: Vec<FeedItemEntry>,
) -> usize {
    let mut seen: HashSet<String> = feed_items.iter().map(|e| e.pin.id.clone()).collect();
    let mut added = 0usize;
    for entry in incoming {
        if seen.insert(entry.pin.id.clone()) {
            feed_items.push(entry);
            added += 1;
        }
    }
    added
}

pub fn remove_pin_from_feed_items(
    feed_items: &mut Vec<FeedItemEntry>,
    selected_idx: Option<usize>,
    cache_offset: &mut usize,
    pin_id: &str,
) -> (usize, Option<usize>) {
    let mut removed_before_cache_offset = 0usize;
    let mut removed_positions = Vec::new();
    let mut idx = 0usize;

    feed_items.retain(|entry| {
        let keep = entry.pin.id != pin_id;
        if !keep {
            removed_positions.push(idx);
            if idx < *cache_offset {
                removed_before_cache_offset += 1;
            }
        }
        idx += 1;
        keep
    });

    if removed_positions.is_empty() {
        return (0, selected_idx);
    }

    *cache_offset = cache_offset.saturating_sub(removed_before_cache_offset);

    let next_selected = if feed_items.is_empty() {
        None
    } else {
        selected_idx.map(|sel| {
            let removed_before_sel = removed_positions.iter().filter(|&&pos| pos < sel).count();
            let sel_was_removed = removed_positions.contains(&sel);
            let shifted = sel.saturating_sub(removed_before_sel);
            if sel_was_removed {
                shifted.min(feed_items.len() - 1)
            } else {
                shifted
            }
        })
    };

    (removed_positions.len(), next_selected)
}

pub async fn resolve_next_feed_pins<F, Fut>(
    cache: &AppCache,
    target_key: &str,
    feed_type: FeedType,
    cursor: FeedBatchCursor,
    seen_ids: &mut HashSet<String>,
    mut fetch_page: F,
) -> anyhow::Result<ResolvedPinBatch>
where
    F: FnMut(Option<String>) -> Fut,
    Fut: Future<Output = anyhow::Result<(Vec<PinData>, Option<String>)>>,
{
    let FeedBatchCursor {
        cache_offset: offset,
        cache_exhausted,
        bookmark,
    } = cursor;

    if !cache_exhausted && bookmark.is_none() {
        let cached = cache.load_feed(target_key, feed_type.as_str());
        if offset < cached.len() {
            let end = (offset + FEED_CACHE_PAGE_SIZE).min(cached.len());
            let fresh = filter_unseen_pins(cached[offset..end].to_vec(), seen_ids);
            let done = end >= cached.len();
            if !fresh.is_empty() || !done {
                return Ok(ResolvedPinBatch {
                    pins: fresh,
                    cursor: FeedBatchCursor {
                        cache_offset: end,
                        cache_exhausted: done,
                        bookmark: None,
                    },
                    has_more: true,
                });
            }
        }
    }

    let mut current_bm = bookmark;
    let mut seen_bookmarks = HashSet::new();
    if let Some(bm) = current_bm.as_ref() {
        seen_bookmarks.insert(bm.clone());
    }

    let mut accumulated = Vec::new();
    let mut has_more = false;

    for _ in 0..MAX_SKIP_DUPLICATE_NETWORK_PAGES {
        let (pins, next_bm) = fetch_page(current_bm.clone()).await?;
        cache.append_feed(target_key, feed_type.as_str(), &pins);

        let raw_non_empty = !pins.is_empty();
        accumulated.extend(filter_unseen_pins(pins, seen_ids));

        current_bm = next_bm.filter(|bm| seen_bookmarks.insert(bm.clone()));
        has_more = current_bm.is_some() && raw_non_empty;

        if !accumulated.is_empty() || !has_more {
            break;
        }
    }

    Ok(ResolvedPinBatch {
        pins: accumulated,
        cursor: FeedBatchCursor {
            cache_offset: offset,
            cache_exhausted: true,
            bookmark: current_bm,
        },
        has_more,
    })
}

pub fn next_feed_index(current: Option<usize>, step: isize, len: usize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    Some(match current {
        Some(i) => (i as isize + step).clamp(0, len as isize - 1) as usize,
        None => 0,
    })
}

pub fn normalize_search_query(raw: &str) -> std::result::Result<String, &'static str> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Err("Введите ключевые слова для поиска пинов.");
    }
    Ok(trimmed.to_string())
}

pub fn search_cache_board_key(query: &str) -> String {
    let normalized: String = query
        .split_whitespace()
        .map(str::to_lowercase)
        .collect::<Vec<_>>()
        .join("_");
    let safe: String = normalized
        .chars()
        .map(|c| {
            if c.is_alphanumeric() || c == '_' || c == '-' {
                c
            } else {
                '_'
            }
        })
        .collect();
    if safe.is_empty() {
        "search".to_string()
    } else {
        format!("q_{safe}")
    }
}
