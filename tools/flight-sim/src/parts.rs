//! # Parts
//!
//! What becomes of the parts the rocket drops, and how each is seen from it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/parts.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//! ## Design
//!
//! A part leaves with the rocket's motion and a push of its own, then falls,
//! braked by the air. How hard it is pushed and how it tumbles are estimates.
//! A place is that of the part's own zero on the 3D model, so that a drawing
//! needs nothing else: the rocket's own place is its station [`DATUM`].
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{v3, Attitude, Vec3};
use crate::world::{does, Body, TURN};

/// The station, m above the engines, that the rocket's position is that of:
/// where its instruments sit.
pub const DATUM: f64 = 40.0;
/// The station of the spaceplane's centre of mass, where its thrusters' places
/// are measured from.
pub const CRAFT_MIDDLE: f64 = 53.4575;
/// The spaceplane's own zero on the model: station, right, down, m.
pub const CRAFT_ZERO: Vec3 = v3(55.6575, 0.0, -0.0734);
/// The station of the module's zero on the model, where it meets the spaceplane, m.
const MODULE_ZERO: f64 = 51.572;
/// The station of its centre of mass, m.
const MODULE_MIDDLE: f64 = 49.4;
/// How many parts leave the rocket, the spaceplane aside.
pub const COUNT: usize = 7;

/// Where the solid boosters stand, right and down, m.
pub const BOOSTERS: [(f64, f64); 4] = [
    (-3.217, -1.500),
    (3.217, -1.500),
    (3.217, 1.500),
    (-3.217, 1.500),
];

/// A part that leaves.
struct Kind {
    /// The command that lets it go.
    leaves: u16,
    /// Its mass, kg.
    mass: f64,
    /// Its centre of mass: station, right, down, m.
    middle: Vec3,
    /// The station of its zero on the model.
    zero: f64,
    /// Its inertia, kg m2.
    inertia: Vec3,
    /// How fast it is pushed away, body axes, m/s.
    push: Vec3,
    /// How it tumbles, body axes, rad/s.
    tumble: Vec3,
    /// The area the air brakes it by, m2.
    area: f64,
}

/// The boosters, the fairing halves and the core, in the order they are sent.
fn kinds() -> [Kind; COUNT] {
    let booster = |k: usize| {
        let (y, z) = BOOSTERS[k];
        let out = v3(0.0, y, z).unit();
        Kind {
            leaves: does::SRB_SEPARATE,
            mass: 5_250.0,
            middle: v3(10.0, y, z),
            zero: 0.0,
            inertia: v3(1_700.0, 200_000.0, 200_000.0),
            push: out * 5.0,
            tumble: v3(1.0, 0.0, 0.0).cross(out) * (0.09 + 0.01 * k as f64),
            area: 28.0,
        }
    };
    let fairing = |side: f64| Kind {
        leaves: does::FAIRING,
        mass: 2_000.0,
        middle: v3(56.0, 0.0, side * 1.7),
        zero: 46.0,
        inertia: v3(8_000.0, 78_000.0, 78_000.0),
        push: v3(0.0, 0.0, side * 4.5),
        tumble: v3(0.0, -side * 0.13, 0.02 * side),
        area: 80.0,
    };
    [
        booster(0),
        booster(1),
        booster(2),
        booster(3),
        fairing(-1.0),
        fairing(1.0),
        Kind {
            leaves: does::STAGE,
            mass: 37_500.0,
            middle: v3(14.2, 0.0, 0.0),
            zero: 0.0,
            inertia: v3(130_000.0, 3_500_000.0, 3_500_000.0),
            push: v3(-1.2, 0.0, 0.0),
            tumble: v3(0.002, 0.006, -0.004),
            area: 110.0,
        },
    ]
}

/// The parts that have left.
#[derive(Clone, Debug, Default)]
pub struct Parts([Option<Body>; COUNT], Option<Body>);

impl Parts {
    /// Lets go of the parts that the commands `new` drop.
    pub(crate) fn leave(&mut self, new: u16, rocket: &Body) {
        for (part, kind) in self.0.iter_mut().zip(kinds()) {
            if new & kind.leaves != 0 {
                let arm = kind.middle - v3(DATUM, 0.0, 0.0);
                *part = Some(Body {
                    r: rocket.r + rocket.q.out(arm),
                    v: rocket.v + rocket.q.out(kind.push + rocket.w.cross(arm)),
                    q: rocket.q,
                    w: rocket.w + kind.tumble,
                    felt: Vec3::default(),
                });
            }
        }
    }

    /// Lets go of the module of the spaceplane `craft`, whose own place is the
    /// centre of mass of both.
    pub(crate) fn leave_module(&mut self, craft: &Body) {
        let arm = v3(MODULE_MIDDLE - CRAFT_MIDDLE, 0.0, 0.0);
        self.1 = Some(Body {
            r: craft.r + craft.q.out(arm),
            v: craft.v + craft.q.out(craft.w.cross(arm)) + craft.q.x * -0.75,
            w: craft.w + v3(0.004, 0.006, -0.003),
            ..*craft
        });
    }

    /// The model's point whose place the spaceplane's is: its centre of mass, which
    /// moves when the module leaves.
    fn craft_middle(&self) -> Vec3 {
        if self.1.is_some() {
            CRAFT_ZERO
        } else {
            v3(CRAFT_MIDDLE, 0.0, 0.0)
        }
    }

    /// Where the spaceplane's zero is, inertial, m.
    #[must_use]
    pub fn craft_zero(&self, craft: &Body) -> Vec3 {
        craft.r + craft.q.out(CRAFT_ZERO - self.craft_middle())
    }

    /// Where the module's zero is from the spaceplane, and its attitude.
    #[must_use]
    pub fn module_seen(&self, craft: &Body) -> (Vec3, [f64; 4]) {
        let level = level(craft.r);
        let (body, arm) = self.1.as_ref().map_or(
            (craft, v3(MODULE_ZERO - CRAFT_MIDDLE, 0.0, 0.0)),
            |module| (module, v3(MODULE_ZERO - MODULE_MIDDLE, 0.0, 0.0)),
        );
        let at = body.r + body.q.out(arm) - craft.r;
        (level.into_body(at), quaternion(&level, &body.q))
    }

    /// Lets every part fall for `dt` seconds; one that is down stays down.
    pub(crate) fn step(&mut self, dt: f64) {
        if let Some(module) = self.1.as_mut().filter(|m| m.altitude() > 0.0) {
            module.step(
                4_500.0,
                v3(5_000.0, 9_000.0, 9_000.0),
                Vec3::default(),
                Vec3::default(),
                dt,
            );
        }
        for (part, kind) in self.0.iter_mut().zip(kinds()) {
            let Some(body) = part.as_mut().filter(|body| body.altitude() > 0.0) else {
                continue;
            };
            let air = body.v - v3(0.0, 0.0, TURN).cross(body.r);
            let thick = 1.225 * (-body.altitude() / 7_500.0).exp();
            let brake = body
                .q
                .into_body(air * (-0.5 * thick * air.length() * kind.area));
            body.step(kind.mass, kind.inertia, brake, Vec3::default(), dt);
        }
    }

    /// Where every part's zero is from the rocket, north, east and down, m,
    /// and its attitude against those directions; the spaceplane is last.
    #[must_use]
    pub fn seen(&self, rocket: &Body, craft: Option<&Body>) -> [(Vec3, [f64; 4]); COUNT + 1] {
        let level = level(rocket.r);
        let place = |body: &Body, middle: Vec3, zero: Vec3| {
            let at = body.r + body.q.out(zero - middle) - rocket.r;
            (level.into_body(at), quaternion(&level, &body.q))
        };
        let datum = v3(DATUM, 0.0, 0.0);
        let kinds = kinds();
        std::array::from_fn(|k| {
            if k == COUNT {
                craft.map_or_else(
                    || place(rocket, datum, CRAFT_ZERO),
                    |craft| place(craft, self.craft_middle(), CRAFT_ZERO),
                )
            } else if let Some(body) = &self.0[k] {
                place(body, kinds[k].middle, v3(kinds[k].zero, 0.0, 0.0))
            } else {
                place(rocket, datum, v3(kinds[k].zero, 0.0, 0.0))
            }
        })
    }
}

/// North, east and down at `r`.
pub(crate) fn level(r: Vec3) -> Attitude {
    let down = -r.unit();
    let east = v3(0.0, 0.0, 1.0).cross(r).unit();
    Attitude {
        x: east.cross(down),
        y: east,
        z: down,
    }
}

/// The quaternion (w, x, y, z) that turns the axes of `body` into those of `level`.
pub(crate) fn quaternion(level: &Attitude, body: &Attitude) -> [f64; 4] {
    let columns = [body.x, body.y, body.z].map(|axis| {
        let seen = level.into_body(axis);
        [seen.x, seen.y, seen.z]
    });
    let cell = |row: usize, column: usize| columns[column][row];
    let trace = cell(0, 0) + cell(1, 1) + cell(2, 2);
    if trace > 0.0 {
        let scale = 2.0 * (trace + 1.0).sqrt();
        return [
            0.25 * scale,
            (cell(2, 1) - cell(1, 2)) / scale,
            (cell(0, 2) - cell(2, 0)) / scale,
            (cell(1, 0) - cell(0, 1)) / scale,
        ];
    }
    let i = (0..3)
        .max_by(|a, b| cell(*a, *a).total_cmp(&cell(*b, *b)))
        .unwrap_or(0);
    let (j, k) = ((i + 1) % 3, (i + 2) % 3);
    let scale = 2.0
        * (1.0 + cell(i, i) - cell(j, j) - cell(k, k))
            .max(1e-12)
            .sqrt();
    let mut q = [0.0; 4];
    q[0] = (cell(k, j) - cell(j, k)) / scale;
    q[1 + i] = 0.25 * scale;
    q[1 + j] = (cell(j, i) + cell(i, j)) / scale;
    q[1 + k] = (cell(k, i) + cell(i, k)) / scale;
    q
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::RADIUS;

    /// A rocket over the equator, nose up, right side to the east.
    fn upright() -> Body {
        let up = v3(1.0, 0.0, 0.0);
        Body {
            r: up * (RADIUS + 100_000.0),
            v: v3(0.0, 3_000.0, 0.0),
            q: Attitude::facing(up, v3(0.0, 1.0, 0.0)),
            w: Vec3::default(),
            felt: Vec3::default(),
        }
    }

    #[test]
    fn a_part_still_attached_is_seen_where_the_model_has_it() {
        let seen = Parts::default().seen(&upright(), None);
        assert!((seen[0].0 - v3(0.0, 0.0, DATUM)).length() < 1e-6);
        assert!((seen[COUNT].0 - v3(-0.0734, 0.0, DATUM - CRAFT_ZERO.x)).length() < 1e-6);
        // Nose up is a quarter turn about the right side, which points east.
        let half = std::f64::consts::FRAC_1_SQRT_2;
        let q = seen[0].1;
        assert!((q[0].abs() - half).abs() < 1e-9 && (q[2].abs() - half).abs() < 1e-9);
    }

    #[test]
    fn dropped_boosters_spread_outward_and_do_not_jump() {
        let rocket = upright();
        let mut parts = Parts::default();
        parts.leave(does::SRB_SEPARATE, &rocket);
        let start = parts.seen(&rocket, None);
        assert!((start[0].0 - v3(0.0, 0.0, DATUM)).length() < 1e-6);
        for _ in 0..200 {
            parts.step(0.005);
        }
        for (k, (y, _)) in BOOSTERS.iter().enumerate() {
            let body = parts.0[k].expect("it left");
            let east = body.v.y - rocket.v.y;
            assert!(east * y > 0.0, "booster {k} goes to its own side");
        }
        assert!(parts.0[4].is_none(), "the fairing stays");
    }
}
