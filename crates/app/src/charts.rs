use egui::{Align2, Color32, Pos2, Rect, Sense, Stroke, Ui, epaint::PathShape, pos2, vec2};

use crate::theme::{self, *};

pub struct Axis {
    pub min: f64,
    pub max: f64,
}

impl Axis {
    fn map(&self, v: f64, lo: f32, hi: f32) -> f32 {
        let t = ((v - self.min) / (self.max - self.min)).clamp(-0.05, 1.05) as f32;
        lo + (hi - lo) * t
    }

    fn unmap(&self, s: f32, lo: f32, hi: f32) -> f64 {
        self.min + (self.max - self.min) * ((s - lo) / (hi - lo)) as f64
    }

    fn ticks(&self, count: usize) -> Vec<f64> {
        let span = (self.max - self.min).abs().max(1e-9);
        let raw = span / count as f64;
        let mag = 10f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 2.5, 5.0, 10.0]
            .iter()
            .map(|m| m * mag)
            .find(|s| *s >= raw)
            .unwrap_or(10.0 * mag);
        let mut v = (self.min / step).ceil() * step;
        let mut out = Vec::new();
        while v <= self.max + 1e-9 {
            out.push(if v.abs() < step * 1e-6 { 0.0 } else { v });
            v += step;
        }
        out
    }
}

pub struct Frame {
    pub plot: Rect,
    pub x: Axis,
    pub y: Axis,
}

impl Frame {
    pub fn at(&self, x: f64, y: f64) -> Pos2 {
        pos2(
            self.x.map(x, self.plot.left(), self.plot.right()),
            self.y.map(y, self.plot.bottom(), self.plot.top()),
        )
    }

    pub fn x_of(&self, sx: f32) -> f64 {
        self.x.unmap(sx, self.plot.left(), self.plot.right())
    }
}

pub fn frame(
    ui: &mut Ui,
    height: f32,
    x: Axis,
    y: Axis,
    x_unit: &str,
    y_unit: &str,
) -> (Frame, egui::Response) {
    let width = ui.available_width();
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::hover());
    let p = ui.painter_at(rect.expand(2.0));
    let plot = Rect::from_min_max(rect.min + vec2(40.0, 8.0), rect.max - vec2(8.0, 22.0));
    let f = Frame { plot, x, y };
    p.rect_filled(rect, 4.0, Color32::WHITE);
    for v in f.y.ticks(4) {
        let s = f.at(f.x.min, v);
        let strong = v == 0.0;
        p.line_segment(
            [pos2(plot.left(), s.y), pos2(plot.right(), s.y)],
            Stroke::new(1.0, if strong { GRAPHITE_SOFT } else { GRID_FAINT }),
        );
        p.text(
            pos2(plot.left() - 5.0, s.y),
            Align2::RIGHT_CENTER,
            short(v),
            theme::mono(10.0),
            MUTED,
        );
    }
    let title = p.text(
        plot.right_bottom() + vec2(0.0, 4.0),
        Align2::RIGHT_TOP,
        x_unit,
        theme::body(10.0),
        MUTED,
    );
    for v in f.x.ticks(4) {
        let s = f.at(v, f.y.min);
        p.line_segment(
            [pos2(s.x, plot.bottom()), pos2(s.x, plot.bottom() + 3.0)],
            Stroke::new(1.0, GRID),
        );
        let label = p.layout_no_wrap(short(v), theme::mono(10.0), MUTED);
        let at = pos2(s.x - label.size().x / 2.0, plot.bottom() + 4.0);
        if !Rect::from_min_size(at, label.size())
            .expand(3.0)
            .intersects(title)
        {
            p.galley(at, label, MUTED);
        }
    }
    p.line_segment(
        [plot.left_bottom(), plot.right_bottom()],
        Stroke::new(1.0, GRID),
    );
    p.text(
        rect.left_top() + vec2(2.0, 0.0),
        Align2::LEFT_TOP,
        y_unit,
        theme::body(10.0),
        MUTED,
    );
    (f, response)
}

fn short(v: f64) -> String {
    if v.abs() >= 10_000.0 {
        format!("{:.0}k", v / 1000.0)
    } else if v.abs() >= 100.0 || v == v.round() {
        format!("{v:.0}")
    } else {
        format!("{v:.1}")
    }
}

pub fn line(ui: &Ui, f: &Frame, points: &[(f64, f64)], color: Color32) {
    let p = ui.painter_at(f.plot.expand(1.0));
    let pts: Vec<Pos2> = points.iter().map(|&(x, y)| f.at(x, y)).collect();
    p.add(PathShape::line(pts, Stroke::new(2.0, color)));
}

pub fn signed_line(ui: &Ui, f: &Frame, points: &[(f64, f64)]) {
    let p = ui.painter_at(f.plot.expand(1.0));
    for w in points.windows(2) {
        let (a, b) = (w[0], w[1]);
        if a.1.signum() != b.1.signum() && a.1 != 0.0 && b.1 != 0.0 {
            let t = a.1 / (a.1 - b.1);
            let mid = (a.0 + (b.0 - a.0) * t, 0.0);
            p.line_segment(
                [f.at(a.0, a.1), f.at(mid.0, 0.0)],
                Stroke::new(2.0, force_color(a.1)),
            );
            p.line_segment(
                [f.at(mid.0, 0.0), f.at(b.0, b.1)],
                Stroke::new(2.0, force_color(b.1)),
            );
        } else {
            p.line_segment(
                [f.at(a.0, a.1), f.at(b.0, b.1)],
                Stroke::new(2.0, force_color(a.1 + b.1)),
            );
        }
    }
}

pub fn hline(ui: &Ui, f: &Frame, y: f64, color: Color32, label: &str) {
    let p = ui.painter_at(f.plot.expand(14.0));
    let a = f.at(f.x.min, y);
    let b = f.at(f.x.max, y);
    p.extend(egui::Shape::dashed_line(
        &[a, b],
        Stroke::new(1.2, color),
        5.0,
        4.0,
    ));
    let below = a.y < f.plot.top() + 14.0;
    let (anchor, dy) = if below {
        (Align2::RIGHT_TOP, 2.0)
    } else {
        (Align2::RIGHT_BOTTOM, -2.0)
    };
    p.text(
        pos2(b.x - 2.0, b.y + dy),
        anchor,
        label,
        theme::body(10.5),
        GRAPHITE_SOFT,
    );
}

pub fn vline(ui: &Ui, f: &Frame, x: f64, color: Color32) {
    let p = ui.painter_at(f.plot.expand(1.0));
    let a = f.at(x, f.y.min);
    let b = f.at(x, f.y.max);
    p.line_segment(
        [pos2(a.x, f.plot.bottom()), pos2(b.x, f.plot.top())],
        Stroke::new(1.2, color),
    );
}

pub fn marker(ui: &Ui, f: &Frame, x: f64, y: f64, color: Color32, label: Option<&str>) {
    let p = ui.painter_at(f.plot.expand(30.0));
    let c = f.at(x, y);
    p.circle(c, 4.5, color, Stroke::new(2.0, Color32::WHITE));
    if let Some(text) = label {
        let right = c.x < f.plot.center().x;
        let anchor = if right {
            Align2::LEFT_BOTTOM
        } else {
            Align2::RIGHT_BOTTOM
        };
        let dx = if right { 7.0 } else { -7.0 };
        let galley = p.layout_no_wrap(text.to_owned(), theme::mono_bold(10.5), GRAPHITE);
        let r = anchor.anchor_size(c + vec2(dx, -4.0), galley.size());
        p.rect_filled(
            r.expand2(vec2(3.0, 1.0)),
            3.0,
            Color32::from_white_alpha(230),
        );
        p.galley(r.min, galley, GRAPHITE);
    }
}

pub fn hover(
    ui: &Ui,
    f: &Frame,
    response: &egui::Response,
    value: impl Fn(f64) -> Option<(f64, String)>,
) {
    let Some(at) = response.hover_pos() else {
        return;
    };
    if !f.plot.expand(4.0).contains(at) {
        return;
    }
    let x = f.x_of(at.x).clamp(f.x.min, f.x.max);
    let Some((y, text)) = value(x) else { return };
    let p = ui.painter_at(f.plot.expand(60.0));
    let c = f.at(x, y);
    p.line_segment(
        [pos2(c.x, f.plot.top()), pos2(c.x, f.plot.bottom())],
        Stroke::new(1.0, GRAPHITE_SOFT),
    );
    p.circle(c, 4.0, GRAPHITE, Stroke::new(1.5, Color32::WHITE));
    let galley = p.layout_no_wrap(text, theme::mono(10.5), Color32::WHITE);
    let size = galley.size() + vec2(10.0, 6.0);
    let mut r = Rect::from_min_size(pos2(c.x + 10.0, f.plot.top()), size);
    if r.right() > f.plot.right() + 8.0 {
        r = r.translate(vec2(-size.x - 20.0, 0.0));
    }
    p.rect_filled(r, 4.0, GRAPHITE);
    p.galley(r.min + vec2(5.0, 3.0), galley, Color32::WHITE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ticks_land_on_round_numbers_and_include_zero() {
        let t = Axis {
            min: -380.0,
            max: 412.0,
        }
        .ticks(4);
        assert!(t.contains(&0.0));
        assert!(
            t.iter()
                .all(|v| (v / 50.0).fract().abs() < 1e-9 || (v / 100.0).fract().abs() < 1e-9)
        );
        assert!(t.len() >= 3 && t.len() <= 9);
    }
}
