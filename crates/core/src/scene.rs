use crate::analysis::{AXLES, TRUCK_LENGTH};
use crate::demolition::{Effect, FALL_DROP, Goal, Spot, Stack};
use crate::palette::*;
use crate::session::{Drag, Mode, Preview, Session, ToastKind, Tool};
use crate::site::PANEL as PANEL_WIDTH;
use crate::text::{charge_name, mm, spot_title, stack_text, tally_text};
use crate::view::{Bounds, Camera, Px, px};
use crate::{
    Collapse, Design, FixedKind, MaterialId, Point, Shape as Profile, Site, Stability, Support,
};

const SLAB: f64 = 0.3;
const MECHANISM_PLAY: f64 = 2.5 * std::f64::consts::PI / 2.4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Font {
    Body,
    Bold,
    Mono,
    MonoBold,
}

pub trait Measure {
    fn size(&self, text: &str, font: Font, size: f32) -> Px;
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stroke {
    pub width: f32,
    pub color: Rgba,
}

pub const fn stroke(width: f32, color: Rgba) -> Stroke {
    Stroke { width, color }
}

#[derive(Clone, Debug, PartialEq)]
pub enum Shape {
    Line {
        a: Px,
        b: Px,
        stroke: Stroke,
    },
    Path {
        points: Vec<Px>,
        stroke: Stroke,
    },
    Polygon {
        points: Vec<Px>,
        fill: Rgba,
        stroke: Option<Stroke>,
    },
    Rect {
        rect: Bounds,
        radius: f32,
        fill: Rgba,
        stroke: Option<Stroke>,
        edge: Edge,
    },
    Circle {
        center: Px,
        radius: f32,
        fill: Rgba,
        stroke: Option<Stroke>,
    },
    Text {
        pos: Px,
        text: String,
        font: Font,
        size: f32,
        color: Rgba,
    },
    Clip {
        rect: Bounds,
        shapes: Vec<Shape>,
    },
}

impl Shape {
    fn reaches(&self, view: Bounds) -> bool {
        let around = |points: &[Px], width: f32| {
            let mut b = Bounds::from_two(points[0], points[0]);
            for p in points {
                b.min = px(b.min.x.min(p.x), b.min.y.min(p.y));
                b.max = px(b.max.x.max(p.x), b.max.y.max(p.y));
            }
            b.expand(width).intersects(view)
        };
        let reach = |s: &Stroke| s.width * 2.0 + 1.0;
        let width = |s: &Option<Stroke>| s.as_ref().map_or(1.0, reach);
        match self {
            Shape::Line { a, b, stroke } => around(&[*a, *b], reach(stroke)),
            Shape::Path { points, stroke } => !points.is_empty() && around(points, reach(stroke)),
            Shape::Polygon { points, stroke, .. } => {
                !points.is_empty() && around(points, width(stroke))
            }
            Shape::Rect { rect, stroke, .. } => rect.expand(width(stroke)).intersects(view),
            Shape::Circle {
                center,
                radius,
                stroke,
                ..
            } => around(&[*center], radius + width(stroke)),
            Shape::Text { .. } | Shape::Clip { .. } => true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Align(pub f32, pub f32);

impl Align {
    pub const LEFT_TOP: Align = Align(0.0, 0.0);
    pub const LEFT_CENTER: Align = Align(0.0, 0.5);
    pub const LEFT_BOTTOM: Align = Align(0.0, 1.0);
    pub const CENTER_TOP: Align = Align(0.5, 0.0);
    pub const CENTER_CENTER: Align = Align(0.5, 0.5);
    pub const RIGHT_TOP: Align = Align(1.0, 0.0);
    pub const RIGHT_CENTER: Align = Align(1.0, 0.5);
    pub const RIGHT_BOTTOM: Align = Align(1.0, 1.0);

    pub fn anchor(self, at: Px, size: Px) -> Bounds {
        Bounds::from_min_size(px(at.x - size.x * self.0, at.y - size.y * self.1), size)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Inside,
    Middle,
    Outside,
}

pub struct Painter<'a> {
    pub shapes: Vec<Shape>,
    fonts: &'a dyn Measure,
}

impl<'a> Painter<'a> {
    pub fn new(fonts: &'a dyn Measure) -> Self {
        Painter {
            shapes: Vec::new(),
            fonts,
        }
    }

    pub fn measure(&self, text: &str, font: Font, size: f32) -> Px {
        self.fonts.size(text, font, size)
    }

    pub fn line_segment(&mut self, [a, b]: [Px; 2], stroke: Stroke) {
        self.shapes.push(Shape::Line { a, b, stroke });
    }

    pub fn line(&mut self, points: Vec<Px>, stroke: Stroke) {
        self.shapes.push(Shape::Path { points, stroke });
    }

    pub fn dashed_line(&mut self, points: &[Px], stroke: Stroke, dash: f32, gap: f32) {
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            let len = a.distance(b);
            let dir = (b - a).normalized();
            let mut t = 0.0;
            while t < len {
                let e = (t + dash).min(len);
                self.line_segment([a + dir * t, a + dir * e], stroke);
                t = e + gap;
            }
        }
    }

    pub fn arrow(&mut self, origin: Px, vec: Px, stroke: Stroke) {
        let (s, c) = (std::f32::consts::TAU / 10.0).sin_cos();
        let rot = |v: Px, s: f32| px(c * v.x - s * v.y, s * v.x + c * v.y);
        let tip_length = vec.length() / 4.0;
        let tip = origin + vec;
        let dir = vec.normalized();
        self.line_segment([origin, tip], stroke);
        self.line_segment([tip, tip - rot(dir, s) * tip_length], stroke);
        self.line_segment([tip, tip - rot(dir, -s) * tip_length], stroke);
    }

    pub fn polygon(&mut self, points: Vec<Px>, fill: Rgba, stroke: Option<Stroke>) {
        self.shapes.push(Shape::Polygon {
            points,
            fill,
            stroke,
        });
    }

    pub fn rect_filled(&mut self, rect: Bounds, radius: f32, fill: Rgba) {
        self.shapes.push(Shape::Rect {
            rect,
            radius,
            fill,
            stroke: None,
            edge: Edge::Middle,
        });
    }

    pub fn rect(&mut self, rect: Bounds, radius: f32, fill: Rgba, stroke: Stroke, edge: Edge) {
        self.rect_filled(rect, radius, fill);
        self.rect_stroke(rect, radius, stroke, edge);
    }

    pub fn rect_stroke(&mut self, rect: Bounds, radius: f32, stroke: Stroke, edge: Edge) {
        self.shapes.push(Shape::Rect {
            rect,
            radius,
            fill: [0; 4],
            stroke: Some(stroke),
            edge,
        });
    }

    pub fn circle(&mut self, center: Px, radius: f32, fill: Rgba, stroke: Option<Stroke>) {
        self.shapes.push(Shape::Circle {
            center,
            radius,
            fill,
            stroke,
        });
    }

    pub fn circle_filled(&mut self, center: Px, radius: f32, fill: Rgba) {
        self.circle(center, radius, fill, None);
    }

    pub fn circle_stroke(&mut self, center: Px, radius: f32, stroke: Stroke) {
        self.circle(center, radius, [0; 4], Some(stroke));
    }

    pub fn text_at(
        &mut self,
        pos: Px,
        text: impl Into<String>,
        font: Font,
        size: f32,
        color: Rgba,
    ) {
        self.shapes.push(Shape::Text {
            pos,
            text: text.into(),
            font,
            size,
            color,
        });
    }

    pub fn text(
        &mut self,
        at: Px,
        align: Align,
        text: impl Into<String>,
        font: Font,
        size: f32,
        color: Rgba,
    ) -> Bounds {
        let text = text.into();
        let r = align.anchor(at, self.measure(&text, font, size));
        self.text_at(r.min, text, font, size, color);
        r
    }

    pub fn clip(&mut self, rect: Bounds, draw: impl FnOnce(&mut Painter<'a>)) {
        let outer = std::mem::take(&mut self.shapes);
        draw(self);
        let inner = std::mem::replace(&mut self.shapes, outer);
        self.shapes.push(Shape::Clip {
            rect,
            shapes: inner,
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Cursor {
    Default,
    Grabbing,
    Crosshair,
    PointingHand,
}

pub struct Canvas {
    pub shapes: Vec<Shape>,
    pub animating: bool,
    pub tooltip: Option<String>,
    pub cursor: Cursor,
}

pub fn canvas(s: &Session, hover: Option<Px>, fonts: &dyn Measure) -> Canvas {
    let mut out = Canvas {
        shapes: Vec::new(),
        animating: false,
        tooltip: None,
        cursor: Cursor::Default,
    };
    let mut p = Painter::new(fonts);
    background(&mut p, s);
    site(&mut p, s);
    match s.mode {
        Mode::Design => design(&mut p, s, hover, &mut out),
        Mode::Test => test(&mut p, s, &mut out),
        Mode::Demolish => demolish(&mut p, s, hover, &mut out),
    }
    toast(&mut p, s);
    out.shapes = p.shapes;
    out.shapes.retain(|shape| shape.reaches(s.camera.rect));
    out.cursor = match (s.mode, s.tool, &s.drag) {
        (_, _, Some(Drag::Pan)) => Cursor::Grabbing,
        (Mode::Design, Tool::Joint | Tool::Member, _) => Cursor::Crosshair,
        (Mode::Demolish, _, _) if hover.and_then(|at| s.hover_spot(at)).is_some() => {
            Cursor::PointingHand
        }
        _ => Cursor::Default,
    };
    out
}

fn background(p: &mut Painter, s: &Session) {
    let cam = &s.camera;
    let r = cam.rect;
    p.rect_filled(r, 0.0, PAPER);
    let tl = cam.to_world(r.min);
    let br = cam.to_world(r.max);
    let mut minor = s.grid;
    while minor as f32 * cam.scale < 9.0 {
        minor *= 2.0;
    }
    let major = if PANEL_WIDTH as f32 * cam.scale < 40.0 {
        PANEL_WIDTH * 2.0
    } else {
        PANEL_WIDTH
    };
    let mut lines = |step: f64, color: Rgba| {
        let mut x = (tl.x / step).floor() * step;
        while x <= br.x {
            let sx = cam.to_screen(Point::new(x, 0.0)).x;
            p.line_segment([px(sx, r.top()), px(sx, r.bottom())], stroke(1.0, color));
            x += step;
        }
        let mut y = (br.y / step).floor() * step;
        while y <= tl.y {
            let sy = cam.to_screen(Point::new(0.0, y)).y;
            p.line_segment([px(r.left(), sy), px(r.right(), sy)], stroke(1.0, color));
            y += step;
        }
    };
    lines(minor, GRID_FAINT);
    lines(major, GRID);

    let label_step = if cam.scale > 26.0 { 2.0 } else { 4.0 };
    let mut y = (br.y / label_step).ceil() * label_step;
    let covered = s.site.ground_y(tl.x) + 1.0;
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
            px(r.left() + 6.0, sy - 2.0),
            Align::LEFT_BOTTOM,
            text,
            Font::Mono,
            11.0,
            MUTED,
        );
        y += label_step;
    }
}

fn earth_polygon(p: &mut Painter, cam: &Camera, ground: &[Point], fill: Rgba) {
    let bottom = cam.rect.bottom() + 10.0;
    for w in ground.windows(2) {
        let a = cam.to_screen(w[0]);
        let b = cam.to_screen(w[1]);
        if (b.x - a.x).abs() < 0.01 {
            continue;
        }
        p.polygon(vec![a, b, px(b.x, bottom), px(a.x, bottom)], fill, None);
    }
}

fn site(p: &mut Painter, app: &Session) {
    let cam = &app.camera;
    let s = &app.site;
    let design = app.mode == Mode::Design;

    if design {
        let region = Bounds::from_two(
            cam.to_screen(Point::new(s.x_min, s.max_y)),
            cam.to_screen(Point::new(s.x_max, s.min_y)),
        );
        p.rect_filled(region, 0.0, with_alpha(WHITE, 70));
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
        let pts: Vec<Px> = wet.iter().map(|q| cam.to_screen(*q)).collect();
        p.polygon(pts, WATER, None);
        let l = cam.to_screen(wet[0]);
        let r = cam.to_screen(*wet.last().unwrap());
        p.line_segment([l, r], stroke(1.5, WATER_LINE));
        let mut x = l.x + 18.0;
        while x < r.x - 18.0 {
            let y = l.y + 7.0;
            p.line_segment([px(x, y), px(x + 10.0, y)], stroke(1.0, WATER_LINE));
            x += 34.0;
        }
    }

    earth_polygon(p, cam, ground, EARTH);
    let line: Vec<Px> = ground.iter().map(|q| cam.to_screen(*q)).collect();
    p.line(line.clone(), stroke(2.0, GRAPHITE));
    let tick = 9.0;
    for w in line.windows(2) {
        let (a, b) = (w[0], w[1]);
        let len = a.distance(b);
        let n = (len / 11.0).floor() as usize;
        for i in 0..n {
            let q = a + (b - a) * ((i as f32 + 0.5) / n.max(1) as f32);
            p.line_segment(
                [q, q + px(-tick * 0.7, tick * 0.7)],
                stroke(1.0, GRAPHITE_SOFT),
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
        let fill = Bounds::from_two(
            cam.to_screen(Point::new(x0, -0.5)),
            cam.to_screen(Point::new(x1, 0.0)),
        );
        p.rect_filled(fill, 0.0, EARTH);
        let road = Bounds::from_two(
            cam.to_screen(Point::new(x0, 0.0)),
            cam.to_screen(Point::new(x1, SLAB)),
        );
        p.rect_filled(road, 0.0, ROAD);
        p.line_segment(
            [road.min, px(road.right(), road.top())],
            stroke(1.2, GRAPHITE),
        );
        if tunnel {
            let c = cam.to_screen(Point::new(end, SLAB));
            let r = cam.scale * 2.4;
            let base = cam.to_screen(Point::new(end + dir * 1.2, SLAB));
            p.polygon(
                vec![c, c + px(0.0, -r), px(base.x, c.y - r), px(base.x, c.y)],
                GRAPHITE,
                None,
            );
        }
    }

    let concrete = |p: &mut Painter, x0: f64, x1: f64, y0: f64, y1: f64| {
        let r = Bounds::from_two(
            cam.to_screen(Point::new(x0, y1)),
            cam.to_screen(Point::new(x1, y0)),
        );
        p.rect(r, 1.0, CONCRETE, stroke(1.2, GRAPHITE), Edge::Inside);
        let step = 7.0;
        let mut y = r.top() + 4.0;
        let mut row = 0;
        while y < r.bottom() - 2.0 {
            let mut x = r.left() + 4.0 + if row % 2 == 0 { 0.0 } else { step / 2.0 };
            while x < r.right() - 2.0 {
                p.circle_filled(px(x, y), 0.9, GRAPHITE_SOFT);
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
            p.dashed_line(&[a, b], stroke(1.0, GRAPHITE_SOFT), 6.0, 5.0);
            let text = format!("{label} {:+} m", y as i64);
            let size = p.measure(&text, Font::Body, 11.0);
            let pos = if y > 0.0 {
                px(b.x - size.x, b.y - size.y - 3.0)
            } else {
                px(b.x - size.x, b.y + 3.0)
            };
            p.rect_filled(
                Bounds::from_min_size(pos - px(3.0, 0.0), size + px(6.0, 0.0)),
                2.0,
                PAPER,
            );
            p.text_at(pos, text, Font::Body, 11.0, GRAPHITE_SOFT);
        }
    }

    let y = s.max_y + 1.6;
    let a = cam.to_screen(Point::new(0.0, y));
    let b = cam.to_screen(Point::new(s.span, y));
    let dim = stroke(1.0, GRAPHITE_SOFT);
    p.line_segment([a, b], dim);
    for (e, x) in [(a, 0.0), (b, s.span)] {
        p.line_segment(
            [e + px(-4.0, 4.0), e + px(4.0, -4.0)],
            stroke(1.6, GRAPHITE),
        );
        let foot = cam.to_screen(Point::new(x, s.max_y + 0.3));
        p.line_segment([px(e.x, e.y - 6.0), foot], dim);
    }
    let label = format!("跨度 {} m", s.span as i64);
    let size = p.measure(&label, Font::MonoBold, 12.0);
    let bg = Bounds::from_center_size(px((a.x + b.x) / 2.0, a.y), size + px(10.0, 2.0));
    p.rect_filled(bg, 2.0, PAPER);
    p.text_at(bg.min + px(5.0, 1.0), label, Font::MonoBold, 12.0, GRAPHITE);
}

fn support_symbol(p: &mut Painter, cam: &Camera, at: Point, support: Support) {
    let c = cam.to_screen(at);
    let s = (cam.scale * 0.45).clamp(6.0, 16.0);
    let tri = vec![c, c + px(-s, s * 1.3), c + px(s, s * 1.3)];
    p.polygon(tri, PAPER, Some(stroke(1.4, GRAPHITE)));
    let base = c.y + s * 1.3;
    match support {
        Support::Pin => {
            p.line_segment(
                [px(c.x - s * 1.4, base), px(c.x + s * 1.4, base)],
                stroke(1.4, GRAPHITE),
            );
        }
        Support::Roller => {
            let r = s * 0.28;
            for dx in [-s * 0.55, s * 0.55] {
                p.circle(
                    px(c.x + dx, base + r),
                    r,
                    PAPER,
                    Some(stroke(1.2, GRAPHITE)),
                );
            }
            let y = base + 2.0 * r;
            p.line_segment(
                [px(c.x - s * 1.4, y), px(c.x + s * 1.4, y)],
                stroke(1.4, GRAPHITE),
            );
        }
    }
}

fn supports(p: &mut Painter, cam: &Camera, site: &Site) {
    for f in &site.fixed {
        if let Some(s) = f.support {
            support_symbol(p, cam, f.at, s);
        }
    }
}

pub fn material_color(m: MaterialId) -> Rgba {
    match m {
        MaterialId::Carbon => GRAPHITE,
        MaterialId::Hsla => STEEL_HSLA,
        MaterialId::Quenched => STEEL_QUENCHED,
    }
}

fn member_width(size_mm: u16, scale: f32) -> f32 {
    ((1.2 + size_mm as f32 / 48.0) * (scale / 22.0).sqrt()).clamp(1.6, 16.0)
}

fn draw_member(p: &mut Painter, a: Px, b: Px, width: f32, color: Rgba, hollow: bool) {
    p.line_segment([a, b], stroke(width, color));
    if hollow && width >= 4.5 {
        p.line_segment([a, b], stroke(width - 2.6, PAPER));
    }
}

fn deck(p: &mut Painter, cam: &Camera, joints: &[Point], deck_count: usize, cracked: bool) {
    for i in 0..deck_count - 1 {
        let (a, b) = (joints[i], joints[i + 1]);
        let segs: Vec<(Point, Point)> = if cracked && a.dist(b) > PANEL_WIDTH * 1.08 {
            let dir = (b - a).scale(1.0 / a.dist(b));
            let half = PANEL_WIDTH / 2.0 - 0.15;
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
            p.polygon(quad, DECK_SLAB, Some(stroke(1.0, GRAPHITE_SOFT)));
        }
    }
}

fn joint_dot(p: &mut Painter, c: Px, fixed: bool, scale: f32) {
    let r = (scale * 0.2).clamp(3.5, 6.0);
    if fixed {
        p.circle(c, r, GRAPHITE, Some(stroke(1.2, GRAPHITE)));
    } else {
        p.circle(c, r, WHITE, Some(stroke(1.6, GRAPHITE)));
    }
}

fn joints(p: &mut Painter, cam: &Camera, site: &Site, d: &Design, at: &[Point]) {
    for (j, q) in at.iter().enumerate() {
        if d.joint_degree(j) > 0 || j < site.deck_count() {
            joint_dot(p, cam.to_screen(*q), d.is_fixed(j), cam.scale);
        }
    }
}

fn fail_mark(p: &mut Painter, c: Px) {
    p.circle(c, 8.0, WHITE, Some(stroke(1.6, COMPRESSION)));
    let s = 3.6;
    let st = stroke(2.0, COMPRESSION);
    p.line_segment([c + px(-s, -s), c + px(s, s)], st);
    p.line_segment([c + px(-s, s), c + px(s, -s)], st);
}

fn design(p: &mut Painter, app: &Session, pointer: Option<Px>, out: &mut Canvas) {
    let cam = app.camera;
    let d = &app.design;
    let deck_count = app.site.deck_count();
    deck(p, &cam, &d.joints, deck_count, false);

    let (hover_joint, hover_member) = pointer.map_or((None, None), |at| app.hover(at));

    let ratios = app.show_ratios && app.analysis.is_stable();
    for (i, m) in d.members.iter().enumerate() {
        let a = cam.to_screen(d.joints[m.a]);
        let b = cam.to_screen(d.joints[m.b]);
        let w = member_width(m.stock.section.size_mm, cam.scale);
        if app.selection.members.contains(&i) {
            p.line_segment([a, b], stroke(w + 9.0, HIGHLIGHT));
        } else if hover_member == Some(i) && matches!(app.tool, Tool::Select | Tool::Erase) {
            let c = if app.tool == Tool::Erase {
                with_alpha(COMPRESSION, 90)
            } else {
                with_alpha(GRAPHITE, 50)
            };
            p.line_segment([a, b], stroke(w + 7.0, c));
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
        draw_member(p, a, b, w, color, m.stock.section.shape == Profile::Tube);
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
            out.animating = true;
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
        let ghost = with_alpha(COMPRESSION, 150);
        for m in &d.members {
            let a = cam.to_screen(moved[m.a]);
            let b = cam.to_screen(moved[m.b]);
            p.dashed_line(&[a, b], stroke(1.6, ghost), 5.0, 4.0);
        }
        for &j in loose {
            p.circle_stroke(cam.to_screen(moved[j]), 7.0, stroke(1.6, COMPRESSION));
        }
    }

    supports(p, &cam, &app.site);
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
            p.circle_stroke(c, 9.5, stroke(1.4, ring));
        }
        let spare = matches!(
            app.site.fixed.get(j).map(|f| f.kind),
            Some(FixedKind::ArchAbutment | FixedKind::Anchorage)
        );
        if spare && d.joint_degree(j) == 0 {
            p.circle(c, 5.0, PAPER, Some(stroke(1.6, GRAPHITE)));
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
                c + px(0.0, i as f32 * 22.0),
                Align::CENTER_CENTER,
                *text,
                Font::Body,
                if i == 0 { 15.0 } else { 13.0 },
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
        let a = cam.to_screen(app.anchor_point(from));
        let target = hover_joint.map_or(snapped, |j| app.design.joints[j]);
        let b = cam.to_screen(target);
        let ok = hover_joint.is_some() || app.site.can_place(target);
        let color = if ok { GRAPHITE } else { COMPRESSION };
        p.dashed_line(&[a, b], stroke(2.0, color), 7.0, 4.0);
        let len = app.anchor_point(from).dist(target);
        let text = format!("{len:.2} m");
        let size = p.measure(&text, Font::Mono, 11.0);
        let pos = b + px(12.0, -18.0);
        p.rect_filled(
            Bounds::from_min_size(pos - px(3.0, 1.0), size + px(6.0, 2.0)),
            3.0,
            PANEL,
        );
        p.text_at(pos, text, Font::Mono, 11.0, GRAPHITE);
    }
    if let Some(Drag::Marquee { from }) = &app.drag {
        let r = Bounds::from_two(cam.to_screen(*from), at);
        p.rect_filled(r, 0.0, with_alpha(TENSION, 18));
        p.rect_stroke(r, 0.0, stroke(1.0, TENSION), Edge::Inside);
    }
    if matches!(app.tool, Tool::Joint | Tool::Member) && hover_joint.is_none() {
        let c = cam.to_screen(snapped);
        if app.site.can_place(snapped) {
            p.circle_stroke(c, 5.0, stroke(1.4, GRAPHITE_SOFT));
            p.circle_filled(c, 1.6, GRAPHITE_SOFT);
        } else {
            let s = 4.5;
            let st = stroke(1.6, COMPRESSION);
            p.line_segment([c + px(-s, -s), c + px(s, s)], st);
            p.line_segment([c + px(-s, s), c + px(s, -s)], st);
        }
    }
    if let Some(m) = hover_member.filter(|_| app.tool == Tool::Select && app.drag.is_none()) {
        let member = &app.design.members[m];
        out.tooltip = Some(format!(
            "#{}  {}\n長 {:.2} m",
            m + 1,
            member.stock.label(),
            app.design.length(m)
        ));
    }
}

fn deck_surface(joints: &[Point], deck_count: usize, span: f64, x: f64) -> Point {
    if x <= 0.0 {
        return Point::new(x, SLAB) + Point::new(0.0, joints[0].y);
    }
    if x >= span {
        return Point::new(x, SLAB + joints[deck_count - 1].y);
    }
    let i = ((x / PANEL_WIDTH).floor() as usize).min(deck_count - 2);
    let t = (x - i as f64 * PANEL_WIDTH) / PANEL_WIDTH;
    let a = joints[i];
    let b = joints[i + 1];
    let q = a.lerp(b, t);
    let n = Point::new(-(b.y - a.y), b.x - a.x);
    q + n.scale(SLAB / n.len().max(1e-9))
}

fn chassis(rear: Point, front: Point) -> (Point, Point) {
    let rise = ((front.y - rear.y) / TRUCK_LENGTH).clamp(-1.0, 1.0);
    let along = Point::new((1.0 - rise * rise).sqrt(), rise);
    let middle = rear.lerp(front, 0.5);
    (middle - along.scale(TRUCK_LENGTH / 2.0), along)
}

fn truck(
    p: &mut Painter,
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
    let (tail, u) = chassis(rear, fr);
    let v = Point::new(-u.y, u.x);
    let origin = tail + v.scale(wheel);
    let at = |x: f64, y: f64| cam.to_screen(origin + u.scale(x) + v.scale(y));

    let trailer = vec![at(-1.1, 0.55), at(6.2, 0.55), at(6.2, 3.7), at(-1.1, 3.7)];
    p.polygon(trailer, TRAILER, Some(stroke(1.4, GRAPHITE)));
    for x in [0.9, 2.7, 4.5] {
        p.line_segment([at(x, 0.85), at(x, 3.4)], stroke(1.0, GRID));
    }
    let cab = vec![
        at(6.5, 0.55),
        at(9.9, 0.55),
        at(9.9, 2.2),
        at(9.2, 3.35),
        at(6.5, 3.35),
    ];
    p.polygon(cab, SAFETY, Some(stroke(1.4, GRAPHITE)));
    let window = vec![at(7.9, 2.05), at(9.55, 2.05), at(9.0, 3.0), at(7.9, 3.0)];
    p.polygon(window, CAB_GLASS, Some(stroke(1.0, GRAPHITE)));
    p.line_segment([at(-1.1, 0.5), at(9.9, 0.5)], stroke(2.4, GRAPHITE));
    let r = (wheel as f32 * cam.scale).max(3.0);
    for (offset, _) in AXLES {
        let x = TRUCK_LENGTH + offset;
        let c = at(x, 0.0);
        p.circle_filled(c, r, GRAPHITE);
        p.circle_filled(c, r * 0.4, GRID);
    }
}

fn brake_tag(
    p: &mut Painter,
    cam: &Camera,
    joints: &[Point],
    deck_count: usize,
    span: f64,
    front: f64,
) {
    let cab = deck_surface(joints, deck_count, span, front - 0.4);
    let c = cam.to_screen(cab + Point::new(0.0, 3.9)) - px(0.0, 26.0);
    let size = p.measure("煞車", Font::Bold, 12.0);
    let r = Bounds::from_center_size(c, size + px(12.0, 6.0));
    p.rect(r, 3.0, PANEL, stroke(1.5, GRAPHITE), Edge::Inside);
    p.text_at(r.min + px(6.0, 3.0), "煞車", Font::Bold, 12.0, GRAPHITE);
}

fn wreck(p: &mut Painter, cam: &Camera, site: &Site, d: &Design, c: &Collapse) {
    let at = c.joints();
    let since = c.time();
    for (i, m) in d.members.iter().enumerate() {
        let a = cam.to_screen(at[m.a]);
        let b = cam.to_screen(at[m.b]);
        let w = member_width(m.stock.section.size_mm, cam.scale);
        match c.broken_at(i) {
            Some(t) => {
                let age = (since - t) as f32;
                if age < 0.6 {
                    let fade = 1.0 - age / 0.6;
                    let mid = a.lerp(b, 0.5);
                    let spread = 6.0 + age * 40.0;
                    let dir = (b - a).normalized();
                    let col = with_alpha(COMPRESSION, (fade * 255.0) as u8);
                    p.line_segment([a, mid - dir * spread], stroke(w, col));
                    p.line_segment([b, mid + dir * spread], stroke(w, col));
                    if age < 0.25 {
                        p.circle_stroke(mid, 4.0 + age * 60.0, stroke(2.0, col));
                    }
                }
            }
            None => draw_member(p, a, b, w, GRAPHITE, m.stock.section.shape == Profile::Tube),
        }
    }
    supports(p, cam, site);
    joints(p, cam, site, d, at);
}

fn test(p: &mut Painter, app: &Session, out: &mut Canvas) {
    let cam = app.camera;
    let Some(t) = &app.test else { return };
    let deck_count = app.site.deck_count();
    let span = app.site.span;
    let d = &t.design;

    if t.collapsing {
        let at = t.sim.joints();
        deck(p, &cam, at, deck_count, true);
        if t.sim.front().is_some() {
            truck(p, &cam, at, deck_count, span, t.front);
        }
        wreck(p, &cam, &app.site, d, &t.sim);
        if t.braking() {
            brake_tag(p, &cam, at, deck_count, span, t.front);
        }
        out.animating |= !t.sim.finished();
        return;
    }

    let front = t.front;
    let k = t.exaggeration as f64;
    let a = &t.analysis;
    let moved: Vec<Point> = d
        .joints
        .iter()
        .zip(t.shape())
        .map(|(q, now)| *q + (now - *q).scale(k))
        .collect();
    deck(p, &cam, &moved, deck_count, false);
    truck(p, &cam, &moved, deck_count, span, front);
    let reference = a.max_abs_force().max(1.0);
    let pulse = if t.playing {
        ((app.now * 6.0).sin() * 0.5 + 0.5) as f32
    } else {
        0.0
    };
    let selected = app.selection.single_member();
    let mut labels = Vec::new();
    for (i, m) in d.members.iter().enumerate() {
        let pa = cam.to_screen(moved[m.a]);
        let pb = cam.to_screen(moved[m.b]);
        let n = a.force_at(i, front);
        let ratio = a.ratio_at(i, front);
        let w = 2.0 + 13.0 * (n.abs() / reference) as f32;
        let w = w * (cam.scale / 22.0).sqrt().clamp(0.7, 1.6);
        let mut color = mix(
            PAPER_DEEP,
            force_color(n),
            0.35 + 0.65 * ratio.min(1.0) as f32,
        );
        if ratio > 1.0 {
            color = mix(COMPRESSION, WHITE, pulse * 0.5);
        }
        if selected == Some(i) {
            p.line_segment([pa, pb], stroke(w + 9.0, HIGHLIGHT));
        }
        p.line_segment([pa, pb], stroke(w, color));
        if ratio > 1.0 {
            fail_mark(p, pa.lerp(pb, 0.5));
        }
        if t.show_values || selected == Some(i) {
            labels.push((pa.lerp(pb, 0.5), n));
        }
    }
    supports(p, &cam, &app.site);
    joints(p, &cam, &app.site, d, &moved);
    if t.braking() {
        brake_tag(p, &cam, &moved, deck_count, span, front);
    }
    for (c, n) in labels {
        let text = format!("{:+.0}", n);
        let size = p.measure(&text, Font::MonoBold, 11.0);
        let r = Bounds::from_center_size(c, size + px(8.0, 3.0));
        p.rect(r, 3.0, FORCE_TAG, stroke(1.5, force_color(n)), Edge::Inside);
        p.text_at(r.min + px(4.0, 1.5), text, Font::MonoBold, 11.0, GRAPHITE);
    }
    if t.show_values {
        for (j, r) in a.reactions_at(&app.site, front) {
            let base = cam.to_screen(app.site.fixed[j].at);
            let tip = base + px(0.0, 26.0);
            let tail = tip + px(0.0, 34.0);
            p.arrow(tail, tip - tail, stroke(2.0, PASS));
            p.text(
                tail + px(0.0, 2.0),
                Align::CENTER_TOP,
                format!("{:.0} kN", r.y),
                Font::MonoBold,
                11.0,
                PASS,
            );
        }
    }
}

fn toast(p: &mut Painter, app: &Session) {
    let Some(t) = &app.toast else { return };
    if t.until < app.now {
        return;
    }
    let rect = app.camera.rect;
    let color = match t.kind {
        ToastKind::Info => GRAPHITE,
        ToastKind::Warn => COMPRESSION,
    };
    let size = p.measure(&t.text, Font::Body, 13.0) + px(24.0, 12.0);
    let r = Bounds::from_center_size(px(rect.center().x, rect.top() + 24.0 + size.y / 2.0), size);
    p.rect_filled(r.translate(px(0.0, 2.0)), 8.0, black_alpha(30));
    p.rect_filled(r, 8.0, color);
    p.text_at(
        r.min + px(12.0, 6.0),
        t.text.clone(),
        Font::Body,
        13.0,
        WHITE,
    );
}

fn demolish(p: &mut Painter, app: &Session, pointer: Option<Px>, out: &mut Canvas) {
    let Some(d) = &app.demolition else { return };
    let cam = app.camera;
    let site = &app.site;
    let deck_count = site.deck_count();
    goal_zone(p, &cam, site, &d.goal);

    if let Some(b) = &d.blast {
        deck(p, &cam, b.collapse.joints(), deck_count, true);
        wreck(p, &cam, site, &d.design, &b.collapse);
        out.animating |= !b.collapse.finished();
        return;
    }

    deck(p, &cam, &d.design.joints, deck_count, false);
    let hover = pointer.and_then(|at| app.hover_spot(at));
    let shown = Preview::shown(d, hover);
    if let Some(v) = &shown {
        p.circle(
            cam.to_screen(v.spot.at(&d.design)),
            v.reach as f32 * cam.scale,
            MARKING_WASH,
            Some(stroke(1.2, MARKING)),
        );
    }
    for (i, m) in d.design.members.iter().enumerate() {
        let a = cam.to_screen(d.design.joints[m.a]);
        let b = cam.to_screen(d.design.joints[m.b]);
        let w = member_width(m.stock.section.size_mm, cam.scale);
        if let Some(v) = shown.as_ref().filter(|v| v.reached.contains(&i)) {
            let halo = if v.effect.is_cut(i) {
                MARKING_HALO
            } else {
                black_alpha(26)
            };
            p.line_segment([a, b], stroke(w + 9.0, halo));
        }
        draw_member(
            p,
            a,
            b,
            w,
            material_color(m.stock.material),
            m.stock.section.shape == Profile::Tube,
        );
    }
    supports(p, &cam, site);
    joints(p, &cam, site, &d.design, &d.design.joints);
    for (&s, st) in &d.plan {
        stack_badge(p, cam.to_screen(s.at(&d.design)), st, d.selected == Some(s));
    }
    let (Some(s), Some(v)) = (hover, &shown) else {
        return;
    };
    let at = cam.to_screen(s.at(&d.design));
    if !d.plan.contains_key(&s) {
        p.circle(at, 5.0, WHITE, Some(stroke(2.0, MARKING)));
    }
    let mut lines = vec![spot_title(&d.design, s)];
    if let Spot::Along { member, .. } = s {
        let stock = d.design.members[member].stock;
        lines.push(format!("{} mm", stock.label()));
        let e = Effect::on(&d.design, &d.plan, &[member]);
        if !e.notches[member].is_empty() && !e.is_cut(member) {
            lines.push(format!(
                "已切進 {} mm，切斷要 {} mm",
                mm(e.deepest(&d.design, member)),
                mm(crate::notch::sever_depth(&stock.section))
            ));
        }
    }
    let (cut, weak) = v.tally();
    match d.plan.get(&s) {
        Some(st) => {
            lines.push(format!(
                "已放 {}：{}",
                stack_text(st),
                tally_text(cut, weak)
            ));
            lines.push("點一下調整數量，右鍵拿掉一顆".to_string());
        }
        None => lines.push(format!(
            "點一下放{}：{}",
            charge_name(d.charge),
            tally_text(cut, weak)
        )),
    }
    out.tooltip = Some(lines.join("\n"));
}

fn stack_badge(p: &mut Painter, c: Px, stack: &Stack, selected: bool) {
    let text = stack_text(stack);
    let size = p.measure(&text, Font::Bold, 12.5);
    let rect = Bounds::from_center_size(c, px((size.x + 12.0).max(22.0), 22.0));
    if selected {
        p.rect_stroke(rect.expand(3.0), 14.0, stroke(2.0, GRAPHITE), Edge::Outside);
    }
    p.rect_filled(rect.expand(2.0), 13.0, WHITE);
    p.rect(rect, 11.0, MARKING, stroke(1.2, GRAPHITE), Edge::Inside);
    p.text_at(c - size * 0.5, text, Font::Bold, 12.5, WHITE);
}

fn goal_zone(p: &mut Painter, cam: &Camera, site: &Site, goal: &Goal) {
    let n = site.deck_count() - 1;
    let x0 = goal.from as f64 * PANEL_WIDTH;
    let x1 = goal.to as f64 * PANEL_WIDTH;
    let zone = Bounds::from_two(
        cam.to_screen(Point::new(x0, -0.05)),
        cam.to_screen(Point::new(x1, -FALL_DROP)),
    );
    p.rect_filled(zone, 0.0, MARKING_WASH);
    p.clip(zone.intersect(cam.rect), |p| {
        let step = 9.0;
        let mut x = zone.left() - zone.height();
        while x < zone.right() {
            p.line_segment(
                [px(x, zone.bottom()), px(x + zone.height(), zone.top())],
                stroke(1.0, MARKING_HATCH),
            );
            x += step;
        }
    });
    p.dashed_line(
        &[px(zone.left(), zone.bottom()), zone.max],
        stroke(1.4, MARKING),
        6.0,
        4.0,
    );
    let label = format!("落到這條線以下 −{FALL_DROP:.0} m");
    let size = p.measure(&label, Font::Body, 11.0);
    let at = px(zone.center().x - size.x / 2.0, zone.bottom() + 4.0);
    p.rect_filled(
        Bounds::from_min_size(at - px(4.0, 1.0), size + px(8.0, 2.0)),
        3.0,
        PAPER,
    );
    p.text_at(at, label, Font::Body, 11.0, MARKING);

    for (a, b) in [(0, goal.from), (goal.to, n)] {
        if a >= b {
            continue;
        }
        let l = cam.to_screen(Point::new(a as f64 * PANEL_WIDTH, -0.6));
        let r = cam.to_screen(Point::new(b as f64 * PANEL_WIDTH, -0.6));
        let st = stroke(1.2, GRAPHITE_SOFT);
        p.line_segment([l + px(3.0, 0.0), r - px(3.0, 0.0)], st);
        for e in [l + px(3.0, 0.0), r - px(3.0, 0.0)] {
            p.line_segment([e - px(0.0, 4.0), e + px(0.0, 4.0)], st);
        }
        let size = p.measure("保留", Font::Body, 11.0);
        let at = px((l.x + r.x) / 2.0 - size.x / 2.0, l.y + 3.0);
        p.rect_filled(
            Bounds::from_min_size(at - px(3.0, 0.0), size + px(6.0, 0.0)),
            2.0,
            PAPER,
        );
        p.text_at(at, "保留", Font::Body, 11.0, GRAPHITE_SOFT);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SiteId;
    use crate::store::Store;
    use crate::view::Bounds;

    pub struct Fixed;

    impl Measure for Fixed {
        fn size(&self, text: &str, _: Font, size: f32) -> Px {
            px(text.chars().count() as f32 * size * 0.6, size * 1.3)
        }
    }

    fn session(id: SiteId) -> Session {
        let mut s = Session::with_store(Store::default(), id);
        s.camera.rect = Bounds::from_min_size(px(212.0, 48.0), px(848.0, 700.0));
        s.camera.fit(&s.site);
        s
    }

    fn texts(shapes: &[Shape]) -> Vec<String> {
        shapes
            .iter()
            .flat_map(|s| match s {
                Shape::Text { text, .. } => vec![text.clone()],
                Shape::Clip { shapes, .. } => texts(shapes),
                _ => vec![],
            })
            .collect()
    }

    /// Zoomed in, an abutment is thousands of concrete dots off the window; drawing
    /// them made every pointer move slow. What crosses the window must stay, even
    /// when both of its ends are outside.
    #[test]
    fn a_zoomed_in_canvas_keeps_only_what_reaches_the_window() {
        let mut s = session(SiteId::TwoSpan);
        s.load_design(crate::reference::at_the_limit());
        s.camera.scale = crate::view::MAX_SCALE;
        let member = s
            .design
            .members
            .iter()
            .position(|m| {
                let (a, b) = (s.design.joints[m.a], s.design.joints[m.b]);
                (a.y - b.y).abs() == 1.5
            })
            .unwrap();
        let m = s.design.members[member];
        let (a, b) = (s.design.joints[m.a], s.design.joints[m.b]);
        s.camera.center = a.lerp(b, 0.5);
        s.camera.rect = Bounds::from_center_size(px(500.0, 400.0), px(60.0, 60.0));
        let (a, b) = (s.camera.to_screen(a), s.camera.to_screen(b));
        assert!(!s.camera.rect.contains(a) && !s.camera.rect.contains(b));
        let shapes = canvas(&s, None, &Fixed).shapes;
        assert!(
            shapes
                .iter()
                .any(|x| matches!(x, Shape::Line { a: p, b: q, .. } if (*p, *q) == (a, b))),
            "the member across the window is gone"
        );
        assert!(shapes.len() < 200, "{} shapes for one member", shapes.len());
    }

    #[test]
    fn the_truck_keeps_its_length_when_the_deck_under_it_folds_up() {
        let level = Point::new(10.0, 0.6);
        let (tail, along) = chassis(level, level + Point::new(TRUCK_LENGTH, 0.0));
        assert!(tail.dist(level) < 1e-9 && along.dist(Point::new(1.0, 0.0)) < 1e-9);

        let (rear, front) = (Point::new(18.0, -6.0), Point::new(20.0, -4.5));
        let (tail, along) = chassis(rear, front);
        let nose = tail + along.scale(TRUCK_LENGTH);
        assert!((nose.dist(tail) - TRUCK_LENGTH).abs() < 1e-9);
        assert!((tail.y - rear.y).abs() < 1e-9 && (nose.y - front.y).abs() < 1e-9);
    }

    /// A member past its code capacity is marked while the truck stands where it happens:
    /// the red ✕ is how the player finds what to fix.
    #[test]
    fn an_overloaded_member_is_marked_where_it_passes_the_code() {
        let mut s = session(SiteId::Creek);
        let site = s.site.clone();
        let weak = crate::SIZES_MM
            .iter()
            .map(|&mm| {
                crate::reference::warren(
                    &site,
                    4.0,
                    crate::Stock {
                        material: MaterialId::Carbon,
                        section: crate::Section::new(Profile::Bar, mm).unwrap(),
                    },
                )
            })
            .find(|d| {
                crate::Analysis::run(d, &site)
                    .first_failure
                    .is_some_and(|p| p > 0)
            })
            .unwrap();
        s.load_design(weak);
        let over = s.analysis.positions[s.analysis.first_failure.unwrap()];
        s.start_test();
        let marks = |s: &Session| {
            canvas(s, None, &Fixed)
                .shapes
                .iter()
                .filter(|sh| {
                    matches!(sh, Shape::Circle { radius, stroke: Some(st), .. }
                        if *radius == 8.0 && st.color == COMPRESSION)
                })
                .count()
        };
        s.scrub(over - 0.05);
        let before = marks(&s);
        s.scrub(over);
        assert!(
            marks(&s) > before,
            "a member gets its ✕ where the truck first takes it past the code"
        );
    }

    /// The empty site tells a new player how to start, and stops once a member exists.
    #[test]
    fn an_empty_site_shows_how_to_start_until_the_first_member() {
        let mut s = session(SiteId::Creek);
        let hint = "從左邊橋台的節點按住，拖到另一個點，就畫出一根桿件";
        assert!(texts(&canvas(&s, None, &Fixed).shapes).contains(&hint.to_string()));
        s.edit(|d, _| d.add_member(0, 1, crate::Stock::DEFAULT));
        assert!(!texts(&canvas(&s, None, &Fixed).shapes).contains(&hint.to_string()));
    }

    /// Hovering a member with the select tool names it and gives its length.
    #[test]
    fn hovering_a_member_with_the_select_tool_names_it() {
        let mut s = session(SiteId::Creek);
        s.load_design(crate::reference::reference(SiteId::Creek));
        s.pick_tool(Tool::Select);
        let m = &s.design.members[0];
        let mid = s
            .camera
            .to_screen(s.design.joints[m.a].lerp(s.design.joints[m.b], 0.5));
        let tip = canvas(&s, Some(mid), &Fixed).tooltip.expect("a tooltip");
        assert!(tip.starts_with("#1 "), "{tip}");
        assert!(canvas(&s, None, &Fixed).tooltip.is_none());
    }

    #[test]
    fn dashes_cover_the_line_with_gaps() {
        let mut p = Painter::new(&Fixed);
        p.dashed_line(
            &[px(0.0, 0.0), px(100.0, 0.0)],
            stroke(1.0, GRAPHITE),
            6.0,
            4.0,
        );
        assert_eq!(p.shapes.len(), 10);
        let Shape::Line { a, b, .. } = &p.shapes[9] else {
            panic!()
        };
        assert_eq!((a.x, b.x), (90.0, 96.0));
    }
}
