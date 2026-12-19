use critical_core::palette::Rgba;
use critical_core::scene::{Edge, Font, Measure, Shape, Stroke};
use critical_core::view::{self as cv, Px};
use gpui::{
    App, BorderStyle, Bounds, ContentMask, FontWeight, Hsla, PathBuilder, Pixels, Point,
    ShapedLine, TextAlign, TextRun, Window, WindowTextSystem, point, px, quad,
};

use crate::theme::{MONO, SANS, color};

pub fn pos(p: Px) -> Point<Pixels> {
    point(px(p.x), px(p.y))
}

pub fn bounds(b: cv::Bounds) -> Bounds<Pixels> {
    Bounds::from_corners(pos(b.min), pos(b.max))
}

pub fn from_bounds(b: Bounds<Pixels>) -> cv::Bounds {
    let (min, max) = (b.origin, b.bottom_right());
    cv::Bounds {
        min: cv::px(f32::from(min.x), f32::from(min.y)),
        max: cv::px(f32::from(max.x), f32::from(max.y)),
    }
}

fn font(f: Font) -> gpui::Font {
    let (family, weight) = match f {
        Font::Body => (SANS, FontWeight::NORMAL),
        Font::Bold => (SANS, FontWeight::SEMIBOLD),
        Font::Mono => (MONO, FontWeight::NORMAL),
        Font::MonoBold => (MONO, FontWeight::SEMIBOLD),
    };
    gpui::Font {
        weight,
        ..gpui::font(family)
    }
}

fn shaped(ts: &WindowTextSystem, text: &str, f: Font, size: f32, c: Hsla) -> ShapedLine {
    let run = TextRun {
        len: text.len(),
        font: font(f),
        color: c,
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    ts.shape_line(text.to_owned().into(), px(size), &[run], None)
}

fn line_height(line: &ShapedLine) -> Pixels {
    line.ascent + line.descent
}

pub struct Fonts<'a>(pub &'a WindowTextSystem);

impl Measure for Fonts<'_> {
    fn size(&self, text: &str, f: Font, size: f32) -> Px {
        text.split('\n').fold(Px::ZERO, |acc, row| {
            let line = shaped(self.0, row, f, size, Hsla::default());
            cv::px(
                acc.x.max(f32::from(line.width)),
                acc.y + f32::from(line_height(&line)),
            )
        })
    }
}

fn polyline(window: &mut Window, points: &[Px], closed: bool, s: Stroke) {
    if points.len() < 2 {
        return;
    }
    let mut path = PathBuilder::stroke(px(s.width));
    path.move_to(pos(points[0]));
    for &p in &points[1..] {
        path.line_to(pos(p));
    }
    if closed {
        path.close();
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, color(s.color));
    }
}

fn fill(window: &mut Window, points: &[Px], c: Rgba) {
    if points.len() < 3 {
        return;
    }
    let mut path = PathBuilder::fill();
    path.move_to(pos(points[0]));
    for &p in &points[1..] {
        path.line_to(pos(p));
    }
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, color(c));
    }
}

fn rounded(
    window: &mut Window,
    rect: cv::Bounds,
    radius: f32,
    c: Rgba,
    s: Option<Stroke>,
    edge: Edge,
) {
    let w = s.map_or(0.0, |s| s.width);
    let grow = match edge {
        Edge::Inside => 0.0,
        Edge::Middle => w / 2.0,
        Edge::Outside => w,
    };
    window.paint_quad(quad(
        bounds(rect.expand(grow)),
        px(radius + grow),
        color(c),
        px(w),
        color(s.map_or([0; 4], |s| s.color)),
        BorderStyle::Solid,
    ));
}

pub fn draw(window: &mut Window, cx: &mut App, shapes: &[Shape]) {
    for shape in shapes {
        match shape {
            Shape::Line { a, b, stroke } => polyline(window, &[*a, *b], false, *stroke),
            Shape::Path { points, stroke } => polyline(window, points, false, *stroke),
            Shape::Polygon {
                points,
                fill: c,
                stroke,
            } => {
                fill(window, points, *c);
                if let Some(s) = stroke {
                    polyline(window, points, true, *s);
                }
            }
            Shape::Rect {
                rect,
                radius,
                fill: c,
                stroke,
                edge,
            } => rounded(window, *rect, *radius, *c, *stroke, *edge),
            Shape::Circle {
                center,
                radius,
                fill: c,
                stroke,
            } => {
                let r = cv::Bounds::from_center_size(*center, cv::px(radius * 2.0, radius * 2.0));
                rounded(window, r, *radius, *c, *stroke, Edge::Middle);
            }
            Shape::Text {
                pos: at,
                text,
                font: f,
                size,
                color: c,
            } => {
                let mut origin = pos(*at);
                for row in text.split('\n') {
                    let line = shaped(window.text_system(), row, *f, *size, color(*c));
                    let h = line_height(&line);
                    let _ = line.paint(origin, h, TextAlign::Left, None, window, cx);
                    origin.y += h;
                }
            }
            Shape::Clip { rect, shapes } => {
                let mask = ContentMask {
                    bounds: bounds(*rect),
                };
                window.with_content_mask(Some(mask), |window| draw(window, cx, shapes));
            }
        }
    }
}
