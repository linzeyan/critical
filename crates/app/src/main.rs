#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod canvas;
mod demolish;
mod paint;
mod panels;
mod store;
mod theme;
#[cfg(all(test, not(target_arch = "wasm32")))]
mod ui_tests;

use app::App;
#[cfg(not(target_arch = "wasm32"))]
use critical_core::store::{kept_message, persistence_path, set_aside_damaged};

#[cfg(not(target_arch = "wasm32"))]
const MIN_SIZE: [f32; 2] = [980.0, 620.0];

#[cfg(not(target_arch = "wasm32"))]
fn icon() -> egui::IconData {
    #[cfg(target_os = "macos")]
    let png = include_bytes!("../assets/icon-mac.png").as_slice();
    #[cfg(not(target_os = "macos"))]
    let png = include_bytes!("../assets/icon.png").as_slice();
    eframe::icon_data::from_png_bytes(png).expect("the embedded icon is a PNG")
}

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result<()> {
    let shared = std::env::args().nth(1);
    let path = persistence_path();
    let kept = path.as_deref().and_then(set_aside_damaged);
    let kept = kept.as_deref().map(kept_message);
    eframe::run_native(
        "critical",
        eframe::NativeOptions {
            viewport: egui::ViewportBuilder::default()
                .with_title("臨界 Critical")
                .with_app_id("critical")
                .with_icon(icon())
                .with_inner_size([1360.0, 840.0])
                .with_min_inner_size(MIN_SIZE),
            persistence_path: path,
            ..Default::default()
        },
        Box::new(|cc| Ok(Box::new(App::new(cc, shared, kept)))),
    )
}

#[cfg(target_arch = "wasm32")]
fn main() {
    use wasm_bindgen::JsCast as _;

    let window = web_sys::window().expect("a browser window");
    let hash = window.location().hash().unwrap_or_default();
    let shared = hash.contains("d=").then_some(hash);
    if shared.is_some()
        && let Ok(history) = window.history()
    {
        let path = window.location().pathname().unwrap_or_default();
        let _ = history.replace_state_with_url(&wasm_bindgen::JsValue::NULL, "", Some(&path));
    }

    wasm_bindgen_futures::spawn_local(async move {
        let document = web_sys::window().and_then(|w| w.document());
        let Some(canvas) = document
            .as_ref()
            .and_then(|d| d.get_element_by_id("canvas"))
            .and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok())
        else {
            web_sys::console::error_1(&"critical: no <canvas id=\"canvas\">".into());
            return;
        };
        let result = eframe::WebRunner::new()
            .start(
                canvas,
                eframe::WebOptions::default(),
                Box::new(|cc| Ok(Box::new(App::new(cc, shared, None)))),
            )
            .await;
        if let Err(e) = result {
            web_sys::console::error_1(&format!("critical: failed to start: {e:?}").into());
        }
        if let Some(el) = document.and_then(|d| d.get_element_by_id("loading")) {
            el.remove();
        }
    });
}

#[cfg(all(test, not(target_arch = "wasm32")))]
mod tests {
    #[test]
    fn the_window_icon_decodes_so_the_app_can_start() {
        let icon = super::icon();
        assert!(icon.width >= 256 && icon.width == icon.height);
        assert_eq!(icon.rgba.len(), (icon.width * icon.height * 4) as usize);
    }
}
