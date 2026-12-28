mod cookies;
mod desktop;
mod subprocess;

pub use cookies::{
    WebViewCookieRecord, cookie_header_from_webview_cookies, extract_normalized_cookie_from_wry,
    is_pinterest_cookie_domain, should_attempt_cookie_verification,
};
pub use subprocess::{
    decode_webview_auth_subprocess_output, decode_webview_auth_wire_message,
    encode_webview_auth_wire_message, is_webview_auth_subprocess_args,
    maybe_run_webview_auth_subprocess,
};

use crate::api::PinterestClient;
use crate::cache::AppCache;
use crate::models::Board;
use crate::state::auth::{NormalizedCookie, parse_and_normalize_cookie};
use serde::{Deserialize, Serialize};

pub const PINTEREST_LOGIN_URL: &str = "https://www.pinterest.com/login/";
pub const WEBVIEW_AUTH_ARG: &str = "--webview-auth";
pub const WEBVIEW_AUTH_WINDOW_TITLE: &str = "Вход в Pinterest";
pub const WEBVIEW_AUTH_WINDOW_WIDTH: f32 = 460.0;
pub const WEBVIEW_AUTH_WINDOW_HEIGHT: f32 = 700.0;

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

pub(super) async fn verify_webview_cookie_session(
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
        desktop::open_webview_auth_window(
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
