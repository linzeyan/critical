use crate::palette::*;
use crate::scene::{Align, Font, Painter, stroke};
use crate::view::{Bounds, Px, px};
use crate::{Analysis, MemberResult, Stock};

pub const HEIGHT: f32 = 150.0;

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
    pub plot: Bounds,
    pub x: Axis,
    pub y: Axis,
}

impl Frame {
    pub fn at(&self, x: f64, y: f64) -> Px {
        px(
            self.x.map(x, self.plot.left(), self.plot.right()),
            self.y.map(y, self.plot.bottom(), self.plot.top()),
        )
    }

    pub fn x_of(&self, sx: f32) -> f64 {
        self.x.unmap(sx, self.plot.left(), self.plot.right())
    }
}

fn frame(p: &mut Painter, rect: Bounds, x: Axis, y: Axis, x_unit: &str, y_unit: &str) -> Frame {
    let plot = Bounds {
        min: rect.min + px(40.0, 8.0),
        max: rect.max - px(8.0, 22.0),
    };
    let f = Frame { plot, x, y };
    p.clip(rect.expand(2.0), |p| {
        p.rect_filled(rect, 4.0, WHITE);
        for v in f.y.ticks(4) {
            let s = f.at(f.x.min, v);
            let strong = v == 0.0;
            p.line_segment(
                [px(plot.left(), s.y), px(plot.right(), s.y)],
                stroke(1.0, if strong { GRAPHITE_SOFT } else { GRID_FAINT }),
            );
            p.text(
                px(plot.left() - 5.0, s.y),
                Align::RIGHT_CENTER,
                short(v),
                Font::Mono,
                10.0,
                MUTED,
            );
        }
        let title = p.text(
            px(plot.right(), plot.bottom() + 4.0),
            Align::RIGHT_TOP,
            x_unit,
            Font::Body,
            10.0,
            MUTED,
        );
        for v in f.x.ticks(4) {
            let s = f.at(v, f.y.min);
            p.line_segment(
                [px(s.x, plot.bottom()), px(s.x, plot.bottom() + 3.0)],
                stroke(1.0, GRID),
            );
            let label = short(v);
            let size = p.measure(&label, Font::Mono, 10.0);
            let at = px(s.x - size.x / 2.0, plot.bottom() + 4.0);
            if !Bounds::from_min_size(at, size)
                .expand(3.0)
                .intersects(title)
            {
                p.text_at(at, label, Font::Mono, 10.0, MUTED);
            }
        }
        p.line_segment(
            [px(plot.left(), plot.bottom()), plot.max],
            stroke(1.0, GRID),
        );
        p.text(
            rect.min + px(2.0, 0.0),
            Align::LEFT_TOP,
            y_unit,
            Font::Body,
            10.0,
            MUTED,
        );
    });
    f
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

fn line(p: &mut Painter, f: &Frame, points: &[(f64, f64)], color: Rgba) {
    let pts: Vec<Px> = points.iter().map(|&(x, y)| f.at(x, y)).collect();
    p.clip(f.plot.expand(1.0), |p| p.line(pts, stroke(2.0, color)));
}

fn signed_line(p: &mut Painter, f: &Frame, points: &[(f64, f64)]) {
    p.clip(f.plot.expand(1.0), |p| {
        for w in points.windows(2) {
            let (a, b) = (w[0], w[1]);
            if a.1.signum() != b.1.signum() && a.1 != 0.0 && b.1 != 0.0 {
                let t = a.1 / (a.1 - b.1);
                let mid = a.0 + (b.0 - a.0) * t;
                p.line_segment(
                    [f.at(a.0, a.1), f.at(mid, 0.0)],
                    stroke(2.0, force_color(a.1)),
                );
                p.line_segment(
                    [f.at(mid, 0.0), f.at(b.0, b.1)],
                    stroke(2.0, force_color(b.1)),
                );
            } else {
                p.line_segment(
                    [f.at(a.0, a.1), f.at(b.0, b.1)],
                    stroke(2.0, force_color(a.1 + b.1)),
                );
            }
        }
    });
}

fn hline(p: &mut Painter, f: &Frame, y: f64, color: Rgba, label: &str) {
    let a = f.at(f.x.min, y);
    let b = f.at(f.x.max, y);
    p.clip(f.plot.expand(14.0), |p| {
        p.dashed_line(&[a, b], stroke(1.2, color), 5.0, 4.0);
        let below = a.y < f.plot.top() + 14.0;
        let (anchor, dy) = if below {
            (Align::RIGHT_TOP, 2.0)
        } else {
            (Align::RIGHT_BOTTOM, -2.0)
        };
        p.text(
            px(b.x - 2.0, b.y + dy),
            anchor,
            label,
            Font::Body,
            10.5,
            GRAPHITE_SOFT,
        );
    });
}

fn vline(p: &mut Painter, f: &Frame, x: f64, color: Rgba) {
    let a = f.at(x, f.y.min);
    p.clip(f.plot.expand(1.0), |p| {
        p.line_segment(
            [px(a.x, f.plot.bottom()), px(a.x, f.plot.top())],
            stroke(1.2, color),
        );
    });
}

fn marker(p: &mut Painter, f: &Frame, x: f64, y: f64, color: Rgba, label: &str) {
    let c = f.at(x, y);
    p.clip(f.plot.expand(30.0), |p| {
        p.circle(c, 4.5, color, Some(stroke(2.0, WHITE)));
        let right = c.x < f.plot.center().x;
        let (anchor, dx) = if right {
            (Align::LEFT_BOTTOM, 7.0)
        } else {
            (Align::RIGHT_BOTTOM, -7.0)
        };
        let size = p.measure(label, Font::MonoBold, 10.5);
        let r = anchor.anchor(c + px(dx, -4.0), size);
        p.rect_filled(r.expand2(px(3.0, 1.0)), 3.0, white_alpha(230));
        p.text_at(r.min, label, Font::MonoBold, 10.5, GRAPHITE);
    });
}

fn hover(p: &mut Painter, f: &Frame, at: Option<Px>, value: impl Fn(f64) -> (f64, String)) {
    let Some(at) = at else { return };
    if !f.plot.expand(4.0).contains(at) {
        return;
    }
    let x = f.x_of(at.x).clamp(f.x.min, f.x.max);
    let (y, text) = value(x);
    let c = f.at(x, y);
    p.clip(f.plot.expand(60.0), |p| {
        p.line_segment(
            [px(c.x, f.plot.top()), px(c.x, f.plot.bottom())],
            stroke(1.0, GRAPHITE_SOFT),
        );
        p.circle(c, 4.0, GRAPHITE, Some(stroke(1.5, WHITE)));
        let size = p.measure(&text, Font::Mono, 10.5) + px(10.0, 6.0);
        let mut r = Bounds::from_min_size(px(c.x + 10.0, f.plot.top()), size);
        if r.right() > f.plot.right() + 8.0 {
            r = r.translate(px(-size.x - 20.0, 0.0));
        }
        p.rect_filled(r, 4.0, GRAPHITE);
        p.text_at(r.min + px(5.0, 3.0), text, Font::Mono, 10.5, WHITE);
    });
}

pub fn buckling(p: &mut Painter, rect: Bounds, stock: Stock, r: &MemberResult, at: Option<Px>) {
    let len = r.length;
    let x_max = (len * 2.0).max(8.0);
    let curve: Vec<(f64, f64)> = (1..=80)
        .map(|i| {
            let l = x_max * i as f64 / 80.0;
            (l, stock.compression_capacity(l))
        })
        .collect();
    let y_max = curve[0].1.max(r.max_compression) * 1.1;
    let f = frame(
        p,
        rect,
        Axis {
            min: 0.0,
            max: x_max,
        },
        Axis {
            min: 0.0,
            max: y_max,
        },
        "桿長 m",
        "容許壓力 kN",
    );
    line(p, &f, &curve, COMPRESSION);
    if r.max_compression > 0.0 {
        hline(
            p,
            &f,
            r.max_compression,
            GRAPHITE_SOFT,
            &format!("需求 {:.0} kN", r.max_compression),
        );
    }
    marker(
        p,
        &f,
        len,
        r.compression_capacity,
        GRAPHITE,
        &format!("{:.2} m", len),
    );
    hover(p, &f, at, |l| {
        let c = stock.compression_capacity(l);
        (c, format!("L {l:.1} m  φPn {c:.0} kN"))
    });
}

pub fn influence(
    p: &mut Painter,
    rect: Bounds,
    analysis: &Analysis,
    m: usize,
    truck: Option<f64>,
    at: Option<Px>,
) {
    let r = &analysis.members[m];
    let pts: Vec<(f64, f64)> = analysis
        .positions
        .iter()
        .enumerate()
        .step_by(2)
        .map(|(i, &x)| (x, analysis.force(m, i)))
        .collect();
    let lo = pts.iter().map(|p| p.1).fold(0.0, f64::min);
    let hi = pts.iter().map(|p| p.1).fold(0.0, f64::max);
    let pad = (hi - lo).max(1.0) * 0.15;
    let show_t = r.tension_capacity <= hi + (hi - lo) * 0.6;
    let show_c = -r.compression_capacity >= lo - (hi - lo) * 0.6;
    let y = Axis {
        min: (lo - pad).min(if show_c {
            -r.compression_capacity * 1.15
        } else {
            0.0
        }),
        max: (hi + pad).max(if show_t {
            r.tension_capacity * 1.15
        } else {
            0.0
        }),
    };
    let end = analysis.positions.last().copied().unwrap_or(1.0);
    let f = frame(
        p,
        rect,
        Axis { min: 0.0, max: end },
        y,
        "卡車車頭位置 m",
        "軸力 kN",
    );
    signed_line(p, &f, &pts);
    if show_t {
        hline(p, &f, r.tension_capacity, TENSION, "容許拉力");
    }
    if show_c {
        hline(p, &f, -r.compression_capacity, COMPRESSION, "容許壓力");
    }
    let crit = r.critical_position;
    let n = analysis.force(m, crit);
    marker(
        p,
        &f,
        analysis.positions[crit],
        n,
        GRAPHITE,
        &format!("{n:+.0}"),
    );
    if let Some(front) = truck {
        vline(p, &f, front, SAFETY);
    }
    hover(p, &f, at, |x| {
        let n = analysis.force_at(m, x);
        (n, format!("{x:.1} m  {n:+.0} kN"))
    });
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
