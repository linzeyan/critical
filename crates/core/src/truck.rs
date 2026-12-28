use crate::analysis::{AXLES, TRUCK_LENGTH};
use crate::material::GRAVITY;

pub const TRUCK_SPEED: f64 = 30.0 / 3.6;
pub const BRAKING: f64 = 0.25;
pub const BRAKE_TIME: f64 = 1.0;

const UNSPRUNG: [f64; 3] = [0.490, 0.808, 0.653];
const SPRING: [f64; 3] = [242.604, 1903.172, 1969.034];
const DAMPER: [f64; 3] = [2.190, 7.882, 7.182];
const TYRE: [f64; 3] = [875.082, 3503.307, 3507.429];
const TYRE_DAMPER: f64 = 2.0;
const TRACTOR: f64 = 2.612 / 2.0;
const TRACTOR_PITCH: f64 = 2.022 / 2.0;
const TRAILER_PITCH: f64 = 33.153 / 2.0;
const KINGPIN_LEAD: f64 = 2.569 - 2.215;
const KINGPIN_HEIGHT: f64 = 1.2;
const MASS_HEIGHT: f64 = 1.8;

#[derive(Clone, Copy, Debug, Default)]
pub struct Road {
    pub height: f64,
    pub rate: f64,
    pub slope: f64,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tread {
    pub down: f64,
    pub forward: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Pedal {
    Off,
    Tap { left: f64 },
    Stop,
}

#[derive(Clone)]
pub struct Truck {
    pub front: f64,
    pub speed: f64,
    brake_at: f64,
    pedal: Pedal,
    weight: [f64; 3],
    unsprung: [f64; 3],
    spring: [f64; 3],
    damper: [f64; 3],
    tyre: [f64; 3],
    tyre_damper: [f64; 3],
    rear: f64,
    sprung: [[f64; 3]; 3],
    tractor_turn: [f64; 3],
    trailer_turn: [f64; 3],
    axle: [f64; 3],
    axle_vel: [f64; 3],
    body: [f64; 3],
    body_vel: [f64; 3],
}

fn invert(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let minor = |r: usize, c: usize| {
        let (r1, r2) = ((r + 1) % 3, (r + 2) % 3);
        let (c1, c2) = ((c + 1) % 3, (c + 2) % 3);
        m[r1][c1] * m[r2][c2] - m[r1][c2] * m[r2][c1]
    };
    let det: f64 = (0..3).map(|c| m[0][c] * minor(0, c)).sum();
    std::array::from_fn(|r| std::array::from_fn(|c| minor(c, r) / det))
}

fn body_mass() -> (f64, [[f64; 3]; 3], [f64; 3], [f64; 3]) {
    let base = AXLES[0].0 - AXLES[1].0;
    let carried: [f64; 3] = std::array::from_fn(|k| AXLES[k].1 - UNSPRUNG[k] * GRAVITY);
    let own = TRACTOR * GRAVITY;
    let kingpin = carried[0] + carried[1] - own;
    let trailer = (kingpin + carried[2]) / GRAVITY;
    let bed = KINGPIN_LEAD + AXLES[1].0 - AXLES[2].0;
    let behind_front = (carried[1] * base - kingpin * (base - KINGPIN_LEAD)) / own / base;
    let behind_pin = carried[2] / (trailer * GRAVITY);

    let lead = KINGPIN_LEAD / base;
    let pin = [lead, 1.0 - lead, 0.0];
    let tractor_at = [1.0 - behind_front, behind_front, 0.0];
    let tractor_turn = [1.0 / base, -1.0 / base, 0.0];
    let trailer_at = [
        pin[0] * (1.0 - behind_pin),
        pin[1] * (1.0 - behind_pin),
        behind_pin,
    ];
    let trailer_turn = [pin[0] / bed, pin[1] / bed, -1.0 / bed];
    let parts = [
        (TRACTOR, tractor_at),
        (TRACTOR_PITCH, tractor_turn),
        (trailer, trailer_at),
        (TRAILER_PITCH, trailer_turn),
    ];
    let mass = std::array::from_fn(|r| {
        std::array::from_fn(|c| parts.iter().map(|(m, v)| m * v[r] * v[c]).sum())
    });
    (trailer, mass, tractor_turn, trailer_turn)
}

impl Truck {
    pub fn parked(front: f64, heights: [f64; 3]) -> Truck {
        let (trailer, mass, tractor_turn, trailer_turn) = body_mass();
        Truck {
            front,
            speed: 0.0,
            brake_at: f64::INFINITY,
            pedal: Pedal::Off,
            weight: AXLES.map(|(_, w)| w),
            unsprung: UNSPRUNG,
            spring: SPRING,
            damper: DAMPER,
            tyre: TYRE,
            tyre_damper: [TYRE_DAMPER; 3],
            rear: trailer + UNSPRUNG[2],
            sprung: invert(mass),
            tractor_turn,
            trailer_turn,
            axle: heights,
            axle_vel: [0.0; 3],
            body: heights,
            body_vel: [0.0; 3],
        }
    }

    pub fn drive(&mut self, span: f64) {
        let centre: f64 = AXLES.iter().map(|(x, w)| x * w).sum::<f64>()
            / AXLES.iter().map(|(_, w)| w).sum::<f64>();
        let half = BRAKE_TIME / 2.0;
        let rolled = TRUCK_SPEED * half - BRAKING * GRAVITY * half * half / 2.0;
        self.speed = TRUCK_SPEED;
        self.brake_at = span / 2.0 - centre - rolled;
    }

    pub fn stop(&mut self) {
        self.pedal = Pedal::Stop;
    }

    pub fn park(&mut self) {
        self.speed = 0.0;
        self.pedal = Pedal::Off;
    }

    pub fn braking(&self) -> bool {
        self.speed > 0.0 && self.pedal != Pedal::Off
    }

    pub fn stopping(&self) -> bool {
        self.pedal == Pedal::Stop
    }

    pub fn clear_of(&self, span: f64) -> bool {
        self.front >= span + TRUCK_LENGTH
    }

    pub fn axle_x(&self, k: usize) -> f64 {
        self.front + AXLES[k].0
    }

    pub fn substep(&mut self, road: [Road; 3], kick: f64, h: f64) -> [Tread; 3] {
        if self.pedal == Pedal::Off && self.speed > 0.0 && self.front >= self.brake_at {
            self.pedal = Pedal::Tap { left: BRAKE_TIME };
            self.brake_at = f64::INFINITY;
        }
        let braking = self.braking();
        let tread: [Tread; 3] = std::array::from_fn(|k| {
            let r = road[k];
            let squeeze = self.weight[k] - self.tyre[k] * (self.axle[k] - r.height);
            let closing = self.axle_vel[k] - r.rate - self.speed * r.slope;
            let down = if squeeze > 0.0 {
                (squeeze - self.tyre_damper[k] * closing).max(0.0)
            } else {
                0.0
            };
            let forward = if braking {
                down * (BRAKING + r.slope)
            } else {
                0.0
            };
            Tread { down, forward }
        });

        let drag: f64 = tread.iter().map(|t| t.forward).sum();
        let mass = self.weight.iter().sum::<f64>() / GRAVITY;
        let slowing = drag / mass;
        let push = self.rear * slowing - tread[2].forward;
        let arm = MASS_HEIGHT - KINGPIN_HEIGHT;
        let tractor_dive = (tread[0].forward + tread[1].forward) * MASS_HEIGHT - push * arm;
        let trailer_dive = tread[2].forward * MASS_HEIGHT + push * arm;

        let mut lift = [0.0; 3];
        for (k, out) in lift.iter_mut().enumerate() {
            let hang = self.spring[k] * (self.body[k] - self.axle[k])
                + self.damper[k] * (self.body_vel[k] - self.axle_vel[k]);
            *out =
                -hang - tractor_dive * self.tractor_turn[k] - trailer_dive * self.trailer_turn[k];
            self.axle_vel[k] += (tread[k].down - self.weight[k] + hang) / self.unsprung[k] * kick;
        }
        for k in 0..3 {
            let acc: f64 = (0..3).map(|c| self.sprung[k][c] * lift[c]).sum();
            self.body_vel[k] += acc * kick;
        }
        for k in 0..3 {
            self.axle[k] += self.axle_vel[k] * h;
            self.body[k] += self.body_vel[k] * h;
        }
        self.front += self.speed * h;
        self.speed -= slowing * kick;
        if let Pedal::Tap { left } = &mut self.pedal {
            *left -= h;
            if *left <= 0.0 {
                self.pedal = Pedal::Off;
            }
        }
        if self.speed <= 0.0 {
            self.speed = 0.0;
        }
        tread
    }
}

#[cfg(test)]
impl Truck {
    pub fn cruise(&mut self, speed: f64) {
        self.speed = speed;
        self.brake_at = f64::INFINITY;
    }

    pub fn shrink(&mut self, k: f64) {
        for row in &mut self.sprung {
            *row = row.map(|v| v / k);
        }
        for part in [
            &mut self.weight,
            &mut self.unsprung,
            &mut self.spring,
            &mut self.damper,
            &mut self.tyre,
            &mut self.tyre_damper,
        ] {
            *part = part.map(|v| v * k);
        }
        self.rear *= k;
    }

    pub fn undamp(&mut self) {
        self.damper = [0.0; 3];
        self.tyre_damper = [0.0; 3];
    }

    pub fn energy(&self, deck: [f64; 3]) -> f64 {
        let mass = invert(self.sprung);
        let v = self.body_vel;
        (0..3)
            .map(|k| {
                let along: f64 = (0..3).map(|c| mass[k][c] * v[c]).sum();
                0.5 * v[k] * along
                    + 0.5 * self.unsprung[k] * self.axle_vel[k].powi(2)
                    + 0.5 * self.spring[k] * (self.body[k] - self.axle[k]).powi(2)
                    + 0.5 * self.tyre[k] * (self.axle[k] - deck[k]).powi(2)
                    + self.weight[k] * deck[k]
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LEVEL: [Road; 3] = [Road {
        height: 0.0,
        rate: 0.0,
        slope: 0.0,
    }; 3];

    #[test]
    fn a_standing_truck_presses_with_the_code_axle_loads() {
        let mut t = Truck::parked(0.0, [0.0; 3]);
        for _ in 0..2000 {
            let tread = t.substep(LEVEL, 1e-3, 1e-3);
            for (got, (_, want)) in tread.iter().zip(AXLES) {
                assert!((got.down - want).abs() < 1e-9 && got.forward == 0.0);
            }
        }
    }

    #[test]
    fn the_code_axle_loads_imply_the_bodies_of_the_published_truck() {
        let (trailer, mass, _, _) = body_mass();
        let published = 26.113 / 2.0;
        assert!((trailer / published - 1.0).abs() < 0.02, "{trailer} t");
        let heave: f64 = mass.iter().flatten().sum();
        assert!((heave - trailer - TRACTOR).abs() < 1e-9);
        let total = heave + UNSPRUNG.iter().sum::<f64>();
        let code: f64 = AXLES.iter().map(|(_, w)| w).sum::<f64>() / GRAVITY;
        assert!((total - code).abs() < 1e-9);
    }

    #[test]
    fn a_tap_on_the_brake_takes_a_quarter_of_g_off_around_midspan() {
        let span = 24.0;
        let mut t = Truck::parked(0.0, [0.0; 3]);
        t.drive(span);
        let h = 1e-4;
        let mut on = Vec::new();
        while !t.clear_of(span) {
            let x = t.front;
            if t.substep(LEVEL, h, h)[0].forward > 0.0 {
                on.push(x);
            }
        }
        let want = TRUCK_SPEED - BRAKING * GRAVITY * BRAKE_TIME;
        assert!((t.speed / want - 1.0).abs() < 0.01, "{} m/s", t.speed);
        assert!((on.len() as f64 * h - BRAKE_TIME).abs() < 2.0 * h);
        let halfway = on[on.len() / 2] - 5.755;
        assert!((halfway - span / 2.0).abs() < 0.05, "{halfway} m");
    }

    #[test]
    fn it_stops_within_the_distance_a_quarter_of_g_allows() {
        let mut t = Truck::parked(0.0, [0.0; 3]);
        t.drive(1e9);
        t.stop();
        while t.speed > 0.0 {
            t.substep(LEVEL, 1e-4, 1e-4);
        }
        let want = TRUCK_SPEED.powi(2) / (2.0 * BRAKING * GRAVITY);
        assert!((t.front / want - 1.0).abs() < 0.01, "{} vs {want}", t.front);
    }

    #[test]
    fn braking_moves_load_to_the_front_as_statics_says() {
        let mut t = Truck::parked(0.0, [0.0; 3]);
        t.speed = 1000.0;
        t.stop();
        let mut tread = [Tread::default(); 3];
        for _ in 0..100_000 {
            tread = t.substep(LEVEL, 1e-3, 1e-3);
        }
        let shift: [f64; 3] = std::array::from_fn(|k| tread[k].down - AXLES[k].1);
        let pushed: f64 = tread.iter().map(|t| t.forward).sum();
        assert!(shift.iter().sum::<f64>().abs() < 1e-6, "{shift:?}");
        let turning: f64 = (0..3).map(|k| shift[k] * AXLES[k].0).sum();
        assert!((turning - pushed * MASS_HEIGHT).abs() < 1e-6);

        let bed = KINGPIN_LEAD + AXLES[1].0 - AXLES[2].0;
        let mass: f64 = AXLES.iter().map(|(_, w)| w).sum::<f64>() / GRAVITY;
        let pull = t.rear * pushed / mass - tread[2].forward;
        let off_rear =
            (tread[2].forward * MASS_HEIGHT + pull * (MASS_HEIGHT - KINGPIN_HEIGHT)) / bed;
        assert!(
            (shift[2] + off_rear).abs() < 1e-6,
            "{shift:?} vs {off_rear}"
        );
        assert!(shift[0] > 0.0 && shift[2] < 0.0);
    }
}
