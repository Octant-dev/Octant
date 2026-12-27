//! # Kestrel
//!
//! A small rocket that flies to the edge of space and lands on its engine, and
//! the computer that flies it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/kestrel.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Kestrel`] | struct | the rocket, its computer and the air around it |
//! | [`Kestrel::step`] | fn | flies one step of [`STEP`] seconds |
//! | [`Kestrel::fast`], [`Kestrel::slow`] | fn | what its computer sends 50 and 10 times a second |
//! | [`Phase`] | enum | where in the flight it is |
//!
//! ## Design
//!
//! Kestrel is an original rocket, so nothing about it was measured: its mass,
//! inertia, thrust and drag are estimates from its size. It is a rigid body with
//! six ways to move. The computer only moves the throttle, the engine's nozzle,
//! the four fins, the thrusters and the legs; the air and the ground do the rest.
//!
//! It goes up nearly straight and stays upright, so it comes down engine first.
//! **Falling, it leans away from where it wants to go**: the air pushes on the
//! side it shows. On the engine it leans towards it. The computer aims at where
//! the fall would end, not at where the pad is now.
//!
//! The ground is flat and level, x north, y east and z down from the pad it leaves,
//! which is right within a few metres for a flight this short.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::air::sky;
use crate::frame::Writer;
use crate::math::{v3, Attitude, Noise, Vec3};
use crate::solo::Flight;

/// The length of a step, s.
pub const STEP: f64 = 0.005;
/// Gravity on the ground, m/s2, and the Earth's radius, m.
const EARTH: [f64; 2] = [9.806_65, 6_371_000.0];
/// Mass without propellant, and propellant at the start, kg.
const MASS: [f64; 2] = [3_200.0, 7_300.0];
/// Thrust in space, N, and how much the air's pressure takes of it, m2.
const THRUST: [f64; 2] = [205_000.0, 0.2];
/// Propellant at full thrust, kg/s, and the least the engine can throttle to.
const ENGINE: [f64; 2] = [66.0, 0.2];
/// Length, and area across, m, m2.
const BODY: [f64; 2] = [15.0, 2.545];
/// The engine and the fins: how far behind and ahead of the middle of mass, m.
const ARMS: [f64; 2] = [6.0, 5.4];
/// Height of the middle of mass when it stands on its legs, m, and how far out they reach.
pub const STANDS: f64 = 7.7;
/// How far from the middle each foot stands, m.
const REACH: f64 = 3.0;
/// The spring and the damper of a leg, N/m and N s/m.
const LEG: [f64; 2] = [420_000.0, 42_000.0];
/// The pad it leaves, degrees, and the one it lands on, north and east of it, m.
const HOME: [f64; 2] = [28.560, -80.620];
/// Where it lands, m north and east of there.
pub const LANDING: Vec3 = v3(140.0, 380.0, 0.0);
/// How high it goes, m.
const APOGEE: f64 = 80_000.0;
/// Metres in a degree of latitude.
const DEGREE: f64 = 111_194.9;
/// The side force of the body for each radian it leans in the wind.
const SIDE: f64 = 3.6;

/// How far behind the middle of mass the air pushes, going up and coming down, m.
const CENTRE: [f64; 2] = [0.8, 1.0];

/// Where in the flight it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Phase {
    /// It stands, the engine off.
    Ready,
    /// The engine comes up, held down.
    Ignition,
    /// Climbing on the engine.
    Ascent,
    /// The engine is off and it still climbs.
    Coast,
    /// Past the top, engine first.
    Fall,
    /// The engine slows it down.
    LandingBurn,
    /// It stands again.
    Landed,
}

impl Phase {
    /// Every name, in order.
    pub const NAMES: [&'static str; 7] = [
        "ready",
        "ignition",
        "ascent",
        "coast",
        "fall",
        "landing burn",
        "landed",
    ];
    /// Its name.
    #[must_use]
    pub fn name(self) -> &'static str {
        Self::NAMES[self as usize]
    }
}

/// `x` moved towards `to` by at most `by`.
fn towards(x: f64, to: f64, by: f64) -> f64 {
    x + (to - x).clamp(-by, by)
}

/// `v` made no longer than `most`.
fn at_most(v: Vec3, most: f64) -> Vec3 {
    v * (most / v.length().max(most))
}

/// What the computer asks for.
#[derive(Clone, Copy, Debug)]
struct Wish {
    /// How much its nose leans, north and east, rad.
    lean: Vec3,
    /// The throttle, 0 to 1; 0 is off.
    throttle: f64,
}

/// The rocket and its computer.
#[derive(Clone, Debug)]
pub struct Kestrel {
    /// Time, s.
    pub t: f64,
    /// Where its middle of mass is, m.
    pub at: Vec3,
    /// Its speed, m/s.
    pub v: Vec3,
    /// Its attitude; the nose is up when it stands.
    pub q: Attitude,
    /// How fast it turns, body axes, rad/s.
    w: Vec3,
    /// Propellant left, kg.
    pub fuel: f64,
    /// The engine's throttle, 0 to 1.
    throttle: f64,
    /// How far the nozzle swings to the right and to the belly, degrees.
    nozzle: [f64; 2],
    /// The fins on the right, belly, left and back, degrees.
    fins: [f64; 4],
    /// The legs, per cent out.
    legs: f64,
    /// Where in the flight it is.
    pub phase: Phase,
    /// When that began, s.
    since: f64,
    /// Mach number, moving air's pressure (Pa), load along the body (g).
    pub air: [f64; 3],
    /// Thrust now, N.
    pub thrust: f64,
    /// The wind's gusts, m/s.
    gust: Vec3,
    /// What the gusts are made of.
    noise: Noise,
    /// At the first touch: sink, m/s, distance from the pad's middle, m, and lean, degrees.
    pub touchdown: Option<[f64; 3]>,
    /// Whether a foot carries weight.
    grounded: bool,
    /// The push aside that its lean does not explain, m/s2: the wind, as the computer feels it.
    drift: Vec3,
    /// What is still missing after a while to hold its lean, body axes, rad s.
    lack: Vec3,
}

impl Kestrel {
    /// Kestrel on its pad; `seed` chooses the wind.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            t: 0.0,
            at: v3(0.0, 0.0, -STANDS),
            v: Vec3::default(),
            q: Attitude::facing(v3(0.0, 0.0, -1.0), v3(0.0, 1.0, 0.0)),
            w: Vec3::default(),
            fuel: MASS[1],
            throttle: 0.0,
            nozzle: [0.0; 2],
            fins: [0.0; 4],
            legs: 100.0,
            phase: Phase::Ready,
            since: 0.0,
            air: [0.0; 3],
            thrust: 0.0,
            gust: Vec3::default(),
            noise: Noise::new(seed),
            touchdown: None,
            grounded: true,
            drift: Vec3::default(),
            lack: Vec3::default(),
        }
    }

    /// Height of its feet above the pad, m.
    #[must_use]
    pub fn height(&self) -> f64 {
        -self.at.z - STANDS
    }

    /// Its mass, kg.
    #[must_use]
    pub fn mass(&self) -> f64 {
        MASS[0] + self.fuel
    }

    /// How far it leans from upright, degrees.
    #[must_use]
    pub fn lean(&self) -> f64 {
        (-self.q.x.z).clamp(-1.0, 1.0).acos().to_degrees()
    }

    /// How far it is from the middle of the pad it lands on, m.
    #[must_use]
    pub fn away(&self) -> f64 {
        (self.at.x - LANDING.x).hypot(self.at.y - LANDING.y)
    }

    /// Gravity where it is, m/s2.
    fn gravity(&self) -> f64 {
        EARTH[0] * (EARTH[1] / (EARTH[1] + self.height())).powi(2)
    }

    /// The thrust of the engine at full throttle here, N.
    fn full(&self) -> f64 {
        THRUST[0] - THRUST[1] * sky(self.height()).pressure
    }

    /// Goes on to `phase`.
    fn begin(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = self.t;
    }

    /// The push aside, m/s2, that brings it over the landing pad in `left` seconds,
    /// at rest if `stop`, less what the wind already pushes.
    fn aim(&self, left: f64, stop: bool) -> Vec3 {
        let way = v3(LANDING.x - self.at.x, LANDING.y - self.at.y, 0.0);
        let push = if stop {
            // The nearer the ground, the slower it may move aside.
            let speed = at_most(way * (1.6 / left), 0.25 + 0.07 * self.height());
            (speed - self.v) * 0.7
        } else {
            (way - self.v * left) * (3.0 / (left * left))
        };
        v3(push.x - self.drift.x, push.y - self.drift.y, 0.0)
    }

    /// The lean at which the air meets it straight on, if there were no wind, rad.
    fn along_the_air(&self) -> Vec3 {
        let down = self.v.z.abs().max(20.0).copysign(self.v.z);
        v3(self.v.x / -down, self.v.y / -down, 0.0)
    }

    /// The push aside, N, for each radian of lean: the engine's, and the air's on
    /// the side it shows, which is the other way when it falls.
    fn holds(&self) -> [f64; 2] {
        // The air's drag along the body and the fins that hold the lean take a part.
        let side = self.air[1] * BODY[1] * (SIDE - 1.5);
        [self.thrust, -self.v.z.signum() * side]
    }

    /// The lean, `most` at the most, that pushes it aside by `push`, m/s2.
    fn lean_for(&self, push: Vec3, most: f64) -> Vec3 {
        let [engine, air] = self.holds();
        let hold = engine + air;
        // Between the two there is a speed at which they cancel: no lean helps there.
        let least = 0.7 * self.mass() * self.gravity();
        let share = (hold.abs() / least).min(1.0);
        let hold = hold.abs().max(least).copysign(hold);
        let straight = self.along_the_air();
        at_most(
            (push * self.mass() + straight * air) * (1.0 / hold),
            most * share,
        )
    }

    /// How fast it should come down at `height` on the engine, m/s, and how much
    /// slower for each metre, 1/s.
    fn slope(height: f64) -> [f64; 2] {
        const SOFT: f64 = 0.8;
        const EASE: f64 = 0.4;
        const BRAKE: f64 = 10.0;
        let fast = BRAKE / EASE;
        let low = (fast - SOFT) / EASE;
        if height < low {
            [SOFT + EASE * height.max(0.0), EASE]
        } else {
            let speed = (fast * fast + 2.0 * BRAKE * (height - low)).sqrt();
            [speed, BRAKE / speed]
        }
    }

    /// How high it would stop if the engine burned from now on at `throttle`, m:
    /// the computer flies the rest of the way down in its head.
    fn stops_at(&self, throttle: f64) -> f64 {
        const LOOK: f64 = 0.1;
        let (mut height, mut down, mut fuel) = (self.height(), self.v.z, self.fuel);
        // The engine takes a moment to come up.
        height -= down * 0.4;
        while down > 0.0 && height > -2_000.0 {
            let air = sky(height);
            let drag = 0.5 * air.density * down * down * BODY[1] * 0.9;
            let push = throttle * (THRUST[0] - THRUST[1] * air.pressure);
            down += (EARTH[0] - (drag + push) / (MASS[0] + fuel)) * LOOK;
            height -= down * LOOK;
            fuel = (fuel - ENGINE[0] * throttle * LOOK).max(0.0);
        }
        height
    }

    /// Decides what to do next, and asks for it.
    fn decide(&mut self) -> Wish {
        let (height, down, mass) = (self.height(), self.v.z, self.mass());
        let gravity = self.gravity();
        let upright = |throttle| Wish {
            lean: Vec3::default(),
            throttle,
        };
        match self.phase {
            Phase::Ready => {
                if self.t > 8.0 {
                    self.begin(Phase::Ignition);
                }
                upright(0.0)
            }
            Phase::Ignition => {
                if self.t > self.since + 2.0 {
                    self.begin(Phase::Ascent);
                }
                upright(1.0)
            }
            Phase::Ascent => {
                let top = down * down / (2.0 * gravity);
                if height + top > APOGEE || self.fuel < 700.0 {
                    self.begin(Phase::Coast);
                }
                // From 100 m on it gains the little speed aside that the way needs.
                let need = v3(LANDING.x - self.at.x, LANDING.y - self.at.y, 0.0) * (1.0 / 280.0);
                let push = (need - v3(self.v.x, self.v.y, 0.0)) * 0.2;
                let share = ((height - 100.0) / 200.0).clamp(0.0, 1.0);
                Wish {
                    lean: at_most(push * (mass / self.thrust.max(1e4) * share), 0.07),
                    // The load stays below 4 g.
                    throttle: (4.0 * EARTH[0] * mass / self.full()).min(1.0),
                }
            }
            Phase::Coast => {
                if down > 0.0 {
                    self.begin(Phase::Fall);
                }
                upright(0.0)
            }
            Phase::Fall => {
                if height < 12_000.0 && self.stops_at(0.66) < 30.0 {
                    self.begin(Phase::LandingBurn);
                }
                let lean = if self.air[1] > 1_500.0 {
                    // The last part is slower than now.
                    let left = height / (down * 0.7).max(60.0) + 4.0;
                    self.lean_for(self.aim(left, false), 0.16)
                } else {
                    Vec3::default()
                };
                Wish {
                    lean,
                    throttle: 0.0,
                }
            }
            Phase::LandingBurn => {
                if self.grounded {
                    self.begin(Phase::Landed);
                    return upright(0.0);
                }
                let [speed, ease] = Self::slope(height);
                let brake = ease * down + (down - speed) * 1.5;
                let drag = self.air[1] * BODY[1] * 0.9 / mass;
                let throttle = (gravity + brake - drag) * mass / self.full();
                // Over the pad well before it is down.
                let left = (1.4 * height / (down + 1.0).max(1.0)).max(1.8);
                let most = (0.01 + height * 0.01).min(0.1);
                Wish {
                    lean: self.lean_for(self.aim(left, true), most),
                    throttle: throttle.clamp(ENGINE[1], 1.0),
                }
            }
            Phase::Landed => upright(0.0),
        }
    }

    /// Its inertia along and across, kg m2.
    fn inertia(&self) -> Vec3 {
        let mass = self.mass();
        v3(mass * 0.42, mass * 17.0, mass * 17.0)
    }

    /// Moves the throttle, the legs, the nozzle and the fins. Returns the torque
    /// of the thrusters.
    fn steer(&mut self, wish: Wish) -> Vec3 {
        let rate = if wish.throttle > self.throttle {
            1.2
        } else {
            3.0
        };
        self.throttle = towards(self.throttle, wish.throttle, rate * STEP);
        let out = matches!(self.phase, Phase::Ready | Phase::Ignition | Phase::Landed)
            || (self.phase == Phase::Ascent && self.height() < 60.0)
            || (self.phase == Phase::LandingBurn && self.height() < 420.0);
        self.legs = towards(self.legs, if out { 100.0 } else { 0.0 }, 30.0 * STEP);
        if self.grounded {
            self.nozzle = [0.0; 2];
            self.fins = self.fins.map(|fin| towards(fin, 0.0, 20.0 * STEP));
            return Vec3::default();
        }

        let nose = v3(wish.lean.x, wish.lean.y, -1.0).unit();
        // The turn that brings the nose there, and the right side to the east.
        let off = self.q.into_body(self.q.x.cross(nose));
        let roll = self.q.z.dot(v3(0.0, 1.0, 0.0));
        let goal = v3(roll, off.y, off.z) * 1.1;
        let own = self.inertia();
        // The stiffer the air holds it, the more a lean lacks, and the faster it may be made up.
        let stiff = self.air[1] * BODY[1] * SIDE / own.y;
        self.lack = if stiff > 0.5 {
            at_most(self.lack + v3(0.0, off.y, off.z) * STEP, 0.06)
        } else {
            self.lack * (1.0 - STEP)
        };
        let need = (at_most(goal, 0.25) - self.w) * 2.6 + self.lack * (0.7 + 0.6 * stiff).min(8.0);
        // The air turns it back into the wind, so a lean has to be held.
        let straight = self.along_the_air() + v3(0.0, 0.0, -1.0);
        let side = self.air[1] * BODY[1] * SIDE;
        let trim =
            self.q.into_body(straight.cross(nose)) * (side * CENTRE[usize::from(self.v.z > 0.0)]);
        let need = v3(need.x * own.x, need.y * own.y, need.z * own.z) + trim;

        // The nozzle, 7 degrees each way.
        let arm = self.thrust * ARMS[0];
        let swing = |need: f64| {
            if arm > 1e4 {
                (need / arm).clamp(-0.122, 0.122).to_degrees()
            } else {
                0.0
            }
        };
        let goal = [swing(-need.z), swing(need.y)];
        for (now, goal) in self.nozzle.iter_mut().zip(goal) {
            *now = towards(*now, goal, 25.0 * STEP);
        }
        // The fins do the same work as the air allows, on the way down.
        let grip = if self.v.z > 0.0 { self.fin_grip() } else { 0.0 };
        let fin = |need: f64| {
            if grip > 20.0 {
                (need / (2.0 * grip * ARMS[1])).clamp(-14.0, 14.0)
            } else {
                0.0
            }
        };
        let twist = if grip > 20.0 {
            (need.x / (4.0 * grip * 1.2)).clamp(-5.0, 5.0)
        } else {
            0.0
        };
        let share = if arm > 1e4 { 0.3 } else { 1.0 };
        let (pitch, yaw) = (fin(need.y * share), fin(need.z * share));
        let goal = [twist - pitch, twist - yaw, twist + pitch, twist + yaw];
        for (now, goal) in self.fins.iter_mut().zip(goal) {
            *now = towards(*now, goal, 60.0 * STEP);
        }
        v3(
            need.x.clamp(-600.0, 600.0),
            need.y.clamp(-4_000.0, 4_000.0),
            need.z.clamp(-4_000.0, 4_000.0),
        )
    }

    /// The side force of one fin for each degree, N.
    fn fin_grip(&self) -> f64 {
        self.air[1] * 0.5 * 0.04
    }

    /// The force of the ground on the feet, and how it turns the rocket.
    fn ground(&mut self) -> [Vec3; 2] {
        let mut sum = [Vec3::default(); 2];
        self.grounded = false;
        for (y, z) in [(REACH, 0.0), (0.0, REACH), (-REACH, 0.0), (0.0, -REACH)] {
            let foot = v3(-STANDS, y, z);
            let deep = self.at.z + self.q.out(foot).z;
            if deep <= 0.0 {
                continue;
            }
            self.grounded = true;
            let v = self.v + self.q.out(self.w.cross(foot));
            let weight = (LEG[0] * deep + LEG[1] * v.z).max(0.0);
            let slide = at_most(v3(v.x, v.y, 0.0) * -4.0, 0.7);
            let push = self.q.into_body((slide + v3(0.0, 0.0, -1.0)) * weight);
            sum[0] += push;
            sum[1] += foot.cross(push);
        }
        sum
    }

    /// The force of the air, and how it turns the rocket.
    fn wind(&mut self) -> [Vec3; 2] {
        let air = sky(self.height());
        self.gust =
            self.gust * (1.0 - STEP / 3.0) + self.noise.vector(1.2 * (2.0 * STEP / 3.0_f64).sqrt());
        let height = self.height();
        // A west wind that is strongest at 11 km, and none in space.
        let steady = 3.0 + 17.0 * (-((height - 11_000.0) / 5_000.0).powi(2)).exp();
        let share = (height / 30.0).clamp(0.0, 1.0) * (1.0 - height / 40_000.0).clamp(0.0, 1.0);
        let wind = (v3(-2.0, steady, 0.0) + self.gust) * share;
        let v = self.q.into_body(self.v - wind);
        let speed = v.length().max(0.1);
        let pressure = 0.5 * air.density * speed * speed;
        let mach = speed / air.sound;
        self.air[0] = mach;
        self.air[1] = pressure;

        let ahead = v.x > 0.0;
        let bump = (-((mach - 1.1) / 0.35).powi(2)).exp();
        let blunt = if ahead {
            0.30 + 0.30 * bump
        } else {
            0.85 + 0.35 * bump
        };
        let blunt = blunt + 0.4 * self.legs * 0.01;
        let load = pressure * BODY[1];
        let push = v3(
            -blunt * v.x / speed,
            -SIDE * v.y / speed,
            -SIDE * v.z / speed,
        ) * load;
        // The push acts behind the middle of mass, seen from where the air comes.
        let centre = CENTRE[usize::from(!ahead)] * if ahead { -1.0 } else { 1.0 };
        let centre = v3(centre, 0.0, 0.0);
        let damp = v3(0.02, 1.0, 1.0) * (load * BODY[0] * BODY[0] / speed * 0.6);
        let mut twist =
            centre.cross(push) - v3(damp.x * self.w.x, damp.y * self.w.y, damp.z * self.w.z);

        let grip = self.fin_grip();
        let [right, belly, left, back] = self.fins;
        // Each turns about its own line outwards; the right and left ones push along z.
        let side = v3(0.0, back - belly, right - left) * grip;
        twist += v3(ARMS[1], 0.0, 0.0).cross(side);
        twist += v3((right + belly + left + back) * grip * 1.2, 0.0, 0.0);
        [push + side, twist]
    }

    /// Flies one step.
    pub fn step(&mut self) {
        let [mut force, mut torque] = self.wind();
        let wish = self.decide();
        torque += self.steer(wish);
        if self.fuel <= 0.0 {
            self.throttle = 0.0;
        }
        self.thrust = self.full() * self.throttle;
        self.fuel = (self.fuel - ENGINE[0] * self.throttle * STEP).max(0.0);
        let [y, z] = self.nozzle.map(f64::to_radians);
        let push = v3(1.0, y, z) * self.thrust;
        force += push;
        torque += v3(-ARMS[0], 0.0, 0.0).cross(push);
        let mass = self.mass();
        let [hold, twist] = self.ground();
        force += hold;
        torque += twist;
        self.air[2] = force.x / (mass * EARTH[0]);

        let clamped = matches!(self.phase, Phase::Ready | Phase::Ignition);
        self.t += STEP;
        if clamped {
            // The clamps of the pad.
            self.v = Vec3::default();
            self.w = Vec3::default();
            return;
        }
        let felt = self.q.out(force * (1.0 / mass));
        let [engine, side] = self.holds();
        let own = (self.q.x * (engine + side) - self.along_the_air() * side) * (1.0 / mass);
        let rest = v3(felt.x - own.x, felt.y - own.y, 0.0);
        self.drift = self.drift + (rest - self.drift) * (STEP / 0.5);
        self.v += (felt + v3(0.0, 0.0, self.gravity())) * STEP;
        self.at += self.v * STEP;
        let own = self.inertia();
        let spin = v3(own.x * self.w.x, own.y * self.w.y, own.z * self.w.z);
        let left_over = torque - self.w.cross(spin);
        self.w += v3(
            left_over.x / own.x,
            left_over.y / own.y,
            left_over.z / own.z,
        ) * STEP;
        self.q = self.q.turned(self.w * STEP);
        if self.grounded && self.touchdown.is_none() && self.phase == Phase::LandingBurn {
            self.touchdown = Some([self.v.z, self.away(), self.lean()]);
        }
    }

    /// Latitude and longitude, degrees.
    #[must_use]
    pub fn place(&self) -> [f64; 2] {
        let latitude = HOME[0] + self.at.x / DEGREE;
        [
            latitude,
            HOME[1] + self.at.y / (DEGREE * latitude.to_radians().cos()),
        ]
    }

    /// The message sent 50 times a second: attitude and what moves.
    #[must_use]
    pub fn fast(&self, t_ms: u32) -> Vec<u8> {
        let mut w = Writer::new(0x60, t_ms);
        w.bits(self.phase as u16);
        for part in self.q.quaternion() {
            w.share(part);
        }
        for angle in self.nozzle.into_iter().chain(self.fins) {
            w.angle(angle);
        }
        w.angle(self.legs);
        w.angle(self.throttle * 100.0);
        w.finish()
    }

    /// The message sent 10 times a second: place, speed, air and engine.
    #[must_use]
    pub fn slow(&self, t_ms: u32) -> Vec<u8> {
        let mut w = Writer::new(0x61, t_ms);
        for degrees in self.place() {
            w.i32(degrees * 1e7);
        }
        for value in [
            self.height(),
            self.v.length(),
            -self.v.z,
            self.air[0],
            self.air[1] * 0.001,
            self.air[2],
            self.thrust * 0.001,
            // The pressure in the engine follows the throttle.
            self.throttle * 62.0,
            self.fuel,
            self.lean(),
            self.away(),
        ] {
            w.f32(value);
        }
        w.finish()
    }
}

impl Flight for Kestrel {
    fn new(seed: u64) -> Self {
        Self::new(seed)
    }
    fn step(&mut self) {
        self.step();
    }
    fn messages(&self, t_ms: u32) -> Vec<u8> {
        let mut bytes = self.fast(t_ms);
        if t_ms.is_multiple_of(100) {
            bytes.extend(self.slow(t_ms));
        }
        bytes
    }
    fn phase(&self) -> &'static str {
        self.phase.name()
    }
    fn is_over(&self) -> bool {
        self.phase == Phase::Landed
    }
    fn state(&self) -> String {
        format!(
            "{:6.0} m  {:4.0} m/s  Mach {:.2}  fuel {:4.0} kg",
            self.height(),
            self.v.length(),
            self.air[0],
            self.fuel
        )
    }
    fn landing(&self) -> Option<String> {
        self.touchdown.map(|[sink, away, lean]| {
            format!("touched down {away:.1} m from the middle of its pad, sinking {sink:.2} m/s, leaning {lean:.1} degrees")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_flies_to_the_edge_of_space_and_lands_on_its_pad_in_any_wind() {
        for seed in 1..=8 {
            let mut kestrel = Kestrel::new(seed);
            let (mut top, mut load, mut phases) = (0.0_f64, 0.0_f64, vec![kestrel.phase]);
            while kestrel.t < 900.0 && kestrel.t < kestrel.since + 200.0 {
                kestrel.step();
                top = top.max(kestrel.height());
                if kestrel.touchdown.is_none() {
                    load = load.max(kestrel.air[2]);
                }
                if phases.last() != Some(&kestrel.phase) {
                    phases.push(kestrel.phase);
                }
                if kestrel.phase == Phase::Landed && kestrel.t > kestrel.since + 8.0 {
                    break;
                }
            }
            assert_eq!(phases.len(), Phase::NAMES.len(), "{phases:?}");
            assert!(phases.is_sorted(), "{phases:?}");
            assert!((76_000.0..82_000.0).contains(&top), "{top} m");
            assert!(load < 6.5, "{load} g");
            let [sink, away, lean] = kestrel.touchdown.unwrap();
            assert!(sink < 2.0, "sank {sink} m/s");
            assert!(away < 8.0, "{away} m from the middle");
            assert!(lean < 3.0, "leaned {lean} degrees");
            assert!(
                kestrel.lean() < 1.0 && kestrel.v.length() < 0.05,
                "it stands"
            );
            assert!(kestrel.fuel > 100.0, "{} kg left", kestrel.fuel);
        }
    }

    #[test]
    fn its_messages_are_as_long_as_the_device_file_says() {
        let kestrel = Kestrel::new(1);
        assert_eq!(kestrel.fast(0).len(), 7 + 2 + 12 * 2 + 2);
        assert_eq!(kestrel.slow(0).len(), 7 + 2 * 4 + 11 * 4 + 2);
    }
}
