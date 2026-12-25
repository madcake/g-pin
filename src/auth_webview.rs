use crate::api::PinterestClient;
use crate::cache::AppCache;
use crate::models::Board;
use crate::state::auth::{NormalizedCookie, parse_and_normalize_cookie};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const PINTEREST_LOGIN_URL: &str = "https://www.pinterest.com/login/";
pub const WEBVIEW_AUTH_ARG: &str = "--webview-auth";
pub const WEBVIEW_AUTH_WINDOW_TITLE: &str = "Вход в Pinterest";
pub const WEBVIEW_AUTH_WINDOW_WIDTH: f32 = 460.0;
pub const WEBVIEW_AUTH_WINDOW_HEIGHT: f32 = 700.0;
const AUTH_RESULT_PREFIX: &str = "GPIN_WEBVIEW_AUTH:";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WebViewCookieRecord<'a> {
    pub name: &'a str,
    pub value: &'a str,
    pub domain: Option<&'a str>,
    pub path: Option<&'a str>,
    pub http_only: bool,
    pub secure: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VerifiedWebViewSession {
    pub normalized: NormalizedCookie,
    pub username: String,
    pub boards: Vec<Board>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebViewAuthEvent {
    Authenticated(VerifiedWebViewSession),
    Cancelled,
    Error(String),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum WebViewAuthWireMessage {
    Authenticated {
        cookie_header: String,
        username: String,
        boards: Vec<Board>,
    },
    Cancelled,
    Error {
        message: String,
    },
}

pub fn encode_webview_auth_wire_message(msg: &WebViewAuthWireMessage) -> String {
    let json = serde_json::to_string(msg).unwrap_or_else(|e| {
        serde_json::to_string(&WebViewAuthWireMessage::Error {
            message: format!("Ошибка сериализации результата WebView: {e}"),
        })
        .unwrap_or_default()
    });
    format!("{AUTH_RESULT_PREFIX}{json}")
}

pub fn decode_webview_auth_wire_message(line: &str) -> Option<WebViewAuthEvent> {
    let payload = line.trim().strip_prefix(AUTH_RESULT_PREFIX)?;
    let parsed: WebViewAuthWireMessage = match serde_json::from_str(payload) {
        Ok(msg) => msg,
        Err(err) => {
            return Some(WebViewAuthEvent::Error(format!(
                "Некорректный ответ WebView-авторизации: {err}"
            )));
        }
    };

    match parsed {
        WebViewAuthWireMessage::Authenticated {
            cookie_header,
            username,
            boards,
        } => {
            let trimmed_user = username.trim().trim_start_matches('@').to_string();
            if trimmed_user.is_empty() {
                return Some(WebViewAuthEvent::Error(
                    "WebView вернул пустое имя пользователя Pinterest.".into(),
                ));
            }
            match parse_and_normalize_cookie(&cookie_header) {
                Ok(normalized) => Some(WebViewAuthEvent::Authenticated(VerifiedWebViewSession {
                    normalized,
                    username: trimmed_user,
                    boards,
                })),
                Err(err) => Some(WebViewAuthEvent::Error(err)),
            }
        }
        WebViewAuthWireMessage::Cancelled => Some(WebViewAuthEvent::Cancelled),
        WebViewAuthWireMessage::Error { message } => Some(WebViewAuthEvent::Error(message)),
    }
}

pub fn decode_webview_auth_subprocess_output(
    stdout: &str,
    stderr: &str,
    exit_success: bool,
) -> WebViewAuthEvent {
    if let Some(event) = stdout
        .lines()
        .rev()
        .find_map(decode_webview_auth_wire_message)
    {
        return event;
    }

    if exit_success {
        WebViewAuthEvent::Cancelled
    } else {
        let detail = stderr
            .lines()
            .rev()
            .map(str::trim)
            .find(|l| !l.is_empty())
            .unwrap_or("Окно входа завершилось с ошибкой.");
        WebViewAuthEvent::Error(format!("Ошибка окна входа Pinterest: {detail}"))
    }
}

pub fn is_pinterest_cookie_domain(domain: Option<&str>) -> bool {
    let Some(raw) = domain.map(str::trim) else {
        return true;
    };
    if raw.is_empty() {
        return true;
    }
    let normalized = raw.trim_start_matches('.').to_ascii_lowercase();
    normalized == "pinterest.com"
        || normalized.ends_with(".pinterest.com")
        || normalized.starts_with("pinterest.")
        || normalized.contains(".pinterest.")
}

fn cookie_domain_specificity(domain: Option<&str>, path: Option<&str>) -> (u8, usize, usize) {
    let norm = domain
        .map(str::trim)
        .unwrap_or_default()
        .trim_start_matches('.')
        .to_ascii_lowercase();
    let host_rank = if norm == "www.pinterest.com" {
        3
    } else if norm == "pinterest.com" {
        2
    } else if !norm.is_empty() {
        1
    } else {
        0
    };
    let path_len = path.map(str::trim).map_or(0, str::len);
    (host_rank, norm.len(), path_len)
}

pub fn cookie_header_from_webview_cookies<'a>(
    cookies: impl IntoIterator<Item = WebViewCookieRecord<'a>>,
) -> Option<NormalizedCookie> {
    let mut best_by_name: Vec<(String, String, (u8, usize, usize))> = Vec::new();

    for cookie in cookies {
        let name = cookie.name.trim();
        let value = cookie.value.trim();
        if name.is_empty()
            || value.is_empty()
            || name
                .chars()
                .any(|c| c.is_control() || c.is_whitespace() || matches!(c, '=' | ';'))
            || value.chars().any(|c| c.is_control())
        {
            continue;
        }
        if !is_pinterest_cookie_domain(cookie.domain) {
            continue;
        }
        let rank = cookie_domain_specificity(cookie.domain, cookie.path);
        if let Some(existing) = best_by_name
            .iter_mut()
            .find(|(existing_name, _, _)| existing_name.eq_ignore_ascii_case(name))
        {
            if rank >= existing.2 {
                existing.0 = name.to_string();
                existing.1 = value.to_string();
                existing.2 = rank;
            }
        } else {
            best_by_name.push((name.to_string(), value.to_string(), rank));
        }
    }

    if best_by_name.is_empty() {
        return None;
    }

    let mut has_csrf = false;
    let mut has_sess = false;
    let mut seen = HashSet::new();
    let mut pairs = Vec::with_capacity(best_by_name.len());
    for (name, value, _) in best_by_name {
        let lower = name.to_ascii_lowercase();
        if lower == "csrftoken" && !value.trim().trim_matches('"').trim().is_empty() {
            has_csrf = true;
        } else if name == "_pinterest_sess" && !value.trim().trim_matches('"').trim().is_empty() {
            has_sess = true;
        }
        if seen.insert(lower) {
            pairs.push(format!("{name}={value}"));
        }
    }

    if !has_csrf || !has_sess {
        return None;
    }

    let header = pairs.join("; ");
    parse_and_normalize_cookie(&header).ok()
}

pub fn extract_normalized_cookie_from_wry(
    cookies: &[wry::cookie::Cookie<'static>],
) -> Option<NormalizedCookie> {
    cookie_header_from_webview_cookies(cookies.iter().map(|cookie| WebViewCookieRecord {
        name: cookie.name(),
        value: cookie.value(),
        domain: cookie.domain(),
        path: cookie.path(),
        http_only: cookie.http_only().unwrap_or(false),
        secure: cookie.secure().unwrap_or(false),
    }))
}

pub fn should_attempt_cookie_verification(
    candidate_header: &str,
    last_failed_header: Option<&str>,
    page_reloaded_since_fail: bool,
    elapsed_since_fail_ms: u128,
) -> bool {
    match last_failed_header {
        None => true,
        Some(prev) if prev != candidate_header => true,
        Some(_) => page_reloaded_since_fail && elapsed_since_fail_ms >= 2500,
    }
}

async fn verify_webview_cookie_session(
    normalized: NormalizedCookie,
    cache: AppCache,
) -> std::result::Result<VerifiedWebViewSession, String> {
    let client = PinterestClient::new(String::new(), normalized.header.clone(), cache)
        .map_err(|e| format!("Ошибка инициализации HTTP-клиента: {e}"))?;
    let (username, boards) = client
        .verify_session_and_boards(None)
        .await
        .map_err(|e| format!("{e}"))?;
    Ok(VerifiedWebViewSession {
        normalized,
        username,
        boards,
    })
}

pub fn is_webview_auth_subprocess_args(args: &[String]) -> bool {
    args.iter().skip(1).any(|arg| arg == WEBVIEW_AUTH_ARG)
}

pub fn maybe_run_webview_auth_subprocess() -> Option<i32> {
    let args: Vec<String> = std::env::args().collect();
    if !is_webview_auth_subprocess_args(&args) {
        return None;
    }
    Some(run_standalone_webview_auth_process())
}

#[cfg(target_os = "linux")]
fn run_standalone_webview_auth_process() -> i32 {
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::sync::{Arc, mpsc};
    use std::time::{Duration, Instant};
    use tao::event::{Event, WindowEvent};
    use tao::event_loop::{ControlFlow, EventLoop};
    use tao::platform::unix::WindowExtUnix;
    use tao::window::WindowBuilder;
    use wry::{NewWindowResponse, PageLoadEvent, WebViewBuilder, WebViewBuilderExtUnix};

    let rt = match tokio::runtime::Runtime::new() {
        Ok(rt) => rt,
        Err(err) => {
            println!(
                "{}",
                encode_webview_auth_wire_message(&WebViewAuthWireMessage::Error {
                    message: format!("Не удалось запустить async runtime: {err}"),
                })
            );
            return 1;
        }
    };

    let event_loop = EventLoop::new();
    let window = match WindowBuilder::new()
        .with_title(WEBVIEW_AUTH_WINDOW_TITLE)
        .with_inner_size(tao::dpi::LogicalSize::new(
            WEBVIEW_AUTH_WINDOW_WIDTH as f64,
            WEBVIEW_AUTH_WINDOW_HEIGHT as f64,
        ))
        .build(&event_loop)
    {
        Ok(window) => window,
        Err(err) => {
            println!(
                "{}",
                encode_webview_auth_wire_message(&WebViewAuthWireMessage::Error {
                    message: format!("Не удалось создать окно входа: {err}"),
                })
            );
            return 1;
        }
    };

    let page_event = Arc::new(AtomicBool::new(false));
    let page_event_cb = page_event.clone();

    let builder = WebViewBuilder::new()
        .with_url(PINTEREST_LOGIN_URL)
        .with_incognito(true)
        .with_clipboard(true)
        .with_new_window_req_handler(|_, _| NewWindowResponse::Allow)
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                page_event_cb.store(true, Ordering::Release);
            }
        });

    let webview = if let Some(vbox) = window.default_vbox() {
        builder.build_gtk(vbox)
    } else {
        builder.build(&window)
    };

    let webview = match webview {
        Ok(wv) => wv,
        Err(err) => {
            println!(
                "{}",
                encode_webview_auth_wire_message(&WebViewAuthWireMessage::Error {
                    message: format!("Не удалось инициализировать WebKitGTK: {err}"),
                })
            );
            return 1;
        }
    };

    let cache = AppCache::with_root(std::env::temp_dir().join("gpin_webview_auth"));
    let (verify_tx, verify_rx) = mpsc::channel::<std::result::Result<VerifiedWebViewSession, String>>();
    let mut is_verifying = false;
    let mut last_failed_header: Option<String> = None;
    let mut last_fail_at = Instant::now();
    let mut page_reloaded_since_fail = false;
    let mut last_poll = Instant::now() - Duration::from_secs(1);
    let mut emitted = false;

    event_loop.run(move |event, _, control_flow| {
        *control_flow = ControlFlow::WaitUntil(Instant::now() + Duration::from_millis(350));

        match event {
            Event::WindowEvent {
                event: WindowEvent::CloseRequested,
                ..
            } => {
                if !emitted {
                    emitted = true;
                    println!(
                        "{}",
                        encode_webview_auth_wire_message(&WebViewAuthWireMessage::Cancelled)
                    );
                }
                *control_flow = ControlFlow::Exit;
            }
            Event::MainEventsCleared => {
                if emitted {
                    return;
                }

                while let Ok(res) = verify_rx.try_recv() {
                    is_verifying = false;
                    match res {
                        Ok(verified) => {
                            emitted = true;
                            println!(
                                "{}",
                                encode_webview_auth_wire_message(
                                    &WebViewAuthWireMessage::Authenticated {
                                        cookie_header: verified.normalized.header,
                                        username: verified.username,
                                        boards: verified.boards,
                                    }
                                )
                            );
                            *control_flow = ControlFlow::Exit;
                            return;
                        }
                        Err(_) => {
                            last_fail_at = Instant::now();
                            page_reloaded_since_fail = false;
                        }
                    }
                }

                if page_event.swap(false, Ordering::AcqRel) {
                    page_reloaded_since_fail = true;
                    last_poll = Instant::now() - Duration::from_secs(1);
                }

                if !is_verifying && last_poll.elapsed() >= Duration::from_millis(450) {
                    last_poll = Instant::now();
                    if let Ok(cookies) = webview.cookies() {
                        if let Some(norm) = extract_normalized_cookie_from_wry(&cookies) {
                            if should_attempt_cookie_verification(
                                &norm.header,
                                last_failed_header.as_deref(),
                                page_reloaded_since_fail,
                                last_fail_at.elapsed().as_millis(),
                            ) {
                                is_verifying = true;
                                last_failed_header = Some(norm.header.clone());
                                page_reloaded_since_fail = false;
                                let tx = verify_tx.clone();
                                let cache_clone = cache.clone();
                                rt.spawn(async move {
                                    let outcome = verify_webview_cookie_session(norm, cache_clone).await;
                                    let _ = tx.send(outcome);
                                });
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    });
}

#[cfg(not(target_os = "linux"))]
fn run_standalone_webview_auth_process() -> i32 {
    println!(
        "{}",
        encode_webview_auth_wire_message(&WebViewAuthWireMessage::Error {
            message: "Отдельный WebView-процесс используется только на Linux.".into(),
        })
    );
    1
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
mod desktop_inprocess {
    use super::*;
    use crate::app_icon::load_window_icon;
    use gpui_kit::component::ActiveTheme as _;
    use gpui_kit::*;
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::{Duration, Instant};
    use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

    enum WebViewAuthWindowContent {
        Ready {
            webview: WebView,
            #[cfg(target_os = "macos")]
            native_view: Option<NativeView>,
            finished: Arc<AtomicBool>,
        },
        Failed,
    }

    struct WebViewAuthWindowView {
        content: WebViewAuthWindowContent,
    }

    impl Render for WebViewAuthWindowView {
        fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
            match &self.content {
                WebViewAuthWindowContent::Ready {
                    #[cfg(target_os = "macos")]
                    native_view,
                    ..
                } => {
                    #[cfg(target_os = "macos")]
                    if let Some(native_view) = native_view.clone() {
                        return div().size_full().child(native_view).into_any_element();
                    }
                    div()
                        .size_full()
                        .bg(cx.theme().background)
                        .into_any_element()
                }
                WebViewAuthWindowContent::Failed => {
                    div().size_full().bg(cx.theme().background).into_any_element()
                }
            }
        }
    }

    #[cfg(target_os = "macos")]
    fn build_webview_and_native_view(
        builder: WebViewBuilder<'_>,
        window: &mut Window,
        cx: &mut App,
    ) -> anyhow::Result<(WebView, Option<NativeView>)> {
        use objc2::rc::Retained;
        use objc2_app_kit::NSView;
        use std::ffi::c_void;
        use std::ptr::NonNull;
        use wry::WebViewExtMacOS;

        let webview = builder
            .build_as_child(window)
            .map_err(|e| anyhow::anyhow!("{e}"))?;
        let wk_webview = webview.webview();
        let ns_view_ptr = Retained::as_ptr(&wk_webview) as *mut NSView;
        // Remove WKWebView from its temporary GPUI contentView parent before handing it to
        // gpui::NativeView::new (which requires no superview and owns its layout, focus & clip).
        unsafe {
            (&*ns_view_ptr).removeFromSuperview();
        }
        let native_view = unsafe {
            let ptr = NonNull::new(ns_view_ptr.cast::<c_void>())
                .ok_or_else(|| anyhow::anyhow!("Null WKWebView pointer"))?;
            NativeView::new(ptr, window, cx)?
        };
        window.focus(&native_view.focus_handle(cx), cx);
        Ok((webview, Some(native_view)))
    }

    #[cfg(target_os = "windows")]
    fn build_webview_and_native_view(
        builder: WebViewBuilder<'_>,
        window: &mut Window,
        _cx: &mut App,
    ) -> anyhow::Result<(WebView,)> {
        let webview = builder.build(window).map_err(|e| anyhow::anyhow!("{e}"))?;
        let _ = webview.focus();
        Ok((webview,))
    }

    pub fn open_webview_auth_window<FOpened, FFinish>(
        rt: tokio::runtime::Handle,
        cache: AppCache,
        cancel_requested: Arc<AtomicBool>,
        cx: &mut App,
        on_opened: FOpened,
        on_finish: FFinish,
    ) where
        FOpened: FnOnce(AnyWindowHandle, &mut App) + 'static,
        FFinish: Fn(WebViewAuthEvent, &mut App) + 'static,
    {
        let on_finish = Rc::new(RefCell::new(Some(on_finish)));
        let finished = Arc::new(AtomicBool::new(false));
        let bounds = Bounds::centered(
            None,
            size(
                px(WEBVIEW_AUTH_WINDOW_WIDTH),
                px(WEBVIEW_AUTH_WINDOW_HEIGHT),
            ),
            cx,
        );

        let notify_err_fallback = on_finish.clone();
        let finished_err_fallback = finished.clone();

        let task = gpui_kit::open_window(
            WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                window_min_size: Some(size(px(360.0), px(520.0))),
                titlebar: Some(TitlebarOptions {
                    title: Some(WEBVIEW_AUTH_WINDOW_TITLE.into()),
                    appears_transparent: false,
                    ..Default::default()
                }),
                icon: load_window_icon(),
                focus: true,
                show: true,
                is_resizable: true,
                ..Default::default()
            },
            cx,
            move |window, cx| {
                let on_finish_cb = on_finish.clone();
                let finished_cb = finished.clone();

                let notify_finish = Rc::new(move |event: WebViewAuthEvent, cx: &mut App| {
                    if finished_cb.swap(true, Ordering::AcqRel) {
                        return;
                    }
                    if let Some(cb) = on_finish_cb.borrow_mut().take() {
                        cb(event, cx);
                    }
                });

                let page_signal = Arc::new(AtomicBool::new(false));
                let page_signal_cb = page_signal.clone();

                let builder = WebViewBuilder::new()
                    .with_url(PINTEREST_LOGIN_URL)
                    .with_incognito(true)
                    .with_clipboard(true)
                    .with_new_window_req_handler(|_, _| NewWindowResponse::Allow)
                    .with_on_page_load_handler(move |event, _| {
                        if matches!(event, PageLoadEvent::Finished) {
                            page_signal_cb.store(true, Ordering::Release);
                        }
                    });

                let built = build_webview_and_native_view(builder, window, cx);
                let webview_pair = match built {
                    Ok(pair) => pair,
                    Err(err) => {
                        let msg = format!("Не удалось открыть встроенный браузер: {err}");
                        notify_finish(WebViewAuthEvent::Error(msg), cx);
                        let close_win = window.window_handle();
                        cx.defer(move |cx| {
                            let _ = close_win.update(cx, |_, window, _| window.remove_window());
                        });
                        return cx.new(|_| WebViewAuthWindowView {
                            content: WebViewAuthWindowContent::Failed,
                        });
                    }
                };

                #[cfg(target_os = "macos")]
                let (webview, native_view) = webview_pair;
                #[cfg(target_os = "windows")]
                let (webview,) = webview_pair;

                let notify_on_close = notify_finish.clone();
                let finished_close = finished.clone();
                window.on_window_should_close(cx, move |_window, cx| {
                    if !finished_close.load(Ordering::Acquire) {
                        notify_on_close(WebViewAuthEvent::Cancelled, cx);
                    }
                    true
                });

                let notify_poll = notify_finish;
                let finished_poll = finished.clone();
                let cancel_poll = cancel_requested;

                cx.new(|cx| {
                    cx.spawn_in(window, async move |this, cx| {
                        let mut last_failed_header: Option<String> = None;
                        let mut last_fail_at = Instant::now();
                        let mut page_reloaded_since_fail = false;

                        loop {
                            cx.background_executor()
                                .timer(Duration::from_millis(450))
                                .await;

                            if finished_poll.load(Ordering::Acquire) {
                                break;
                            }
                            if cancel_poll.load(Ordering::Acquire) {
                                let _ = this.update_in(cx, |_, window, cx| {
                                    notify_poll(WebViewAuthEvent::Cancelled, cx);
                                    window.remove_window();
                                });
                                break;
                            }

                            if page_signal.swap(false, Ordering::AcqRel) {
                                page_reloaded_since_fail = true;
                            }

                            enum PollStep {
                                Continue,
                                Verify(NormalizedCookie),
                                Stop,
                            }

                            let step = this.update_in(cx, |view: &mut WebViewAuthWindowView, window, cx| {
                                let WebViewAuthWindowContent::Ready {
                                    webview,
                                    finished,
                                    ..
                                } = &view.content
                                else {
                                    return PollStep::Stop;
                                };
                                if finished.load(Ordering::Acquire) {
                                    return PollStep::Stop;
                                }
                                match webview.cookies() {
                                    Ok(cookies) => {
                                        if let Some(norm) =
                                            extract_normalized_cookie_from_wry(&cookies)
                                        {
                                            if should_attempt_cookie_verification(
                                                &norm.header,
                                                last_failed_header.as_deref(),
                                                page_reloaded_since_fail,
                                                last_fail_at.elapsed().as_millis(),
                                            ) {
                                                return PollStep::Verify(norm);
                                            }
                                        }
                                        PollStep::Continue
                                    }
                                    Err(err) => {
                                        let msg = format!(
                                            "Не удалось прочитать cookie из браузера: {err}"
                                        );
                                        notify_poll(WebViewAuthEvent::Error(msg), cx);
                                        window.remove_window();
                                        PollStep::Stop
                                    }
                                }
                            });

                            match step {
                                Ok(PollStep::Stop) | Err(_) => break,
                                Ok(PollStep::Continue) => {}
                                Ok(PollStep::Verify(norm)) => {
                                    let attempted_header = norm.header.clone();
                                    let cache_clone = cache.clone();
                                    let verify_task = rt.spawn(async move {
                                        verify_webview_cookie_session(norm, cache_clone).await
                                    });
                                    match verify_task.await {
                                        Ok(Ok(verified)) => {
                                            let _ = this.update_in(cx, |_, window, cx| {
                                                notify_poll(
                                                    WebViewAuthEvent::Authenticated(verified),
                                                    cx,
                                                );
                                                window.remove_window();
                                            });
                                            break;
                                        }
                                        Ok(Err(_)) | Err(_) => {
                                            last_failed_header = Some(attempted_header);
                                            last_fail_at = Instant::now();
                                            page_reloaded_since_fail = false;
                                        }
                                    }
                                }
                            }
                        }
                    })
                    .detach();

                    WebViewAuthWindowView {
                        content: WebViewAuthWindowContent::Ready {
                            webview,
                            #[cfg(target_os = "macos")]
                            native_view,
                            finished,
                        },
                    }
                })
            },
        );

        cx.spawn(async move |cx| match task.await {
            Ok((handle, _)) => {
                cx.update(|cx| on_opened(handle, cx));
            }
            Err(err) => {
                cx.update(|cx| {
                    if !finished_err_fallback.swap(true, Ordering::AcqRel) {
                        if let Some(cb) = notify_err_fallback.borrow_mut().take() {
                            cb(
                                WebViewAuthEvent::Error(format!(
                                    "Не удалось открыть окно авторизации: {err}"
                                )),
                                cx,
                            );
                        }
                    }
                });
            }
        })
        .detach();
    }
}

#[derive(Clone)]
pub struct WebViewAuthSessionHandle {
    cancel_requested: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub window: Option<gpui_kit::AnyWindowHandle>,
}

impl WebViewAuthSessionHandle {
    pub fn cancel(&self, cx: &mut gpui_kit::App) {
        self.cancel_requested
            .store(true, std::sync::atomic::Ordering::Release);
        if let Some(handle) = self.window {
            let _ = handle.update(cx, |_, window, _| {
                window.remove_window();
            });
        }
    }
}

pub fn start_webview_auth<FOpened, FFinish>(
    rt: &tokio::runtime::Handle,
    cache: &AppCache,
    cx: &mut gpui_kit::App,
    on_opened: FOpened,
    on_finish: FFinish,
) -> WebViewAuthSessionHandle
where
    FOpened: FnOnce(gpui_kit::AnyWindowHandle, &mut gpui_kit::App) + 'static,
    FFinish: Fn(WebViewAuthEvent, &mut gpui_kit::App) + 'static,
{
    let cancel_requested = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let handle = WebViewAuthSessionHandle {
        cancel_requested: cancel_requested.clone(),
        window: None,
    };

    #[cfg(any(target_os = "macos", target_os = "windows"))]
    {
        desktop_inprocess::open_webview_auth_window(
            rt.clone(),
            cache.clone(),
            cancel_requested,
            cx,
            on_opened,
            on_finish,
        );
        handle
    }

    #[cfg(not(any(target_os = "macos", target_os = "windows")))]
    {
        let _ = cache;
        let _ = on_opened;
        let exe = match std::env::current_exe() {
            Ok(path) => path,
            Err(err) => {
                on_finish(
                    WebViewAuthEvent::Error(format!(
                        "Не удалось определить путь к бинарнику: {err}"
                    )),
                    cx,
                );
                return handle;
            }
        };

        let rt = rt.clone();
        cx.spawn(async move |cx| {
            let result = rt
                .spawn(async move {
                    let mut child = match tokio::process::Command::new(exe)
                        .arg(WEBVIEW_AUTH_ARG)
                        .stdout(std::process::Stdio::piped())
                        .stderr(std::process::Stdio::piped())
                        .spawn()
                    {
                        Ok(child) => child,
                        Err(err) => {
                            return WebViewAuthEvent::Error(format!(
                                "Не удалось запустить окно входа Pinterest: {err}"
                            ));
                        }
                    };

                    let mut stdout = child.stdout.take();
                    let mut stderr = child.stderr.take();
                    let status = loop {
                        if cancel_requested.load(std::sync::atomic::Ordering::Acquire) {
                            let _ = child.kill().await;
                            return WebViewAuthEvent::Cancelled;
                        }
                        match child.try_wait() {
                            Ok(Some(status)) => break Ok(status),
                            Ok(None) => {
                                tokio::time::sleep(std::time::Duration::from_millis(120)).await;
                            }
                            Err(err) => break Err(err),
                        }
                    };

                    match status {
                        Ok(status) => {
                            let mut stdout_buf = Vec::new();
                            let mut stderr_buf = Vec::new();
                            if let Some(ref mut out) = stdout {
                                let _ = tokio::io::AsyncReadExt::read_to_end(out, &mut stdout_buf)
                                    .await;
                            }
                            if let Some(ref mut err) = stderr {
                                let _ = tokio::io::AsyncReadExt::read_to_end(err, &mut stderr_buf)
                                    .await;
                            }
                            decode_webview_auth_subprocess_output(
                                &String::from_utf8_lossy(&stdout_buf),
                                &String::from_utf8_lossy(&stderr_buf),
                                status.success(),
                            )
                        }
                        Err(err) => WebViewAuthEvent::Error(format!(
                            "Не удалось дождаться завершения окна входа Pinterest: {err}"
                        )),
                    }
                })
                .await;

            let event = match result {
                Ok(ev) => ev,
                Err(err) => WebViewAuthEvent::Error(format!(
                    "Сбой ожидания окна входа Pinterest: {err}"
                )),
            };
            cx.update(|cx| on_finish(event, cx));
        })
        .detach();

        handle
    }
}
