//! # World
//!
//! The truth: the Earth, the air, the vehicle, its engines and its actuators.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/world.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//! ## Design
//!
//! A round Earth that turns, an exponential atmosphere with a steady wind, and
//! rigid bodies moved in fixed steps. Engine, mass and air figures are
//! published ones where there are any and estimates otherwise, and they differ
//! a little from what the flight computers believe, as in a real flight. Two
//! simplifications: the bodies do not bend and propellant does not slosh; and
//! the rocket's position does not jump when a stage leaves, although its centre
//! of mass does.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::cut;
use crate::glide::{self, Glider};
use crate::math::{v3, Attitude, Noise, Vec3};
use crate::parts::{Parts, BOOSTERS, CRAFT_MIDDLE, CRAFT_ZERO, DATUM};
use crate::ports;

/// The Earth's radius, m.
pub const RADIUS: f64 = 6_371_000.0;
/// The Earth's pull, m3/s2.
pub const MU: f64 = 3.986_004_418e14;
/// The Earth's turn, rad/s.
pub const TURN: f64 = 7.292_115_9e-5;
/// The launch pad: Cape Canaveral, degrees north and east.
pub const PAD: (f64, f64) = (28.583, -80.583);
/// The wanted orbit's inclination, degrees.
const INCLINATION: f64 = 51.6;

/// Full thrust of one main engine in a vacuum, N.
const MAIN_THRUST: f64 = 2_690_000.0;
/// Its exhaust speed, m/s.
const MAIN_EXHAUST: f64 = 3_330.0;
/// Its nozzle's exit area, m2.
const MAIN_EXIT: f64 = 2.6;
/// Its chamber pressure at full thrust, bar.
const MAIN_PRESSURE: f64 = 134.0;
/// Peak thrust of one solid booster in a vacuum, N.
const SRB_THRUST: f64 = 2_060_000.0;
/// Its nozzle's exit area, m2.
const SRB_EXIT: f64 = 1.3;
/// Its peak chamber pressure, bar.
const SRB_PRESSURE: f64 = 90.0;
/// Its propellant, kg.
const SRB_PROPELLANT: f64 = 47_900.0;
/// Thrust of one upper-stage engine, N.
const UPPER_THRUST: f64 = 105_600.0;
/// Its exhaust speed, m/s.
const UPPER_EXHAUST: f64 = 4_435.0;
/// Its chamber pressure, bar.
const UPPER_PRESSURE: f64 = 44.0;
/// The push of one of the spaceplane's thrusters, N.
const PORT_FORCE: f64 = 112.0;
/// The mass of the spaceplane with its module, kg.
const CRAFT_MASS: f64 = 15_500.0;
/// The push of the module's own engines together, N; not published.
const MODULE_THRUST: f64 = 8_000.0;

/// The solid boosters' chamber pressure over time, seconds and share of the peak.
const SRB_CURVE: [(f64, f64); 7] = [
    (0.0, 0.0),
    (0.35, 0.90),
    (20.0, 1.0),
    (50.0, 0.72),
    (80.0, 0.50),
    (86.0, 0.02),
    (90.0, 0.0),
];

/// Moves `value` towards `goal` with the lag `lag` (s), at most `rate` per second.
fn follow(value: &mut f64, goal: f64, lag: f64, rate: f64, dt: f64) {
    let step = (goal - *value) * (dt / lag).min(1.0);
    *value += step.clamp(-rate * dt, rate * dt);
}

/// The value at `x` on a line through `points`.
fn on_curve(points: &[(f64, f64)], x: f64) -> f64 {
    points
        .windows(2)
        .find(|pair| x >= pair[0].0 && x < pair[1].0)
        .map_or(0.0, |pair| {
            pair[0].1 + (pair[1].1 - pair[0].1) * (x - pair[0].0) / (pair[1].0 - pair[0].0)
        })
}

/// One moving body.
#[derive(Clone, Copy, Debug)]
pub struct Body {
    /// Position, inertial, m.
    pub r: Vec3,
    /// Velocity, inertial, m/s.
    pub v: Vec3,
    /// Attitude.
    pub q: Attitude,
    /// Turn rate, body axes, rad/s.
    pub w: Vec3,
    /// What an accelerometer feels, body axes, m/s2.
    pub felt: Vec3,
}

impl Body {
    /// One step under `force` (N) and `torque` (N m) in body axes.
    pub(crate) fn step(&mut self, mass: f64, inertia: Vec3, force: Vec3, torque: Vec3, dt: f64) {
        let d = self.r.length();
        self.felt = force * (1.0 / mass);
        let middle = self.q.turned(self.w * (0.5 * dt));
        self.v += (middle.out(self.felt) + self.r * (-MU / (d * d * d))) * dt;
        self.r += self.v * dt;
        let spin = v3(
            inertia.x * self.w.x,
            inertia.y * self.w.y,
            inertia.z * self.w.z,
        );
        let t = torque - self.w.cross(spin);
        self.w += v3(t.x / inertia.x, t.y / inertia.y, t.z / inertia.z) * dt;
        self.q = self.q.turned(self.w * dt);
    }
    /// Height above the round Earth, m.
    #[must_use]
    pub fn altitude(&self) -> f64 {
        self.r.length() - RADIUS
    }
}

/// What the rocket's computer asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct RocketCommand {
    /// Main engine throttles, percent.
    pub main: [f64; 2],
    /// Upper-stage throttles, percent.
    pub upper: [f64; 2],
    /// Main engine tilts, pitch and yaw, degrees.
    pub main_tilt: [[f64; 2]; 2],
    /// Upper-stage engine tilts.
    pub upper_tilt: [[f64; 2]; 2],
    /// Coast thrusters: roll + -, pitch + -, yaw + -.
    pub jets: u8,
    /// One bit per one-time command.
    pub discretes: u16,
}

/// What the spaceplane's computer asks for.
#[derive(Clone, Copy, Debug, Default)]
pub struct CraftCommand {
    /// Control surfaces, degrees.
    pub surface: [f64; 7],
    /// Wing fold, solar arrays and gear, degrees.
    pub moving: [f64; 3],
    /// One bit per thruster.
    pub thrusters: u32,
    /// One bit per other thing it does; see [`craft_does`].
    pub discretes: u8,
}

/// A liquid engine.
#[derive(Clone, Copy, Debug, Default)]
pub struct Engine {
    /// Chamber pressure over its full value.
    pub power: f64,
    /// Tilt now, pitch and yaw, radians.
    pub tilt: [f64; 2],
}

/// The whole vehicle and everything around it.
#[derive(Clone, Debug)]
pub struct World {
    /// Seconds since the start.
    pub t: f64,
    /// The rocket, or what is left of it.
    pub rocket: Body,
    /// The spaceplane once it is free.
    pub craft: Option<Body>,
    /// Main engines.
    pub main: [Engine; 2],
    /// Upper-stage engines.
    pub upper: [Engine; 2],
    /// Solid boosters' chamber pressure over its peak.
    pub srb: [f64; 4],
    /// When the boosters were lit.
    lit: Option<f64>,
    /// Core and upper-stage propellant and that left in each booster, kg.
    pub propellant: [f64; 3],
    /// Control surfaces, measured, degrees.
    pub surface: [f64; 7],
    /// Wings (2), arrays (2) and gear, measured, degrees.
    pub moving: [f64; 5],
    /// One-time commands already carried out.
    pub done: u16,
    /// Pressure of the moving air, Pa.
    pub dynamic_pressure: f64,
    /// Speed over the speed of sound.
    pub mach: f64,
    /// Angle between the nose and the oncoming air, degrees.
    pub attack: f64,
    /// Total mass of the rocket, kg.
    pub mass: f64,
    /// Total thrust, N.
    pub thrust: f64,
    /// What the rocket has dropped.
    pub parts: Parts,
    /// The air, the heat and the ground around the spaceplane.
    pub glider: Glider,
    /// Where on the runway it touched down: see [`cut::on_runway`].
    pub landed_on: Option<[f64; 2]>,
    /// Whether the spaceplane has let its module go.
    pub alone: bool,
    /// Whether the module's engines burn.
    pub burning: bool,
    /// Gusts, m/s.
    gust: Vec3,
    /// Where the gusts come from.
    noise: Noise,
}

/// The one-time commands.
pub mod does {
    /// Light the solid boosters.
    pub const SRB_IGNITE: u16 = 1;
    /// Let go of the pad.
    pub const RELEASE: u16 = 2;
    /// Drop the solid boosters.
    pub const SRB_SEPARATE: u16 = 4;
    /// Drop the fairing.
    pub const FAIRING: u16 = 8;
    /// Drop the core stage.
    pub const STAGE: u16 = 16;
    /// Let the spaceplane go.
    pub const CRAFT: u16 = 32;
}

/// What the spaceplane's computer switches.
pub mod craft_does {
    /// Burn the module's engines.
    pub const BURN: u8 = 1;
    /// Let the module go.
    pub const MODULE: u8 = 2;
    /// Hold the wheels' brakes.
    pub const BRAKE: u8 = 4;
}

/// Latitude, longitude (degrees) and height (m) of the inertial place `r` after
/// `t` seconds.
#[must_use]
pub fn on_earth(r: Vec3, t: f64) -> [f64; 3] {
    let latitude = (r.z / r.length()).asin().to_degrees();
    let longitude = r.y.atan2(r.x).to_degrees() - (TURN * t).to_degrees();
    [
        latitude,
        (longitude + 180.0).rem_euclid(360.0) - 180.0,
        r.length() - RADIUS,
    ]
}

/// The pad's direction from the Earth's centre when it has turned for `t` seconds.
pub(crate) fn pad(t: f64) -> Vec3 {
    let (lat, lon) = (PAD.0.to_radians(), PAD.1.to_radians() + TURN * t);
    v3(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}

/// The normal of the orbit plane through `up` that climbs to the north-east.
#[must_use]
pub fn plane(up: Vec3) -> Vec3 {
    let east = v3(0.0, 0.0, 1.0).cross(up).unit();
    let north = up.cross(east);
    let sin = INCLINATION.to_radians().cos() / (up.x * up.x + up.y * up.y).sqrt();
    let along = east * sin + north * (1.0 - sin * sin).max(0.0).sqrt();
    up.cross(along)
}

impl World {
    /// The vehicle on its pad, fuelled.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let up = pad(0.0);
        let mut world = Self {
            t: 0.0,
            rocket: Body {
                r: up * RADIUS,
                v: Vec3::default(),
                q: Attitude::facing(up, -plane(up)),
                w: Vec3::default(),
                felt: Vec3::default(),
            },
            craft: None,
            main: [Engine::default(); 2],
            upper: [Engine::default(); 2],
            srb: [0.0; 4],
            lit: None,
            propellant: [454_000.0, 54_000.0, SRB_PROPELLANT],
            surface: [0.0; 7],
            moving: [70.0, 70.0, 0.0, 0.0, 0.0],
            done: 0,
            dynamic_pressure: 0.0,
            mach: 0.0,
            attack: 0.0,
            mass: 0.0,
            thrust: 0.0,
            parts: Parts::default(),
            glider: Glider::default(),
            landed_on: None,
            alone: false,
            burning: false,
            gust: Vec3::default(),
            noise: Noise::new(seed),
        };
        world.hold();
        world
    }

    /// Whether a one-time command has been carried out.
    #[must_use]
    pub fn has(&self, what: u16) -> bool {
        self.done & what != 0
    }

    /// Keeps the rocket on its pad as the Earth turns.
    fn hold(&mut self) {
        let up = pad(self.t);
        let axis = v3(0.0, 0.0, TURN);
        self.rocket.r = up * RADIUS;
        self.rocket.v = axis.cross(self.rocket.r);
        self.rocket.w = self.rocket.q.into_body(axis);
        self.rocket.felt = self.rocket.q.into_body(
            axis.cross(self.rocket.v) + self.rocket.r * (MU / (RADIUS * RADIUS * RADIUS)),
        );
    }

    /// Mass, station of the centre of mass and inertia of the rocket as it is.
    fn balance(&self) -> (f64, f64, Vec3) {
        let [core, upper, srb] = self.propellant;
        let (core_part, upper_part) = (core / 454_000.0, upper / 54_000.0);
        // Mass, station, length, radius of each lump.
        let mut lumps = Vec::with_capacity(7);
        if !self.has(does::CRAFT) {
            lumps.push([CRAFT_MASS, 52.3, 12.0, 1.8]);
        }
        if !self.has(does::STAGE) {
            lumps.push([36_600.0, 14.2, 33.0, 2.6]);
            lumps.push([core, 2.5 + 14.0 * core_part, 28.0 * core_part, 1.0]);
        }
        if !self.has(does::SRB_SEPARATE) {
            lumps.push([4.0 * (5_250.0 + srb), 10.4, 20.0, 5.0]);
        }
        lumps.push([5_850.0, 40.0, 11.0, 2.6]);
        lumps.push([upper, 35.5 + 4.7 * upper_part, 9.4 * upper_part, 1.0]);
        if !self.has(does::FAIRING) {
            lumps.push([4_000.0, 56.0, 21.0, 2.7]);
        }
        let mass: f64 = lumps.iter().map(|l| l[0]).sum();
        let station = lumps.iter().map(|l| l[0] * l[1]).sum::<f64>() / mass;
        let roll: f64 = lumps.iter().map(|l| 0.5 * l[0] * l[3] * l[3]).sum();
        let pitch: f64 = lumps
            .iter()
            .map(|l| l[0] * ((l[1] - station).powi(2) + (3.0 * l[3] * l[3] + l[2] * l[2]) / 12.0))
            .sum();
        (mass, station, v3(roll, pitch, pitch))
    }

    /// Carries out the one-time commands that are new.
    fn obey(&mut self, discretes: u16) {
        let new = discretes & !self.done;
        if new & does::SRB_IGNITE != 0 {
            self.lit = Some(self.t);
        }
        self.parts.leave(new, &self.rocket);
        if new & does::STAGE != 0 {
            self.rocket.v += self.rocket.q.x * 0.8;
        }
        self.done |= new;
        if new & does::CRAFT != 0 {
            let mut craft = self.rocket;
            let arm = v3(CRAFT_MIDDLE - DATUM, 0.0, 0.0);
            craft.r += craft.q.out(arm);
            craft.v += craft.q.out(craft.w.cross(arm)) + craft.q.x * 0.35;
            self.rocket.v += self.rocket.q.x * -0.4;
            self.craft = Some(craft);
        }
    }

    /// Moves the world on by `dt` seconds.
    pub fn step(&mut self, rocket: &RocketCommand, craft: &CraftCommand, dt: f64) {
        self.obey(rocket.discretes);
        self.actuators(craft, dt);
        self.engines(rocket, dt);
        self.t += dt;
        if self.has(does::RELEASE) {
            self.fly(rocket, dt);
        } else {
            self.hold();
        }
        if craft.discretes & craft_does::MODULE != 0 {
            self.leave_module();
        }
        self.parts.step(dt);
        if let Some(mut body) = self.craft {
            self.glide(&mut body, craft, dt);
            self.craft = Some(body);
        }
    }

    /// Lets the spaceplane's module go, once.
    fn leave_module(&mut self) {
        let Some(body) = self.craft.as_mut().filter(|_| !self.alone) else {
            return;
        };
        self.alone = true;
        self.parts.leave_module(body);
        // Alone, its centre of mass is that of the model's zero.
        let ahead = CRAFT_ZERO - v3(CRAFT_MIDDLE, 0.0, 0.0);
        body.r += body.q.out(ahead);
        body.v += body.q.out(body.w.cross(ahead)) + body.q.x * 0.3;
    }

    /// Forces on the free spaceplane, and its step.
    fn glide(&mut self, body: &mut Body, craft: &CraftCommand, dt: f64) {
        let flying = self.glider.touchdown.is_none();
        self.burning = craft.discretes & craft_does::BURN != 0 && !self.alone;
        let (mass, inertia, shift) = if self.alone {
            (glide::MASS, glide::INERTIA, CRAFT_MIDDLE - CRAFT_ZERO.x)
        } else {
            (CRAFT_MASS, v3(26_000.0, 195_000.0, 200_000.0), 0.0)
        };
        let brake = f64::from(u8::from(craft.discretes & craft_does::BRAKE != 0));
        let wind = self.wind(body, dt);
        let [mut force, mut torque] =
            self.glider
                .forces(body, &self.surface, self.moving[4], brake, wind, dt);
        for (k, (at, push)) in ports::AT.iter().zip(&ports::PUSH).enumerate() {
            if craft.thrusters & (1 << k) != 0 {
                force += *push * PORT_FORCE;
                torque += (*at + v3(shift, 0.0, 0.0)).cross(*push * PORT_FORCE);
            }
        }
        if self.burning {
            force += v3(MODULE_THRUST, 0.0, 0.0);
        }
        if let Some(touchdown) = self.glider.touchdown.filter(|_| flying) {
            self.landed_on = Some(cut::on_runway(touchdown.at, self.t));
        }
        body.step(mass, inertia, force, torque, dt);
    }

    /// The air's own motion where `body` is: a wind from the west, strongest at
    /// 11 km, with gusts.
    fn wind(&mut self, body: &Body, dt: f64) -> Vec3 {
        let height = body.altitude();
        let east = v3(0.0, 0.0, 1.0).cross(body.r).unit();
        self.gust = self.gust * (1.0 - dt / 2.0) + self.noise.vector(1.5 * dt.sqrt());
        // Near the ground it is the weather of a good landing day.
        let calm = 0.35 + 0.65 * (height / 3_000.0).clamp(0.0, 1.0);
        let calm = if self.alone { calm } else { 1.0 };
        east * (28.0 * (-((height - 11_000.0) / 6_000.0).powi(2)).exp()) + self.gust * calm
    }

    /// Surfaces, wings, arrays and gear follow their commands.
    fn actuators(&mut self, craft: &CraftCommand, dt: f64) {
        for (now, goal) in self.surface.iter_mut().zip(craft.surface) {
            follow(now, goal, 0.08, 60.0, dt);
        }
        let [wing, array, gear] = craft.moving;
        for (now, (goal, rate)) in self.moving.iter_mut().zip([
            (wing, 5.0),
            (wing, 4.8),
            (array, 7.0),
            (array, 7.2),
            (gear, 30.0),
        ]) {
            follow(now, goal, 0.2, rate, dt);
        }
    }

    /// Engines follow their throttles and burn propellant.
    fn engines(&mut self, command: &RocketCommand, dt: f64) {
        let core = !self.has(does::STAGE) && self.propellant[0] > 0.0;
        let upper = self.has(does::STAGE) && self.propellant[1] > 0.0;
        for i in 0..2 {
            let goal = if core { command.main[i] / 100.0 } else { 0.0 };
            let lag = if self.main[i].power < 0.35 { 0.7 } else { 0.25 };
            follow(&mut self.main[i].power, goal, lag, 2.0, dt);
            let goal = if upper { command.upper[i] / 100.0 } else { 0.0 };
            follow(&mut self.upper[i].power, goal, 0.45, 2.0, dt);
            for axis in 0..2 {
                let goal = command.main_tilt[i][axis].to_radians();
                follow(&mut self.main[i].tilt[axis], goal, 0.05, 0.35, dt);
                let goal = command.upper_tilt[i][axis].to_radians();
                follow(&mut self.upper[i].tilt[axis], goal, 0.05, 0.35, dt);
            }
            self.propellant[0] -= self.main_flow(i) * dt;
            self.propellant[1] -= self.upper_flow(i) * dt;
        }
        self.propellant[0] = self.propellant[0].max(0.0);
        self.propellant[1] = self.propellant[1].max(0.0);
        if let Some(lit) = self.lit {
            let area: f64 = SRB_CURVE
                .windows(2)
                .map(|p| f64::midpoint(p[0].1, p[1].1) * (p[1].0 - p[0].0))
                .sum();
            for (k, power) in self.srb.iter_mut().enumerate() {
                // No two solids burn alike.
                let pace = [1.0, 1.006, 0.995, 1.003][k];
                *power = on_curve(&SRB_CURVE, (self.t - lit) * pace);
            }
            let used = self.srb.iter().sum::<f64>() / 4.0 * SRB_PROPELLANT / area * dt;
            self.propellant[2] = (self.propellant[2] - used).max(0.0);
        }
    }

    /// Flow into a main engine, kg/s.
    #[must_use]
    pub fn main_flow(&self, i: usize) -> f64 {
        MAIN_THRUST / MAIN_EXHAUST * self.main[i].power
    }
    /// Flow into an upper-stage engine, kg/s.
    #[must_use]
    pub fn upper_flow(&self, i: usize) -> f64 {
        UPPER_THRUST / UPPER_EXHAUST * self.upper[i].power
    }
    /// Chamber pressure of a main engine, bar.
    #[must_use]
    pub fn main_pressure(&self, i: usize) -> f64 {
        MAIN_PRESSURE * self.main[i].power
    }
    /// Chamber pressure of an upper-stage engine, bar.
    #[must_use]
    pub fn upper_pressure(&self, i: usize) -> f64 {
        UPPER_PRESSURE * self.upper[i].power
    }
    /// Chamber pressure of a booster, bar; none once it is gone.
    #[must_use]
    pub fn srb_pressure(&self, i: usize) -> f64 {
        if self.has(does::SRB_SEPARATE) {
            0.0
        } else {
            SRB_PRESSURE * self.srb[i]
        }
    }

    /// Forces on the flying rocket, and its step.
    fn fly(&mut self, command: &RocketCommand, dt: f64) {
        let (mass, station, inertia) = self.balance();
        let height = self.rocket.altitude();
        let outside = 101_325.0 * (-height / 7_100.0).exp();
        let mut force = Vec3::default();
        let mut torque = Vec3::default();
        let mut push = |at: Vec3, thrust: f64, tilt: [f64; 2]| {
            let f = v3(1.0, tilt[1], tilt[0]).unit() * thrust.max(0.0);
            force += f;
            torque += at.cross(f);
        };
        for (i, side) in [-1.0, 1.0].into_iter().enumerate() {
            if !self.has(does::STAGE) {
                let e = self.main[i];
                let thrust = MAIN_THRUST * e.power - MAIN_EXIT * outside * e.power.min(1.0);
                push(v3(-station, 1.25 * side, 0.0), thrust, e.tilt);
            }
            let e = self.upper[i];
            push(
                v3(34.0 - station, 0.95 * side, 0.0),
                UPPER_THRUST * e.power,
                e.tilt,
            );
        }
        if !self.has(does::SRB_SEPARATE) {
            for (k, (y, z)) in BOOSTERS.into_iter().enumerate() {
                let thrust = self.srb[k] * SRB_THRUST - SRB_EXIT * outside * self.srb[k].min(1.0);
                push(v3(-station, y, z), thrust, [0.0; 2]);
            }
        }
        self.thrust = force.length();
        self.mass = mass;

        let spin = v3(0.0, 0.0, TURN);
        let body = self.rocket;
        let wind = self.wind(&body, dt);
        let air = self
            .rocket
            .q
            .into_body(self.rocket.v - spin.cross(self.rocket.r) - wind);
        let speed = air.length();
        self.dynamic_pressure = 0.5 * 1.225 * (-height / 7_500.0).exp() * speed * speed;
        self.mach = speed / 300.0;
        self.attack = air.y.hypot(air.z).atan2(air.x).to_degrees();
        let drag = 0.35 + 0.45 * (-((self.mach - 1.2) / 0.5).powi(2)).exp();
        let area = if self.has(does::SRB_SEPARATE) {
            22.9
        } else {
            31.0
        };
        let side = -4.0 * 22.9 * self.dynamic_pressure / speed.max(1.0);
        let lift = v3(0.0, air.y * side, air.z * side);
        force += v3(-drag * area * self.dynamic_pressure, 0.0, 0.0) + lift;
        torque += v3(36.0 - station, 0.0, 0.0).cross(lift);

        for (axis, torque) in [&mut torque.x, &mut torque.y, &mut torque.z]
            .into_iter()
            .enumerate()
        {
            let strength = if axis == 0 { 900.0 } else { 3_200.0 };
            let on = |bit: usize| f64::from((command.jets >> bit) & 1);
            *torque += strength * (on(2 * axis) - on(2 * axis + 1));
        }
        self.rocket.step(mass, inertia, force, torque, dt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_orbit_plane_holds_the_pad_and_has_the_wanted_tilt() {
        let up = pad(0.0);
        let normal = plane(up);
        assert!(normal.dot(up).abs() < 1e-12);
        assert!((normal.z.acos().to_degrees() - INCLINATION).abs() < 1e-9);
        assert!(normal.cross(up).z > 0.0, "it climbs to the north");
    }

    #[test]
    fn a_free_body_keeps_its_energy_for_an_orbit() {
        let r = RADIUS + 250_000.0;
        let mut body = Body {
            r: v3(r, 0.0, 0.0),
            v: v3(0.0, (MU / r).sqrt(), 0.0),
            q: Attitude::facing(v3(1.0, 0.0, 0.0), v3(0.0, 1.0, 0.0)),
            w: Vec3::default(),
            felt: Vec3::default(),
        };
        for _ in 0..536_000 {
            body.step(
                1.0,
                v3(1.0, 1.0, 1.0),
                Vec3::default(),
                Vec3::default(),
                0.01,
            );
        }
        assert!((body.r.length() - r).abs() < 100.0);
    }

    #[test]
    fn a_tilted_engine_turns_the_nose_the_way_the_computer_expects() {
        let mut world = World::new(1);
        world.done = does::RELEASE;
        world.main = [Engine {
            power: 1.0,
            tilt: [0.03, 0.0],
        }; 2];
        world.fly(&RocketCommand::default(), 0.005);
        assert!(world.rocket.w.y > 0.0);
        assert!(world.rocket.w.z.abs() < world.rocket.w.y);
    }
}
