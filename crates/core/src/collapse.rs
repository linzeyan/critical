use crate::analysis::{StaticCheck, add_truck, dead_loads, static_check};
use crate::design::Design;
use crate::geom::Point;
use crate::site::{Site, Support};

pub const RECHECK_DELAY: f64 = 0.35;
pub const MAX_TIME: f64 = 6.0;
const SUBSTEPS: usize = 16;
const BREAK_STRAIN: f64 = 0.08;
const GRAVITY: f64 = 9.81;
const FRICTION: f64 = 0.15;
const SEAT: f64 = 0.6;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Breaking,
    Falling,
    Fell,
    Survived,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Phase {
    Checking { next: f64 },
    Falling,
    Done(Outcome),
}

pub struct Collapse {
    design: Design,
    site: Site,
    front: Option<f64>,
    pos: Vec<Point>,
    prev: Vec<Point>,
    vel: Vec<Point>,
    inv_mass: Vec<f64>,
    support: Vec<Option<Support>>,
    origin: Vec<Point>,
    rest: Vec<f64>,
    broken: Vec<Option<f64>>,
    phase: Phase,
    time: f64,
    calm: f64,
}

impl Collapse {
    pub fn new(design: &Design, site: &Site, front: Option<f64>, initial: &[usize]) -> Collapse {
        let n = design.joints.len();
        let mut weights: Vec<f64> = dead_loads(design, site, &[], false)
            .iter()
            .map(|p| -p.y)
            .collect();
        if let Some(front) = front {
            let mut truck = vec![Point::default(); n];
            add_truck(&mut truck, site, front, false);
            for (w, t) in weights.iter_mut().zip(&truck) {
                *w -= t.y;
            }
        }
        let support: Vec<Option<Support>> = (0..n)
            .map(|j| site.fixed.get(j).and_then(|f| f.support))
            .collect();
        let inv_mass = (0..n)
            .map(|j| {
                let active = design.joint_degree(j) > 0 || j < site.deck_count();
                if !active || support[j] == Some(Support::Pin) || weights[j] <= 0.0 {
                    0.0
                } else {
                    1.0 / weights[j]
                }
            })
            .collect();
        let mut broken = vec![None; design.members.len()];
        for &m in initial {
            if let Some(b) = broken.get_mut(m) {
                *b = Some(0.0);
            }
        }
        Collapse {
            rest: (0..design.members.len())
                .map(|m| design.length(m))
                .collect(),
            design: design.clone(),
            site: site.clone(),
            front,
            pos: design.joints.clone(),
            prev: design.joints.clone(),
            vel: vec![Point::default(); n],
            inv_mass,
            support,
            origin: design.joints.clone(),
            broken,
            phase: Phase::Checking {
                next: RECHECK_DELAY,
            },
            time: 0.0,
            calm: 0.0,
        }
    }

    pub fn joints(&self) -> &[Point] {
        &self.pos
    }

    pub fn broken_at(&self, member: usize) -> Option<f64> {
        self.broken.get(member).copied().flatten()
    }

    pub fn time(&self) -> f64 {
        self.time
    }

    pub fn outcome(&self) -> Outcome {
        match self.phase {
            Phase::Checking { .. } => Outcome::Breaking,
            Phase::Falling => Outcome::Falling,
            Phase::Done(o) => o,
        }
    }

    pub fn finished(&self) -> bool {
        matches!(self.phase, Phase::Done(_))
    }

    pub fn step(&mut self, dt: f64) {
        if self.finished() {
            return;
        }
        let dt = dt.clamp(0.0, 1.0 / 20.0);
        self.time += dt;
        match self.phase {
            Phase::Checking { next } if self.time >= next => self.recheck(),
            Phase::Falling => self.simulate(dt),
            _ => {}
        }
    }

    fn removed(&self) -> Vec<bool> {
        self.broken.iter().map(|b| b.is_some()).collect()
    }

    fn recheck(&mut self) {
        match static_check(&self.design, &self.site, &self.removed(), self.front) {
            StaticCheck::Unstable => self.phase = Phase::Falling,
            StaticCheck::Stable { over, .. } if over.is_empty() => {
                self.phase = Phase::Done(Outcome::Survived)
            }
            StaticCheck::Stable { over, .. } => {
                for m in over {
                    self.broken[m] = Some(self.time);
                }
                self.phase = Phase::Checking {
                    next: self.time + RECHECK_DELAY,
                };
            }
        }
    }

    fn simulate(&mut self, dt: f64) {
        let h = dt / SUBSTEPS as f64;
        if h <= 0.0 {
            return;
        }
        for _ in 0..SUBSTEPS {
            for j in 0..self.pos.len() {
                self.prev[j] = self.pos[j];
                if self.inv_mass[j] > 0.0 {
                    self.vel[j].y -= GRAVITY * h;
                    self.pos[j] = self.pos[j] + self.vel[j].scale(h);
                }
            }
            for m in 0..self.design.members.len() {
                if self.broken[m].is_some() {
                    continue;
                }
                let (a, b) = (self.design.members[m].a, self.design.members[m].b);
                let (wa, wb) = (self.inv_mass[a], self.inv_mass[b]);
                let w = wa + wb;
                if w == 0.0 {
                    continue;
                }
                let d = self.pos[b] - self.pos[a];
                let l = d.len().max(1e-9);
                let c = l - self.rest[m];
                if c.abs() > BREAK_STRAIN * self.rest[m] {
                    self.broken[m] = Some(self.time);
                    continue;
                }
                let corr = d.scale(c / (w * l));
                self.pos[a] = self.pos[a] + corr.scale(wa);
                self.pos[b] = self.pos[b] - corr.scale(wb);
            }
            for j in 0..self.pos.len() {
                if self.inv_mass[j] == 0.0 {
                    continue;
                }
                if self.support[j] == Some(Support::Roller)
                    && self.pos[j].y < self.origin[j].y
                    && (self.pos[j].x - self.origin[j].x).abs() < SEAT
                {
                    self.pos[j].y = self.origin[j].y;
                }
                let g = self.site.ground_y(self.pos[j].x);
                if self.pos[j].y < g {
                    self.pos[j].y = g;
                    self.pos[j].x = self.prev[j].x + (self.pos[j].x - self.prev[j].x) * FRICTION;
                }
                self.vel[j] = (self.pos[j] - self.prev[j]).scale(1.0 / h);
            }
        }
        let fastest = self.vel.iter().map(|v| v.len()).fold(0.0, f64::max);
        self.calm = if fastest < 0.05 { self.calm + dt } else { 0.0 };
        if self.calm > 0.5 || self.time > MAX_TIME {
            self.phase = Phase::Done(Outcome::Fell);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Analysis;
    use crate::material::{MaterialId, Section, Shape, Stock};
    use crate::site::{PANEL, SiteId};

    fn warren(site: &Site, stock: Stock) -> Design {
        let mut d = Design::new(site);
        let n = site.deck_count();
        let top: Vec<usize> = (0..n - 1)
            .map(|i| {
                d.add_joint(site, Point::new((i as f64 + 0.5) * PANEL, 3.5))
                    .unwrap()
            })
            .collect();
        for (i, &t) in top.iter().enumerate() {
            d.add_member(i, i + 1, stock).unwrap();
            d.add_member(i, t, stock).unwrap();
            d.add_member(i + 1, t, stock).unwrap();
        }
        for w in top.windows(2) {
            d.add_member(w[0], w[1], stock).unwrap();
        }
        d
    }

    fn run(c: &mut Collapse) {
        for _ in 0..(MAX_TIME * 60.0) as usize + 120 {
            c.step(1.0 / 60.0);
            for p in c.joints() {
                assert!(p.x.is_finite() && p.y.is_finite());
            }
            if c.finished() {
                break;
            }
        }
    }

    #[test]
    fn an_overloaded_bridge_falls_into_the_valley_and_comes_to_rest() {
        let site = SiteId::Valley.site();
        let thin = Stock {
            material: MaterialId::Carbon,
            section: Section::new(Shape::Bar, 40).unwrap(),
        };
        let d = warren(&site, thin);
        let a = Analysis::run(&d, &site);
        let first = a.first_failure.expect("40 mm bars fail");
        let front = a.positions[first];
        let mut c = Collapse::new(&d, &site, Some(front), &a.failing_at(first));
        run(&mut c);
        assert_eq!(c.outcome(), Outcome::Fell);
        let lowest = c.joints().iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        assert!(
            lowest < -3.0,
            "something should have dropped, lowest {lowest}"
        );
        for (j, p) in c.joints().iter().enumerate() {
            assert!(p.y >= site.ground_y(p.x) - 1e-6, "joint {j} below ground");
        }
    }

    #[test]
    fn a_redundant_bridge_survives_losing_one_member() {
        let site = SiteId::Creek.site();
        let stock = Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 400).unwrap(),
        };
        let mut d = warren(&site, stock);
        let n = site.deck_count();
        let extra = d.add_joint(&site, Point::new(12.0, -4.0)).unwrap();
        d.add_member(0, extra, stock).unwrap();
        d.add_member(n - 1, extra, stock).unwrap();
        d.add_member(3, extra, stock).unwrap();
        let mut c = Collapse::new(&d, &site, Some(10.0), &[0]);
        run(&mut c);
        assert_eq!(c.outcome(), Outcome::Survived);
        assert_eq!(c.joints(), d.joints.as_slice());
    }

    #[test]
    fn pinned_supports_never_move() {
        let site = SiteId::Valley.site();
        let d = warren(&site, Stock::DEFAULT);
        let all: Vec<usize> = (0..d.members.len()).step_by(2).collect();
        let mut c = Collapse::new(&d, &site, None, &all);
        run(&mut c);
        assert_eq!(c.joints()[0], site.fixed[0].at);
    }
}
