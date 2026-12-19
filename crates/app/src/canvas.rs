use critical_core::scene::{self, Cursor};
use critical_core::session::{Drag, Mode, Session};
use egui::{PointerButton, Response, Sense, Ui, Vec2};

use crate::paint::{self, bounds, from_pos, from_vec};

pub fn show(app: &mut Session, ui: &mut Ui) {
    let rect = ui.available_rect_before_wrap();
    let response = ui.allocate_rect(rect, Sense::click_and_drag());
    app.camera.rect = bounds(rect);
    if app.needs_fit && rect.width() > 50.0 {
        app.camera.fit(&app.site);
        app.needs_fit = false;
    }

    navigate(app, ui, &response);
    if app.mode != Mode::Test {
        interact(app, ui, &response);
    }

    let hover = response.hover_pos().map(from_pos);
    let drawn = scene::canvas(app, hover, &paint::Fonts(ui.ctx()));
    paint::draw(&ui.painter_at(rect), &drawn.shapes);
    if drawn.animating {
        ui.ctx().request_repaint();
    }
    if let Some(tip) = drawn.tooltip {
        response.clone().on_hover_text_at_pointer(tip);
    }
    if response.hovered() {
        ui.ctx().set_cursor_icon(match drawn.cursor {
            Cursor::Default => egui::CursorIcon::Default,
            Cursor::Grabbing => egui::CursorIcon::Grabbing,
            Cursor::Crosshair => egui::CursorIcon::Crosshair,
            Cursor::PointingHand => egui::CursorIcon::PointingHand,
        });
    }
}

fn navigate(app: &mut Session, ui: &Ui, response: &Response) {
    let (scroll, zoom, space, touch) = ui.input(|i| {
        (
            i.translation_delta(),
            i.zoom_delta(),
            i.key_down(egui::Key::Space),
            i.multi_touch(),
        )
    });
    let touch = touch.filter(|t| response.rect.contains(t.center_pos));
    if response.hovered() || touch.is_some() {
        if let Some(p) = touch.map(|t| t.center_pos).or(response.hover_pos())
            && zoom != 1.0
        {
            app.camera.zoom_at(from_pos(p), zoom);
        }
        if scroll != Vec2::ZERO {
            app.camera.pan(from_vec(scroll));
        }
    }
    if touch.is_some() {
        app.touch_pan();
        return;
    }
    let panning = response.dragged_by(PointerButton::Middle)
        || response.dragged_by(PointerButton::Secondary) && app.mode == Mode::Test
        || (space && response.dragged_by(PointerButton::Primary));
    if panning {
        app.start_pan();
        app.camera.pan(from_vec(response.drag_delta()));
    } else if !response.dragged() {
        app.end_pan();
    }
}

fn interact(app: &mut Session, ui: &Ui, response: &Response) {
    let (shift, space, origin) = ui.input(|i| {
        (
            i.modifiers.shift || i.modifiers.command,
            i.key_down(egui::Key::Space),
            i.pointer.press_origin(),
        )
    });
    let pointer = response.interact_pointer_pos().or(response.hover_pos());

    if response.drag_started_by(PointerButton::Primary) && !space {
        app.drag_start(from_pos(origin.or(pointer).unwrap_or_default()), shift);
    }
    if response.dragged_by(PointerButton::Primary)
        && matches!(app.drag, Some(Drag::Move { .. }))
        && let Some(p) = pointer
    {
        app.drag_to(from_pos(p));
    }
    if response.drag_stopped() {
        app.drag_end(pointer.map(from_pos), shift);
    }
    if response.clicked_by(PointerButton::Primary)
        && !space
        && let Some(at) = pointer
    {
        app.click(from_pos(at), shift);
    }
    if response.secondary_clicked() {
        app.secondary_click(response.interact_pointer_pos().map(from_pos));
    }
}
