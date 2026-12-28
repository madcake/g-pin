#[cfg(any(target_os = "macos", target_os = "windows"))]
use super::cookies::{extract_normalized_cookie_from_wry, should_attempt_cookie_verification};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use super::{
    PINTEREST_LOGIN_URL, WEBVIEW_AUTH_WINDOW_HEIGHT, WEBVIEW_AUTH_WINDOW_TITLE,
    WEBVIEW_AUTH_WINDOW_WIDTH, WebViewAuthEvent, verify_webview_cookie_session,
};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::app_icon::load_window_icon;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::cache::AppCache;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use crate::state::auth::NormalizedCookie;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use gpui_kit::component::ActiveTheme as _;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use gpui_kit::*;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::cell::RefCell;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::rc::Rc;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::sync::Arc;
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::sync::atomic::{AtomicBool, Ordering};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use std::time::{Duration, Instant};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use wry::{NewWindowResponse, PageLoadEvent, WebView, WebViewBuilder};

#[cfg(any(target_os = "macos", target_os = "windows"))]
enum WebViewAuthWindowContent {
    Ready {
        webview: WebView,
        #[cfg(target_os = "macos")]
        native_view: Option<NativeView>,
        finished: Arc<AtomicBool>,
    },
    Failed,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
struct WebViewAuthWindowView {
    content: WebViewAuthWindowContent,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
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
                div().size_full().bg(cx.theme().background).into_any_element()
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

#[cfg(any(target_os = "macos", target_os = "windows"))]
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
                                webview, finished, ..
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
