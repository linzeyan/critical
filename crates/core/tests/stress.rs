//! Load tests for every core feature at the size limits.
//! cargo test --release -p critical-core --test stress -- --ignored --nocapture --test-threads 1

use std::time::{Duration, Instant};

use critical_core::demolition::{self, Charge, Level, Plan, STACK_MAX, Spot, Stack};
use critical_core::design::{MAX_JOINTS, MAX_MEMBERS};
use critical_core::reference::{at_the_limit, reference};
use critical_core::session::Session;
use critical_core::store::Store;
use critical_core::{Analysis, Collapse, Cost, Design, SiteId, Stock, share};

fn rss_mb() -> f64 {
    let out = std::process::Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .unwrap();
    String::from_utf8_lossy(&out.stdout)
        .trim()
        .parse::<f64>()
        .unwrap_or(0.0)
        / 1024.0
}

struct Times(Vec<Duration>);

impl Times {
    fn report(&self, label: &str) {
        let mut v: Vec<f64> = self.0.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
        v.sort_by(f64::total_cmp);
        let n = v.len();
        let mean = v.iter().sum::<f64>() / n as f64;
        let p99 = v[((n as f64 * 0.99) as usize).min(n - 1)];
        println!(
            "{label}: n {n}, mean {mean:.3} ms, p99 {p99:.3} ms, max {:.3} ms, total {:.1} ms",
            v[n - 1],
            v.iter().sum::<f64>()
        );
    }
}

fn timed<T>(times: &mut Vec<Duration>, f: impl FnOnce() -> T) -> T {
    let t = Instant::now();
    let out = f();
    times.push(t.elapsed());
    out
}

fn biggest() -> (Design, critical_core::Site) {
    (
        critical_core::reference::at_the_limit(),
        SiteId::TwoSpan.site(),
    )
}

#[test]
#[ignore = "load test"]
fn editing_up_to_the_limit_reanalyses_every_edit() {
    let (target, site) = biggest();
    let mut d = Design::new(&site);
    let mut edits = Vec::new();
    let mut undo: Vec<Design> = Vec::new();
    for &p in &target.joints[site.fixed.len()..] {
        undo.push(d.clone());
        timed(&mut edits, || {
            d.add_joint(&site, p).unwrap();
            (
                Analysis::run(&d, &site),
                Cost::of(&d, &site),
                share::encode(&d),
            )
        });
    }
    for m in &target.members {
        undo.push(d.clone());
        timed(&mut edits, || {
            d.add_member(m.a, m.b, m.stock).unwrap();
            (
                Analysis::run(&d, &site),
                Cost::of(&d, &site),
                share::encode(&d),
            )
        });
    }
    println!(
        "joints {} / {MAX_JOINTS}, members {} / {MAX_MEMBERS}, rss {:.0} MB",
        d.joints.len(),
        d.members.len(),
        rss_mb()
    );
    Times(edits).report("edit + Analysis::run + Cost::of + encode");
}

#[test]
#[ignore = "load test"]
fn analysis_cost_and_sharing_at_the_limit() {
    let (d, site) = biggest();
    let mut runs = Vec::new();
    for _ in 0..20 {
        timed(&mut runs, || Analysis::run(&d, &site));
    }
    Times(runs).report(&format!(
        "Analysis::run ({} joints, {} members)",
        d.joints.len(),
        d.members.len()
    ));
    let mut costs = Vec::new();
    for _ in 0..200 {
        timed(&mut costs, || Cost::of(&d, &site));
    }
    Times(costs).report("Cost::of");
    let code = share::encode(&d);
    let mut coding = Vec::new();
    for _ in 0..200 {
        timed(&mut coding, || share::decode(&share::encode(&d)).unwrap());
    }
    Times(coding).report(&format!("encode + decode ({} chars)", code.len()));
    println!("rss {:.0} MB", rss_mb());
}

fn frames(label: &str, mut c: Collapse) {
    let mut times = Vec::new();
    let mut n = 0;
    while !c.finished() && n < 60 * 8 {
        timed(&mut times, || c.step(1.0 / 60.0));
        n += 1;
    }
    Times(times).report(&format!(
        "{label}: frames of 1/60 s, outcome {:?}",
        c.outcome()
    ));
}

#[test]
#[ignore = "load test"]
fn a_failing_test_run_at_the_limit_plays_its_collapse() {
    let (d, site) = biggest();
    let a = Analysis::run(&d, &site);
    let failing: Vec<usize> = (0..d.members.len())
        .filter(|&m| a.members[m].ratio > 1.0)
        .collect();
    println!("failing members {}", failing.len());
    let mut build = Vec::new();
    let c = timed(&mut build, || {
        Collapse::new(&d, &site, Some(20.0), &failing)
    });
    Times(build).report("Collapse::new");
    frames("biggest design", c);
    for id in SiteId::ALL {
        let site = id.site();
        let r = critical_core::reference::reference(id);
        let mut middle = vec![
            (0..r.members.len())
                .min_by(|&a, &b| {
                    let mid =
                        |m: usize| r.joints[r.members[m].a].lerp(r.joints[r.members[m].b], 0.5);
                    (mid(a).x - site.span / 2.0)
                        .abs()
                        .total_cmp(&(mid(b).x - site.span / 2.0).abs())
                })
                .unwrap(),
        ];
        middle.sort();
        frames(
            &format!("{id:?} reference, one member gone"),
            Collapse::new(&r, &site, None, &middle),
        );
    }
    println!("rss {:.0} MB", rss_mb());
}

#[test]
#[ignore = "load test"]
fn demolition_with_a_charge_on_every_spot() {
    for id in SiteId::ALL {
        let level = Level::of(id);
        let site = id.site();
        let d = level.design();
        let spots = Spot::all(&d);
        for (label, stack) in [
            ("small", Stack::of(Charge::Small, 1)),
            ("full large", Stack::of(Charge::Large, STACK_MAX)),
        ] {
            let plan: Plan = spots.iter().map(|&s| (s, stack)).collect();
            let mut t = Vec::new();
            let e = timed(&mut t, || demolition::effect(&d, &plan));
            Times(t).report(&format!(
                "{id:?} {label} on all {} spots: effect (cut {}, notched {})",
                spots.len(),
                e.cut.len(),
                e.weakened().len()
            ));
            let mut b = Vec::new();
            let c = timed(&mut b, || {
                Collapse::damaged(&d, &site, None, &e.cut, &e.notches)
            });
            Times(b).report("  Collapse::damaged");
            frames("  playback", c);
        }
        let mut one = Vec::new();
        for &s in spots.iter().take(200) {
            let plan = Plan::from([(s, Stack::of(Charge::Small, 1))]);
            timed(&mut one, || demolition::effect(&d, &plan));
        }
        Times(one).report(&format!("{id:?} effect of one charge"));
    }
    println!("rss {:.0} MB", rss_mb());
}

#[test]
#[ignore = "load test"]
fn level_plays_and_notched_members_per_frame() {
    for id in SiteId::ALL {
        let level = Level::of(id);
        let site = id.site();
        let d = level.design();
        let spots = Spot::all(&d);
        let plan: Plan = spots
            .iter()
            .step_by(7)
            .map(|&s| (s, Stack::of(Charge::Small, 1)))
            .collect();
        let e = demolition::effect(&d, &plan);
        println!(
            "{id:?}: {} charges, cut {}, notched {}",
            plan.len(),
            e.cut.len(),
            e.weakened().len()
        );
        let mut b = Vec::new();
        let c = timed(&mut b, || {
            Collapse::damaged(&d, &site, None, &e.cut, &e.notches)
        });
        Times(b).report("  Collapse::damaged");
        frames("  playback", c);
    }
}

#[test]
#[ignore = "load test"]
fn memory_stays_flat_over_repeated_work() {
    let (d, site) = biggest();
    let start = rss_mb();
    for round in 1..=5 {
        for _ in 0..40 {
            std::hint::black_box(Analysis::run(&d, &site));
        }
        for id in SiteId::ALL {
            let level = Level::of(id);
            let ld = level.design();
            let plan = Plan::from([(Spot::Joint(0), Stack::of(Charge::Medium, 1))]);
            std::hint::black_box(demolition::run(&ld, &id.site(), &plan, &level.goal));
        }
        println!(
            "round {round}: rss {:.0} MB (start {start:.0} MB)",
            rss_mb()
        );
    }
}

#[test]
#[ignore = "load test"]
fn sandbox_of_thick_bars_notched_everywhere() {
    use critical_core::{MaterialId, Section, Shape};
    for id in [SiteId::Creek, SiteId::Stayed] {
        let site = id.site();
        let mut d = critical_core::reference::reference(id);
        for m in &mut d.members {
            m.stock = Stock {
                material: MaterialId::Hsla,
                section: Section::new(Shape::Bar, 500).unwrap(),
            };
        }
        let spots = Spot::all(&d);
        for (label, stack, every) in [
            ("small", Stack::of(Charge::Small, 1), 1),
            ("medium on every other", Stack::of(Charge::Medium, 1), 2),
            ("large x2 on every 4th", Stack::of(Charge::Large, 2), 4),
        ] {
            let plan: Plan = spots.iter().step_by(every).map(|&s| (s, stack)).collect();
            let mut t = Vec::new();
            let e = timed(&mut t, || demolition::effect(&d, &plan));
            let cuts: usize = e.notches.iter().map(|n| n.0.len()).max().unwrap_or(0);
            Times(t).report(&format!(
                "{id:?} bars, {label} on all {} spots: effect (cut {}, notched {}, most cuts on one member {cuts})",
                spots.len(),
                e.cut.len(),
                e.weakened().len()
            ));
            let mut b = Vec::new();
            let c = timed(&mut b, || {
                Collapse::damaged(&d, &site, None, &e.cut, &e.notches)
            });
            Times(b).report("  Collapse::damaged");
            frames("  playback", c);
            println!("  rss {:.0} MB", rss_mb());
        }
    }
}

fn strong() -> Design {
    use critical_core::{MaterialId, Section, Shape};
    let mut d = at_the_limit();
    for m in &mut d.members {
        m.stock = Stock {
            material: MaterialId::Hsla,
            section: Section::new(Shape::Tube, 300).unwrap(),
        };
    }
    d
}

fn crossed(s: &Session) -> bool {
    s.test.as_ref().is_some_and(|t| t.front >= t.end() - 1e-9)
}

#[test]
#[ignore = "load test"]
fn a_truck_crossing_played_and_jumped_to_the_end() {
    let mut designs: Vec<(String, SiteId, Design)> = SiteId::ALL
        .iter()
        .map(|&id| (format!("{id:?} reference"), id, reference(id)))
        .collect();
    designs.push(("strong limit design".into(), SiteId::TwoSpan, strong()));
    for (label, id, d) in designs {
        let mut s = Session::with_store(Store::default(), id);
        s.load_design(d);
        let mut start = Vec::new();
        for _ in 0..5 {
            timed(&mut start, || s.start_test());
        }
        Times(start).report(&format!("{label}: start the test"));
        for speed in [1.0, 2.0] {
            s.start_test();
            s.test.as_mut().unwrap().speed = speed;
            let mut played = Vec::new();
            while !s.test.as_ref().unwrap().finished {
                timed(&mut played, || s.advance(1.0 / 60.0));
            }
            assert!(crossed(&s), "{label} holds the truck");
            Times(played).report(&format!("{label}: frames of 1/60 s at {speed}x"));
        }
        let mut jumps = Vec::new();
        for _ in 0..3 {
            s.start_test();
            timed(&mut jumps, || s.scrub(f64::MAX));
            while s.animating() {
                timed(&mut jumps, || s.advance(1.0 / 60.0));
            }
            assert!(crossed(&s), "{label} holds the truck");
        }
        Times(jumps).report(&format!("{label}: frames of three jumps to the end"));
        println!("{label}: rss {:.0} MB", rss_mb());
    }
}
