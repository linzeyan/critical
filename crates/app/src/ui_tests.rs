use std::collections::{BTreeMap, BTreeSet};

use critical_core::reference::{reference, warren};
use critical_core::{
    Analysis, Collapse, Design, MaterialId, Point, SIZES_MM, Section, Shape, SiteId, Stock,
};
use egui::{
    Event, Modifiers, PointerButton, Pos2, Rect, TouchDeviceId, TouchId, TouchPhase, Vec2,
    ViewportCommand, ViewportId, pos2, vec2,
};
use egui_kittest::Harness;
use egui_kittest::kittest::{self, Queryable};

use critical_core::session::{Shared, Target};
use critical_core::store::{STORAGE_KEY, STORE_BUDGET, Store};
use critical_core::text::{charge_name, money, star_text};

use crate::app::App;
use crate::paint::pos;

const DESKTOP: [f32; 2] = [1360.0, 840.0];

fn open(size: [f32; 2]) -> Harness<'static, App> {
    let mut h = Harness::builder()
        .with_size(size)
        .with_max_steps(100)
        .build_eframe(|cc| App::new(cc, None, None));
    h.run();
    h
}

fn drag(h: &mut Harness<'static, App>, from: Point, to: Point) {
    let cam = h.state().camera;
    let (a, b) = (pos(cam.to_screen(from)), pos(cam.to_screen(to)));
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
            let mut c = Collapse::crossing(d, &site);
            while c.first_break().is_none() && c.front().unwrap() < site.span {
                c.step(1.0 / 60.0);
            }
            c.first_break().is_some_and(|t| t > 1.0)
        })
        .expect("some bar size breaks only once the truck is well onto the bridge")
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
    assert!(!app.test.as_ref().unwrap().collapsing);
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
    assert!(!t.playing && !t.collapsing && t.front > 0.0);
    h.try_run()
        .expect("a paused test keeps redrawing a bridge that is not moving");

    h.state_mut().scrub(f64::MAX);
    let t = h.state().test.as_ref().unwrap();
    assert!(!t.failed_members().is_empty());
    assert_eq!(Some(t.front), t.broke_at());
    h.try_run()
        .expect("the failing members are drawn without a pulse that needs redrawing");
}

#[test]
fn a_failing_test_plays_through_the_collapse_and_then_stops_repainting() {
    let mut h = open(DESKTOP);
    h.state_mut().load_design(fails_partway());
    h.run();
    play_to_the_end(&mut h);
    assert!(h.state().test.as_ref().unwrap().collapsing);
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
    let dialogs: [(Show, &[&str]); 7] = [
        (|a| a.dialogs.about = true, &["贊助開發", "關閉"]),
        (
            |a| a.dialogs.save_as = Some(String::new()),
            &["儲存", "取消"],
        ),
        (
            |a| {
                a.dialogs.save_as = Some("第一座".to_string());
                a.dialogs.save_error = Some(
                    "存檔空間滿了，沒有儲存。按取消，到「檔案」選單刪掉幾份不用的存檔再存一次。"
                        .to_string(),
                );
            },
            &["儲存", "取消"],
        ),
        (
            |a| a.dialogs.import = Some(String::new()),
            &["匯入", "取消"],
        ),
        (|a| a.dialogs.import = Some(long_code()), &["匯入", "取消"]),
        (
            |a| a.dialogs.share = Some((Shared::Link, a.share_url(None))),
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

#[test]
fn the_sponsor_link_opens_beside_the_game_not_in_its_place() {
    let mut h = open(DESKTOP);
    h.state_mut().dialogs.about = true;
    h.run();
    h.get_by_label("贊助開發").click();
    let opened = (0..3).any(|_| {
        h.step();
        let commands = &h.output().platform_output.commands;
        commands.iter().any(|c| {
            matches!(c, egui::OutputCommand::OpenUrl(o)
                if o.new_tab && o.url == "https://linzeyan.github.io/zh-tw/support/")
        })
    });
    assert!(opened);
}

#[test]
fn a_full_store_keeps_the_save_dialog_open_and_says_how_to_make_room() {
    let mut h = open(DESKTOP);
    let big = critical_core::reference::at_the_limit();
    h.state_mut().load_design(big.clone());
    let store = &mut h.state_mut().store;
    store.save_as("第 0 座", &big).unwrap();
    let one = store.size();
    store.save_as("第 1 座", &big).unwrap();
    let entry = store.size() - one;
    let mut i = (STORE_BUDGET - one) / entry - 3;
    for k in 2..i {
        let mut s = store.saves[0].clone();
        s.name = format!("第 {k} 座");
        store.saves.push(s);
    }
    while h
        .state_mut()
        .store
        .save_as(&format!("第 {i} 座"), &big)
        .is_ok()
    {
        i += 1;
    }
    let count = h.state().store.saves.len();
    h.state_mut().dialogs.save_as = Some("放不下的那座".to_string());
    h.run();
    h.get_by_label("儲存").click();
    h.run();
    assert_eq!(h.state().store.saves.len(), count, "nothing was saved");
    assert!(h.state().dialogs.save_as.is_some(), "the dialog stays open");
    assert!(
        h.query_all_by_label_contains("存檔空間滿了")
            .next()
            .is_some(),
        "the reason and the way out stay on screen"
    );
    h.get_by_label("取消").click();
    h.run();
    assert!(h.state().dialogs.save_as.is_none());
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

    let before = pos(h.state().camera.to_screen(probe));
    gesture(&mut h, |t| {
        let dx = 60.0 * t;
        [pos2(c.x - 40.0 + dx, c.y), pos2(c.x + 40.0 + dx, c.y)]
    });
    let moved = pos(h.state().camera.to_screen(probe)) - before;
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
    let p = pos(h.state().camera.to_screen(at));
    h.hover_at(p);
    h.step();
    h.drag_at(p);
    h.step();
    h.drop_at(p);
    h.step();
}

fn charge_spot(h: &mut Harness<'static, App>, spot: critical_core::demolition::Spot) {
    let d = &h.state().demolition.as_ref().expect("in demolition").design;
    let at = spot.at(d);
    tap(h, at);
}

fn mid_of(h: &Harness<'static, App>, member: usize) -> critical_core::demolition::Spot {
    let d = &h.state().demolition.as_ref().unwrap().design;
    let m = &d.members[member];
    let mid = d.joints[m.a].lerp(d.joints[m.b], 0.5);
    critical_core::demolition::Spot::on_member(d, member, mid)
}

fn press(h: &mut Harness<'static, App>, label: &str) {
    h.get_by_label(label).click();
    h.run();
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
    use critical_core::demolition::{self, Charge, Level, Spot};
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
            "the level is its demolition bridge"
        );
        assert_eq!(d.charge, Charge::Small);
    }

    let spot = mid_of(&h, 8);
    charge_spot(&mut h, spot);
    assert_eq!(h.state().demolition.as_ref().unwrap().plan.len(), 1);
    assert!(
        !detonate_and_wait(&mut h),
        "the level bridge is built to survive any one small charge"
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
            .find(|&m| {
                let mid = d.joints[d.members[m].a].lerp(d.joints[d.members[m].b], 0.5);
                let plan = demolition::Plan::from([(
                    Spot::on_member(d, m, mid),
                    demolition::Stack::of(Charge::Small, 1),
                )]);
                demolition::effect(d, &plan).weakened() == [m]
            })
            .unwrap()
    };
    let spot = mid_of(&h, thick);
    charge_spot(&mut h, spot);
    {
        let d = h.state().demolition.as_ref().unwrap();
        assert_eq!(
            d.plan[&spot].count(Charge::Small),
            1,
            "any charge goes anywhere"
        );
        assert_eq!(d.selected, Some(spot), "the new charge opens its card");
        assert!(demolition::cut_members(&d.design, &d.plan).is_empty());
    }
    h.get_by_label("削弱 1 根，還沒切斷");
    press(&mut h, "多一顆小號");
    press(&mut h, "多一顆大號");
    {
        let d = h.state().demolition.as_ref().unwrap();
        assert_eq!(d.plan[&spot].count(Charge::Small), 2);
        assert!(demolition::cut_members(&d.design, &d.plan).contains(&thick));
    }
    press(&mut h, "少一顆大號");
    press(&mut h, "拿掉這處的炸藥");
    assert!(h.state().demolition.as_ref().unwrap().plan.is_empty());
    assert!(
        h.query_by_label("拿掉這處的炸藥").is_none(),
        "the card closes"
    );

    charge_spot(&mut h, Spot::Joint(2));
    charge_spot(&mut h, Spot::Joint(0));
    let plan = h.state().demolition.as_ref().unwrap().plan.clone();
    assert_eq!(demolition::points(&plan), level.par);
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

#[derive(Clone)]
struct Saved(BTreeMap<String, String>);

impl Saved {
    fn with(text: &str) -> Saved {
        Saved(BTreeMap::from([(STORAGE_KEY.into(), text.into())]))
    }
}

impl eframe::Storage for Saved {
    fn get_string(&self, key: &str) -> Option<String> {
        self.0.get(key).cloned()
    }
    fn set_string(&mut self, key: &str, value: String) {
        self.0.insert(key.into(), value);
    }
    fn remove_string(&mut self, key: &str) {
        self.0.remove(key);
    }
    fn flush(&mut self) {}
}

fn open_saved(saved: &Saved, shared: Option<&str>) -> Harness<'static, App> {
    let saved: &'static Saved = Box::leak(Box::new(saved.clone()));
    let mut h = Harness::builder()
        .with_size(DESKTOP)
        .with_max_steps(100)
        .build_eframe(|cc| {
            cc.storage = Some(saved);
            App::new(cc, shared.map(str::to_string), None)
        });
    h.step();
    h
}

fn says(h: &Harness<'static, App>, text: &str) -> bool {
    let app = h.state();
    app.toast
        .as_ref()
        .is_some_and(|t| t.text.contains(text) && t.until > app.now)
}

#[test]
fn a_window_from_an_earlier_run_is_left_at_the_size_it_was_saved() {
    let saved = Saved::with(&serde_json::to_string(&Store::default()).unwrap());
    let mut h = open_saved(&saved, None);
    h.run();
    assert!(!window(&mut h, OUTER, LAPTOP));
}

#[test]
fn regression_fb20261231c_a_save_that_cannot_be_read_is_kept_and_the_player_is_told() {
    let mut store = Store::default();
    store.record(SiteId::Creek, 3, 90_000.0);
    let good = serde_json::to_string(&store).unwrap();
    let damaged = &good[..good.len() - 1];
    let mut saved = Saved::with(damaged);
    for _ in 0..2 {
        let h = open_saved(&saved, None);
        assert!(says(&h, "以前的存檔打不開"));
        assert_eq!(saved.0.len(), 1, "opening alone makes no copies");
    }
    let mut h = open_saved(&saved, None);
    for _ in 0..3 {
        eframe::App::save(h.state_mut(), &mut saved);
    }
    let kept: Vec<&String> = saved.0.keys().filter(|k| *k != STORAGE_KEY).collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert!(kept[0].starts_with("critical.damaged-"), "{}", kept[0]);
    assert_eq!(saved.0[kept[0]], damaged);
    assert_eq!(
        Store::parse(&saved.0[STORAGE_KEY]).map(|s| s.stars(SiteId::Creek)),
        Some(0)
    );

    let mut h = open_saved(&saved, None);
    assert!(h.state().toast.is_none(), "it is said once");
    eframe::App::save(h.state_mut(), &mut saved);
    assert_eq!(saved.0.len(), 2);

    let mut saved = Saved::with(&good);
    let mut h = open_saved(&saved, None);
    assert!(h.state().toast.is_none());
    eframe::App::save(h.state_mut(), &mut saved);
    assert_eq!(saved.0.len(), 1);
    assert_eq!(h.state().stars_now(), 0);
    assert_eq!(h.state().store.stars(SiteId::Creek), 3);
}

#[test]
fn regression_fb20261231d_a_link_that_does_not_open_says_so() {
    let good = critical_core::share::link_fragment(&reference(SiteId::Valley));
    let saved = Saved(BTreeMap::new());
    for bad in [&good[..good.len() / 2], "#d="] {
        let mut h = open_saved(&saved, Some(bad));
        assert!(says(&h, "分享連結打不開"), "{bad}");
        assert_eq!(h.state().site.id, SiteId::Creek);
        assert!(h.state().dialogs.import_error.is_none());
        while h.state().now < 5.0 {
            h.step();
        }
        assert!(says(&h, "分享連結打不開"), "there is time to read it");
    }
    let h = open_saved(&saved, Some(&good));
    assert!(says(&h, "已載入分享的設計"));
    assert_eq!(h.state().site.id, SiteId::Valley);

    let h = open_saved(&Saved::with("{"), Some("#d=half"));
    assert!(says(&h, "以前的存檔打不開") && says(&h, "分享連結打不開"));
}

fn canvas_width(h: &Harness<'static, App>) -> f32 {
    h.state().camera.rect.width()
}

#[test]
fn collapsing_a_side_panel_gives_its_width_to_the_canvas_and_expanding_takes_it_back() {
    let mut h = open(DESKTOP);
    let full = canvas_width(&h);
    assert!(h.query_by_label("工具").is_some());

    h.get_by_label("收合工具列").click();
    h.run();
    assert!(h.query_by_label("工具").is_none(), "the tools are gone");
    assert!((canvas_width(&h) - full - 212.0).abs() < 1.0);
    assert!(h.query_by_label("收合工具列").is_none());
    assert!(
        h.query_by_label("展開工具列").is_some(),
        "the way back stays in the top bar"
    );

    h.get_by_label("收合檢視器").click();
    h.run();
    assert!((canvas_width(&h) - full - 512.0).abs() < 1.0);
    assert!(h.query_by_label("展開檢視器").is_some());

    h.get_by_label("展開工具列").click();
    h.get_by_label("展開檢視器").click();
    h.run();
    assert!((canvas_width(&h) - full).abs() < 1.0);
    assert!(h.query_by_label("工具").is_some());
}

#[test]
fn the_side_panels_fold_with_the_keyboard_and_in_test_mode_too() {
    let mut h = open(DESKTOP);
    let full = canvas_width(&h);
    h.get_by_label("▶ 載重測試").click();
    h.run_steps(2);
    h.key_press(egui::Key::Num1);
    h.key_press(egui::Key::Num2);
    h.run_steps(2);
    assert!((canvas_width(&h) - full - 512.0).abs() < 1.0);
    assert!(h.state().test.is_some(), "folding does not leave the test");
    h.key_press(egui::Key::Num1);
    h.run_steps(2);
    assert!((canvas_width(&h) - full - 300.0).abs() < 1.0);
}

#[test]
fn the_view_is_refitted_so_the_bridge_uses_the_room_a_collapsed_panel_frees() {
    let mut h = open(DESKTOP);
    let before = h.state().camera.scale;
    h.get_by_label("收合檢視器").click();
    h.run();
    h.get_by_label("收合工具列").click();
    h.run();
    assert!(h.state().camera.scale > before);
}

#[test]
fn which_panels_are_folded_is_saved_and_an_older_save_without_it_still_loads() {
    let mut h = open(DESKTOP);
    h.get_by_label("收合工具列").click();
    h.run();
    assert!(h.state().dirty_store, "the change is queued for saving");
    let text = serde_json::to_string(&h.state().store).unwrap();
    let back: Store = serde_json::from_str(&text).unwrap();
    assert!(!back.tools_open(DESKTOP[0]));
    assert!(back.inspector_open(DESKTOP[0]));

    let old = r#"{"drafts":{},"saves":[],"stars":{"creek":2},"best_cost":{},"last_site":null}"#;
    let kept: Store = serde_json::from_str(old).expect("a save from before the panels folded");
    assert_eq!(kept.stars(SiteId::Creek), 2);
}

#[test]
fn a_narrow_window_starts_with_both_panels_folded_until_the_player_chooses() {
    let mut h = open([700.0, 640.0]);
    assert!(h.query_by_label("展開工具列").is_some());
    assert!(h.query_by_label("展開檢視器").is_some());
    assert!(canvas_width(&h) > 600.0, "the canvas gets the screen");
    h.get_by_label("展開工具列").click();
    h.run();
    assert!(h.query_by_label("收合工具列").is_some());
    assert!(h.query_by_label("展開檢視器").is_some());

    let wide = open(DESKTOP);
    assert!(wide.query_by_label("收合工具列").is_some());
    assert!(wide.query_by_label("收合檢視器").is_some());
}

const PHONES: [f32; 3] = [360.0, 390.0, 430.0];

fn rects_of(h: &Harness<'static, App>, labels: &[&str]) -> Vec<(String, Rect)> {
    let mut out = Vec::new();
    for &label in labels {
        let found: Vec<Rect> = h.query_all_by_label(label).map(|n| n.rect()).collect();
        assert!(!found.is_empty(), "{label} is not on the screen");
        out.extend(found.into_iter().map(|r| (label.to_string(), r)));
    }
    out
}

fn assert_reachable(rects: &[(String, Rect)], size: [f32; 2]) {
    let screen = Rect::from_min_size(Pos2::ZERO, size.into());
    for (label, r) in rects {
        assert!(
            screen.contains_rect(*r),
            "{label} at {r:?} is cut off at {size:?}"
        );
    }
    for (i, (a, ra)) in rects.iter().enumerate() {
        for (b, rb) in &rects[i + 1..] {
            assert!(
                !ra.intersects(*rb),
                "{a} {ra:?} overlaps {b} {rb:?} at {size:?}"
            );
        }
    }
}

#[test]
fn on_a_phone_every_top_bar_control_is_on_screen_apart_and_the_fold_toggles_are_touchable() {
    for w in PHONES {
        let size = [w, 780.0];
        let mut h = open(size);
        let design = [
            "展開工具列",
            "展開檢視器",
            "臨界",
            "場地",
            "檔案",
            "復原",
            "重做",
            "▶ 載重測試",
            "爆破",
        ];
        assert_reachable(&rects_of(&h, &design), size);
        for toggle in ["展開工具列", "展開檢視器"] {
            let r = h.get_by_label(toggle).rect();
            assert!(r.width() >= 40.0 && r.height() >= 32.0, "{toggle} is {r:?}");
        }
        h.get_by_label("▶ 載重測試").click();
        h.run_steps(3);
        let test = [
            "展開工具列",
            "展開檢視器",
            "臨界",
            "場地",
            "檔案",
            "← 回到設計",
        ];
        assert_reachable(&rects_of(&h, &test), size);
    }
}

#[test]
fn on_a_phone_the_status_bar_and_the_test_controls_fit_without_overlap() {
    for w in PHONES {
        let size = [w, 780.0];
        let mut h = open(size);
        h.state_mut().load_design(reference(SiteId::Creek));
        h.run();
        let mut stable: Vec<(String, Rect)> = Vec::new();
        for part in ["✓ 結構穩定", "桿件", "節點", "最大應力比"] {
            let found: Vec<_> = h.query_all_by_label_contains(part).collect();
            assert!(!found.is_empty(), "{part} is not on the status bar");
            stable.extend(found.into_iter().map(|n| (part.to_string(), n.rect())));
        }
        assert_reachable(&stable, size);
        let mut h = open(size);
        let status = ["▲ 結構不穩定", "桿件 0", "節點 7"];
        assert_reachable(&rects_of(&h, &status), size);

        h.get_by_label("▶ 載重測試").click();
        h.run_steps(3);
        let controls = ["重來", "0.5×", "1×", "2×", "卡車位置", "變形放大"];
        let mut all = rects_of(&h, &controls);
        all.extend(rects_of(&h, &["‖暫停"]));
        assert_reachable(&all, size);
    }
}

fn charge_chips() -> Vec<String> {
    critical_core::demolition::Charge::ALL
        .iter()
        .map(|&c| format!("{}  {} 點", charge_name(c), c.points()))
        .collect()
}

#[test]
fn on_a_phone_the_demolition_controls_fit_without_overlap_before_and_after_the_blast() {
    for w in PHONES {
        let size = [w, 780.0];
        let mut h = open(size);
        h.get_by_label("爆破").click();
        h.run();
        let top = [
            "展開工具列",
            "展開檢視器",
            "臨界",
            "場地",
            "檔案",
            "← 回到設計",
            "引爆",
        ];
        let chips = charge_chips();
        let chips: Vec<&str> = chips.iter().map(String::as_str).collect();
        let mut all = rects_of(&h, &top);
        all.extend(rects_of(&h, &["還沒放炸藥"]));
        all.extend(rects_of(&h, &chips));
        assert_reachable(&all, size);
        for toggle in ["展開工具列", "展開檢視器"] {
            let r = h.get_by_label(toggle).rect();
            assert!(r.width() >= 40.0 && r.height() >= 32.0, "{toggle} is {r:?}");
        }

        h.get_by_label(chips[1]).click();
        h.run();
        assert_eq!(
            h.state().demolition.as_ref().unwrap().charge,
            critical_core::demolition::Charge::Medium,
            "without the tools panel the charge size is picked from the bar"
        );

        charge_spot(&mut h, critical_core::demolition::Spot::Joint(5));
        charge_spot(&mut h, critical_core::demolition::Spot::Joint(0));
        assert_reachable(
            &rects_of(&h, &["節點，3 根桿件交會", "拿掉這處的炸藥"]),
            size,
        );
        assert!(detonate_and_wait(&mut h));
        let mut after = rects_of(&h, &top);
        after.extend(
            h.query_all_by_label_contains("引爆完成")
                .map(|n| ("引爆完成".to_string(), n.rect())),
        );
        assert_eq!(after.len(), top.len() + 1, "the bar says the blast is over");
        after.extend(rects_of(&h, &chips));
        assert_reachable(&after, size);
        assert_reachable(&rects_of(&h, &["目標達成", "重新放炸藥"]), size);
    }
}

#[test]
fn the_side_panels_fold_in_demolition_mode_and_the_view_refits() {
    use critical_core::demolition::Charge;
    let mut h = open(DESKTOP);
    let full = canvas_width(&h);
    h.key_press(egui::Key::D);
    h.run();
    assert!(
        h.state().demolition.is_some(),
        "D opens the demolition level"
    );
    assert!(h.query_by_label("炸藥").is_some());
    assert!(h.query_by_label("成績").is_some());
    let scale = h.state().camera.scale;

    h.get_by_label("收合工具列").click();
    h.run();
    h.key_press(egui::Key::Num2);
    h.run();
    assert!(
        h.query_by_label("炸藥").is_none(),
        "the charge list folds away"
    );
    assert!(
        h.query_by_label("成績").is_none(),
        "the goal and score fold away"
    );
    assert!((canvas_width(&h) - full - 512.0).abs() < 1.0);
    assert!(h.state().camera.scale > scale, "the level is refitted");
    assert_eq!(
        h.state().demolition.as_ref().unwrap().charge,
        Charge::Small,
        "1 and 2 fold panels, they do not pick a charge"
    );

    h.key_press(egui::Key::CloseBracket);
    h.run();
    assert_eq!(
        h.state().demolition.as_ref().unwrap().charge,
        Charge::Medium
    );
    assert!(
        h.query_by_label("展開工具列").is_some(),
        "] picks a charge, it does not unfold the tools"
    );

    h.get_by_label("展開工具列").click();
    h.get_by_label("展開檢視器").click();
    h.run();
    assert!(h.query_by_label("炸藥").is_some());
    assert!(h.query_by_label("成績").is_some());

    h.key_press(egui::Key::Escape);
    h.run();
    let section = h.state().stock.section.size_mm;
    h.key_press(egui::Key::CloseBracket);
    h.run();
    assert!(h.state().demolition.is_none());
    assert!(
        h.state().stock.section.size_mm > section,
        "back in design ] steps the section again"
    );
}

#[test]
fn on_a_phone_the_cost_of_an_expensive_design_stays_clear_of_every_button() {
    for w in PHONES {
        let size = [w, 780.0];
        let mut h = open(size);
        h.state_mut().load_design(reference(SiteId::Valley));
        h.run();
        let cost = money(h.state().cost.total);
        let mut all = rects_of(
            &h,
            &[
                "展開工具列",
                "展開檢視器",
                "臨界",
                "場地",
                "檔案",
                "復原",
                "重做",
                "爆破",
                "▶ 載重測試",
                "造價",
                &cost,
            ],
        );
        for part in ["✓ 結構穩定", "桿件", "節點", "最大應力比"] {
            all.extend(
                h.query_all_by_label_contains(part)
                    .map(|n| (part.to_string(), n.rect())),
            );
        }
        assert_reachable(&all, size);

        h.get_by_label("▶ 載重測試").click();
        h.run_steps(3);
        assert_reachable(
            &rects_of(&h, &["檔案", "復原", "重做", "← 回到設計", &cost]),
            size,
        );
    }
}

fn frame_times(
    label: &str,
    h: &mut Harness<'static, App>,
    frames: usize,
    mut each: impl FnMut(&mut Harness<'static, App>, usize) -> bool,
) {
    let mut v = Vec::new();
    for i in 0..frames {
        if !each(h, i) {
            break;
        }
        let t = std::time::Instant::now();
        h.step();
        v.push(t.elapsed().as_secs_f64() * 1000.0);
    }
    v.sort_by(f64::total_cmp);
    let n = v.len();
    println!(
        "{label}: {n} frames, mean {:.2} ms, p99 {:.2} ms, max {:.2} ms",
        v.iter().sum::<f64>() / n as f64,
        v[((n as f64 * 0.99) as usize).min(n - 1)],
        v[n - 1]
    );
}

#[test]
#[ignore = "load test: cargo test --release -p critical frame_cost -- --ignored --nocapture"]
fn frame_cost_at_the_limit() {
    use critical_core::demolition::{Charge, Spot};
    let mut h = open(DESKTOP);
    let d = critical_core::reference::at_the_limit();
    h.state_mut().load_design(d.clone());
    h.run();
    let rect = Rect::from_min_max(pos2(320.0, 160.0), pos2(1040.0, 700.0));
    frame_times(
        "design, pointer sweeping the canvas",
        &mut h,
        240,
        |h, i| {
            let t = i as f32 / 240.0;
            h.hover_at(rect.lerp_inside(vec2(t, 0.5 + 0.3 * (t * 12.0).sin())));
            true
        },
    );
    h.state_mut().start_test();
    frame_times("test run playback", &mut h, 2000, |h, _| {
        !h.state().test.as_ref().is_some_and(|t| t.finished)
    });
    h.state_mut().leave_test();
    h.state_mut().start_demolish(Target::Sandbox);
    let spots = Spot::all(&h.state().demolition.as_ref().unwrap().design);
    for &s in spots.iter().step_by(3) {
        h.state_mut().add_charge(s, Charge::Small);
    }
    let pick = spots[spots.len() / 2];
    let at = pos(h.state().camera.to_screen(pick.at(&d)));
    h.state_mut().tap_spot(pick);
    frame_times(
        &format!("sandbox, {} charges, hovering one", spots.len() / 3),
        &mut h,
        120,
        |h, i| {
            h.hover_at(at + vec2((i % 3) as f32, 0.0));
            true
        },
    );
    h.state_mut().detonate();
    frame_times("sandbox blast playback", &mut h, 2000, |h, _| {
        h.state()
            .demolition
            .as_ref()
            .unwrap()
            .blast
            .as_ref()
            .is_some_and(|b| b.verdict.is_none())
    });
    for id in [SiteId::Floodplain, SiteId::Stayed] {
        h.state_mut().leave_test();
        h.state_mut().site = id.site();
        h.state_mut().start_demolish(Target::Level);
        let spots = Spot::all(&h.state().demolition.as_ref().unwrap().design);
        for &s in spots.iter().step_by(9) {
            h.state_mut().add_charge(s, Charge::Small);
        }
        h.state_mut().detonate();
        frame_times(
            &format!("{id:?} level, {} charges, blast playback", spots.len() / 9),
            &mut h,
            2000,
            |h, _| {
                h.state()
                    .demolition
                    .as_ref()
                    .unwrap()
                    .blast
                    .as_ref()
                    .is_some_and(|b| b.verdict.is_none())
            },
        );
    }
}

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

#[test]
#[ignore = "load test: cargo test --release -p critical full_store_menu -- --ignored --nocapture"]
fn full_store_menu_cost() {
    let mut h = open(DESKTOP);
    let big = critical_core::reference::at_the_limit();
    let store = &mut h.state_mut().store;
    store.save_as("第 0 座", &big).unwrap();
    let one = store.size();
    store.save_as("第 1 座", &big).unwrap();
    let kept = (STORE_BUDGET - one) / (store.size() - one) - 3;
    let entry = store.saves.pop().unwrap();
    for i in 1..kept {
        let mut save = entry.clone();
        save.name = format!("第 {i} 座");
        store.saves.push(save);
    }
    h.run();
    println!(
        "{} saves, rss {:.0} MB",
        h.state().store.saves.len(),
        rss_mb()
    );
    h.get_by_label("檔案").click();
    frame_times("open the menu", &mut h, 3, |_, _| true);
    let at = h.get_by_label("另存新檔…").rect().center();
    frame_times("menu open, pointer moving", &mut h, 60, |h, i| {
        h.hover_at(at + vec2((i % 9) as f32, (i % 7) as f32));
        true
    });
    println!("rss {:.0} MB", rss_mb());
}

#[test]
#[ignore = "load test: cargo test --release -p critical memory_stays_flat -- --ignored --nocapture"]
fn memory_stays_flat_over_many_runs_and_blasts() {
    use critical_core::demolition::{Charge, Spot};
    let mut h = open(DESKTOP);
    let big = critical_core::reference::at_the_limit();
    let start = rss_mb();
    for round in 1..=6 {
        for _ in 0..5 {
            h.state_mut().load_design(big.clone());
            h.state_mut().start_test();
            for _ in 0..400 {
                if h.state().test.as_ref().is_some_and(|t| t.finished) {
                    break;
                }
                h.step();
            }
            h.state_mut().leave_test();
            h.state_mut().site = SiteId::Stayed.site();
            h.state_mut().start_demolish(Target::Level);
            h.state_mut().add_charge(Spot::Joint(10), Charge::Small);
            h.state_mut().add_charge(Spot::Joint(25), Charge::Small);
            h.state_mut().detonate();
            for _ in 0..400 {
                if h.state()
                    .demolition
                    .as_ref()
                    .unwrap()
                    .blast
                    .as_ref()
                    .is_some_and(|b| b.verdict.is_some())
                {
                    break;
                }
                h.step();
            }
            h.state_mut().leave_test();
            h.state_mut().site = SiteId::TwoSpan.site();
        }
        println!(
            "round {round}: rss {:.0} MB (start {start:.0} MB), undo {}",
            rss_mb(),
            h.state().undo.len()
        );
    }
}

#[test]
fn regression_fb20261224a_every_save_and_menu_item_is_reachable_with_many_saves() {
    let mut h = open(crate::MIN_SIZE);
    let window = Rect::from_min_size(Pos2::ZERO, crate::MIN_SIZE.into());
    let d = warren(&SiteId::Creek.site(), 4.0, Stock::DEFAULT);
    for i in 0..60 {
        let name = format!("第 {i} 座");
        h.state_mut().store.save_as(&name, &d).unwrap();
    }
    h.run();
    h.get_by_label("檔案").click();
    h.run();
    for item in ["另存新檔…", "匯入分享連結或代碼…", "關於臨界"] {
        let r = h.get_by_label(item).rect();
        assert!(window.contains_rect(r), "{item} at {r:?} is off the window");
    }
    let site = SiteId::Creek.site().name;
    let first = h.get_by_label(&format!("第 0 座  ·  {site}")).rect();
    h.hover_at(first.center());
    h.step();
    h.event(Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -100_000.0),
        modifiers: Modifiers::NONE,
        phase: TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
    });
    h.run();
    let name = format!("第 59 座  ·  {site}");
    let last = h.get_by_label(&name);
    let r = last.rect();
    assert!(
        window.contains_rect(r),
        "the last save at {r:?} is off the window"
    );
    last.click();
    h.run();
    assert_eq!(h.state().design, d);
}

#[test]
fn regression_fb20261231b_enter_in_the_save_dialog_saves_the_design() {
    let mut h = open(DESKTOP);
    h.state_mut().load_design(reference(SiteId::Creek));
    h.state_mut().dialogs.save_as = Some(String::new());
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert!(
        h.state().dialogs.save_as.is_some() && h.state().store.saves.is_empty(),
        "an empty name saves nothing and keeps the dialog"
    );
    h.event(Event::Text("第一座".into()));
    h.run();
    h.key_press(egui::Key::Enter);
    h.run();
    assert_eq!(
        h.state().store.saves.len(),
        1,
        "Enter saves, like the button"
    );
    assert_eq!(h.state().store.saves[0].name, "第一座");
    assert!(h.state().dialogs.save_as.is_none(), "and closes the dialog");
}

#[test]
#[ignore = "prints docs/scripts/stress/places.json: where the web load test clicks at 1440x900"]
fn places_for_the_web_load_test() {
    let mut h = open([1440.0, 900.0]);
    let limit = critical_core::reference::at_the_limit();
    let place = |h: &Harness<'static, App>, name: &str, label: &str| {
        let r = rects_of(h, &[label])[0].1.center();
        format!("\"{name}\": [{:.0}, {:.0}]", r.x, r.y)
    };
    h.state_mut().load_design(limit.clone());
    for i in 0..1200 {
        let saved = critical_core::store::SavedDesign {
            name: format!("第 {i} 座"),
            site: "twospan".into(),
            code: String::new(),
        };
        h.state_mut().store.saves.push(saved);
    }
    h.run();
    let canvas = h.state().camera.rect;
    let mut out = vec![
        format!(
            "\"canvas\": [{:.0}, {:.0}, {:.0}, {:.0}]",
            canvas.min.x, canvas.min.y, canvas.max.x, canvas.max.y
        ),
        place(&h, "file", "檔案"),
    ];
    press(&mut h, "檔案");
    let first = format!("第 0 座  ·  {}", limit.site.site().name);
    out.push(place(&h, "save_as", "另存新檔…"));
    out.push(place(&h, "first_save", &first));
    h.key_press(egui::Key::Escape);
    h.run();
    h.state_mut().dialogs.save_as = Some("stress".into());
    h.run();
    out.push(place(&h, "save_ok", "儲存"));
    h.state_mut().dialogs.save_as = None;
    h.state_mut().dialogs.import = Some(String::new());
    h.run();
    let ok = rects_of(&h, &["匯入"])[0].1;
    out.push(format!(
        "\"import_box\": [{:.0}, {:.0}]",
        ok.left() + 60.0,
        ok.top() - 40.0
    ));
    h.state_mut().dialogs.import = Some("x".repeat(100_000));
    h.run();
    out.push(place(&h, "import_ok", "匯入"));
    h.state_mut().dialogs.import = None;
    h.state_mut().start_test();
    h.step();
    let slider = rects_of(&h, &["卡車位置"])[0].1;
    out.push(format!(
        "\"slider_end\": [{:.0}, {:.0}]",
        slider.right() - 2.0,
        slider.center().y
    ));
    println!("{{{}}}", out.join(", "));
}
