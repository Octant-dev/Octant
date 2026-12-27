//! # Glide
//!
//! The spaceplane on its own: the air it flies on, the heat it meets and the
//! runway it rolls on.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/glide.rs` | Flight simulator | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Glider`] | struct | the air around the spaceplane, its heat and its wheels |
//! | [`Glider::forces`] | fn | what air and ground do to it |
//! | [`Air`] | struct | the air as its probes feel it |
//! | [`Touchdown`] | struct | how it met the ground |
//!
//! ## Design
//!
//! The reference area, length and span are those of NASA's HL-20 reports
//! (TM-4302), from which the spaceplane descends. The coefficients are simple
//! curves fitted by eye to what is published of that shape: a lift to drag
//! ratio near 4 below the speed of sound and near 1.7 far above it. Mass,
//! inertia and control powers are estimates; none are published.
//!
//! The nose's temperature balances the heat of the oncoming air (Sutton and
//! Graves) with what the nose radiates.
//!
//! The runway is at sea level on the round Earth, and is everywhere: a
//! spaceplane that misses it rolls on in the grass.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{v3, Vec3};
use crate::world::{Body, TURN};

/// Its mass without the module, kg.
pub const MASS: f64 = 11_000.0;
/// Its inertia without the module, kg m2.
pub const INERTIA: Vec3 = v3(14_000.0, 62_000.0, 66_000.0);
/// Reference area, m2.
const AREA: f64 = 26.612;
/// Reference length, m.
const LENGTH: f64 = 8.608;
/// Reference span, m.
const SPAN: f64 = 4.234;

/// How far the nose skid and the main wheels stand below the centre of mass
/// with the gear out, m.
const STANCE: f64 = 1.70;
/// The same for the belly, m.
const BELLY: f64 = 0.71;
/// Where it touches the ground: forward and right, m, and the share of a
/// brake's grip there.
const FEET: [(f64, f64, f64); 3] = [(3.46, 0.0, 0.0), (-1.45, -1.55, 1.0), (-1.45, 1.55, 1.0)];
/// The gear's angle when it is out, degrees.
pub const GEAR_OUT: f64 = 125.0;

/// The heat a radius of 0.5 m takes, W/m2 for density^0.5 speed^3.
const HEATING: f64 = 1.74e-4 * std::f64::consts::SQRT_2;
/// What a tile radiates, W/m2/K4.
const RADIATES: f64 = 0.85 * 5.67e-8;
/// Share of the nose's heat at the nose, a wing's leading edge and the belly.
const SHARES: [f64; 3] = [1.0, 0.45, 0.14];
/// How fast each follows, s.
const SOAK: [f64; 3] = [10.0, 7.0, 14.0];

/// The air as the spaceplane's probes feel it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Air {
    /// Speed over the speed of sound.
    pub mach: f64,
    /// Pressure of the moving air, Pa.
    pub pressure: f64,
    /// Angle of attack and of sideslip, degrees.
    pub attack: f64,
    /// Angle of sideslip, degrees.
    pub slip: f64,
}

/// How it met the ground.
#[derive(Clone, Copy, Debug)]
pub struct Touchdown {
    /// How fast it came down, m/s.
    pub sink: f64,
    /// Its speed through the air, m/s.
    pub speed: f64,
    /// Its angle of attack, degrees.
    pub attack: f64,
    /// Where, inertial, m.
    pub at: Vec3,
}

/// What surrounds the spaceplane.
#[derive(Clone, Copy, Debug)]
pub struct Glider {
    /// The air.
    pub air: Air,
    /// Temperatures of nose, wing edge and belly, K.
    pub heat: [f64; 3],
    /// Whether its weight is on its wheels.
    pub landed: bool,
    /// Its first touch of the ground.
    pub touchdown: Option<Touchdown>,
}

impl Default for Glider {
    fn default() -> Self {
        Self {
            air: Air::default(),
            heat: [270.0; 3],
            landed: false,
            touchdown: None,
        }
    }
}

/// 0 below `low`, 1 above `high`, smooth between.
fn between(low: f64, high: f64, x: f64) -> f64 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Lift and drag coefficients of the clean shape at `attack` degrees.
fn lift_and_drag(attack: f64, mach: f64) -> [f64; 2] {
    let slow = {
        // Past 22 degrees the wings hold no more.
        let lift = 0.044 * (attack.clamp(-22.0, 22.0) + 0.5);
        let shock = 0.07 * (-((mach - 1.1) / 0.35).powi(2)).exp();
        [lift, 0.055 + shock + 0.30 * lift * lift]
    };
    let fast = {
        let (s, c) = attack.to_radians().sin_cos();
        let normal = 2.0 * s * s.abs() + 0.3 * s;
        [normal * c - 0.06 * s, normal * s + 0.06 * c]
    };
    let f = between(0.9, 5.0, mach);
    [0, 1].map(|k| slow[k] + (fast[k] - slow[k]) * f)
}

impl Glider {
    /// Force (N) and torque (N m) in body axes on `body`, with the control
    /// surfaces at `surface` degrees, the gear at `gear` and the brakes' grip
    /// `brake`, 0 to 1. `wind` is the air's own motion, inertial.
    pub fn forces(
        &mut self,
        body: &Body,
        surface: &[f64; 7],
        gear: f64,
        brake: f64,
        wind: Vec3,
        dt: f64,
    ) -> [Vec3; 2] {
        let height = body.altitude();
        let ground = v3(0.0, 0.0, TURN).cross(body.r);
        let v = body.q.into_body(body.v - ground - wind);
        let speed = v.length().max(0.1);
        let density = 1.225 * (-height / 7_500.0).exp();
        let pressure = 0.5 * density * speed * speed;
        let mach = speed / 300.0;
        let attack = v.z.atan2(v.x).to_degrees();
        let slip = (v.y / speed).clamp(-1.0, 1.0).asin().to_degrees();
        self.air = Air {
            mach,
            pressure,
            attack,
            slip,
        };

        for ((heat, share), soak) in self.heat.iter_mut().zip(SHARES).zip(SOAK) {
            let into =
                share * HEATING * density.sqrt() * speed.powi(3) + RADIATES * 250_f64.powi(4);
            *heat += ((into / RADIATES).powf(0.25) - *heat) * (dt / soak);
        }

        let [elevon_l, elevon_r, upper_l, upper_r, lower_l, lower_r, rudder] = *surface;
        let fast = between(0.9, 5.0, mach);
        let [lift, clean] = lift_and_drag(attack, mach);
        let open = (lower_l + lower_r - upper_l - upper_r) * 0.5;
        let drag = clean + 0.0014 * open + 0.025 * (gear / GEAR_OUT);
        let (s, c) = attack.to_radians().sin_cos();
        let load = pressure * AREA;
        let mut force = v3(lift * s - drag * c, -0.015 * slip, -lift * c - drag * s) * load;

        let elevator = f64::midpoint(elevon_l, elevon_r);
        let aileron = elevon_l - elevon_r;
        let flaps = (lower_l + lower_r + upper_l + upper_r) * 0.25;
        let turn = body.w * (0.5 / speed);
        let pitch = -0.0022 * (attack - 10.0 - 20.0 * fast)
            - 0.0035 * elevator
            - 0.003 * flaps
            - 0.3 * turn.y * LENGTH;
        let roll = -0.0018 * slip + 0.0006 * aileron - 0.35 * turn.x * SPAN;
        let yaw = 0.0022 * slip
            - 0.0010 * rudder * (1.0 - 0.8 * fast)
            - 0.0001 * aileron
            - 0.4 * turn.z * SPAN;
        let mut torque = v3(roll * SPAN, pitch * LENGTH, yaw * SPAN) * load;

        self.landed = false;
        if height < 10.0 {
            let [push, twist] = self.wheels(body, gear, brake);
            force += push;
            torque += twist;
            if self.landed && self.touchdown.is_none() {
                self.touchdown = Some(Touchdown {
                    sink: -body.v.dot(body.r.unit()),
                    speed,
                    attack,
                    at: body.r,
                });
            }
        }
        [force, torque]
    }

    /// What the ground does.
    fn wheels(&mut self, body: &Body, gear: f64, brake: f64) -> [Vec3; 2] {
        const SPRING: f64 = 260_000.0;
        const DAMPER: f64 = 26_000.0;
        let up = body.r.unit();
        let still = v3(0.0, 0.0, TURN).cross(body.r);
        // Along the ground the way the nose points, and to its right.
        let ahead = (body.q.x - up * body.q.x.dot(up)).unit();
        let aside = ahead.cross(up);
        // Unloaded, the legs are longer by what the weight presses them in.
        let leg = BELLY + (STANCE + 0.14 - BELLY) * (gear / GEAR_OUT);
        let mut sum = [Vec3::default(); 2];
        for (x, y, grip) in FEET {
            let foot = v3(x, y, leg);
            let at = body.q.out(foot);
            let deep = -(body.altitude() + at.dot(up));
            if deep <= 0.0 {
                continue;
            }
            self.landed = true;
            let v = body.v - still + body.q.out(body.w.cross(foot));
            let weight = (SPRING * deep - DAMPER * v.dot(up)).max(0.0);
            // A wheel rolls easily and holds sideways; the skid drags.
            let roll = if grip > 0.0 {
                0.02 + 0.33 * brake * grip
            } else {
                0.22
            };
            let along = -(v.dot(ahead) / 0.3).clamp(-1.0, 1.0) * roll;
            let across =
                -(v.dot(aside) / 1.5).clamp(-1.0, 1.0) * if grip > 0.0 { 0.6 } else { 0.25 };
            let push = body
                .q
                .into_body((up + ahead * along + aside * across) * weight);
            sum[0] += push;
            sum[1] += foot.cross(push);
        }
        sum
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shape_glides_as_its_ancestor_did() {
        let best = |mach: f64| {
            (0..45)
                .map(|a| lift_and_drag(f64::from(a), mach))
                .map(|[lift, drag]| lift / drag)
                .fold(0.0, f64::max)
        };
        assert!((3.5..4.3).contains(&best(0.4)), "{}", best(0.4));
        assert!((1.2..1.8).contains(&best(20.0)), "{}", best(20.0));
    }
}
