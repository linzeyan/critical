#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod bridge;
mod paint;
mod theme;

use std::rc::Rc;

use critical_core::SiteId;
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
    cx.open_window(options, |window, cx| {
        window.set_window_title("臨界 Critical");
        cx.new(|_| bridge::Bridge::new(SiteId::Creek))
    })
    .detach_and_log_err(cx);
}

fn main() {
    gpui::Application::with_platform(platform()).run(|cx| {
        gpui_component::init(cx);
        theme::install(cx);
        cx.on_window_closed(|cx, _| cx.quit()).detach();
        open(cx);
        cx.activate(true);
    });
}

#[cfg(test)]
mod tests;
