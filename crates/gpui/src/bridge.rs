use critical_core::session::Session;
use critical_core::store::Store;
use critical_core::{SiteId, reference, scene};
use gpui::{Context, IntoElement, Render, Window, canvas, div, prelude::*};

use crate::paint::{self, Fonts, from_bounds};

pub struct Bridge {
    pub s: Session,
}

impl Bridge {
    pub fn new(id: SiteId) -> Self {
        let mut s = Session::with_store(Store::default(), id);
        s.load_design(reference::reference(id));
        Bridge { s }
    }
}

impl Render for Bridge {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let this = cx.entity();
        div().size_full().child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| {
                    let drawn = this.update(cx, |b, _| {
                        let s = &mut b.s;
                        s.camera.rect = from_bounds(bounds);
                        if s.needs_fit && s.camera.rect.width() > 50.0 {
                            s.camera.fit(&s.site);
                            s.needs_fit = false;
                        }
                        scene::canvas(s, None, &Fonts(window.text_system()))
                    });
                    paint::draw(window, cx, &drawn.shapes);
                },
            )
            .size_full(),
        )
    }
}
