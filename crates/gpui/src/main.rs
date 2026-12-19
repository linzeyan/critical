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

use std::rc::Rc;

use critical_core::session::Session;
use critical_core::store::persistence_path;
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

fn open(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1360.), px(840.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        window_min_size: Some(size(px(980.), px(620.))),
        app_id: Some("critical-gpui".into()),
        ..Default::default()
    };
    let path = persistence_path();
    let store = path.as_deref().map(persist::load).unwrap_or_default();
    let mut session = Session::new(store);
    if let Some(shared) = std::env::args().nth(1) {
        session.import(&shared);
    }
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
