use std::ops::{Add, AddAssign, Mul, Neg, Sub};

use crate::{Point, Site};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Px {
    pub x: f32,
    pub y: f32,
}

pub const fn px(x: f32, y: f32) -> Px {
    Px { x, y }
}

impl Px {
    pub const ZERO: Px = px(0.0, 0.0);

    pub fn length(self) -> f32 {
        self.x.hypot(self.y)
    }

    pub fn distance(self, o: Px) -> f32 {
        (self - o).length()
    }

    pub fn lerp(self, o: Px, t: f32) -> Px {
        px(self.x + (o.x - self.x) * t, self.y + (o.y - self.y) * t)
    }

    pub fn normalized(self) -> Px {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
}

impl Add for Px {
    type Output = Px;
    fn add(self, o: Px) -> Px {
        px(self.x + o.x, self.y + o.y)
    }
}

impl AddAssign for Px {
    fn add_assign(&mut self, o: Px) {
        *self = *self + o;
    }
}

impl Sub for Px {
    type Output = Px;
    fn sub(self, o: Px) -> Px {
        px(self.x - o.x, self.y - o.y)
    }
}

impl Mul<f32> for Px {
    type Output = Px;
    fn mul(self, k: f32) -> Px {
        px(self.x * k, self.y * k)
    }
}

impl Neg for Px {
    type Output = Px;
    fn neg(self) -> Px {
        px(-self.x, -self.y)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub min: Px,
    pub max: Px,
}

impl Bounds {
    pub fn from_min_size(min: Px, size: Px) -> Bounds {
        Bounds {
            min,
            max: min + size,
        }
    }

    pub fn from_two(a: Px, b: Px) -> Bounds {
        Bounds {
            min: px(a.x.min(b.x), a.y.min(b.y)),
            max: px(a.x.max(b.x), a.y.max(b.y)),
        }
    }

    pub fn from_center_size(c: Px, size: Px) -> Bounds {
        Bounds::from_min_size(c - size * 0.5, size)
    }

    pub fn left(self) -> f32 {
        self.min.x
    }
    pub fn right(self) -> f32 {
        self.max.x
    }
    pub fn top(self) -> f32 {
        self.min.y
    }
    pub fn bottom(self) -> f32 {
        self.max.y
    }
    pub fn width(self) -> f32 {
        self.max.x - self.min.x
    }
    pub fn height(self) -> f32 {
        self.max.y - self.min.y
    }
    pub fn size(self) -> Px {
        self.max - self.min
    }
    pub fn center(self) -> Px {
        self.min.lerp(self.max, 0.5)
    }

    pub fn expand(self, by: f32) -> Bounds {
        self.expand2(px(by, by))
    }

    pub fn expand2(self, by: Px) -> Bounds {
        Bounds {
            min: self.min - by,
            max: self.max + by,
        }
    }

    pub fn translate(self, by: Px) -> Bounds {
        Bounds {
            min: self.min + by,
            max: self.max + by,
        }
    }

    pub fn contains(self, p: Px) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }

    pub fn intersects(self, o: Bounds) -> bool {
        self.min.x <= o.max.x
            && o.min.x <= self.max.x
            && self.min.y <= o.max.y
            && o.min.y <= self.max.y
    }

    pub fn intersect(self, o: Bounds) -> Bounds {
        Bounds {
            min: px(self.min.x.max(o.min.x), self.min.y.max(o.min.y)),
            max: px(self.max.x.min(o.max.x), self.max.y.min(o.max.y)),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera {
    pub center: Point,
    pub scale: f32,
    pub rect: Bounds,
}

pub const MIN_SCALE: f32 = 6.0;
pub const MAX_SCALE: f32 = 160.0;

impl Default for Camera {
    fn default() -> Self {
        Camera {
            center: Point::new(12.0, 0.0),
            scale: 20.0,
            rect: Bounds::from_min_size(Px::ZERO, px(800.0, 600.0)),
        }
    }
}

impl Camera {
    pub fn to_screen(self, p: Point) -> Px {
        let c = self.rect.center();
        px(
            c.x + (p.x - self.center.x) as f32 * self.scale,
            c.y - (p.y - self.center.y) as f32 * self.scale,
        )
    }

    pub fn to_world(self, s: Px) -> Point {
        let c = self.rect.center();
        Point::new(
            self.center.x + ((s.x - c.x) / self.scale) as f64,
            self.center.y - ((s.y - c.y) / self.scale) as f64,
        )
    }

    pub fn pan(&mut self, delta: Px) {
        self.center.x -= (delta.x / self.scale) as f64;
        self.center.y += (delta.y / self.scale) as f64;
    }

    pub fn zoom_at(&mut self, anchor: Px, factor: f32) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::SiteId;

    #[test]
    fn zooming_keeps_the_point_under_the_pointer_still() {
        let mut cam = Camera::default();
        let anchor = px(612.0, 233.0);
        let under = cam.to_world(anchor);
        cam.zoom_at(anchor, 1.7);
        assert!(cam.to_screen(under).distance(anchor) < 1e-3);
        assert!((cam.to_world(cam.to_screen(Point::new(3.5, -2.0))).x - 3.5).abs() < 1e-4);
    }

    #[test]
    fn a_fitted_site_fills_the_view_between_its_margins() {
        let mut cam = Camera {
            rect: Bounds::from_min_size(px(212.0, 48.0), px(848.0, 700.0)),
            ..Camera::default()
        };
        let site = SiteId::Valley.site();
        cam.fit(&site);
        let l = cam.to_screen(Point::new(site.x_min - 4.0, 0.0));
        let r = cam.to_screen(Point::new(site.x_max + 4.0, 0.0));
        assert!((l.x - cam.rect.left()).abs() < 1e-3 || (r.x - cam.rect.right()).abs() < 1e-3);
        assert!(
            cam.rect
                .contains(cam.to_screen(Point::new(site.span / 2.0, 0.0)))
        );
    }
}
