use std::collections::BTreeSet;

use critical_core::reference::{reference, warren};
use critical_core::{Analysis, Design, MaterialId, Point, SIZES_MM, Section, Shape, SiteId, Stock};
use egui::{
    Event, Modifiers, PointerButton, Pos2, Rect, TouchDeviceId, TouchId, TouchPhase, Vec2,
    ViewportCommand, ViewportId, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{self, Queryable};

use crate::app::{App, Shared};
use crate::store::{STORAGE_KEY, Store, star_text};

const DESKTOP: [f32; 2] = [1360.0, 840.0];

fn open(size: [f32; 2]) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_max_steps(100)
        .build_eframe(|cc| App::new(cc, None));
    h.run();
    h
}

fn drag(h: &mut Harness<'static, App>, from: Point, to: Point) {
    let cam = h.state().camera;
    let (a, b) = (cam.to_screen(from), cam.to_screen(to));
    h.hover_at(a);
    h.step();
    h.drag_at(a);
    h.step();
    h.hover_at(a.lerp(b, 0.5));
    h.step();
    h.hover_at(b);
    h.step();
    h.drop_at(b);
    h.step();
}

fn draw_warren(h: &mut Harness<'static, App>) -> Design {
    let want = warren(&SiteId::Creek.site(), 4.0, h.state().stock);
    for m in &want.members {
        drag(h, want.joints[m.a], want.joints[m.b]);
    }
    want
}

fn thinnest_passing_tube() -> Stock {
    let site = SiteId::Creek.site();
    SIZES_MM
        .iter()
        .map(|&mm| Stock {
            section: Section::new(Shape::Tube, mm).unwrap(),
            ..Stock::DEFAULT
        })
        .find(|&s| Analysis::run(&warren(&site, 4.0, s), &site).passed())
        .expect("some tube size carries the truck")
}

type Edge = [(i64, i64); 2];

fn edges(d: &Design) -> BTreeSet<Edge> {
    let key = |p: Point| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64);
    d.members
        .iter()
        .map(|m| {
            let (a, b) = (key(d.joints[m.a]), key(d.joints[m.b]));
            if a <= b { [a, b] } else { [b, a] }
        })
        .collect()
}

fn fails_partway() -> Design {
    let site = SiteId::Creek.site();
    SIZES_MM
        .iter()
        .map(|&mm| {
            let stock = Stock {
                material: MaterialId::Carbon,
                section: Section::new(Shape::Bar, mm).unwrap(),
            };
            warren(&site, 4.0, stock)
        })
        .find(|d| {
            let a = Analysis::run(d, &site);
            a.first_failure.is_some_and(|p| p > a.positions.len() / 4)
        })
        .expect("some bar size fails only once the truck is well onto the bridge")
}

fn play_to_the_end(h: &mut Harness<'static, App>) {
    h.get_by_label("▶ 載重測試").click();
    h.step();
    let mut frames = 0;
    while h.state().test.as_ref().is_some_and(|t| !t.finished) {
        h.step();
        frames += 1;
        assert!(frames < 2000, "the load test never finished");
    }
}

#[test]
fn regression_fb20261213c_dragging_from_joint_to_joint_draws_a_warren_truss_that_stands() {
    let mut h = open(DESKTOP);
    let want = draw_warren(&mut h);
    let app = h.state();
    assert_eq!(edges(&app.design), edges(&want));
    assert!(app.analysis.is_stable());
}

#[test]
fn a_truss_drawn_on_an_empty_site_passes_the_load_test_and_earns_stars() {
    let mut h = open(DESKTOP);
    let target = thinnest_passing_tube();
    for _ in 0..SIZES_MM.len() {
        let now = h.state().stock.section.size_mm;
        if now == target.section.size_mm {
            break;
        }
        let step = if now < target.section.size_mm {
            "+"
        } else {
            "−"
        };
        h.get_by_label(step).click();
        h.run();
    }
    assert_eq!(h.state().stock, target);
    draw_warren(&mut h);
    play_to_the_end(&mut h);
    let app = h.state();
    assert!(app.test.as_ref().unwrap().collapse.is_none());
    assert!(app.analysis.passed());
    let stars = app.store.stars(SiteId::Creek);
    assert!(stars >= 1, "a passing bridge records at least one star");
    let shown = star_text(stars);
    assert!(
        h.query_all_by_label(&shown).next().is_some(),
        "the top bar shows {shown}"
    );
}

#[test]
fn a_copied_design_code_imports_back_to_the_same_bridge() {
    let mut h = open(DESKTOP);
    let valley = reference(SiteId::Valley);
    h.state_mut().load_design(valley.clone());
    h.run();
    h.get_by_label("檔案").click();
    h.run();
    h.get_by_label("複製設計代碼（JSON）").click();
    h.run();
    let (kind, code) = h
        .state()
        .dialogs
        .share
        .clone()
        .expect("the code dialog is open");
    assert_eq!(kind, Shared::Code);
    assert!(code.starts_with('{'), "the code is plain JSON: {code}");
    h.get_by_label("設計代碼已複製");

    let mut g = open(DESKTOP);
    g.state_mut().dialogs.import = Some(code);
    g.run();
    g.get_by_label("匯入").click();
    g.run();
    assert_eq!(g.state().site.id, SiteId::Valley);
    assert_eq!(g.state().design, valley);
}

#[test]
fn regression_fb20261213a_an_unstable_design_shows_its_mechanism_and_then_stops_repainting() {
    let mut h = open(DESKTOP);
    let site = SiteId::Creek.site();
    let mut d = Design::new(&site);
    let top = d.add_joint(&site, Point::new(2.0, 3.0)).unwrap();
    d.add_member(0, top, Stock::DEFAULT).unwrap();
    d.add_member(top, 1, Stock::DEFAULT).unwrap();
    h.state_mut().load_design(d);
    assert!(!h.state().analysis.is_stable());
    let frames = h
        .try_run()
        .expect("an idle window keeps redrawing the mechanism forever");
    assert!(
        frames > 4,
        "the mechanism should move for a while first, settled after {frames} frames"
    );
}

#[test]
fn regression_fb20261213b_a_paused_failing_test_stops_repainting_even_at_the_failure() {
    let mut h = open(DESKTOP);
    h.state_mut().load_design(fails_partway());
    h.run();
    h.get_by_label("▶ 載重測試").click();
    h.run_steps(3);
    h.get_by_label("‖暫停").click();
    h.step();
    let t = h.state().test.as_ref().unwrap();
    assert!(!t.playing && t.collapse.is_none() && t.front > 0.0);
    h.try_run()
        .expect("a paused test keeps redrawing a bridge that is not moving");

    h.state_mut().scrub(f64::MAX);
    let t = h.state().test.as_ref().unwrap();
    assert!(!t.failed_members().is_empty());
    assert_eq!(Some(t.front), t.stop_at);
    h.try_run()
        .expect("the failing members are drawn without a pulse that needs redrawing");
}

#[test]
fn a_failing_test_plays_through_the_collapse_and_then_stops_repainting() {
    let mut h = open(DESKTOP);
    h.state_mut().load_design(fails_partway());
    h.run();
    play_to_the_end(&mut h);
    assert!(h.state().test.as_ref().unwrap().collapse.is_some());
    h.try_run()
        .expect("a finished collapse keeps redrawing a bridge that is not moving");
}

fn long_code() -> String {
    "[12,34,0,1,120],".repeat(1500)
}

#[test]
fn regression_fb20261213d_every_dialog_fits_the_smallest_window() {
    let mut h = open(crate::MIN_SIZE);
    let window = Rect::from_min_size(Pos2::ZERO, crate::MIN_SIZE.into());
    type Show = fn(&mut App);
    let dialogs: [(Show, &[&str]); 6] = [
        (|a| a.dialogs.about = true, &["關閉"]),
        (
            |a| a.dialogs.save_as = Some(String::new()),
            &["儲存", "取消"],
        ),
        (
            |a| a.dialogs.import = Some(String::new()),
            &["匯入", "取消"],
        ),
        (|a| a.dialogs.import = Some(long_code()), &["匯入", "取消"]),
        (
            |a| a.dialogs.share = Some((Shared::Link, a.share_url())),
            &["再複製一次", "完成"],
        ),
        (
            |a| a.dialogs.share = Some((Shared::Code, long_code())),
            &["再複製一次", "完成"],
        ),
    ];
    for (show, buttons) in dialogs {
        show(h.state_mut());
        h.run();
        for &label in buttons {
            let r = h.get_by_label(label).rect();
            assert!(
                window.contains_rect(r),
                "{label} at {r:?} is outside the smallest window"
            );
        }
        h.state_mut().dialogs = Default::default();
        h.run();
    }
}

fn touch(h: &mut Harness<'static, App>, phase: TouchPhase, fingers: [Pos2; 2]) {
    let events = &mut h.input_mut().events;
    let (first, button) = (fingers[0], PointerButton::Primary);
    let modifiers = Modifiers::NONE;
    match phase {
        TouchPhase::Start => events.push(Event::PointerButton {
            pos: first,
            button,
            pressed: true,
            modifiers,
        }),
        TouchPhase::Move => events.push(Event::PointerMoved(first)),
        TouchPhase::End | TouchPhase::Cancel => {
            events.push(Event::PointerButton {
                pos: first,
                button,
                pressed: false,
                modifiers,
            });
            events.push(Event::PointerGone);
        }
    }
    for (i, pos) in fingers.into_iter().enumerate() {
        events.push(Event::Touch {
            device_id: TouchDeviceId(0),
            id: TouchId(i as u64),
            phase,
            pos,
            force: None,
        });
    }
    h.step();
}

fn gesture(h: &mut Harness<'static, App>, frames: impl Fn(f32) -> [Pos2; 2]) {
    touch(h, TouchPhase::Start, frames(0.0));
    for k in 0..=6 {
        touch(h, TouchPhase::Move, frames(k as f32 / 6.0));
    }
    touch(h, TouchPhase::End, frames(1.0));
    h.run();
}

#[test]
fn regression_fb20261213e_two_fingers_pan_and_pinch_the_view_without_drawing() {
    let mut h = open(DESKTOP);
    let untouched = h.state().design.clone();
    let probe = Point::new(12.0, 0.0);
    let c = h.state().camera.rect.center();

    let before = h.state().camera.to_screen(probe);
    gesture(&mut h, |t| {
        let dx = 60.0 * t;
        [pos2(c.x - 40.0 + dx, c.y), pos2(c.x + 40.0 + dx, c.y)]
    });
    let moved = h.state().camera.to_screen(probe) - before;
    assert!(
        (moved - vec2(60.0, 0.0)).length() < 1.0,
        "the view follows two fingers, moved {moved:?}"
    );

    let scale = h.state().camera.scale;
    gesture(&mut h, |t| {
        let half = 40.0 + 40.0 * t;
        [pos2(c.x - half, c.y), pos2(c.x + half, c.y)]
    });
    let zoom = h.state().camera.scale / scale;
    assert!(
        (zoom - 2.0).abs() < 0.05,
        "spreading two fingers to twice the distance doubles the scale, got {zoom}"
    );

    let app = h.state();
    assert_eq!(app.design, untouched, "a gesture must not draw");
    assert!(app.pending.is_none() && app.drag.is_none());
}

fn window(h: &mut Harness<'static, App>, outer: Vec2, screen: Vec2) -> bool {
    let v = h.input_mut().viewports.entry(ViewportId::ROOT).or_default();
    v.outer_rect = Some(Rect::from_min_size(Pos2::ZERO, outer));
    v.monitor_size = Some(screen);
    v.maximized = Some(false);
    h.step();
    h.output().viewport_output[&ViewportId::ROOT]
        .commands
        .contains(&ViewportCommand::Maximized(true))
}

const OUTER: Vec2 = vec2(1360.0, 868.0);
const LAPTOP: Vec2 = vec2(1470.0, 956.0);
const MONITOR: Vec2 = vec2(1728.0, 1117.0);

#[test]
fn regression_fb20261213f_a_first_window_too_big_for_the_screen_is_maximized_once() {
    let mut h = open(DESKTOP);
    assert!(window(&mut h, OUTER, LAPTOP));
    assert!(!window(&mut h, OUTER, LAPTOP), "only on the first frame");

    let mut h = open(DESKTOP);
    assert!(
        !window(&mut h, OUTER, MONITOR),
        "a window that fits is left alone"
    );
}

fn tap(h: &mut Harness<'static, App>, at: Point) {
    let p = h.state().camera.to_screen(at);
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.step();
}

fn charge_member(h: &mut Harness<'static, App>, member: usize) {
    let d = &h.state().demolition.as_ref().expect("in demolition").design;
    let mid = crate::demolish::member_mid(d, member);
    tap(h, mid);
}

fn detonate_and_wait(h: &mut Harness<'static, App>) -> bool {
    h.get_by_label("引爆").click();
    h.step();
    let mut frames = 0;
    loop {
        let d = h.state().demolition.as_ref().unwrap();
        if let Some(v) = d.blast.as_ref().and_then(|b| b.verdict.as_ref()) {
            let achieved = v.achieved;
            h.run();
            return achieved;
        }
        h.step();
        frames += 1;
        assert!(frames < 2000, "the blast never settled");
    }
}

#[test]
fn charges_placed_on_the_creek_level_bring_it_down_and_the_fewest_points_are_saved() {
    use critical_core::demolition::{Charge, Level};
    let mut h = open(DESKTOP);
    h.get_by_label("爆破").click();
    h.run();
    let level = Level::of(SiteId::Creek);
    {
        let d = h
            .state()
            .demolition
            .as_ref()
            .expect("the 爆破 button opens a level");
        assert_eq!(
            d.design,
            level.design(),
            "the level is the reference bridge"
        );
        assert_eq!(d.charge, Charge::Small);
    }

    charge_member(&mut h, 8);
    assert_eq!(h.state().demolition.as_ref().unwrap().plan.len(), 1);
    assert!(
        !detonate_and_wait(&mut h),
        "one small charge in mid-span leaves the end panels hanging"
    );
    h.get_by_label("沒有達成目標");
    assert_eq!(h.state().store.demolition_best(SiteId::Creek), None);

    h.query_all_by_label("清除炸藥")
        .find(|n| !kittest::NodeT::accesskit_node(n).is_disabled())
        .expect("the result card offers to clear the charges")
        .click();
    h.run();
    let thick = {
        let d = &h.state().demolition.as_ref().unwrap().design;
        (0..d.members.len())
            .find(|&m| !Charge::Small.cuts(&d.members[m].stock))
            .unwrap()
    };
    charge_member(&mut h, thick);
    assert!(
        h.state().demolition.as_ref().unwrap().plan.is_empty(),
        "a small charge is refused on a member it cannot cut"
    );

    charge_member(&mut h, 0);
    charge_member(&mut h, 15);
    let plan = h.state().demolition.as_ref().unwrap().plan.clone();
    assert_eq!(plan.values().map(|c| c.points()).sum::<u32>(), level.par);
    assert!(detonate_and_wait(&mut h), "the known two-point plan wins");
    h.get_by_label("目標達成");
    assert_eq!(
        h.state().store.demolition_best(SiteId::Creek),
        Some(level.par)
    );
    assert!(h.query_all_by_label("★★★").next().is_some());
    h.try_run()
        .expect("a settled blast keeps redrawing a bridge that is not moving");

    h.get_by_label("← 回到設計").click();
    h.run();
    assert!(h.state().demolition.is_none());
    assert!(
        h.state().design.members.is_empty(),
        "demolishing a level never touches the player's own design"
    );
}

struct Saved(String);

impl eframe::Storage for Saved {
    fn get_string(&self, key: &str) -> Option<String> {
        (key == STORAGE_KEY).then(|| self.0.clone())
    }
    fn set_string(&mut self, _: &str, _: String) {}
    fn remove_string(&mut self, _: &str) {}
    fn flush(&mut self) {}
}

#[test]
fn a_window_from_an_earlier_run_is_left_at_the_size_it_was_saved() {
    let saved: &'static Saved = Box::leak(Box::new(Saved(
        serde_json::to_string(&Store::default()).unwrap(),
    )));
    let mut h = Harness::builder()
        .with_size(DESKTOP)
        .with_max_steps(100)
        .build_eframe(|cc| {
            cc.storage = Some(saved);
            App::new(cc, None)
        });
    h.run();
    assert!(!window(&mut h, OUTER, LAPTOP));
}
