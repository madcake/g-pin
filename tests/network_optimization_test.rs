use grab_pinterest::api::{DEFAULT_MAX_CONCURRENT_IMAGES, PinterestClient};
use grab_pinterest::cache::AppCache;
use grab_pinterest::models::PinData;
use grab_pinterest::state::tabs::should_reuse_preview_as_original;
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;
use tokio::task::JoinSet;

fn temp_cache(name: &str) -> (AppCache, PathBuf) {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "grab_pinterest_net_{}_{}_{}",
        name,
        std::process::id(),
        nanos
    ));
    let cred_dir = root.join("cred");
    let feeds_dir = root.join("feeds");
    let images_dir = root.join("images");
    std::fs::create_dir_all(&cred_dir).unwrap();
    std::fs::create_dir_all(&feeds_dir).unwrap();
    std::fs::create_dir_all(&images_dir).unwrap();
    (
        AppCache {
            cred_dir,
            feeds_dir,
            images_dir,
        },
        root,
    )
}

fn sample_pin(id: &str, preview_url: &str, orig_url: &str) -> PinData {
    PinData {
        id: id.into(),
        title: format!("Title {id}"),
        description: String::new(),
        author: "Author".into(),
        board: "Board".into(),
        link: String::new(),
        pin_url: format!("https://www.pinterest.com/pin/{id}/"),
        preview_url: preview_url.into(),
        orig_url: orig_url.into(),
        repin_count: 1,
    }
}

#[test]
fn media_requests_omit_auth_headers_while_api_requests_include_them() {
    let media_headers = PinterestClient::build_media_headers();
    assert!(media_headers.get("cookie").is_none());
    assert!(media_headers.get("x-csrftoken").is_none());
    assert!(media_headers.get("x-requested-with").is_none());
    assert_eq!(
        media_headers.get("referer").and_then(|v| v.to_str().ok()),
        Some("https://www.pinterest.com/")
    );
    assert!(
        media_headers
            .get("accept")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains("image/"))
    );

    let api_headers = PinterestClient::build_api_headers(
        "csrftoken=secret_csrf; _pinterest_sess=secret_cookie",
    )
    .unwrap();
    assert_eq!(
        api_headers.get("x-csrftoken").and_then(|v| v.to_str().ok()),
        Some("secret_csrf")
    );
    assert_eq!(
        api_headers.get("x-requested-with").and_then(|v| v.to_str().ok()),
        Some("XMLHttpRequest")
    );
    assert!(api_headers.get("cookie").is_some());

    let (cache, root) = temp_cache("headers");
    let client = PinterestClient::new(
        "alice".into(),
        "csrftoken=secret_csrf; _pinterest_sess=secret_cookie".into(),
        cache,
    )
    .unwrap();
    let media_req = client
        .build_media_request("https://i.pinimg.com/originals/aa/bb/cc.jpg")
        .unwrap();
    assert_eq!(media_req.method(), reqwest::Method::GET);
    assert_eq!(media_req.url().host_str(), Some("i.pinimg.com"));

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn feed_and_search_builders_skip_end_bookmarks_and_empty_queries() {
    let (cache, root) = temp_cache("bookmarks");
    let client = PinterestClient::new("alice".into(), "csrftoken=1".into(), cache).unwrap();

    assert!(
        client
            .build_board_feed_request("https://www.pinterest.com", "b1", Some("-end-"))
            .unwrap()
            .is_none()
    );
    assert!(
        client
            .build_search_pins_request("https://www.pinterest.com", "   ", None)
            .unwrap()
            .is_none()
    );
    assert!(
        client
            .build_search_pins_request("https://www.pinterest.com", "posters", Some("-end-"))
            .unwrap()
            .is_none()
    );

    let req = client
        .build_board_feed_request("https://www.pinterest.com", "b1", Some("cursor_next"))
        .unwrap()
        .expect("valid bookmark builds request");
    let data: Value = serde_json::from_str(
        &req.url().query_pairs().find(|(k, _)| k == "data").unwrap().1,
    )
    .unwrap();
    assert_eq!(data["options"]["bookmarks"], json!(["cursor_next"]));

    let req_blank_bm = client
        .build_board_feed_request("https://www.pinterest.com", "b1", Some("   "))
        .unwrap()
        .expect("blank bookmark treated as initial page");
    let data_blank: Value = serde_json::from_str(
        &req_blank_bm
            .url()
            .query_pairs()
            .find(|(k, _)| k == "data")
            .unwrap()
            .1,
    )
    .unwrap();
    assert!(data_blank["options"].get("bookmarks").is_none());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn singleflight_coalesces_concurrent_same_url_image_downloads() {
    let (cache, root) = temp_cache("singleflight");
    let client = PinterestClient::new("alice".into(), "csrftoken=1".into(), cache.clone()).unwrap();

    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(4)
        .build()
        .unwrap();

    let fetch_count = Arc::new(AtomicUsize::new(0));
    let url = "https://i.pinimg.com/474x/same_image.jpg";
    let payload = vec![0xABu8; 512];

    let paths = rt.block_on(async {
        let mut join_set = JoinSet::new();
        for _ in 0..12 {
            let c = client.clone();
            let u = url.to_string();
            let cnt = Arc::clone(&fetch_count);
            let bytes = payload.clone();
            join_set.spawn(async move {
                c.download_cached_image_with(&u, move |_| async move {
                    cnt.fetch_add(1, Ordering::SeqCst);
                    tokio::time::sleep(Duration::from_millis(25)).await;
                    Ok(bytes)
                })
                .await
            });
        }

        let mut out = Vec::new();
        while let Some(res) = join_set.join_next().await {
            out.push(res.unwrap().unwrap());
        }
        out
    });

    assert_eq!(fetch_count.load(Ordering::SeqCst), 1);
    assert_eq!(paths.len(), 12);
    for p in &paths {
        assert_eq!(p, &paths[0]);
        assert_eq!(std::fs::read(p).unwrap(), payload);
    }

    // Повторный вызов читает из дискового кэша без сетевого вызова
    let cached_again = rt
        .block_on(client.download_cached_image_with(url, |_| async {
            fetch_count.fetch_add(1, Ordering::SeqCst);
            Ok(vec![0u8; 512])
        }))
        .unwrap();
    assert_eq!(cached_again, paths[0]);
    assert_eq!(fetch_count.load(Ordering::SeqCst), 1);

    // Временные `.part`-файлы не остаются на диске
    let leftover_parts: Vec<_> = std::fs::read_dir(&cache.images_dir)
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name().to_string_lossy().contains(".part."))
        .collect();
    assert!(leftover_parts.is_empty());

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn singleflight_failure_does_not_poison_future_retries() {
    let (cache, root) = temp_cache("singleflight_retry");
    let client = PinterestClient::new("alice".into(), "csrftoken=1".into(), cache).unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(2)
        .build()
        .unwrap();

    let url = "https://i.pinimg.com/474x/flaky.jpg";
    let attempts = Arc::new(AtomicUsize::new(0));

    let (r1, r2) = rt.block_on(async {
        let a1 = Arc::clone(&attempts);
        let a2 = Arc::clone(&attempts);
        tokio::join!(
            client.download_cached_image_with(url, move |_| async move {
                a1.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                Err(anyhow::anyhow!("transient failure"))
            }),
            client.download_cached_image_with(url, move |_| async move {
                a2.fetch_add(1, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(20)).await;
                Err(anyhow::anyhow!("transient failure"))
            })
        )
    });
    assert!(r1.is_err());
    assert!(r2.is_err());
    assert_eq!(attempts.load(Ordering::SeqCst), 1);

    // Следующая попытка успешно догружает файл
    let recovery = rt.block_on(client.download_cached_image_with(url, |_| async {
        Ok(vec![7u8; 400])
    }));
    assert!(recovery.is_ok());
    assert_eq!(std::fs::read(recovery.unwrap()).unwrap().len(), 400);

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn batch_pin_previews_runs_concurrently_respects_bound_and_preserves_order() {
    let (cache, root) = temp_cache("batch_bounded");
    let client = PinterestClient::new("alice".into(), "csrftoken=1".into(), cache).unwrap();
    let rt = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .worker_threads(4)
        .build()
        .unwrap();

    // 9 уникальных URL + 1 дубликат (pin 9 повторяет URL pin 0)
    let mut pins = Vec::new();
    for i in 0..9 {
        let url = format!("https://i.pinimg.com/474x/item_{i}.jpg");
        pins.push(sample_pin(&i.to_string(), &url, &url));
    }
    pins.push(sample_pin(
        "9",
        "https://i.pinimg.com/474x/item_0.jpg",
        "https://i.pinimg.com/originals/item_0.jpg",
    ));

    let active = Arc::new(AtomicUsize::new(0));
    let max_active = Arc::new(AtomicUsize::new(0));
    let total_fetches = Arc::new(AtomicUsize::new(0));

    let results = rt.block_on(client.download_pin_previews_with(pins, 3, {
        let active = Arc::clone(&active);
        let max_active = Arc::clone(&max_active);
        let total_fetches = Arc::clone(&total_fetches);
        move |_url| {
            let active = Arc::clone(&active);
            let max_active = Arc::clone(&max_active);
            let total_fetches = Arc::clone(&total_fetches);
            async move {
                total_fetches.fetch_add(1, Ordering::SeqCst);
                let cur = active.fetch_add(1, Ordering::SeqCst) + 1;
                max_active.fetch_max(cur, Ordering::SeqCst);
                tokio::time::sleep(Duration::from_millis(25)).await;
                active.fetch_sub(1, Ordering::SeqCst);
                Ok(vec![42u8; 300])
            }
        }
    }));

    assert_eq!(DEFAULT_MAX_CONCURRENT_IMAGES, 8);
    assert_eq!(results.len(), 10);
    for (idx, (pin, path)) in results.iter().enumerate() {
        assert_eq!(pin.id, idx.to_string());
        assert!(path.is_some());
    }
    // Дубликат item_0 был свёрнут singleflight-механизмом, поэтому запросов ровно 9
    assert_eq!(total_fetches.load(Ordering::SeqCst), 9);
    // Параллелизм действительно работает и не превышает лимит 3
    let peak = max_active.load(Ordering::SeqCst);
    assert!(peak > 1, "expected concurrent fetches, got peak={peak}");
    assert!(peak <= 3, "exceeded concurrency bound: peak={peak}");

    let _ = std::fs::remove_dir_all(root);
}

#[test]
fn should_reuse_preview_as_original_avoids_duplicate_fetch() {
    let preview = PathBuf::from("/tmp/cached.jpg");
    let same_url = sample_pin(
        "1",
        "https://i.pinimg.com/474x/a.jpg",
        "https://i.pinimg.com/474x/a.jpg",
    );
    let empty_orig = sample_pin("2", "https://i.pinimg.com/474x/b.jpg", "  ");
    let distinct_orig = sample_pin(
        "3",
        "https://i.pinimg.com/474x/c.jpg",
        "https://i.pinimg.com/originals/c.jpg",
    );

    assert!(should_reuse_preview_as_original(&same_url, Some(&preview)));
    assert!(should_reuse_preview_as_original(&empty_orig, Some(&preview)));
    assert!(!should_reuse_preview_as_original(&same_url, None));
    assert!(!should_reuse_preview_as_original(
        &distinct_orig,
        Some(&preview)
    ));
}

#[test]
fn append_feed_cache_dedupes_idempotently() {
    let (cache, root) = temp_cache("cache_dedupe");
    let p1 = sample_pin("1", "https://a/1.jpg", "https://a/o1.jpg");
    let p2 = sample_pin("2", "https://a/2.jpg", "https://a/o2.jpg");

    cache.append_feed("board_1", "pins", &[p1.clone(), p2.clone()]);
    cache.append_feed("board_1", "pins", &[p2.clone(), p1.clone()]);

    let loaded = cache.load_feed("board_1", "pins");
    assert_eq!(loaded.len(), 2);
    assert_eq!(loaded[0].id, "1");
    assert_eq!(loaded[1].id, "2");

    let _ = std::fs::remove_dir_all(root);
}
