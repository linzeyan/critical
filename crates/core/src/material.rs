use serde::{Deserialize, Serialize};

pub const STEEL_E: f64 = 200.0e6;
pub const STEEL_DENSITY: f64 = 7850.0;
pub const GRAVITY: f64 = 9.81;

pub const SIZES_MM: [u16; 34] = [
    30, 35, 40, 45, 50, 55, 60, 65, 70, 75, 80, 90, 100, 110, 120, 130, 140, 150, 160, 170, 180,
    190, 200, 220, 240, 260, 280, 300, 320, 340, 360, 400, 450, 500,
];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MaterialId {
    Carbon,
    Hsla,
    Quenched,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    pub name: &'static str,
    pub grade: &'static str,
    pub fy: f64,
    pub e: f64,
    pub density: f64,
    pub price_bar: f64,
    pub price_tube: f64,
}

const CARBON: Material = Material {
    name: "碳鋼",
    grade: "A36",
    fy: 250.0e3,
    e: STEEL_E,
    density: STEEL_DENSITY,
    price_bar: 4.5,
    price_tube: 6.3,
};

const HSLA: Material = Material {
    name: "高強度鋼",
    grade: "A572 Gr50",
    fy: 345.0e3,
    e: STEEL_E,
    density: STEEL_DENSITY,
    price_bar: 5.6,
    price_tube: 7.8,
};

const QUENCHED: Material = Material {
    name: "調質鋼",
    grade: "Q&T",
    fy: 485.0e3,
    e: STEEL_E,
    density: STEEL_DENSITY,
    price_bar: 7.0,
    price_tube: 9.8,
};

impl MaterialId {
    pub const ALL: [MaterialId; 3] = [MaterialId::Carbon, MaterialId::Hsla, MaterialId::Quenched];

    pub fn props(self) -> &'static Material {
        match self {
            MaterialId::Carbon => &CARBON,
            MaterialId::Hsla => &HSLA,
            MaterialId::Quenched => &QUENCHED,
        }
    }

    pub fn code(self) -> u8 {
        match self {
            MaterialId::Carbon => 0,
            MaterialId::Hsla => 1,
            MaterialId::Quenched => 2,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(code as usize).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Shape {
    Bar,
    Tube,
}

impl Shape {
    pub const ALL: [Shape; 2] = [Shape::Bar, Shape::Tube];

    pub fn name(self) -> &'static str {
        match self {
            Shape::Bar => "實心方棒",
            Shape::Tube => "方管",
        }
    }

    pub fn code(self) -> u8 {
        match self {
            Shape::Bar => 0,
            Shape::Tube => 1,
        }
    }

    pub fn from_code(code: u8) -> Option<Self> {
        Self::ALL.get(code as usize).copied()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Section {
    pub shape: Shape,
    pub size_mm: u16,
}

impl Section {
    pub fn new(shape: Shape, size_mm: u16) -> Option<Self> {
        SIZES_MM
            .contains(&size_mm)
            .then_some(Section { shape, size_mm })
    }

    pub fn size_index(&self) -> usize {
        SIZES_MM
            .iter()
            .position(|&s| s == self.size_mm)
            .unwrap_or(0)
    }

    pub fn width(&self) -> f64 {
        self.size_mm as f64 / 1000.0
    }

    pub fn wall(&self) -> f64 {
        (self.width() / 20.0).max(0.002)
    }

    pub fn area(&self) -> f64 {
        let b = self.width();
        match self.shape {
            Shape::Bar => b * b,
            Shape::Tube => {
                let inner = b - 2.0 * self.wall();
                b * b - inner * inner
            }
        }
    }

    pub fn inertia(&self) -> f64 {
        let b = self.width();
        match self.shape {
            Shape::Bar => b.powi(4) / 12.0,
            Shape::Tube => {
                let inner = b - 2.0 * self.wall();
                (b.powi(4) - inner.powi(4)) / 12.0
            }
        }
    }

    pub fn radius(&self) -> f64 {
        (self.inertia() / self.area()).sqrt()
    }

    pub fn plastic_modulus(&self) -> f64 {
        let b = self.width();
        match self.shape {
            Shape::Bar => b.powi(3) / 4.0,
            Shape::Tube => {
                let inner = b - 2.0 * self.wall();
                (b.powi(3) - inner.powi(3)) / 4.0
            }
        }
    }

    pub fn step(&self, delta: i32) -> Self {
        let i = (self.size_index() as i32 + delta).clamp(0, SIZES_MM.len() as i32 - 1);
        Section {
            shape: self.shape,
            size_mm: SIZES_MM[i as usize],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Stock {
    pub material: MaterialId,
    pub section: Section,
}

pub const PHI_TENSION: f64 = 0.95;
pub const PHI_COMPRESSION: f64 = 0.90;
pub const PHI_FLEXURE: f64 = 1.00;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Phi {
    pub tension: f64,
    pub compression: f64,
    pub flexure: f64,
}

impl Phi {
    pub const CODE: Phi = Phi {
        tension: PHI_TENSION,
        compression: PHI_COMPRESSION,
        flexure: PHI_FLEXURE,
    };
    pub const NOMINAL: Phi = Phi {
        tension: 1.0,
        compression: 1.0,
        flexure: 1.0,
    };
}

pub fn column_strength(squash: f64, lambda: f64) -> f64 {
    if lambda <= 2.25 {
        0.66f64.powf(lambda) * squash
    } else {
        0.88 * squash / lambda
    }
}

pub fn interaction(axial: f64, bending: f64) -> f64 {
    let combined = if axial < 0.2 {
        axial / 2.0 + bending
    } else {
        axial + 8.0 / 9.0 * bending
    };
    combined.max(axial)
}

impl Stock {
    pub const DEFAULT: Stock = Stock {
        material: MaterialId::Carbon,
        section: Section {
            shape: Shape::Tube,
            size_mm: 120,
        },
    };

    pub fn label(&self) -> String {
        format!(
            "{} {} {}",
            self.material.props().name,
            self.section.shape.name(),
            self.section.size_mm
        )
    }

    pub fn tension_capacity(&self) -> f64 {
        PHI_TENSION * self.material.props().fy * self.section.area()
    }

    pub fn slenderness_lambda(&self, length: f64) -> f64 {
        let m = self.material.props();
        let kl_r = length / (self.section.radius() * std::f64::consts::PI);
        kl_r * kl_r * m.fy / m.e
    }

    pub fn nominal_compression(&self, length: f64) -> f64 {
        let m = self.material.props();
        column_strength(m.fy * self.section.area(), self.slenderness_lambda(length))
    }

    pub fn compression_capacity(&self, length: f64) -> f64 {
        PHI_COMPRESSION * self.nominal_compression(length)
    }

    pub fn moment_capacity(&self) -> f64 {
        PHI_FLEXURE * self.material.props().fy * self.section.plastic_modulus()
    }

    pub fn euler_load(&self, length: f64) -> f64 {
        std::f64::consts::PI.powi(2) * self.material.props().e * self.section.inertia()
            / (length * length)
    }

    pub fn utilization(&self, length: f64, axial: f64, moment: f64) -> f64 {
        self.utilization_with(length, axial, moment, Phi::CODE)
    }

    pub fn utilization_with(&self, length: f64, axial: f64, moment: f64, phi: Phi) -> f64 {
        let fy = self.material.props().fy;
        let (p, m) = if axial >= 0.0 {
            (
                axial / (phi.tension * fy * self.section.area()),
                moment.abs(),
            )
        } else {
            let pe = self.euler_load(length);
            if -axial >= pe {
                return f64::INFINITY;
            }
            (
                -axial / (phi.compression * self.nominal_compression(length)),
                moment.abs() / (1.0 + axial / pe),
            )
        };
        interaction(p, m / (phi.flexure * fy * self.section.plastic_modulus()))
    }

    pub fn mass(&self, length: f64) -> f64 {
        length * self.section.area() * self.material.props().density
    }

    pub fn weight(&self, length: f64) -> f64 {
        self.mass(length) * GRAVITY / 1000.0
    }

    pub fn price_per_kg(&self) -> f64 {
        let m = self.material.props();
        match self.section.shape {
            Shape::Bar => m.price_bar,
            Shape::Tube => m.price_tube,
        }
    }

    pub fn stiffness(&self) -> f64 {
        self.material.props().e * self.section.area()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn stock(material: MaterialId, shape: Shape, size: u16) -> Stock {
        Stock {
            material,
            section: Section::new(shape, size).unwrap(),
        }
    }

    #[test]
    fn section_properties_match_closed_forms() {
        let bar = Section::new(Shape::Bar, 100).unwrap();
        assert!((bar.area() - 0.01).abs() < 1e-12);
        assert!((bar.inertia() - 1e-4 / 12.0).abs() < 1e-12);
        assert!((bar.radius() - 0.1 / 12f64.sqrt()).abs() < 1e-12);

        let tube = Section::new(Shape::Tube, 200).unwrap();
        let (b, t) = (0.2, 0.01);
        let inner = b - 2.0 * t;
        assert!((tube.area() - (b * b - inner * inner)).abs() < 1e-12);
        assert!(tube.radius() > Section::new(Shape::Bar, 200).unwrap().radius());
    }

    #[test]
    fn tube_wall_never_thinner_than_two_millimetres() {
        let small = Section::new(Shape::Tube, 30).unwrap();
        assert!((small.wall() - 0.002).abs() < 1e-12);
    }

    #[test]
    fn unknown_sizes_are_rejected() {
        assert!(Section::new(Shape::Bar, 31).is_none());
    }

    #[test]
    fn column_curve_only_steps_down_at_lambda_two_and_a_quarter() {
        let s = stock(MaterialId::Carbon, Shape::Tube, 120);
        let m = s.material.props();
        let py = m.fy * s.section.area();
        let l_star = (2.25 * m.e / m.fy).sqrt() * std::f64::consts::PI * s.section.radius();
        let below = s.nominal_compression(l_star * (1.0 - 1e-9));
        let above = s.nominal_compression(l_star * (1.0 + 1e-9));
        assert!((below / py - 0.66f64.powf(2.25)).abs() < 1e-6);
        assert!((above / py - 0.88 / 2.25).abs() < 1e-6);
        assert!(above < below && (below - above) / below < 0.005);

        let mut last = f64::INFINITY;
        for i in 1..400 {
            let c = s.nominal_compression(i as f64 * 0.05);
            assert!(c <= last, "capacity rose at {} m", i as f64 * 0.05);
            last = c;
        }
    }

    #[test]
    fn longer_members_carry_less_compression_but_the_same_tension() {
        let s = stock(MaterialId::Hsla, Shape::Bar, 80);
        assert!(s.compression_capacity(2.0) > s.compression_capacity(6.0));
        assert!(s.compression_capacity(6.0) > s.compression_capacity(12.0));
        assert!(s.tension_capacity() > s.compression_capacity(0.5));
    }

    #[test]
    fn plastic_modulus_matches_closed_forms() {
        let bar = Section::new(Shape::Bar, 100).unwrap();
        assert!((bar.plastic_modulus() - 0.1f64.powi(3) / 4.0).abs() < 1e-15);
        let tube = Section::new(Shape::Tube, 200).unwrap();
        let (b, t): (f64, f64) = (0.2, 0.01);
        let flanges = 2.0 * b * t * (b - t) / 2.0;
        let webs = 2.0 * t * (b / 2.0 - t).powi(2);
        assert!((tube.plastic_modulus() - (flanges + webs)).abs() < 1e-12);
    }

    #[test]
    fn utilization_follows_the_aashto_interaction_equations() {
        let s = stock(MaterialId::Hsla, Shape::Tube, 200);
        let l = 4.0;
        let (pt, pc, mr) = (
            s.tension_capacity(),
            s.compression_capacity(l),
            s.moment_capacity(),
        );
        assert!((s.utilization(l, 0.5 * pt, 0.0) - 0.5).abs() < 1e-12);
        assert!((s.utilization(l, -0.5 * pc, 0.0) - 0.5).abs() < 1e-12);
        assert!((s.utilization(l, 0.0, 0.7 * mr) - 0.7).abs() < 1e-12);
        assert!((s.utilization(l, 0.1 * pt, 0.3 * mr) - (0.05 + 0.3)).abs() < 1e-12);
        assert!((s.utilization(l, 0.5 * pt, -0.45 * mr) - 0.9).abs() < 1e-12);
        let n = -0.5 * pc;
        let amplified = 0.45 / (1.0 + n / s.euler_load(l));
        assert!((s.utilization(l, n, 0.45 * mr) - (0.5 + 8.0 / 9.0 * amplified)).abs() < 1e-12);
        assert!(amplified > 0.45);
        assert!(
            s.utilization(l, -1.01 * s.euler_load(l), 1e-6)
                .is_infinite()
        );
    }

    #[test]
    fn stronger_steel_carries_more() {
        let lengths = [1.0, 4.0];
        for l in lengths {
            let c = stock(MaterialId::Carbon, Shape::Tube, 150).compression_capacity(l);
            let q = stock(MaterialId::Quenched, Shape::Tube, 150).compression_capacity(l);
            assert!(q > c);
        }
    }
}
