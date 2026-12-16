use crate::design::Design;
use crate::geom::Point;
use crate::lu::Lu;
use crate::material::{Phi, Stock, column_strength, interaction};
use crate::notch::{Net, Notch, integrate};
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
    pub moment_capacity: f64,
    pub max_tension: f64,
    pub max_compression: f64,
    pub max_moment: f64,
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
    ratios: Vec<f64>,
    disp: Vec<Point>,
    joints: usize,
    supports: Vec<usize>,
    dead_reactions: Vec<Point>,
    unit_reactions: Vec<Vec<Point>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Loads {
    pub joints: Vec<Point>,
    pub members: Vec<f64>,
}

impl Loads {
    pub fn none(design: &Design) -> Loads {
        Loads {
            joints: vec![Point::default(); design.joints.len()],
            members: vec![0.0; design.members.len()],
        }
    }

    pub fn lumped(&self, design: &Design) -> Vec<Point> {
        let mut out = self.joints.clone();
        for (i, m) in design.members.iter().enumerate() {
            let w = self.members[i] * design.length(i) / 2.0;
            out[m.a].y -= w;
            out[m.b].y -= w;
        }
        out
    }
}

pub(crate) type Local = [f64; 6];

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct End {
    pub n: f64,
    pub v: f64,
    pub m: f64,
}

impl End {
    fn add_scaled(&mut self, o: &End, k: f64) {
        self.n += o.n * k;
        self.v += o.v * k;
        self.m += o.m * k;
    }

    pub(crate) fn of(f: &Local) -> End {
        End {
            n: -f[0],
            v: f[1],
            m: -f[2],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
struct Demand {
    start: f64,
    end: f64,
    moment: f64,
}

impl Demand {
    fn mid(&self) -> f64 {
        (self.start + self.end) / 2.0
    }

    fn ratio(&self, stock: &Stock, length: f64, phi: Phi) -> f64 {
        stock
            .utilization_with(length, self.start, self.moment, phi)
            .max(stock.utilization_with(length, self.end, self.moment, phi))
    }
}

#[derive(Clone, Debug)]
struct Notched {
    sections: Vec<(f64, Net)>,
    euler: f64,
}

#[derive(Clone, Debug)]
pub(crate) struct Element {
    pub index: usize,
    pub a: usize,
    pub b: usize,
    pub c: f64,
    pub s: f64,
    pub l: f64,
    pub stock: Stock,
    pub k: [Local; 6],
    axial_unit: Local,
    transverse_unit: Local,
    notched: Option<Notched>,
}

fn prismatic(l: f64, ea: f64, ei: f64) -> [Local; 6] {
    let x = ea / l;
    let a = 12.0 * ei / l.powi(3);
    let b = 6.0 * ei / (l * l);
    let c = 4.0 * ei / l;
    let d = 2.0 * ei / l;
    [
        [x, 0.0, 0.0, -x, 0.0, 0.0],
        [0.0, a, b, 0.0, -a, b],
        [0.0, b, c, 0.0, -b, d],
        [-x, 0.0, 0.0, x, 0.0, 0.0],
        [0.0, -a, -b, 0.0, a, -b],
        [0.0, b, d, 0.0, -b, c],
    ]
}

fn uniform_load(l: f64, pa: f64, pt: f64) -> Local {
    [
        pa * l / 2.0,
        pt * l / 2.0,
        pt * l * l / 12.0,
        pa * l / 2.0,
        pt * l / 2.0,
        -pt * l * l / 12.0,
    ]
}

fn flexible(
    l: f64,
    pa: f64,
    pt: f64,
    breaks: &[f64],
    rigidity: impl Fn(f64) -> (f64, f64),
) -> ([Local; 6], Local) {
    let [a0, a1, b0, b1, b2, b3] = integrate(breaks, |x| {
        let (ea, ei) = rigidity(x);
        let r = l - x;
        [
            1.0 / ea,
            r / ea,
            1.0 / ei,
            r / ei,
            r * r / ei,
            r * r * r / ei,
        ]
    });
    let det = b2 * b0 - b1 * b1;
    let kbb = [
        [1.0 / a0, 0.0, 0.0],
        [0.0, b0 / det, -b1 / det],
        [0.0, -b1 / det, b2 / det],
    ];
    let gamma = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, l, 1.0]];
    let mul = |x: &[[f64; 3]; 3], y: &[[f64; 3]; 3]| -> [[f64; 3]; 3] {
        std::array::from_fn(|r| std::array::from_fn(|c| (0..3).map(|i| x[r][i] * y[i][c]).sum()))
    };
    let t = |x: &[[f64; 3]; 3]| -> [[f64; 3]; 3] {
        std::array::from_fn(|r| std::array::from_fn(|c| x[c][r]))
    };
    let gk = mul(&gamma, &kbb);
    let aa = mul(&gk, &t(&gamma));
    let ba = mul(&kbb, &t(&gamma));
    let mut k = [[0.0; 6]; 6];
    for r in 0..3 {
        for c in 0..3 {
            k[r][c] = aa[r][c];
            k[r][c + 3] = -gk[r][c];
            k[r + 3][c] = -ba[r][c];
            k[r + 3][c + 3] = kbb[r][c];
        }
    }
    let free = [pa * a1, pt * b3 / 2.0, pt * b2 / 2.0];
    let fb: [f64; 3] = std::array::from_fn(|r| -(0..3).map(|c| kbb[r][c] * free[c]).sum::<f64>());
    let fa = [
        -fb[0] - pa * l,
        -fb[1] - pt * l,
        -fb[2] - fb[1] * l - pt * l * l / 2.0,
    ];
    (k, [-fa[0], -fa[1], -fa[2], -fb[0], -fb[1], -fb[2]])
}

pub(crate) fn rotate(c: f64, s: f64, l: Local) -> Local {
    [
        c * l[0] - s * l[1],
        s * l[0] + c * l[1],
        l[2],
        c * l[3] - s * l[4],
        s * l[3] + c * l[4],
        l[5],
    ]
}

impl Element {
    pub(crate) fn new(index: usize, design: &Design, notch: &Notch) -> Element {
        let m = &design.members[index];
        let (pa, pb) = (design.joints[m.a], design.joints[m.b]);
        let l = pa.dist(pb);
        let (c, s) = ((pb.x - pa.x) / l, (pb.y - pa.y) / l);
        let props = m.stock.material.props();
        let e = props.e;
        let section = m.stock.section;
        let (k, axial_unit, transverse_unit, notched) = if notch.is_empty() {
            (
                prismatic(l, e * section.area(), e * section.inertia()),
                uniform_load(l, 1.0, 0.0),
                uniform_load(l, 0.0, 1.0),
                None,
            )
        } else {
            let net = |x: f64| Net::of(&section, notch.depth(x));
            let breaks = notch.breaks(l);
            let rigidity = |x: f64| {
                let n = net(x);
                (e * n.area, e * n.inertia)
            };
            let (k, axial_unit) = flexible(l, 1.0, 0.0, &breaks, rigidity);
            let (_, transverse_unit) = flexible(l, 0.0, 1.0, &breaks, rigidity);
            let pi = std::f64::consts::PI;
            let [bend] = integrate(&breaks, |x| {
                [e * net(x).inertia * (pi * x / l).sin().powi(2)]
            });
            let euler = pi * pi * (2.0 / l * bend) / (l * l);
            let sections = notch.samples(l).into_iter().map(|x| (x, net(x))).collect();
            (
                k,
                axial_unit,
                transverse_unit,
                Some(Notched { sections, euler }),
            )
        };
        Element {
            index,
            a: m.a,
            b: m.b,
            c,
            s,
            l,
            stock: m.stock,
            k,
            axial_unit,
            transverse_unit,
            notched,
        }
    }

    fn to_local(&self, g: Local) -> Local {
        rotate(self.c, -self.s, g)
    }

    fn to_global(&self, l: Local) -> Local {
        rotate(self.c, self.s, l)
    }

    fn global_stiffness(&self) -> [Local; 6] {
        let k = self.k;
        let mut out = [[0.0; 6]; 6];
        for col in 0..6 {
            let mut unit = [0.0; 6];
            unit[col] = 1.0;
            let d = self.to_local(unit);
            let f: Local = std::array::from_fn(|r| (0..6).map(|c| k[r][c] * d[c]).sum());
            let g = self.to_global(f);
            for (row, v) in g.iter().enumerate() {
                out[row][col] = *v;
            }
        }
        out
    }

    pub(crate) fn components(&self, q: f64) -> (f64, f64) {
        (-q * self.s, -q * self.c)
    }

    pub(crate) fn load(&self, pa: f64, pt: f64) -> Local {
        std::array::from_fn(|i| pa * self.axial_unit[i] + pt * self.transverse_unit[i])
    }

    fn equivalent(&self, q: f64) -> Local {
        let (pa, pt) = self.components(q);
        self.load(pa, pt)
    }

    pub(crate) fn ratio(&self, end: End, pa: f64, pt: f64, phi: Phi) -> f64 {
        let Some(notched) = &self.notched else {
            return self.demand(end, pa, pt).ratio(&self.stock, self.l, phi);
        };
        let fy = self.stock.material.props().fy;
        let pe = notched.euler;
        let check = |x: f64, s: &Net| {
            if s.area <= 0.0 {
                return f64::INFINITY;
            }
            let n = end.n - pa * x;
            let m = (end.m + end.v * x + pt * x * x / 2.0).abs();
            let squash = fy * s.area;
            let (p, m) = if n >= 0.0 {
                (n / (phi.tension * squash), m)
            } else {
                if -n >= pe {
                    return f64::INFINITY;
                }
                let pn = column_strength(squash, squash / pe);
                (-n / (phi.compression * pn), m / (1.0 + n / pe))
            };
            interaction(p, m / (phi.flexure * fy * s.plastic))
        };
        let mut worst = notched
            .sections
            .iter()
            .map(|(x, s)| check(*x, s))
            .fold(0.0, f64::max);
        if pt != 0.0 {
            let x = -end.v / pt;
            if x > 0.0 && x < self.l {
                let at = notched
                    .sections
                    .iter()
                    .min_by(|a, b| (a.0 - x).abs().total_cmp(&(b.0 - x).abs()))
                    .map(|(_, s)| *s)
                    .unwrap();
                worst = worst.max(check(x, &at));
            }
        }
        worst
    }

    fn demand(&self, end: End, pa: f64, pt: f64) -> Demand {
        let l = self.l;
        let at = |x: f64| end.m + end.v * x + pt * x * x / 2.0;
        let mut moment = at(0.0).abs().max(at(l).abs());
        if pt != 0.0 {
            let x = -end.v / pt;
            if x > 0.0 && x < l {
                moment = moment.max(at(x).abs());
            }
        }
        Demand {
            start: end.n,
            end: end.n - pa * l,
            moment,
        }
    }
}

struct Model {
    dof: Vec<[Option<usize>; 3]>,
    n: usize,
    elements: Vec<Element>,
}

struct Response {
    ends: Vec<End>,
    disp: Vec<Point>,
    reactions: Vec<Point>,
}

impl Model {
    fn build(design: &Design, site: &Site, removed: &[bool], notches: &[Notch]) -> Model {
        let notch = |i: usize| notches.get(i).cloned().unwrap_or_default();
        let severed: Vec<bool> = (0..design.members.len())
            .map(|i| {
                notches.get(i).is_some_and(|n| {
                    !n.is_empty() && n.severs(&design.members[i].stock.section, design.length(i))
                })
            })
            .collect();
        let alive = |i: usize| !removed.get(i).copied().unwrap_or(false) && !severed[i];
        let mut degree = vec![0usize; design.joints.len()];
        for (i, m) in design.members.iter().enumerate() {
            if alive(i) {
                degree[m.a] += 1;
                degree[m.b] += 1;
            }
        }
        let deck = site.deck_count();
        let mut dof = vec![[None; 3]; design.joints.len()];
        let mut n = 0;
        for (j, slot) in dof.iter_mut().enumerate() {
            let support = site.fixed.get(j).and_then(|f| f.support);
            if degree[j] == 0 && j >= deck {
                continue;
            }
            let (fix_x, fix_y) = match support {
                Some(Support::Pin) => (true, true),
                Some(Support::Roller) => (false, true),
                None => (false, false),
            };
            let free = [!fix_x, !fix_y, degree[j] > 0];
            for (s, f) in slot.iter_mut().zip(free) {
                if f {
                    *s = Some(n);
                    n += 1;
                }
            }
        }
        let elements = (0..design.members.len())
            .filter(|&i| alive(i))
            .map(|i| Element::new(i, design, &notch(i)))
            .collect();
        Model { dof, n, elements }
    }

    fn ids(&self, e: &Element) -> [Option<usize>; 6] {
        let (a, b) = (self.dof[e.a], self.dof[e.b]);
        [a[0], a[1], a[2], b[0], b[1], b[2]]
    }

    fn stiffness(&self) -> Vec<f64> {
        let n = self.n;
        let mut k = vec![0.0; n * n];
        for e in &self.elements {
            let g = e.global_stiffness();
            let ids = self.ids(e);
            for (r, ir) in ids.iter().enumerate() {
                let Some(ir) = ir else { continue };
                for (c, ic) in ids.iter().enumerate() {
                    let Some(ic) = ic else { continue };
                    k[ir * n + ic] += g[r][c];
                }
            }
        }
        k
    }

    fn load_vector(&self, loads: &Loads) -> Vec<f64> {
        let mut f = vec![0.0; self.n];
        for (j, p) in loads.joints.iter().enumerate() {
            if let Some(i) = self.dof[j][0] {
                f[i] += p.x;
            }
            if let Some(i) = self.dof[j][1] {
                f[i] += p.y;
            }
        }
        for e in &self.elements {
            let q = loads.members[e.index];
            if q == 0.0 {
                continue;
            }
            let g = e.to_global(e.equivalent(q));
            for (id, v) in self.ids(e).iter().zip(g) {
                if let Some(i) = id {
                    f[*i] += v;
                }
            }
        }
        f
    }

    fn displacement(&self, u: &[f64], joint: usize) -> Point {
        let d = self.dof[joint];
        Point::new(d[0].map_or(0.0, |i| u[i]), d[1].map_or(0.0, |i| u[i]))
    }

    fn end_forces(&self, u: &[f64], e: &Element, q: f64) -> Local {
        let g: Local = self.ids(e).map(|id| id.map_or(0.0, |i| u[i]));
        let d = e.to_local(g);
        let k = e.k;
        let eq = e.equivalent(q);
        std::array::from_fn(|r| (0..6).map(|c| k[r][c] * d[c]).sum::<f64>() - eq[r])
    }

    fn respond(&self, u: &[f64], loads: &Loads, supports: &[usize]) -> Response {
        let joints = loads.joints.len();
        let mut ends = vec![End::default(); loads.members.len()];
        let mut sum = vec![Point::default(); joints];
        for e in &self.elements {
            let f = self.end_forces(u, e, loads.members[e.index]);
            ends[e.index] = End {
                n: -f[0],
                v: f[1],
                m: -f[2],
            };
            let g = e.to_global(f);
            sum[e.a] = sum[e.a] + Point::new(g[0], g[1]);
            sum[e.b] = sum[e.b] + Point::new(g[3], g[4]);
        }
        Response {
            ends,
            disp: (0..joints).map(|j| self.displacement(u, j)).collect(),
            reactions: supports.iter().map(|&j| sum[j] - loads.joints[j]).collect(),
        }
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

pub fn dead_loads(design: &Design, site: &Site, removed: &[bool], factored: bool) -> Loads {
    let (dc, dw) = if factored {
        (FACTOR_DC, FACTOR_DW)
    } else {
        (1.0, 1.0)
    };
    let mut loads = Loads::none(design);
    for (i, m) in design.members.iter().enumerate() {
        if !removed.get(i).copied().unwrap_or(false) {
            loads.members[i] = m.stock.weight(1.0) * dc;
        }
    }
    let deck = site.deck_count();
    let per_m = DECK_DEAD * dc + WEARING * dw;
    for (j, load) in loads.joints.iter_mut().enumerate().take(deck) {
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

fn supports(design: &Design, site: &Site) -> Vec<usize> {
    site.fixed
        .iter()
        .enumerate()
        .filter(|(j, f)| {
            f.support.is_some() && (design.joint_degree(*j) > 0 || *j < site.deck_count())
        })
        .map(|(j, _)| j)
        .collect()
}

impl Analysis {
    pub fn run(design: &Design, site: &Site) -> Analysis {
        let model = Model::build(design, site, &[], &[]);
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
                    moment_capacity: m.stock.moment_capacity(),
                    ..Default::default()
                }
            })
            .collect();
        let supports = supports(design, site);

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
                    ratios: Vec::new(),
                    disp: Vec::new(),
                    joints,
                    supports: Vec::new(),
                    dead_reactions: Vec::new(),
                    unit_reactions: Vec::new(),
                };
            }
        };

        let positions = truck_positions(site);
        let m = design.members.len();
        let deck = site.deck_count();
        let solve = |loads: &Loads| {
            let u = lu.solve(&model.load_vector(loads));
            model.respond(&u, loads, &supports)
        };
        let dead_load = dead_loads(design, site, &[], true);
        let dead = solve(&dead_load);
        let unit: Vec<Response> = (0..deck)
            .map(|k| {
                let mut loads = Loads::none(design);
                loads.joints[k].y = 1.0;
                solve(&loads)
            })
            .collect();
        let mut forces = Vec::with_capacity(positions.len() * m);
        let mut ratios = Vec::with_capacity(positions.len() * m);
        let mut disp = Vec::with_capacity(positions.len() * joints);
        let mut truck = vec![Point::default(); deck];
        let mut first_failure = None;
        for (pi, &front) in positions.iter().enumerate() {
            truck.fill(Point::default());
            add_truck(&mut truck, site, front, true);
            let mut ends = dead.ends.clone();
            let mut d = dead.disp.clone();
            for (k, w) in truck.iter().enumerate().filter(|(_, w)| w.y != 0.0) {
                for (a, b) in ends.iter_mut().zip(&unit[k].ends) {
                    a.add_scaled(b, w.y);
                }
                for (a, b) in d.iter_mut().zip(&unit[k].disp) {
                    *a = *a + b.scale(w.y);
                }
            }
            disp.extend_from_slice(&d);
            let mut n = vec![0.0; m];
            let mut ratio = vec![0.0; m];
            let mut failed = false;
            for e in &model.elements {
                let (pa, pt) = e.components(dead_load.members[e.index]);
                let demand = e.demand(ends[e.index], pa, pt);
                let r = &mut members[e.index];
                for axial in [demand.start, demand.end] {
                    r.max_tension = r.max_tension.max(axial);
                    r.max_compression = r.max_compression.max(-axial);
                }
                r.max_moment = r.max_moment.max(demand.moment);
                let u = demand.ratio(&e.stock, e.l, Phi::CODE);
                if u > r.ratio {
                    r.ratio = u;
                    r.critical_position = pi;
                }
                n[e.index] = demand.mid();
                ratio[e.index] = u;
                failed |= u > 1.0;
            }
            forces.extend_from_slice(&n);
            ratios.extend_from_slice(&ratio);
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
            ratios,
            disp,
            joints,
            supports,
            dead_reactions: dead.reactions,
            unit_reactions: unit.into_iter().map(|r| r.reactions).collect(),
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

    fn interpolate(&self, series: &[f64], member: usize, front: f64) -> f64 {
        if self.positions.is_empty() {
            return 0.0;
        }
        let m = self.members.len();
        let (i, j, t) = self.bracket(front);
        let a = series[i * m + member];
        let b = series[j * m + member];
        a + (b - a) * t
    }

    pub fn force_at(&self, member: usize, front: f64) -> f64 {
        self.interpolate(&self.forces, member, front)
    }

    pub fn ratio_at(&self, member: usize, front: f64) -> f64 {
        self.interpolate(&self.ratios, member, front)
    }

    pub fn force(&self, member: usize, position: usize) -> f64 {
        self.forces
            .get(position * self.members.len() + member)
            .copied()
            .unwrap_or(0.0)
    }

    pub fn ratio(&self, member: usize, position: usize) -> f64 {
        self.ratios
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

    pub fn failing_at(&self, position: usize) -> Vec<usize> {
        (0..self.members.len())
            .filter(|&i| self.ratio(i, position) > 1.0)
            .collect()
    }

    pub fn reactions_at(&self, site: &Site, front: f64) -> Vec<(usize, Point)> {
        if !self.is_stable() {
            return Vec::new();
        }
        let mut truck = vec![Point::default(); site.deck_count()];
        add_truck(&mut truck, site, front, true);
        let mut r = self.dead_reactions.clone();
        for (k, w) in truck.iter().enumerate().filter(|(_, w)| w.y != 0.0) {
            for (a, b) in r.iter_mut().zip(&self.unit_reactions[k]) {
                *a = *a + b.scale(w.y);
            }
        }
        self.supports.iter().copied().zip(r).collect()
    }
}

pub(crate) struct StaticState {
    pub disp: Vec<Point>,
    pub rot: Vec<f64>,
    pub work: f64,
}

pub(crate) fn static_state(design: &Design, site: &Site, loads: &Loads) -> Option<StaticState> {
    let model = Model::build(design, site, &[], &[]);
    let lu = Lu::factor(model.stiffness(), model.n).ok()?;
    let f = model.load_vector(loads);
    let u = lu.solve(&f);
    Some(StaticState {
        disp: (0..design.joints.len())
            .map(|j| model.displacement(&u, j))
            .collect(),
        rot: model
            .dof
            .iter()
            .map(|d| d[2].map_or(0.0, |i| u[i]))
            .collect(),
        work: f.iter().zip(&u).map(|(a, b)| a * b).sum(),
    })
}

#[derive(Clone, Debug, PartialEq)]
pub enum StaticCheck {
    Unstable,
    Stable {
        forces: Vec<f64>,
        ratios: Vec<f64>,
        over: Vec<usize>,
    },
}

pub fn static_check(
    design: &Design,
    site: &Site,
    removed: &[bool],
    notches: &[Notch],
    front: Option<f64>,
) -> StaticCheck {
    let model = Model::build(design, site, removed, notches);
    let Ok(lu) = Lu::factor(model.stiffness(), model.n) else {
        return StaticCheck::Unstable;
    };
    let mut loads = dead_loads(design, site, removed, true);
    if let Some(front) = front {
        add_truck(&mut loads.joints, site, front, true);
    }
    let u = lu.solve(&model.load_vector(&loads));
    let ends = model.respond(&u, &loads, &[]).ends;
    let mut forces = vec![0.0; design.members.len()];
    let mut ratios = vec![0.0; design.members.len()];
    let mut over = Vec::new();
    for e in &model.elements {
        let q = loads.members[e.index];
        let (pa, pt) = e.components(q);
        forces[e.index] = e.demand(ends[e.index], pa, pt).mid();
        ratios[e.index] = e.ratio(ends[e.index], pa, pt, Phi::CODE);
        if ratios[e.index] > 1.0 {
            over.push(e.index);
        }
    }
    StaticCheck::Stable {
        forces,
        ratios,
        over,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::material::{MaterialId, PHI_COMPRESSION, PHI_TENSION, Section, Shape, Stock};
    use crate::site::{FixedJoint, FixedKind, SiteId};

    fn big() -> Stock {
        Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 500).unwrap(),
        }
    }

    fn solve(design: &Design, site: &Site, loads: &Loads) -> (Vec<f64>, Response) {
        let model = Model::build(design, site, &[], &[]);
        let lu = Lu::factor(model.stiffness(), model.n).expect("stable");
        let u = lu.solve(&model.load_vector(loads));
        let supports = supports(design, site);
        let r = model.respond(&u, loads, &supports);
        (u, r)
    }

    fn demands(design: &Design, site: &Site, loads: &Loads) -> Vec<Demand> {
        let model = Model::build(design, site, &[], &[]);
        let (_, r) = solve(design, site, loads);
        model
            .elements
            .iter()
            .map(|e| {
                let (pa, pt) = e.components(loads.members[e.index]);
                e.demand(r.ends[e.index], pa, pt)
            })
            .collect()
    }

    fn axial(design: &Design, site: &Site, loads: &Loads) -> Vec<f64> {
        demands(design, site, loads)
            .iter()
            .map(Demand::mid)
            .collect()
    }

    fn deck_beam(site: &Site) -> Design {
        let mut d = Design::new(site);
        for i in 0..site.deck_count() - 1 {
            d.add_member(i, i + 1, big()).unwrap();
        }
        d
    }

    fn close(got: f64, want: f64, tol: f64) -> bool {
        (got - want).abs() <= tol * want.abs().max(1e-12)
    }

    #[test]
    fn a_beam_under_its_own_weight_matches_the_simply_supported_closed_form() {
        let site = SiteId::Creek.site();
        let d = deck_beam(&site);
        let mut loads = Loads::none(&d);
        let q = big().weight(1.0);
        loads.members.fill(q);
        let (_, r) = solve(&d, &site, &loads);
        let l = site.span;
        let ei = big().material.props().e * big().section.inertia();
        let mid = site.deck_count() / 2;
        let model = Model::build(&d, &site, &[], &[]);
        let (u, _) = solve(&d, &site, &loads);
        let sag = -model.displacement(&u, mid).y;
        let want = 5.0 * q * l.powi(4) / (384.0 * ei);
        assert!(close(sag, want, 1e-9), "{sag} vs {want}");
        let m = demands(&d, &site, &loads)[mid - 1].moment;
        assert!(close(m, q * l * l / 8.0, 1e-9), "{m}");
        for p in &r.reactions {
            assert!(close(p.y, q * l / 2.0, 1e-9), "{p:?}");
        }
    }

    #[test]
    fn a_two_span_beam_matches_the_three_moment_equation() {
        let site = SiteId::TwoSpan.site();
        let d = deck_beam(&site);
        let mut loads = Loads::none(&d);
        let q = 10.0;
        loads.members.fill(q);
        let (_, r) = solve(&d, &site, &loads);
        let l = site.span / 2.0;
        let supports = supports(&d, &site);
        let pier = site.deck_count() / 2;
        for (&j, p) in supports.iter().zip(&r.reactions) {
            let want = if j == pier { 1.25 } else { 0.375 } * q * l;
            assert!(close(p.y, want, 1e-9), "support {j}: {} vs {want}", p.y);
            assert!(p.x.abs() < 1e-6);
        }
        let m = demands(&d, &site, &loads)[pier - 1].moment;
        assert!(close(m, q * l * l / 8.0, 1e-9), "pier moment {m}");
    }

    #[test]
    fn a_pinned_portal_frame_splits_a_sway_load_between_its_legs() {
        let mut site = SiteId::Creek.site();
        let (w, h, push) = (PANEL, 3.0, 100.0);
        site.span = w;
        site.x_max = w;
        site.fixed = [0.0, w]
            .map(|x| FixedJoint {
                at: Point::new(x, 0.0),
                kind: FixedKind::Abutment,
                support: Some(Support::Pin),
            })
            .to_vec();
        let mut d = Design::new(&site);
        let c = d.add_joint(&site, Point::new(0.0, h)).unwrap();
        let e = d.add_joint(&site, Point::new(w, h)).unwrap();
        d.add_member(0, c, big()).unwrap();
        d.add_member(c, e, big()).unwrap();
        d.add_member(e, 1, big()).unwrap();
        let mut loads = Loads::none(&d);
        loads.joints[c].x = push / 2.0;
        loads.joints[e].x = push / 2.0;
        let (_, r) = solve(&d, &site, &loads);
        let (left, right) = (r.reactions[0], r.reactions[1]);
        assert!(close(left.x, -push / 2.0, 1e-9) && close(right.x, -push / 2.0, 1e-9));
        assert!(close(left.y, -push * h / w, 1e-9) && close(right.y, push * h / w, 1e-9));
        for m in demands(&d, &site, &loads) {
            assert!(close(m.moment, push / 2.0 * h, 1e-9), "{}", m.moment);
        }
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
            let model = Model::build(&design, &site, &[], &[]);
            for (pi, &front) in a.positions.iter().enumerate() {
                let mut loads = dead_loads(&design, &site, &[], true);
                add_truck(&mut loads.joints, &site, front, true);
                let direct = demands(&design, &site, &loads);
                for (e, n) in model.elements.iter().zip(&direct) {
                    let i = e.index;
                    let got = a.force(i, pi);
                    assert!(
                        (got - n.mid()).abs() <= 1e-9 * scale,
                        "{id:?} member {i} at {front} m: {got} vs {}",
                        n.mid()
                    );
                    let want = n.ratio(&e.stock, e.l, Phi::CODE);
                    assert!((a.ratio(i, pi) - want).abs() <= 1e-9 * want.max(1.0));
                }
                let (u, _) = solve(&design, &site, &loads);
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
    fn a_rigid_triangle_carries_its_load_almost_like_a_pinned_truss() {
        let site = SiteId::Creek.site();
        let mut d = Design::new(&site);
        let n = site.deck_count();
        let apex = d.add_joint(&site, Point::new(12.0, 6.0)).unwrap();
        for i in 0..n - 1 {
            d.add_member(i, i + 1, slender()).unwrap();
        }
        let left = d.add_member(0, apex, slender()).unwrap();
        let right = d.add_member(n - 1, apex, slender()).unwrap();
        for i in 1..n - 1 {
            if i != 3 {
                d.add_member(i, apex, slender()).unwrap();
            }
        }
        let mid = d.add_member(3, apex, slender()).unwrap();
        let mut loads = Loads::none(&d);
        loads.joints[apex].y = -100.0;
        let f = axial(&d, &site, &loads);
        let diag = (12.0f64).hypot(6.0);
        let expected = -50.0 * diag / 6.0;
        assert!(close(f[left], expected, TRUSS_TOLERANCE), "{}", f[left]);
        assert!(close(f[right], expected, TRUSS_TOLERANCE));
        assert!(
            f[mid].abs() < TRUSS_TOLERANCE * expected.abs(),
            "vertical: {}",
            f[mid]
        );
        let chord = 50.0 * 12.0 / 6.0;
        assert!(close(f[0], chord, TRUSS_TOLERANCE), "bottom chord {}", f[0]);
    }

    const TRUSS_TOLERANCE: f64 = 0.01;

    fn slender() -> Stock {
        Stock {
            material: MaterialId::Quenched,
            section: Section::new(Shape::Tube, 120).unwrap(),
        }
    }

    #[test]
    fn a_rigid_pratt_truss_stays_close_to_the_method_of_sections() {
        let site = SiteId::Creek.site();
        let h = 4.0;
        let mut d = pratt(&site, h);
        for m in &mut d.members {
            m.stock = slender();
        }
        let n = site.deck_count();
        let mut loads = Loads::none(&d);
        let p = 10.0;
        for l in loads.joints.iter_mut().take(n - 1).skip(1) {
            l.y = -p;
        }
        let f = axial(&d, &site, &loads);
        let total = p * (n - 2) as f64;
        let ra = total / 2.0;
        for (panel, &got) in f.iter().enumerate().take(n - 1) {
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
                close(got, expected, TRUSS_TOLERANCE),
                "bottom chord panel {panel}: {got} vs {expected}"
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
    fn a_truss_held_by_a_single_pin_swings_about_it() {
        let site = SiteId::Creek.site();
        let mut d = pratt(&site, 4.0);
        let last = site.deck_count() - 1;
        while let Some(m) = d.members.iter().position(|m| m.a == last || m.b == last) {
            d.remove_member(m).unwrap();
        }
        let a = Analysis::run(&d, &site);
        let Stability::Unstable { loose, .. } = &a.stability else {
            panic!("one pin cannot hold a rigid body");
        };
        assert!(!loose.is_empty());
        let model = Model::build(&d, &site, &[], &[]);
        let mut swing = vec![0.0; model.n];
        let pin = d.joints[0];
        for (j, ids) in model.dof.iter().enumerate() {
            if d.joint_degree(j) == 0 {
                continue;
            }
            let r = d.joints[j] - pin;
            for (id, v) in ids.iter().zip([-r.y, r.x, 1.0]) {
                if let Some(i) = id {
                    swing[*i] = v;
                }
            }
        }
        let k = model.stiffness();
        let n = model.n;
        let scale = (0..n).map(|i| k[i * n + i]).fold(0.0, f64::max);
        for i in 0..n {
            let r: f64 = (0..n).map(|j| k[i * n + j] * swing[j]).sum();
            assert!(
                r.abs() < scale * 1e-9,
                "rotating about the pin stores energy at {i}: {r}"
            );
        }
    }

    #[test]
    fn without_a_diagonal_a_rigid_panel_stands_by_bending() {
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
        let bending = |d: &Design| {
            let a = Analysis::run(d, &site);
            assert!(a.is_stable());
            a.members.iter().map(|r| r.max_moment).fold(0.0, f64::max)
        };
        let braced = bending(&d);
        d.remove_member(diag).unwrap();
        let open = bending(&d);
        assert!(open > 5.0 * braced, "{open} vs {braced}");
    }

    #[test]
    fn interpolated_forces_are_exact_between_steps() {
        let site = SiteId::Creek.site();
        let d = pratt(&site, 4.0);
        let a = Analysis::run(&d, &site);
        assert!(a.passed(), "max ratio {}", a.max_ratio);
        for front in [3.33, 11.87, 20.05] {
            let StaticCheck::Stable { forces, .. } = static_check(&d, &site, &[], &[], Some(front))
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
            let worst = (0..a.positions.len())
                .map(|p| a.ratio(m, p))
                .fold(0.0, f64::max);
            assert_eq!(worst, r.ratio);
            assert_eq!(a.ratio(m, r.critical_position), r.ratio);
            let max_t = (0..a.positions.len())
                .map(|p| a.force(m, p))
                .fold(0.0, f64::max);
            assert!(max_t <= r.max_tension + 1e-9);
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
        let r = a.reactions_at(&site, front);
        let mut loads = dead_loads(&d, &site, &[], true);
        add_truck(&mut loads.joints, &site, front, true);
        let applied: f64 = loads.lumped(&d).iter().map(|p| p.y).sum();
        let up: f64 = r.iter().map(|(_, p)| p.y).sum();
        assert!(((up + applied) / applied).abs() < 1e-9, "{up} vs {applied}");
        let horizontal: f64 = r.iter().map(|(_, p)| p.x).sum();
        assert!(horizontal.abs() < 1e-6);
    }

    #[test]
    fn the_flexibility_route_reproduces_a_prismatic_element() {
        let (l, ea, ei) = (3.7, 2.0e6, 4.0e3);
        for (pa, pt) in [(0.0, -1.0), (-0.6, -0.8), (0.3, 0.95)] {
            let (k, unit) = flexible(l, pa, pt, &[0.0, l], |_| (ea, ei));
            let want = prismatic(l, ea, ei);
            for r in 0..6 {
                for c in 0..6 {
                    let scale = want[r][r].abs().max(want[c][c].abs());
                    assert!((k[r][c] - want[r][c]).abs() < 1e-9 * scale, "k[{r}][{c}]");
                }
            }
            let load = uniform_load(l, pa, pt);
            for (got, want) in unit.iter().zip(load) {
                assert!((got - want).abs() < 1e-9, "{unit:?} vs {load:?}");
            }
        }
    }

    #[test]
    fn a_weak_segment_adds_its_flexibility_in_series() {
        let (l, cut, ea, weak) = (4.0, 1.5, 2.0e6, 5.0e5);
        let (k, _) = flexible(l, 0.0, 0.0, &[0.0, cut, l], |x| {
            (if x < cut { weak } else { ea }, 1.0e3)
        });
        let series = 1.0 / (cut / weak + (l - cut) / ea);
        assert!((k[0][0] - series).abs() < 1e-9 * series);
        assert!((k[3][3] - series).abs() < 1e-9 * series);
    }

    fn single(site: &Site, stock: Stock) -> (Design, usize) {
        let mut d = Design::new(site);
        let top = d.add_joint(site, Point::new(4.0, 3.0)).unwrap();
        let m = d.add_member(0, top, stock).unwrap();
        (d, m)
    }

    fn notch_at_middle(d: &Design, m: usize, depth: f64, radius: f64) -> Notch {
        Notch(vec![crate::notch::Cut {
            along: d.length(m) / 2.0,
            offset: 0.0,
            depth,
            radius,
        }])
    }

    #[test]
    fn a_wrapped_notch_leaves_a_smaller_square_to_carry_the_pull() {
        let site = SiteId::Creek.site();
        let stock = Stock {
            material: MaterialId::Hsla,
            section: Section::new(Shape::Bar, 100).unwrap(),
        };
        let (d, m) = single(&site, stock);
        let depth = 0.03;
        let e = Element::new(m, &d, &notch_at_middle(&d, m, depth, 0.5));
        let pull = 300.0;
        let got = e.ratio(
            End {
                n: pull,
                v: 0.0,
                m: 0.0,
            },
            0.0,
            0.0,
            Phi::CODE,
        );
        let fy = stock.material.props().fy;
        let left = 0.1 - 2.0 * depth;
        let want = pull / (PHI_TENSION * fy * left * left);
        assert!((got - want).abs() < 1e-9, "{got} vs {want}");
        let whole = stock.utilization(d.length(m), pull, 0.0);
        assert!((got / whole - (0.1 / left).powi(2)).abs() < 1e-9);
    }

    #[test]
    fn a_column_notched_evenly_along_its_length_buckles_like_the_smaller_section() {
        let site = SiteId::Creek.site();
        let stock = Stock {
            material: MaterialId::Carbon,
            section: Section::new(Shape::Bar, 100).unwrap(),
        };
        let (d, m) = single(&site, stock);
        let (depth, huge) = (0.01, 1.0e7);
        let e = Element::new(m, &d, &notch_at_middle(&d, m, depth, huge));
        let l = d.length(m);
        let props = stock.material.props();
        let b = 0.1 - 2.0 * depth;
        let squash = props.fy * b * b;
        let pe = std::f64::consts::PI.powi(2) * props.e * b.powi(4) / 12.0 / (l * l);
        let push = -0.5 * PHI_COMPRESSION * column_strength(squash, squash / pe);
        let got = e.ratio(
            End {
                n: push,
                v: 0.0,
                m: 0.0,
            },
            0.0,
            0.0,
            Phi::CODE,
        );
        assert!((got - 0.5).abs() < 1e-6, "{got}");
    }

    #[test]
    fn where_a_notch_sits_along_a_slender_column_changes_how_much_it_matters() {
        let site = SiteId::Creek.site();
        let stock = Stock {
            material: MaterialId::Carbon,
            section: Section::new(Shape::Tube, 100).unwrap(),
        };
        let (d, m) = single(&site, stock);
        let l = d.length(m);
        let push = End {
            n: -0.3 * stock.nominal_compression(l),
            v: 0.0,
            m: 0.0,
        };
        let depth = 0.6 * crate::notch::sever_depth(&stock.section);
        let at = |along: f64| {
            let notch = Notch(vec![crate::notch::Cut {
                along,
                offset: 0.0,
                depth,
                radius: 0.5,
            }]);
            Element::new(m, &d, &notch).ratio(push, 0.0, 0.0, Phi::CODE)
        };
        let whole = Element::new(m, &d, &Notch::default()).ratio(push, 0.0, 0.0, Phi::CODE);
        let (middle, end) = (at(l / 2.0), at(0.0));
        assert!(end > whole, "{end} vs {whole}");
        assert!(middle > 1.05 * end, "{middle} vs {end}");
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
