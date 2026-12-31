use crate::analysis::{AXLES, Element, End, add_truck, bearing, dead_loads, rotate, static_state};
use crate::design::Design;
use crate::geom::Point;
use crate::material::{GRAVITY, Phi};
use crate::notch::Notch;
use crate::site::{PANEL, Site, Support};
use crate::truck::{Road, Truck};

pub const MAX_TIME: f64 = 6.0;
pub const FRICTION: f64 = 0.45;
const SETTLED: f64 = 0.05;
const MOVED: f64 = 0.3;
const FELL: f64 = 1.0;
pub(crate) const LEAST_STEP: f64 = 1.0 / 50_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Outcome {
    Breaking,
    Falling,
    Fell,
    Survived,
}

pub fn damping_ratio(span: f64) -> f64 {
    if span < 20.0 {
        0.005 + 0.00125 * (20.0 - span)
    } else {
        0.005
    }
}

pub fn seat_length(span: f64) -> f64 {
    (200.0 + 0.0017 * span * 1000.0) / 1000.0
}

fn turned(sin: f64, cos: f64) -> f64 {
    if cos > 0.0 && sin.abs() < 0.01 {
        let q = sin * sin;
        sin * (1.0 + q * (1.0 / 6.0 + q * (3.0 / 40.0 + q * (15.0 / 336.0))))
    } else {
        sin.atan2(cos)
    }
}

#[derive(Clone)]
pub struct Collapse {
    site: Site,
    elements: Vec<Option<Element>>,
    ends: Vec<(usize, usize)>,
    weight: Vec<f64>,
    lumped: Vec<f64>,
    pos: Vec<Point>,
    rot: Vec<f64>,
    vel: Vec<Point>,
    spin: Vec<f64>,
    mass: Vec<f64>,
    inertia: Vec<f64>,
    load: Vec<Point>,
    support: Vec<Option<Support>>,
    origin: Vec<Point>,
    start: Vec<Point>,
    seat: f64,
    beta: f64,
    damping_share: Vec<f64>,
    h: f64,
    broken: Vec<Option<f64>>,
    time: f64,
    kicked: bool,
    pending: f64,
    midway: bool,
    calm: f64,
    truck: Option<Truck>,
    rolled: f64,
    peak: f64,
    done: Option<Outcome>,
}

impl Collapse {
    pub fn new(design: &Design, site: &Site, front: Option<f64>, initial: &[usize]) -> Collapse {
        Collapse::damaged(design, site, front, initial, &[])
    }

    pub fn crossing(design: &Design, site: &Site) -> Collapse {
        let mut c = Collapse::new(design, site, Some(0.0), &[]);
        if let Some(t) = &mut c.truck {
            t.drive(site.span);
        }
        c
    }

    pub fn damaged(
        design: &Design,
        site: &Site,
        front: Option<f64>,
        initial: &[usize],
        notches: &[Notch],
    ) -> Collapse {
        let n = design.joints.len();
        let dead = dead_loads(design, site, &[], false);
        let mut loads = dead.clone();
        if let Some(front) = front {
            add_truck(&mut loads.joints, site, front, false);
        }
        let state = static_state(design, site, &loads);
        let mut mass: Vec<f64> = dead.joints.iter().map(|p| -p.y / GRAVITY).collect();
        let mut inertia = vec![0.0; n];
        let mut lumped = vec![0.0; design.members.len()];
        for (i, m) in design.members.iter().enumerate() {
            let l = design.length(i);
            let half = m.stock.mass(l) / 1000.0 / 2.0;
            lumped[i] = half * GRAVITY;
            for j in [m.a, m.b] {
                mass[j] += half;
                inertia[j] += half * l * l / 39.0;
            }
        }
        let mut broken = vec![None; design.members.len()];
        let elements: Vec<Option<Element>> = (0..design.members.len())
            .map(|i| {
                let notch = notches.get(i).cloned().unwrap_or_default();
                let severed = !notch.is_empty()
                    && notch.severs(&design.members[i].stock.section, design.length(i));
                if severed || initial.contains(&i) {
                    broken[i] = Some(0.0);
                    None
                } else {
                    Some(Element::new(i, design, &notch))
                }
            })
            .collect();
        let (pos, rot, beta) = match &state {
            Some(s) => {
                let pos: Vec<Point> = design
                    .joints
                    .iter()
                    .zip(&s.disp)
                    .map(|(p, u)| *p + *u)
                    .collect();
                let swing: f64 = (0..n)
                    .map(|j| {
                        let parked = (dead.joints[j].y - loads.joints[j].y) / GRAVITY;
                        (mass[j] + parked) * s.disp[j].len().powi(2) + inertia[j] * s.rot[j].powi(2)
                    })
                    .sum();
                let omega = (s.work / swing).sqrt();
                let beta = if omega.is_finite() && omega > 0.0 {
                    2.0 * damping_ratio(site.span) / omega
                } else {
                    0.0
                };
                (pos, s.rot.clone(), beta)
            }
            None => (design.joints.clone(), vec![0.0; n], 0.0),
        };
        let support: Vec<Option<Support>> = (0..n)
            .map(|j| site.fixed.get(j).and_then(|f| f.support))
            .collect();
        let truck = front.map(|front| {
            let heights = AXLES.map(|(offset, _)| {
                bearing(site, front + offset).map_or(0.0, |(i, t)| pos[i].lerp(pos[i + 1], t).y)
            });
            Truck::parked(front, heights)
        });
        let mut c = Collapse {
            site: site.clone(),
            weight: dead.members,
            ends: design.members.iter().map(|m| (m.a, m.b)).collect(),
            lumped,
            elements,
            start: pos.clone(),
            pos,
            rot,
            vel: vec![Point::default(); n],
            spin: vec![0.0; n],
            mass,
            inertia,
            load: dead.joints,
            support,
            origin: design.joints.clone(),
            seat: seat_length(site.span),
            beta,
            damping_share: vec![1.0; design.members.len()],
            h: 0.0,
            broken,
            time: 0.0,
            kicked: false,
            pending: 0.0,
            midway: false,
            calm: 0.0,
            truck,
            rolled: 0.0,
            peak: 0.0,
            done: None,
        };
        c.h = c.stable_step();
        if c.h < LEAST_STEP {
            c.h = c.ease_short_members();
        }
        c
    }

    fn stable_step(&self) -> f64 {
        let n = self.pos.len();
        let mut rows = vec![[0.0f64; 3]; n];
        for e in self.elements.iter().flatten() {
            let mut g = [[0.0; 6]; 6];
            for col in 0..6 {
                let mut unit = [0.0; 6];
                unit[col] = 1.0;
                let d = rotate(e.c, -e.s, unit);
                let f: [f64; 6] = std::array::from_fn(|r| (0..6).map(|i| e.k[r][i] * d[i]).sum());
                for (row, v) in rotate(e.c, e.s, f).iter().enumerate() {
                    g[row][col] = *v;
                }
            }
            for (r, row) in g.iter().enumerate() {
                let j = if r < 3 { e.a } else { e.b };
                rows[j][r % 3] += row.iter().map(|v| v.abs()).sum::<f64>();
            }
        }
        let mut top = 0.0f64;
        for j in 0..n {
            if self.mass[j] > 0.0 {
                top = top.max(rows[j][0].max(rows[j][1]) / self.mass[j]);
            }
            if self.inertia[j] > 0.0 {
                top = top.max(rows[j][2] / self.inertia[j]);
            }
        }
        let cap = 1.0 / 240.0;
        if top <= 0.0 {
            return cap;
        }
        let omega = top.sqrt();
        let xi = self.beta * omega / 2.0;
        (0.9 * 2.0 / omega * ((1.0 + xi * xi).sqrt() - xi)).min(cap)
    }

    fn ease_short_members(&mut self) -> f64 {
        let least = LEAST_STEP / 0.9;
        let mut longest = f64::INFINITY;
        for i in 0..self.elements.len() {
            let Some(e) = &self.elements[i] else { continue };
            let half = self.lumped[i] / GRAVITY;
            let room = |spin: f64| {
                let along = (e.k[0][0] + e.k[3][3]) / half;
                let across = (e.k[1][1] + e.k[4][4]) / half + (e.k[2][2] + e.k[5][5]) / spin;
                4.0 / along.max(across)
            };
            let step = |beta: f64, room: f64| (beta * beta + room).sqrt() - beta;
            let spin = half * e.l * e.l / 39.0;
            let mut free = room(spin);
            if step(self.beta, free) < least {
                let raised = half * e.l * e.l / 12.0;
                self.inertia[e.a] += raised - spin;
                self.inertia[e.b] += raised - spin;
                free = room(raised);
                let beta = (free - least * least) / (2.0 * least);
                self.damping_share[i] = (beta / self.beta).clamp(0.0, 1.0);
            }
            longest = longest.min(step(self.beta * self.damping_share[i], free));
        }
        (0.9 * longest).min(1.0 / 240.0)
    }

    #[cfg(test)]
    pub(crate) fn substep_time(&self) -> f64 {
        self.h
    }

    #[cfg(test)]
    pub(crate) fn shorten_substeps(&mut self, by: f64) {
        self.h /= by;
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
        self.done.unwrap_or_else(|| {
            if self.moved() > MOVED {
                Outcome::Falling
            } else {
                Outcome::Breaking
            }
        })
    }

    pub fn finished(&self) -> bool {
        self.done.is_some()
    }

    pub fn front(&self) -> Option<f64> {
        self.truck.as_ref().map(|t| t.front)
    }

    pub fn braking(&self) -> bool {
        self.truck.as_ref().is_some_and(Truck::braking)
    }

    pub fn first_break(&self) -> Option<f64> {
        self.broken.iter().flatten().copied().reduce(f64::min)
    }

    pub fn first_broken(&self) -> Vec<usize> {
        let first = self.first_break();
        (0..self.broken.len())
            .filter(|&i| self.broken[i].is_some() && self.broken[i] == first)
            .collect()
    }

    pub fn peak_ratio(&self) -> f64 {
        self.peak
    }

    fn moved(&self) -> f64 {
        self.pos
            .iter()
            .zip(&self.start)
            .map(|(p, s)| p.dist(*s))
            .fold(0.0, f64::max)
    }

    pub fn step(&mut self, dt: f64) {
        self.step_within(dt, &mut { f64::INFINITY });
    }

    pub(crate) fn step_within(&mut self, dt: f64, work: &mut f64) -> bool {
        if self.finished() {
            return true;
        }
        let dt = dt.clamp(0.0, 1.0 / 20.0);
        if !self.midway {
            self.pending += dt;
            self.midway = true;
        }
        while self.pending >= self.h {
            if *work <= 0.0 {
                return false;
            }
            *work -= self.elements.len() as f64;
            self.pending -= self.h;
            self.substep();
        }
        self.midway = false;
        self.steer();
        let fastest = self
            .vel
            .iter()
            .zip(&self.mass)
            .filter(|(_, m)| **m > 0.0)
            .map(|(v, _)| v.len())
            .fold(0.0, f64::max);
        self.calm = if fastest < SETTLED {
            self.calm + dt
        } else {
            0.0
        };
        if let Some(t) = self.truck.as_ref().filter(|t| t.speed > 0.0) {
            self.calm = 0.0;
            if !t.stopping() {
                self.rolled = self.time;
            }
        }
        if self.calm > 0.5 || self.time - self.rolled >= MAX_TIME {
            self.done = Some(if self.moved() > FELL {
                Outcome::Fell
            } else {
                Outcome::Survived
            });
        }
        true
    }

    fn steer(&mut self) {
        let wrecked = self.first_break().is_some() && self.moved() > MOVED;
        let Some(t) = &mut self.truck else { return };
        if t.clear_of(self.site.span) {
            t.park();
        } else if wrecked && t.speed > 0.0 {
            t.stop();
        }
    }

    fn roll(&mut self, force: &mut [Point], kick: f64) {
        let Some(truck) = &mut self.truck else { return };
        let under: [Option<(usize, f64)>; 3] =
            std::array::from_fn(|k| bearing(&self.site, truck.axle_x(k)));
        let road = under.map(|at| {
            at.map_or(Road::default(), |(i, t)| {
                let (a, b) = (self.pos[i], self.pos[i + 1]);
                Road {
                    height: a.lerp(b, t).y,
                    rate: self.vel[i].lerp(self.vel[i + 1], t).y,
                    slope: (b.y - a.y) / PANEL,
                }
            })
        });
        for (tread, at) in truck.substep(road, kick, self.h).iter().zip(under) {
            let Some((i, t)) = at else { continue };
            let push = Point::new(tread.forward, -tread.down);
            force[i] = force[i] + push.scale(1.0 - t);
            force[i + 1] = force[i + 1] + push.scale(t);
        }
    }

    fn substep(&mut self) {
        let h = self.h;
        let n = self.pos.len();
        let mut force = self.load.clone();
        let mut moment = vec![0.0; n];
        for (i, &(a, b)) in self.ends.iter().enumerate() {
            if self.elements[i].is_none() {
                force[a].y -= self.lumped[i];
                force[b].y -= self.lumped[i];
            }
        }
        for i in 0..self.elements.len() {
            let Some(e) = &self.elements[i] else { continue };
            let (a, b) = (e.a, e.b);
            let chord = self.pos[b] - self.pos[a];
            let ln = chord.len();
            let (cn, sn) = (chord.x / ln, chord.y / ln);
            let r = turned(e.c * sn - e.s * cn, e.c * cn + e.s * sn);
            let d = [0.0, 0.0, self.rot[a] - r, ln - e.l, 0.0, self.rot[b] - r];
            let dv = self.vel[b] - self.vel[a];
            let turn = (-dv.x * sn + dv.y * cn) / ln;
            let rate = [
                0.0,
                0.0,
                self.spin[a] - turn,
                dv.x * cn + dv.y * sn,
                0.0,
                self.spin[b] - turn,
            ];
            let q = self.weight[i];
            let (pa, pt) = (-q * sn, -q * cn);
            let load = e.load(pa, pt);
            let k = &e.k;
            let elastic: [f64; 6] =
                std::array::from_fn(|r| k[r][2] * d[2] + k[r][3] * d[3] + k[r][5] * d[5] - load[r]);
            let ratio = e.ratio(End::of(&elastic), pa, pt, Phi::NOMINAL);
            if ratio > 1.0 {
                self.elements[i] = None;
                self.broken[i] = Some(self.time);
                force[a].y -= self.lumped[i];
                force[b].y -= self.lumped[i];
                continue;
            }
            self.peak = self.peak.max(ratio);
            let beta = self.beta * self.damping_share[i];
            let f: [f64; 6] = std::array::from_fn(|r| {
                elastic[r] + beta * (k[r][2] * rate[2] + k[r][3] * rate[3] + k[r][5] * rate[5])
            });
            let g = rotate(cn, sn, f);
            force[a] = force[a] - Point::new(g[0], g[1]);
            moment[a] -= g[2];
            force[b] = force[b] - Point::new(g[3], g[4]);
            moment[b] -= g[5];
        }
        let kick = if self.kicked { h } else { h / 2.0 };
        self.kicked = true;
        self.roll(&mut force, kick);
        for j in 0..n {
            if self.inertia[j] > 0.0 {
                self.spin[j] += moment[j] * kick / self.inertia[j];
                self.rot[j] += self.spin[j] * h;
            }
            if self.mass[j] <= 0.0 || self.support[j] == Some(Support::Pin) {
                continue;
            }
            self.vel[j] = self.vel[j] + force[j].scale(kick / self.mass[j]);
            self.pos[j] = self.pos[j] + self.vel[j].scale(h);
            self.contact(j);
        }
        self.time += h;
    }

    fn contact(&mut self, j: usize) {
        let o = self.origin[j];
        if self.support[j] == Some(Support::Roller)
            && (self.pos[j].x - o.x).abs() < self.seat
            && self.pos[j].y < o.y
        {
            self.pos[j].y = o.y;
            self.vel[j].y = self.vel[j].y.max(0.0);
        }
        let p = self.pos[j];
        let g = self.site.ground_y(p.x);
        if p.y >= g {
            return;
        }
        self.pos[j].y = g;
        let dx = 0.01;
        let slope = (self.site.ground_y(p.x + dx) - self.site.ground_y(p.x - dx)) / (2.0 * dx);
        let len = (1.0 + slope * slope).sqrt();
        let normal = Point::new(-slope / len, 1.0 / len);
        let tangent = Point::new(1.0 / len, slope / len);
        let v = self.vel[j];
        let vn = v.x * normal.x + v.y * normal.y;
        if vn >= 0.0 {
            return;
        }
        let vt = v.x * tangent.x + v.y * tangent.y;
        let slowed = (vt.abs() - FRICTION * -vn).max(0.0) * vt.signum();
        self.vel[j] = tangent.scale(slowed);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, TRUCK_LENGTH};
    use crate::material::{MaterialId, Section, Shape, Stock};
    use crate::site::{FixedJoint, FixedKind, SiteId};
    use crate::truck::{BRAKING, TRUCK_SPEED};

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

    fn lab(fixed: &[(f64, Option<Support>)]) -> Site {
        let mut site = SiteId::Creek.site();
        site.span = fixed.last().unwrap().0;
        site.x_min = -20.0;
        site.x_max = 20.0;
        site.min_y = -100.0;
        site.ground = vec![Point::new(-200.0, -100.0), Point::new(200.0, -100.0)];
        site.fixed = fixed
            .iter()
            .map(|&(x, support)| FixedJoint {
                at: Point::new(x, 0.0),
                kind: FixedKind::Deck,
                support,
            })
            .collect();
        site
    }

    fn agm(mut a: f64, mut b: f64) -> f64 {
        while (a - b).abs() > 1e-15 {
            (a, b) = ((a + b) / 2.0, (a * b).sqrt());
        }
        a
    }

    fn energy(c: &Collapse) -> f64 {
        let mut e = 0.0;
        for j in 0..c.pos.len() {
            e += 0.5 * c.mass[j] * c.vel[j].len().powi(2) + 0.5 * c.inertia[j] * c.spin[j].powi(2);
            e -= c.load[j].y * c.pos[j].y;
        }
        for (i, el) in c.elements.iter().enumerate() {
            let Some(el) = el else { continue };
            let (a, b) = (c.pos[el.a], c.pos[el.b]);
            e += c.weight[i] * el.l * (a.y + b.y) / 2.0;
            let chord = b - a;
            let ln = chord.len();
            let (cn, sn) = (chord.x / ln, chord.y / ln);
            let r = (el.c * sn - el.s * cn).atan2(el.c * cn + el.s * sn);
            let d = [0.0, 0.0, c.rot[el.a] - r, ln - el.l, 0.0, c.rot[el.b] - r];
            for (r, row) in el.k.iter().enumerate() {
                e += 0.5 * d[r] * row.iter().zip(&d).map(|(k, x)| k * x).sum::<f64>();
            }
        }
        e
    }

    #[test]
    fn the_quick_rotation_of_a_member_is_the_angle_itself() {
        for i in -2000..=2000 {
            let angle = i as f64 * 1e-5;
            let got = turned(angle.sin(), angle.cos());
            assert!((got - angle).abs() < 1e-17 + 3e-16 * angle.abs(), "{angle}");
        }
        for angle in [-3.1, -1.6, -0.5, 0.5, 1.6, 3.1f64] {
            assert!((turned(angle.sin(), angle.cos()) - angle).abs() < 1e-15);
        }
    }

    #[test]
    fn a_loose_deck_joint_falls_freely() {
        let site = SiteId::Valley.site();
        let d = Design::new(&site);
        let mut c = Collapse::new(&d, &site, None, &[]);
        for _ in 0..30 {
            c.step(1.0 / 60.0);
        }
        let t = c.time();
        let want = -GRAVITY * t * t / 2.0;
        let y = c.joints()[1].y;
        assert!((y - want).abs() < 1e-9, "{y} vs {want} at {t} s");
    }

    #[test]
    fn a_stiff_rod_swings_like_a_pendulum_released_level() {
        let site = lab(&[(0.0, Some(Support::Pin)), (PANEL, None)]);
        let mut d = Design::new(&site);
        let rod = Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Bar, 30).unwrap(),
        };
        d.add_member(0, 1, rod).unwrap();
        let mut c = Collapse::new(&d, &site, None, &[]);
        assert_eq!(c.beta, 0.0);
        let e0 = energy(&c);
        let swing = GRAVITY * c.mass[1] * PANEL;
        let mut crossed = None;
        while c.time() < 2.0 {
            let before = c.joints()[1].x;
            c.step(0.002);
            let after = c.joints()[1].x;
            if crossed.is_none() && before > 0.0 && after <= 0.0 {
                crossed = Some(c.time());
            }
            assert!(
                (energy(&c) - e0).abs() < 0.01 * swing,
                "energy drifted at {}",
                c.time()
            );
        }
        let k = std::f64::consts::FRAC_1_SQRT_2;
        let quarter =
            (PANEL / GRAVITY).sqrt() * std::f64::consts::FRAC_PI_2 / agm(1.0, (1.0 - k * k).sqrt());
        let got = crossed.expect("the rod reaches the bottom");
        assert!(
            (got - quarter).abs() < 0.015 * quarter,
            "{got} vs {quarter}"
        );
        assert!(c.broken_at(0).is_none());
    }

    #[test]
    fn a_mass_on_a_simple_beam_bounces_at_its_closed_form_frequency() {
        let site = lab(&[
            (0.0, Some(Support::Pin)),
            (PANEL, None),
            (2.0 * PANEL, Some(Support::Roller)),
        ]);
        let mut d = Design::new(&site);
        let beam = Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 500).unwrap(),
        };
        d.add_member(0, 1, beam).unwrap();
        d.add_member(1, 2, beam).unwrap();
        let mut c = Collapse::new(&d, &site, None, &[]);
        let rest = c.joints()[1].y;
        c.vel[1].y = -0.2;
        let mut ups = Vec::new();
        while c.time() < 0.6 && !c.finished() {
            let before = c.joints()[1].y - rest;
            c.step(0.0005);
            let after = c.joints()[1].y - rest;
            if before < 0.0 && after >= 0.0 {
                ups.push(c.time());
            }
        }
        let l = 2.0 * PANEL;
        let ei = beam.material.props().e * beam.section.inertia();
        let omega = (48.0 * ei / l.powi(3) / c.mass[1]).sqrt();
        let period = 2.0 * std::f64::consts::PI / omega;
        let got = (ups.last().unwrap() - ups[0]) / (ups.len() - 1) as f64;
        assert!(ups.len() >= 5);
        assert!((got - period).abs() < 0.015 * period, "{got} vs {period}");
    }

    fn beam(panels: usize) -> (Site, Design, Stock) {
        let fixed: Vec<(f64, Option<Support>)> = (0..=panels)
            .map(|i| {
                let end = i == 0 || i == panels;
                (i as f64 * PANEL, end.then_some(Support::Pin))
            })
            .collect();
        let site = lab(&fixed);
        let stock = Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 500).unwrap(),
        };
        let mut d = Design::new(&site);
        for i in 0..panels {
            d.add_member(i, i + 1, stock).unwrap();
        }
        (site, d, stock)
    }

    fn weightless(c: &mut Collapse) {
        c.load.fill(Point::default());
        c.weight.fill(0.0);
        c.pos = c.origin.clone();
        c.start = c.origin.clone();
        c.rot.fill(0.0);
        c.beta = 0.0;
    }

    #[test]
    fn a_light_truck_shakes_a_beam_like_the_closed_form_moving_forces() {
        let panels = 8;
        let (site, d, stock) = beam(panels);
        let l = site.span;
        let ei = stock.material.props().e * stock.section.inertia();
        let light = 1e-4;
        for speed in [TRUCK_SPEED, 2.0 * TRUCK_SPEED, 40.0] {
            let mut c = Collapse::crossing(&d, &site);
            weightless(&mut c);
            let truck = c.truck.as_mut().unwrap();
            truck.shrink(light);
            truck.cruise(speed);
            let per_m = c.mass[panels / 2] / PANEL;
            let one = |force: f64, t: f64| -> f64 {
                (1..=9)
                    .step_by(2)
                    .map(|n| {
                        let k = n as f64 * std::f64::consts::PI / l;
                        let own = k * k * (ei / per_m).sqrt();
                        let drive = k * speed;
                        let shape = (k * l / 2.0).sin();
                        2.0 * force / (per_m * l) * shape / (own * own - drive * drive)
                            * ((drive * t).sin() - drive / own * (own * t).sin())
                    })
                    .sum()
            };
            let (mut got, mut want, mut worst) = (0.0f64, 0.0f64, 0.0f64);
            while c.front().unwrap() < l - 0.1 {
                c.step(0.002);
                let sag = -c.joints()[panels / 2].y;
                let closed: f64 = AXLES
                    .iter()
                    .map(|&(x, w)| one(w * light, (c.time() + x / speed).max(0.0)))
                    .sum();
                got = got.max(sag);
                want = want.max(closed);
                worst = worst.max((sag - closed).abs());
            }
            assert!(
                (got - want).abs() < 0.03 * want && worst < 0.03 * want,
                "{speed} m/s: peak {got:e} vs {want:e}, worst gap {worst:e}"
            );
        }
    }

    #[test]
    fn a_bouncing_bridge_and_its_parked_truck_trade_energy_without_losing_any() {
        let (site, d, _) = beam(4);
        let front = 2.0 * PANEL + 4.3;
        let mut c = Collapse::new(&d, &site, Some(front), &[]);
        c.beta = 0.0;
        c.weight.fill(0.0);
        c.h /= 20.0;
        c.truck.as_mut().unwrap().undamp();
        for v in &mut c.vel[1..4] {
            v.y = -0.1;
        }
        let kick: f64 = 0.5 * c.mass[1..4].iter().sum::<f64>() * 0.1 * 0.1;
        let total = |c: &Collapse| {
            let t = c.truck.as_ref().unwrap();
            let deck = std::array::from_fn(|k| {
                let (i, s) = bearing(&site, t.axle_x(k)).unwrap();
                c.pos[i].lerp(c.pos[i + 1], s).y
            });
            energy(c) + t.energy(deck)
        };
        let e0 = total(&c);
        let (mut worst, mut truck) = (0.0f64, 0.0f64);
        let still = c.truck.as_ref().unwrap().energy([0.0; 3]);
        while c.time() < 2.0 && !c.finished() {
            c.step(0.002);
            worst = worst.max((total(&c) - e0).abs());
            truck = truck.max(c.truck.as_ref().unwrap().energy([0.0; 3]) - still);
        }
        assert!(worst < 0.03 * kick, "{worst:e} of {kick:e} went missing");
        assert!(truck > 0.05 * kick, "the truck never moved: {truck:e}");
    }

    #[test]
    fn a_braking_truck_drags_the_deck_along_as_far_as_the_steel_stretches() {
        let (mut site, d, stock) = beam(8);
        site.fixed[8].support = Some(Support::Roller);
        let mut c = Collapse::crossing(&d, &site);
        weightless(&mut c);
        c.beta = 1e-3;
        let light = 1e-5;
        let truck = c.truck.as_mut().unwrap();
        truck.shrink(light);
        truck.cruise(TRUCK_SPEED);
        truck.front = 12.0;
        truck.stop();
        let ea = stock.material.props().e * stock.section.area();
        let (mut moved, mut stretch) = (0.0, 0.0);
        while c.truck.as_ref().unwrap().speed > 0.5 {
            c.step(0.001);
            let t = c.truck.as_ref().unwrap();
            moved += c.pos[8].x - c.origin[8].x;
            stretch += (0..3)
                .map(|k| BRAKING * AXLES[k].1 * light * t.axle_x(k) / ea)
                .sum::<f64>();
        }
        assert!(
            moved > 0.0 && (moved / stretch - 1.0).abs() < 0.05,
            "{}",
            moved / stretch
        );
    }

    #[test]
    fn a_crawling_truck_bends_the_bridge_as_the_static_solution_does() {
        let site = SiteId::Creek.site();
        let d = crate::reference::reference(SiteId::Creek);
        let mid = site.deck_count() / 2;
        let mut c = Collapse::crossing(&d, &site);
        c.truck.as_mut().unwrap().cruise(0.5);
        let mut next = 2.0;
        while next < site.span + TRUCK_LENGTH {
            while c.front().unwrap() < next {
                c.step(1.0 / 60.0);
            }
            let front = c.front().unwrap();
            let mut loads = dead_loads(&d, &site, &[], false);
            add_truck(&mut loads.joints, &site, front, false);
            let want = static_state(&d, &site, &loads).unwrap().disp[mid].y;
            let got = c.joints()[mid].y;
            assert!(
                (got - want).abs() < 0.02 * want.abs(),
                "{front} m: {got} vs {want}"
            );
            next += 2.0;
        }
        assert!(c.first_break().is_none());
    }

    #[test]
    fn a_real_crossing_stays_under_the_impact_the_code_allows_for() {
        for id in SiteId::ALL {
            let site = id.site();
            let d = crate::reference::reference(id);
            let mut parked = 0.0f64;
            for k in 0..=((site.span + TRUCK_LENGTH) * 2.0) as usize {
                let mut c = Collapse::new(&d, &site, Some(k as f64 * 0.5), &[]);
                c.step(c.h);
                parked = parked.max(c.peak_ratio());
            }
            let mut c = Collapse::crossing(&d, &site);
            while !c.finished() {
                c.step(1.0 / 60.0);
            }
            assert!(c.first_break().is_none(), "{id:?}");
            assert_eq!(c.outcome(), Outcome::Survived);
            let grown = c.peak_ratio() / parked;
            assert!(
                (1.0..crate::analysis::IMPACT).contains(&grown),
                "{id:?}: {grown}"
            );
        }
    }

    fn resized(d: &Design, shape: Shape, mm: u16) -> Design {
        let mut d = d.clone();
        for m in &mut d.members {
            m.stock.section = Section::new(shape, mm).unwrap();
        }
        d
    }

    #[test]
    fn ordinary_designs_of_any_section_never_meet_the_rule_for_short_thick_members() {
        let mut designs = Vec::new();
        for id in SiteId::ALL {
            let reference = crate::reference::reference(id);
            let level = crate::demolition::Level::of(id).design();
            designs.extend([reference, level]);
        }
        designs.push(crate::reference::at_the_limit());
        for d in designs {
            let mut sizes = vec![d.clone()];
            for shape in Shape::ALL {
                sizes.extend([30, 120, 500].map(|mm| resized(&d, shape, mm)));
            }
            for d in sizes {
                let c = Collapse::crossing(&d, &d.site.site());
                assert!(c.h > LEAST_STEP, "{:?}: {:e} s", d.site, c.h);
                assert!(c.damping_share.iter().all(|&s| s == 1.0));
            }
        }
    }

    /// Each top joint of the reference truss becomes two, a short thick member
    /// apart: the chord pulls on one and the diagonals on the other.
    fn carried_by_stubs(bigger: usize) -> Design {
        let site = SiteId::Creek.site();
        let reference = crate::reference::reference(SiteId::Creek);
        let fixed = reference.fixed_count();
        let stub = Stock {
            material: MaterialId::Hsla,
            section: Section::new(Shape::Tube, 500).unwrap(),
        };
        let mut d = Design::new(&site);
        let split: Vec<[usize; 2]> = reference.joints[fixed..]
            .iter()
            .map(|&p| [0.5, 0.0].map(|down| d.add_joint(&site, p - Point::new(0.0, down)).unwrap()))
            .collect();
        for m in &reference.members {
            let end = usize::from(m.a >= fixed && m.b >= fixed);
            let at = |j: usize| if j < fixed { j } else { split[j - fixed][end] };
            let mut stock = m.stock;
            stock.section = stock.section.step(bigger as i32);
            d.add_member(at(m.a), at(m.b), stock).unwrap();
        }
        for [low, high] in split {
            d.add_member(low, high, stub).unwrap();
        }
        d
    }

    #[test]
    fn a_short_thick_member_breaks_or_holds_the_bridge_as_it_did_in_tiny_steps() {
        let site = SiteId::Creek.site();
        let run = |bigger: usize, frames: usize| {
            let mut c = Collapse::crossing(&carried_by_stubs(bigger), &site);
            assert!(c.h > 0.99 * LEAST_STEP, "{:e} s", c.h);
            for _ in 0..frames {
                c.step(1.0 / 60.0);
            }
            c
        };
        let weak = run(3, 81);
        assert_eq!(weak.first_broken(), [18]);
        let broke = weak.first_break().unwrap();
        assert!((broke - 1.3338).abs() < 0.001, "{broke} s");
        let strong = run(5, 60);
        assert!(strong.first_break().is_none());
        let peak = strong.peak_ratio();
        assert!((peak - 0.588797).abs() < 1e-4, "{peak}");
    }

    #[test]
    fn a_shaken_bridge_of_short_thick_members_only_loses_energy() {
        let site = SiteId::Creek.site();
        let d = carried_by_stubs(5);
        let mut c = Collapse::new(&d, &site, None, &[]);
        c.weight.fill(0.0);
        c.load.fill(Point::default());
        c.pos = c.origin.clone();
        c.rot.fill(0.0);
        for (j, v) in c.vel.iter_mut().enumerate() {
            *v = Point::new([0.05, -0.05][j % 2], [0.1, -0.1, 0.05][j % 3]);
        }
        let mut last = energy(&c);
        let start = last;
        for _ in 0..30 {
            c.step(1.0 / 60.0);
            let now = energy(&c);
            assert!(now < last, "{now:e} after {last:e} at {} s", c.time());
            last = now;
        }
        assert!(last < 0.5 * start && c.first_break().is_none());
    }

    #[test]
    fn an_intact_bridge_stays_at_its_static_equilibrium() {
        let site = SiteId::Valley.site();
        let d = crate::reference::reference(SiteId::Valley);
        let mut c = Collapse::new(&d, &site, Some(20.0), &[]);
        run(&mut c);
        assert_eq!(c.outcome(), Outcome::Survived);
        assert!(c.broken.iter().all(Option::is_none));
        assert!(c.moved() < 1e-3, "moved {}", c.moved());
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
        for (p, q) in c.joints().iter().zip(&d.joints) {
            assert!(p.dist(*q) < 0.05, "{p:?} vs {q:?}");
        }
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

    #[test]
    fn support_constants_follow_their_sources() {
        assert!((damping_ratio(10.0) - 0.0175).abs() < 1e-12);
        assert_eq!(damping_ratio(32.0), 0.005);
        assert!((seat_length(24.0) - 0.2408).abs() < 1e-12);
    }
}
