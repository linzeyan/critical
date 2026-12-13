use critical_core::{Point, Site};
use egui::{Pos2, Rect, Vec2, pos2};

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: Point,
    pub scale: f32,
    pub rect: Rect,
}

pub const MIN_SCALE: f32 = 6.0;
pub const MAX_SCALE: f32 = 160.0;

impl Camera {
    pub fn new() -> Self {
        Camera {
            center: Point::new(12.0, 0.0),
            scale: 20.0,
            rect: Rect::from_min_size(Pos2::ZERO, Vec2::new(800.0, 600.0)),
        }
    }

    pub fn to_screen(self, p: Point) -> Pos2 {
        let c = self.rect.center();
        pos2(
            c.x + (p.x - self.center.x) as f32 * self.scale,
            c.y - (p.y - self.center.y) as f32 * self.scale,
        )
    }

    pub fn to_world(self, s: Pos2) -> Point {
        let c = self.rect.center();
        Point::new(
            self.center.x + ((s.x - c.x) / self.scale) as f64,
            self.center.y - ((s.y - c.y) / self.scale) as f64,
        )
    }

    pub fn pan(&mut self, delta: Vec2) {
        self.center.x -= (delta.x / self.scale) as f64;
        self.center.y += (delta.y / self.scale) as f64;
    }

    pub fn zoom_at(&mut self, anchor: Pos2, factor: f32) {
        let before = self.to_world(anchor);
        self.scale = (self.scale * factor).clamp(MIN_SCALE, MAX_SCALE);
        let after = self.to_world(anchor);
        self.center.x += before.x - after.x;
        self.center.y += before.y - after.y;
    }

    pub fn fit(&mut self, site: &Site) {
        let (x0, x1) = (site.x_min - 4.0, site.x_max + 4.0);
        let (y0, y1) = (site.min_y.min(site.water_y) - 3.0, site.max_y + 3.5);
        let w = self.rect.width().max(100.0);
        let h = self.rect.height().max(100.0);
        self.scale = (w / (x1 - x0) as f32)
            .min(h / (y1 - y0) as f32)
            .clamp(MIN_SCALE, MAX_SCALE);
        self.center = Point::new((x0 + x1) / 2.0, (y0 + y1) / 2.0);
    }
}
