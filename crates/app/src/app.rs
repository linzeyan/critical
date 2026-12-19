use std::ops::{Deref, DerefMut};

use critical_core::session::Session;
use critical_core::store::STORAGE_KEY;

const SCREEN_ALLOWANCE: f32 = 160.0;

pub struct App {
    pub s: Session,
    pub fit_window: bool,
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
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Option<String>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let first_start = cc
            .storage
            .is_none_or(|s| s.get_string(STORAGE_KEY).is_none());
        let mut app = App {
            s: Session::new(crate::store::load(cc.storage)),
            fit_window: first_start,
        };
        if let Some(code) = shared {
            app.s.import(&code);
        }
        app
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
