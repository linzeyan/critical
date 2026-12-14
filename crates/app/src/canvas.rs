use critical_core::analysis::{AXLES, TRUCK_LENGTH};
use critical_core::geom::segment_distance;
use critical_core::site::PANEL;
use critical_core::{
    Collapse, Design, FixedKind, MaterialId, Point, Shape, Site, Stability, Support,
};
use egui::{
    Align2, Color32, PointerButton, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2,
    epaint::PathShape, pos2, vec2,
};

use crate::app::{Anchor, App, Drag, Mode, ToastKind, Tool};
use crate::theme::{self, *};
use crate::view::Camera;

const JOINT_HIT: f32 = 11.0;
const MEMBER_HIT: f32 = 7.0;
const SLAB: f64 = 0.3;
const HIGHLIGHT: Color32 = Color32::from_rgba_premultiplied(0xC9, 0xB5, 0x2A, 0xB4);
const MECHANISM_PLAY: f64 = 2.5 * std::f64::consts::PI / 2.4;

pub fn show(app: &mut App, ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    app.camera.rect = rect;
    if app.needs_fit && rect.width() > 50.0 {
        app.camera.fit(&app.site);
        app.needs_fit = false;
    }

    navigate(app, ui, &response);
    match app.mode {
        Mode::Design => interact(app, ui, &response),
        Mode::Demolish => crate::demolish::interact(app, ui, &response),
        Mode::Test => {}
    }

    let painter = ui.painter_at(rect);
    background(&painter, app);
    site(&painter, app);
    match app.mode {
        Mode::Design => design(&painter, app, ui, &response),
        Mode::Test => test(&painter, app, ui),
        Mode::Demolish => crate::demolish::draw(&painter, app, ui, &response),
    }
    toast(&painter, app, rect);
    if response.hovered() {
        let cursor = match (app.mode, app.tool, &app.drag) {
            (_, _, Some(Drag::Pan)) => egui::CursorIcon::Grabbing,
            (Mode::Design, Tool::Joint | Tool::Member, _) => egui::CursorIcon::Crosshair,
            (Mode::Demolish, _, _) if crate::demolish::hovering_member(app, &response) => {
                egui::CursorIcon::PointingHand
            }
            _ => egui::CursorIcon::Default,
        };
        ui.ctx().set_cursor_icon(cursor);
    }
}

fn navigate(app: &mut App, ui: &Ui, response: &Response) {
    let (scroll, zoom, space, touch) = ui.input(|i| {
        (
            i.translation_delta(),
            i.zoom_delta(),
            i.key_down(egui::Key::Space),
            i.multi_touch(),
        )
    });
    let touch = touch.filter(|t| response.rect.contains(t.center_pos));
    if response.hovered() || touch.is_some() {
        if let Some(p) = touch.map(|t| t.center_pos).or(response.hover_pos())
            && zoom != 1.0
        {
            app.camera.zoom_at(p, zoom);
        }
        if scroll != Vec2::ZERO {
            app.camera.pan(scroll);
        }
    }
    if touch.is_some() {
        if let Some(Drag::Move { before, .. }) = app.drag.take() {
            app.design = before;
        }
        app.drag = Some(Drag::Pan);
        return;
    }
    let panning = response.dragged_by(PointerButton::Middle)
        || response.dragged_by(PointerButton::Secondary) && app.mode == Mode::Test
        || (space && response.dragged_by(PointerButton::Primary));
    if panning {
        if !matches!(app.drag, Some(Drag::Move { .. })) {
            app.drag = Some(Drag::Pan);
        }
        app.camera.pan(response.drag_delta());
    } else if matches!(app.drag, Some(Drag::Pan)) && !response.dragged() {
        app.drag = None;
    }
}

pub fn hit_joint(app: &App, cam: &Camera, at: Pos2) -> Option<usize> {
    app.design
        .joints
        .iter()
        .enumerate()
        .map(|(i, p)| (i, cam.to_screen(*p).distance(at)))
        .filter(|(_, d)| *d <= JOINT_HIT)
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|(i, _)| i)
}

pub fn hit_member(app: &App, cam: &Camera, at: Pos2) -> Option<usize> {
    member_at(&app.design, cam, at, MEMBER_HIT)
}

pub fn member_at(design: &Design, cam: &Camera, at: Pos2, reach: f32) -> Option<usize> {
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

fn anchor_at(app: &App, at: Pos2) -> Anchor {
    match hit_joint(app, &app.camera, at) {
        Some(j) => Anchor::Joint(j),
        None => Anchor::Free(app.camera.to_world(at).snapped(app.grid)),
    }
}

fn anchor_point(app: &App, a: Anchor) -> Point {
    match a {
        Anchor::Joint(j) => app.design.joints[j],
        Anchor::Free(p) => p,
    }
}

fn connect(app: &mut App, from: Anchor, to: Anchor) -> Option<usize> {
    let stock = app.stock;
    let resolve = |d: &mut critical_core::Design, site: &critical_core::Site, a: Anchor| match a {
        Anchor::Joint(j) => Ok(j),
        Anchor::Free(p) => match d.find_joint(p) {
            Some(j) => Ok(j),
            None => d.add_joint(site, p),
        },
    };
    app.edit(|d, site| {
        let a = resolve(d, site, from)?;
        let b = resolve(d, site, to)?;
        d.add_member(a, b, stock)?;
        Ok(b)
    })
}

fn member_click(app: &mut App, to: Anchor) {
    match app.pending {
        None => {
            if let Anchor::Free(p) = to
                && !app.site.can_place(p)
            {
                app.toast(
                    critical_core::EditError::OutsideSite.message(),
                    ToastKind::Warn,
                );
            } else {
                app.pending = Some(to);
            }
        }
        Some(from) => {
            if anchor_point(app, to).dist(anchor_point(app, from)) < 1e-6 {
                app.pending = None;
            } else if let Some(end) = connect(app, from, to) {
                app.pending = Some(Anchor::Joint(end));
            }
        }
    }
}

fn interact(app: &mut App, ui: &Ui, response: &Response) {
    let (shift, space, origin) = ui.input(|i| {
        (
            i.modifiers.shift || i.modifiers.command,
            i.key_down(egui::Key::Space),
            i.pointer.press_origin(),
        )
    });
    let pointer = response.interact_pointer_pos().or(response.hover_pos());

    if response.drag_started_by(PointerButton::Primary)
        && !space
        && !matches!(app.drag, Some(Drag::Pan))
    {
        let at = origin.or(pointer).unwrap_or_default();
        match app.tool {
            Tool::Select => {
                if let Some(j) = hit_joint(app, &app.camera, at) {
                    if !app.selection.joints.contains(&j) {
                        if !shift {
                            app.selection.clear();
                        }
                        app.selection.joints.insert(j);
                    }
                    let joints: Vec<usize> = app
                        .selection
                        .joints
                        .iter()
                        .copied()
                        .filter(|&j| !app.design.is_fixed(j))
                        .collect();
                    if joints.is_empty() {
                        app.toast(
                            critical_core::EditError::FixedJoint.message(),
                            ToastKind::Warn,
                        );
                    } else {
                        app.drag = Some(Drag::Move {
                            before: app.design.clone(),
                            grab: app.camera.to_world(at),
                            joints,
                        });
                    }
                } else {
                    app.drag = Some(Drag::Marquee {
                        from: app.camera.to_world(at),
                    });
                }
            }
            Tool::Member => {
                let from = anchor_at(app, at);
                app.drag = Some(Drag::Member { from });
            }
            Tool::Joint | Tool::Erase => {}
        }
    }

    if response.dragged_by(PointerButton::Primary)
        && let (
            Some(Drag::Move {
                before,
                grab,
                joints,
            }),
            Some(p),
        ) = (&app.drag, pointer)
    {
        let world = app.camera.to_world(p);
        let delta = (world - *grab).snapped(app.grid);
        let mut moved = before.clone();
        let ok = joints.iter().all(|&j| {
            let target = before.joints[j] + delta;
            moved.move_joint(&app.site, j, target).is_ok()
        });
        if ok {
            app.design = moved;
        }
    }

    if response.drag_stopped() {
        match app.drag.take() {
            Some(Drag::Move { before, .. }) => app.commit(before),
            Some(Drag::Marquee { from }) => {
                if let Some(p) = pointer {
                    let to = app.camera.to_world(p);
                    let (x0, x1) = (from.x.min(to.x), from.x.max(to.x));
                    let (y0, y1) = (from.y.min(to.y), from.y.max(to.y));
                    let inside = |q: Point| q.x >= x0 && q.x <= x1 && q.y >= y0 && q.y <= y1;
                    if !shift {
                        app.selection.clear();
                    }
                    for (j, q) in app.design.joints.iter().enumerate() {
                        if inside(*q) {
                            app.selection.joints.insert(j);
                        }
                    }
                    for (i, m) in app.design.members.iter().enumerate() {
                        if inside(app.design.joints[m.a]) && inside(app.design.joints[m.b]) {
                            app.selection.members.insert(i);
                        }
                    }
                    sync_stock(app);
                }
            }
            Some(Drag::Member { from }) => {
                if let Some(p) = pointer {
                    let to = anchor_at(app, p);
                    if anchor_point(app, to).dist(anchor_point(app, from)) < 1e-6 {
                        member_click(app, to);
                    } else if let Some(end) = connect(app, from, to) {
                        app.pending = Some(Anchor::Joint(end));
                    }
                }
            }
            _ => {}
        }
    }

    if response.clicked_by(PointerButton::Primary) && !space {
        let Some(at) = pointer else { return };
        match app.tool {
            Tool::Select => {
                let joint = hit_joint(app, &app.camera, at);
                let member = joint
                    .is_none()
                    .then(|| hit_member(app, &app.camera, at))
                    .flatten();
                if !shift {
                    app.selection.clear();
                }
                if let Some(j) = joint {
                    toggle(&mut app.selection.joints, j);
                } else if let Some(m) = member {
                    toggle(&mut app.selection.members, m);
                }
                sync_stock(app);
            }
            Tool::Joint => {
                if hit_joint(app, &app.camera, at).is_none() {
                    let p = app.camera.to_world(at).snapped(app.grid);
                    app.edit(|d, site| d.add_joint(site, p));
                }
            }
            Tool::Member => member_click(app, anchor_at(app, at)),
            Tool::Erase => {
                if let Some(j) = hit_joint(app, &app.camera, at) {
                    app.edit(|d, _| d.remove_joint(j));
                } else if let Some(m) = hit_member(app, &app.camera, at) {
                    app.edit(|d, _| d.remove_member(m));
                }
            }
        }
    }

    if response.secondary_clicked() {
        app.pending = None;
        if app.tool == Tool::Select {
            app.selection.clear();
        }
    }
}

fn toggle(set: &mut std::collections::BTreeSet<usize>, v: usize) {
    if !set.remove(&v) {
        set.insert(v);
    }
}

pub fn sync_stock(app: &mut App) {
    if let Some(&m) = app.selection.members.first()
        && let Some(member) = app.design.members.get(m)
    {
        app.stock = member.stock;
    }
}

fn background(p: &egui::Painter, app: &App) {
    let cam = &app.camera;
    let r = cam.rect;
    p.rect_filled(r, 0.0, PAPER);
    let tl = cam.to_world(r.left_top());
    let br = cam.to_world(r.right_bottom());
    let mut minor = app.grid;
    while minor as f32 * cam.scale < 9.0 {
        minor *= 2.0;
    }
    let major = if PANEL as f32 * cam.scale < 40.0 {
        PANEL * 2.0
    } else {
        PANEL
    };
    let lines = |step: f64, color: Color32| {
        let mut x = (tl.x / step).floor() * step;
        while x <= br.x {
            let sx = cam.to_screen(Point::new(x, 0.0)).x;
            p.line_segment(
                [pos2(sx, r.top()), pos2(sx, r.bottom())],
                Stroke::new(1.0, color),
            );
            x += step;
        }
        let mut y = (br.y / step).floor() * step;
        while y <= tl.y {
            let sy = cam.to_screen(Point::new(0.0, y)).y;
            p.line_segment(
                [pos2(r.left(), sy), pos2(r.right(), sy)],
                Stroke::new(1.0, color),
            );
            y += step;
        }
    };
    lines(minor, GRID_FAINT);
    lines(major, GRID);

    let label_step = if cam.scale > 26.0 { 2.0 } else { 4.0 };
    let mut y = (br.y / label_step).ceil() * label_step;
    let covered = app.site.ground_y(tl.x) + 1.0;
    while y <= tl.y {
        if y < covered {
            y += label_step;
            continue;
        }
        let sy = cam.to_screen(Point::new(0.0, y)).y;
        let text = if y.abs() < 1e-9 {
            "±0".to_string()
        } else {
            format!("{:+}", y as i64)
        };
        p.text(
            pos2(r.left() + 6.0, sy - 2.0),
            Align2::LEFT_BOTTOM,
            text,
            theme::mono(11.0),
            MUTED,
        );
        y += label_step;
    }
}

fn earth_polygon(p: &egui::Painter, cam: &Camera, ground: &[Point], fill: Color32) {
    let bottom = cam.rect.bottom() + 10.0;
    for w in ground.windows(2) {
        let a = cam.to_screen(w[0]);
        let b = cam.to_screen(w[1]);
        if (b.x - a.x).abs() < 0.01 {
            continue;
        }
        p.add(egui::Shape::convex_polygon(
            vec![a, b, pos2(b.x, bottom), pos2(a.x, bottom)],
            fill,
            Stroke::NONE,
        ));
    }
}

fn site(p: &egui::Painter, app: &App) {
    let cam = &app.camera;
    let s = &app.site;
    let design = app.mode == Mode::Design;

    if design {
        let region = Rect::from_two_pos(
            cam.to_screen(Point::new(s.x_min, s.max_y)),
            cam.to_screen(Point::new(s.x_max, s.min_y)),
        );
        p.rect_filled(
            region,
            0.0,
            Color32::from_rgba_unmultiplied(255, 255, 255, 70),
        );
    }

    let ground = &s.ground;
    let mut wet = Vec::new();
    for w in ground.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.y < s.water_y {
            wet.push(a);
        }
        if (a.y - s.water_y) * (b.y - s.water_y) < 0.0 {
            let t = (s.water_y - a.y) / (b.y - a.y);
            wet.push(a.lerp(b, t));
        }
    }
    if wet.len() >= 3 {
        let pts: Vec<Pos2> = wet.iter().map(|q| cam.to_screen(*q)).collect();
        p.add(egui::Shape::convex_polygon(pts, WATER, Stroke::NONE));
        let l = cam.to_screen(wet[0]);
        let r = cam.to_screen(*wet.last().unwrap());
        p.line_segment([l, r], Stroke::new(1.5, WATER_LINE));
        let mut x = l.x + 18.0;
        while x < r.x - 18.0 {
            let y = l.y + 7.0;
            p.line_segment(
                [pos2(x, y), pos2(x + 10.0, y)],
                Stroke::new(1.0, WATER_LINE),
            );
            x += 34.0;
        }
    }

    earth_polygon(p, cam, ground, EARTH);
    let line: Vec<Pos2> = ground.iter().map(|q| cam.to_screen(*q)).collect();
    p.add(PathShape::line(line.clone(), Stroke::new(2.0, GRAPHITE)));
    let tick = 9.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let n = (len / 11.0).floor() as usize;
        for i in 0..n {
            let q = a + (b - a) * ((i as f32 + 0.5) / n.max(1) as f32);
            p.line_segment(
                [q, q + vec2(-tick * 0.7, tick * 0.7)],
                Stroke::new(1.0, GRAPHITE_SOFT),
            );
        }
    }

    for (start, dir) in [(0.0, -1.0), (s.span, 1.0)] {
        let mut end = start;
        let mut tunnel = false;
        for k in 1..=160 {
            let x = start + dir * k as f64 * 0.25;
            if s.ground_y(x) > -0.05 {
                tunnel = true;
                break;
            }
            end = x;
        }
        let (x0, x1) = if dir < 0.0 {
            (end, start)
        } else {
            (start, end)
        };
        let fill = Rect::from_two_pos(
            cam.to_screen(Point::new(x0, -0.5)),
            cam.to_screen(Point::new(x1, 0.0)),
        );
        p.rect_filled(fill, 0.0, EARTH);
        let road = Rect::from_two_pos(
            cam.to_screen(Point::new(x0, 0.0)),
            cam.to_screen(Point::new(x1, SLAB)),
        );
        p.rect_filled(road, 0.0, Color32::from_rgb(0xA9, 0xB0, 0xA5));
        p.line_segment(
            [road.left_top(), road.right_top()],
            Stroke::new(1.2, GRAPHITE),
        );
        if tunnel {
            let c = cam.to_screen(Point::new(end, SLAB));
            let r = cam.scale * 2.4;
            let base = cam.to_screen(Point::new(end + dir * 1.2, SLAB));
            p.add(egui::Shape::convex_polygon(
                vec![
                    c,
                    c + vec2(0.0, -r),
                    pos2(base.x, c.y - r),
                    pos2(base.x, c.y),
                ],
                GRAPHITE,
                Stroke::NONE,
            ));
        }
    }

    let concrete = |p: &egui::Painter, x0: f64, x1: f64, y0: f64, y1: f64| {
        let r = Rect::from_two_pos(
            cam.to_screen(Point::new(x0, y1)),
            cam.to_screen(Point::new(x1, y0)),
        );
        p.rect_filled(r, 1.0, CONCRETE);
        p.rect_stroke(r, 1.0, Stroke::new(1.2, GRAPHITE), StrokeKind::Inside);
        let step = 7.0;
        let mut y = r.top() + 4.0;
        let mut row = 0;
        while y < r.bottom() - 2.0 {
            let mut x = r.left() + 4.0 + if row % 2 == 0 { 0.0 } else { step / 2.0 };
            while x < r.right() - 2.0 {
                p.circle_filled(pos2(x, y), 0.9, GRAPHITE_SOFT);
                x += step;
            }
            y += step;
            row += 1;
        }
    };
    let seat = -0.55;
    for f in &s.fixed {
        match f.kind {
            FixedKind::Abutment => {
                let x = f.at.x;
                let (x0, x1) = if x < s.span / 2.0 {
                    (x - 1.8, x + 0.6)
                } else {
                    (x - 0.6, x + 1.8)
                };
                concrete(p, x0, x1, seat - 3.0, seat);
            }
            FixedKind::ArchAbutment => {
                let x = f.at.x;
                let (x0, x1) = if x < s.span / 2.0 {
                    (x - 1.2, x + 0.8)
                } else {
                    (x - 0.8, x + 1.2)
                };
                concrete(p, x0, x1, f.at.y - 2.2, f.at.y - 0.55);
            }
            FixedKind::Anchorage => {
                concrete(p, f.at.x - 1.0, f.at.x + 1.0, f.at.y - 2.0, f.at.y - 0.4);
            }
            FixedKind::Pier => {
                let base = s.ground_y(f.at.x);
                concrete(p, f.at.x - 0.7, f.at.x + 0.7, base, seat);
                concrete(p, f.at.x - 1.1, f.at.x + 1.1, seat - 0.6, seat);
            }
            FixedKind::Deck => {}
        }
    }

    if design {
        for (y, label) in [(s.max_y, "可建範圍上限"), (s.min_y, "可建範圍下限")] {
            let a = cam.to_screen(Point::new(s.x_min, y));
            let b = cam.to_screen(Point::new(s.x_max, y));
            p.extend(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1.0, GRAPHITE_SOFT),
                6.0,
                5.0,
            ));
            let galley = p.layout_no_wrap(
                format!("{label} {:+} m", y as i64),
                theme::body(11.0),
                GRAPHITE_SOFT,
            );
            let pos = if y > 0.0 {
                pos2(b.x - galley.size().x, b.y - galley.size().y - 3.0)
            } else {
                pos2(b.x - galley.size().x, b.y + 3.0)
            };
            p.rect_filled(
                Rect::from_min_size(pos - vec2(3.0, 0.0), galley.size() + vec2(6.0, 0.0)),
                2.0,
                PAPER,
            );
            p.galley(pos, galley, GRAPHITE_SOFT);
        }
    }

    let y = s.max_y + 1.6;
    let a = cam.to_screen(Point::new(0.0, y));
    let b = cam.to_screen(Point::new(s.span, y));
    let dim = Stroke::new(1.0, GRAPHITE_SOFT);
    p.line_segment([a, b], dim);
    for (e, x) in [(a, 0.0), (b, s.span)] {
        p.line_segment(
            [e + vec2(-4.0, 4.0), e + vec2(4.0, -4.0)],
            Stroke::new(1.6, GRAPHITE),
        );
        let foot = cam.to_screen(Point::new(x, s.max_y + 0.3));
        p.line_segment([pos2(e.x, e.y - 6.0), foot], dim);
    }
    let label = format!("跨度 {} m", s.span as i64);
    let galley = p.layout_no_wrap(label, theme::mono_bold(12.0), GRAPHITE);
    let bg = Rect::from_center_size(
        pos2((a.x + b.x) / 2.0, a.y),
        galley.size() + vec2(10.0, 2.0),
    );
    p.rect_filled(bg, 2.0, PAPER);
    p.galley(bg.min + vec2(5.0, 1.0), galley, GRAPHITE);
}

pub fn support_symbol(p: &egui::Painter, cam: &Camera, at: Point, support: Support) {
    let c = cam.to_screen(at);
    let s = (cam.scale * 0.45).clamp(6.0, 16.0);
    let tri = vec![c, c + vec2(-s, s * 1.3), c + vec2(s, s * 1.3)];
    p.add(egui::Shape::convex_polygon(
        tri,
        PAPER,
        Stroke::new(1.4, GRAPHITE),
    ));
    let base = c.y + s * 1.3;
    match support {
        Support::Pin => {
            p.line_segment(
                [pos2(c.x - s * 1.4, base), pos2(c.x + s * 1.4, base)],
                Stroke::new(1.4, GRAPHITE),
            );
        }
        Support::Roller => {
            let r = s * 0.28;
            for dx in [-s * 0.55, s * 0.55] {
                p.circle(
                    pos2(c.x + dx, base + r),
                    r,
                    PAPER,
                    Stroke::new(1.2, GRAPHITE),
                );
            }
            let y = base + 2.0 * r;
            p.line_segment(
                [pos2(c.x - s * 1.4, y), pos2(c.x + s * 1.4, y)],
                Stroke::new(1.4, GRAPHITE),
            );
        }
    }
}

pub fn material_color(m: MaterialId) -> Color32 {
    match m {
        MaterialId::Carbon => GRAPHITE,
        MaterialId::Hsla => Color32::from_rgb(0x2F, 0x55, 0x5E),
        MaterialId::Quenched => Color32::from_rgb(0x5B, 0x3F, 0x66),
    }
}

pub fn member_width(size_mm: u16, scale: f32) -> f32 {
    ((1.2 + size_mm as f32 / 48.0) * (scale / 22.0).sqrt()).clamp(1.6, 16.0)
}

pub fn draw_member(p: &egui::Painter, a: Pos2, b: Pos2, width: f32, color: Color32, hollow: bool) {
    p.line_segment([a, b], Stroke::new(width, color));
    if hollow && width >= 4.5 {
        p.line_segment([a, b], Stroke::new(width - 2.6, PAPER));
    }
}

pub fn deck(p: &egui::Painter, cam: &Camera, joints: &[Point], deck_count: usize, cracked: bool) {
    for i in 0..deck_count - 1 {
        let (a, b) = (joints[i], joints[i + 1]);
        let segs: Vec<(Point, Point)> = if cracked && a.dist(b) > PANEL * 1.08 {
            let dir = (b - a).scale(1.0 / a.dist(b));
            let half = PANEL / 2.0 - 0.15;
            vec![(a, a + dir.scale(half)), (b - dir.scale(half), b)]
        } else {
            vec![(a, b)]
        };
        for (u, v) in segs {
            let n = Point::new(-(v.y - u.y), v.x - u.x);
            let n = n.scale(SLAB / n.len().max(1e-9));
            let quad = vec![
                cam.to_screen(u),
                cam.to_screen(v),
                cam.to_screen(v + n),
                cam.to_screen(u + n),
            ];
            p.add(egui::Shape::convex_polygon(
                quad,
                Color32::from_rgba_unmultiplied(0xB9, 0xBF, 0xB4, 150),
                Stroke::new(1.0, GRAPHITE_SOFT),
            ));
        }
    }
}

pub fn joint_dot(p: &egui::Painter, c: Pos2, fixed: bool, scale: f32) {
    let r = (scale * 0.2).clamp(3.5, 6.0);
    if fixed {
        p.circle(c, r, GRAPHITE, Stroke::new(1.2, GRAPHITE));
    } else {
        p.circle(c, r, Color32::WHITE, Stroke::new(1.6, GRAPHITE));
    }
}

fn design(p: &egui::Painter, app: &mut App, ui: &Ui, response: &Response) {
    let cam = app.camera;
    let d = &app.design;
    let deck_count = app.site.deck_count();
    deck(p, &cam, &d.joints, deck_count, false);

    let pointer = response.hover_pos();
    let hover_joint = pointer.and_then(|at| hit_joint(app, &cam, at));
    let hover_member = pointer
        .filter(|_| hover_joint.is_none())
        .and_then(|at| hit_member(app, &cam, at));

    let ratios = app.show_ratios && app.analysis.is_stable();
    for (i, m) in d.members.iter().enumerate() {
        let a = cam.to_screen(d.joints[m.a]);
        let b = cam.to_screen(d.joints[m.b]);
        let w = member_width(m.stock.section.size_mm, cam.scale);
        if app.selection.members.contains(&i) {
            p.line_segment([a, b], Stroke::new(w + 9.0, HIGHLIGHT));
        } else if hover_member == Some(i) && matches!(app.tool, Tool::Select | Tool::Erase) {
            let c = if app.tool == Tool::Erase {
                Color32::from_rgba_unmultiplied(0xC9, 0x3A, 0x2B, 90)
            } else {
                Color32::from_rgba_unmultiplied(0x2A, 0x2E, 0x29, 50)
            };
            p.line_segment([a, b], Stroke::new(w + 7.0, c));
        }
        let color = if ratios {
            let r = &app.analysis.members[i];
            let sign = if r.max_tension / r.tension_capacity
                >= r.max_compression / r.compression_capacity
            {
                1.0
            } else {
                -1.0
            };
            mix(GRID, force_color(sign), 0.3 + 0.7 * r.ratio.min(1.0) as f32)
        } else {
            material_color(m.stock.material)
        };
        draw_member(p, a, b, w, color, m.stock.section.shape == Shape::Tube);
        if ratios && app.analysis.members[i].ratio > 1.0 {
            fail_mark(p, a.lerp(b, 0.5));
        }
    }

    if let Stability::Unstable { mode, loose } = &app.analysis.stability
        && app.show_mechanism
        && !d.members.is_empty()
    {
        let age = app.now - app.mechanism_since;
        let amp = if age < MECHANISM_PLAY {
            ui.ctx().request_repaint();
            (age * 2.4).sin() * 0.7
        } else {
            0.7
        };
        let moved: Vec<Point> = d
            .joints
            .iter()
            .zip(mode)
            .map(|(q, m)| *q + m.scale(amp))
            .collect();
        let ghost = Color32::from_rgba_unmultiplied(0xC9, 0x3A, 0x2B, 150);
        for m in &d.members {
            let a = cam.to_screen(moved[m.a]);
            let b = cam.to_screen(moved[m.b]);
            p.extend(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1.6, ghost),
                5.0,
                4.0,
            ));
        }
        for &j in loose {
            p.circle_stroke(cam.to_screen(moved[j]), 7.0, Stroke::new(1.6, COMPRESSION));
        }
    }

    for f in app.site.fixed.iter() {
        if let Some(s) = f.support {
            support_symbol(p, &cam, f.at, s);
        }
    }
    for (j, q) in d.joints.iter().enumerate() {
        let c = cam.to_screen(*q);
        if app.selection.joints.contains(&j) {
            p.circle_filled(c, 11.0, HIGHLIGHT);
        } else if hover_joint == Some(j) {
            let ring = if app.tool == Tool::Erase {
                COMPRESSION
            } else {
                GRAPHITE_SOFT
            };
            p.circle_stroke(c, 9.5, Stroke::new(1.4, ring));
        }
        let spare = matches!(
            app.site.fixed.get(j).map(|f| f.kind),
            Some(FixedKind::ArchAbutment | FixedKind::Anchorage)
        );
        if spare && d.joint_degree(j) == 0 {
            p.circle(c, 5.0, PAPER, Stroke::new(1.6, GRAPHITE));
            continue;
        }
        joint_dot(p, c, d.is_fixed(j), cam.scale);
    }

    if d.members.is_empty() {
        let c = cam.to_screen(Point::new(app.site.span / 2.0, app.site.max_y * 0.55));
        let lines = [
            "從左邊橋台的節點按住，拖到另一個點，就畫出一根桿件",
            "用三角形把每個橋面節點撐起來，然後按「載重測試」",
        ];
        for (i, text) in lines.iter().enumerate() {
            p.text(
                c + vec2(0.0, i as f32 * 22.0),
                Align2::CENTER_CENTER,
                *text,
                theme::body(if i == 0 { 15.0 } else { 13.0 }),
                if i == 0 { GRAPHITE } else { GRAPHITE_SOFT },
            );
        }
    }

    let Some(at) = pointer else { return };
    let snapped = cam.to_world(at).snapped(app.grid);
    let rubber_from = match &app.drag {
        Some(Drag::Member { from }) => Some(*from),
        None if app.tool == Tool::Member => app.pending,
        _ => None,
    };
    if let Some(from) = rubber_from {
        let a = cam.to_screen(anchor_point(app, from));
        let target = hover_joint.map_or(snapped, |j| app.design.joints[j]);
        let b = cam.to_screen(target);
        let ok = hover_joint.is_some() || app.site.can_place(target);
        let color = if ok { GRAPHITE } else { COMPRESSION };
        p.extend(egui::Shape::dashed_line(
            &[a, b],
            Stroke::new(2.0, color),
            7.0,
            4.0,
        ));
        let len = anchor_point(app, from).dist(target);
        let galley = p.layout_no_wrap(format!("{len:.2} m"), theme::mono(11.0), GRAPHITE);
        let pos = b + vec2(12.0, -18.0);
        p.rect_filled(
            Rect::from_min_size(pos - vec2(3.0, 1.0), galley.size() + vec2(6.0, 2.0)),
            3.0,
            theme::PANEL,
        );
        p.galley(pos, galley, GRAPHITE);
    }
    if let Some(Drag::Marquee { from }) = &app.drag {
        let r = Rect::from_two_pos(cam.to_screen(*from), at);
        p.rect_filled(
            r,
            0.0,
            Color32::from_rgba_unmultiplied(0x24, 0x57, 0xC5, 18),
        );
        p.rect_stroke(r, 0.0, Stroke::new(1.0, TENSION), StrokeKind::Inside);
    }
    if matches!(app.tool, Tool::Joint | Tool::Member) && hover_joint.is_none() && response.hovered()
    {
        let c = cam.to_screen(snapped);
        if app.site.can_place(snapped) {
            p.circle_stroke(c, 5.0, Stroke::new(1.4, GRAPHITE_SOFT));
            p.circle_filled(c, 1.6, GRAPHITE_SOFT);
        } else {
            let s = 4.5;
            let st = Stroke::new(1.6, COMPRESSION);
            p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
            p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
        }
    }
    if let Some(m) = hover_member.filter(|_| app.tool == Tool::Select && app.drag.is_none()) {
        let member = &app.design.members[m];
        let len = app.design.length(m);
        response.clone().on_hover_text_at_pointer(format!(
            "#{}  {}\n長 {:.2} m",
            m + 1,
            member.stock.label(),
            len
        ));
    }
}

pub fn fail_mark(p: &egui::Painter, c: Pos2) {
    p.circle(c, 8.0, Color32::WHITE, Stroke::new(1.6, COMPRESSION));
    let s = 3.6;
    let st = Stroke::new(2.0, COMPRESSION);
    p.line_segment([c + vec2(-s, -s), c + vec2(s, s)], st);
    p.line_segment([c + vec2(-s, s), c + vec2(s, -s)], st);
}

fn deck_surface(joints: &[Point], deck_count: usize, span: f64, x: f64) -> Point {
    if x <= 0.0 {
        return Point::new(x, SLAB) + Point::new(0.0, joints[0].y);
    }
    if x >= span {
        return Point::new(x, SLAB + joints[deck_count - 1].y);
    }
    let i = ((x / PANEL).floor() as usize).min(deck_count - 2);
    let t = (x - i as f64 * PANEL) / PANEL;
    let a = joints[i];
    let b = joints[i + 1];
    let q = a.lerp(b, t);
    let n = Point::new(-(b.y - a.y), b.x - a.x);
    q + n.scale(SLAB / n.len().max(1e-9))
}

fn truck(
    p: &egui::Painter,
    cam: &Camera,
    joints: &[Point],
    deck_count: usize,
    span: f64,
    front: f64,
) {
    let wheel = 0.5;
    let rear_x = front + AXLES[2].0;
    let rear = deck_surface(joints, deck_count, span, rear_x);
    let fr = deck_surface(joints, deck_count, span, front);
    let dir = fr - rear;
    let len = dir.len().max(1e-6);
    let u = dir.scale(1.0 / len);
    let v = Point::new(-u.y, u.x);
    let origin = rear + v.scale(wheel);
    let k = len / TRUCK_LENGTH;
    let at = |x: f64, y: f64| cam.to_screen(origin + u.scale(x * k) + v.scale(y));

    let trailer = vec![at(-1.1, 0.55), at(6.2, 0.55), at(6.2, 3.7), at(-1.1, 3.7)];
    p.add(egui::Shape::convex_polygon(
        trailer,
        Color32::from_rgb(0xEE, 0xF1, 0xEA),
        Stroke::new(1.4, GRAPHITE),
    ));
    for x in [0.9, 2.7, 4.5] {
        p.line_segment([at(x, 0.85), at(x, 3.4)], Stroke::new(1.0, GRID));
    }
    let cab = vec![
        at(6.5, 0.55),
        at(9.9, 0.55),
        at(9.9, 2.2),
        at(9.2, 3.35),
        at(6.5, 3.35),
    ];
    p.add(egui::Shape::convex_polygon(
        cab,
        SAFETY,
        Stroke::new(1.4, GRAPHITE),
    ));
    let window = vec![at(7.9, 2.05), at(9.55, 2.05), at(9.0, 3.0), at(7.9, 3.0)];
    p.add(egui::Shape::convex_polygon(
        window,
        Color32::from_rgb(0xDD, 0xEA, 0xEE),
        Stroke::new(1.0, GRAPHITE),
    ));
    p.line_segment([at(-1.1, 0.5), at(9.9, 0.5)], Stroke::new(2.4, GRAPHITE));
    let r = (wheel as f32 * cam.scale).max(3.0);
    for (offset, _) in AXLES {
        let x = TRUCK_LENGTH + offset;
        let c = at(x, 0.0);
        p.circle(c, r, GRAPHITE, Stroke::NONE);
        p.circle_filled(c, r * 0.4, GRID);
    }
}

pub fn wreck(p: &egui::Painter, cam: &Camera, site: &Site, d: &Design, c: &Collapse) {
    let joints = c.joints();
    let deck_count = site.deck_count();
    let since = c.time();
    for (i, m) in d.members.iter().enumerate() {
        let a = cam.to_screen(joints[m.a]);
        let b = cam.to_screen(joints[m.b]);
        let w = member_width(m.stock.section.size_mm, cam.scale);
        match c.broken_at(i) {
            Some(at) => {
                let age = (since - at) as f32;
                if age < 0.6 {
                    let fade = 1.0 - age / 0.6;
                    let mid = a.lerp(b, 0.5);
                    let spread = 6.0 + age * 40.0;
                    let dir = (b - a).normalized();
                    let col =
                        Color32::from_rgba_unmultiplied(0xC9, 0x3A, 0x2B, (fade * 255.0) as u8);
                    p.line_segment([a, mid - dir * spread], Stroke::new(w, col));
                    p.line_segment([b, mid + dir * spread], Stroke::new(w, col));
                    if age < 0.25 {
                        p.circle_stroke(mid, 4.0 + age * 60.0, Stroke::new(2.0, col));
                    }
                }
            }
            None => draw_member(p, a, b, w, GRAPHITE, m.stock.section.shape == Shape::Tube),
        }
    }
    for f in &site.fixed {
        if let Some(s) = f.support {
            support_symbol(p, cam, f.at, s);
        }
    }
    for (j, q) in joints.iter().enumerate() {
        if d.joint_degree(j) > 0 || j < deck_count {
            joint_dot(p, cam.to_screen(*q), d.is_fixed(j), cam.scale);
        }
    }
}

fn test(p: &egui::Painter, app: &mut App, ui: &Ui) {
    let cam = app.camera;
    let Some(t) = &app.test else { return };
    let deck_count = app.site.deck_count();
    let span = app.site.span;
    let d = &t.design;
    let now = ui.input(|i| i.time);

    if let Some(c) = &t.collapse {
        let joints = c.joints();
        deck(p, &cam, joints, deck_count, true);
        if t.stop_at.is_some() {
            truck(p, &cam, joints, deck_count, span, t.front);
        }
        wreck(p, &cam, &app.site, d, c);
        if !c.finished() {
            ui.ctx().request_repaint();
        }
        return;
    }

    let front = t.front;
    let k = t.exaggeration as f64;
    let a = &t.analysis;
    let joints: Vec<Point> = d
        .joints
        .iter()
        .enumerate()
        .map(|(j, q)| *q + a.displacement_at(j, front).scale(k))
        .collect();
    deck(p, &cam, &joints, deck_count, false);
    truck(p, &cam, &joints, deck_count, span, front);
    let reference = a.max_abs_force().max(1.0);
    let pulse = if t.playing {
        ((now * 6.0).sin() * 0.5 + 0.5) as f32
    } else {
        0.0
    };
    let selected = app.selection.single_member();
    let mut labels = Vec::new();
    for (i, m) in d.members.iter().enumerate() {
        let pa = cam.to_screen(joints[m.a]);
        let pb = cam.to_screen(joints[m.b]);
        let n = a.force_at(i, front);
        let ratio = a.ratio_of(i, n);
        let w = 2.0 + 13.0 * (n.abs() / reference) as f32;
        let w = w * (cam.scale / 22.0).sqrt().clamp(0.7, 1.6);
        let mut color = mix(
            PAPER_DEEP,
            force_color(n),
            0.35 + 0.65 * ratio.min(1.0) as f32,
        );
        if ratio > 1.0 {
            color = mix(COMPRESSION, Color32::WHITE, pulse * 0.5);
        }
        if selected == Some(i) {
            p.line_segment([pa, pb], Stroke::new(w + 9.0, HIGHLIGHT));
        }
        p.line_segment([pa, pb], Stroke::new(w, color));
        if ratio > 1.0 {
            fail_mark(p, pa.lerp(pb, 0.5));
        }
        if t.show_values || selected == Some(i) {
            labels.push((pa.lerp(pb, 0.5), n));
        }
    }
    for f in &app.site.fixed {
        if let Some(s) = f.support {
            support_symbol(p, &cam, f.at, s);
        }
    }
    for (j, q) in joints.iter().enumerate() {
        if d.joint_degree(j) > 0 || j < deck_count {
            joint_dot(p, cam.to_screen(*q), d.is_fixed(j), cam.scale);
        }
    }
    for (c, n) in labels {
        let text = format!("{:+.0}", n);
        let galley = p.layout_no_wrap(text, theme::mono_bold(11.0), GRAPHITE);
        let r = Rect::from_center_size(c, galley.size() + vec2(8.0, 3.0));
        p.rect_filled(
            r,
            3.0,
            Color32::from_rgba_unmultiplied(0xF2, 0xF6, 0xEF, 235),
        );
        p.rect_stroke(r, 3.0, Stroke::new(1.5, force_color(n)), StrokeKind::Inside);
        p.galley(r.min + vec2(4.0, 1.5), galley, GRAPHITE);
    }
    if t.show_values {
        for (j, r) in a.reactions_at(d, &app.site, front) {
            let base = cam.to_screen(app.site.fixed[j].at);
            let tip = base + vec2(0.0, 26.0);
            let tail = tip + vec2(0.0, 34.0);
            p.arrow(tail, tip - tail, Stroke::new(2.0, PASS));
            p.text(
                tail + vec2(0.0, 2.0),
                Align2::CENTER_TOP,
                format!("{:.0} kN", r.y),
                theme::mono_bold(11.0),
                PASS,
            );
        }
    }
}

fn toast(p: &egui::Painter, app: &App, rect: Rect) {
    let Some(t) = &app.toast else { return };
    if t.until < app.now {
        return;
    }
    let color = match t.kind {
        ToastKind::Info => GRAPHITE,
        ToastKind::Warn => COMPRESSION,
    };
    let galley = p.layout_no_wrap(t.text.clone(), theme::body(13.0), Color32::WHITE);
    let size = galley.size() + vec2(24.0, 12.0);
    let r = Rect::from_center_size(
        pos2(rect.center().x, rect.top() + 24.0 + size.y / 2.0),
        size,
    );
    p.rect_filled(
        r.translate(vec2(0.0, 2.0)),
        8.0,
        Color32::from_black_alpha(30),
    );
    p.rect_filled(r, 8.0, color);
    p.galley(r.min + vec2(12.0, 6.0), galley, Color32::WHITE);
}
