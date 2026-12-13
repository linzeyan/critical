use crate::design::Design;
use crate::geom::Point;
use crate::lu::Lu;
use crate::site::{PANEL, Site, Support};

pub const DECK_DEAD: f64 = 17.4;
pub const WEARING: f64 = 3.3;
pub const FACTOR_DC: f64 = 1.25;
pub const FACTOR_DW: f64 = 1.5;
pub const FACTOR_LL: f64 = 1.75;
pub const IMPACT: f64 = 1.33;
pub const AXLES: [(f64, f64); 3] = [(0.0, 17.5), (-4.3, 72.5), (-8.6, 72.5)];
pub const TRUCK_LENGTH: f64 = 8.6;
pub const STEP: f64 = 0.1;

#[derive(Clone, Debug, PartialEq)]
pub enum Stability {
    Stable,
    Unstable { mode: Vec<Point>, loose: Vec<usize> },
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MemberResult {
    pub length: f64,
    pub tension_capacity: f64,
    pub compression_capacity: f64,
    pub max_tension: f64,
    pub max_compression: f64,
    pub ratio: f64,
    pub critical_position: usize,
}

#[derive(Clone, Debug)]
pub struct Analysis {
    pub stability: Stability,
    pub positions: Vec<f64>,
    pub members: Vec<MemberResult>,
    pub first_failure: Option<usize>,
    pub worst_member: Option<usize>,
    pub max_ratio: f64,
    forces: Vec<f64>,
    disp: Vec<Point>,
    joints: usize,
}

struct Element {
    index: usize,
    a: usize,
    b: usize,
    ex: f64,
    ey: f64,
    k: f64,
}

struct Model {
    dof: Vec<[Option<usize>; 2]>,
    n: usize,
    elements: Vec<Element>,
}

impl Model {
    fn build(design: &Design, site: &Site, removed: &[bool]) -> Model {
        let alive = |i: usize| !removed.get(i).copied().unwrap_or(false);
        let mut degree = vec![0usize; design.joints.len()];
        for (i, m) in design.members.iter().enumerate() {
            if alive(i) {
                degree[m.a] += 1;
                degree[m.b] += 1;
            }
        }
        let deck = site.deck_count();
        let mut dof = vec![[None, None]; design.joints.len()];
        let mut n = 0;
        for (j, slot) in dof.iter_mut().enumerate() {
            let support = site.fixed.get(j).and_then(|f| f.support);
            let included = degree[j] > 0 || j < deck;
            if !included {
                continue;
            }
            let (fix_x, fix_y) = match support {
                Some(Support::Pin) => (true, true),
                Some(Support::Roller) => (false, true),
                None => (false, false),
            };
            if !fix_x {
                slot[0] = Some(n);
                n += 1;
            }
            if !fix_y {
                slot[1] = Some(n);
                n += 1;
            }
        }
        let elements = design
            .members
            .iter()
            .enumerate()
            .filter(|(i, _)| alive(*i))
            .map(|(index, m)| {
                let (pa, pb) = (design.joints[m.a], design.joints[m.b]);
                let l = pa.dist(pb);
                Element {
                    index,
                    a: m.a,
                    b: m.b,
                    ex: (pb.x - pa.x) / l,
                    ey: (pb.y - pa.y) / l,
                    k: m.stock.stiffness() / l,
                }
            })
            .collect();
        Model { dof, n, elements }
    }

    fn stiffness(&self) -> Vec<f64> {
        let n = self.n;
        let mut k = vec![0.0; n * n];
        for e in &self.elements {
            let g = [e.ex, e.ey, -e.ex, -e.ey];
            let ids = [
                self.dof[e.b][0],
                self.dof[e.b][1],
                self.dof[e.a][0],
                self.dof[e.a][1],
            ];
            for (r, ir) in ids.iter().enumerate() {
                let Some(ir) = ir else { continue };
                for (c, ic) in ids.iter().enumerate() {
                    let Some(ic) = ic else { continue };
                    k[ir * n + ic] += e.k * g[r] * g[c];
                }
            }
        }
        k
    }

    fn load_vector(&self, loads: &[Point]) -> Vec<f64> {
        let mut f = vec![0.0; self.n];
        for (j, p) in loads.iter().enumerate() {
            if let Some(i) = self.dof[j][0] {
                f[i] += p.x;
            }
            if let Some(i) = self.dof[j][1] {
                f[i] += p.y;
            }
        }
        f
    }

    fn displacement(&self, u: &[f64], joint: usize) -> Point {
        let d = self.dof[joint];
        Point::new(d[0].map_or(0.0, |i| u[i]), d[1].map_or(0.0, |i| u[i]))
    }

    fn axial(&self, u: &[f64], e: &Element) -> f64 {
        let da = self.displacement(u, e.a);
        let db = self.displacement(u, e.b);
        e.k * ((db.x - da.x) * e.ex + (db.y - da.y) * e.ey)
    }

    fn mechanism(&self, null: &[f64], joints: usize) -> Stability {
        let mut mode: Vec<Point> = (0..joints).map(|j| self.displacement(null, j)).collect();
        let peak = mode.iter().map(|p| p.len()).fold(0.0, f64::max).max(1e-12);
        for p in &mut mode {
            *p = p.scale(1.0 / peak);
        }
        let loose = mode
            .iter()
            .enumerate()
            .filter(|(_, p)| p.len() > 0.05)
            .map(|(j, _)| j)
            .collect();
        Stability::Unstable { mode, loose }
    }
}

pub fn dead_loads(design: &Design, site: &Site, removed: &[bool], factored: bool) -> Vec<Point> {
    let (dc, dw) = if factored {
        (FACTOR_DC, FACTOR_DW)
    } else {
        (1.0, 1.0)
    };
    let mut loads = vec![Point::default(); design.joints.len()];
    for (i, m) in design.members.iter().enumerate() {
        if removed.get(i).copied().unwrap_or(false) {
            continue;
        }
        let w = m.stock.weight(design.length(i)) * dc / 2.0;
        loads[m.a].y -= w;
        loads[m.b].y -= w;
    }
    let deck = site.deck_count();
    let per_m = DECK_DEAD * dc + WEARING * dw;
    for (j, load) in loads.iter_mut().enumerate().take(deck) {
        let tributary = if j == 0 || j == deck - 1 {
            PANEL / 2.0
        } else {
            PANEL
        };
        load.y -= per_m * tributary;
    }
    loads
}

pub fn add_truck(loads: &mut [Point], site: &Site, front: f64, factored: bool) {
    let factor = if factored { FACTOR_LL * IMPACT } else { 1.0 };
    let panels = site.deck_count() - 1;
    for (offset, p) in AXLES {
        let x = front + offset;
        if x < -1e-9 || x > site.span + 1e-9 {
            continue;
        }
        let i = ((x / PANEL).floor() as usize).min(panels - 1);
        let t = ((x - i as f64 * PANEL) / PANEL).clamp(0.0, 1.0);
        loads[i].y -= p * factor * (1.0 - t);
        loads[i + 1].y -= p * factor * t;
    }
}

pub fn truck_positions(site: &Site) -> Vec<f64> {
    let steps = ((site.span + TRUCK_LENGTH) / STEP).round() as usize;
    (0..=steps).map(|k| k as f64 * STEP).collect()
}

impl Analysis {
    pub fn run(design: &Design, site: &Site) -> Analysis {
        let model = Model::build(design, site, &[]);
        let joints = design.joints.len();
        let mut members: Vec<MemberResult> = design
            .members
            .iter()
            .enumerate()
            .map(|(i, m)| {
                let length = design.length(i);
                MemberResult {
                    length,
                    tension_capacity: m.stock.tension_capacity(),
                    compression_capacity: m.stock.compression_capacity(length),
                    ..Default::default()
                }
            })
            .collect();

        let lu = match Lu::factor(model.stiffness(), model.n) {
            Ok(lu) => lu,
            Err(s) => {
                return Analysis {
                    stability: model.mechanism(&s.null, joints),
                    positions: Vec::new(),
                    members,
                    first_failure: None,
                    worst_member: None,
                    max_ratio: f64::INFINITY,
                    forces: Vec::new(),
                    disp: Vec::new(),
                    joints,
                };
            }
        };

        let positions = truck_positions(site);
        let m = design.members.len();
        let deck = site.deck_count();
        let respond = |loads: &[Point]| {
            let u = lu.solve(&model.load_vector(loads));
            let mut n = vec![0.0; m];
            for e in &model.elements {
                n[e.index] = model.axial(&u, e);
            }
            let d: Vec<Point> = (0..joints).map(|j| model.displacement(&u, j)).collect();
            (n, d)
        };
        let dead = respond(&dead_loads(design, site, &[], true));
        let unit: Vec<(Vec<f64>, Vec<Point>)> = (0..deck)
            .map(|k| {
                let mut loads = vec![Point::default(); joints];
                loads[k].y = 1.0;
                respond(&loads)
            })
            .collect();
        let mut forces = Vec::with_capacity(positions.len() * m);
        let mut disp = Vec::with_capacity(positions.len() * joints);
        let mut truck = vec![Point::default(); deck];
        let mut first_failure = None;
        for (pi, &front) in positions.iter().enumerate() {
            truck.fill(Point::default());
            add_truck(&mut truck, site, front, true);
            let mut n = dead.0.clone();
            let mut d = dead.1.clone();
            for (k, w) in truck.iter().enumerate().filter(|(_, w)| w.y != 0.0) {
                for (a, b) in n.iter_mut().zip(&unit[k].0) {
                    *a += w.y * b;
                }
                for (a, b) in d.iter_mut().zip(&unit[k].1) {
                    *a = *a + b.scale(w.y);
                }
            }
            forces.extend_from_slice(&n);
            disp.extend_from_slice(&d);
            let mut failed = false;
            for e in &model.elements {
                let n = n[e.index];
                let r = &mut members[e.index];
                let ratio = if n >= 0.0 {
                    r.max_tension = r.max_tension.max(n);
                    n / r.tension_capacity
                } else {
                    r.max_compression = r.max_compression.max(-n);
                    -n / r.compression_capacity
                };
                if ratio > r.ratio {
                    r.ratio = ratio;
                    r.critical_position = pi;
                }
                failed |= ratio > 1.0;
            }
            if failed && first_failure.is_none() {
                first_failure = Some(pi);
            }
        }
        let (worst_member, max_ratio) = members
            .iter()
            .enumerate()
            .map(|(i, r)| (Some(i), r.ratio))
            .fold((None, 0.0), |acc, x| if x.1 > acc.1 { x } else { acc });

        Analysis {
            stability: Stability::Stable,
            positions,
            members,
            first_failure,
            worst_member,
            max_ratio,
            forces,
            disp,
            joints,
        }
    }

    pub fn peak_displacement(&self) -> f64 {
        self.disp.iter().map(|p| p.len()).fold(0.0, f64::max)
    }

    pub fn max_abs_force(&self) -> f64 {
        self.forces.iter().map(|f| f.abs()).fold(0.0, f64::max)
    }

    pub fn is_stable(&self) -> bool {
        self.stability == Stability::Stable
    }

    pub fn passed(&self) -> bool {
        self.is_stable() && self.first_failure.is_none()
    }

    fn bracket(&self, front: f64) -> (usize, usize, f64) {
        let last = self.positions.len() - 1;
        let t = (front / STEP).clamp(0.0, last as f64);
        let i = (t.floor() as usize).min(last);
        let j = (i + 1).min(last);
        (i, j, t - i as f64)
    }

    pub fn force_at(&self, member: usize, front: f64) -> f64 {
        if self.positions.is_empty() {
            return 0.0;
        }
        let m = self.members.len();
        let (i, j, t) = self.bracket(front);
        let a = self.forces[i * m + member];
        let b = self.forces[j * m + member];
        a + (b - a) * t
    }

    pub fn force(&self, member: usize, position: usize) -> f64 {
        self.forces
            .get(position * self.members.len() + member)
            .copied()
            .unwrap_or(0.0)
    }

    pub fn displacement_at(&self, joint: usize, front: f64) -> Point {
        if self.positions.is_empty() {
            return Point::default();
        }
        let (i, j, t) = self.bracket(front);
        let a = self.disp[i * self.joints + joint];
        let b = self.disp[j * self.joints + joint];
        a.lerp(b, t)
    }

    pub fn ratio_of(&self, member: usize, force: f64) -> f64 {
        let r = &self.members[member];
        if force >= 0.0 {
            force / r.tension_capacity
        } else {
            -force / r.compression_capacity
        }
    }

    pub fn failing_at(&self, position: usize) -> Vec<usize> {
        (0..self.members.len())
            .filter(|&i| self.ratio_of(i, self.force(i, position)) > 1.0)
            .collect()
    }

    pub fn reactions_at(&self, design: &Design, site: &Site, front: f64) -> Vec<(usize, Point)> {
        if !self.is_stable() {
            return Vec::new();
        }
        let mut loads = dead_loads(design, site, &[], true);
        add_truck(&mut loads, site, front, true);
        let mut sum = loads;
        for (i, m) in design.members.iter().enumerate() {
            let n = self.force_at(i, front);
            let (pa, pb) = (design.joints[m.a], design.joints[m.b]);
            let e = (pb - pa).scale(1.0 / pa.dist(pb));
            sum[m.a] = sum[m.a] + e.scale(n);
            sum[m.b] = sum[m.b] - e.scale(n);
        }
        site.fixed
            .iter()
            .enumerate()
            .filter(|(j, f)| {
                f.support.is_some() && (design.joint_degree(*j) > 0 || *j < site.deck_count())
            })
            .map(|(j, _)| (j, sum[j].scale(-1.0)))
            .collect()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum StaticCheck {
    Unstable,
    Stable { forces: Vec<f64>, over: Vec<usize> },
}

pub fn static_check(
    design: &Design,
    site: &Site,
    removed: &[bool],
    front: Option<f64>,
) -> StaticCheck {
    let model = Model::build(design, site, removed);
    let Ok(lu) = Lu::factor(model.stiffness(), model.n) else {
        return StaticCheck::Unstable;
    };
    let mut loads = dead_loads(design, site, removed, true);
    if let Some(front) = front {
        add_truck(&mut loads, site, front, true);
    }
    let u = lu.solve(&model.load_vector(&loads));
    let mut forces = vec![0.0; design.members.len()];
    let mut over = Vec::new();
    for e in &model.elements {
        let n = model.axial(&u, e);
        forces[e.index] = n;
        let stock = design.members[e.index].stock;
        let cap = if n >= 0.0 {
            stock.tension_capacity()
        } else {
            stock.compression_capacity(design.length(e.index))
        };
        if n.abs() > cap {
            over.push(e.index);
        }
    }
    StaticCheck::Stable { forces, over }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{MaterialId, Section, Shape, Stock};
    use crate::site::SiteId;

    fn big() -> Stock {
        Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 500).unwrap(),
        }
    }

    fn solve_once(design: &Design, site: &Site, loads: &[Point]) -> Vec<f64> {
        let model = Model::build(design, site, &[]);
        let lu = Lu::factor(model.stiffness(), model.n).expect("stable");
        let u = lu.solve(&model.load_vector(loads));
        let mut out = vec![0.0; design.members.len()];
        for e in &model.elements {
            out[e.index] = model.axial(&u, e);
        }
        out
    }

    #[test]
    fn moving_load_by_superposition_matches_a_direct_solve_at_every_position() {
        for id in [
            SiteId::Valley,
            SiteId::TwoSpan,
            SiteId::Arch,
            SiteId::Stayed,
        ] {
            let site = id.site();
            let design = crate::reference::reference(id);
            let a = Analysis::run(&design, &site);
            assert!(a.is_stable(), "{id:?}");
            let scale = a.max_abs_force();
            for (pi, &front) in a.positions.iter().enumerate() {
                let mut loads = dead_loads(&design, &site, &[], true);
                add_truck(&mut loads, &site, front, true);
                let direct = solve_once(&design, &site, &loads);
                for (i, n) in direct.iter().enumerate() {
                    let got = a.force(i, pi);
                    assert!(
                        (got - n).abs() <= 1e-9 * scale,
                        "{id:?} member {i} at {front} m: {got} vs {n}"
                    );
                }
                let model = Model::build(&design, &site, &[]);
                let lu = Lu::factor(model.stiffness(), model.n).unwrap();
                let u = lu.solve(&model.load_vector(&loads));
                for j in 0..design.joints.len() {
                    let want = model.displacement(&u, j);
                    let got = a.displacement_at(j, front);
                    assert!(
                        got.dist(want) <= 1e-9 * a.peak_displacement(),
                        "{id:?} joint {j} at {front} m"
                    );
                }
            }
        }
    }

    fn pratt(site: &Site, height: f64) -> Design {
        let mut d = Design::new(site);
        let n = site.deck_count();
        let top: Vec<usize> = (1..n - 1)
            .map(|i| {
                d.add_joint(site, Point::new(i as f64 * PANEL, height))
                    .unwrap()
            })
            .collect();
        for i in 0..n - 1 {
            d.add_member(i, i + 1, big()).unwrap();
        }
        for w in top.windows(2) {
            d.add_member(w[0], w[1], big()).unwrap();
        }
        d.add_member(0, top[0], big()).unwrap();
        d.add_member(n - 1, *top.last().unwrap(), big()).unwrap();
        for (k, &t) in top.iter().enumerate() {
            d.add_member(k + 1, t, big()).unwrap();
        }
        let mid = (n - 1) / 2;
        for (k, &t) in top.iter().enumerate() {
            let deck_x = k + 1;
            if deck_x < mid {
                d.add_member(t, deck_x + 1, big()).unwrap();
            } else if deck_x > mid {
                d.add_member(t, deck_x - 1, big()).unwrap();
            }
        }
        d
    }

    #[test]
    fn triangle_matches_hand_calculation() {
        let site = SiteId::Creek.site();
        let mut d = Design::new(&site);
        let n = site.deck_count();
        let apex = d.add_joint(&site, Point::new(12.0, 6.0)).unwrap();
        for i in 0..n - 1 {
            d.add_member(i, i + 1, big()).unwrap();
        }
        let left = d.add_member(0, apex, big()).unwrap();
        let right = d.add_member(n - 1, apex, big()).unwrap();
        for i in 1..n - 1 {
            if i != 3 {
                d.add_member(i, apex, big()).unwrap();
            }
        }
        let mid = d.add_member(3, apex, big()).unwrap();
        let mut loads = vec![Point::default(); d.joints.len()];
        loads[apex].y = -100.0;
        let f = solve_once(&d, &site, &loads);
        let diag = (12.0f64).hypot(6.0);
        let expected = -50.0 * diag / 6.0;
        assert!(
            ((f[left] - expected) / expected).abs() < 1e-6,
            "{}",
            f[left]
        );
        assert!(((f[right] - expected) / expected).abs() < 1e-6);
        assert!(f[mid].abs() < 1e-6, "vertical carries nothing: {}", f[mid]);
        let chord = 50.0 * 12.0 / 6.0;
        assert!(
            ((f[0] - chord) / chord).abs() < 1e-6,
            "bottom chord {}",
            f[0]
        );
    }

    #[test]
    fn pratt_truss_matches_method_of_sections() {
        let site = SiteId::Creek.site();
        let h = 4.0;
        let d = pratt(&site, h);
        let n = site.deck_count();
        let mut loads = vec![Point::default(); d.joints.len()];
        let p = 10.0;
        for l in loads.iter_mut().take(n - 1).skip(1) {
            l.y = -p;
        }
        let f = solve_once(&d, &site, &loads);
        let total = p * (n - 2) as f64;
        let ra = total / 2.0;
        for (panel, &got) in f.iter().enumerate().take(n - 1) {
            let x = (panel as f64 + 0.5) * PANEL;
            let cut_x = if panel < (n - 1) / 2 {
                panel as f64 * PANEL
            } else {
                (panel + 1) as f64 * PANEL
            };
            let moment = ra * cut_x
                - (1..n - 1)
                    .map(|i| i as f64 * PANEL)
                    .filter(|&xi| xi < cut_x - 1e-9)
                    .map(|xi| p * (cut_x - xi))
                    .sum::<f64>();
            let expected = moment / h;
            if panel == 0 || panel == n - 2 {
                continue;
            }
            assert!(
                ((got - expected) / expected).abs() < 1e-6,
                "bottom chord panel {panel} at x={x}: {got} vs {expected}"
            );
        }
    }

    #[test]
    fn an_empty_design_is_a_mechanism_that_drops_the_deck() {
        let site = SiteId::Valley.site();
        let d = Design::new(&site);
        let a = Analysis::run(&d, &site);
        let Stability::Unstable { loose, .. } = &a.stability else {
            panic!("an empty bridge cannot be stable");
        };
        assert!(!loose.is_empty());
        assert!(loose.iter().all(|&j| j < site.deck_count()));
        assert!(!a.passed());
    }

    #[test]
    fn a_square_panel_without_a_diagonal_is_a_mechanism() {
        let site = SiteId::Creek.site();
        let mut d = pratt(&site, 4.0);
        let diag = d
            .members
            .iter()
            .position(|m| {
                let (a, b) = (d.joints[m.a], d.joints[m.b]);
                (a.x - b.x).abs() > 1.0
                    && (a.y - b.y).abs() > 1.0
                    && a.x.min(b.x) > 1.0
                    && a.x.max(b.x) < site.span - 1.0
            })
            .unwrap();
        assert!(Analysis::run(&d, &site).is_stable());
        d.remove_member(diag).unwrap();
        let a = Analysis::run(&d, &site);
        let Stability::Unstable { mode, loose } = &a.stability else {
            panic!("removing a diagonal must leave a mechanism");
        };
        assert!(loose.len() >= 2);
        let k = Model::build(&d, &site, &[]).stiffness();
        let model = Model::build(&d, &site, &[]);
        let mut v = vec![0.0; model.n];
        for (j, p) in mode.iter().enumerate() {
            if let Some(i) = model.dof[j][0] {
                v[i] = p.x;
            }
            if let Some(i) = model.dof[j][1] {
                v[i] = p.y;
            }
        }
        let n = model.n;
        let scale = (0..n).map(|i| k[i * n + i]).fold(0.0, f64::max);
        for i in 0..n {
            let r: f64 = (0..n).map(|j| k[i * n + j] * v[j]).sum();
            assert!(r.abs() < scale * 1e-6, "K·mode is not ~0 at {i}: {r}");
        }
    }

    #[test]
    fn interpolated_forces_are_exact_between_steps() {
        let site = SiteId::Creek.site();
        let d = pratt(&site, 4.0);
        let a = Analysis::run(&d, &site);
        assert!(a.passed(), "max ratio {}", a.max_ratio);
        for front in [3.33, 11.87, 20.05] {
            let StaticCheck::Stable { forces, .. } = static_check(&d, &site, &[], Some(front))
            else {
                panic!()
            };
            for (m, exact) in forces.iter().enumerate() {
                let got = a.force_at(m, front);
                assert!(
                    (got - exact).abs() < 1e-6 * exact.abs().max(1.0),
                    "{got} vs {exact}"
                );
            }
        }
    }

    #[test]
    fn envelope_is_the_extreme_over_all_positions() {
        let site = SiteId::Creek.site();
        let d = pratt(&site, 4.0);
        let a = Analysis::run(&d, &site);
        for (m, r) in a.members.iter().enumerate() {
            let max_t = (0..a.positions.len())
                .map(|p| a.force(m, p))
                .fold(0.0, f64::max);
            assert!((max_t - r.max_tension).abs() < 1e-9);
        }
    }

    #[test]
    fn weak_members_fail_where_the_truck_is_heaviest() {
        let site = SiteId::Creek.site();
        let mut d = pratt(&site, 4.0);
        let thin = Stock {
            material: MaterialId::Carbon,
            section: Section::new(Shape::Bar, 30).unwrap(),
        };
        for m in &mut d.members {
            m.stock = thin;
        }
        let a = Analysis::run(&d, &site);
        assert!(a.is_stable());
        let first = a.first_failure.expect("30 mm bars cannot carry a truck");
        assert!(!a.failing_at(first).is_empty());
        if first > 0 {
            assert!(a.failing_at(first - 1).is_empty());
        }
    }

    #[test]
    fn reactions_balance_the_applied_load() {
        let site = SiteId::Creek.site();
        let d = pratt(&site, 4.0);
        let a = Analysis::run(&d, &site);
        let front = 15.0;
        let r = a.reactions_at(&d, &site, front);
        let mut loads = dead_loads(&d, &site, &[], true);
        add_truck(&mut loads, &site, front, true);
        let applied: f64 = loads.iter().map(|p| p.y).sum();
        let up: f64 = r.iter().map(|(_, p)| p.y).sum();
        assert!(((up + applied) / applied).abs() < 1e-9, "{up} vs {applied}");
        let horizontal: f64 = r.iter().map(|(_, p)| p.x).sum();
        assert!(horizontal.abs() < 1e-6);
    }

    #[test]
    fn truck_loads_add_up_to_the_axles_on_the_deck() {
        let site = SiteId::Valley.site();
        let mut loads = vec![Point::default(); site.fixed.len()];
        add_truck(&mut loads, &site, 13.7, false);
        let total: f64 = loads.iter().map(|p| -p.y).sum();
        assert!((total - 162.5).abs() < 1e-9);
        let mut partial = vec![Point::default(); site.fixed.len()];
        add_truck(&mut partial, &site, 2.0, false);
        let total: f64 = partial.iter().map(|p| -p.y).sum();
        assert!((total - 17.5).abs() < 1e-9, "only the front axle is on");
    }

    #[test]
    #[ignore = "timing probe: cargo test --release -p critical-core analysis_cost_near_the_size_limit -- --ignored --nocapture"]
    fn analysis_cost_near_the_size_limit() {
        let site = SiteId::TwoSpan.site();
        let mut d = Design::new(&site);
        let stock = Stock::DEFAULT;
        let mut rows: Vec<Vec<usize>> = vec![(0..site.deck_count()).collect()];
        for level in 1..=5 {
            let y = level as f64 * 1.5;
            let below = rows.last().unwrap().clone();
            let mut row = Vec::new();
            for c in 0..=24 {
                let j = d.add_joint(&site, Point::new(c as f64 * 2.0, y)).unwrap();
                let near = |k: usize| below[k.min(below.len() - 1)];
                let (a, b) = if level == 1 {
                    let k = (c / 2).min(below.len() - 2);
                    (below[k], below[k + 1])
                } else {
                    (near(c), if c == 0 { near(1) } else { near(c - 1) })
                };
                d.add_member(j, a, stock).unwrap();
                d.add_member(j, b, stock).unwrap();
                row.push(j);
            }
            rows.push(row);
        }
        'extra: for row in &rows[1..] {
            for w in row.windows(2) {
                if d.add_member(w[0], w[1], stock).is_err() {
                    break 'extra;
                }
            }
        }
        let start = std::time::Instant::now();
        let runs = 5;
        let mut a = Analysis::run(&d, &site);
        for _ in 1..runs {
            a = Analysis::run(&d, &site);
        }
        let ms = start.elapsed().as_secs_f64() * 1000.0 / runs as f64;
        println!(
            "joints {} members {} stable {} positions {}: {ms:.1} ms per Analysis::run",
            d.joints.len(),
            d.members.len(),
            a.is_stable(),
            a.positions.len()
        );
    }
}
