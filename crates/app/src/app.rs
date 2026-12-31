use std::ops::{Deref, DerefMut};

use critical_core::session::Session;
use critical_core::store::{KEPT_BESIDE, STORAGE_KEY};

const SCREEN_ALLOWANCE: f32 = 160.0;

pub struct App {
    pub s: Session,
    pub fit_window: bool,
    pub damaged: bool,
}

impl Deref for App {
    type Target = Session;
    fn deref(&self) -> &Session {
        &self.s
    }
}

impl DerefMut for App {
    fn deref_mut(&mut self) -> &mut Session {
        &mut self.s
    }
}

impl App {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        shared: Option<String>,
        kept: Option<String>,
    ) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let first_start = cc
            .storage
            .is_none_or(|s| s.get_string(STORAGE_KEY).is_none());
        let store = crate::store::load(cc.storage);
        let damaged = store.is_none();
        let mut s = Session::new(store.unwrap_or_default());
        s.now = page_age();
        s.greet(
            kept.or_else(|| damaged.then(|| KEPT_BESIDE.to_string())),
            shared.as_deref(),
        );
        App {
            s,
            fit_window: first_start,
            damaged,
        }
    }

    pub fn fit_first_window(&mut self, ctx: &egui::Context) {
        if !self.fit_window {
            return;
        }
        let Some((outer, screen, maximized)) = ctx.input(|i| {
            let v = i.viewport();
            Some((v.outer_rect?, v.monitor_size?, v.maximized))
        }) else {
            return;
        };
        self.fit_window = false;
        let fits = outer.width() <= screen.x && outer.height() + SCREEN_ALLOWANCE <= screen.y;
        if !fits && maximized != Some(true) {
            ctx.send_viewport_cmd(egui::ViewportCommand::Maximized(true));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn page_age() -> f64 {
    eframe::web::now_sec()
}

#[cfg(not(target_arch = "wasm32"))]
fn page_age() -> f64 {
    0.0
}

#[cfg(target_arch = "wasm32")]
pub fn base_url() -> Option<String> {
    web_sys::window().and_then(|w| {
        let l = w.location();
        Some(format!("{}{}", l.origin().ok()?, l.pathname().ok()?))
    })
}

#[cfg(not(target_arch = "wasm32"))]
pub fn base_url() -> Option<String> {
    None
}
