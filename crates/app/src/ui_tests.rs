use std::collections::BTreeSet;

use critical_core::reference::warren;
use critical_core::{Analysis, Design, MaterialId, Point, SIZES_MM, Section, Shape, SiteId, Stock};
use egui::{Pos2, Rect};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::app::App;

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

#[test]
fn regression_fb20261213c_dragging_from_joint_to_joint_draws_a_warren_truss_that_stands() {
    let mut h = open(DESKTOP);
    let want = warren(&SiteId::Creek.site(), 4.0, Stock::DEFAULT);
    for m in &want.members {
        drag(&mut h, want.joints[m.a], want.joints[m.b]);
    }
    let app = h.state();
    assert_eq!(edges(&app.design), edges(&want));
    assert!(app.analysis.is_stable());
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
    h.get_by_label("▶ 載重測試").click();
    h.step();
    let mut frames = 0;
    while h.state().test.as_ref().is_some_and(|t| !t.finished) {
        h.step();
        frames += 1;
        assert!(frames < 2000, "the collapse never finished");
    }
    assert!(h.state().test.as_ref().unwrap().collapse.is_some());
    h.try_run()
        .expect("a finished collapse keeps redrawing a bridge that is not moving");
}

#[test]
fn every_dialog_fits_the_smallest_window() {
    let mut h = open(crate::MIN_SIZE);
    let window = Rect::from_min_size(Pos2::ZERO, crate::MIN_SIZE.into());
    type Show = fn(&mut App);
    let dialogs: [(Show, &[&str]); 4] = [
        (|a| a.dialogs.about = true, &["關閉"]),
        (
            |a| a.dialogs.save_as = Some(String::new()),
            &["儲存", "取消"],
        ),
        (
            |a| a.dialogs.import = Some(String::new()),
            &["匯入", "取消"],
        ),
        (
            |a| a.dialogs.share = Some(a.share_url()),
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
