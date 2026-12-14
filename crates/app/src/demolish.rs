use critical_core::demolition::{self, Charge, FALL_DROP, Goal, Level, Plan, STEP, Verdict};
use critical_core::{Collapse, Design, Point, Shape, SiteId};
use egui::{
    Align, Align2, Color32, CornerRadius, Margin, Pos2, Rect, Response, RichText, Stroke, Ui, pos2,
    vec2,
};

use crate::app::{App, Mode, ToastKind};
use crate::canvas;
use crate::store::star_text;
use crate::theme::{self, *};
use crate::view::Camera;

const PICK: f32 = 12.0;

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
    pub blast: Option<Blast>,
}

impl Demolition {
    pub fn armed(&self) -> bool {
        self.blast.is_none()
    }
}

pub fn charge_name(c: Charge) -> &'static str {
    match c {
        Charge::Small => "小號",
        Charge::Medium => "中號",
        Charge::Large => "大號",
    }
}

fn charge_mark(c: Charge) -> &'static str {
    match c {
        Charge::Small => "小",
        Charge::Medium => "中",
        Charge::Large => "大",
    }
}

fn limit_text(c: Charge) -> String {
    if c.limit().is_finite() {
        format!(
            "切斷容許拉力 ≤ {} 的桿件",
            money(c.limit()).trim_start_matches('$')
        )
    } else {
        "什麼桿件都切得斷".to_string()
    }
}

impl App {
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
            blast: None,
        });
        self.mode = Mode::Demolish;
    }

    pub fn place_charge(&mut self, member: usize) {
        let Some(d) = &mut self.demolition else {
            return;
        };
        if !d.armed() {
            return;
        }
        let Some(m) = d.design.members.get(member) else {
            return;
        };
        if d.plan.get(&member) == Some(&d.charge) {
            d.plan.remove(&member);
            return;
        }
        if !d.charge.cuts(&m.stock) {
            let need = Charge::needed(&m.stock);
            let text = format!(
                "{}炸藥切不斷這根（容許拉力 {} kN），要{}",
                charge_name(d.charge),
                money(m.stock.tension_capacity()).trim_start_matches('$'),
                charge_name(need)
            );
            self.toast(text, ToastKind::Warn);
            return;
        }
        d.plan.insert(member, d.charge);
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
            self.toast("先點桿件放炸藥，再按引爆", ToastKind::Info);
            return;
        }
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
        while b.clock >= STEP && !b.collapse.finished() {
            b.collapse.step(STEP);
            b.clock -= STEP;
        }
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

pub fn stars_at(app: &App, id: SiteId) -> u8 {
    app.store
        .demolition_best(id)
        .map_or(0, |p| Level::of(id).stars(p, true))
}

pub fn member_mid(design: &Design, member: usize) -> Point {
    let m = &design.members[member];
    design.joints[m.a].lerp(design.joints[m.b], 0.5)
}

pub fn interact(app: &mut App, ui: &Ui, response: &Response) {
    let space = ui.input(|i| i.key_down(egui::Key::Space));
    let Some(d) = &app.demolition else { return };
    if !d.armed() {
        return;
    }
    let hit = response
        .interact_pointer_pos()
        .and_then(|at| canvas::member_at(&d.design, &app.camera, at, PICK));
    let Some(m) = hit else { return };
    if response.clicked_by(egui::PointerButton::Primary) && !space {
        app.place_charge(m);
    } else if response.secondary_clicked()
        && let Some(d) = &mut app.demolition
    {
        d.plan.remove(&m);
    }
}

pub fn hovering_member(app: &App, response: &Response) -> bool {
    let Some(d) = &app.demolition else {
        return false;
    };
    d.armed()
        && response
            .hover_pos()
            .and_then(|at| canvas::member_at(&d.design, &app.camera, at, PICK))
            .is_some()
}

pub fn draw(p: &egui::Painter, app: &App, ui: &Ui, response: &Response) {
    let Some(d) = &app.demolition else { return };
    let cam = app.camera;
    let site = &app.site;
    let deck_count = site.deck_count();
    goal_zone(p, &cam, app, &d.goal);

    if let Some(b) = &d.blast {
        canvas::deck(p, &cam, b.collapse.joints(), deck_count, true);
        canvas::wreck(p, &cam, site, &d.design, &b.collapse);
        if !b.collapse.finished() {
            ui.ctx().request_repaint();
        }
        return;
    }

    canvas::deck(p, &cam, &d.design.joints, deck_count, false);
    let hover = response
        .hover_pos()
        .and_then(|at| canvas::member_at(&d.design, &cam, at, PICK));
    for (i, m) in d.design.members.iter().enumerate() {
        let a = cam.to_screen(d.design.joints[m.a]);
        let b = cam.to_screen(d.design.joints[m.b]);
        let w = canvas::member_width(m.stock.section.size_mm, cam.scale);
        if hover == Some(i) {
            p.line_segment([a, b], Stroke::new(w + 8.0, MARKING_HALO));
        }
        canvas::draw_member(
            p,
            a,
            b,
            w,
            canvas::material_color(m.stock.material),
            m.stock.section.shape == Shape::Tube,
        );
    }
    for f in &site.fixed {
        if let Some(s) = f.support {
            canvas::support_symbol(p, &cam, f.at, s);
        }
    }
    for (j, q) in d.design.joints.iter().enumerate() {
        if d.design.joint_degree(j) > 0 || j < deck_count {
            canvas::joint_dot(p, cam.to_screen(*q), d.design.is_fixed(j), cam.scale);
        }
    }
    for (&m, &c) in &d.plan {
        charge_badge(p, cam.to_screen(member_mid(&d.design, m)), c);
    }
    if let Some(m) = hover {
        let stock = d.design.members[m].stock;
        let need = Charge::needed(&stock);
        let placed = d.plan.get(&m).copied();
        let action = match placed {
            Some(c) if c == d.charge => format!("點一下拿掉{}炸藥", charge_name(c)),
            Some(c) => format!(
                "已放{}；點一下換成{}",
                charge_name(c),
                charge_name(d.charge)
            ),
            None if d.charge.cuts(&stock) => {
                format!("點一下放{}炸藥", charge_name(d.charge))
            }
            None => format!("{}切不斷", charge_name(d.charge)),
        };
        response.clone().on_hover_text_at_pointer(format!(
            "#{}  {} mm\n容許拉力 {} kN，至少要{}\n{action}",
            m + 1,
            stock.label(),
            money(stock.tension_capacity()).trim_start_matches('$'),
            charge_name(need)
        ));
    }
}

fn charge_badge(p: &egui::Painter, c: Pos2, charge: Charge) {
    let r = match charge {
        Charge::Small => 9.0,
        Charge::Medium => 10.5,
        Charge::Large => 12.0,
    };
    p.circle(c, r + 2.0, Color32::WHITE, Stroke::NONE);
    p.circle(c, r, MARKING, Stroke::new(1.2, GRAPHITE));
    p.text(
        c + vec2(0.0, 0.5),
        Align2::CENTER_CENTER,
        charge_mark(charge),
        theme::bold(r * 1.1),
        Color32::WHITE,
    );
}

fn goal_zone(p: &egui::Painter, cam: &Camera, app: &App, goal: &Goal) {
    let site = &app.site;
    let n = site.deck_count() - 1;
    let x0 = goal.from as f64 * critical_core::site::PANEL;
    let x1 = goal.to as f64 * critical_core::site::PANEL;
    let zone = Rect::from_two_pos(
        cam.to_screen(Point::new(x0, -0.05)),
        cam.to_screen(Point::new(x1, -FALL_DROP)),
    );
    p.rect_filled(zone, 0.0, MARKING_WASH);
    let clip = p.with_clip_rect(zone.intersect(p.clip_rect()));
    let step = 9.0;
    let mut x = zone.left() - zone.height();
    while x < zone.right() {
        clip.line_segment(
            [pos2(x, zone.bottom()), pos2(x + zone.height(), zone.top())],
            Stroke::new(1.0, MARKING_HATCH),
        );
        x += step;
    }
    p.extend(egui::Shape::dashed_line(
        &[zone.left_bottom(), zone.right_bottom()],
        Stroke::new(1.4, MARKING),
        6.0,
        4.0,
    ));
    let label = p.layout_no_wrap(
        format!("落到這條線以下 −{FALL_DROP:.0} m"),
        theme::body(11.0),
        MARKING,
    );
    let at = pos2(zone.center().x - label.size().x / 2.0, zone.bottom() + 4.0);
    p.rect_filled(
        Rect::from_min_size(at - vec2(4.0, 1.0), label.size() + vec2(8.0, 2.0)),
        3.0,
        PAPER,
    );
    p.galley(at, label, MARKING);

    for (a, b) in [(0, goal.from), (goal.to, n)] {
        if a >= b {
            continue;
        }
        let l = cam.to_screen(Point::new(a as f64 * critical_core::site::PANEL, -0.6));
        let r = cam.to_screen(Point::new(b as f64 * critical_core::site::PANEL, -0.6));
        let st = Stroke::new(1.2, GRAPHITE_SOFT);
        p.line_segment([l + vec2(3.0, 0.0), r - vec2(3.0, 0.0)], st);
        for e in [l + vec2(3.0, 0.0), r - vec2(3.0, 0.0)] {
            p.line_segment([e - vec2(0.0, 4.0), e + vec2(0.0, 4.0)], st);
        }
        let text = p.layout_no_wrap("保留".to_string(), theme::body(11.0), GRAPHITE_SOFT);
        let at = pos2((l.x + r.x) / 2.0 - text.size().x / 2.0, l.y + 3.0);
        p.rect_filled(
            Rect::from_min_size(at - vec2(3.0, 0.0), text.size() + vec2(6.0, 0.0)),
            2.0,
            PAPER,
        );
        p.galley(at, text, GRAPHITE_SOFT);
    }
}

fn section_title(ui: &mut Ui, text: &str) {
    ui.add_space(4.0);
    ui.label(
        RichText::new(text)
            .font(theme::bold(13.0))
            .color(GRAPHITE_SOFT),
    );
}

pub fn tools(app: &mut App, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let (target, charge, armed) = (d.target, d.charge, d.armed());
    let (count, points) = (d.plan.len(), demolition::points(&d.plan));

    section_title(ui, "要炸的橋");
    let mut next = None;
    ui.horizontal(|ui| {
        for (t, text) in [(Target::Level, "關卡"), (Target::Sandbox, "我的設計")] {
            let b = egui::Button::selectable(target == t, text).min_size(vec2(84.0, 30.0));
            if ui.add(b).clicked() && target != t {
                next = Some(t);
            }
        }
    });
    let note = match target {
        Target::Level => "這個場地的參考橋。達成目標就記成績，用的點數越少星越多。",
        Target::Sandbox => "你畫的設計，複製一份來炸，不會改到原本的設計，也不計分。",
    };
    ui.label(
        RichText::new(note)
            .font(theme::body(12.0))
            .color(GRAPHITE_SOFT),
    );

    ui.add_space(10.0);
    ui.separator();
    section_title(ui, "炸藥");
    let mut picked = None;
    ui.add_enabled_ui(armed, |ui| {
        for c in Charge::ALL {
            let text = format!("{}  {} 點", charge_name(c), c.points());
            let b = egui::Button::selectable(charge == c, text)
                .min_size(vec2(ui.available_width(), 30.0));
            if ui.add(b).on_hover_text(limit_text(c)).clicked() {
                picked = Some(c);
            }
            ui.label(
                RichText::new(limit_text(c))
                    .font(theme::body(11.5))
                    .color(MUTED),
            );
            ui.add_space(2.0);
        }
    });

    ui.add_space(8.0);
    ui.separator();
    section_title(ui, "已放的炸藥");
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("{count} 處，共 {points} 點")).font(theme::bold(15.0)));
    });
    let mut clear = false;
    if ui
        .add_enabled(count > 0 && armed, egui::Button::new("清除炸藥"))
        .clicked()
    {
        clear = true;
    }

    if let Some(t) = next {
        app.start_demolish(t);
    } else if let Some(d) = &mut app.demolition
        && let Some(c) = picked
    {
        d.charge = c;
    }
    if clear {
        app.clear_charges();
    }
}

pub fn inspector(app: &mut App, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    section_title(ui, &format!("場地 {} · {}", app.site.number, app.site.name));
    ui.add_space(2.0);
    let title = match d.target {
        Target::Level => d.goal.title(&app.site).to_string(),
        Target::Sandbox => "沙盒".to_string(),
    };
    egui::Frame::new()
        .fill(PAPER)
        .corner_radius(CornerRadius::same(6))
        .inner_margin(Margin::same(12))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(title).font(theme::bold(20.0)));
            let detail = match d.target {
                Target::Level => d.goal.detail(&app.site),
                Target::Sandbox => "看看要炸哪幾根，整段橋面才會掉進河谷。".to_string(),
            };
            ui.label(RichText::new(detail).color(GRAPHITE_SOFT));
            ui.add_space(4.0);
            ui.label(
                RichText::new(format!(
                    "橋面中點比原本低 {FALL_DROP:.0} m 以上算掉下去；留在原位的要低不到 0.3 m。"
                ))
                .font(theme::body(11.5))
                .color(MUTED),
            );
        });

    if let Some(level) = d.level {
        ui.add_space(10.0);
        section_title(ui, "成績");
        let best = app.store.demolition_best(app.site.id);
        egui::Frame::new()
            .fill(PAPER)
            .corner_radius(CornerRadius::same(6))
            .inner_margin(Margin::same(10))
            .show(ui, |ui| {
                ui.set_width(ui.available_width());
                kv(ui, "★ 門檻", "達成目標".to_string());
                kv(ui, "★★ 門檻", format!("≤ {} 點", level.good));
                kv(ui, "★★★ 門檻", format!("≤ {} 點", level.par));
                kv(
                    ui,
                    "你的最佳",
                    best.map_or("—".into(), |p| format!("{p} 點")),
                );
            });
    }

    ui.add_space(10.0);
    section_title(ui, "怎麼玩");
    for line in [
        "選炸藥大小，點桿件放上去；同一根再點一次拿掉，按右鍵也可以。",
        "炸藥只切得斷夠細的桿件。滑鼠移到桿件上看它要多大的炸藥。",
        "切斷之後，剩下的桿件重算受力：不穩定或超載就會一路垮下去。",
    ] {
        ui.label(RichText::new(line).color(GRAPHITE_SOFT));
        ui.add_space(2.0);
    }
}

fn kv(ui: &mut Ui, key: &str, value: String) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(key).color(GRAPHITE_SOFT));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            ui.label(RichText::new(value));
        });
    });
}

pub fn bar(app: &mut App, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let state = match &d.blast {
        None if d.plan.is_empty() => "還沒放炸藥".to_string(),
        None => format!(
            "炸藥 {} 處，共 {} 點",
            d.plan.len(),
            demolition::points(&d.plan)
        ),
        Some(b) if b.verdict.is_none() => "引爆中…".to_string(),
        Some(b) => format!("引爆完成，用了 {} 點", b.points),
    };
    if crate::panels::is_compact(ui) {
        let (charge, armed) = (d.charge, d.armed());
        ui.horizontal(|ui| ui.label(RichText::new(state)));
        let mut picked = None;
        ui.horizontal(|ui| {
            ui.add_enabled_ui(armed, |ui| {
                for c in Charge::ALL {
                    let text = format!("{}  {} 點", charge_name(c), c.points());
                    let b = egui::Button::selectable(charge == c, text).min_size(vec2(0.0, 32.0));
                    if ui.add(b).on_hover_text(limit_text(c)).clicked() {
                        picked = Some(c);
                    }
                }
            });
        });
        if let Some(c) = picked
            && let Some(d) = &mut app.demolition
        {
            d.charge = c;
        }
        return;
    }
    ui.horizontal(|ui| {
        ui.label(RichText::new(state));
        ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| {
            let hint = if d.armed() {
                "點桿件放炸藥　[ ] 換大小　Esc 回到設計"
            } else {
                "R 重新放炸藥　Esc 回到設計"
            };
            ui.label(RichText::new(hint).color(MUTED));
        });
    });
}

pub fn result(app: &mut App, ui: &mut Ui) {
    let Some(d) = &app.demolition else { return };
    let Some(b) = &d.blast else { return };
    let Some(v) = &b.verdict else { return };
    let rect = ui.max_rect();
    let mut again = false;
    let mut clear = false;
    let n = v.drops.len();
    egui::Area::new(egui::Id::unique("demolition-result"))
        .fixed_pos(egui::pos2(rect.center().x - 170.0, rect.top() + 18.0))
        .show(ui.ctx(), |ui| {
            egui::Frame::new()
                .fill(Color32::WHITE)
                .stroke(Stroke::new(1.0, GRID))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(Margin::same(16))
                .shadow(egui::epaint::Shadow {
                    offset: [0, 4],
                    blur: 18,
                    spread: 0,
                    color: Color32::from_black_alpha(28),
                })
                .show(ui, |ui| {
                    ui.set_width(308.0);
                    match d.level {
                        Some(level) if v.achieved => {
                            let stars = level.stars(b.points, true);
                            ui.label(
                                RichText::new("目標達成")
                                    .font(theme::bold(18.0))
                                    .color(PASS),
                            );
                            ui.label(
                                RichText::new(star_text(stars))
                                    .font(theme::body(24.0))
                                    .color(SAFETY_DEEP),
                            );
                            ui.label(
                                RichText::new(format!("用了 {} 點炸藥", b.points))
                                    .font(theme::bold(15.0)),
                            );
                            let next = match stars {
                                3 => "最少點數。換一個場地挑戰看看".to_string(),
                                2 => format!("壓到 {} 點以下可以拿到三顆星", level.par),
                                _ => format!("壓到 {} 點以下可以拿到兩顆星", level.good),
                            };
                            ui.label(RichText::new(next).color(GRAPHITE_SOFT));
                        }
                        Some(_) => {
                            ui.label(
                                RichText::new("沒有達成目標")
                                    .font(theme::bold(17.0))
                                    .color(GRAPHITE),
                            );
                            let (stayed, extra) = v.misses(&d.goal);
                            let mut lines = Vec::new();
                            if v.fallen() == 0 && extra == 0 {
                                lines.push(
                                    "剩下的桿件還撐得住，橋沒有倒。試試切斷別的桿件。".to_string(),
                                );
                            } else {
                                if stayed > 0 {
                                    lines.push(format!("還有 {stayed} 格該掉的橋面沒掉下去。"));
                                }
                                if extra > 0 {
                                    lines.push(format!("多垮了 {extra} 格該留著的橋面。"));
                                }
                            }
                            ui.label(RichText::new(lines.join("\n")).color(GRAPHITE_SOFT));
                        }
                        None => {
                            ui.label(
                                RichText::new(format!("橋面掉了 {} / {n} 格", v.fallen()))
                                    .font(theme::bold(18.0)),
                            );
                            ui.label(
                                RichText::new(format!("用了 {} 點炸藥。沙盒不計分。", b.points))
                                    .color(GRAPHITE_SOFT),
                            );
                        }
                    }
                    ui.add_space(8.0);
                    ui.horizontal(|ui| {
                        if crate::panels::primary_button(ui, "重新放炸藥", true).clicked() {
                            again = true;
                        }
                        if ui.button("清除炸藥").clicked() {
                            clear = true;
                        }
                    });
                });
        });
    if again {
        app.rearm();
    } else if clear {
        app.clear_charges();
    }
}
