use critical_core::palette::Rgba;
use critical_core::scene::{Edge, Font, Measure, Shape, Stroke};
use critical_core::view::{Bounds, Px, px};
use egui::{Color32, FontId, Pos2, Rect, StrokeKind, Vec2, epaint::PathShape, pos2};

use crate::theme;

pub fn color([r, g, b, a]: Rgba) -> Color32 {
    Color32::from_rgba_premultiplied(r, g, b, a)
}

pub fn pos(p: Px) -> Pos2 {
    pos2(p.x, p.y)
}

pub fn from_pos(p: Pos2) -> Px {
    px(p.x, p.y)
}

pub fn from_vec(v: Vec2) -> Px {
    px(v.x, v.y)
}

pub fn rect(b: Bounds) -> Rect {
    Rect::from_min_max(pos(b.min), pos(b.max))
}

pub fn bounds(r: Rect) -> Bounds {
    Bounds {
        min: from_pos(r.min),
        max: from_pos(r.max),
    }
}

fn font(font: Font, size: f32) -> FontId {
    match font {
        Font::Body => theme::body(size),
        Font::Bold => theme::bold(size),
        Font::Mono => theme::mono(size),
        Font::MonoBold => theme::mono_bold(size),
    }
}

fn stroke(s: Stroke) -> egui::Stroke {
    egui::Stroke::new(s.width, color(s.color))
}

pub struct Fonts<'a>(pub &'a egui::Context);

impl Measure for Fonts<'_> {
    fn size(&self, text: &str, f: Font, size: f32) -> Px {
        let s = self.0.fonts_mut(|fonts| {
            fonts
                .layout_no_wrap(text.to_owned(), font(f, size), Color32::WHITE)
                .size()
        });
        px(s.x, s.y)
    }
}

pub fn draw(p: &egui::Painter, shapes: &[Shape]) {
    for shape in shapes {
        match shape {
            Shape::Line { a, b, stroke: s } => {
                p.line_segment([pos(*a), pos(*b)], stroke(*s));
            }
            Shape::Path { points, stroke: s } => {
                p.add(PathShape::line(
                    points.iter().copied().map(pos).collect(),
                    stroke(*s),
                ));
            }
            Shape::Polygon {
                points,
                fill,
                stroke: s,
            } => {
                p.add(egui::Shape::convex_polygon(
                    points.iter().copied().map(pos).collect(),
                    color(*fill),
                    s.map_or(egui::Stroke::NONE, stroke),
                ));
            }
            Shape::Rect {
                rect: r,
                radius,
                fill,
                stroke: s,
                edge,
            } => {
                p.rect(
                    rect(*r),
                    *radius,
                    color(*fill),
                    s.map_or(egui::Stroke::NONE, stroke),
                    match edge {
                        Edge::Inside => StrokeKind::Inside,
                        Edge::Middle => StrokeKind::Middle,
                        Edge::Outside => StrokeKind::Outside,
                    },
                );
            }
            Shape::Circle {
                center,
                radius,
                fill,
                stroke: s,
            } => {
                p.circle(
                    pos(*center),
                    *radius,
                    color(*fill),
                    s.map_or(egui::Stroke::NONE, stroke),
                );
            }
            Shape::Text {
                pos: at,
                text,
                font: f,
                size,
                color: c,
            } => {
                let galley = p.layout_no_wrap(text.clone(), font(*f, *size), color(*c));
                p.galley(pos(*at), galley, color(*c));
            }
            Shape::Clip { rect: r, shapes } => {
                let clipped = p.with_clip_rect(rect(*r).intersect(p.clip_rect()));
                draw(&clipped, shapes);
            }
        }
    }
}
