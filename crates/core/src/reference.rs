use crate::analysis::Analysis;
use crate::design::Design;
use crate::geom::Point;
use crate::material::{MaterialId, SIZES_MM, Section, Shape, Stock};
use crate::site::{ARCH_DEPTH, FixedKind, PANEL, Site, SiteId};

pub fn warren(site: &Site, height: f64, stock: Stock) -> Design {
    let mut d = Design::new(site);
    let n = site.deck_count();
    let top: Vec<usize> = (0..n - 1)
        .map(|i| {
            d.add_joint(site, Point::new((i as f64 + 0.5) * PANEL, height))
                .expect("warren joints fit every site")
        })
        .collect();
    for (i, &t) in top.iter().enumerate() {
        d.add_member(i, i + 1, stock).unwrap();
        d.add_member(i, t, stock).unwrap();
        d.add_member(i + 1, t, stock).unwrap();
    }
    for w in top.windows(2) {
        d.add_member(w[0], w[1], stock).unwrap();
    }
    d
}

pub fn braced(site: &Site, height: f64, stock: Stock) -> Design {
    let mut d = Design::new(site);
    let n = site.deck_count();
    let top: Vec<usize> = (0..n)
        .map(|i| {
            d.add_joint(site, Point::new(i as f64 * PANEL, height))
                .expect("braced joints fit every site")
        })
        .collect();
    for (i, &t) in top.iter().enumerate() {
        d.add_member(i, t, stock).unwrap();
    }
    for i in 0..n - 1 {
        d.add_member(i, i + 1, stock).unwrap();
        d.add_member(top[i], top[i + 1], stock).unwrap();
        d.add_member(i, top[i + 1], stock).unwrap();
        d.add_member(i + 1, top[i], stock).unwrap();
    }
    d
}

pub fn deck_arch(site: &Site, crown: f64, stock: Stock, crossed: bool) -> Design {
    let mut d = Design::new(site);
    let n = site.deck_count();
    let abut: Vec<usize> = site
        .fixed
        .iter()
        .enumerate()
        .filter(|(_, f)| f.kind == FixedKind::ArchAbutment)
        .map(|(i, _)| i)
        .collect();
    let half = site.span / 2.0;
    let rise = crown + ARCH_DEPTH;
    let mut arch = vec![abut[0]];
    for i in 1..n - 1 {
        let x = i as f64 * PANEL;
        let y = -ARCH_DEPTH + rise * (1.0 - ((x - half) / half).powi(2));
        let y = (y * 4.0).round() / 4.0;
        arch.push(d.add_joint(site, Point::new(x, y)).unwrap());
    }
    arch.push(abut[1]);
    for i in 0..n - 1 {
        d.add_member(i, i + 1, stock).unwrap();
        d.add_member(arch[i], arch[i + 1], stock).unwrap();
    }
    for (i, &a) in arch.iter().enumerate() {
        d.add_member(i, a, stock).unwrap();
    }
    let mid = (n - 1) / 2;
    for i in 0..n - 1 {
        if i < mid || crossed {
            d.add_member(i, arch[i + 1], stock).unwrap();
        }
        if i >= mid || crossed {
            d.add_member(i + 1, arch[i], stock).unwrap();
        }
    }
    d
}

pub fn add_stays(site: &Site, design: &mut Design) {
    let anchors: Vec<usize> = site
        .fixed
        .iter()
        .enumerate()
        .filter(|(_, f)| f.kind == FixedKind::Anchorage)
        .map(|(i, _)| i)
        .collect();
    let last = site.deck_count() - 1;
    for k in [2usize, 4] {
        design.add_member(anchors[0], k, Stock::DEFAULT).unwrap();
        design
            .add_member(anchors[1], last - k, Stock::DEFAULT)
            .unwrap();
    }
}

pub fn auto_size(
    design: &Design,
    site: &Site,
    material: MaterialId,
    shape: Shape,
) -> Option<Design> {
    let mut d = design.clone();
    for m in &mut d.members {
        m.stock = Stock {
            material,
            section: Section::new(shape, SIZES_MM[0]).unwrap(),
        };
    }
    for _ in 0..12 {
        let a = Analysis::run(&d, site);
        if !a.is_stable() {
            return None;
        }
        let mut changed = false;
        for (i, r) in a.members.iter().enumerate() {
            let need = SIZES_MM.iter().find_map(|&size| {
                let s = Stock {
                    material,
                    section: Section::new(shape, size).unwrap(),
                };
                let ok = s.utilization(r.length, r.max_tension, r.max_moment) <= 0.98
                    && s.utilization(r.length, -r.max_compression, r.max_moment) <= 0.98;
                ok.then_some(s)
            })?;
            if need.section.size_mm > d.members[i].stock.section.size_mm {
                d.members[i].stock = need;
                changed = true;
            }
        }
        if !changed && a.passed() {
            return Some(d);
        }
    }
    let a = Analysis::run(&d, site);
    a.passed().then_some(d)
}

pub fn at_the_limit() -> Design {
    let site = SiteId::TwoSpan.site();
    let mut d = Design::new(&site);
    let stock = Stock::DEFAULT;
    let mut rows: Vec<Vec<usize>> = vec![(0..site.deck_count()).collect()];
    'fill: for level in 1..=6 {
        let y = level as f64 * 1.5;
        let below = rows.last().unwrap().clone();
        let mut row = Vec::new();
        for c in 0..=24 {
            let Ok(j) = d.add_joint(&site, Point::new(c as f64 * 2.0, y)) else {
                break 'fill;
            };
            let near = |k: usize| below[k.min(below.len() - 1)];
            let (a, b) = if level == 1 {
                let k = (c / 2).min(below.len() - 2);
                (below[k], below[k + 1])
            } else {
                (near(c), if c == 0 { near(1) } else { near(c - 1) })
            };
            if d.add_member(j, a, stock).is_err() || d.add_member(j, b, stock).is_err() {
                break 'fill;
            }
            row.push(j);
        }
        rows.push(row);
    }
    'extra: for row in &rows[1..] {
        for w in row.windows(2) {
            if d.add_member(w[0], w[1], stock).is_err() {
                break 'extra;
            }
        }
    }
    d
}

pub fn reference(id: SiteId) -> Design {
    let site = id.site();
    let geometry = match id {
        SiteId::Arch => deck_arch(&site, -1.0, Stock::DEFAULT, false),
        SiteId::Stayed => {
            let mut d = warren(&site, 4.0, Stock::DEFAULT);
            add_stays(&site, &mut d);
            d
        }
        _ => warren(&site, 4.0, Stock::DEFAULT),
    };
    auto_size(&geometry, &site, MaterialId::Hsla, Shape::Tube).expect("reference designs pass")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cost::Cost;

    #[test]
    fn every_site_has_a_reference_design_that_passes_within_its_threshold() {
        for id in SiteId::ALL {
            let site = id.site();
            let d = reference(id);
            let a = Analysis::run(&d, &site);
            assert!(
                a.passed(),
                "{id:?} reference fails, max ratio {}",
                a.max_ratio
            );
            let cost = Cost::of(&d, &site).total;
            assert!(
                cost <= site.reference_cost,
                "{id:?}: reference design costs {cost:.0}, above the 2-star line {}",
                site.reference_cost
            );
            assert!(site.challenge_cost < site.reference_cost);
            assert_eq!(
                site.stars(cost, true),
                2,
                "{id:?} reference should earn exactly two stars"
            );
        }
    }

    #[test]
    #[ignore = "prints a share fragment per reference design, for screenshots"]
    fn print_reference_links() {
        for id in SiteId::ALL {
            println!(
                "{} {}",
                id.key(),
                crate::share::link_fragment(&reference(id))
            );
        }
        let site = SiteId::Creek.site();
        for (name, mm) in [("weak", 90), ("short", 100)] {
            let bar = Stock {
                material: MaterialId::Carbon,
                section: Section::new(Shape::Bar, mm).unwrap(),
            };
            println!(
                "{name} {}",
                crate::share::link_fragment(&warren(&site, 4.0, bar))
            );
        }
        println!("biggest {}", crate::share::link_fragment(&at_the_limit()));
        let mut strong = at_the_limit();
        for m in &mut strong.members {
            m.stock = Stock {
                material: MaterialId::Hsla,
                section: Section::new(Shape::Tube, 300).unwrap(),
            };
        }
        println!("strong {}", crate::share::link_fragment(&strong));
        strong.remove_member(strong.members.len() - 1).unwrap();
        for (name, mut d) in [("stub", reference(SiteId::Creek)), ("stubbig", strong)] {
            let root = d.joints.len() - 1;
            let p = d.joints[root];
            let tip = d
                .add_joint(&d.site.site(), Point::new(p.x, p.y + 0.5))
                .unwrap();
            let stock = Stock {
                material: MaterialId::Hsla,
                section: Section::new(Shape::Tube, 500).unwrap(),
            };
            d.add_member(root, tip, stock).unwrap();
            println!("{name} {}", crate::share::link_fragment(&d));
        }
        let mut unstable = warren(&site, 4.0, Stock::DEFAULT);
        let diagonal = unstable.find_member(3, 9).unwrap();
        unstable.remove_member(diagonal).unwrap();
        println!("unstable {}", crate::share::link_fragment(&unstable));
    }

    #[test]
    #[ignore = "exploration: prints the cheapest auto-sized designs per site"]
    fn explore_costs() {
        for id in SiteId::ALL {
            let site = id.site();
            let mut best: Option<(f64, String)> = None;
            let mut reference_cost = 0.0;
            let heights: Vec<f64> = (4..=((site.max_y * 2.0) as i32))
                .map(|h| h as f64 / 2.0)
                .chain((((site.min_y * 2.0) as i32)..=-4).map(|h| h as f64 / 2.0))
                .collect();
            for &h in &heights {
                for material in MaterialId::ALL {
                    for shape in Shape::ALL {
                        let geo = if id == SiteId::Arch && h < 0.0 {
                            deck_arch(&site, h.max(-6.0), Stock::DEFAULT, false)
                        } else {
                            if !site.can_place(Point::new(2.0, h)) {
                                continue;
                            }
                            warren(&site, h, Stock::DEFAULT)
                        };
                        let mut geo = geo;
                        if id == SiteId::Stayed {
                            add_stays(&site, &mut geo);
                        }
                        let Some(d) = auto_size(&geo, &site, material, shape) else {
                            continue;
                        };
                        let c = Cost::of(&d, &site);
                        let label =
                            format!("h={h} {material:?} {shape:?} products={}", c.product_count);
                        if best.as_ref().is_none_or(|b| c.total < b.0) {
                            best = Some((c.total, label));
                        }
                    }
                }
            }
            let r = reference(id);
            reference_cost = Cost::of(&r, &site).total.max(reference_cost);
            println!(
                "{id:?}: reference {:.0}, best {:.0} ({})",
                reference_cost,
                best.as_ref().map_or(0.0, |b| b.0),
                best.map_or(String::new(), |b| b.1)
            );
        }
    }
}
