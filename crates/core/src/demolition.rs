use std::collections::BTreeMap;

use crate::collapse::Collapse;
use crate::design::Design;
use crate::geom::Point;
use crate::material::Stock;
use crate::reference::reference;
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

    pub fn limit(self) -> f64 {
        match self {
            Charge::Small => 350.0,
            Charge::Medium => 800.0,
            Charge::Large => f64::INFINITY,
        }
    }

    pub fn cuts(self, stock: &Stock) -> bool {
        stock.tension_capacity() <= self.limit()
    }

    pub fn needed(stock: &Stock) -> Charge {
        Charge::ALL
            .into_iter()
            .find(|c| c.cuts(stock))
            .unwrap_or(Charge::Large)
    }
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

pub fn simulate(design: &Design, site: &Site, cut: &[usize]) -> Collapse {
    let mut c = Collapse::new(design, site, None, cut);
    while !c.finished() {
        c.step(STEP);
    }
    c
}

pub type Plan = BTreeMap<usize, Charge>;

pub fn points(plan: &Plan) -> u32 {
    plan.values().map(|c| c.points()).sum()
}

pub fn cut_members(design: &Design, plan: &Plan) -> Vec<usize> {
    plan.iter()
        .filter(|&(&m, c)| design.members.get(m).is_some_and(|x| c.cuts(&x.stock)))
        .map(|(&m, _)| m)
        .collect()
}

pub fn detonate(design: &Design, site: &Site, plan: &Plan) -> Collapse {
    Collapse::new(design, site, None, &cut_members(design, plan))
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
    let c = simulate(design, site, &cut_members(design, plan));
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
            SiteId::Floodplain => (0, n, 3),
            SiteId::TwoSpan => (0, n / 2, 4),
            SiteId::Arch => (0, n, 3),
            SiteId::Stayed => (n - 3, n, 3),
        };
        Level {
            site: id,
            goal: Goal { from, to },
            par,
            good: par + 2,
        }
    }

    pub fn design(&self) -> Design {
        reference(self.site)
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

#[cfg(test)]
mod tests {
    use super::*;

    fn plan(charges: &[(usize, Charge)]) -> Plan {
        charges.iter().copied().collect()
    }

    fn known(id: SiteId) -> Plan {
        use Charge::*;
        plan(match id {
            SiteId::Creek => &[(0, Small), (15, Small)],
            SiteId::Valley => &[(16, Medium)],
            SiteId::Floodplain => &[(2, Large)],
            SiteId::TwoSpan => &[(3, Small), (9, Small), (16, Medium)],
            SiteId::Arch => &[(20, Small), (23, Medium)],
            SiteId::Stayed => &[(28, Small), (48, Medium)],
        })
    }

    fn strongest(design: &Design) -> usize {
        (0..design.members.len())
            .max_by(|&a, &b| {
                let t = |m: usize| design.members[m].stock.tension_capacity();
                t(a).total_cmp(&t(b))
            })
            .unwrap()
    }

    #[test]
    fn a_charge_too_small_for_a_member_leaves_it_standing() {
        let level = Level::of(SiteId::Valley);
        let d = level.design();
        let site = SiteId::Valley.site();
        let thick = strongest(&d);
        let stock = d.members[thick].stock;
        assert!(stock.tension_capacity() > Charge::Medium.limit());
        assert!(!Charge::Small.cuts(&stock) && !Charge::Medium.cuts(&stock));
        assert_eq!(Charge::needed(&stock), Charge::Large);
        for c in [Charge::Small, Charge::Medium] {
            let p = plan(&[(thick, c)]);
            assert!(cut_members(&d, &p).is_empty());
            let v = run(&d, &site, &p, &level.goal);
            assert!(
                !v.achieved,
                "a {c:?} charge on #{thick} must not drop the deck"
            );
            assert_eq!(v.fallen(), 0);
        }
        let v = run(&d, &site, &plan(&[(thick, Charge::Large)]), &level.goal);
        assert!(v.fallen() > 0, "a large charge cuts the same member");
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
            assert_eq!(
                cut_members(&d, &p).len(),
                p.len(),
                "{id:?}: every charge cuts"
            );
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
            for (&m, &c) in &full {
                let mut weaker = full.clone();
                weaker.remove(&m);
                if let Some(smaller) = Charge::ALL.into_iter().rfind(|x| *x < c) {
                    weaker.insert(m, smaller);
                }
                let v = run(&d, &site, &weaker, &level.goal);
                assert!(!v.achieved, "{id:?}: weakening #{m} still wins: {weaker:?}");
                assert_eq!(level.stars(points(&weaker), v.achieved), 0);
            }
        }
    }

    #[test]
    fn dropping_more_than_the_goal_asks_is_a_miss() {
        let level = Level::of(SiteId::Stayed);
        let site = SiteId::Stayed.site();
        let d = level.design();
        let mut p = known(SiteId::Stayed);
        let everything = Goal::everything(&site);
        let mut extra = None;
        for m in 0..d.members.len() {
            p.insert(m, Charge::Large);
            if run(&d, &site, &p, &everything).achieved {
                extra = Some(m);
                break;
            }
            p.remove(&m);
        }
        assert!(
            extra.is_some(),
            "some extra charge brings the whole deck down"
        );
        let v = run(&d, &site, &p, &level.goal);
        assert!(!v.achieved);
        let (stayed, dropped) = v.misses(&level.goal);
        assert_eq!(stayed, 0);
        assert!(
            dropped > 0,
            "the panels that should stay are counted as a miss"
        );
    }

    #[test]
    fn without_charges_every_level_bridge_stands_still() {
        for id in SiteId::ALL {
            let level = Level::of(id);
            let v = run(&level.design(), &id.site(), &Plan::new(), &level.goal);
            assert!(!v.achieved);
            assert!(v.drops.iter().all(|d| d.abs() < 1e-9), "{id:?}");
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

    fn walk(
        costs: &[u32],
        budget: u32,
        start: usize,
        cur: &mut Vec<usize>,
        f: &mut dyn FnMut(&[usize]),
    ) {
        if budget == 0 {
            f(cur);
            return;
        }
        for m in start..costs.len() {
            if costs[m] <= budget {
                cur.push(m);
                walk(costs, budget - costs[m], m + 1, cur, f);
                cur.pop();
            }
        }
    }

    fn winners(
        design: &Design,
        site: &Site,
        goal: &Goal,
        costs: &[u32],
        budget: u32,
    ) -> (Vec<Vec<usize>>, usize) {
        let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
        let parts: Vec<(Vec<Vec<usize>>, usize)> = std::thread::scope(|s| {
            let handles: Vec<_> = (0..threads)
                .map(|tid| {
                    s.spawn(move || {
                        let mut found = Vec::new();
                        let mut tried = 0;
                        for first in (tid..costs.len()).step_by(threads) {
                            if costs[first] > budget {
                                continue;
                            }
                            walk(
                                costs,
                                budget - costs[first],
                                first + 1,
                                &mut vec![first],
                                &mut |cut| {
                                    tried += 1;
                                    let c = simulate(design, site, cut);
                                    if Verdict::of(goal, site, &design.joints, c.joints()).achieved
                                    {
                                        found.push(cut.to_vec());
                                    }
                                },
                            );
                        }
                        (found, tried)
                    })
                })
                .collect();
            handles.into_iter().map(|h| h.join().unwrap()).collect()
        });
        let tried = parts.iter().map(|p| p.1).sum();
        let mut found: Vec<Vec<usize>> = parts.into_iter().flat_map(|p| p.0).collect();
        found.sort();
        (found, tried)
    }

    #[test]
    #[ignore = "exhaustive search: cargo test --release -p critical-core cheapest_plans -- --ignored --nocapture"]
    fn cheapest_plans() {
        println!(
            "charges: small <= {} kN, medium <= {} kN, large cuts anything",
            Charge::Small.limit(),
            Charge::Medium.limit()
        );
        for id in SiteId::ALL {
            let level = Level::of(id);
            let site = id.site();
            let d = level.design();
            let costs: Vec<u32> = d
                .members
                .iter()
                .map(|m| Charge::needed(&m.stock).points())
                .collect();
            let count = |p: u32| costs.iter().filter(|&&c| c == p).count();
            println!(
                "{id:?} {} [{}, {}) of {} panels; members {} (small {}, medium {}, large {})",
                level.goal.title(&site),
                level.goal.from,
                level.goal.to,
                site.deck_count() - 1,
                d.members.len(),
                count(1),
                count(2),
                count(3)
            );
            let mut min = None;
            for budget in 1..=level.good {
                let (found, tried) = winners(&d, &site, &level.goal, &costs, budget);
                let shown: Vec<String> = found
                    .iter()
                    .take(8)
                    .map(|cut| {
                        let parts: Vec<String> = cut
                            .iter()
                            .map(|&m| format!("#{}{:?}", m, Charge::needed(&d.members[m].stock)))
                            .collect();
                        parts.join("+")
                    })
                    .collect();
                println!(
                    "  {budget} pt: {} of {tried} placements win  {}",
                    found.len(),
                    shown.join("  ")
                );
                if min.is_none() && !found.is_empty() {
                    min = Some(budget);
                }
            }
            assert_eq!(min, Some(level.par), "{id:?}: par must be the cheapest win");
        }
    }
}
