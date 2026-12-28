use super::{
    WEBVIEW_AUTH_ARG, WebViewAuthEvent, WebViewAuthWireMessage, parse_and_normalize_cookie,
};
#[cfg(target_os = "linux")]
use super::{
    PINTEREST_LOGIN_URL, WEBVIEW_AUTH_WINDOW_HEIGHT, WEBVIEW_AUTH_WINDOW_TITLE,
    WEBVIEW_AUTH_WINDOW_WIDTH,
    cookies::{extract_normalized_cookie_from_wry, should_attempt_cookie_verification},
    verify_webview_cookie_session,
};
#[cfg(target_os = "linux")]
use crate::cache::AppCache;

const AUTH_RESULT_PREFIX: &str = "GPIN_WEBVIEW_AUTH:";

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
                Ok(normalized) => {
                    Some(WebViewAuthEvent::Authenticated(super::VerifiedWebViewSession {
                        normalized,
                        username: trimmed_user,
                        boards,
                    }))
                }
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
    let (verify_tx, verify_rx) =
        mpsc::channel::<std::result::Result<super::VerifiedWebViewSession, String>>();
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
                                    let outcome =
                                        verify_webview_cookie_session(norm, cache_clone).await;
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
