use std::collections::BTreeSet;

use critical_core::{
    Analysis, Collapse, Cost, Design, EditError, Point, Site, SiteId, Stock, share,
};
use egui::Key;

use crate::demolish::{Demolition, Target};
use crate::store::Store;
use crate::view::Camera;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tool {
    Select,
    Joint,
    Member,
    Erase,
}

impl Tool {
    pub const ALL: [Tool; 4] = [Tool::Select, Tool::Joint, Tool::Member, Tool::Erase];

    pub fn name(self) -> &'static str {
        match self {
            Tool::Select => "選取",
            Tool::Joint => "節點",
            Tool::Member => "桿件",
            Tool::Erase => "擦除",
        }
    }

    pub fn key(self) -> Key {
        match self {
            Tool::Select => Key::V,
            Tool::Joint => Key::J,
            Tool::Member => Key::M,
            Tool::Erase => Key::E,
        }
    }

    pub fn hint(self) -> &'static str {
        match self {
            Tool::Select => "點選或框選；拖曳移動節點；方向鍵微調；Delete 刪除",
            Tool::Joint => "點一下放節點，會吸附到格線",
            Tool::Member => "從節點拖到節點，或連點兩個節點；會接著畫下一根，Esc 結束",
            Tool::Erase => "點節點或桿件把它刪掉",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    Design,
    Test,
    Demolish,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Joint(usize),
    Free(Point),
}

#[derive(Clone, Debug, PartialEq)]
pub enum Drag {
    Move {
        before: Design,
        grab: Point,
        joints: Vec<usize>,
    },
    Marquee {
        from: Point,
    },
    Member {
        from: Anchor,
    },
    Pan,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Selection {
    pub joints: BTreeSet<usize>,
    pub members: BTreeSet<usize>,
}

impl Selection {
    pub fn is_empty(&self) -> bool {
        self.joints.is_empty() && self.members.is_empty()
    }

    pub fn clear(&mut self) {
        self.joints.clear();
        self.members.clear();
    }

    pub fn single_member(&self) -> Option<usize> {
        (self.members.len() == 1 && self.joints.is_empty()).then(|| *self.members.first().unwrap())
    }

    pub fn single_joint(&self) -> Option<usize> {
        (self.joints.len() == 1 && self.members.is_empty()).then(|| *self.joints.first().unwrap())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Warn,
}

#[derive(Clone, Debug)]
pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub until: f64,
}

pub struct TestRun {
    pub analysis: Analysis,
    pub design: Design,
    pub front: f64,
    pub playing: bool,
    pub speed: f64,
    pub stop_at: Option<f64>,
    pub collapse: Option<Collapse>,
    pub exaggeration: f32,
    pub auto_exaggeration: f32,
    pub show_values: bool,
    pub finished: bool,
    pub recorded: bool,
    pub cost: Cost,
}

impl TestRun {
    pub fn end(&self) -> f64 {
        self.analysis.positions.last().copied().unwrap_or(0.0)
    }

    pub fn failed_members(&self) -> Vec<usize> {
        self.analysis
            .first_failure
            .map(|p| self.analysis.failing_at(p))
            .unwrap_or_default()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shared {
    Link,
    Code,
}

#[derive(Default)]
pub struct Dialogs {
    pub save_as: Option<String>,
    pub save_error: Option<String>,
    pub import: Option<String>,
    pub import_error: Option<String>,
    pub share: Option<(Shared, String)>,
    pub confirm_delete_save: Option<usize>,
    pub about: bool,
}

pub struct App {
    pub site: Site,
    pub design: Design,
    pub undo: Vec<Design>,
    pub redo: Vec<Design>,
    pub analysis: Analysis,
    pub cost: Cost,
    pub tool: Tool,
    pub mode: Mode,
    pub stock: Stock,
    pub selection: Selection,
    pub camera: Camera,
    pub needs_fit: bool,
    pub grid: f64,
    pub drag: Option<Drag>,
    pub pending: Option<Anchor>,
    pub toast: Option<Toast>,
    pub test: Option<TestRun>,
    pub demolition: Option<Demolition>,
    pub store: Store,
    pub show_mechanism: bool,
    pub mechanism_since: f64,
    pub show_ratios: bool,
    pub dialogs: Dialogs,
    pub dirty_store: bool,
    pub now: f64,
    pub fit_window: bool,
}

const HISTORY: usize = 200;
const SCREEN_ALLOWANCE: f32 = 160.0;

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>, shared: Option<String>) -> Self {
        crate::theme::install(&cc.egui_ctx);
        let first_start = cc
            .storage
            .is_none_or(|s| s.get_string(crate::store::STORAGE_KEY).is_none());
        let store = Store::load(cc.storage);
        let site_id = store
            .last_site
            .as_deref()
            .and_then(SiteId::from_key)
            .unwrap_or(SiteId::Creek);
        let mut app = App::with_store(store, site_id);
        app.fit_window = first_start;
        if let Some(code) = shared {
            app.import(&code);
        }
        app
    }

    pub fn with_store(store: Store, site_id: SiteId) -> Self {
        let site = site_id.site();
        let design = store.draft(site_id).unwrap_or_else(|| Design::new(&site));
        let analysis = Analysis::run(&design, &site);
        let cost = Cost::of(&design, &site);
        App {
            site,
            design,
            undo: Vec::new(),
            redo: Vec::new(),
            analysis,
            cost,
            tool: Tool::Member,
            mode: Mode::Design,
            stock: Stock::DEFAULT,
            selection: Selection::default(),
            camera: Camera::new(),
            needs_fit: true,
            grid: 0.5,
            drag: None,
            pending: None,
            toast: None,
            test: None,
            demolition: None,
            store,
            show_mechanism: true,
            mechanism_since: 0.0,
            show_ratios: false,
            dialogs: Dialogs::default(),
            dirty_store: false,
            now: 0.0,
            fit_window: false,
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

    pub fn toast(&mut self, text: impl Into<String>, kind: ToastKind) {
        self.toast = Some(Toast {
            text: text.into(),
            kind,
            until: self.now + if kind == ToastKind::Warn { 3.5 } else { 2.2 },
        });
    }

    fn refresh(&mut self) {
        self.analysis = Analysis::run(&self.design, &self.site);
        self.cost = Cost::of(&self.design, &self.site);
        self.store.set_draft(&self.design);
        self.dirty_store = true;
        self.mechanism_since = self.now;
    }

    pub fn commit(&mut self, before: Design) {
        if before == self.design {
            return;
        }
        self.undo.push(before);
        if self.undo.len() > HISTORY {
            self.undo.remove(0);
        }
        self.redo.clear();
        self.prune_selection();
        self.refresh();
    }

    pub fn edit<T>(
        &mut self,
        f: impl FnOnce(&mut Design, &Site) -> Result<T, EditError>,
    ) -> Option<T> {
        let before = self.design.clone();
        let mut next = self.design.clone();
        match f(&mut next, &self.site) {
            Ok(v) => {
                self.design = next;
                self.commit(before);
                Some(v)
            }
            Err(e) => {
                self.toast(e.message(), ToastKind::Warn);
                None
            }
        }
    }

    pub fn undo(&mut self) {
        if let Some(prev) = self.undo.pop() {
            self.redo.push(std::mem::replace(&mut self.design, prev));
            self.after_history();
        }
    }

    pub fn redo(&mut self) {
        if let Some(next) = self.redo.pop() {
            self.undo.push(std::mem::replace(&mut self.design, next));
            self.after_history();
        }
    }

    fn after_history(&mut self) {
        self.pending = None;
        self.drag = None;
        self.prune_selection();
        self.refresh();
    }

    fn prune_selection(&mut self) {
        let (nj, nm) = (self.design.joints.len(), self.design.members.len());
        self.selection.joints.retain(|&j| j < nj);
        self.selection.members.retain(|&m| m < nm);
        if let Some(Anchor::Joint(j)) = self.pending
            && j >= nj
        {
            self.pending = None;
        }
    }

    pub fn switch_site(&mut self, id: SiteId) {
        if id == self.site.id {
            return;
        }
        let level = self
            .demolition
            .as_ref()
            .is_some_and(|d| d.target == Target::Level);
        self.leave_test();
        self.store.set_draft(&self.design);
        self.site = id.site();
        self.design = self
            .store
            .draft(id)
            .unwrap_or_else(|| Design::new(&self.site));
        self.undo.clear();
        self.redo.clear();
        self.selection.clear();
        self.pending = None;
        self.drag = None;
        self.store.last_site = Some(id.key().to_string());
        self.needs_fit = true;
        self.refresh();
        if level {
            self.start_demolish(Target::Level);
        }
    }

    pub fn load_design(&mut self, design: Design) {
        if design.site != self.site.id {
            self.switch_site(design.site);
        }
        let before = self.design.clone();
        self.design = design;
        self.commit(before);
        self.selection.clear();
    }

    pub fn import(&mut self, text: &str) -> bool {
        match share::decode(text) {
            Ok(d) => {
                let name = d.site.site().name;
                self.load_design(d);
                self.toast(format!("已載入分享的設計（場地：{name}）"), ToastKind::Info);
                true
            }
            Err(e) => {
                self.dialogs.import_error = Some(e.message());
                false
            }
        }
    }

    pub fn clear_design(&mut self) {
        let before = self.design.clone();
        self.design = Design::new(&self.site);
        self.selection.clear();
        self.commit(before);
        self.toast("已清除。按 ⌘Z 可以復原", ToastKind::Info);
    }

    pub fn delete_selection(&mut self) {
        if self.selection.is_empty() {
            return;
        }
        let joints: Vec<usize> = self.selection.joints.iter().rev().copied().collect();
        let members: Vec<usize> = self.selection.members.iter().rev().copied().collect();
        let mut skipped_fixed = false;
        let before = self.design.clone();
        let mut d = self.design.clone();
        let doomed: Vec<(usize, usize)> = members
            .iter()
            .map(|&m| (d.members[m].a, d.members[m].b))
            .collect();
        for (a, b) in doomed {
            if let Some(m) = d.find_member(a, b) {
                let _ = d.remove_member(m);
            }
        }
        let points: Vec<Point> = joints.iter().map(|&j| d.joints[j]).collect();
        for (j, p) in joints.iter().zip(points) {
            if d.is_fixed(*j) {
                skipped_fixed = true;
                continue;
            }
            if let Some(idx) = d.find_joint(p) {
                let _ = d.remove_joint(idx);
            }
        }
        self.design = d;
        self.selection.clear();
        self.commit(before);
        if skipped_fixed {
            self.toast(EditError::FixedJoint.message(), ToastKind::Warn);
        }
    }

    pub fn apply_stock(&mut self, stock: Stock) {
        self.stock = stock;
        if self.selection.members.is_empty() {
            return;
        }
        let members: Vec<usize> = self.selection.members.iter().copied().collect();
        let before = self.design.clone();
        for m in members {
            if let Some(member) = self.design.members.get_mut(m) {
                member.stock = stock;
            }
        }
        self.commit(before);
    }

    pub fn nudge(&mut self, dx: f64, dy: f64) {
        let joints: Vec<usize> = self
            .selection
            .joints
            .iter()
            .copied()
            .filter(|&j| !self.design.is_fixed(j))
            .collect();
        if joints.is_empty() {
            return;
        }
        self.edit(|d, site| {
            for &j in &joints {
                let p = d.joints[j];
                d.move_joint(site, j, Point::new(p.x + dx, p.y + dy))?;
            }
            Ok(())
        });
    }

    pub fn start_test(&mut self) {
        self.drag = None;
        self.pending = None;
        let analysis = self.analysis.clone();
        let peak = analysis.peak_displacement();
        let auto = if peak > 1e-9 {
            (0.45 / peak as f32).clamp(1.0, 400.0)
        } else {
            1.0
        };
        let stop_at = analysis.first_failure.map(|p| analysis.positions[p]);
        let collapse = if analysis.is_stable() {
            None
        } else {
            Some(Collapse::new(&self.design, &self.site, None, &[]))
        };
        self.test = Some(TestRun {
            stop_at,
            collapse,
            design: self.design.clone(),
            analysis,
            front: 0.0,
            playing: true,
            speed: 1.0,
            exaggeration: auto,
            auto_exaggeration: auto,
            show_values: false,
            finished: false,
            recorded: false,
            cost: self.cost,
        });
        self.mode = Mode::Test;
    }

    pub fn leave_test(&mut self) {
        self.test = None;
        self.demolition = None;
        self.mode = Mode::Design;
    }

    pub fn restart_test(&mut self) {
        self.start_test();
    }

    pub fn advance(&mut self, dt: f64) {
        self.advance_demolition(dt);
        let Some(t) = &mut self.test else { return };
        if let Some(c) = &mut t.collapse {
            c.step(dt * t.speed.min(1.0));
            if c.finished() && !t.finished {
                t.finished = true;
                t.playing = false;
            }
            return;
        }
        if !t.playing || t.finished {
            return;
        }
        const TRUCK_SPEED: f64 = 6.0;
        t.front += dt * TRUCK_SPEED * t.speed;
        if let Some(stop) = t.stop_at
            && t.front >= stop
        {
            t.front = stop;
            let failing = t.failed_members();
            t.collapse = Some(Collapse::new(&t.design, &self.site, Some(stop), &failing));
            return;
        }
        if t.front >= t.end() {
            t.front = t.end();
            t.finished = true;
            t.playing = false;
        }
        if t.finished && !t.recorded && t.analysis.passed() {
            t.recorded = true;
            let stars = self.site.stars(t.cost.total, true);
            self.store.record(self.site.id, stars, t.cost.total);
            self.dirty_store = true;
        }
    }

    pub fn scrub(&mut self, front: f64) {
        if let Some(t) = &mut self.test
            && t.collapse.is_none()
        {
            let limit = t.stop_at.unwrap_or(t.end());
            t.front = front.clamp(0.0, limit);
            t.playing = false;
        }
    }

    pub fn share_url(&self) -> String {
        format!("{}{}", base_url(), share::link_fragment(&self.design))
    }
}

#[cfg(target_arch = "wasm32")]
fn base_url() -> String {
    web_sys::window()
        .and_then(|w| {
            let l = w.location();
            Some(format!("{}{}", l.origin().ok()?, l.pathname().ok()?))
        })
        .unwrap_or_else(|| crate::store::PUBLIC_URL.to_string())
}

#[cfg(not(target_arch = "wasm32"))]
fn base_url() -> String {
    crate::store::PUBLIC_URL.to_string()
}
