use crate::material::{Section, Shape};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cut {
    pub along: f64,
    pub offset: f64,
    pub depth: f64,
    pub radius: f64,
}

impl Cut {
    pub fn depth_at(&self, x: f64) -> f64 {
        let d = self.offset.hypot(x - self.along);
        (self.depth * (1.0 - d / self.radius)).max(0.0)
    }

    fn span(&self) -> Option<(f64, f64)> {
        (self.offset < self.radius).then(|| {
            let h = (self.radius * self.radius - self.offset * self.offset).sqrt();
            (self.along - h, self.along + h)
        })
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Notch(pub Vec<Cut>);

impl Notch {
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn depth(&self, x: f64) -> f64 {
        self.0.iter().map(|c| c.depth_at(x)).sum()
    }

    pub fn breaks(&self, length: f64) -> Vec<f64> {
        let mut out = vec![0.0, length];
        for c in &self.0 {
            if let Some((lo, hi)) = c.span() {
                out.extend([lo, c.along, hi]);
            }
        }
        let mut out: Vec<f64> = out.into_iter().map(|x| x.clamp(0.0, length)).collect();
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        out
    }

    pub fn samples(&self, length: f64) -> Vec<f64> {
        let breaks = self.breaks(length);
        let mut out: Vec<f64> = breaks.windows(2).map(|w| (w[0] + w[1]) / 2.0).collect();
        out.extend(&breaks);
        out.extend((1..SAMPLES).map(|k| length * k as f64 / SAMPLES as f64));
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-9);
        out
    }

    pub fn deepest(&self, length: f64) -> f64 {
        self.samples(length)
            .into_iter()
            .map(|x| self.depth(x))
            .fold(0.0, f64::max)
    }

    pub fn severs(&self, section: &Section, length: f64) -> bool {
        self.deepest(length) >= sever_depth(section) - 1e-12
    }
}

pub const SAMPLES: usize = 64;

pub fn sever_depth(section: &Section) -> f64 {
    match section.shape {
        Shape::Bar => section.width() / 2.0,
        Shape::Tube => section.wall(),
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Net {
    pub area: f64,
    pub inertia: f64,
    pub plastic: f64,
}

impl Net {
    pub fn of(section: &Section, depth: f64) -> Net {
        let outer = section.width() - 2.0 * depth;
        let inner = match section.shape {
            Shape::Bar => 0.0,
            Shape::Tube => section.width() - 2.0 * section.wall(),
        };
        if outer <= inner + 1e-12 {
            return Net {
                area: 0.0,
                inertia: 0.0,
                plastic: 0.0,
            };
        }
        Net {
            area: outer.powi(2) - inner.powi(2),
            inertia: (outer.powi(4) - inner.powi(4)) / 12.0,
            plastic: (outer.powi(3) - inner.powi(3)) / 4.0,
        }
    }
}

pub fn integrate<const N: usize>(breaks: &[f64], f: impl Fn(f64) -> [f64; N]) -> [f64; N] {
    let g = (0.6f64).sqrt();
    let nodes = [(-g, 5.0 / 9.0), (0.0, 8.0 / 9.0), (g, 5.0 / 9.0)];
    let mut out = [0.0; N];
    let span = breaks.last().copied().unwrap_or(0.0) - breaks.first().copied().unwrap_or(0.0);
    for w in breaks.windows(2) {
        let (a, b) = (w[0], w[1]);
        if b <= a {
            continue;
        }
        let cells = ((b - a) / span * CELLS as f64).ceil().max(1.0) as usize;
        let h = (b - a) / cells as f64;
        for i in 0..cells {
            let mid = a + (i as f64 + 0.5) * h;
            for (t, weight) in nodes {
                let v = f(mid + t * h / 2.0);
                for (o, v) in out.iter_mut().zip(v) {
                    *o += weight * h / 2.0 * v;
                }
            }
        }
    }
    out
}

const CELLS: usize = 64;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_uncut_section_keeps_its_closed_form_properties() {
        for shape in Shape::ALL {
            for size in [30, 120, 500] {
                let s = Section::new(shape, size).unwrap();
                let n = Net::of(&s, 0.0);
                assert!((n.area - s.area()).abs() < 1e-12 * s.area().max(1.0));
                assert!((n.inertia - s.inertia()).abs() < 1e-9 * s.inertia());
                assert!((n.plastic - s.plastic_modulus()).abs() < 1e-9 * s.plastic_modulus());
            }
        }
    }

    #[test]
    fn a_wrapped_cut_shrinks_a_bar_from_every_face() {
        let s = Section::new(Shape::Bar, 100).unwrap();
        let side = 0.1 - 2.0 * 0.02;
        let n = Net::of(&s, 0.02);
        assert!((n.area - side * side).abs() < 1e-15);
        assert!((n.inertia - side.powi(4) / 12.0).abs() < 1e-15);
        assert!((n.plastic - side.powi(3) / 4.0).abs() < 1e-15);
        assert_eq!(sever_depth(&s), 0.05);
        assert_eq!(Net::of(&s, 0.05).area, 0.0);
    }

    #[test]
    fn a_wrapped_cut_thins_a_tube_wall_and_severs_it_at_the_wall() {
        let s = Section::new(Shape::Tube, 200).unwrap();
        let (b, t, d): (f64, f64, f64) = (0.2, 0.01, 0.004);
        let n = Net::of(&s, d);
        let (o, i) = (b - 2.0 * d, b - 2.0 * t);
        assert!((n.area - (o * o - i * i)).abs() < 1e-15);
        assert!((n.inertia - (o.powi(4) - i.powi(4)) / 12.0).abs() < 1e-15);
        assert_eq!(sever_depth(&s), t);
        assert_eq!(Net::of(&s, t).area, 0.0);
    }

    #[test]
    fn the_cut_depth_falls_linearly_with_distance_from_the_charge() {
        let c = Cut {
            along: 1.0,
            offset: 0.3,
            depth: 0.05,
            radius: 0.5,
        };
        assert!((c.depth_at(1.0) - 0.05 * (1.0 - 0.3 / 0.5)).abs() < 1e-15);
        assert!((c.depth_at(1.4) - 0.05 * (1.0 - 0.5 / 0.5)).abs() < 1e-15);
        assert_eq!(c.depth_at(2.0), 0.0);
        let n = Notch(vec![c, Cut { offset: 0.0, ..c }]);
        assert!((n.depth(1.0) - 0.07).abs() < 1e-15);
    }

    #[test]
    fn gauss_is_exact_for_quintics_and_steps_on_each_piece() {
        let [a, b] = integrate(&[0.0, 1.0, 3.0], |x| {
            [x.powi(5), if x < 1.0 { 1.0 } else { 2.0 }]
        });
        assert!((a - 729.0 / 6.0).abs() < 1e-10);
        assert!((b - 5.0).abs() < 1e-12);
    }
}
