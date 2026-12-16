use std::collections::BTreeMap;

use crate::collapse::Collapse;
use crate::design::Design;
use crate::geom::{Point, segment_distance};
use crate::material::{MaterialId, Section, Shape, Stock};
use crate::notch::{Cut, Notch, sever_depth};
use crate::reference::{add_stays, braced, deck_arch};
use crate::site::{Site, SiteId};

pub const STEP: f64 = 1.0 / 60.0;
pub const FALL_DROP: f64 = 1.0;
pub const STAND_DROP: f64 = 0.3;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Charge {
    Small,
    Medium,
    Large,
}

impl Charge {
    pub const ALL: [Charge; 3] = [Charge::Small, Charge::Medium, Charge::Large];

    pub fn points(self) -> u32 {
        match self {
            Charge::Small => 1,
            Charge::Medium => 2,
            Charge::Large => 3,
        }
    }

    pub fn depth(self) -> f64 {
        match self {
            Charge::Small => SMALL_DEPTH,
            Charge::Medium => MEDIUM_DEPTH,
            Charge::Large => LARGE_DEPTH,
        }
    }

    pub fn radius(self) -> f64 {
        match self {
            Charge::Small => SMALL_RADIUS,
            Charge::Medium => MEDIUM_RADIUS,
            Charge::Large => LARGE_RADIUS,
        }
    }

    pub fn cuts(self, stock: &Stock) -> bool {
        self.depth() >= sever_depth(&stock.section) - 1e-12
    }

    pub fn needed(stock: &Stock) -> Charge {
        Charge::ALL
            .into_iter()
            .find(|c| c.cuts(stock))
            .unwrap_or(Charge::Large)
    }

    fn index(self) -> usize {
        self as usize
    }
}

pub const SMALL_RADIUS: f64 = 0.5;
pub const MEDIUM_RADIUS: f64 = 1.0;
pub const LARGE_RADIUS: f64 = 1.5;
pub const SMALL_DEPTH: f64 = 0.010;
pub const MEDIUM_DEPTH: f64 = 0.025;
pub const LARGE_DEPTH: f64 = 0.050;
pub const SNAP: f64 = 0.25;
pub const STACK_MAX: u8 = 9;

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Spot {
    Joint(usize),
    Along { member: usize, step: u32 },
}

impl Spot {
    pub fn at(self, design: &Design) -> Point {
        match self {
            Spot::Joint(j) => design.joints[j],
            Spot::Along { member, step } => {
                let m = &design.members[member];
                let t = step as f64 * SNAP / design.length(member);
                design.joints[m.a].lerp(design.joints[m.b], t)
            }
        }
    }

    pub fn on_member(design: &Design, member: usize, p: Point) -> Spot {
        let m = &design.members[member];
        let (a, b) = (design.joints[m.a], design.joints[m.b]);
        let len = design.length(member);
        let ab = b - a;
        let t = ((p.x - a.x) * ab.x + (p.y - a.y) * ab.y) / (len * len);
        let step = (t.clamp(0.0, 1.0) * len / SNAP).round() as u32;
        if step == 0 {
            Spot::Joint(m.a)
        } else if step as f64 * SNAP >= len - 1e-9 {
            Spot::Joint(m.b)
        } else {
            Spot::Along { member, step }
        }
    }

    pub fn all(design: &Design) -> Vec<Spot> {
        let mut out: Vec<Spot> = (0..design.joints.len())
            .filter(|&j| design.joint_degree(j) > 0)
            .map(Spot::Joint)
            .collect();
        for member in 0..design.members.len() {
            let len = design.length(member);
            let mut step = 1;
            while (step as f64) * SNAP < len - 1e-9 {
                out.push(Spot::Along { member, step });
                step += 1;
            }
        }
        out
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Stack([u8; 3]);

impl Stack {
    pub fn of(charge: Charge, n: u8) -> Stack {
        let mut s = Stack::default();
        s.0[charge.index()] = n;
        s
    }

    pub fn count(&self, charge: Charge) -> u8 {
        self.0[charge.index()]
    }

    pub fn add(&mut self, charge: Charge) -> bool {
        let n = &mut self.0[charge.index()];
        if *n >= STACK_MAX {
            return false;
        }
        *n += 1;
        true
    }

    pub fn remove(&mut self, charge: Charge) -> bool {
        let n = &mut self.0[charge.index()];
        if *n == 0 {
            return false;
        }
        *n -= 1;
        true
    }

    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&n| n == 0)
    }

    pub fn len(&self) -> u32 {
        self.0.iter().map(|&n| n as u32).sum()
    }

    pub fn points(&self) -> u32 {
        Charge::ALL
            .iter()
            .map(|&c| c.points() * self.count(c) as u32)
            .sum()
    }

    pub fn reach(&self) -> f64 {
        Charge::ALL
            .iter()
            .filter(|&&c| self.count(c) > 0)
            .map(|c| c.radius())
            .fold(0.0, f64::max)
    }

    pub fn depth(&self, distance: f64) -> f64 {
        Charge::ALL
            .iter()
            .filter(|&&c| self.count(c) > 0 && distance < c.radius())
            .map(|&c| c.depth() * self.count(c) as f64 * (1.0 - distance / c.radius()))
            .sum()
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    pub member: usize,
    pub depth: f64,
}

pub fn blast(design: &Design, spot: Spot, stack: &Stack) -> Vec<Hit> {
    let at = spot.at(design);
    design
        .members
        .iter()
        .enumerate()
        .filter_map(|(i, m)| {
            let d = segment_distance(at, design.joints[m.a], design.joints[m.b]);
            let depth = stack.depth(d);
            (depth > 0.0).then_some(Hit { member: i, depth })
        })
        .collect()
}

fn cut_from(design: &Design, member: usize, at: Point, charge: Charge, count: u8) -> Cut {
    let m = &design.members[member];
    let (a, b) = (design.joints[m.a], design.joints[m.b]);
    let l = design.length(member);
    let (c, s) = ((b.x - a.x) / l, (b.y - a.y) / l);
    let r = at - a;
    let along = r.x * c + r.y * s;
    Cut {
        along,
        offset: (-r.x * s + r.y * c).abs(),
        depth: charge.depth() * count as f64,
        radius: charge.radius(),
    }
}

fn notch_of(design: &Design, plan: &Plan, member: usize) -> Notch {
    let m = &design.members[member];
    let mut out = Notch::default();
    for (&spot, stack) in plan {
        let at = spot.at(design);
        let d = segment_distance(at, design.joints[m.a], design.joints[m.b]);
        for c in Charge::ALL {
            let n = stack.count(c);
            if n > 0 && d < c.radius() {
                out.0.push(cut_from(design, member, at, c, n));
            }
        }
    }
    out
}

pub fn notches(design: &Design, plan: &Plan) -> Vec<Notch> {
    (0..design.members.len())
        .map(|i| notch_of(design, plan, i))
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct Effect {
    pub cut: Vec<usize>,
    pub notches: Vec<Notch>,
}

impl Effect {
    pub fn of(design: &Design, plan: &Plan) -> Effect {
        Effect::from_notches(design, notches(design, plan))
    }

    pub fn on(design: &Design, plan: &Plan, members: &[usize]) -> Effect {
        let mut notches = vec![Notch::default(); design.members.len()];
        for &i in members {
            notches[i] = notch_of(design, plan, i);
        }
        Effect::from_notches(design, notches)
    }

    fn from_notches(design: &Design, notches: Vec<Notch>) -> Effect {
        let cut = (0..design.members.len())
            .filter(|&i| {
                !notches[i].is_empty()
                    && notches[i].severs(&design.members[i].stock.section, design.length(i))
            })
            .collect();
        Effect { cut, notches }
    }

    pub fn is_cut(&self, member: usize) -> bool {
        self.cut.contains(&member)
    }

    pub fn weakened(&self) -> Vec<usize> {
        (0..self.notches.len())
            .filter(|&m| !self.notches[m].is_empty() && !self.is_cut(m))
            .collect()
    }

    pub fn deepest(&self, design: &Design, member: usize) -> f64 {
        self.notches[member].deepest(design.length(member))
    }
}

pub fn effect(design: &Design, plan: &Plan) -> Effect {
    Effect::of(design, plan)
}

pub fn panel_drops(site: &Site, original: &[Point], now: &[Point]) -> Vec<f64> {
    (0..site.deck_count() - 1)
        .map(|i| {
            let before = original[i].lerp(original[i + 1], 0.5);
            let after = now[i].lerp(now[i + 1], 0.5);
            before.y - after.y
        })
        .collect()
}

pub fn simulate(design: &Design, site: &Site, effect: &Effect) -> Collapse {
    let mut c = Collapse::damaged(design, site, None, &effect.cut, &effect.notches);
    while !c.finished() {
        c.step(STEP);
    }
    c
}

pub type Plan = BTreeMap<Spot, Stack>;

pub fn points(plan: &Plan) -> u32 {
    plan.values().map(Stack::points).sum()
}

pub fn charges(plan: &Plan) -> u32 {
    plan.values().map(Stack::len).sum()
}

pub fn cut_members(design: &Design, plan: &Plan) -> Vec<usize> {
    effect(design, plan).cut
}

pub fn detonate(design: &Design, site: &Site, plan: &Plan) -> Collapse {
    let e = effect(design, plan);
    Collapse::damaged(design, site, None, &e.cut, &e.notches)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Goal {
    pub from: usize,
    pub to: usize,
}

impl Goal {
    pub fn everything(site: &Site) -> Goal {
        Goal {
            from: 0,
            to: site.deck_count() - 1,
        }
    }

    pub fn falls(&self, panel: usize) -> bool {
        panel >= self.from && panel < self.to
    }

    pub fn is_everything(&self, site: &Site) -> bool {
        *self == Goal::everything(site)
    }

    pub fn title(&self, site: &Site) -> &'static str {
        let n = site.deck_count() - 1;
        if self.is_everything(site) {
            "全倒"
        } else if self.from == 0 {
            "左段落下"
        } else if self.to == n {
            "右段落下"
        } else {
            "中段落下"
        }
    }

    pub fn detail(&self, site: &Site) -> String {
        let n = site.deck_count() - 1;
        let k = self.to - self.from;
        if self.is_everything(site) {
            format!("整段橋面 {n} 格都要掉進河谷。")
        } else if self.from == 0 {
            format!("左邊 {k} 格橋面掉下去，右邊 {} 格留在原位。", n - k)
        } else if self.to == n {
            format!("右邊 {k} 格橋面掉下去，左邊 {} 格留在原位。", n - k)
        } else {
            format!("中間 {k} 格橋面掉下去，兩側留在原位。")
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Verdict {
    pub drops: Vec<f64>,
    pub achieved: bool,
}

impl Verdict {
    pub fn of(goal: &Goal, site: &Site, original: &[Point], now: &[Point]) -> Verdict {
        let drops = panel_drops(site, original, now);
        let achieved = drops.iter().enumerate().all(|(i, &d)| {
            if goal.falls(i) {
                d >= FALL_DROP
            } else {
                d < STAND_DROP
            }
        });
        Verdict { drops, achieved }
    }

    pub fn fallen(&self) -> usize {
        self.drops.iter().filter(|&&d| d >= FALL_DROP).count()
    }

    pub fn misses(&self, goal: &Goal) -> (usize, usize) {
        let mut stayed = 0;
        let mut dropped = 0;
        for (i, &d) in self.drops.iter().enumerate() {
            if goal.falls(i) && d < FALL_DROP {
                stayed += 1;
            } else if !goal.falls(i) && d >= STAND_DROP {
                dropped += 1;
            }
        }
        (stayed, dropped)
    }
}

pub fn run(design: &Design, site: &Site, plan: &Plan, goal: &Goal) -> Verdict {
    let c = simulate(design, site, &effect(design, plan));
    Verdict::of(goal, site, &design.joints, c.joints())
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Level {
    pub site: SiteId,
    pub goal: Goal,
    pub par: u32,
    pub good: u32,
}

impl Level {
    pub fn of(id: SiteId) -> Level {
        let site = id.site();
        let n = site.deck_count() - 1;
        let (from, to, par) = match id {
            SiteId::Creek => (0, n, 2),
            SiteId::Valley => (0, n, 2),
            SiteId::Floodplain => (0, n, 2),
            SiteId::TwoSpan => (0, n / 2, 2),
            SiteId::Arch => (0, n, 2),
            SiteId::Stayed => (n - 3, n, 2),
        };
        Level {
            site: id,
            goal: Goal { from, to },
            par,
            good: par + 2,
        }
    }

    pub fn design(&self) -> Design {
        let mut d = geometry(self.site);
        let sizes = robust_sizes(self.site);
        assert_eq!(d.members.len(), sizes.len());
        for (m, &mm) in d.members.iter_mut().zip(sizes) {
            m.stock = Stock {
                material: MaterialId::Hsla,
                section: Section::new(Shape::Tube, mm).unwrap(),
            };
        }
        d
    }

    pub fn stars(&self, points: u32, achieved: bool) -> u8 {
        if !achieved {
            0
        } else if points <= self.par {
            3
        } else if points <= self.good {
            2
        } else {
            1
        }
    }
}

pub fn geometry(id: SiteId) -> Design {
    let site = id.site();
    match id {
        SiteId::Arch => deck_arch(&site, -1.0, Stock::DEFAULT, true),
        SiteId::Stayed => {
            let mut d = braced(&site, 4.0, Stock::DEFAULT);
            add_stays(&site, &mut d);
            d
        }
        _ => braced(&site, 4.0, Stock::DEFAULT),
    }
}

#[rustfmt::skip]
fn robust_sizes(id: SiteId) -> &'static [u16] {
    match id {
        SiteId::Creek => &[
            150, 110, 150, 110, 140, 110, 160, 200, 180, 500, 190, 320, 500, 240, 190, 320, 360, 150, 130, 320, 360, 130, 140, 320, 500, 180, 240, 190, 180, 190, 500,
        ],
        SiteId::Valley => &[
            160, 90, 140, 90, 75, 100, 130, 100, 180, 260, 190, 500, 200, 320, 500, 240, 190, 320, 280, 190, 120, 320, 280, 160, 90, 320, 280, 90, 160, 320, 300, 130, 170, 320, 450, 200, 240, 260, 190, 200, 500,
        ],
        SiteId::Floodplain => &[
            170, 100, 110, 90, 75, 65, 70, 100, 90, 90, 170, 260, 260, 340, 240, 320, 280, 240, 200, 340, 300, 240, 110, 340, 300, 160, 90, 340, 300, 150, 100, 340, 300, 90, 140, 340, 300, 90, 150, 340, 280, 150, 240, 300, 450, 200, 260, 320, 200, 260, 450,
        ],
        SiteId::TwoSpan => &[
            140, 160, 140, 150, 130, 130, 170, 100, 130, 130, 130, 150, 160, 240, 190, 240, 170, 180, 190, 240, 180, 190, 260, 320, 320, 170, 220, 150, 240, 240, 180, 180, 260, 200, 200, 140, 260, 240, 190, 240, 160, 190, 200, 300, 190, 340, 240, 260, 160, 340, 260, 190, 180, 200, 220, 160, 300, 300, 190, 200, 200,
        ],
        SiteId::Arch => &[
            80, 340, 150, 260, 190, 260, 240, 240, 320, 150, 320, 150, 240, 240, 190, 260, 150, 260, 90, 340, 40, 130, 100, 80, 65, 55, 70, 75, 100, 140, 40, 130, 340, 140, 320, 140, 240, 160, 220, 170, 200, 200, 170, 220, 160, 240, 140, 320, 140, 340, 140,
        ],
        SiteId::Stayed => &[
            100, 120, 130, 140, 320, 100, 90, 100, 150, 90, 320, 180, 100, 340, 100, 140, 170, 340, 120, 150, 160, 190, 130, 170, 160, 160, 100, 320, 140, 320, 120, 240, 140, 320, 150, 150, 100, 320, 160, 100, 100, 320, 130, 120, 160, 300, 130, 150, 140, 300, 120, 140, 190, 200, 130, 130, 320, 180, 110, 190, 120, 200, 260, 280, 280,
        ],
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    fn along_mid(design: &Design, member: usize) -> Spot {
        let m = &design.members[member];
        let mid = design.joints[m.a].lerp(design.joints[m.b], 0.5);
        Spot::on_member(design, member, mid)
    }

    fn known(id: SiteId) -> Plan {
        use Charge::*;
        use Spot::Joint;
        let spots: &[(Spot, Charge, u8)] = match id {
            SiteId::Creek => &[(Joint(0), Medium, 1)],
            SiteId::Valley => &[(Joint(0), Medium, 1)],
            SiteId::Floodplain => &[(Joint(0), Medium, 1)],
            SiteId::TwoSpan => &[(Joint(0), Medium, 1)],
            SiteId::Arch => &[(Joint(1), Small, 1), (Joint(2), Small, 1)],
            SiteId::Stayed => &[(Joint(10), Small, 1), (Joint(25), Small, 1)],
        };
        let mut plan = Plan::new();
        for &(spot, c, n) in spots {
            let s = plan.entry(spot).or_default();
            for _ in 0..n {
                s.add(c);
            }
        }
        plan
    }

    fn widest(design: &Design) -> usize {
        (0..design.members.len())
            .max_by_key(|&m| design.members[m].stock.section.size_mm)
            .unwrap()
    }

    #[test]
    fn a_charge_too_small_to_cut_a_member_notches_it_as_deep_as_the_charge() {
        let d = Level::of(SiteId::Floodplain).design();
        let small = Stack::of(Charge::Small, 1);
        let thick = (0..d.members.len())
            .filter(|&m| blast(&d, along_mid(&d, m), &small).len() == 1)
            .max_by_key(|&m| d.members[m].stock.section.size_mm)
            .unwrap();
        let wall = sever_depth(&d.members[thick].stock.section);
        assert!(!Charge::Small.cuts(&d.members[thick].stock));
        let spot = along_mid(&d, thick);
        let alone = |e: &Effect| e.notches.iter().filter(|n| !n.is_empty()).count() == 1;
        for c in Charge::ALL {
            let e = effect(&d, &Plan::from([(spot, Stack::of(c, 1))]));
            if c.cuts(&d.members[thick].stock) {
                assert!(e.is_cut(thick));
                continue;
            }
            assert!(e.cut.is_empty());
            if !alone(&e) {
                continue;
            }
            assert_eq!(e.weakened(), vec![thick]);
            let deepest = e.deepest(&d, thick);
            assert!((deepest - c.depth()).abs() < 1e-9, "{deepest}");
            assert!(deepest < wall);
        }
    }

    #[test]
    fn a_notched_member_breaks_once_what_is_left_cannot_carry_its_load() {
        let site = SiteId::Creek.site();
        let d = crate::reference::reference(SiteId::Creek);
        let crate::analysis::StaticCheck::Stable { ratios, .. } =
            crate::analysis::static_check(&d, &site, &[], &[], None)
        else {
            panic!()
        };
        let m = (0..d.members.len())
            .max_by(|&a, &b| ratios[a].total_cmp(&ratios[b]))
            .unwrap();
        let wall = sever_depth(&d.members[m].stock.section);
        let breaks = |tenths: u32| {
            let mut notches = vec![Notch::default(); d.members.len()];
            notches[m] = Notch(vec![Cut {
                along: d.length(m) / 2.0,
                offset: 0.0,
                depth: wall * tenths as f64 / 10.0,
                radius: SMALL_RADIUS,
            }]);
            let e = Effect {
                cut: vec![],
                notches,
            };
            simulate(&d, &site, &e).broken_at(m).is_some()
        };
        let first = (1..10)
            .find(|&k| breaks(k))
            .expect("a deep enough notch breaks the busiest member");
        assert!(first > 1, "a shallow notch leaves enough to carry the load");
        assert!(!breaks(first - 1));
    }

    #[test]
    fn the_effect_on_some_members_matches_the_whole_plan_there() {
        let d = Level::of(SiteId::Floodplain).design();
        let plan: Plan = Spot::all(&d)
            .into_iter()
            .step_by(11)
            .map(|s| (s, Stack::of(Charge::Small, 1)))
            .collect();
        let whole = effect(&d, &plan);
        let some: Vec<usize> = (0..d.members.len()).step_by(3).collect();
        let part = Effect::on(&d, &plan, &some);
        for m in 0..d.members.len() {
            if some.contains(&m) {
                assert_eq!(part.notches[m], whole.notches[m]);
                assert_eq!(part.is_cut(m), whole.is_cut(m));
            } else {
                assert!(part.notches[m].is_empty() && !part.is_cut(m));
            }
        }
        assert!(!whole.cut.is_empty() && !whole.weakened().is_empty());
    }

    #[test]
    fn two_charges_close_together_deepen_the_same_cut() {
        let d = Level::of(SiteId::Floodplain).design();
        let m = (0..d.members.len())
            .find(|&m| {
                let w = sever_depth(&d.members[m].stock.section);
                w > SMALL_DEPTH && w <= 1.5 * SMALL_DEPTH
            })
            .expect("a member a small charge cannot quite sever");
        let Spot::Along { step, .. } = along_mid(&d, m) else {
            panic!()
        };
        let one = Spot::Along { member: m, step };
        let two = Spot::Along {
            member: m,
            step: step + 1,
        };
        let small = Stack::of(Charge::Small, 1);
        let alone = effect(&d, &Plan::from([(one, small)]));
        assert!(!alone.is_cut(m));
        let pair = effect(&d, &Plan::from([(one, small), (two, small)]));
        let deepest = pair.deepest(&d, m);
        let want = SMALL_DEPTH * (2.0 - SNAP / SMALL_RADIUS);
        assert!((deepest - want).abs() < 1e-9, "{deepest} vs {want}");
        assert!(pair.is_cut(m));
    }

    #[test]
    fn stacked_charges_add_up_to_cut_a_member_one_of_them_cannot() {
        let d = Level::of(SiteId::Floodplain).design();
        let m = widest(&d);
        let width = sever_depth(&d.members[m].stock.section);
        let need = (width / SMALL_DEPTH - 1e-9).ceil() as u8;
        assert!(need >= 2);
        let spot = along_mid(&d, m);
        let short = Plan::from([(spot, Stack::of(Charge::Small, need - 1))]);
        assert!(!cut_members(&d, &short).contains(&m));
        let enough = Plan::from([(spot, Stack::of(Charge::Small, need))]);
        assert!(cut_members(&d, &enough).contains(&m));
    }

    #[test]
    fn a_charge_on_a_joint_reaches_every_member_that_meets_there() {
        let d = Level::of(SiteId::Creek).design();
        let j = (0..d.joints.len())
            .max_by_key(|&j| d.joint_degree(j))
            .unwrap();
        let p = Plan::from([(Spot::Joint(j), Stack::of(Charge::Large, 1))]);
        let meet: BTreeSet<usize> = (0..d.members.len())
            .filter(|&m| d.members[m].a == j || d.members[m].b == j)
            .collect();
        let cut: BTreeSet<usize> = cut_members(&d, &p).into_iter().collect();
        assert!(meet.len() >= 3);
        assert!(meet.is_subset(&cut), "{meet:?} not within {cut:?}");
    }

    #[test]
    fn a_charge_beside_a_member_cuts_less_the_farther_it_sits() {
        let d = Level::of(SiteId::Creek).design();
        let chord = (0..d.members.len())
            .find(|&m| {
                let (a, b) = (d.joints[d.members[m].a], d.joints[d.members[m].b]);
                a.y == 0.0 && b.y == 0.0
            })
            .unwrap();
        let m = &d.members[chord];
        let mid = d.joints[m.a].lerp(d.joints[m.b], 0.5);
        let at = |y: f64| cut_from(&d, chord, Point::new(mid.x, y), Charge::Large, 1);
        let (above, below) = (at(0.5), at(-0.5));
        assert_eq!(above, below);
        assert!((above.offset - 0.5).abs() < 1e-12);
        assert!(
            (above.depth_at(above.along) - LARGE_DEPTH * (1.0 - 0.5 / LARGE_RADIUS)).abs() < 1e-12
        );
    }

    #[test]
    fn where_a_charge_sits_along_a_member_changes_what_it_reaches() {
        let d = Level::of(SiteId::Creek).design();
        let m = (0..d.members.len())
            .find(|&m| d.joints[d.members[m].a].y == 0.0 && d.joints[d.members[m].b].y == 0.0)
            .unwrap();
        let big = Stack::of(Charge::Small, 1);
        let reached =
            |spot| -> BTreeSet<usize> { blast(&d, spot, &big).iter().map(|h| h.member).collect() };
        let mid = reached(along_mid(&d, m));
        let end = reached(Spot::Along { member: m, step: 1 });
        assert_eq!(mid, BTreeSet::from([m]), "mid-member hits only that member");
        assert!(
            end.len() > 1,
            "near a joint the blast reaches its neighbours"
        );
    }

    #[test]
    fn a_spot_at_either_end_of_a_member_is_that_joint() {
        let d = Level::of(SiteId::Creek).design();
        let m = &d.members[3];
        assert_eq!(Spot::on_member(&d, 3, d.joints[m.a]), Spot::Joint(m.a));
        assert_eq!(Spot::on_member(&d, 3, d.joints[m.b]), Spot::Joint(m.b));
        for spot in Spot::all(&d) {
            if let Spot::Along { member, .. } = spot {
                assert_eq!(Spot::on_member(&d, member, spot.at(&d)), spot);
            }
        }
    }

    #[test]
    fn a_stack_counts_points_and_stops_at_its_cap() {
        let mut s = Stack::default();
        assert!(s.is_empty());
        s.add(Charge::Small);
        s.add(Charge::Small);
        s.add(Charge::Large);
        assert_eq!((s.len(), s.points()), (3, 5));
        assert_eq!(s.reach(), LARGE_RADIUS);
        assert!((s.depth(0.0) - (2.0 * SMALL_DEPTH + LARGE_DEPTH)).abs() < 1e-12);
        assert!(s.remove(Charge::Large));
        let half = 2.0 * SMALL_DEPTH * (1.0 - 0.25 / SMALL_RADIUS);
        assert!((s.depth(0.25) - half).abs() < 1e-12);
        assert_eq!(s.depth(SMALL_RADIUS), 0.0);
        assert!(!s.remove(Charge::Medium));
        let mut full = Stack::of(Charge::Medium, STACK_MAX);
        assert!(!full.add(Charge::Medium));
    }

    #[test]
    fn needed_is_the_smallest_charge_that_cuts() {
        for id in SiteId::ALL {
            for m in &Level::of(id).design().members {
                let need = Charge::needed(&m.stock);
                assert!(need.cuts(&m.stock));
                assert!(
                    Charge::ALL
                        .iter()
                        .filter(|c| **c < need)
                        .all(|c| !c.cuts(&m.stock))
                );
            }
        }
    }

    #[test]
    fn every_level_is_won_with_three_stars_by_its_known_cheapest_plan() {
        for id in SiteId::ALL {
            let level = Level::of(id);
            let d = level.design();
            let p = known(id);
            assert_eq!(points(&p), level.par, "{id:?}");
            let v = run(&d, &id.site(), &p, &level.goal);
            assert!(v.achieved, "{id:?}: drops {:?}", v.drops);
            assert_eq!(level.stars(points(&p), v.achieved), 3);
        }
    }

    #[test]
    fn falling_short_of_the_known_plan_does_not_win() {
        for id in SiteId::ALL {
            let level = Level::of(id);
            let d = level.design();
            let site = id.site();
            let full = known(id);
            for (&spot, stack) in &full {
                for c in Charge::ALL.into_iter().filter(|&c| stack.count(c) > 0) {
                    let mut weaker = full.clone();
                    let s = weaker.get_mut(&spot).unwrap();
                    s.remove(c);
                    if let Some(smaller) = Charge::ALL.into_iter().rfind(|x| *x < c) {
                        s.add(smaller);
                    }
                    if s.is_empty() {
                        weaker.remove(&spot);
                    }
                    let v = run(&d, &site, &weaker, &level.goal);
                    assert!(!v.achieved, "{id:?}: weakening {spot:?} still wins");
                    assert_eq!(level.stars(points(&weaker), v.achieved), 0);
                }
            }
        }
    }

    #[test]
    fn dropping_more_than_the_goal_asks_is_a_miss() {
        let level = Level::of(SiteId::Stayed);
        let site = SiteId::Stayed.site();
        let d = level.design();
        let p = known(SiteId::Stayed);
        let wider = (0..d.joints.len()).find_map(|j| {
            let mut q = p.clone();
            q.insert(Spot::Joint(j), Stack::of(Charge::Large, 1));
            let v = run(&d, &site, &q, &level.goal);
            let (stayed, dropped) = v.misses(&level.goal);
            (stayed == 0 && dropped > 0).then_some(v)
        });
        let v = wider.expect("some extra charge drops a panel that should stay");
        assert!(!v.achieved, "the panels that should stay are a miss");
    }

    #[test]
    fn without_charges_every_level_bridge_stands_still() {
        for id in SiteId::ALL {
            let level = Level::of(id);
            let v = run(&level.design(), &id.site(), &Plan::new(), &level.goal);
            assert!(!v.achieved);
            assert!(
                v.drops.iter().all(|d| d.abs() < STAND_DROP),
                "{id:?}: {:?}",
                v.drops
            );
            let d = level.design();
            let c = simulate(&d, &id.site(), &effect(&d, &Plan::new()));
            assert!(
                (0..d.members.len()).all(|m| c.broken_at(m).is_none()),
                "{id:?}"
            );
        }
    }

    #[test]
    fn stars_follow_par_then_par_plus_two() {
        let level = Level::of(SiteId::Creek);
        assert_eq!(level.stars(level.par, false), 0);
        assert_eq!(level.stars(level.par, true), 3);
        assert_eq!(level.stars(level.par + 2, true), 2);
        assert_eq!(level.stars(level.par + 3, true), 1);
    }

    #[test]
    fn goals_describe_themselves_by_where_the_deck_falls() {
        let site = SiteId::TwoSpan.site();
        assert_eq!(Goal::everything(&site).title(&site), "全倒");
        assert_eq!(Level::of(SiteId::TwoSpan).goal.title(&site), "左段落下");
        let stayed = SiteId::Stayed.site();
        assert_eq!(Level::of(SiteId::Stayed).goal.title(&stayed), "右段落下");
    }

    type Action = (Spot, Charge);

    fn actions(design: &Design) -> Vec<Action> {
        let mut spots: Vec<Spot> = (0..design.joints.len())
            .filter(|&j| design.joint_degree(j) > 0)
            .map(Spot::Joint)
            .chain((0..design.members.len()).map(|m| along_mid(design, m)))
            .collect();
        spots.sort();
        spots.dedup();
        spots
            .into_iter()
            .flat_map(|s| Charge::ALL.map(|c| (s, c)))
            .collect()
    }

    fn combos(acts: &[Action], cost: u32) -> Vec<Vec<usize>> {
        fn go(
            acts: &[Action],
            from: usize,
            left: u32,
            now: &mut Vec<usize>,
            out: &mut Vec<Vec<usize>>,
        ) {
            if left == 0 {
                out.push(now.clone());
                return;
            }
            for i in from..acts.len() {
                let c = acts[i].1.points();
                if c <= left {
                    now.push(i);
                    go(acts, i, left - c, now, out);
                    now.pop();
                }
            }
        }
        let mut out = Vec::new();
        go(acts, 0, cost, &mut Vec::new(), &mut out);
        out
    }

    fn plan_of(acts: &[Action], how: &[usize]) -> Plan {
        let mut plan = Plan::new();
        for &i in how {
            plan.entry(acts[i].0).or_default().add(acts[i].1);
        }
        plan
    }

    fn wins(design: &Design, site: &Site, goal: &Goal, plans: &[Plan]) -> Vec<bool> {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let next = AtomicUsize::new(0);
        let mut out = vec![false; plans.len()];
        let found: Vec<Vec<(usize, bool)>> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|_| {
                    s.spawn(|| {
                        let mut mine = Vec::new();
                        loop {
                            let i = next.fetch_add(1, Ordering::Relaxed);
                            let Some(p) = plans.get(i) else { break };
                            mine.push((i, run(design, site, p, goal).achieved));
                        }
                        mine
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        for (i, w) in found.into_iter().flatten() {
            out[i] = w;
        }
        out
    }

    fn describe(plan: &Plan) -> String {
        let parts: Vec<String> = plan
            .iter()
            .map(|(spot, st)| {
                let marks: Vec<String> = Charge::ALL
                    .iter()
                    .filter(|&&c| st.count(c) > 0)
                    .map(|&c| format!("{:?}x{}", c, st.count(c)))
                    .collect();
                format!("{spot:?}:{}", marks.join("+"))
            })
            .collect();
        parts.join(" + ")
    }

    #[test]
    #[ignore = "exhaustive search: cargo test --release -p critical-core cheapest_plans -- --ignored --nocapture"]
    fn cheapest_plans() {
        let budget: u32 = std::env::var("BUDGET")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3);
        println!(
            "depth/radius: small {SMALL_DEPTH}/{SMALL_RADIUS}, medium {MEDIUM_DEPTH}/{MEDIUM_RADIUS}, \
             large {LARGE_DEPTH}/{LARGE_RADIUS} m; joints and member midpoints; budget {budget}"
        );
        let mut mins = Vec::new();
        for id in SiteId::ALL {
            let t0 = std::time::Instant::now();
            let level = Level::of(id);
            let site = id.site();
            let d = level.design();
            let acts = actions(&d);
            println!(
                "{id:?} {} [{}, {}) of {} panels; {} actions",
                level.goal.title(&site),
                level.goal.from,
                level.goal.to,
                site.deck_count() - 1,
                acts.len()
            );
            let mut min = None;
            let mut first = None;
            for cost in 1..=budget {
                let plans: Vec<Plan> = combos(&acts, cost)
                    .iter()
                    .map(|how| plan_of(&acts, how))
                    .collect();
                let won = wins(&d, &site, &level.goal, &plans);
                let mut found: Vec<&Plan> = plans
                    .iter()
                    .zip(&won)
                    .filter(|(_, w)| **w)
                    .map(|(p, _)| p)
                    .collect();
                found.sort();
                let shown: Vec<String> = found.iter().take(3).map(|p| describe(p)).collect();
                println!(
                    "  {cost} pt: {} of {} plans win  {}  ({:.1} s)",
                    found.len(),
                    plans.len(),
                    shown.join("  |  "),
                    t0.elapsed().as_secs_f64()
                );
                if let Some(p) = found.first() {
                    min = Some(cost);
                    first = Some((*p).clone());
                    break;
                }
            }
            if let Some(mut plan) = first {
                for extra in 1..=2 {
                    let tries: Vec<Plan> = acts
                        .iter()
                        .filter(|a| a.1 == Charge::Small)
                        .map(|a| {
                            let mut p = plan.clone();
                            p.entry(a.0).or_default().add(Charge::Small);
                            p
                        })
                        .collect();
                    let won = wins(&d, &site, &level.goal, &tries);
                    let more = tries.into_iter().zip(won).find(|(_, w)| *w).map(|(p, _)| p);
                    println!(
                        "  +{extra} pt still wins: {}",
                        more.as_ref().map_or("none".into(), describe)
                    );
                    assert!(more.is_some(), "{id:?}: no win at min + {extra}");
                    plan = more.unwrap();
                }
            }
            println!("  {:.1} s", t0.elapsed().as_secs_f64());
            mins.push((id, min, level.par));
        }
        for (id, min, par) in mins {
            assert_eq!(min, Some(par), "{id:?}: par must be the cheapest win");
        }
    }

    fn single_charge_failures(design: &Design, site: &Site) -> Vec<(Spot, Vec<usize>, bool)> {
        let spots = Spot::all(design);
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let chunk = spots.len().div_ceil(threads).max(1);
        std::thread::scope(|s| {
            spots
                .chunks(chunk)
                .map(|part| {
                    s.spawn(move || {
                        part.iter()
                            .filter_map(|&spot| {
                                let e = effect(
                                    design,
                                    &Plan::from([(spot, Stack::of(Charge::Small, 1))]),
                                );
                                let c = simulate(design, site, &e);
                                let drops = panel_drops(site, &design.joints, c.joints());
                                if drops.iter().all(|&d| d < STAND_DROP) {
                                    return None;
                                }
                                let first = (0..design.members.len())
                                    .filter(|&m| !e.is_cut(m))
                                    .filter_map(|m| c.broken_at(m))
                                    .fold(f64::INFINITY, f64::min);
                                let broke: Vec<usize> = (0..design.members.len())
                                    .filter(|&m| {
                                        !e.is_cut(m)
                                            && c.broken_at(m).is_some_and(|t| t <= first + 1e-9)
                                    })
                                    .collect();
                                Some(if broke.is_empty() {
                                    (spot, e.cut, true)
                                } else {
                                    (spot, broke, false)
                                })
                            })
                            .collect::<Vec<_>>()
                    })
                })
                .collect::<Vec<_>>()
                .into_iter()
                .flat_map(|h| h.join().unwrap())
                .collect()
        })
    }

    #[test]
    #[ignore = "slow: every spot of every level, cargo test --release -p critical-core single_small -- --ignored"]
    fn no_single_small_charge_brings_a_level_down() {
        for id in SiteId::ALL {
            let d = Level::of(id).design();
            let failures = single_charge_failures(&d, &id.site());
            assert!(
                failures.is_empty(),
                "{id:?}: {:?}",
                &failures[..failures.len().min(5)]
            );
        }
    }

    #[test]
    fn every_level_bridge_passes_the_code_check() {
        for id in SiteId::ALL {
            let site = id.site();
            assert!(
                crate::analysis::Analysis::run(&Level::of(id).design(), &site).passed(),
                "{id:?}"
            );
        }
    }

    #[test]
    #[ignore = "regenerates robust_sizes: SITES=creek,valley cargo test --release -p critical-core size_levels -- --ignored --nocapture"]
    fn size_levels_for_robustness() {
        use crate::material::SIZES_MM;
        let ids: Vec<SiteId> = std::env::var("SITES").map_or(SiteId::ALL.to_vec(), |v| {
            SiteId::ALL
                .into_iter()
                .filter(|id| v.contains(id.key()))
                .collect()
        });
        for id in ids {
            let site = id.site();
            let mut d =
                crate::reference::auto_size(&geometry(id), &site, MaterialId::Hsla, Shape::Tube)
                    .expect("level geometry can be sized");
            for round in 0.. {
                let f = single_charge_failures(&d, &site);
                let cost = crate::cost::Cost::of(&d, &site).total;
                println!(
                    "{id:?} round {round}: {} spots fall, cost {cost:.0}",
                    f.len()
                );
                if f.is_empty() {
                    break;
                }
                let mut bump = vec![false; d.members.len()];
                for (_, ms, _) in &f {
                    for &m in ms {
                        bump[m] = true;
                    }
                }
                for (m, b) in bump.into_iter().enumerate() {
                    let i = d.members[m].stock.section.size_index();
                    if b && i + 1 < SIZES_MM.len() {
                        d.members[m].stock.section =
                            Section::new(Shape::Tube, SIZES_MM[i + 1]).unwrap();
                    }
                }
            }
            assert!(crate::analysis::Analysis::run(&d, &site).passed());
            let sizes: Vec<String> = d
                .members
                .iter()
                .map(|m| m.stock.section.size_mm.to_string())
                .collect();
            println!("SiteId::{id:?} => &[{}],", sizes.join(", "));
        }
    }
}
