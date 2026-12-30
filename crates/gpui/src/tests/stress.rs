//! Load tests for every gpui screen at the size limits.
//! cargo +1.100 test --release -p critical-gpui stress -- --ignored --nocapture --test-threads 1

use std::time::{Duration, Instant};

use critical_core::demolition::{Charge, Spot};
use critical_core::reference::at_the_limit;
use critical_core::session::{Shared, Target};
use critical_core::store::{STORE_BUDGET, SavedDesign};

use super::*;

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

fn report(label: &str, times: &[Duration]) {
    let mut v: Vec<f64> = times.iter().map(|d| d.as_secs_f64() * 1000.0).collect();
    v.sort_by(f64::total_cmp);
    let n = v.len();
    println!(
        "PERF {label}: n {n}, median {:.2} ms, p99 {:.2} ms, max {:.2} ms, rss {:.0} MB",
        v[n / 2],
        v[((n as f64 * 0.99) as usize).min(n - 1)],
        v[n - 1],
        rss_mb()
    );
}

fn timed<T>(f: impl FnOnce() -> T) -> (T, Duration) {
    let t = Instant::now();
    let out = f();
    (out, t.elapsed())
}

fn frames(
    label: &str,
    n: usize,
    cx: &mut VisualTestContext,
    mut before: impl FnMut(&mut VisualTestContext, usize) -> bool,
) {
    let mut times = Vec::new();
    frame(cx);
    for i in 0..n {
        if !before(cx, i) {
            break;
        }
        times.push(timed(|| frame(cx)).1);
    }
    report(label, &times);
}

fn sweep(cx: &mut VisualTestContext, i: usize) -> bool {
    let t = i as f32 / 120.0;
    let y = 420.0 + 240.0 * (t * 12.0).sin();
    cx.simulate_mouse_move(point(px(230.0 + 650.0 * t), px(y)), None, Modifiers::none());
    true
}

fn play(label: &str, bridge: &gpui::Entity<Bridge>, cx: &mut VisualTestContext) {
    let mut steps = Vec::new();
    frames(label, 3000, cx, |cx, _| {
        cx.update(|_, cx| {
            bridge.update(cx, |b, _| {
                steps.push(timed(|| b.s.advance(1.0 / 60.0)).1);
                b.s.animating()
            })
        })
    });
    report(&format!("{label}, simulation step"), &steps);
}

fn full_store() -> Store {
    let big = at_the_limit();
    let mut store = Store::default();
    store.set_draft(&big);
    store.save_as("第 0 座", &big).unwrap();
    let one = store.size();
    store.save_as("第 1 座", &big).unwrap();
    let kept = (STORE_BUDGET - one) / (store.size() - one) - 3;
    let entry = store.saves.pop().unwrap();
    for i in 1..kept {
        store.saves.push(SavedDesign {
            name: format!("第 {i} 座"),
            ..entry.clone()
        });
    }
    store
}

#[gpui::test]
#[ignore = "load test"]
fn stress_design_screens(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    for id in SiteId::ALL {
        setup(&bridge, cx, |s| s.switch_site(id));
        frames(&format!("{id:?} empty, pointer sweeping"), 120, cx, sweep);
    }
    setup(&bridge, cx, |s| s.load_design(at_the_limit()));
    frames("limit design, pointer sweeping", 120, cx, sweep);
    setup(&bridge, cx, |s| {
        s.pick_tool(Tool::Select);
        s.show_ratios = true;
    });
    frames("limit design, ratios and hover", 120, cx, sweep);
    for (label, scale) in [("in", 160.0f32), ("out", 6.0)] {
        setup(&bridge, cx, |s| {
            s.camera.scale = scale;
            s.camera.center = s.design.joints[0];
        });
        frames(&format!("limit design, zoomed {label}"), 120, cx, sweep);
    }
    setup(&bridge, cx, |s| {
        s.needs_fit = true;
        s.select_members([0]);
    });
    frames("limit design, one member selected", 120, cx, sweep);
    frames("limit design, pointer over the charts", 120, cx, |cx, i| {
        cx.simulate_mouse_move(
            point(px(930.0 + 2.0 * i as f32), px(700.0)),
            None,
            Modifiers::none(),
        );
        true
    });
    let last = state(&bridge, cx, |s| s.design.joints.len() - 1);
    setup(&bridge, cx, |s| {
        s.selection.clear();
        s.selection.joints.insert(last);
    });
    frames("limit design, one joint selected", 120, cx, sweep);
    let all: Vec<usize> = (0..at_the_limit().members.len()).collect();
    setup(&bridge, cx, |s| s.select_members(all));
    frames("limit design, every member selected", 120, cx, sweep);
    let mut edits = Vec::new();
    for i in 0..40 {
        let key = if i % 2 == 0 { "[" } else { "]" };
        edits.push(timed(|| cx.simulate_keystrokes(key)).1);
        frame(cx);
    }
    report("resize every member (key to state)", &edits);

    setup(&bridge, cx, |s| {
        s.selection.clear();
        s.show_ratios = false;
    });
    let from = screen(&bridge, cx, at_the_limit().joints[last]);
    cx.simulate_mouse_down(from, MouseButton::Left, Modifiers::none());
    frames("dragging a joint", 120, cx, |cx, i| {
        let at = point(from.x + px((i % 60) as f32), from.y - px((i % 40) as f32));
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        true
    });
    cx.simulate_mouse_up(from, MouseButton::Left, Modifiers::none());
    let corner = point(px(220.), px(60.));
    cx.simulate_mouse_down(corner, MouseButton::Left, Modifiers::none());
    frames("marquee", 120, cx, |cx, i| {
        let at = point(corner.x + px(5.0 * i as f32), corner.y + px(5.0 * i as f32));
        cx.simulate_mouse_move(at, MouseButton::Left, Modifiers::none());
        true
    });
    cx.simulate_mouse_up(
        point(px(890.), px(740.)),
        MouseButton::Left,
        Modifiers::none(),
    );

    setup(&bridge, cx, |s| {
        let mut d = at_the_limit();
        while critical_core::Analysis::run(&d, &s.site).is_stable() {
            d.remove_member(0).unwrap();
        }
        println!("unstable with {} members", d.members.len());
        s.load_design(d);
        assert!(!s.analysis.is_stable());
    });
    frames("unstable design", 120, cx, sweep);
    let mut undo = Vec::new();
    for i in 0..200 {
        let key = if i % 2 == 0 { "cmd-z" } else { "cmd-shift-z" };
        undo.push(timed(|| cx.simulate_keystrokes(key)).1);
    }
    report("undo and redo (key to state)", &undo);
}

#[gpui::test]
#[ignore = "load test"]
fn stress_test_and_demolition_screens(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    setup(&bridge, cx, |s| s.load_design(at_the_limit()));
    let (_, t) = timed(|| cx.simulate_keystrokes("t"));
    report("start a load test", &[t]);
    play("load test", &bridge, cx);
    setup(&bridge, cx, |s| {
        s.restart_test();
        let t = s.test.as_mut().unwrap();
        t.show_values = true;
        t.playing = false;
        s.scrub(20.0);
    });
    frames("paused test showing every force", 120, cx, sweep);
    setup(&bridge, cx, |s| {
        s.leave_test();
        let mut d = at_the_limit();
        for m in &mut d.members {
            m.stock.section =
                critical_core::Section::new(critical_core::Shape::Bar, SIZES_MM[0]).unwrap();
        }
        s.load_design(d);
        s.start_test();
    });
    play("collapse of the limit design", &bridge, cx);

    for id in SiteId::ALL {
        setup(&bridge, cx, |s| {
            s.leave_test();
            s.switch_site(id);
            s.start_demolish(Target::Level);
            let spots = Spot::all(&s.demolition.as_ref().unwrap().design);
            for &spot in spots.iter().step_by(9) {
                s.add_charge(spot, Charge::Small);
            }
        });
        frames(&format!("{id:?} level, pointer sweeping"), 120, cx, sweep);
        let (_, t) = timed(|| setup(&bridge, cx, |s| s.detonate()));
        report(&format!("{id:?} level, detonate"), &[t]);
        play(&format!("{id:?} level, blast"), &bridge, cx);
    }
    setup(&bridge, cx, |s| {
        s.leave_test();
        s.load_design(at_the_limit());
        s.start_demolish(Target::Sandbox);
        let spots = Spot::all(&s.demolition.as_ref().unwrap().design);
        for &spot in spots.iter().step_by(3) {
            s.add_charge(spot, Charge::Small);
        }
        println!(
            "sandbox charges: {}",
            s.demolition.as_ref().unwrap().plan.len()
        );
    });
    frames("sandbox with its charges, spot card open", 120, cx, sweep);
    let (_, t) = timed(|| setup(&bridge, cx, |s| s.detonate()));
    report("sandbox, detonate", &[t]);
    play("sandbox blast", &bridge, cx);
}

#[gpui::test]
#[ignore = "load test"]
fn stress_saves_and_dialogs(cx: &mut TestAppContext) {
    let path = temp_save("stress");
    let store = full_store();
    println!("saves: {}, {} bytes", store.saves.len(), store.size());
    let (r, t) = timed(|| crate::persist::save(&path, &store));
    r.unwrap();
    report("write the full store", &[t]);
    let (store, t) = timed(|| crate::persist::load(&path));
    report("load the full store", &[t]);
    let (bridge, cx) = open_with(
        cx,
        Session::with_store(store, SiteId::TwoSpan),
        Some(path.clone()),
    );
    frames("full store, menu closed", 120, cx, sweep);
    let mut saves = Vec::new();
    for _ in 0..10 {
        setup(&bridge, cx, |s| s.dirty_store = true);
        saves.push(
            timed(|| {
                cx.executor().advance_clock(Duration::from_secs(2));
                cx.run_until_parked();
            })
            .1,
        );
        assert!(state(&bridge, cx, |s| !s.dirty_store));
    }
    report("autosave tick with a full store", &saves);
    let (_, t) = timed(|| {
        cx.update(|_, cx| {
            bridge.update(cx, |b, cx| {
                b.file_open = true;
                cx.notify();
            })
        });
        frame(cx);
    });
    report("open the file menu", &[t]);
    frames("full store, file menu open", 20, cx, sweep);
    cx.simulate_keystrokes("escape");
    setup(&bridge, cx, |_| {});
    cx.update(|_, cx| bridge.update(cx, |b, _| b.file_open = false));
    frame(cx);
    let (_, t) = timed(|| {
        cx.update(|window, cx| bridge.update(cx, |b, cx| b.open_save(window, cx)));
        cx.simulate_input("第 0 座");
        cx.simulate_keystrokes("enter");
    });
    report("save over an old save", &[t]);
    for kind in [Shared::Link, Shared::Code] {
        let (_, t) = timed(|| {
            cx.update(|window, cx| {
                bridge.update(cx, |b, cx| match kind {
                    Shared::Link => b.copy_link(window, cx),
                    Shared::Code => b.copy_code(window, cx),
                })
            });
            frame(cx);
        });
        report(&format!("open share {kind:?}"), &[t]);
        frames(&format!("share {kind:?} open"), 60, cx, sweep);
        cx.simulate_keystrokes("escape");
        frame(cx);
    }
    let code = critical_core::share::to_json(&at_the_limit());
    let pasted = code.clone();
    cx.update(|window, cx| {
        bridge.update(cx, |b, cx| {
            b.open_import(window, cx);
            b.import_text
                .update(cx, |t, cx| t.set_value(code, window, cx));
        })
    });
    frames("import with the limit design pasted", 60, cx, sweep);
    let (_, t) = timed(|| setup(&bridge, cx, |s| assert!(s.import(&pasted))));
    report("import it", &[t]);
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

#[gpui::test]
#[ignore = "load test"]
fn stress_memory_over_many_runs(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    for round in 1..=6 {
        for _ in 0..5 {
            setup(&bridge, cx, |s| {
                s.load_design(at_the_limit());
                s.start_test();
            });
            while cx.update(|_, cx| {
                bridge.update(cx, |b, _| {
                    b.s.advance(0.05);
                    b.s.animating()
                })
            }) {
                frame(cx);
            }
            setup(&bridge, cx, |s| {
                s.leave_test();
                s.switch_site(SiteId::Stayed);
                s.start_demolish(Target::Level);
                s.add_charge(Spot::Joint(10), Charge::Small);
                s.add_charge(Spot::Joint(25), Charge::Small);
                s.detonate();
            });
            while cx.update(|_, cx| {
                bridge.update(cx, |b, _| {
                    b.s.advance(0.05);
                    b.s.animating()
                })
            }) {
                frame(cx);
            }
            setup(&bridge, cx, |s| s.leave_test());
        }
        println!("PERF round {round}: rss {:.0} MB", rss_mb());
    }
}

#[gpui::test]
#[ignore = "load test"]
fn stress_history_and_a_short_thick_member(cx: &mut TestAppContext) {
    use critical_core::{MaterialId, Point, Section, Shape};
    let tube = |mm| Stock {
        material: MaterialId::Hsla,
        section: Section::new(Shape::Tube, mm).unwrap(),
    };
    let mut strong = at_the_limit();
    for m in &mut strong.members {
        m.stock = tube(300);
    }
    let (bridge, cx) = open(cx);
    setup(&bridge, cx, |s| s.load_design(strong.clone()));
    for i in 0..250 {
        setup(&bridge, cx, |s| {
            s.select_members(0..strong.members.len());
            s.apply_stock(tube([200, 220, 240][i % 3]));
        });
    }
    for (label, back) in [("undo", true), ("redo", false)] {
        frames(&format!("1000 times {label}"), 1000, cx, |cx, _| {
            setup(&bridge, cx, |s| if back { s.undo() } else { s.redo() });
            true
        });
    }
    setup(&bridge, cx, |s| s.load_design(strong.clone()));
    for round in 1..=5 {
        for _ in 0..20 {
            setup(&bridge, cx, |s| {
                s.start_test();
                s.scrub(f64::MAX);
            });
            while cx.update(|_, cx| {
                bridge.update(cx, |b, _| {
                    b.s.advance(1.0 / 60.0);
                    b.s.animating()
                })
            }) {}
            frame(cx);
        }
        println!(
            "PERF 20 tests in a row, round {round}: rss {:.0} MB",
            rss_mb()
        );
    }
    let site = strong.site.site();
    strong.remove_member(strong.members.len() - 1).unwrap();
    let root = strong.joints.len() - 1;
    let p = strong.joints[root];
    let tip = strong.add_joint(&site, Point::new(p.x, p.y + 0.5)).unwrap();
    strong.add_member(root, tip, tube(500)).unwrap();
    setup(&bridge, cx, |s| {
        s.load_design(strong);
        s.start_test();
    });
    let mut steps = Vec::new();
    frames(
        "strong limit design with a 0.5 m stub, test",
        10,
        cx,
        |cx, _| {
            cx.update(|_, cx| {
                bridge.update(cx, |b, _| {
                    steps.push(timed(|| b.s.advance(1.0 / 60.0)).1);
                    b.s.animating()
                })
            })
        },
    );
    report(
        "strong limit design with a 0.5 m stub, test, simulation step",
        &steps,
    );
}
