use std::collections::BTreeSet;

use critical_core::reference::warren;
use critical_core::session::{Mode, Session, Tool};
use critical_core::store::Store;
use critical_core::{Design, SIZES_MM, SiteId, Stock};
use gpui::{
    AppContext as _, Modifiers, MouseButton, Pixels, ScrollDelta, ScrollEvent, TestAppContext,
    TouchPhase, VisualTestContext, point, px, size,
};

use crate::bridge::Bridge;

/// A first launch opens the site empty, the way the egui edition does, with the
/// site fitted between the tools and the inspector: the first thing anyone sees.
#[gpui::test]
fn a_first_launch_shows_the_empty_site_fitted_to_the_window(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::theme::install(cx);
    });
    let handle = cx.open_window(size(px(1200.), px(800.)), |window, cx| {
        let s = Session::with_store(Store::default(), SiteId::Creek);
        let view = cx.new(|cx| Bridge::new(s, None, window, cx));
        gpui_component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let (site, design, fitted, rect) = cx
        .read_window(&handle, |b, cx| {
            let bridge = b.read(cx).view().clone().downcast::<Bridge>().unwrap();
            let s = &bridge.read(cx).s;
            (s.site.id, s.design.clone(), !s.needs_fit, s.camera.rect)
        })
        .unwrap();
    assert_eq!(site, SiteId::Creek);
    assert_eq!(design, Design::new(&SiteId::Creek.site()));
    assert!(fitted, "the first paint fits the site to the window");
    assert_eq!(
        (rect.left(), rect.right()),
        (
            crate::bridge::TOOLS_WIDTH,
            1200.0 - crate::bridge::INSPECTOR_WIDTH
        ),
        "the canvas fills the space between the two panels"
    );
    assert!(rect.height() > 600.0, "{rect:?}");
}

fn open_with(
    cx: &mut TestAppContext,
    s: Session,
    path: Option<std::path::PathBuf>,
) -> (gpui::Entity<Bridge>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::theme::install(cx);
    });
    let (root, cx) = cx.add_window_view(|window, cx| {
        let view = cx.new(|cx| Bridge::new(s, path, window, cx));
        gpui_component::Root::new(view, window, cx)
    });
    cx.run_until_parked();
    let bridge = cx.read(|cx| root.read(cx).view().clone().downcast::<Bridge>().unwrap());
    frame(cx);
    (bridge, cx)
}

fn open(cx: &mut TestAppContext) -> (gpui::Entity<Bridge>, &mut VisualTestContext) {
    open_with(
        cx,
        Session::with_store(Store::default(), SiteId::Creek),
        None,
    )
}

fn frame(cx: &mut VisualTestContext) -> usize {
    cx.update(|window, cx| {
        window.draw(cx).clear(cx);
        window.simulate_next_frame(cx)
    })
}

fn state<R>(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    f: impl FnOnce(&Session) -> R,
) -> R {
    cx.read(|cx| f(&bridge.read(cx).s))
}

fn setup(bridge: &gpui::Entity<Bridge>, cx: &mut VisualTestContext, f: impl FnOnce(&mut Session)) {
    cx.update(|_, cx| {
        bridge.update(cx, |b, cx| {
            f(&mut b.s);
            cx.notify();
        })
    });
    frame(cx);
}

fn screen(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    p: critical_core::Point,
) -> gpui::Point<Pixels> {
    let p = state(bridge, cx, |s| s.camera.to_screen(p));
    point(px(p.x), px(p.y))
}

fn click_world(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    p: critical_core::Point,
    modifiers: Modifiers,
) {
    let at = screen(bridge, cx, p);
    cx.simulate_click(at, modifiers);
    frame(cx);
}

fn center(cx: &mut VisualTestContext, selector: &'static str) -> gpui::Point<Pixels> {
    frame(cx);
    cx.debug_bounds(selector)
        .unwrap_or_else(|| panic!("nothing on screen is named {selector}"))
        .center()
}

fn tap(cx: &mut VisualTestContext, selector: &'static str) {
    let at = center(cx, selector);
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
}

fn on_screen(cx: &mut VisualTestContext, selector: &'static str) -> bool {
    frame(cx);
    cx.debug_bounds(selector).is_some()
}

fn drag(
    cx: &mut VisualTestContext,
    button: MouseButton,
    from: gpui::Point<Pixels>,
    to: gpui::Point<Pixels>,
) {
    let m = Modifiers::none();
    cx.simulate_mouse_move(from, None, m);
    cx.simulate_mouse_down(from, button, m);
    cx.simulate_mouse_move(
        point((from.x + to.x) / 2.0, (from.y + to.y) / 2.0),
        button,
        m,
    );
    cx.simulate_mouse_move(to, button, m);
    cx.simulate_mouse_up(to, button, m);
    frame(cx);
}

/// The shortcuts are the same keys as the egui edition's: people move between
/// the two and the status bar and tooltips name these keys.
#[gpui::test]
fn the_keyboard_shortcuts_reach_the_session(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    cx.simulate_keystrokes("e");
    cx.read(|cx| assert_eq!(bridge.read(cx).s.tool, Tool::Erase));
    cx.simulate_keystrokes("2");
    cx.read(|cx| assert!(!bridge.read(cx).s.store.inspector_open(1200.0)));
    cx.simulate_keystrokes("t");
    cx.read(|cx| assert_eq!(bridge.read(cx).s.mode, Mode::Test));
    cx.simulate_keystrokes("escape");
    cx.read(|cx| assert_eq!(bridge.read(cx).s.mode, Mode::Design));
}

/// While a dialog is open the keyboard belongs to it: a letter typed into a save
/// name must not switch tools or start a test behind it, and Escape closes it.
#[gpui::test]
fn an_open_dialog_takes_the_keyboard_and_escape_closes_it(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    cx.update(|_, cx| bridge.update(cx, |b, _| b.s.dialogs.about = true));
    cx.simulate_keystrokes("t");
    cx.read(|cx| assert_eq!(bridge.read(cx).s.mode, Mode::Design));
    cx.simulate_keystrokes("escape");
    cx.read(|cx| assert!(!bridge.read(cx).s.dialogs.about));
}

#[gpui::test]
fn the_sponsor_link_opens_the_support_page(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    cx.update(|_, cx| bridge.update(cx, |b, _| b.s.dialogs.about = true));
    cx.run_until_parked();
    assert_eq!(cx.opened_url(), None);
    tap(cx, "sponsor");
    assert_eq!(
        cx.opened_url().as_deref(),
        Some("https://linzeyan.github.io/zh-tw/support/")
    );
}

type Edge = [(i64, i64); 2];

fn edges(d: &Design) -> BTreeSet<Edge> {
    let key =
        |p: critical_core::Point| ((p.x * 1000.0).round() as i64, (p.y * 1000.0).round() as i64);
    d.members
        .iter()
        .map(|m| {
            let (a, b) = (key(d.joints[m.a]), key(d.joints[m.b]));
            if a <= b { [a, b] } else { [b, a] }
        })
        .collect()
}

fn with_warren(cx: &mut TestAppContext) -> (gpui::Entity<Bridge>, &mut VisualTestContext, Design) {
    let (bridge, cx) = open(cx);
    let want = warren(&SiteId::Creek.site(), 4.0, Stock::DEFAULT);
    setup(&bridge, cx, |s| s.load_design(want.clone()));
    (bridge, cx, want)
}

fn scroll(cx: &mut VisualTestContext, at: gpui::Point<Pixels>, dy: f32, modifiers: Modifiers) {
    cx.simulate_event(ScrollEvent {
        position: at,
        delta: ScrollDelta::Pixels(point(px(0.), px(dy))),
        modifiers,
        touch_phase: TouchPhase::Moved,
        source: Default::default(),
    });
    frame(cx);
}

/// Zooming has to be anchored at the pointer: with the cursor on a joint, the
/// joint must stay under it, or every zoom makes people chase the thing they
/// were looking at across the screen.
#[gpui::test]
fn command_scroll_zooms_around_the_pointer(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let at = point(px(700.), px(400.));
    let (world, scale) = state(&bridge, cx, |s| {
        (
            s.camera.to_world(critical_core::view::px(700., 400.)),
            s.camera.scale,
        )
    });
    scroll(cx, at, 200.0, Modifiers::command());
    let (after, zoomed) = state(&bridge, cx, |s| {
        (
            s.camera.to_world(critical_core::view::px(700., 400.)),
            s.camera.scale,
        )
    });
    assert!(zoomed > scale, "command and a scroll zoom in");
    assert!((after.x - world.x).abs() < 1e-3 && (after.y - world.y).abs() < 1e-3);
    scroll(cx, at, -400.0, Modifiers::command());
    let (back, out) = state(&bridge, cx, |s| {
        (
            s.camera.to_world(critical_core::view::px(700., 400.)),
            s.camera.scale,
        )
    });
    assert!(out < scale && (back.x - world.x).abs() < 1e-3);
}

/// A plain wheel or trackpad scroll moves the view and must not zoom it; the
/// drag with the middle button or the space bar held does the same by hand.
#[gpui::test]
fn scrolling_and_dragging_with_middle_button_or_space_pan_the_view(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let (c0, s0) = state(&bridge, cx, |s| (s.camera.center, s.camera.scale));
    scroll(cx, point(px(700.), px(400.)), 80.0, Modifiers::none());
    let (c1, s1) = state(&bridge, cx, |s| (s.camera.center, s.camera.scale));
    assert_eq!(s1, s0, "a plain scroll never zooms");
    assert!(
        c1.y > c0.y,
        "scrolling down moves the view down: {c0:?} {c1:?}"
    );

    drag(
        cx,
        MouseButton::Middle,
        point(px(600.), px(400.)),
        point(px(700.), px(400.)),
    );
    let c2 = state(&bridge, cx, |s| s.camera.center);
    assert!(
        c2.x < c1.x,
        "dragging right drags the world right: {c1:?} {c2:?}"
    );

    cx.simulate_keystrokes("space");
    drag(
        cx,
        MouseButton::Left,
        point(px(600.), px(400.)),
        point(px(500.), px(400.)),
    );
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
    let (c3, drawn) = state(&bridge, cx, |s| (s.camera.center, s.design.members.len()));
    assert!(c3.x > c2.x, "space and a left drag pan: {c2:?} {c3:?}");
    assert_eq!(drawn, 0, "the same drag must not draw a member");
    cx.simulate_keystrokes("f");
    frame(cx);
    let (fitted, scale) = state(&bridge, cx, |s| (!s.needs_fit, s.camera.scale));
    assert!(fitted && scale == s0, "F frames the site again");
}

/// Dragging from joint to joint is how a truss gets drawn; the egui edition had
/// a bug where this produced the wrong members, so the same drag must give the
/// same truss here.
#[gpui::test]
fn dragging_between_joints_draws_a_warren_truss_that_stands(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let want = warren(&SiteId::Creek.site(), 4.0, Stock::DEFAULT);
    for m in &want.members {
        let (a, b) = (
            screen(&bridge, cx, want.joints[m.a]),
            screen(&bridge, cx, want.joints[m.b]),
        );
        drag(cx, MouseButton::Left, a, b);
    }
    state(&bridge, cx, |s| {
        assert_eq!(edges(&s.design), edges(&want));
        assert!(s.analysis.is_stable());
    });
}

/// Escape drops the half-drawn member's start point, so the next click begins a
/// new member instead of silently completing the old one.
#[gpui::test]
fn escape_forgets_the_start_of_a_member(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let d = state(&bridge, cx, |s| s.design.clone());
    let (a, b) = (
        screen(&bridge, cx, d.joints[0]),
        screen(&bridge, cx, d.joints[1]),
    );
    cx.simulate_click(a, Modifiers::none());
    state(&bridge, cx, |s| {
        assert!(s.pending.is_some(), "the first click sets the start")
    });
    cx.simulate_keystrokes("escape");
    state(&bridge, cx, |s| assert!(s.pending.is_none()));
    cx.simulate_click(b, Modifiers::none());
    state(&bridge, cx, |s| {
        assert!(s.design.members.is_empty(), "the old start must be gone");
        assert!(s.pending.is_some());
    });
}

fn midpoint(d: &Design, m: usize) -> critical_core::Point {
    let m = &d.members[m];
    d.joints[m.a].lerp(d.joints[m.b], 0.5)
}

fn free_joint(d: &Design) -> usize {
    (0..d.joints.len())
        .find(|&j| !d.is_fixed(j) && d.joint_degree(j) > 0)
        .expect("a warren has joints that are not supports")
}

/// Selecting is the way into every edit: a click picks the member under the
/// pointer, Shift adds a second one, and a box around joints takes them all.
#[gpui::test]
fn the_select_tool_picks_adds_and_boxes(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    cx.simulate_keystrokes("v");
    let (m0, m1) = (
        screen(&bridge, cx, midpoint(&d, 0)),
        screen(&bridge, cx, midpoint(&d, 3)),
    );
    cx.simulate_click(m0, Modifiers::none());
    state(&bridge, cx, |s| {
        assert_eq!(s.selection.members, BTreeSet::from([0]));
    });
    cx.simulate_click(m1, Modifiers::shift());
    state(&bridge, cx, |s| {
        assert_eq!(s.selection.members, BTreeSet::from([0, 3]));
    });
    cx.simulate_click(m1, Modifiers::shift());
    state(&bridge, cx, |s| {
        assert_eq!(s.selection.members, BTreeSet::from([0]), "shift toggles");
    });
    let rect = state(&bridge, cx, |s| s.camera.rect);
    let from = point(px(rect.left() + 8.0), px(rect.top() + 8.0));
    let to = point(px(rect.right() - 8.0), px(rect.bottom() - 8.0));
    drag(cx, MouseButton::Left, from, to);
    state(&bridge, cx, |s| {
        assert_eq!(s.selection.joints.len(), s.design.joints.len());
        assert_eq!(s.selection.members.len(), s.design.members.len());
    });
}

/// A dragged joint moves as one undoable edit, and the arrow keys then nudge the
/// selected joint a grid step at a time.
#[gpui::test]
fn dragging_a_joint_moves_it_and_the_arrow_keys_nudge_it(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    cx.simulate_keystrokes("v");
    let j = free_joint(&d);
    let at = screen(&bridge, cx, d.joints[j]);
    let to = screen(
        &bridge,
        cx,
        d.joints[j] + critical_core::Point::new(1.0, 0.0),
    );
    drag(cx, MouseButton::Left, at, to);
    let moved = state(&bridge, cx, |s| {
        assert_eq!(s.undo.len(), 2, "the load and the move are one step each");
        s.design.joints[j]
    });
    assert!((moved.x - d.joints[j].x - 1.0).abs() < 1e-9, "{moved:?}");
    click_world(&bridge, cx, moved, Modifiers::none());
    cx.simulate_keystrokes("right");
    let nudged = state(&bridge, cx, |s| s.design.joints[j]);
    assert!((nudged.x - moved.x - 0.5).abs() < 1e-9, "{nudged:?}");
    cx.simulate_keystrokes("up");
    let up = state(&bridge, cx, |s| s.design.joints[j]);
    assert!((up.y - nudged.y - 0.5).abs() < 1e-9);
}

/// Delete takes out the selection, joints that are supports excepted, and the
/// erase tool takes what it is clicked on; both are how a mistake is removed.
#[gpui::test]
fn delete_and_the_erase_tool_remove_what_they_point_at(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    cx.simulate_keystrokes("v");
    click_world(&bridge, cx, midpoint(&d, 0), Modifiers::none());
    cx.simulate_keystrokes("delete");
    state(&bridge, cx, |s| {
        assert_eq!(s.design.members.len(), d.members.len() - 1);
        assert!(s.selection.is_empty());
    });
    cx.simulate_keystrokes("e");
    click_world(&bridge, cx, midpoint(&d, 3), Modifiers::none());
    state(&bridge, cx, |s| {
        assert_eq!(s.design.members.len(), d.members.len() - 2);
    });
}

/// The panels fold with their buttons, and the canvas takes the freed room
/// again: a folded panel that left a gap would waste the screen it was folded for.
#[gpui::test]
fn the_fold_buttons_collapse_the_panels_and_the_canvas_refits(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let before = state(&bridge, cx, |s| s.camera.rect);
    tap(cx, "toggle-tools");
    let (open_tools, rect) = state(&bridge, cx, |s| (s.store.tools_open(1920.0), s.camera.rect));
    assert!(!open_tools);
    assert_eq!(rect.left(), 0.0);
    assert_eq!(rect.right(), before.right());
    assert!(!on_screen(cx, "tool-0"), "the tool panel is gone");
    tap(cx, "toggle-inspector");
    let rect = state(&bridge, cx, |s| s.camera.rect);
    assert_eq!(rect.right(), 1920.0);
    tap(cx, "toggle-tools");
    tap(cx, "toggle-inspector");
    let rect = state(&bridge, cx, |s| s.camera.rect);
    assert_eq!(rect, before, "unfolding restores the first layout");
    assert!(on_screen(cx, "tool-0"));
}

/// Every site is one click away and its draft stays with it: switching must not
/// throw away what was drawn on the site left behind.
#[gpui::test]
fn the_site_menu_switches_sites_and_keeps_each_draft(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let before = state(&bridge, cx, |s| s.design.joints.len());
    cx.simulate_keystrokes("j");
    click_world(
        &bridge,
        cx,
        critical_core::Point::new(6.0, 3.0),
        Modifiers::none(),
    );
    let joints = state(&bridge, cx, |s| s.design.joints.len());
    assert_eq!(joints, before + 1, "the click placed a joint");
    tap(cx, "site");
    assert!(on_screen(cx, "site-1"), "the menu lists the other sites");
    tap(cx, "site-1");
    state(&bridge, cx, |s| {
        assert_eq!(s.site.id, SiteId::Valley);
        assert_eq!(s.design, Design::new(&s.site));
    });
    assert!(!on_screen(cx, "site-1"), "choosing a site closes the menu");
    tap(cx, "site");
    tap(cx, "site-0");
    state(&bridge, cx, |s| {
        assert_eq!(s.site.id, SiteId::Creek);
        assert_eq!(s.design.joints.len(), joints, "the Creek draft came back");
    });
}

/// Undo and redo are on the same keys as in every editor, ⌘Y included, and the
/// top-bar buttons do the same; a load test or a blast shows a frozen copy, so
/// stepping the real design back then would change what is not on screen.
#[gpui::test]
fn undo_and_redo_work_from_keys_and_buttons_and_stop_during_a_test(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let blank = state(&bridge, cx, |s| s.design.clone());
    cx.simulate_keystrokes("j");
    click_world(
        &bridge,
        cx,
        critical_core::Point::new(6.0, 3.0),
        Modifiers::none(),
    );
    let drawn = state(&bridge, cx, |s| s.design.clone());
    assert_ne!(drawn, blank);
    cx.simulate_keystrokes("cmd-z");
    state(&bridge, cx, |s| assert_eq!(s.design, blank));
    cx.simulate_keystrokes("shift-cmd-z");
    state(&bridge, cx, |s| assert_eq!(s.design, drawn));
    cx.simulate_keystrokes("cmd-z cmd-y");
    state(&bridge, cx, |s| {
        assert_eq!(s.design, drawn, "⌘Y redoes as well")
    });
    tap(cx, "undo");
    state(&bridge, cx, |s| assert_eq!(s.design, blank));
    tap(cx, "redo");
    state(&bridge, cx, |s| assert_eq!(s.design, drawn));

    cx.simulate_keystrokes("t");
    state(&bridge, cx, |s| assert_eq!(s.mode, Mode::Test));
    cx.simulate_keystrokes("cmd-z");
    tap(cx, "undo");
    state(&bridge, cx, |s| {
        assert_eq!(s.design, drawn, "undo is off during a test");
        assert_eq!(s.undo.len(), 1);
    });
}

/// The four tools and the three grid sizes are all reachable by button, and the
/// buttons go dead while a test runs, as the tool and the grid do not apply.
#[gpui::test]
fn the_tool_and_grid_buttons_choose_and_go_dead_during_a_test(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    for (i, tool) in Tool::ALL.into_iter().enumerate().rev() {
        tap(cx, ["tool-0", "tool-1", "tool-2", "tool-3"][i]);
        state(&bridge, cx, |s| assert_eq!(s.tool, tool));
    }
    for (i, g) in [0.25, 0.5, 1.0].into_iter().enumerate() {
        tap(cx, ["grid-0", "grid-1", "grid-2"][i]);
        state(&bridge, cx, |s| assert_eq!(s.grid, g));
    }
    setup(&bridge, cx, |s| s.start_test());
    tap(cx, "tool-1");
    tap(cx, "grid-0");
    state(&bridge, cx, |s| {
        assert_eq!(s.tool, Tool::ALL[0]);
        assert_eq!(s.grid, 1.0);
    });
}

/// The material and the section chosen on the left apply to the members that
/// are selected, so a whole group can be re-sized at once, and only become the
/// stock for new members when nothing is selected.
#[gpui::test]
fn material_section_and_slider_apply_to_the_selected_members(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    tap(cx, "material-1");
    state(&bridge, cx, |s| {
        assert_ne!(s.stock.material, Stock::DEFAULT.material);
        assert_eq!(
            s.design, d,
            "with nothing selected only the new-member stock changes"
        );
    });
    cx.simulate_keystrokes("v");
    click_world(&bridge, cx, midpoint(&d, 0), Modifiers::none());
    click_world(&bridge, cx, midpoint(&d, 3), Modifiers::shift());
    tap(cx, "material-0");
    tap(cx, "shape-0");
    tap(cx, "size-up");
    let (stock, picked) = state(&bridge, cx, |s| {
        (s.stock, [0, 3].map(|m| s.design.members[m].stock))
    });
    assert_eq!(picked, [stock; 2]);
    assert_eq!(stock.material, critical_core::MaterialId::ALL[0]);
    assert_eq!(stock.section.shape, critical_core::Shape::ALL[0]);
    state(&bridge, cx, |s| {
        assert_eq!(
            s.design.members[1].stock,
            Stock::DEFAULT,
            "others are left alone"
        );
    });
    let bar = cx.debug_bounds("size-slider").expect("the size slider");
    cx.simulate_click(
        point(bar.right() - px(0.5), bar.center().y),
        Modifiers::none(),
    );
    frame(cx);
    let last = SIZES_MM[SIZES_MM.len() - 1];
    state(&bridge, cx, |s| {
        assert_eq!(s.stock.section.size_mm, last);
        assert_eq!(s.design.members[0].stock.section.size_mm, last);
        assert_eq!(s.design.members[3].stock.section.size_mm, last);
    });
    cx.simulate_click(
        point(bar.left() + px(0.5), bar.center().y),
        Modifiers::none(),
    );
    frame(cx);
    state(&bridge, cx, |s| {
        assert_eq!(s.design.members[0].stock.section.size_mm, SIZES_MM[0]);
    });
    tap(cx, "size-up");
    state(&bridge, cx, |s| {
        assert_eq!(s.design.members[3].stock.section.size_mm, SIZES_MM[1]);
    });
}

fn open_file_menu(cx: &mut VisualTestContext, item: &'static str) {
    tap(cx, "file");
    tap(cx, item);
}

/// Saving under a name is the one way to keep a design past the site's draft;
/// typing the name and pressing Enter must save without reaching for the mouse.
#[gpui::test]
fn the_save_dialog_saves_under_the_typed_name_on_enter(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    open_file_menu(cx, "save-as");
    state(&bridge, cx, |s| assert!(s.dialogs.save_as.is_some()));
    cx.simulate_keystrokes("enter");
    state(&bridge, cx, |s| {
        assert!(s.store.saves.is_empty(), "an empty name saves nothing");
        assert!(s.dialogs.save_as.is_some());
    });
    cx.simulate_input("Warren one");
    cx.simulate_keystrokes("enter");
    state(&bridge, cx, |s| {
        assert!(s.dialogs.save_as.is_none(), "the dialog closes once saved");
        assert_eq!(s.store.saves.len(), 1);
        assert_eq!(s.store.saves[0].name, "Warren one");
        assert_eq!(s.store.saves[0].design(), Some(d.clone()));
        assert!(s.toast.is_some() && s.dirty_store);
    });
    assert!(!on_screen(cx, "save-ok"));
}

/// When the browser-sized store is full a save must fail loudly: the dialog
/// stays open with the reason on screen, never a silent loss of the design.
#[gpui::test]
fn a_full_store_keeps_the_save_dialog_open_and_shows_why(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let big = critical_core::reference::at_the_limit();
    setup(&bridge, cx, |s| {
        s.load_design(big.clone());
        s.store.save_as("0", &big).unwrap();
        let one = s.store.size();
        s.store.save_as("1", &big).unwrap();
        let entry = s.store.size() - one;
        let mut i = (critical_core::store::STORE_BUDGET - one) / entry - 3;
        for k in 2..i {
            let mut save = s.store.saves[0].clone();
            save.name = k.to_string();
            s.store.saves.push(save);
        }
        while s.store.save_as(&i.to_string(), &big).is_ok() {
            i += 1;
        }
    });
    let count = state(&bridge, cx, |s| s.store.saves.len());
    open_file_menu(cx, "save-as");
    cx.simulate_input("too many");
    tap(cx, "save-ok");
    state(&bridge, cx, |s| {
        assert_eq!(s.store.saves.len(), count, "nothing was saved");
        assert!(s.dialogs.save_as.is_some());
        assert_eq!(
            s.dialogs.save_error.as_deref(),
            Some(critical_core::readout::STORE_FULL)
        );
    });
    assert!(on_screen(cx, "dialog-error"), "the reason is shown");
    tap(cx, "dialog-cancel");
    state(&bridge, cx, |s| assert!(s.dialogs.save_as.is_none()));
}

/// A delete is one click too close to an open: the save is removed only on the
/// second press, and closing the menu in between disarms it.
#[gpui::test]
fn deleting_a_save_needs_a_second_press(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    setup(&bridge, cx, |s| {
        s.store.save_as("kept", &d).unwrap();
        s.store.save_as("doomed", &d).unwrap();
    });
    tap(cx, "file");
    tap(cx, "delete-save-1");
    state(&bridge, cx, |s| {
        assert_eq!(s.store.saves.len(), 2, "the first press only arms");
        assert_eq!(s.dialogs.confirm_delete_save, Some(1));
    });
    cx.simulate_keystrokes("escape");
    frame(cx);
    state(&bridge, cx, |s| {
        assert_eq!(s.dialogs.confirm_delete_save, None)
    });
    tap(cx, "file");
    tap(cx, "delete-save-1");
    tap(cx, "delete-save-1");
    state(&bridge, cx, |s| {
        assert_eq!(s.store.saves.len(), 1);
        assert_eq!(s.store.saves[0].name, "kept");
        assert!(s.dirty_store);
    });
}

/// A pasted design code is how designs travel between people and between the
/// two editions; garbage must be refused with a reason and the dialog kept, and
/// a good code must replace the design and be undoable.
#[gpui::test]
fn the_import_dialog_refuses_garbage_and_loads_a_code(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let site = SiteId::Creek.site();
    let mut shared = Design::new(&site);
    shared.add_member(0, 1, Stock::DEFAULT).unwrap();
    let code = critical_core::share::to_json(&shared);
    open_file_menu(cx, "import");
    state(&bridge, cx, |s| assert!(s.dialogs.import.is_some()));
    cx.simulate_input("not a design");
    tap(cx, "import-ok");
    state(&bridge, cx, |s| {
        assert!(s.dialogs.import.is_some());
        assert!(s.dialogs.import_error.is_some());
        assert!(s.design.members.is_empty());
    });
    assert!(on_screen(cx, "dialog-error"));
    cx.simulate_keystrokes("secondary-a");
    cx.simulate_input(&code);
    tap(cx, "import-ok");
    state(&bridge, cx, |s| {
        assert!(s.dialogs.import.is_none());
        assert_eq!(s.design, shared);
        assert_eq!(s.undo.len(), 1, "the import can be undone");
    });
}

/// Sharing puts the link or the code on the clipboard and in a dialog, so the
/// person sees that something was copied and can copy it again by hand.
#[gpui::test]
fn the_share_items_copy_the_link_and_the_code(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    open_file_menu(cx, "share-link");
    let link = state(&bridge, cx, |s| s.share_url(None));
    state(&bridge, cx, |s| {
        assert_eq!(s.dialogs.share.as_ref().map(|(_, text)| text), Some(&link));
    });
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()), Some(link));
    tap(cx, "share-done");
    state(&bridge, cx, |s| assert!(s.dialogs.share.is_none()));
    open_file_menu(cx, "share-code");
    let code = critical_core::share::to_json(&d);
    assert_eq!(cx.read_from_clipboard().and_then(|c| c.text()), Some(code));
    cx.simulate_keystrokes("escape");
    state(&bridge, cx, |s| assert!(s.dialogs.share.is_none()));
}

/// Opening a save loads its design, and clearing empties the site's design
/// with an undo, so neither is a way to lose work for good.
#[gpui::test]
fn opening_a_save_loads_it_and_clearing_can_be_undone(cx: &mut TestAppContext) {
    let (bridge, cx, d) = with_warren(cx);
    setup(&bridge, cx, |s| s.store.save_as("warren", &d).unwrap());
    open_file_menu(cx, "clear");
    state(&bridge, cx, |s| {
        assert!(s.design.members.is_empty());
        assert!(s.toast.is_some());
    });
    tap(cx, "file");
    tap(cx, "open-save-0");
    state(&bridge, cx, |s| assert_eq!(s.design, d));
    cx.simulate_keystrokes("cmd-z");
    state(&bridge, cx, |s| assert!(s.design.members.is_empty()));
}

fn thinnest_passing_tube() -> Stock {
    let site = SiteId::Creek.site();
    SIZES_MM
        .iter()
        .map(|&mm| Stock {
            section: critical_core::Section::new(critical_core::Shape::Tube, mm).unwrap(),
            ..Stock::DEFAULT
        })
        .find(|&s| critical_core::Analysis::run(&warren(&site, 4.0, s), &site).passed())
        .expect("some tube size carries the truck")
}

fn fails_partway() -> Design {
    let site = SiteId::Creek.site();
    SIZES_MM
        .iter()
        .map(|&mm| {
            let stock = Stock {
                material: critical_core::MaterialId::Carbon,
                section: critical_core::Section::new(critical_core::Shape::Bar, mm).unwrap(),
            };
            warren(&site, 4.0, stock)
        })
        .find(|d| {
            let mut c = critical_core::Collapse::crossing(d, &site);
            while c.first_break().is_none() && c.front().unwrap() < site.span {
                c.step(1.0 / 60.0);
            }
            c.first_break().is_some_and(|t| t > 1.0)
        })
        .expect("some bar size breaks only once the truck is well onto the bridge")
}

fn wait_for(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    what: &str,
    done: impl Fn(&Session) -> bool,
) {
    for _ in 0..600 {
        if state(bridge, cx, &done) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
        frame(cx);
    }
    panic!("{what} never happened");
}

fn idles(cx: &mut VisualTestContext) -> bool {
    cx.executor()
        .advance_clock(std::time::Duration::from_secs(2));
    (0..4).map(|_| frame(cx)).last() == Some(0)
}

fn press_space(cx: &mut VisualTestContext) {
    cx.simulate_keystrokes("space");
    cx.simulate_event(gpui::KeyUpEvent {
        keystroke: gpui::Keystroke::parse("space").unwrap(),
    });
}

/// The test bar drives the truck: play and pause (button and space bar), restart,
/// the speed buttons, and the sliders that scrub the truck and exaggerate the
/// deflection. A paused truck must stay where it is.
#[gpui::test]
fn the_test_bar_plays_pauses_restarts_scrubs_and_changes_speed(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let site = SiteId::Creek.site();
    let good = warren(&site, 4.0, thinnest_passing_tube());
    setup(&bridge, cx, |s| s.load_design(good));
    tap(cx, "start-test");
    state(&bridge, cx, |s| {
        assert_eq!(s.mode, Mode::Test);
        assert!(s.test.as_ref().unwrap().playing);
    });
    std::thread::sleep(std::time::Duration::from_millis(60));
    frame(cx);
    let moved = state(&bridge, cx, |s| s.test.as_ref().unwrap().front);
    assert!(moved > 0.0, "a playing truck advances");

    tap(cx, "play");
    let paused = state(&bridge, cx, |s| s.test.as_ref().unwrap().front);
    std::thread::sleep(std::time::Duration::from_millis(60));
    frame(cx);
    state(&bridge, cx, |s| {
        let t = s.test.as_ref().unwrap();
        assert!(!t.playing);
        assert_eq!(t.front, paused, "a paused truck stays put");
    });
    press_space(cx);
    state(&bridge, cx, |s| {
        assert!(s.test.as_ref().unwrap().playing, "space resumes")
    });
    press_space(cx);
    state(&bridge, cx, |s| {
        assert!(!s.test.as_ref().unwrap().playing, "space pauses")
    });

    for (i, speed) in [0.5, 1.0, 2.0].into_iter().enumerate() {
        tap(cx, ["speed-0", "speed-1", "speed-2"][i]);
        state(&bridge, cx, |s| {
            assert_eq!(s.test.as_ref().unwrap().speed, speed)
        });
    }

    let bar = cx.debug_bounds("truck-slider").expect("the truck slider");
    cx.simulate_click(bar.center(), Modifiers::none());
    frame(cx);
    state(&bridge, cx, |s| {
        let t = s.test.as_ref().unwrap();
        let half = t.end() / 2.0;
        assert!(
            (t.front - half).abs() < t.end() * 0.15,
            "{} of {}",
            t.front,
            t.end()
        );
        assert!(!t.playing, "scrubbing pauses");
    });

    let before = state(&bridge, cx, |s| s.test.as_ref().unwrap().exaggeration);
    let ex = cx
        .debug_bounds("exaggeration-slider")
        .expect("the exaggeration slider");
    cx.simulate_click(
        point(ex.right() - px(0.5), ex.center().y),
        Modifiers::none(),
    );
    frame(cx);
    state(&bridge, cx, |s| {
        assert!(s.test.as_ref().unwrap().exaggeration > before);
    });

    tap(cx, "restart");
    state(&bridge, cx, |s| {
        let t = s.test.as_ref().unwrap();
        assert!(t.front < 0.5 && t.playing && t.speed == 1.0);
    });
    tap(cx, "play");
    cx.simulate_keystrokes("r");
    state(&bridge, cx, |s| {
        assert!(s.test.as_ref().unwrap().playing, "R restarts")
    });
}

/// A bridge that holds earns its stars and offers the next step; the card
/// stops the animation clock, because a finished test that keeps redrawing
/// burns the battery of anyone who leaves the window open.
#[gpui::test]
fn a_passing_test_shows_its_card_records_stars_and_stops_repainting(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let site = SiteId::Creek.site();
    let good = warren(&site, 4.0, thinnest_passing_tube());
    setup(&bridge, cx, |s| s.load_design(good));
    tap(cx, "start-test");
    assert!(!idles(cx), "a moving truck keeps asking for the next frame");
    assert!(!on_screen(cx, "result"));
    let bar = cx.debug_bounds("truck-slider").expect("the truck slider");
    cx.simulate_click(
        point(bar.right() - px(0.5), bar.center().y),
        Modifiers::none(),
    );
    press_space(cx);
    wait_for(&bridge, cx, "the truck reaching the far bank", |s| {
        s.test.as_ref().unwrap().finished
    });
    frame(cx);
    state(&bridge, cx, |s| {
        assert!(s.analysis.passed());
        assert!(s.store.stars(SiteId::Creek) >= 1);
    });
    assert!(on_screen(cx, "result"), "the result card appears");
    assert!(idles(cx), "nothing moves, so nothing asks for a frame");
    tap(cx, "card-secondary");
    state(&bridge, cx, |s| {
        let t = s.test.as_ref().unwrap();
        assert!(t.playing && t.front < 1.0, "look again restarts the test");
    });
    assert!(!on_screen(cx, "result"));
    let bar = cx.debug_bounds("truck-slider").expect("the truck slider");
    cx.simulate_click(
        point(bar.right() - px(0.5), bar.center().y),
        Modifiers::none(),
    );
    press_space(cx);
    wait_for(&bridge, cx, "the second run finishing", |s| {
        s.test.as_ref().unwrap().finished
    });
    tap(cx, "card-primary");
    state(&bridge, cx, |s| {
        assert_eq!(s.mode, Mode::Design);
        assert!(
            s.selection.is_empty(),
            "a bridge that held has no failed members"
        );
    });
}

/// A bridge that fails plays its collapse to the end, and the card then
/// sends the person back to the design with the failed members selected.
#[gpui::test]
fn a_failing_test_collapses_shows_its_card_and_selects_the_failed_members(cx: &mut TestAppContext) {
    let (bridge, cx) = open(cx);
    let weak = fails_partway();
    setup(&bridge, cx, |s| s.load_design(weak));
    tap(cx, "start-test");
    let bar = cx.debug_bounds("truck-slider").expect("the truck slider");
    cx.simulate_click(
        point(bar.right() - px(0.5), bar.center().y),
        Modifiers::none(),
    );
    press_space(cx);
    wait_for(&bridge, cx, "the collapse", |s| {
        s.test.as_ref().unwrap().finished
    });
    frame(cx);
    assert!(on_screen(cx, "result"));
    assert!(idles(cx), "a finished collapse stops asking for frames");
    let failed = state(&bridge, cx, |s| s.test.as_ref().unwrap().failed_members());
    assert!(!failed.is_empty());
    tap(cx, "card-primary");
    state(&bridge, cx, |s| {
        assert_eq!(s.mode, Mode::Design);
        assert_eq!(
            s.selection.members.iter().copied().collect::<Vec<_>>(),
            failed
        );
    });
}

fn level_spot(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    member: usize,
) -> critical_core::demolition::Spot {
    state(bridge, cx, |s| {
        let d = &s.demolition.as_ref().unwrap().design;
        let m = &d.members[member];
        let mid = d.joints[m.a].lerp(d.joints[m.b], 0.5);
        critical_core::demolition::Spot::on_member(d, member, mid)
    })
}

fn spot_screen(
    bridge: &gpui::Entity<Bridge>,
    cx: &mut VisualTestContext,
    spot: critical_core::demolition::Spot,
) -> gpui::Point<Pixels> {
    let at = state(bridge, cx, |s| {
        spot.at(&s.demolition.as_ref().unwrap().design)
    });
    screen(bridge, cx, at)
}

fn charges(bridge: &gpui::Entity<Bridge>, cx: &mut VisualTestContext) -> usize {
    state(bridge, cx, |s| s.demolition.as_ref().unwrap().plan.len())
}

/// A click on a member or joint places a charge and opens its card, a right
/// click takes it back, and the card's own buttons add, remove and close, as
/// the egui edition does: placing charges is the whole game.
#[gpui::test]
fn clicks_place_and_remove_charges_and_the_spot_card_edits_them(cx: &mut TestAppContext) {
    use critical_core::demolition::{Charge, STACK_MAX};
    let (bridge, cx) = open(cx);
    tap(cx, "start-demolish");
    state(&bridge, cx, |s| {
        assert_eq!(s.mode, Mode::Demolish);
        assert_eq!(s.demolition.as_ref().unwrap().charge, Charge::Small);
    });
    let spot = level_spot(&bridge, cx, 8);
    let at = spot_screen(&bridge, cx, spot);
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    state(&bridge, cx, |s| {
        let d = s.demolition.as_ref().unwrap();
        assert_eq!(d.plan[&spot].count(Charge::Small), 1);
        assert_eq!(d.selected, Some(spot), "the new charge opens its card");
    });
    assert!(on_screen(cx, "spot-card"));
    cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::none());
    cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::none());
    frame(cx);
    assert_eq!(
        charges(&bridge, cx),
        0,
        "a right click takes the charge off"
    );
    assert!(!on_screen(cx, "spot-card"));

    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    tap(cx, "more-1");
    tap(cx, "more-0");
    state(&bridge, cx, |s| {
        let stack = s.demolition.as_ref().unwrap().plan[&spot];
        assert_eq!(
            (stack.count(Charge::Small), stack.count(Charge::ALL[1])),
            (2, 1)
        );
    });
    tap(cx, "less-1");
    state(&bridge, cx, |s| {
        assert_eq!(
            s.demolition.as_ref().unwrap().plan[&spot].count(Charge::ALL[1]),
            0
        );
    });
    for _ in 0..STACK_MAX + 2 {
        tap(cx, "more-0");
    }
    state(&bridge, cx, |s| {
        assert_eq!(
            s.demolition.as_ref().unwrap().plan[&spot].count(Charge::Small),
            STACK_MAX
        );
    });
    tap(cx, "spot-close");
    state(&bridge, cx, |s| {
        let d = s.demolition.as_ref().unwrap();
        assert!(d.selected.is_none() && d.plan.len() == 1);
    });
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    tap(cx, "spot-drop");
    assert_eq!(charges(&bridge, cx), 0);
    assert!(!on_screen(cx, "spot-card"));
}

/// The charge size on the left and the [ ] keys choose what the next click
/// places, and Clear empties the plan; only an armed (not yet fired) bridge
/// accepts either.
#[gpui::test]
fn the_charge_buttons_and_brackets_pick_the_size_and_clear_empties_the_plan(
    cx: &mut TestAppContext,
) {
    use critical_core::demolition::Charge;
    let (bridge, cx) = open(cx);
    tap(cx, "start-demolish");
    tap(cx, "charge-2");
    state(&bridge, cx, |s| {
        assert_eq!(s.demolition.as_ref().unwrap().charge, Charge::ALL[2])
    });
    cx.simulate_keystrokes("[");
    state(&bridge, cx, |s| {
        assert_eq!(s.demolition.as_ref().unwrap().charge, Charge::ALL[1])
    });
    cx.simulate_keystrokes("]");
    state(&bridge, cx, |s| {
        assert_eq!(s.demolition.as_ref().unwrap().charge, Charge::ALL[2])
    });
    let spot = level_spot(&bridge, cx, 8);
    let at = spot_screen(&bridge, cx, spot);
    cx.simulate_click(at, Modifiers::none());
    frame(cx);
    state(&bridge, cx, |s| {
        assert_eq!(
            s.demolition.as_ref().unwrap().plan[&spot].count(Charge::ALL[2]),
            1
        );
    });
    tap(cx, "clear-charges");
    assert_eq!(charges(&bridge, cx), 0);
    tap(cx, "target-1");
    state(&bridge, cx, |s| {
        assert_eq!(
            s.demolition.as_ref().unwrap().target,
            critical_core::session::Target::Sandbox
        );
    });
}

/// The two-point plan that wins the Creek level must bring it down, show the
/// card, save the fewest points, and the card must then be able to go back to
/// a fresh plan; this is what a player does from first charge to a result.
#[gpui::test]
fn detonating_the_winning_plan_shows_the_card_and_saves_the_points(cx: &mut TestAppContext) {
    use critical_core::demolition::{Level, Spot};
    let (bridge, cx) = open(cx);
    tap(cx, "start-demolish");
    let (a, b) = (
        spot_screen(&bridge, cx, Spot::Joint(2)),
        spot_screen(&bridge, cx, Spot::Joint(0)),
    );
    cx.simulate_click(a, Modifiers::none());
    cx.simulate_click(b, Modifiers::none());
    frame(cx);
    assert_eq!(charges(&bridge, cx), 2);
    tap(cx, "detonate");
    state(&bridge, cx, |s| {
        assert!(s.demolition.as_ref().unwrap().blast.is_some());
    });
    wait_for(&bridge, cx, "the blast settling", |s| {
        s.demolition
            .as_ref()
            .unwrap()
            .blast
            .as_ref()
            .unwrap()
            .verdict
            .is_some()
    });
    frame(cx);
    state(&bridge, cx, |s| {
        let d = s.demolition.as_ref().unwrap();
        assert!(d.blast.as_ref().unwrap().verdict.as_ref().unwrap().achieved);
        assert_eq!(
            s.store.demolition_best(SiteId::Creek),
            Some(Level::of(SiteId::Creek).par)
        );
        assert!(s.dirty_store);
    });
    assert!(on_screen(cx, "result"));
    assert!(idles(cx), "a settled blast stops asking for frames");
    tap(cx, "card-primary");
    state(&bridge, cx, |s| {
        let d = s.demolition.as_ref().unwrap();
        assert!(d.blast.is_none(), "try again re-arms the same plan");
        assert_eq!(d.plan.len(), 2);
    });
    tap(cx, "detonate");
    wait_for(&bridge, cx, "the second blast", |s| {
        s.demolition
            .as_ref()
            .unwrap()
            .blast
            .as_ref()
            .unwrap()
            .verdict
            .is_some()
    });
    frame(cx);
    tap(cx, "card-secondary");
    assert_eq!(charges(&bridge, cx), 0, "the second button clears the plan");
    tap(cx, "back");
    state(&bridge, cx, |s| {
        assert_eq!(s.mode, Mode::Design);
        assert!(
            s.design.members.is_empty(),
            "a level never touches the player's design"
        );
    });
}

/// A message tells the person what just happened and must go away by itself;
/// one that stays would cover the next, and keep the window repainting for good.
#[gpui::test]
fn a_toast_expires_by_itself_and_stops_the_repainting(cx: &mut TestAppContext) {
    let (bridge, cx, _) = with_warren(cx);
    open_file_menu(cx, "clear");
    state(&bridge, cx, |s| assert!(s.toast.is_some()));
    assert!(!idles(cx), "a message on screen keeps the clock running");
    std::thread::sleep(std::time::Duration::from_millis(2400));
    frame(cx);
    state(&bridge, cx, |s| {
        assert!(s.toast.is_none(), "the message timed out")
    });
    assert!(idles(cx));
}

fn temp_save(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("critical-gpui-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    dir.join("app.ron")
}

/// An edit reaches the shared save file two seconds later without any button,
/// and a closing window writes whatever is still waiting, so a crash or a quit
/// loses at most the last two seconds of work.
#[gpui::test]
fn edits_are_written_to_the_save_file_after_two_seconds_and_on_quit(cx: &mut TestAppContext) {
    let path = temp_save("autosave");
    let (bridge, cx) = open_with(
        cx,
        Session::with_store(Store::default(), SiteId::Creek),
        Some(path.clone()),
    );
    assert!(!path.exists(), "opening writes nothing");
    cx.simulate_keystrokes("j");
    click_world(
        &bridge,
        cx,
        critical_core::Point::new(6.0, 3.0),
        Modifiers::none(),
    );
    let drawn = state(&bridge, cx, |s| s.design.clone());
    assert!(state(&bridge, cx, |s| s.dirty_store));
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1500));
    cx.run_until_parked();
    assert!(!path.exists(), "it waits for the two seconds");
    cx.executor()
        .advance_clock(std::time::Duration::from_millis(1000));
    cx.run_until_parked();
    let saved = crate::persist::load(&path);
    assert_eq!(saved.draft(SiteId::Creek), Some(drawn.clone()));
    assert_eq!(saved.last_site.as_deref(), Some("creek"));
    assert!(!state(&bridge, cx, |s| s.dirty_store));

    click_world(
        &bridge,
        cx,
        critical_core::Point::new(8.0, 3.0),
        Modifiers::none(),
    );
    let later = state(&bridge, cx, |s| s.design.clone());
    assert_ne!(later, drawn);
    cx.cx.update(|cx| cx.shutdown());
    assert_eq!(
        crate::persist::load(&path).draft(SiteId::Creek),
        Some(later)
    );
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

/// The save file goes unread when it is cut short or written by hand. The next
/// autosave used to replace it with an empty one, and nothing said so.
#[gpui::test]
fn regression_fb20261231c_a_save_that_cannot_be_read_is_kept_and_the_player_is_told(
    cx: &mut TestAppContext,
) {
    let path = temp_save("damaged");
    let dir = path.parent().unwrap().to_path_buf();
    std::fs::create_dir_all(&dir).unwrap();
    let damaged = "{\"critical\": \"{\\\"drafts\\\":";
    std::fs::write(&path, damaged).unwrap();
    let s = crate::start(Some(&path), None);
    let (bridge, cx) = open_with(cx, s, Some(path.clone()));
    state(&bridge, cx, |s| {
        let said = s.toast.as_ref().map_or("", |t| &t.text);
        assert!(said.contains("以前的存檔打不開"), "{said}");
        assert!(said.contains("app.ron.damaged-"), "{said}");
    });
    cx.update(|_, cx| bridge.update(cx, |b, _| b.save()));
    let kept: Vec<_> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .filter(|p| *p != path)
        .collect();
    assert_eq!(kept.len(), 1, "{kept:?}");
    assert_eq!(std::fs::read_to_string(&kept[0]).unwrap(), damaged);

    let again = crate::start(Some(&path), None);
    assert!(again.toast.is_none(), "it is said once");
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

/// Half a link used to open the usual window without a word, as if it had been
/// an empty design.
#[gpui::test]
fn regression_fb20261231d_a_link_that_does_not_open_says_so(cx: &mut TestAppContext) {
    let link =
        critical_core::share::link_fragment(&warren(&SiteId::Valley.site(), 4.0, Stock::DEFAULT));
    let s = crate::start(None, Some(&link[..link.len() / 2]));
    let (bridge, cx) = open_with(cx, s, None);
    state(&bridge, cx, |s| {
        let said = s.toast.as_ref().map_or("", |t| &t.text);
        assert!(said.contains("分享連結打不開"), "{said}");
        assert_eq!(s.site.id, SiteId::Creek);
    });
    let s = crate::start(None, Some(&link));
    assert_eq!(s.site.id, SiteId::Valley);
}

/// A shared link given on the command line opens straight onto that design:
/// the site is the link's, the view is fitted to it, and its members can be
/// picked on the canvas, not merely present in memory.
#[gpui::test]
fn a_shared_link_opens_the_window_on_its_design(cx: &mut TestAppContext) {
    let shared = critical_core::reference::reference(SiteId::Valley);
    let link = format!(
        "{}{}",
        critical_core::store::PUBLIC_URL,
        critical_core::share::link_fragment(&shared)
    );
    let mut s = Session::new(Store::default());
    assert!(s.import(&link));
    let (bridge, cx) = open_with(cx, s, None);
    state(&bridge, cx, |s| {
        assert_eq!(s.site.id, SiteId::Valley);
        assert_eq!(s.design, shared);
        assert!(!s.needs_fit, "the first paint fits the shared site");
        assert!(s.toast.is_some(), "the import says what it loaded");
    });
    cx.simulate_keystrokes("v");
    let d = shared;
    let m = (0..d.members.len())
        .find(|&m| d.joints[d.members[m].a].x < d.joints[d.members[m].b].x - 1.0)
        .unwrap();
    click_world(&bridge, cx, midpoint(&d, m), Modifiers::none());
    state(&bridge, cx, |s| {
        assert_eq!(s.selection.members, BTreeSet::from([m]))
    });
    let mut s = Session::new(Store::default());
    assert!(!s.import("#d=garbage"));
    assert_eq!(
        s.site.id,
        SiteId::Creek,
        "a bad link leaves the usual start"
    );
}
/// A long list of saves must not push the rest of the menu, or the saves
/// themselves, out of the window: they could not be opened or deleted.
#[gpui::test]
fn regression_fb20261224d_every_save_and_menu_item_is_reachable_with_many_saves(
    cx: &mut TestAppContext,
) {
    let (bridge, cx, d) = with_warren(cx);
    let window =
        cx.update(|window, _| gpui::Bounds::new(point(px(0.), px(0.)), window.viewport_size()));
    setup(&bridge, cx, |s| {
        for i in 0..60 {
            s.store.save_as(&format!("第 {i} 座"), &d).unwrap();
        }
        s.clear_design();
    });
    tap(cx, "file");
    for item in ["save-as", "import", "about"] {
        let r = cx.debug_bounds(item).expect(item);
        assert!(
            window.contains(&r.origin) && window.contains(&r.bottom_right()),
            "{item} at {r:?} is off the window"
        );
    }
    let first = center(cx, "open-save-0");
    scroll(cx, first, -100_000.0, Modifiers::none());
    let r = cx
        .debug_bounds("open-save-59")
        .expect("the last save is laid out");
    assert!(
        window.contains(&r.origin) && window.contains(&r.bottom_right()),
        "the last save at {r:?} is off the window"
    );
    tap(cx, "open-save-59");
    state(&bridge, cx, |s| assert_eq!(s.design, d));
}

/// The panel promises to play how an unstable design gives way; a ghost that
/// only moves when the pointer does shows one frozen frame of it. It must also
/// stop, or an idle window burns CPU for as long as the design stays unstable.
#[gpui::test]
fn regression_fb20261224b_an_unstable_design_plays_its_mechanism_and_then_stops(
    cx: &mut TestAppContext,
) {
    let (bridge, cx) = open(cx);
    setup(&bridge, cx, |s| {
        let mut d = Design::new(&s.site);
        let top = d
            .add_joint(&s.site, critical_core::Point::new(2.0, 3.0))
            .unwrap();
        d.add_member(0, top, Stock::DEFAULT).unwrap();
        d.add_member(top, 1, Stock::DEFAULT).unwrap();
        s.load_design(d);
        assert!(!s.analysis.is_stable());
    });
    assert!(
        frame(cx) > 0,
        "nothing asked for the next frame of the mechanism"
    );
    std::thread::sleep(std::time::Duration::from_millis(3400));
    assert!(idles(cx), "the mechanism never stops repainting");
}

/// A window left alone paints nothing, so its clock stands still; a key pressed
/// after that must still show its message for the full time.
#[gpui::test]
fn regression_fb20261224c_a_message_after_a_quiet_spell_is_still_shown(cx: &mut TestAppContext) {
    let (bridge, cx, _) = with_warren(cx);
    setup(&bridge, cx, |s| {
        s.selection.clear();
        s.selection.joints.insert(0);
    });
    cx.simulate_keystrokes("v");
    assert!(idles(cx));
    std::thread::sleep(std::time::Duration::from_millis(3600));
    cx.simulate_keystrokes("delete");
    frame(cx);
    state(&bridge, cx, |s| {
        assert!(
            s.toast.is_some(),
            "the message was gone before it was drawn"
        )
    });
}

mod stress;
