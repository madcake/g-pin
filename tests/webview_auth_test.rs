use grab_pinterest::auth_webview::{
    WebViewAuthEvent, WebViewAuthWireMessage, WebViewCookieRecord,
    cookie_header_from_webview_cookies, decode_webview_auth_subprocess_output,
    decode_webview_auth_wire_message, encode_webview_auth_wire_message,
    is_pinterest_cookie_domain, is_webview_auth_subprocess_args, should_attempt_cookie_verification,
};
use grab_pinterest::models::Board;
use grab_pinterest::state::auth::{
    manual_auth_toggle_label, should_show_auth_form, validate_login_credentials,
    webview_login_button_label,
};

#[test]
fn pinterest_cookie_domain_filter_accepts_only_pinterest_hosts() {
    assert!(is_pinterest_cookie_domain(None));
    assert!(is_pinterest_cookie_domain(Some("")));
    assert!(is_pinterest_cookie_domain(Some("  ")));
    assert!(is_pinterest_cookie_domain(Some(".pinterest.com")));
    assert!(is_pinterest_cookie_domain(Some("pinterest.com")));
    assert!(is_pinterest_cookie_domain(Some("www.pinterest.com")));
    assert!(is_pinterest_cookie_domain(Some(".ru.pinterest.com")));
    assert!(is_pinterest_cookie_domain(Some("pinterest.co.uk")));

    assert!(!is_pinterest_cookie_domain(Some("accounts.google.com")));
    assert!(!is_pinterest_cookie_domain(Some(".google.com")));
    assert!(!is_pinterest_cookie_domain(Some("appleid.apple.com")));
    assert!(!is_pinterest_cookie_domain(Some("evilpinterest.com")));
    assert!(!is_pinterest_cookie_domain(Some("not-pinterest.org")));
}

#[test]
fn webview_cookie_extraction_filters_third_party_and_requires_session_cookies() {
    // Без _pinterest_sess возвращается None
    let only_csrf = [WebViewCookieRecord {
        name: "csrftoken",
        value: "csrf123",
        domain: Some(".pinterest.com"),
        path: Some("/"),
        http_only: false,
        secure: true,
    }];
    assert!(cookie_header_from_webview_cookies(only_csrf).is_none());

    // Пустой _pinterest_sess игнорируется
    let empty_sess = [
        WebViewCookieRecord {
            name: "csrftoken",
            value: "csrf123",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: false,
            secure: true,
        },
        WebViewCookieRecord {
            name: "_pinterest_sess",
            value: "   ",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: true,
            secure: true,
        },
    ];
    assert!(cookie_header_from_webview_cookies(empty_sess).is_none());

    // Чужой _pinterest_sess с левого домена игнорируется
    let foreign_domain = [
        WebViewCookieRecord {
            name: "csrftoken",
            value: "csrf123",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: false,
            secure: true,
        },
        WebViewCookieRecord {
            name: "_pinterest_sess",
            value: "forged_sess",
            domain: Some("evilpinterest.com"),
            path: Some("/"),
            http_only: true,
            secure: true,
        },
    ];
    assert!(cookie_header_from_webview_cookies(foreign_domain).is_none());
}

#[test]
fn webview_cookie_extraction_prefers_most_specific_pinterest_host_and_path() {
    let cookies = [
        WebViewCookieRecord {
            name: "csrftoken",
            value: "old_root_csrf",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: false,
            secure: true,
        },
        WebViewCookieRecord {
            name: "csrftoken",
            value: "preferred_www_csrf",
            domain: Some("www.pinterest.com"),
            path: Some("/"),
            http_only: false,
            secure: true,
        },
        WebViewCookieRecord {
            name: "_pinterest_sess",
            value: "real_session_token",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: true,
            secure: true,
        },
        WebViewCookieRecord {
            name: "SID",
            value: "google_oauth_cookie",
            domain: Some(".google.com"),
            path: Some("/"),
            http_only: true,
            secure: true,
        },
        WebViewCookieRecord {
            name: "broken\nname",
            value: "ignored",
            domain: Some(".pinterest.com"),
            path: Some("/"),
            http_only: false,
            secure: false,
        },
    ];

    let normalized = cookie_header_from_webview_cookies(cookies)
        .expect("valid pinterest cookies should normalize");
    assert_eq!(normalized.csrf_token, "preferred_www_csrf");
    assert_eq!(normalized.pinterest_sess, "real_session_token");
    assert!(!normalized.header.contains("google_oauth_cookie"));
    assert!(!normalized.header.contains("old_root_csrf"));
    assert!(normalized.header.contains("csrftoken=preferred_www_csrf"));
    assert!(normalized.header.contains("_pinterest_sess=real_session_token"));
}

#[test]
fn wire_message_roundtrips_authenticated_cancelled_and_error() {
    let boards = vec![Board {
        id: "b1".into(),
        name: "References".into(),
        pin_count: 18,
        section_count: 2,
        owner_username: Some("designer".into()),
    }];
    let line = encode_webview_auth_wire_message(&WebViewAuthWireMessage::Authenticated {
        cookie_header: "csrftoken=abc; _pinterest_sess=xyz".into(),
        username: " @designer ".into(),
        boards: boards.clone(),
    });
    match decode_webview_auth_wire_message(&line) {
        Some(WebViewAuthEvent::Authenticated(session)) => {
            assert_eq!(session.username, "designer");
            assert_eq!(session.normalized.csrf_token, "abc");
            assert_eq!(session.normalized.pinterest_sess, "xyz");
            assert_eq!(session.boards, boards);
        }
        other => panic!("unexpected decoded event: {other:?}"),
    }

    let cancel_line = encode_webview_auth_wire_message(&WebViewAuthWireMessage::Cancelled);
    assert_eq!(
        decode_webview_auth_wire_message(&cancel_line),
        Some(WebViewAuthEvent::Cancelled)
    );

    let err_line = encode_webview_auth_wire_message(&WebViewAuthWireMessage::Error {
        message: "Browser failed".into(),
    });
    assert_eq!(
        decode_webview_auth_wire_message(&err_line),
        Some(WebViewAuthEvent::Error("Browser failed".into()))
    );

    assert!(decode_webview_auth_wire_message("some random webkit log line").is_none());
    assert!(matches!(
        decode_webview_auth_wire_message("GRAB_PINTEREST_WEBVIEW_AUTH:{not_json"),
        Some(WebViewAuthEvent::Error(_))
    ));
}

#[test]
fn subprocess_output_decoder_handles_noise_empty_user_and_failures() {
    let ok_line = encode_webview_auth_wire_message(&WebViewAuthWireMessage::Authenticated {
        cookie_header: "csrftoken=tok1; _pinterest_sess=sess1".into(),
        username: "alice".into(),
        boards: vec![],
    });
    let noisy_stdout = format!("Gtk-Message: warning\n{ok_line}\n");
    match decode_webview_auth_subprocess_output(&noisy_stdout, "stderr noise", true) {
        WebViewAuthEvent::Authenticated(session) => {
            assert_eq!(session.username, "alice");
            assert_eq!(session.normalized.csrf_token, "tok1");
        }
        other => panic!("expected Authenticated, got {other:?}"),
    }

    assert_eq!(
        decode_webview_auth_subprocess_output("", "", true),
        WebViewAuthEvent::Cancelled
    );

    match decode_webview_auth_subprocess_output("", "first\nfatal webkit error\n", false) {
        WebViewAuthEvent::Error(msg) => {
            assert!(msg.contains("fatal webkit error"), "unexpected msg: {msg}");
        }
        other => panic!("expected Error, got {other:?}"),
    }
}

#[test]
fn verification_throttle_retries_on_changed_cookies_or_page_reload() {
    assert!(should_attempt_cookie_verification("h1", None, false, 0));
    assert!(should_attempt_cookie_verification(
        "h2",
        Some("h1"),
        false,
        100
    ));
    assert!(!should_attempt_cookie_verification(
        "h1",
        Some("h1"),
        false,
        5000
    ));
    assert!(!should_attempt_cookie_verification(
        "h1",
        Some("h1"),
        true,
        1000
    ));
    assert!(should_attempt_cookie_verification(
        "h1",
        Some("h1"),
        true,
        2500
    ));
}

#[test]
fn webview_arg_detection_only_matches_subcommand_flag() {
    assert!(!is_webview_auth_subprocess_args(&[]));
    assert!(!is_webview_auth_subprocess_args(&[
        "grab-pinterest".into()
    ]));
    assert!(!is_webview_auth_subprocess_args(&[
        "--webview-auth".into()
    ]));
    assert!(is_webview_auth_subprocess_args(&[
        "grab-pinterest".into(),
        "--webview-auth".into()
    ]));
}

#[test]
fn fallback_auth_ui_helpers_and_manual_login_validation_remain_intact() {
    assert!(should_show_auth_form(false, false));
    assert!(should_show_auth_form(false, true));
    assert!(should_show_auth_form(true, true));
    assert!(!should_show_auth_form(true, false));

    assert_eq!(
        webview_login_button_label(false, false),
        "Войти через Pinterest"
    );
    assert_eq!(
        webview_login_button_label(true, false),
        "Окно входа открыто..."
    );
    assert_eq!(
        webview_login_button_label(false, true),
        "Проверка входа..."
    );

    assert_eq!(manual_auth_toggle_label(false), "Вручную (Cookie / cURL)");
    assert_eq!(manual_auth_toggle_label(true), "Скрыть ручной вход");

    let (user, cookie) = validate_login_credentials(
        "@backup_user",
        "curl 'https://www.pinterest.com/' -H 'cookie: csrftoken=c1; _pinterest_sess=s1'",
    )
    .expect("manual fallback credentials must stay supported");
    assert_eq!(user.as_deref(), Some("backup_user"));
    assert_eq!(cookie.csrf_token, "c1");
    assert_eq!(cookie.pinterest_sess, "s1");
}
