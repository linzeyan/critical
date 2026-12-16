use serde::{Deserialize, Serialize};

use crate::geom::Point;

pub const PANEL: f64 = 4.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum SiteId {
    Creek,
    Valley,
    Floodplain,
    TwoSpan,
    Arch,
    Stayed,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Support {
    Pin,
    Roller,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FixedKind {
    Deck,
    Abutment,
    Pier,
    ArchAbutment,
    Anchorage,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FixedJoint {
    pub at: Point,
    pub kind: FixedKind,
    pub support: Option<Support>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Site {
    pub id: SiteId,
    pub number: u8,
    pub name: &'static str,
    pub blurb: &'static str,
    pub span: f64,
    pub x_min: f64,
    pub x_max: f64,
    pub min_y: f64,
    pub max_y: f64,
    pub fixed: Vec<FixedJoint>,
    pub ground: Vec<Point>,
    pub water_y: f64,
    pub pier: Option<f64>,
    pub site_cost: f64,
    pub reference_cost: f64,
    pub challenge_cost: f64,
}

impl SiteId {
    pub const ALL: [SiteId; 6] = [
        SiteId::Creek,
        SiteId::Valley,
        SiteId::Floodplain,
        SiteId::TwoSpan,
        SiteId::Arch,
        SiteId::Stayed,
    ];

    pub fn key(self) -> &'static str {
        match self {
            SiteId::Creek => "creek",
            SiteId::Valley => "valley",
            SiteId::Floodplain => "floodplain",
            SiteId::TwoSpan => "twospan",
            SiteId::Arch => "arch",
            SiteId::Stayed => "stayed",
        }
    }

    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|s| s.key() == key)
    }

    pub fn site(self) -> Site {
        match self {
            SiteId::Creek => Site::build(SiteSpec {
                id: self,
                number: 1,
                name: "小溪",
                blurb: "24 公尺的小溪。桁架放在橋面上方或下方都可以，先熟悉操作。",
                span: 24.0,
                min_y: -6.0,
                max_y: 8.0,
                floor: -7.0,
                bank_run: 3.0,
                water_y: -5.6,
                kind: Layout::Plain,
                site_cost: 42_000.0,
            }),
            SiteId::Valley => Site::build(SiteSpec {
                id: self,
                number: 2,
                name: "河谷",
                blurb: "32 公尺的河谷，最常見的跨度。",
                span: 32.0,
                min_y: -8.0,
                max_y: 8.0,
                floor: -10.0,
                bank_run: 4.0,
                water_y: -8.4,
                kind: Layout::Plain,
                site_cost: 56_000.0,
            }),
            SiteId::Floodplain => Site::build(SiteSpec {
                id: self,
                number: 3,
                name: "洪泛平原",
                blurb: "洪水線就在橋面下一公尺，桁架只能往上蓋。",
                span: 40.0,
                min_y: -1.0,
                max_y: 10.0,
                floor: -4.0,
                bank_run: 2.5,
                water_y: -1.5,
                kind: Layout::Plain,
                site_cost: 48_000.0,
            }),
            SiteId::TwoSpan => Site::build(SiteSpec {
                id: self,
                number: 4,
                name: "雙跨",
                blurb: "48 公尺寬的河，中央有一座橋墩撐住中間的橋面節點。",
                span: 48.0,
                min_y: -8.0,
                max_y: 8.0,
                floor: -10.0,
                bank_run: 4.0,
                water_y: -8.0,
                kind: Layout::Pier,
                site_cost: 78_000.0,
            }),
            SiteId::Arch => Site::build(SiteSpec {
                id: self,
                number: 5,
                name: "拱谷",
                blurb: "陡峭的峽谷，拱座在橋面下 10 公尺。兩端橋面只有垂直支承，水平推力要靠拱座。",
                span: 40.0,
                min_y: -10.0,
                max_y: 6.0,
                floor: -14.0,
                bank_run: 3.0,
                water_y: -12.5,
                kind: Layout::Arch,
                site_cost: 70_000.0,
            }),
            SiteId::Stayed => Site::build(SiteSpec {
                id: self,
                number: 6,
                name: "斜張",
                blurb: "48 公尺跨度，兩岸崖頂各有一個錨點，可以拉索把橋面吊起來。",
                span: 48.0,
                min_y: -3.0,
                max_y: 12.0,
                floor: -7.0,
                bank_run: 3.0,
                water_y: -3.6,
                kind: Layout::Anchors,
                site_cost: 74_000.0,
            }),
        }
        .with_thresholds()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Layout {
    Plain,
    Pier,
    Arch,
    Anchors,
}

struct SiteSpec {
    id: SiteId,
    number: u8,
    name: &'static str,
    blurb: &'static str,
    span: f64,
    min_y: f64,
    max_y: f64,
    floor: f64,
    bank_run: f64,
    water_y: f64,
    kind: Layout,
    site_cost: f64,
}

pub const ANCHOR_OFFSET: f64 = 4.0;
pub const ANCHOR_HEIGHT: f64 = 12.0;
pub const ARCH_DEPTH: f64 = 10.0;
const BANK_TOP: f64 = -0.5;
const FAR: f64 = 40.0;

impl Site {
    fn build(s: SiteSpec) -> Site {
        let span = s.span;
        let panels = (span / PANEL).round() as usize;
        let mut fixed = Vec::new();
        for i in 0..=panels {
            let x = i as f64 * PANEL;
            let (kind, support) = if i == 0 {
                (
                    FixedKind::Abutment,
                    Some(if s.kind == Layout::Arch {
                        Support::Roller
                    } else {
                        Support::Pin
                    }),
                )
            } else if i == panels {
                (FixedKind::Abutment, Some(Support::Roller))
            } else if s.kind == Layout::Pier && i == panels / 2 {
                (FixedKind::Pier, Some(Support::Pin))
            } else {
                (FixedKind::Deck, None)
            };
            fixed.push(FixedJoint {
                at: Point::new(x, 0.0),
                kind,
                support,
            });
        }

        let mut ground = Vec::new();
        let (mut x_min, mut x_max) = (0.0, span);
        match s.kind {
            Layout::Plain | Layout::Pier => {
                ground.extend([
                    Point::new(-FAR, BANK_TOP),
                    Point::new(0.0, BANK_TOP),
                    Point::new(s.bank_run, s.floor),
                    Point::new(span - s.bank_run, s.floor),
                    Point::new(span, BANK_TOP),
                    Point::new(span + FAR, BANK_TOP),
                ]);
            }
            Layout::Arch => {
                let ledge = -ARCH_DEPTH - 0.5;
                for (x, y) in [(0.0, -ARCH_DEPTH), (span, -ARCH_DEPTH)] {
                    fixed.push(FixedJoint {
                        at: Point::new(x, y),
                        kind: FixedKind::ArchAbutment,
                        support: Some(Support::Pin),
                    });
                }
                ground.extend([
                    Point::new(-FAR, BANK_TOP),
                    Point::new(-1.5, BANK_TOP),
                    Point::new(-1.0, ledge),
                    Point::new(0.8, ledge),
                    Point::new(s.bank_run, s.floor),
                    Point::new(span - s.bank_run, s.floor),
                    Point::new(span - 0.8, ledge),
                    Point::new(span + 1.0, ledge),
                    Point::new(span + 1.5, BANK_TOP),
                    Point::new(span + FAR, BANK_TOP),
                ]);
            }
            Layout::Anchors => {
                x_min = -ANCHOR_OFFSET;
                x_max = span + ANCHOR_OFFSET;
                for x in [-ANCHOR_OFFSET, span + ANCHOR_OFFSET] {
                    fixed.push(FixedJoint {
                        at: Point::new(x, ANCHOR_HEIGHT),
                        kind: FixedKind::Anchorage,
                        support: Some(Support::Pin),
                    });
                }
                ground.extend([
                    Point::new(-FAR, ANCHOR_HEIGHT),
                    Point::new(-ANCHOR_OFFSET, ANCHOR_HEIGHT),
                    Point::new(-ANCHOR_OFFSET + 1.2, BANK_TOP),
                    Point::new(0.0, BANK_TOP),
                    Point::new(s.bank_run, s.floor),
                    Point::new(span - s.bank_run, s.floor),
                    Point::new(span, BANK_TOP),
                    Point::new(span + ANCHOR_OFFSET - 1.2, BANK_TOP),
                    Point::new(span + ANCHOR_OFFSET, ANCHOR_HEIGHT),
                    Point::new(span + FAR, ANCHOR_HEIGHT),
                ]);
            }
        }

        Site {
            id: s.id,
            number: s.number,
            name: s.name,
            blurb: s.blurb,
            span,
            x_min,
            x_max,
            min_y: s.min_y,
            max_y: s.max_y,
            fixed,
            ground,
            water_y: s.water_y,
            pier: (s.kind == Layout::Pier).then_some(span / 2.0),
            site_cost: s.site_cost,
            reference_cost: 0.0,
            challenge_cost: 0.0,
        }
    }

    fn with_thresholds(mut self) -> Site {
        let (reference, challenge) = match self.id {
            SiteId::Creek => (106_000.0, 94_500.0),
            SiteId::Valley => (163_000.0, 145_000.0),
            SiteId::Floodplain => (201_000.0, 177_000.0),
            SiteId::TwoSpan => (194_000.0, 169_000.0),
            SiteId::Arch => (199_000.0, 177_000.0),
            SiteId::Stayed => (231_000.0, 188_000.0),
        };
        self.reference_cost = reference;
        self.challenge_cost = challenge;
        self
    }

    pub fn deck_count(&self) -> usize {
        (self.span / PANEL).round() as usize + 1
    }

    pub fn deck_joint(&self, i: usize) -> usize {
        i
    }

    pub fn ground_y(&self, x: f64) -> f64 {
        let g = &self.ground;
        if x <= g[0].x {
            return g[0].y;
        }
        for w in g.windows(2) {
            let (a, b) = (w[0], w[1]);
            if x >= a.x && x <= b.x && b.x > a.x {
                return a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x);
            }
        }
        g[g.len() - 1].y
    }

    pub fn can_place(&self, p: Point) -> bool {
        const EPS: f64 = 1e-9;
        p.x >= self.x_min - EPS
            && p.x <= self.x_max + EPS
            && p.y >= self.min_y - EPS
            && p.y <= self.max_y + EPS
            && p.y >= self.ground_y(p.x) - EPS
    }

    pub fn stars(&self, cost: f64, passed: bool) -> u8 {
        if !passed {
            0
        } else if cost <= self.challenge_cost {
            3
        } else if cost <= self.reference_cost {
            2
        } else {
            1
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deck_joints_sit_every_panel_and_end_on_supports() {
        for id in SiteId::ALL {
            let site = id.site();
            let n = site.deck_count();
            for (i, f) in site.fixed.iter().take(n).enumerate() {
                assert_eq!(f.at, Point::new(i as f64 * PANEL, 0.0), "{id:?}");
            }
            assert!(site.fixed[0].support.is_some());
            assert!(site.fixed[n - 1].support.is_some());
            assert!(
                site.fixed
                    .iter()
                    .all(|f| site.can_place(f.at) || f.kind != FixedKind::Deck)
            );
        }
    }

    #[test]
    fn every_site_is_statically_supportable() {
        for id in SiteId::ALL {
            let site = id.site();
            let reactions: usize = site
                .fixed
                .iter()
                .filter_map(|f| f.support)
                .map(|s| match s {
                    Support::Pin => 2,
                    Support::Roller => 1,
                })
                .sum();
            assert!(reactions >= 3, "{id:?} has {reactions} reactions");
        }
    }

    #[test]
    fn placement_respects_height_limits_and_ground() {
        let site = SiteId::Valley.site();
        assert!(site.can_place(Point::new(16.0, 4.0)));
        assert!(!site.can_place(Point::new(16.0, 8.5)));
        assert!(!site.can_place(Point::new(16.0, -8.5)));
        assert!(!site.can_place(Point::new(0.5, -6.0)), "inside the bank");
        assert!(
            !site.can_place(Point::new(-1.0, 2.0)),
            "beyond the abutment"
        );
    }

    #[test]
    fn keys_round_trip() {
        for id in SiteId::ALL {
            assert_eq!(SiteId::from_key(id.key()), Some(id));
        }
    }
}
