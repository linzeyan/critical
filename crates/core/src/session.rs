use std::collections::BTreeSet;

use crate::demolition::{self, Charge, Effect, Goal, Level, Plan, STEP, Spot, Verdict};
use crate::geom::segment_distance;
use crate::store::{PUBLIC_URL, Store};
use crate::text::charge_name;
use crate::view::{Camera, Px};
use crate::{Analysis, Collapse, Cost, Design, EditError, Point, Site, SiteId, Stock, share};

pub const JOINT_HIT: f32 = 11.0;
pub const MEMBER_HIT: f32 = 7.0;
const SPOT_PICK: f32 = 12.0;
const HISTORY: usize = 200;
const FRAME_WORK: f64 = 250_000.0;
const JUMP_WORK: f64 = 90_000.0;
const NOTICE: f64 = 10.0;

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

    pub fn shortcut(self) -> char {
        match self {
            Tool::Select => 'V',
            Tool::Joint => 'J',
            Tool::Member => 'M',
            Tool::Erase => 'E',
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

struct Frame {
    front: f64,
    braking: bool,
    joints: Vec<Point>,
}

pub struct TestRun {
    pub analysis: Analysis,
    pub design: Design,
    pub front: f64,
    pub playing: bool,
    pub speed: f64,
    pub sim: Collapse,
    pub collapsing: bool,
    frames: Vec<Frame>,
    broke_at: Option<f64>,
    clock: f64,
    aim: Option<f64>,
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
        if self.sim.first_break().is_some() {
            self.sim.first_broken()
        } else {
            self.analysis.overloaded()
        }
    }

    pub fn animating(&self) -> bool {
        self.playing || self.aim.is_some() || self.collapsing && !self.sim.finished()
    }

    pub fn aim(&self) -> f64 {
        self.aim.unwrap_or(self.front)
    }

    pub fn broke_at(&self) -> Option<f64> {
        self.broke_at
    }

    fn moment(&self) -> (usize, f64) {
        let last = self.frames.len() - 1;
        let at = (self.clock / STEP).clamp(0.0, last as f64);
        let i = (at as usize).min(last.saturating_sub(1));
        (i, at - i as f64)
    }

    pub fn shape(&self) -> Vec<Point> {
        let (i, t) = self.moment();
        let a = &self.frames[i].joints;
        let b = &self.frames.get(i + 1).unwrap_or(&self.frames[i]).joints;
        a.iter().zip(b).map(|(p, q)| p.lerp(*q, t)).collect()
    }

    pub fn braking(&self) -> bool {
        if self.collapsing {
            self.sim.braking()
        } else {
            self.frames[self.moment().0].braking
        }
    }

    fn reached(&self) -> f64 {
        self.frames.last().map_or(0.0, |f| f.front)
    }

    fn simulate(&mut self, work: &mut f64) -> bool {
        if self.broke_at.is_some()
            || self.reached() >= self.end()
            || !self.sim.step_within(STEP, work)
        {
            return false;
        }
        let front = self.sim.front().unwrap_or(0.0).min(self.end());
        self.frames.push(Frame {
            front,
            braking: self.sim.braking(),
            joints: self.sim.joints().to_vec(),
        });
        if self.sim.first_break().is_some() {
            self.broke_at = Some(front);
        }
        true
    }

    fn drive_until(&mut self, clock: f64) {
        let mut left = FRAME_WORK;
        while ((self.frames.len() - 1) as f64) * STEP < clock && self.simulate(&mut left) {}
        self.clock = clock.min((self.frames.len() - 1) as f64 * STEP);
        let (i, t) = self.moment();
        let a = self.frames[i].front;
        let b = self.frames.get(i + 1).map_or(a, |f| f.front);
        self.front = a + (b - a) * t;
    }

    fn drive_to(&mut self, front: f64) {
        let mut left = FRAME_WORK;
        while self.reached() < front && left > FRAME_WORK - JUMP_WORK && self.simulate(&mut left) {}
        self.aim = (self.broke_at.is_none() && self.reached() < front).then_some(front);
        self.front = front.min(self.reached());
        let i = self.frames.partition_point(|f| f.front < self.front).max(1) - 1;
        let a = self.frames[i].front;
        let b = self.frames.get(i + 1).map_or(a, |f| f.front);
        let part = if b > a {
            (self.front - a) / (b - a)
        } else {
            0.0
        };
        self.clock = (i as f64 + part) * STEP;
    }
}

fn play(sim: &mut Collapse, clock: &mut f64) {
    let mut left = FRAME_WORK;
    while *clock >= STEP && !sim.finished() {
        if !sim.step_within(STEP, &mut left) {
            *clock = STEP;
            return;
        }
        *clock -= STEP;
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

impl Dialogs {
    pub fn modal_open(&self) -> bool {
        self.save_as.is_some() || self.import.is_some() || self.share.is_some() || self.about
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Target {
    Level,
    Sandbox,
}

pub struct Blast {
    pub collapse: Collapse,
    pub clock: f64,
    pub verdict: Option<Verdict>,
    pub points: u32,
}

pub struct Demolition {
    pub target: Target,
    pub design: Design,
    pub goal: Goal,
    pub level: Option<Level>,
    pub plan: Plan,
    pub charge: Charge,
    pub selected: Option<Spot>,
    pub blast: Option<Blast>,
}

impl Demolition {
    pub fn armed(&self) -> bool {
        self.blast.is_none()
    }
}

pub struct Preview {
    pub spot: Spot,
    pub reach: f64,
    pub reached: Vec<usize>,
    pub effect: Effect,
}

impl Preview {
    pub fn of(d: &Demolition, spot: Spot, add: bool) -> Preview {
        let mut plan = d.plan.clone();
        if add {
            plan.entry(spot).or_default().add(d.charge);
        }
        let stack = plan.get(&spot).copied().unwrap_or_default();
        let reached: Vec<usize> = demolition::blast(&d.design, spot, &stack)
            .iter()
            .map(|h| h.member)
            .collect();
        Preview {
            spot,
            reach: stack.reach(),
            effect: Effect::on(&d.design, &plan, &reached),
            reached,
        }
    }

    pub fn shown(d: &Demolition, hover: Option<Spot>) -> Option<Preview> {
        match hover {
            Some(s) => Some(Preview::of(d, s, !d.plan.contains_key(&s))),
            None => d
                .selected
                .filter(|s| d.plan.contains_key(s))
                .map(|s| Preview::of(d, s, false)),
        }
    }

    pub fn tally(&self) -> (usize, usize) {
        let cut = self
            .reached
            .iter()
            .filter(|&&m| self.effect.is_cut(m))
            .count();
        (cut, self.reached.len() - cut)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Undo,
    Redo,
    Escape,
    Delete,
    Enter,
    Space,
    Left,
    Right,
    Up,
    Down,
    OpenBracket,
    CloseBracket,
    Letter(char),
    Digit(u8),
}

pub struct Session {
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
}

impl Session {
    pub fn new(store: Store) -> Self {
        let site_id = store
            .last_site
            .as_deref()
            .and_then(SiteId::from_key)
            .unwrap_or(SiteId::Creek);
        Session::with_store(store, site_id)
    }

    pub fn with_store(store: Store, site_id: SiteId) -> Self {
        let site = site_id.site();
        let design = store.draft(site_id).unwrap_or_else(|| Design::new(&site));
        let analysis = Analysis::run(&design, &site);
        let cost = Cost::of(&design, &site);
        Session {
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
            camera: Camera::default(),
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

    pub fn greet(&mut self, kept: Option<String>, shared: Option<&str>) {
        let mut said: Vec<String> = kept.into_iter().collect();
        if let Some(code) = shared
            && !self.import(code)
            && let Some(why) = self.dialogs.import_error.take()
        {
            said.push(format!("分享連結打不開：\n{why}"));
        }
        if !said.is_empty() {
            self.toast = Some(Toast {
                text: said.join("\n"),
                kind: ToastKind::Warn,
                until: self.now + NOTICE,
            });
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

    pub fn sync_stock(&mut self) {
        if let Some(&m) = self.selection.members.first()
            && let Some(member) = self.design.members.get(m)
        {
            self.stock = member.stock;
        }
    }

    pub fn select_members(&mut self, members: impl IntoIterator<Item = usize>) {
        self.selection.clear();
        self.selection.members.extend(members);
        self.sync_stock();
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

    pub fn pick_tool(&mut self, tool: Tool) {
        self.tool = tool;
        self.pending = None;
    }

    pub fn toggle_panel(&mut self, side: Side, width: f32) {
        match side {
            Side::Left => self.store.tools_hidden = Some(self.store.tools_open(width)),
            Side::Right => self.store.inspector_hidden = Some(self.store.inspector_open(width)),
        }
        self.dirty_store = true;
        self.needs_fit = true;
    }

    pub fn start_test(&mut self) {
        self.drag = None;
        self.pending = None;
        let analysis = self.analysis.clone();
        let sim = if analysis.is_stable() {
            Collapse::crossing(&self.design, &self.site)
        } else {
            Collapse::new(&self.design, &self.site, None, &[])
        };
        let peak = analysis.sagging_front().map_or(0.0, |front| {
            let parked = Collapse::new(&self.design, &self.site, Some(front), &[]);
            let joints = parked.joints().iter().zip(&self.design.joints);
            joints.map(|(p, q)| p.dist(*q)).fold(0.0, f64::max)
        });
        let auto = if peak > 1e-9 {
            (0.45 / peak as f32).clamp(1.0, 400.0)
        } else {
            1.0
        };
        self.test = Some(TestRun {
            frames: vec![Frame {
                front: 0.0,
                braking: false,
                joints: sim.joints().to_vec(),
            }],
            sim,
            collapsing: !analysis.is_stable(),
            broke_at: None,
            clock: 0.0,
            aim: None,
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

    pub fn back_to_design_showing_failures(&mut self) {
        let failed = self
            .test
            .as_ref()
            .map(|t| t.failed_members())
            .unwrap_or_default();
        self.leave_test();
        if !failed.is_empty() {
            self.select_members(failed);
        }
    }

    pub fn advance(&mut self, dt: f64) {
        self.advance_demolition(dt);
        let Some(t) = &mut self.test else { return };
        if t.collapsing {
            t.clock += dt * t.speed.min(1.0);
            play(&mut t.sim, &mut t.clock);
            t.front = t.sim.front().unwrap_or(0.0);
            if t.sim.finished() {
                t.finished = true;
                t.playing = false;
            }
            return;
        }
        if let Some(front) = t.aim {
            t.drive_to(front);
            return;
        }
        if !t.playing || t.finished {
            return;
        }
        t.drive_until(t.clock + dt * t.speed);
        if t.broke_at.is_some_and(|b| t.front >= b) {
            t.collapsing = true;
            t.clock = 0.0;
            return;
        }
        if t.front >= t.end() {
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
            && !t.collapsing
        {
            t.drive_to(front.clamp(0.0, t.end()));
            t.playing = false;
        }
    }

    pub fn toggle_play(&mut self) {
        if let Some(t) = &mut self.test {
            t.playing = !t.playing && !t.finished;
        }
    }

    pub fn share_url(&self, base: Option<&str>) -> String {
        format!(
            "{}{}",
            base.unwrap_or(PUBLIC_URL),
            share::link_fragment(&self.design)
        )
    }

    pub fn animating(&self) -> bool {
        self.test.as_ref().is_some_and(TestRun::animating)
            || self
                .demolition
                .as_ref()
                .and_then(|d| d.blast.as_ref())
                .is_some_and(|b| !b.collapse.finished())
    }

    pub fn stars_now(&self) -> u8 {
        self.site.stars(self.cost.total, self.analysis.passed())
    }

    pub fn demolition_stars(&self, id: SiteId) -> u8 {
        self.store
            .demolition_best(id)
            .map_or(0, |p| Level::of(id).stars(p, true))
    }

    pub fn site_stars(&self, id: SiteId) -> u8 {
        if self.mode == Mode::Demolish {
            self.demolition_stars(id)
        } else {
            self.store.stars(id)
        }
    }
}

impl Session {
    pub fn hit_joint(&self, at: Px) -> Option<usize> {
        let cam = self.camera;
        self.design
            .joints
            .iter()
            .enumerate()
            .map(|(i, p)| (i, cam.to_screen(*p).distance(at)))
            .filter(|(_, d)| *d <= JOINT_HIT)
            .min_by(|a, b| a.1.total_cmp(&b.1))
            .map(|(i, _)| i)
    }

    pub fn hit_member(&self, at: Px) -> Option<usize> {
        member_at(&self.design, &self.camera, at, MEMBER_HIT)
    }

    pub fn hover(&self, at: Px) -> (Option<usize>, Option<usize>) {
        let joint = self.hit_joint(at);
        let member = joint.is_none().then(|| self.hit_member(at)).flatten();
        (joint, member)
    }

    fn anchor_at(&self, at: Px) -> Anchor {
        match self.hit_joint(at) {
            Some(j) => Anchor::Joint(j),
            None => Anchor::Free(self.camera.to_world(at).snapped(self.grid)),
        }
    }

    pub fn anchor_point(&self, a: Anchor) -> Point {
        match a {
            Anchor::Joint(j) => self.design.joints[j],
            Anchor::Free(p) => p,
        }
    }

    fn connect(&mut self, from: Anchor, to: Anchor) -> Option<usize> {
        let stock = self.stock;
        let resolve = |d: &mut Design, site: &Site, a: Anchor| match a {
            Anchor::Joint(j) => Ok(j),
            Anchor::Free(p) => match d.find_joint(p) {
                Some(j) => Ok(j),
                None => d.add_joint(site, p),
            },
        };
        self.edit(|d, site| {
            let a = resolve(d, site, from)?;
            let b = resolve(d, site, to)?;
            d.add_member(a, b, stock)?;
            Ok(b)
        })
    }

    fn member_click(&mut self, to: Anchor) {
        match self.pending {
            None => {
                if let Anchor::Free(p) = to
                    && !self.site.can_place(p)
                {
                    self.toast(EditError::OutsideSite.message(), ToastKind::Warn);
                } else {
                    self.pending = Some(to);
                }
            }
            Some(from) => {
                if self.anchor_point(to).dist(self.anchor_point(from)) < 1e-6 {
                    self.pending = None;
                } else if let Some(end) = self.connect(from, to) {
                    self.pending = Some(Anchor::Joint(end));
                }
            }
        }
    }

    pub fn panning(&self) -> bool {
        matches!(self.drag, Some(Drag::Pan))
    }

    pub fn start_pan(&mut self) {
        if !matches!(self.drag, Some(Drag::Move { .. })) {
            self.drag = Some(Drag::Pan);
        }
    }

    pub fn end_pan(&mut self) {
        if self.panning() {
            self.drag = None;
        }
    }

    pub fn touch_pan(&mut self) {
        if let Some(Drag::Move { before, .. }) = self.drag.take() {
            self.design = before;
        }
        self.drag = Some(Drag::Pan);
    }

    pub fn drag_start(&mut self, at: Px, shift: bool) {
        if self.mode != Mode::Design || self.panning() {
            return;
        }
        match self.tool {
            Tool::Select => {
                if let Some(j) = self.hit_joint(at) {
                    if !self.selection.joints.contains(&j) {
                        if !shift {
                            self.selection.clear();
                        }
                        self.selection.joints.insert(j);
                    }
                    let joints: Vec<usize> = self
                        .selection
                        .joints
                        .iter()
                        .copied()
                        .filter(|&j| !self.design.is_fixed(j))
                        .collect();
                    if joints.is_empty() {
                        self.toast(EditError::FixedJoint.message(), ToastKind::Warn);
                    } else {
                        self.drag = Some(Drag::Move {
                            before: self.design.clone(),
                            grab: self.camera.to_world(at),
                            joints,
                        });
                    }
                } else {
                    self.drag = Some(Drag::Marquee {
                        from: self.camera.to_world(at),
                    });
                }
            }
            Tool::Member => {
                let from = self.anchor_at(at);
                self.drag = Some(Drag::Member { from });
            }
            Tool::Joint | Tool::Erase => {}
        }
    }

    pub fn drag_to(&mut self, at: Px) {
        let Some(Drag::Move {
            before,
            grab,
            joints,
        }) = &self.drag
        else {
            return;
        };
        let delta = (self.camera.to_world(at) - *grab).snapped(self.grid);
        let mut moved = before.clone();
        let ok = joints.iter().all(|&j| {
            let target = before.joints[j] + delta;
            moved.move_joint(&self.site, j, target).is_ok()
        });
        if ok {
            self.design = moved;
        }
    }

    pub fn drag_end(&mut self, at: Option<Px>, shift: bool) {
        match self.drag.take() {
            Some(Drag::Move { before, .. }) => self.commit(before),
            Some(Drag::Marquee { from }) => {
                if let Some(p) = at {
                    let to = self.camera.to_world(p);
                    let (x0, x1) = (from.x.min(to.x), from.x.max(to.x));
                    let (y0, y1) = (from.y.min(to.y), from.y.max(to.y));
                    let inside = |q: Point| q.x >= x0 && q.x <= x1 && q.y >= y0 && q.y <= y1;
                    if !shift {
                        self.selection.clear();
                    }
                    for (j, q) in self.design.joints.iter().enumerate() {
                        if inside(*q) {
                            self.selection.joints.insert(j);
                        }
                    }
                    for (i, m) in self.design.members.iter().enumerate() {
                        if inside(self.design.joints[m.a]) && inside(self.design.joints[m.b]) {
                            self.selection.members.insert(i);
                        }
                    }
                    self.sync_stock();
                }
            }
            Some(Drag::Member { from }) => {
                if let Some(p) = at {
                    let to = self.anchor_at(p);
                    if self.anchor_point(to).dist(self.anchor_point(from)) < 1e-6 {
                        self.member_click(to);
                    } else if let Some(end) = self.connect(from, to) {
                        self.pending = Some(Anchor::Joint(end));
                    }
                }
            }
            Some(Drag::Pan) | None => {}
        }
    }

    pub fn click(&mut self, at: Px, shift: bool) {
        match self.mode {
            Mode::Design => self.design_click(at, shift),
            Mode::Demolish => {
                let Some(d) = &mut self.demolition else {
                    return;
                };
                if !d.armed() {
                    return;
                }
                match spot_at(&d.design, &self.camera, at) {
                    Some(s) => self.tap_spot(s),
                    None => d.selected = None,
                }
            }
            Mode::Test => {}
        }
    }

    fn design_click(&mut self, at: Px, shift: bool) {
        match self.tool {
            Tool::Select => {
                let (joint, member) = self.hover(at);
                if !shift {
                    self.selection.clear();
                }
                if let Some(j) = joint {
                    toggle(&mut self.selection.joints, j);
                } else if let Some(m) = member {
                    toggle(&mut self.selection.members, m);
                }
                self.sync_stock();
            }
            Tool::Joint => {
                if self.hit_joint(at).is_none() {
                    let p = self.camera.to_world(at).snapped(self.grid);
                    self.edit(|d, site| d.add_joint(site, p));
                }
            }
            Tool::Member => self.member_click(self.anchor_at(at)),
            Tool::Erase => {
                if let Some(j) = self.hit_joint(at) {
                    self.edit(|d, _| d.remove_joint(j));
                } else if let Some(m) = self.hit_member(at) {
                    self.edit(|d, _| d.remove_member(m));
                }
            }
        }
    }

    pub fn secondary_click(&mut self, at: Option<Px>) {
        match self.mode {
            Mode::Design => {
                self.pending = None;
                if self.tool == Tool::Select {
                    self.selection.clear();
                }
            }
            Mode::Demolish => {
                let Some(d) = &self.demolition else { return };
                if !d.armed() {
                    return;
                }
                if let Some(s) = at.and_then(|at| spot_at(&d.design, &self.camera, at)) {
                    self.remove_charge(s, None);
                }
            }
            Mode::Test => {}
        }
    }

    pub fn hover_spot(&self, at: Px) -> Option<Spot> {
        let d = self.demolition.as_ref()?;
        if !d.armed() {
            return None;
        }
        spot_at(&d.design, &self.camera, at)
    }

    pub fn press(&mut self, key: Key, width: f32) {
        match key {
            Key::Letter('f' | 'F') => self.needs_fit = true,
            Key::Digit(1) => self.toggle_panel(Side::Left, width),
            Key::Digit(2) => self.toggle_panel(Side::Right, width),
            _ => {}
        }
        match self.mode {
            Mode::Design => self.design_key(key),
            Mode::Test => match key {
                Key::Escape => self.leave_test(),
                Key::Space => self.toggle_play(),
                Key::Letter('r' | 'R') => self.restart_test(),
                Key::Left | Key::Right => {
                    if let Some(t) = &self.test {
                        let step = if key == Key::Left { -0.5 } else { 0.5 };
                        self.scrub(t.front + step);
                    }
                }
                _ => {}
            },
            Mode::Demolish => match key {
                Key::Escape => self.leave_test(),
                Key::Letter('r' | 'R') => self.rearm(),
                Key::OpenBracket | Key::CloseBracket => {
                    if let Some(d) = &mut self.demolition {
                        let delta = if key == Key::OpenBracket { -1 } else { 1 };
                        let all = Charge::ALL;
                        let i = all.iter().position(|c| *c == d.charge).unwrap_or(0) as i32;
                        d.charge = all[(i + delta).clamp(0, all.len() as i32 - 1) as usize];
                    }
                }
                _ => {}
            },
        }
    }

    fn design_key(&mut self, key: Key) {
        match key {
            Key::Undo => self.undo(),
            Key::Redo => self.redo(),
            Key::Letter(c) => {
                if let Some(tool) = Tool::ALL
                    .into_iter()
                    .find(|t| t.shortcut().eq_ignore_ascii_case(&c))
                {
                    self.pick_tool(tool);
                }
                match c.to_ascii_lowercase() {
                    't' => self.start_test(),
                    'd' => self.start_demolish(Target::Level),
                    _ => {}
                }
            }
            Key::Enter => self.start_test(),
            Key::Escape => {
                if self.pending.is_some() {
                    self.pending = None;
                } else {
                    self.selection.clear();
                }
            }
            Key::Delete => self.delete_selection(),
            Key::Left | Key::Right | Key::Up | Key::Down => {
                let g = self.grid;
                let (dx, dy) = match key {
                    Key::Left => (-g, 0.0),
                    Key::Right => (g, 0.0),
                    Key::Up => (0.0, g),
                    _ => (0.0, -g),
                };
                self.nudge(dx, dy);
            }
            Key::OpenBracket | Key::CloseBracket => {
                let step = if key == Key::OpenBracket { -1 } else { 1 };
                self.apply_stock(Stock {
                    section: self.stock.section.step(step),
                    ..self.stock
                });
            }
            _ => {}
        }
    }
}

impl Session {
    pub fn start_demolish(&mut self, target: Target) {
        self.drag = None;
        self.pending = None;
        self.test = None;
        self.selection.clear();
        let (design, level) = match target {
            Target::Level => {
                let level = Level::of(self.site.id);
                (level.design(), Some(level))
            }
            Target::Sandbox => (self.design.clone(), None),
        };
        let charge = self.demolition.as_ref().map_or(Charge::Small, |d| d.charge);
        self.demolition = Some(Demolition {
            target,
            goal: level.map_or_else(|| Goal::everything(&self.site), |l| l.goal),
            design,
            level,
            plan: Plan::new(),
            charge,
            selected: None,
            blast: None,
        });
        self.mode = Mode::Demolish;
    }

    pub fn tap_spot(&mut self, spot: Spot) {
        let Some(d) = &mut self.demolition else {
            return;
        };
        if !d.armed() {
            return;
        }
        if d.plan.contains_key(&spot) {
            d.selected = Some(spot);
        } else {
            let charge = d.charge;
            self.add_charge(spot, charge);
        }
    }

    pub fn add_charge(&mut self, spot: Spot, charge: Charge) {
        let Some(d) = &mut self.demolition else {
            return;
        };
        if !d.armed() {
            return;
        }
        d.selected = Some(spot);
        if !d.plan.entry(spot).or_default().add(charge) {
            let text = format!(
                "同一個位置最多放 {} 顆{}",
                demolition::STACK_MAX,
                charge_name(charge)
            );
            self.toast(text, ToastKind::Warn);
        }
    }

    pub fn remove_charge(&mut self, spot: Spot, charge: Option<Charge>) {
        let Some(d) = &mut self.demolition else {
            return;
        };
        if !d.armed() {
            return;
        }
        let current = d.charge;
        let Some(stack) = d.plan.get_mut(&spot) else {
            return;
        };
        let c = charge
            .filter(|&c| stack.count(c) > 0)
            .or_else(|| (stack.count(current) > 0).then_some(current))
            .or_else(|| Charge::ALL.into_iter().rfind(|&c| stack.count(c) > 0));
        if let Some(c) = c {
            stack.remove(c);
        }
        if stack.is_empty() {
            d.plan.remove(&spot);
            if d.selected == Some(spot) {
                d.selected = None;
            }
        }
    }

    pub fn remove_spot(&mut self, spot: Spot) {
        if let Some(d) = &mut self.demolition
            && d.armed()
        {
            d.plan.remove(&spot);
            d.selected = None;
        }
    }

    pub fn deselect_spot(&mut self) {
        if let Some(d) = &mut self.demolition {
            d.selected = None;
        }
    }

    pub fn pick_charge(&mut self, charge: Charge) {
        if let Some(d) = &mut self.demolition {
            d.charge = charge;
        }
    }

    pub fn detonate(&mut self) {
        let site = self.site.clone();
        let Some(d) = &mut self.demolition else {
            return;
        };
        if !d.armed() {
            return;
        }
        if d.plan.is_empty() {
            self.toast("先點桿件或節點放炸藥，再按引爆", ToastKind::Info);
            return;
        }
        d.selected = None;
        d.blast = Some(Blast {
            collapse: demolition::detonate(&d.design, &site, &d.plan),
            clock: 0.0,
            verdict: None,
            points: demolition::points(&d.plan),
        });
    }

    pub fn rearm(&mut self) {
        if let Some(d) = &mut self.demolition {
            d.blast = None;
        }
    }

    pub fn clear_charges(&mut self) {
        if let Some(d) = &mut self.demolition {
            d.blast = None;
            d.selected = None;
            d.plan.clear();
        }
    }

    pub fn advance_demolition(&mut self, dt: f64) {
        let Some(d) = &mut self.demolition else {
            return;
        };
        let Some(b) = &mut d.blast else { return };
        if b.verdict.is_some() {
            return;
        }
        b.clock += dt;
        play(&mut b.collapse, &mut b.clock);
        if !b.collapse.finished() {
            return;
        }
        let verdict = Verdict::of(&d.goal, &self.site, &d.design.joints, b.collapse.joints());
        if let Some(level) = d.level
            && verdict.achieved
        {
            self.store.record_demolition(level.site, b.points);
            self.dirty_store = true;
        }
        b.verdict = Some(verdict);
    }
}

fn toggle(set: &mut BTreeSet<usize>, v: usize) {
    if !set.remove(&v) {
        set.insert(v);
    }
}

pub fn member_at(design: &Design, cam: &Camera, at: Px, reach: f32) -> Option<usize> {
    let p = Point::new(at.x as f64, at.y as f64);
    design
        .members
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let a = cam.to_screen(design.joints[m.a]);
            let b = cam.to_screen(design.joints[m.b]);
            let d = segment_distance(
                p,
                Point::new(a.x as f64, a.y as f64),
                Point::new(b.x as f64, b.y as f64),
            );
            (i, d as f32)
        })
        .filter(|(_, d)| *d <= reach)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub fn spot_at(design: &Design, cam: &Camera, at: Px) -> Option<Spot> {
    let joint = (0..design.joints.len())
        .filter(|&j| design.joint_degree(j) > 0)
        .map(|j| (j, cam.to_screen(design.joints[j]).distance(at)))
        .filter(|&(_, d)| d <= JOINT_HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1));
    if let Some((j, _)) = joint {
        return Some(Spot::Joint(j));
    }
    let m = member_at(design, cam, at, SPOT_PICK)?;
    Some(Spot::on_member(design, m, cam.to_world(at)))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn creek() -> Session {
        let mut s = Session::with_store(Store::default(), SiteId::Creek);
        s.camera.fit(&s.site);
        s
    }

    fn above_first_support(s: &Session) -> Point {
        let p = s.design.joints[0] + Point::new(2.0, 2.0);
        assert!(s.site.can_place(p), "the test point must be buildable");
        p
    }

    #[test]
    fn dragging_from_a_support_to_open_ground_builds_a_member_and_undo_takes_it_back() {
        let mut s = creek();
        let from = s.camera.to_screen(s.design.joints[0]);
        let to = s.camera.to_screen(above_first_support(&s));
        s.drag_start(from, false);
        s.drag_end(Some(to), false);
        assert_eq!(s.design.members.len(), 1);
        let end = s.design.joints.len() - 1;
        assert_eq!(s.pending, Some(Anchor::Joint(end)));

        s.press(Key::Undo, 1200.0);
        assert!(s.design.members.is_empty());
        assert_eq!(
            s.pending, None,
            "undo must not leave a dangling start point"
        );
        s.press(Key::Redo, 1200.0);
        assert_eq!(s.design.members.len(), 1);
    }

    #[test]
    fn escape_drops_the_pending_start_point_before_the_selection() {
        let mut s = creek();
        s.click(s.camera.to_screen(s.design.joints[0]), false);
        assert_eq!(s.pending, Some(Anchor::Joint(0)));
        s.selection.joints.insert(1);

        s.press(Key::Escape, 1200.0);
        assert_eq!(s.pending, None);
        assert!(!s.selection.is_empty());
        s.press(Key::Escape, 1200.0);
        assert!(s.selection.is_empty());
    }

    #[test]
    fn the_erase_shortcut_removes_the_member_that_is_clicked() {
        let mut s = creek();
        let a = s.design.joints[0];
        let b = above_first_support(&s);
        s.click(s.camera.to_screen(a), false);
        s.click(s.camera.to_screen(b), false);
        assert_eq!(s.design.members.len(), 1);

        s.press(Key::Letter('e'), 1200.0);
        assert_eq!(s.tool, Tool::Erase);
        let mid = Point::new((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
        s.click(s.camera.to_screen(mid), false);
        assert!(s.design.members.is_empty());
    }

    #[test]
    fn a_charge_placed_by_click_comes_off_with_a_secondary_click() {
        let mut s = creek();
        s.press(Key::Letter('d'), 1200.0);
        assert_eq!(s.mode, Mode::Demolish);
        s.press(Key::CloseBracket, 1200.0);
        let picked = s.demolition.as_ref().unwrap().charge;
        assert_ne!(picked, Charge::Small, "] should step to a bigger charge");

        let d = &s.demolition.as_ref().unwrap().design;
        let m = &d.members[0];
        let mid = Point::new(
            (d.joints[m.a].x + d.joints[m.b].x) / 2.0,
            (d.joints[m.a].y + d.joints[m.b].y) / 2.0,
        );
        let at = s.camera.to_screen(mid);
        s.click(at, false);
        let plan = &s.demolition.as_ref().unwrap().plan;
        assert_eq!(plan.len(), 1);
        assert_eq!(plan.values().next().unwrap().count(picked), 1);

        s.secondary_click(Some(at));
        assert!(s.demolition.as_ref().unwrap().plan.is_empty());
        s.press(Key::Escape, 1200.0);
        assert_eq!(s.mode, Mode::Design);
    }

    fn bars(mm: u16) -> Design {
        let stock = Stock {
            material: crate::MaterialId::Carbon,
            section: crate::Section::new(crate::Shape::Bar, mm).unwrap(),
        };
        crate::reference::warren(&SiteId::Creek.site(), 4.0, stock)
    }

    fn finish(s: &mut Session) {
        for _ in 0..60 * 30 {
            if s.test.as_ref().unwrap().finished {
                return;
            }
            s.advance(1.0 / 60.0);
        }
        panic!("the test never finished");
    }

    #[test]
    fn a_bridge_short_of_the_code_can_hold_the_real_truck_but_earns_nothing() {
        let mut s = creek();
        s.load_design(bars(100));
        assert!(!s.analysis.passed());
        s.start_test();
        finish(&mut s);
        let t = s.test.as_ref().unwrap();
        assert!(!t.collapsing && t.sim.first_break().is_none());
        assert_eq!(s.store.stars(SiteId::Creek), 0);
        let card = crate::readout::test_card(&s).unwrap();
        assert_eq!(card.title, "橋沒垮，但不合規範");
        assert_eq!(card.stars, None);
        let over = s.analysis.overloaded();
        s.back_to_design_showing_failures();
        assert_eq!(
            s.selection.members.iter().copied().collect::<Vec<_>>(),
            over
        );
    }

    #[test]
    fn dragging_the_truck_ahead_cannot_skip_the_place_where_the_bridge_breaks() {
        let mut played = creek();
        played.load_design(bars(90));
        played.start_test();
        while !played.test.as_ref().unwrap().collapsing {
            played.advance(1.0 / 144.0);
        }
        let broke = played.test.as_ref().unwrap().broke_at();
        assert!(broke.is_some_and(|x| x > 4.0));

        let mut dragged = creek();
        dragged.load_design(bars(90));
        dragged.start_test();
        dragged.scrub(f64::MAX);
        arrive(&mut dragged);
        let t = dragged.test.as_ref().unwrap();
        assert_eq!((Some(t.front), t.broke_at()), (broke, broke));
        assert!(!t.collapsing && !t.playing);
        dragged.scrub(3.0);
        assert_eq!(dragged.test.as_ref().unwrap().front, 3.0);
        dragged.toggle_play();
        finish(&mut dragged);
        finish(&mut played);
        let end = |s: &Session| s.test.as_ref().unwrap().sim.joints().to_vec();
        assert_eq!(end(&dragged), end(&played));
        let title = crate::readout::test_card(&dragged).unwrap().title;
        assert_eq!(
            title,
            format!("卡車開到 {:.1} m 時，橋垮了", broke.unwrap())
        );
    }

    #[test]
    fn the_truck_slows_at_midspan_and_the_slider_still_finds_every_moment() {
        let mut played = creek();
        played.load_design(crate::reference::reference(SiteId::Creek));
        played.start_test();
        let mut seen = Vec::new();
        while !played.test.as_ref().unwrap().finished {
            played.advance(1.0 / 60.0);
            let t = played.test.as_ref().unwrap();
            seen.push((t.front, t.braking(), t.shape()));
        }
        let brakes = |x: &&(f64, bool, Vec<Point>)| x.1;
        let first = seen.iter().find(brakes).unwrap().0;
        let last = seen.iter().rev().find(brakes).unwrap().0;
        let span = SiteId::Creek.site().span;
        assert!(first > span / 2.0 && last < span, "{first} to {last} m");

        let mut dragged = creek();
        dragged.load_design(crate::reference::reference(SiteId::Creek));
        dragged.start_test();
        dragged.scrub(f64::MAX);
        for (front, braking, shape) in seen.iter().step_by(7) {
            dragged.scrub(*front);
            arrive(&mut dragged);
            let t = dragged.test.as_ref().unwrap();
            assert_eq!(t.braking(), *braking, "at {front} m");
            for (a, b) in t.shape().iter().zip(shape) {
                assert!(a.dist(*b) < 1e-6, "at {front} m");
            }
        }
    }

    fn arrive(s: &mut Session) {
        while s.animating() {
            s.advance(1.0 / 60.0);
        }
    }

    #[test]
    fn a_far_jump_on_a_big_bridge_never_holds_a_frame_for_the_whole_crossing() {
        let mut s = Session::with_store(Store::default(), SiteId::TwoSpan);
        let mut d = crate::reference::at_the_limit();
        for m in &mut d.members {
            m.stock.section = crate::Section::new(crate::Shape::Tube, 300).unwrap();
        }
        s.load_design(d);
        s.start_test();
        let members = s.design.members.len() as f64;
        let slice = |s: &Session| {
            let t = s.test.as_ref().unwrap();
            let step = members * STEP / t.sim.substep_time();
            (t.frames.len(), JUMP_WORK / step + 1.0)
        };
        let mut seen = slice(&s).0;
        s.scrub(f64::MAX);
        for _ in 0..3 {
            let (frames, most) = slice(&s);
            assert!(frames > seen && (frames - seen) as f64 <= most);
            seen = frames;
            let t = s.test.as_ref().unwrap();
            assert!(s.animating() && t.front < t.end() && t.aim() == t.end());
            s.advance(1.0 / 60.0);
        }
        let back = s.test.as_ref().unwrap().front / 2.0;
        s.scrub(back);
        let t = s.test.as_ref().unwrap();
        assert_eq!((t.front, t.aim(), s.animating()), (back, back, false));
    }

    fn with_a_thick_stub(id: SiteId, length: f64) -> Design {
        let site = id.site();
        let mut d = crate::reference::reference(id);
        let root = d.joints.len() - 1;
        let p = d.joints[root];
        let tip = d.add_joint(&site, Point::new(p.x, p.y + length)).unwrap();
        let stock = Stock {
            material: crate::MaterialId::Hsla,
            section: crate::Section::new(crate::Shape::Tube, 500).unwrap(),
        };
        d.add_member(root, tip, stock).unwrap();
        d
    }

    fn spent(before: f64, sim: &Collapse, members: usize) -> f64 {
        members as f64 * (sim.time() - before) / sim.substep_time()
    }

    #[test]
    fn regression_fb20261231a_a_short_thick_member_never_holds_a_frame_for_a_whole_step() {
        let mut s = creek();
        s.load_design(with_a_thick_stub(SiteId::Creek, 0.5));
        let members = s.design.members.len();
        let most = FRAME_WORK + 2.0 * members as f64;
        s.start_test();
        s.test.as_mut().unwrap().sim.shorten_substeps(200.0);
        assert!(members as f64 * STEP / s.test.as_ref().unwrap().sim.substep_time() > 10.0 * most);
        for jump in [false, true] {
            for _ in 0..3 {
                let before = s.test.as_ref().unwrap().sim.time();
                if jump {
                    s.scrub(f64::MAX);
                } else {
                    s.advance(0.05);
                }
                let work = spent(before, &s.test.as_ref().unwrap().sim, members);
                assert!(work > 0.0 && work <= most, "{work}");
            }
        }
        s.start_demolish(Target::Sandbox);
        s.demolition.as_mut().unwrap().plan = Plan::from([(
            Spot::Joint(0),
            crate::demolition::Stack::of(Charge::Small, 1),
        )]);
        s.detonate();
        let blast = s.demolition.as_mut().unwrap().blast.as_mut().unwrap();
        blast.collapse.shorten_substeps(200.0);
        for _ in 0..3 {
            let sim = |s: &Session| {
                let blast = s.demolition.as_ref().unwrap().blast.as_ref().unwrap();
                (blast.collapse.time(), blast.collapse.substep_time())
            };
            let before = sim(&s).0;
            s.advance(0.05);
            let (now, h) = sim(&s);
            let work = members as f64 * (now - before) / h;
            assert!(work > 0.0 && work <= most, "{work}");
        }
    }

    #[test]
    fn the_shortest_thickest_member_still_plays_in_time_on_the_biggest_design() {
        assert!(
            STEP / crate::collapse::LEAST_STEP * crate::design::MAX_MEMBERS as f64
                <= FRAME_WORK * (1.0 + 1e-9)
        );
        for id in SiteId::ALL {
            for shape in crate::Shape::ALL {
                for mm in crate::SIZES_MM {
                    let mut d = with_a_thick_stub(id, crate::design::MIN_MEMBER_LENGTH);
                    d.members.last_mut().unwrap().stock.section =
                        crate::Section::new(shape, mm).unwrap();
                    let h = Collapse::crossing(&d, &id.site()).substep_time();
                    assert!(
                        h > 0.999 * crate::collapse::LEAST_STEP,
                        "{id:?} {shape:?} {mm}: {h:e} s"
                    );
                }
            }
        }
    }

    #[test]
    fn the_biggest_designs_play_in_time_even_at_twenty_frames_a_second() {
        let weak = crate::reference::at_the_limit();
        let mut strong = weak.clone();
        for m in &mut strong.members {
            m.stock.section = crate::Section::new(crate::Shape::Tube, 300).unwrap();
        }
        for d in [weak, strong] {
            let mut s = Session::with_store(Store::default(), SiteId::TwoSpan);
            s.load_design(d);
            s.start_test();
            s.test.as_mut().unwrap().speed = 2.0;
            let mut clock = 0.0;
            for _ in 0..20 {
                s.advance(0.05);
                let t = s.test.as_ref().unwrap();
                if t.collapsing {
                    assert!(t.clock < STEP, "the fall is behind: {}", t.clock);
                } else {
                    clock += 0.1;
                    assert!((t.clock - clock).abs() < 1e-9, "{} of {clock} s", t.clock);
                }
            }
        }
    }

    #[test]
    fn a_step_spread_over_frames_gives_the_same_crossing_to_the_last_bit() {
        let site = SiteId::Creek.site();
        let d = with_a_thick_stub(SiteId::Creek, 1.0);
        let mut whole = Collapse::crossing(&d, &site);
        let mut parts = whole.clone();
        let mut pauses = 0;
        for _ in 0..60 {
            whole.step(STEP);
            while !parts.step_within(STEP, &mut 5_000.0) {
                pauses += 1;
            }
            assert_eq!(whole.time(), parts.time());
            assert_eq!(whole.joints(), parts.joints());
            assert_eq!(whole.peak_ratio(), parts.peak_ratio());
        }
        assert!(pauses > 60);
    }

    #[test]
    fn losing_a_spare_member_fails_the_test_without_a_collapse() {
        let mut s = creek();
        let site = s.site.clone();
        let stock = |mm| Stock {
            material: crate::MaterialId::Hsla,
            section: crate::Section::new(crate::Shape::Bar, mm).unwrap(),
        };
        let strong = crate::reference::braced(&site, 4.0, stock(150));
        let snaps = |d: &Design| {
            let mut c = Collapse::crossing(d, &site);
            while c.first_break().is_none() && c.front().unwrap() < site.span {
                c.step(STEP);
            }
            c.first_break().is_some_and(|t| t > 0.0)
        };
        let (spare, d) = (0..strong.members.len())
            .flat_map(|i| [30, 40, 50, 60].map(|mm| (i, mm)))
            .map(|(i, mm)| {
                let mut d = strong.clone();
                d.members[i].stock = stock(mm);
                (i, d)
            })
            .find(|(_, d)| snaps(d))
            .expect("one thin brace snaps under the truck");
        s.load_design(d);
        s.start_test();
        finish(&mut s);
        let t = s.test.as_ref().unwrap();
        assert_eq!(t.sim.outcome(), crate::Outcome::Survived);
        assert_eq!(t.failed_members(), [spare]);
        assert_eq!(s.store.stars(SiteId::Creek), 0);
        let card = crate::readout::test_card(&s).unwrap();
        assert!(card.title.ends_with("有桿件斷了"), "{}", card.title);
        assert!(card.detail.contains("橋沒有垮"), "{}", card.detail);
    }
}
