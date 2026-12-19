use critical_core::{SiteId, reference};
use gpui::{AppContext as _, TestAppContext, px, size};

use crate::bridge::Bridge;

/// The window opens on the site with the design core built for it, fitted to
/// the window: the first thing anyone sees, and the base every later gpui
/// screen stands on.
#[gpui::test]
fn the_window_shows_the_reference_bridge_of_its_site(cx: &mut TestAppContext) {
    cx.update(|cx| {
        gpui_component::init(cx);
        crate::theme::install(cx);
    });
    let handle = cx.open_window(size(px(1200.), px(800.)), |_, _| Bridge::new(SiteId::Creek));
    cx.run_until_parked();
    let (site, design, fitted, rect) = cx
        .read_window(&handle, |b, cx| {
            let s = &b.read(cx).s;
            (s.site.id, s.design.clone(), !s.needs_fit, s.camera.rect)
        })
        .unwrap();
    assert_eq!(site, SiteId::Creek);
    assert_eq!(design, reference::reference(SiteId::Creek));
    assert!(fitted, "the first paint fits the site to the window");
    assert!(rect.width() > 1000.0 && rect.height() > 600.0, "{rect:?}");
}
