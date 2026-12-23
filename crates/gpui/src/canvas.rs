use critical_core::scene::{self, Cursor};
use critical_core::session::{Mode, Session};
use critical_core::view::{Px, px as cpx};
use gpui::{
    Context, CursorStyle, InteractiveElement, IntoElement, MouseButton, MouseDownEvent,
    MouseMoveEvent, MouseUpEvent, ParentElement, PinchEvent, Pixels, Point, ScrollDelta,
    ScrollEvent, Styled, Window, canvas, div, px,
};

use crate::bridge::Bridge;
use crate::paint::{self, Fonts, from_bounds};

const DRAG_START: f32 = 4.0;

#[derive(Default)]
pub struct Pointer {
    pub hover: Option<Px>,
    press: Option<(MouseButton, Px, bool)>,
    dragging: bool,
    last: Px,
    pub space: bool,
}

fn at(p: Point<Pixels>) -> Px {
    cpx(f32::from(p.x), f32::from(p.y))
}

fn pan_button(s: &Session, button: MouseButton, space: bool) -> bool {
    button == MouseButton::Middle
        || button == MouseButton::Right && s.mode == Mode::Test
        || button == MouseButton::Left && space
}

impl Pointer {
    pub fn pressed(&self) -> bool {
        self.press.is_some()
    }
}

impl Bridge {
    fn mouse_down(&mut self, e: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
        let p = at(e.position);
        let shift = e.modifiers.shift || e.modifiers.platform;
        self.pointer.press = Some((e.button, p, shift));
        self.pointer.dragging = false;
        self.pointer.last = p;
        if pan_button(&self.s, e.button, self.pointer.space) {
            self.s.start_pan();
        }
        cx.notify();
    }

    fn mouse_move(&mut self, e: &MouseMoveEvent, _: &mut Window, cx: &mut Context<Self>) {
        let p = at(e.position);
        self.pointer.hover = Some(p);
        if let Some((button, from, shift)) = self.pointer.press {
            if self.s.panning() {
                self.s.camera.pan(p - self.pointer.last);
            } else if button == MouseButton::Left && self.s.mode != Mode::Test {
                if !self.pointer.dragging && from.distance(p) > DRAG_START {
                    self.pointer.dragging = true;
                    self.s.drag_start(from, shift);
                }
                if self.pointer.dragging {
                    self.s.drag_to(p);
                }
            }
        }
        self.pointer.last = p;
        cx.notify();
    }

    fn mouse_up(&mut self, e: &MouseUpEvent, _: &mut Window, cx: &mut Context<Self>) {
        let p = at(e.position);
        let Some((button, _, shift)) = self.pointer.press.take() else {
            return;
        };
        if self.s.panning() {
            self.s.end_pan();
        } else if self.s.mode != Mode::Test {
            match button {
                MouseButton::Left if self.pointer.dragging => self.s.drag_end(Some(p), shift),
                MouseButton::Left => self.s.click(p, shift),
                MouseButton::Right => self.s.secondary_click(Some(p)),
                _ => {}
            }
        }
        self.pointer.dragging = false;
        cx.notify();
    }

    fn scroll(&mut self, e: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let delta = match e.delta {
            ScrollDelta::Pixels(d) => cpx(f32::from(d.x), f32::from(d.y)),
            ScrollDelta::Lines(d) => cpx(d.x * 40.0, d.y * 40.0),
        };
        if e.modifiers.platform || e.modifiers.control {
            self.s
                .camera
                .zoom_at(at(e.position), (delta.y / 200.0).exp());
        } else {
            self.s.camera.pan(delta);
        }
        cx.notify();
    }

    fn pinch(&mut self, e: &PinchEvent, _: &mut Window, cx: &mut Context<Self>) {
        self.s.camera.zoom_at(at(e.position), 1.0 + e.delta);
        cx.notify();
    }

    pub fn canvas(&mut self, cx: &mut Context<Self>) -> gpui::AnyElement {
        let this = cx.entity();
        let cursor = match self.cursor {
            Cursor::Default => CursorStyle::Arrow,
            Cursor::Grabbing => CursorStyle::ClosedHand,
            Cursor::Crosshair => CursorStyle::Crosshair,
            Cursor::PointingHand => CursorStyle::PointingHand,
        };
        let cursor = if self.s.panning() {
            CursorStyle::ClosedHand
        } else {
            cursor
        };
        div()
            .id("canvas")
            .flex_1()
            .h_full()
            .min_w(px(0.))
            .overflow_hidden()
            .cursor(cursor)
            .on_mouse_down(MouseButton::Left, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::mouse_down))
            .on_mouse_down(MouseButton::Middle, cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_exit(cx.listener(|this, _, _, cx| {
                this.pointer.hover = None;
                cx.notify();
            }))
            .on_scroll(cx.listener(Self::scroll))
            .on_pinch(cx.listener(Self::pinch))
            .child(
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
                            let hover = b.pointer.hover.filter(|p| s.camera.rect.contains(*p));
                            let drawn = scene::canvas(s, hover, &Fonts(window.text_system()));
                            b.cursor = drawn.cursor;
                            b.tooltip = drawn.tooltip.clone();
                            drawn
                        });
                        if drawn.animating {
                            window.request_animation_frame();
                        }
                        paint::draw(window, cx, &drawn.shapes);
                    },
                )
                .size_full(),
            )
            .into_any_element()
    }
}
