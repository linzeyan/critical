use std::collections::BTreeSet;

use crate::design::Design;
use crate::site::Site;

pub const TRUSSES: f64 = 2.0;
pub const JOINT_COST: f64 = 500.0;
pub const PRODUCT_COST: f64 = 1000.0;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cost {
    pub material: f64,
    pub connections: f64,
    pub products: f64,
    pub site: f64,
    pub total: f64,
    pub steel_kg: f64,
    pub joint_count: usize,
    pub product_count: usize,
}

impl Cost {
    pub fn of(design: &Design, site: &Site) -> Cost {
        let mut material = 0.0;
        let mut steel_kg = 0.0;
        for (i, m) in design.members.iter().enumerate() {
            let kg = m.stock.mass(design.length(i)) * TRUSSES;
            steel_kg += kg;
            material += kg * m.stock.price_per_kg();
        }
        let joint_count = (0..design.joints.len())
            .filter(|&j| design.joint_degree(j) > 0)
            .count();
        let product_count = design
            .members
            .iter()
            .map(|m| m.stock)
            .collect::<BTreeSet<_>>()
            .len();
        let connections = joint_count as f64 * JOINT_COST * TRUSSES;
        let products = product_count as f64 * PRODUCT_COST;
        Cost {
            material,
            connections,
            products,
            site: site.site_cost,
            total: material + connections + products + site.site_cost,
            steel_kg,
            joint_count,
            product_count,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geom::Point;
    use crate::material::{MaterialId, Section, Shape, Stock};
    use crate::site::SiteId;

    #[test]
    fn cost_adds_material_joints_products_and_site() {
        let site = SiteId::Creek.site();
        let mut d = Design::new(&site);
        let top = d.add_joint(&site, Point::new(4.0, 3.0)).unwrap();
        let a = Stock::DEFAULT;
        let b = Stock {
            material: MaterialId::Hsla,
            section: Section::new(Shape::Bar, 50).unwrap(),
        };
        d.add_member(0, 1, a).unwrap();
        d.add_member(1, top, a).unwrap();
        d.add_member(0, top, b).unwrap();
        let c = Cost::of(&d, &site);
        assert_eq!(c.joint_count, 3);
        assert_eq!(c.product_count, 2);
        let kg =
            (4.0 + 3.0) * a.section.area() * 7850.0 * 2.0 + 5.0 * b.section.area() * 7850.0 * 2.0;
        assert!((c.steel_kg - kg).abs() < 1e-9);
        let money = (4.0 + 3.0) * a.section.area() * 7850.0 * 2.0 * 6.3
            + 5.0 * b.section.area() * 7850.0 * 2.0 * 5.6;
        assert!((c.material - money).abs() < 1e-6);
        assert!((c.total - (money + 3000.0 + 2000.0 + site.site_cost)).abs() < 1e-6);
    }

    #[test]
    fn unifying_sizes_saves_product_cost() {
        let site = SiteId::Creek.site();
        let mut d = Design::new(&site);
        let other = Stock {
            section: Stock::DEFAULT.section.step(1),
            ..Stock::DEFAULT
        };
        d.add_member(0, 1, Stock::DEFAULT).unwrap();
        d.add_member(1, 2, other).unwrap();
        let mixed = Cost::of(&d, &site);
        d.members[1].stock = Stock::DEFAULT;
        let uniform = Cost::of(&d, &site);
        assert_eq!(mixed.product_count - uniform.product_count, 1);
    }
}
