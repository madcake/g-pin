use gpin::app_icon::{APP_ICON_PNG, apply_macos_dock_icon, load_window_icon};
use gpin::state::*;
use gpin::ui::dock_panels::{WORKSPACE_WINDOW_MIN_HEIGHT, WORKSPACE_WINDOW_MIN_WIDTH};
use gpui_kit::*;

fn main() {
    if let Some(exit_code) = gpin::auth_webview::maybe_run_webview_auth_subprocess() {
        std::process::exit(exit_code);
    }

    let rt = Box::leak(Box::new(
        tokio::runtime::Runtime::new().expect("Не удалось запустить Tokio runtime"),
    ));
    let rt_handle = rt.handle().clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(move |cx: &mut App| {
            gpui_kit::init(cx);
            apply_macos_dock_icon(APP_ICON_PNG);

            cx.bind_keys([
                KeyBinding::new("cmd-q", Quit, None),
                KeyBinding::new("ctrl-q", Quit, None),
                KeyBinding::new("down", MoveDown, Some("PinterestViewer")),
                KeyBinding::new("up", MoveUp, Some("PinterestViewer")),
                KeyBinding::new("cmd-w", CloseTab, Some("PinterestViewer")),
                KeyBinding::new("ctrl-w", CloseTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-shift-w", CloseAllTabs, Some("PinterestViewer")),
                KeyBinding::new("ctrl-shift-w", CloseAllTabs, Some("PinterestViewer")),
                KeyBinding::new("cmd-shift-t", ReopenClosedTab, Some("PinterestViewer")),
                KeyBinding::new("ctrl-shift-t", ReopenClosedTab, Some("PinterestViewer")),
                KeyBinding::new("ctrl-tab", NextTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-shift-]", NextTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-alt-right", NextTab, Some("PinterestViewer")),
                KeyBinding::new("ctrl-shift-tab", PrevTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-shift-[", PrevTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-alt-left", PrevTab, Some("PinterestViewer")),
                KeyBinding::new("cmd-1", SelectTab1, Some("PinterestViewer")),
                KeyBinding::new("ctrl-1", SelectTab1, Some("PinterestViewer")),
                KeyBinding::new("cmd-2", SelectTab2, Some("PinterestViewer")),
                KeyBinding::new("ctrl-2", SelectTab2, Some("PinterestViewer")),
                KeyBinding::new("cmd-3", SelectTab3, Some("PinterestViewer")),
                KeyBinding::new("ctrl-3", SelectTab3, Some("PinterestViewer")),
                KeyBinding::new("cmd-4", SelectTab4, Some("PinterestViewer")),
                KeyBinding::new("ctrl-4", SelectTab4, Some("PinterestViewer")),
                KeyBinding::new("cmd-5", SelectTab5, Some("PinterestViewer")),
                KeyBinding::new("ctrl-5", SelectTab5, Some("PinterestViewer")),
                KeyBinding::new("cmd-6", SelectTab6, Some("PinterestViewer")),
                KeyBinding::new("ctrl-6", SelectTab6, Some("PinterestViewer")),
                KeyBinding::new("cmd-7", SelectTab7, Some("PinterestViewer")),
                KeyBinding::new("ctrl-7", SelectTab7, Some("PinterestViewer")),
                KeyBinding::new("cmd-8", SelectTab8, Some("PinterestViewer")),
                KeyBinding::new("ctrl-8", SelectTab8, Some("PinterestViewer")),
                KeyBinding::new("cmd-9", SelectTabLast, Some("PinterestViewer")),
                KeyBinding::new("ctrl-9", SelectTabLast, Some("PinterestViewer")),
                KeyBinding::new("cmd-r", RefreshBoard, Some("PinterestViewer")),
                KeyBinding::new("f5", RefreshBoard, Some("PinterestViewer")),
                KeyBinding::new("escape", EscapePressed, Some("PinterestViewer")),
            ]);

            let bounds = Bounds::centered(None, size(px(1400.0), px(900.0)), cx);
            gpui_kit::open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(
                        px(WORKSPACE_WINDOW_MIN_WIDTH),
                        px(WORKSPACE_WINDOW_MIN_HEIGHT),
                    )),
                    titlebar: Some(TitlebarOptions {
                        title: Some("gPin".into()),
                        ..Default::default()
                    }),
                    icon: load_window_icon(),
                    ..Default::default()
                },
                cx,
                move |window, cx| {
                    cx.new(|cx| {
                        let app = PinterestApp::new(rt_handle.clone(), window, cx);
                        window.focus(&app.focus_handle, cx);
                        app
                    })
                },
            )
            .detach_and_log_err(cx);
        });
}
