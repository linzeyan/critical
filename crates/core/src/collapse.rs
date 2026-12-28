use crate::analysis::{
    AXLES, Element, End, TRUCK_LENGTH, add_truck, bearing, dead_loads, rotate, static_state,
};
use crate::design::Design;
use crate::geom::Point;
use crate::material::{GRAVITY, Phi};
use crate::notch::Notch;
use crate::site::{PANEL, Site, Support};

pub const MAX_TIME: f64 = 6.0;
pub const FRICTION: f64 = 0.45;
pub const TRUCK_SPEED: f64 = 30.0 / 3.6;
const SETTLED: f64 = 0.05;
const MOVED: f64 = 0.3;
const FELL: f64 = 1.0;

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

fn chain(diag: &[f64], off: &[f64], rhs: &[f64], held: &[bool]) -> Vec<f64> {
    let n = diag.len();
    let (mut c, mut v) = (vec![0.0; n], vec![0.0; n]);
    for j in 0..n {
        if held[j] {
            continue;
        }
        let (mut d, mut r) = (diag[j], rhs[j]);
        if j > 0 && !held[j - 1] {
            d -= off[j - 1] * c[j - 1];
            r -= off[j - 1] * v[j - 1];
        }
        if j + 1 < n && !held[j + 1] {
            c[j] = off[j] / d;
        }
        v[j] = r / d;
    }
    for j in (0..n.saturating_sub(1)).rev() {
        v[j] -= c[j] * v[j + 1];
    }
    v
}

#[derive(Clone)]
struct Axle {
    offset: f64,
    mass: f64,
    y: f64,
    vel: f64,
    lifted: bool,
}

#[derive(Clone)]
struct Truck {
    front: f64,
    speed: f64,
    axles: Vec<Axle>,
}

struct Wheel {
    axle: usize,
    joint: usize,
    share: [f64; 2],
    drift: f64,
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
    h: f64,
    broken: Vec<Option<f64>>,
    time: f64,
    kicked: bool,
    pending: f64,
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
            t.speed = TRUCK_SPEED;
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
        let truck = front.map(|front| Truck {
            front,
            speed: 0.0,
            axles: AXLES
                .iter()
                .map(|&(offset, weight)| Axle {
                    offset,
                    mass: weight / GRAVITY,
                    y: bearing(site, front + offset)
                        .map_or(0.0, |(i, t)| pos[i].lerp(pos[i + 1], t).y),
                    vel: 0.0,
                    lifted: false,
                })
                .collect(),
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
            h: 0.0,
            broken,
            time: 0.0,
            kicked: false,
            pending: 0.0,
            calm: 0.0,
            truck,
            rolled: 0.0,
            peak: 0.0,
            done: None,
        };
        c.h = c.stable_step();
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
        if self.finished() {
            return;
        }
        let dt = dt.clamp(0.0, 1.0 / 20.0);
        self.pending += dt;
        while self.pending >= self.h {
            self.pending -= self.h;
            self.substep();
        }
        self.brake();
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
        let rolling = self.truck.as_ref().is_some_and(|t| t.speed > 0.0);
        if rolling {
            self.rolled = self.time;
            self.calm = 0.0;
        }
        if self.calm > 0.5 || self.time - self.rolled >= MAX_TIME {
            self.done = Some(if self.moved() > FELL {
                Outcome::Fell
            } else {
                Outcome::Survived
            });
        }
    }

    fn brake(&mut self) {
        let end = self.site.span + TRUCK_LENGTH;
        let wrecked = self.first_break().is_some() && self.moved() > MOVED;
        let Some(t) = &mut self.truck else { return };
        if t.speed == 0.0 || !(wrecked || t.front >= end) {
            return;
        }
        for a in &mut t.axles {
            if let Some((i, _)) = bearing(&self.site, t.front + a.offset)
                && !a.lifted
            {
                a.vel -= t.speed * (self.pos[i + 1].y - self.pos[i].y) / PANEL;
            }
        }
        t.speed = 0.0;
    }

    fn held(&self, j: usize) -> bool {
        let (p, o) = (self.pos[j], self.origin[j]);
        match self.support[j] {
            Some(Support::Pin) => true,
            Some(Support::Roller) if (p.x - o.x).abs() < self.seat && p.y <= o.y => true,
            _ => p.y <= self.site.ground_y(p.x),
        }
    }

    fn roll(&mut self, force: &mut [Point], kick: f64) {
        let Some(mut truck) = self.truck.take() else {
            return;
        };
        truck.front += truck.speed * self.h;
        let mut wheels: Vec<Wheel> = Vec::with_capacity(truck.axles.len());
        for (axle, a) in truck.axles.iter().enumerate() {
            let Some((joint, t)) = bearing(&self.site, truck.front + a.offset) else {
                continue;
            };
            if a.lifted {
                continue;
            }
            let share = [1.0 - t, t];
            let deck = share[0] * self.pos[joint].y + share[1] * self.pos[joint + 1].y;
            wheels.push(Wheel {
                axle,
                joint,
                share,
                drift: (deck - a.y) / self.h,
            });
        }
        let mut push = vec![0.0; truck.axles.len()];
        if !wheels.is_empty() {
            let n = self.site.deck_count();
            let mut held: Vec<bool> = (0..n).map(|j| self.held(j)).collect();
            for _ in 0..n {
                let mut diag: Vec<f64> = self.mass[..n].to_vec();
                let mut off = vec![0.0; n];
                let mut rhs: Vec<f64> = (0..n)
                    .map(|j| self.mass[j] * self.vel[j].y + kick * force[j].y)
                    .collect();
                for w in &wheels {
                    let a = &truck.axles[w.axle];
                    let ([s, t], i) = (w.share, w.joint);
                    diag[i] += a.mass * s * s;
                    diag[i + 1] += a.mass * t * t;
                    off[i] += a.mass * s * t;
                    let carried = a.mass * (a.vel - w.drift - GRAVITY * kick);
                    rhs[i] += s * carried;
                    rhs[i + 1] += t * carried;
                }
                let v = chain(&diag, &off, &rhs, &held);
                let mut settled = true;
                for j in 0..n {
                    if held[j] && self.support[j] != Some(Support::Pin) {
                        let before = if j > 0 { off[j - 1] * v[j - 1] } else { 0.0 };
                        let after = if j + 1 < n { off[j] * v[j + 1] } else { 0.0 };
                        if before + after < rhs[j] {
                            held[j] = false;
                            settled = false;
                        }
                    }
                }
                push.fill(0.0);
                wheels.retain(|w| {
                    let a = &truck.axles[w.axle];
                    let deck = w.share[0] * v[w.joint] + w.share[1] * v[w.joint + 1];
                    let p = a.mass * (deck + w.drift - a.vel + GRAVITY * kick);
                    push[w.axle] = p.max(0.0);
                    settled &= p >= 0.0;
                    p >= 0.0
                });
                if settled {
                    break;
                }
            }
            for w in &wheels {
                for (j, share) in [w.joint, w.joint + 1].into_iter().zip(w.share) {
                    force[j].y -= share * push[w.axle] / kick;
                }
            }
        }
        for (k, a) in truck.axles.iter_mut().enumerate() {
            if bearing(&self.site, truck.front + a.offset).is_some() {
                a.lifted = !wheels.iter().any(|w| w.axle == k);
                a.vel += push[k] / a.mass - GRAVITY * kick;
            }
        }
        self.truck = Some(truck);
    }

    fn follow(&mut self) {
        let Some(truck) = &mut self.truck else { return };
        for a in &mut truck.axles {
            let Some((i, t)) = bearing(&self.site, truck.front + a.offset) else {
                continue;
            };
            let deck = self.pos[i].lerp(self.pos[i + 1], t).y;
            if a.lifted {
                a.y += a.vel * self.h;
            }
            if !a.lifted || a.y <= deck {
                a.y = deck;
                a.lifted = false;
            }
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
            let r = (e.c * sn - e.s * cn).atan2(e.c * cn + e.s * sn);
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
            let beta = self.beta;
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
        self.follow();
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
    use crate::analysis::Analysis;
    use crate::material::{MaterialId, Section, Shape, Stock};
    use crate::site::{FixedJoint, FixedKind, SiteId};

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

    fn axle(mass: f64) -> Axle {
        Axle {
            offset: 0.0,
            mass,
            y: 0.0,
            vel: 0.0,
            lifted: false,
        }
    }

    #[test]
    fn a_light_axle_shakes_a_beam_like_the_closed_form_moving_force() {
        let panels = 8;
        let (site, d, stock) = beam(panels);
        let l = site.span;
        let ei = stock.material.props().e * stock.section.inertia();
        for speed in [TRUCK_SPEED, 2.0 * TRUCK_SPEED, 40.0] {
            let mut c = Collapse::crossing(&d, &site);
            weightless(&mut c);
            let truck = c.truck.as_mut().unwrap();
            truck.speed = speed;
            truck.axles = vec![axle(1e-3)];
            let per_m = c.mass[panels / 2] / PANEL;
            let force = 1e-3 * GRAVITY;
            let exact = |t: f64| -> f64 {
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
                let closed = exact(c.time());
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
    fn a_heavy_axle_on_a_sprung_joint_follows_the_equation_of_motion_with_its_own_inertia() {
        let (site, d, stock) = beam(2);
        let heavy = 7.0;
        let mut c = Collapse::crossing(&d, &site);
        weightless(&mut c);
        let truck = c.truck.as_mut().unwrap();
        truck.speed = 20.0;
        truck.axles = vec![axle(heavy)];
        let l = site.span;
        let k = 48.0 * stock.material.props().e * stock.section.inertia() / l.powi(3);
        let own = c.mass[1];
        let rate = 20.0 / PANEL;
        let pull = |w: f64, turn: f64, y: f64, v: f64| {
            (-heavy * GRAVITY * w - 2.0 * heavy * w * turn * v - k * y) / (own + heavy * w * w)
        };
        let (mut y, mut v, mut t) = (0.0f64, 0.0f64, 0.0f64);
        let h = 1e-5;
        let parked = heavy * GRAVITY / k;
        let mut low = (0.0f64, 0.0f64);
        while c.front().unwrap() < l - 0.05 {
            c.step(0.001);
            while t < c.time() {
                let x = 20.0 * t;
                let (w, turn) = if x < PANEL {
                    (x / PANEL, rate)
                } else {
                    (2.0 - x / PANEL, -rate)
                };
                v += pull(w, turn, y, v) * h;
                y += v * h;
                if x < PANEL && x + 20.0 * h >= PANEL {
                    v += 2.0 * heavy * rate * y / (own + heavy);
                }
                t += h;
            }
            let got = c.joints()[1].y;
            low = (low.0.min(got), low.1.min(y));
            assert!((got - y).abs() < 0.01 * parked, "at {t:.3} s: {got} vs {y}");
        }
        assert!((low.0 / low.1 - 1.0).abs() < 0.01, "{low:?}");
    }

    #[test]
    fn a_parked_truck_adds_its_mass_to_the_bounce() {
        let (site, d, stock) = beam(2);
        let mut c = Collapse::new(&d, &site, Some(PANEL), &[]);
        c.truck.as_mut().unwrap().axles.truncate(1);
        c.truck.as_mut().unwrap().axles[0].mass = 7.0;
        weightless(&mut c);
        let l = site.span;
        let k = 48.0 * stock.material.props().e * stock.section.inertia() / l.powi(3);
        let rest = -7.0 * GRAVITY / k;
        c.pos[1].y = rest;
        c.start[1].y = rest;
        c.rot = vec![rest * 3.0 / l, 0.0, -rest * 3.0 / l];
        c.truck.as_mut().unwrap().axles[0].y = rest;
        c.truck.as_mut().unwrap().axles[0].vel = -0.05;
        c.vel[1].y = -0.05;
        let mut ups = Vec::new();
        while c.time() < 0.5 && !c.finished() {
            let before = c.joints()[1].y - rest;
            c.step(0.0005);
            let after = c.joints()[1].y - rest;
            if before < 0.0 && after >= 0.0 {
                ups.push(c.time());
            }
        }
        let period = 2.0 * std::f64::consts::PI / (k / (c.mass[1] + 7.0)).sqrt();
        let got = (ups.last().unwrap() - ups[0]) / (ups.len() - 1) as f64;
        assert!((got - period).abs() < 0.015 * period, "{got} vs {period}");
    }

    #[test]
    fn a_crawling_truck_bends_the_bridge_as_the_static_solution_does() {
        let site = SiteId::Creek.site();
        let d = crate::reference::reference(SiteId::Creek);
        let mid = site.deck_count() / 2;
        let mut c = Collapse::crossing(&d, &site);
        c.truck.as_mut().unwrap().speed = 0.5;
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
