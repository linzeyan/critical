use std::path::PathBuf;
use std::time::{Duration, Instant};

use critical_core::palette;
use critical_core::scene::Cursor;
use critical_core::session::{Key, Session};
use gpui::{
    AppContext as _, Context, Entity, FocusHandle, InteractiveElement, IntoElement, KeyDownEvent,
    ParentElement, Render, Styled, Subscription, UniformListScrollHandle, Window, div, px,
};
use gpui_component::input::{InputEvent, InputState, TextareaState};
use gpui_component::slider::{SliderEvent, SliderState};
use gpui_component::{h_flex, v_flex};

use crate::canvas::Pointer;
use crate::theme::color;

pub const TOOLS_WIDTH: f32 = 212.0;
pub const INSPECTOR_WIDTH: f32 = 300.0;

pub struct Bridge {
    pub s: Session,
    pub focus: FocusHandle,
    pub pointer: Pointer,
    pub cursor: Cursor,
    pub tooltip: Option<String>,
    pub chart_hover: Option<(usize, critical_core::view::Px)>,
    pub save_name: Entity<InputState>,
    pub import_text: Entity<TextareaState>,
    pub share_text: Entity<TextareaState>,
    pub size: Entity<SliderState>,
    pub truck: Entity<SliderState>,
    pub exaggeration: Entity<SliderState>,
    pub slider_max: [f32; 3],
    pub file_open: bool,
    pub saves_scroll: UniformListScrollHandle,
    pub site_open: bool,
    started: Instant,
    last: f64,
    path: Option<PathBuf>,
    _subs: Vec<Subscription>,
}

impl Bridge {
    pub fn new(
        s: Session,
        path: Option<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let save_name = cx.new(|cx| InputState::new(window, cx).placeholder("例如：第一座 Warren"));
        let import_text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let share_text = cx.new(|cx| TextareaState::new(window, cx).auto_grow(3, 8));
        let last = critical_core::SIZES_MM.len() as f32 - 1.0;
        let size = cx.new(|_| SliderState::new().min(0.).max(last).step(1.));
        let truck = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.01));
        let exaggeration = cx.new(|_| SliderState::new().min(0.).max(1.).step(0.1));
        let subs = vec![
            cx.on_app_quit(|b, _| {
                b.save();
                async {}
            }),
            cx.subscribe_in(&save_name, window, Self::save_name_event),
            cx.subscribe_in(&size, window, Self::size_event),
            cx.subscribe_in(&truck, window, Self::truck_event),
            cx.subscribe_in(&exaggeration, window, Self::exaggeration_event),
        ];
        let focus = cx.focus_handle();
        window.focus(&focus, cx);
        if path.is_some() {
            cx.spawn(async move |this, cx| {
                loop {
                    cx.background_executor().timer(Duration::from_secs(2)).await;
                    if this.update(cx, |b, _| b.save_if_dirty()).is_err() {
                        break;
                    }
                }
            })
            .detach();
        }
        Bridge {
            s,
            focus,
            pointer: Pointer::default(),
            cursor: Cursor::Default,
            tooltip: None,
            chart_hover: None,
            save_name,
            import_text,
            share_text,
            size,
            truck,
            exaggeration,
            slider_max: [last, 1.0, 1.0],
            file_open: false,
            saves_scroll: UniformListScrollHandle::new(),
            site_open: false,
            started: Instant::now(),
            last: 0.0,
            path,
            _subs: subs,
        }
    }

    pub fn save_if_dirty(&mut self) {
        if self.s.dirty_store {
            self.save();
        }
    }

    pub fn save(&mut self) {
        let Some(path) = &self.path else { return };
        self.s.store.last_site = Some(self.s.site.id.key().to_string());
        if crate::persist::save(path, &self.s.store).is_ok() {
            self.s.dirty_store = false;
        }
    }

    fn save_name_event(
        &mut self,
        _: &Entity<InputState>,
        e: &InputEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let InputEvent::PressEnter { .. } = e {
            self.confirm_save(window, cx);
        }
    }

    fn size_event(
        &mut self,
        _: &Entity<SliderState>,
        e: &SliderEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SliderEvent::Change(v) = e {
            self.set_size_index(v.start().round() as usize);
            cx.notify();
        }
    }

    fn truck_event(
        &mut self,
        _: &Entity<SliderState>,
        e: &SliderEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let SliderEvent::Change(v) = e {
            self.s.scrub(v.start() as f64);
            cx.notify();
        }
    }

    fn exaggeration_event(
        &mut self,
        _: &Entity<SliderState>,
        e: &SliderEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let (SliderEvent::Change(v), Some(t)) = (e, &mut self.s.test) {
            t.exaggeration = v.start();
            cx.notify();
        }
    }

    pub fn window_width(window: &Window) -> f32 {
        f32::from(window.viewport_size().width)
    }

    fn key_down(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let k = &e.keystroke;
        let m = k.modifiers;
        let width = Self::window_width(window);
        if self.s.dialogs.modal_open() {
            if k.key == "escape" {
                self.close_dialogs(window, cx);
            }
            return;
        }
        if m.platform || m.control {
            let key = match (k.key.as_str(), m.shift) {
                ("z", true) | ("y", false) => Some(Key::Redo),
                ("z", false) => Some(Key::Undo),
                _ => None,
            };
            if let Some(key) = key {
                self.s.press(key, width);
                cx.notify();
            }
            return;
        }
        if m.alt {
            return;
        }
        let key = match k.key.as_str() {
            "escape" => Key::Escape,
            "delete" | "backspace" => Key::Delete,
            "enter" => Key::Enter,
            "space" => {
                self.pointer.space = true;
                Key::Space
            }
            "left" => Key::Left,
            "right" => Key::Right,
            "up" => Key::Up,
            "down" => Key::Down,
            "[" => Key::OpenBracket,
            "]" => Key::CloseBracket,
            s => {
                let mut chars = s.chars();
                match (chars.next(), chars.next()) {
                    (Some(c @ '0'..='9'), None) => Key::Digit(c as u8 - b'0'),
                    (Some(c), None) if c.is_ascii_alphabetic() => Key::Letter(c),
                    _ => return,
                }
            }
        };
        if e.is_held && key == Key::Space {
            return;
        }
        self.s.press(key, width);
        cx.notify();
    }

    pub fn close_dialogs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let d = &mut self.s.dialogs;
        d.save_as = None;
        d.import = None;
        d.share = None;
        d.about = false;
        window.focus(&self.focus, cx);
        cx.notify();
    }

    fn sync_clock(&mut self) {
        self.s.now = self.started.elapsed().as_secs_f64();
    }

    fn tick(&mut self, window: &mut Window) {
        self.sync_clock();
        let now = self.s.now;
        let dt = (now - self.last).min(0.05);
        self.last = now;
        self.s.advance(dt);
        if let Some(t) = &self.s.toast
            && t.until <= now
        {
            self.s.toast = None;
        }
        if self.s.animating() || self.s.toast.is_some() {
            window.request_animation_frame();
        }
    }
}

impl Render for Bridge {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.tick(window);
        let width = Self::window_width(window);
        let tools = self.s.store.tools_open(width);
        let inspector = self.s.store.inspector_open(width);
        let left = tools.then(|| self.tools_panel(window, cx));
        let right = inspector.then(|| self.inspector_panel(cx));
        let top = self.top_bar(window, cx);
        let bottom = self.bottom_bar(window, cx);
        let canvas = self.canvas(cx);
        let overlay = self.overlays(window, cx);
        let dialogs = self.dialog_layer(window, cx);
        v_flex()
            .id("bridge")
            .key_context("Bridge")
            .track_focus(&self.focus)
            .capture_key_down(cx.listener(|this, _, _, _| this.sync_clock()))
            .capture_any_mouse_down(cx.listener(|this, _, _, _| this.sync_clock()))
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(|this, e: &gpui::KeyUpEvent, _, _| {
                if e.keystroke.key == "space" {
                    this.pointer.space = false;
                }
            }))
            .size_full()
            .bg(color(palette::PANEL))
            .text_color(color(palette::GRAPHITE))
            .child(top)
            .child(
                h_flex()
                    .flex_1()
                    .min_h(px(0.))
                    .w_full()
                    .children(left)
                    .child(
                        div()
                            .relative()
                            .flex_1()
                            .h_full()
                            .min_w(px(0.))
                            .flex()
                            .child(canvas)
                            .children(overlay),
                    )
                    .children(right),
            )
            .child(bottom)
            .children(dialogs)
    }
}
