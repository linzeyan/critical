#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod canvas;
mod demolish;
mod icons;
mod paint;
mod panels;
mod persist;
mod theme;
mod ui;

use std::path::Path;
use std::rc::Rc;

use critical_core::session::Session;
use critical_core::store::{kept_message, persistence_path, set_aside_damaged};
use gpui::{App, AppContext as _, Bounds, TaskExt as _, WindowBounds, WindowOptions, px, size};

fn platform() -> Rc<dyn gpui::Platform> {
    #[cfg(target_os = "macos")]
    return Rc::new(gpui_platform_macos::MacPlatform::new(false));
    #[cfg(target_os = "linux")]
    return gpui_platform_linux::current_platform(false);
    #[cfg(target_os = "windows")]
    return Rc::new(
        gpui_platform_windows::WindowsPlatform::new(false).expect("a Windows platform"),
    );
}

fn start(path: Option<&Path>, shared: Option<&str>) -> Session {
    let kept = path.and_then(set_aside_damaged);
    let mut s = Session::new(path.map(persist::load).unwrap_or_default());
    s.greet(kept.as_deref().map(kept_message), shared);
    s
}

fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1360.), px(840.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(980.), px(620.))),
        app_id: Some("critical-gpui".into()),
        ..Default::default()
    };
    let path = persistence_path();
    let session = start(path.as_deref(), std::env::args().nth(1).as_deref());
    cx.open_window(options, |window, cx| {
        window.set_window_title("臨界 Critical");
        let view = cx.new(|cx| bridge::Bridge::new(session, path, window, cx));
        cx.new(|cx| gpui_component::Root::new(view, window, cx))
    })
    .detach_and_log_err(cx);
}

fn main() {
    gpui::Application::with_platform(platform())
        .with_assets(icons::Icons)
        .run(|cx| {
            gpui_component::init(cx);
            theme::install(cx);
            cx.on_window_closed(|cx, _| cx.quit()).detach();
            open(cx);
            cx.activate(true);
        });
}

#[cfg(test)]
mod tests;
