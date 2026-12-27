//! # Petrel
//!
//! An uncrewed high-speed research aircraft and the autopilot that flies it from
//! a runway through its waypoints and back.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/petrel.rs` | Flight simulator | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Petrel`] | struct | the aircraft, its autopilot and the air around it |
//! | [`Petrel::step`] | fn | flies one step of [`STEP`] seconds |
//! | [`Petrel::fast`], [`Petrel::slow`] | fn | what its computer sends 50 and 10 times a second |
//! | [`Phase`] | enum | where in the flight it is |
//!
//! ## Design
//!
//! Petrel is an original aircraft, so nothing about it was measured: its mass,
//! inertia, lift, drag and thrust are estimates from its size and from simple
//! theory of thin wings. It is a rigid body with six ways to move. The autopilot
//! only moves the surfaces, the throttle, the gear, the wingtips and the brakes;
//! the air and the ground do the rest.
//!
//! The ground is flat and level, x north, y east and z down from the middle of
//! the runway, which is right within a few metres for a flight this short.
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
/// Gravity, m/s2.
const G: f64 = 9.806_65;
/// Mass without fuel, kg.
const EMPTY: f64 = 6_800.0;
/// Fuel at the start, kg.
const FUEL: f64 = 5_200.0;
/// Inertia, kg m2.
const INERTIA: Vec3 = v3(11_000.0, 185_000.0, 192_000.0);
/// Wing area, mean chord and span: m2, m, m.
const WING: [f64; 3] = [65.0, 6.0, 11.0];
/// Thrust at sea level without and with the afterburner, N.
const THRUST: [f64; 2] = [78_000.0, 134_000.0];
/// Fuel for thrust without and with it, kg/N/s.
const THIRST: [f64; 2] = [2.3e-5, 4.6e-5];
/// The way the runway points, degrees from north.
const RUNWAY: f64 = 330.0;
/// Its middle, degrees.
const HOME: [f64; 2] = [28.615, -80.694];
/// Metres in a degree of latitude.
const DEGREE: f64 = 111_194.9;
/// The wheels: ahead, right and below the centre of mass with no load, m, the
/// spring, N/m, and the brake's share.
const WHEELS: [(f64, f64, f64, f64, f64); 3] = [
    (5.0, 0.0, 2.10, 110_000.0, 0.0),
    (-1.1, -1.75, 2.06, 330_000.0, 1.0),
    (-1.1, 1.75, 2.06, 330_000.0, 1.0),
];
/// Where it goes, along and right of the runway, km.
const ROUTE: [[f64; 2]; 7] = [
    [60.0, 0.0],
    [170.0, 20.0],
    [235.0, 95.0],
    [165.0, 165.0],
    [30.0, 130.0],
    [-42.0, 60.0],
    [-42.0, 0.0],
];
/// Height of the centre of mass when it stands, m.
const STANDS: f64 = 1.91;

/// Where in the flight it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Phase {
    /// Engine running on the runway.
    Ready,
    /// Rolling, up to the lift-off.
    TakeOff,
    /// Climbing.
    Climb,
    /// Gaining speed at height.
    Accelerate,
    /// The run through the waypoints.
    Run,
    /// Slowing down and coming down.
    Descend,
    /// On the way to the runway's line.
    Return,
    /// Down the slope, gear out.
    Approach,
    /// The nose comes up.
    Flare,
    /// Rolling and braking.
    Rollout,
    /// It stands.
    Stopped,
}

impl Phase {
    /// Every name, in order.
    pub const NAMES: [&'static str; 11] = [
        "ready",
        "take-off",
        "climb",
        "accelerate",
        "run",
        "descend",
        "return",
        "approach",
        "flare",
        "rollout",
        "stopped",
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

/// An angle in radians brought between half turns.
fn turn(angle: f64) -> f64 {
    (angle + std::f64::consts::PI).rem_euclid(std::f64::consts::TAU) - std::f64::consts::PI
}

/// What the autopilot asks for.
#[derive(Clone, Copy, Debug, Default)]
struct Wish {
    /// Climb angle, rad.
    climb: f64,
    /// Bank, rad.
    bank: f64,
    /// Speed through the air, m/s.
    speed: f64,
}

/// The aircraft and its autopilot.
#[derive(Clone, Debug)]
pub struct Petrel {
    /// Time, s.
    pub t: f64,
    /// Where it is, m.
    pub at: Vec3,
    /// Its speed, m/s.
    pub v: Vec3,
    /// Its attitude.
    pub q: Attitude,
    /// How fast it turns, body axes, rad/s.
    w: Vec3,
    /// Fuel left, kg.
    pub fuel: f64,
    /// Throttle in per cent, and the afterburner's.
    engine: [f64; 2],
    /// Left and right elevon, rudder and foreplanes, degrees.
    surface: [f64; 4],
    /// Gear and its doors, per cent; the wingtips, degrees down; the brakes, 0 to 1.
    moving: [f64; 4],
    /// Where in the flight it is.
    pub phase: Phase,
    /// When that began, s.
    since: f64,
    /// The waypoint it flies to.
    pub waypoint: usize,
    /// Mach number, angle of attack and of sideslip (degrees), moving air's pressure (Pa), load (g).
    pub air: [f64; 5],
    /// Thrust now, N.
    pub thrust: f64,
    /// The wind's gusts, m/s.
    gust: Vec3,
    /// What the gusts are made of.
    noise: Noise,
    /// The throttle's memory of what was needed.
    trim: f64,
    /// Sink at the touchdown, m/s, and where: along and aside, m.
    pub touchdown: Option<[f64; 3]>,
    /// Whether a wheel carries weight.
    grounded: bool,
}

/// Along the runway and right of it, as north and east.
fn from_runway(along: f64, aside: f64) -> Vec3 {
    let (s, c) = RUNWAY.to_radians().sin_cos();
    v3(along * c - aside * s, along * s + aside * c, 0.0)
}

/// North and east as along the runway and right of it.
fn on_runway(at: Vec3) -> [f64; 2] {
    let (s, c) = RUNWAY.to_radians().sin_cos();
    [at.x * c + at.y * s, at.y * c - at.x * s]
}

impl Petrel {
    /// Petrel at the start of the runway; `seed` chooses the gusts.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let (s, c) = RUNWAY.to_radians().sin_cos();
        let start = from_runway(-2_100.0, 0.0);
        Self {
            t: 0.0,
            at: v3(start.x, start.y, -STANDS),
            v: Vec3::default(),
            q: Attitude::facing(v3(c, s, 0.0), v3(-s, c, 0.0)),
            w: Vec3::default(),
            fuel: FUEL,
            engine: [5.0, 0.0],
            surface: [0.0; 4],
            moving: [100.0, 100.0, 0.0, 1.0],
            phase: Phase::Ready,
            since: 0.0,
            waypoint: 0,
            air: [0.0; 5],
            thrust: 0.0,
            gust: Vec3::default(),
            noise: Noise::new(seed),
            trim: 0.5,
            touchdown: None,
            grounded: true,
        }
    }

    /// Height of the centre of mass above the runway, m.
    #[must_use]
    pub fn height(&self) -> f64 {
        -self.at.z
    }

    /// Goes on to `phase`.
    fn begin(&mut self, phase: Phase) {
        self.phase = phase;
        self.since = self.t;
    }

    /// The bank that brings the way over ground onto the line from `a` to `b`.
    fn follow(&self, a: Vec3, b: Vec3, most: f64) -> f64 {
        let line = v3(b.x - a.x, b.y - a.y, 0.0).unit();
        let off = (self.at.y - a.y) * line.x - (self.at.x - a.x) * line.y;
        let speed = self.v.x.hypot(self.v.y).max(30.0);
        // Far from the line it comes in at 45 degrees; the distance it starts to turn grows with the turn's radius.
        let reach = (speed * speed / (G * most.tan()) * 1.1).max(speed * 9.0);
        let want = line.y.atan2(line.x) - (off / reach).clamp(-0.785, 0.785);
        let error = turn(want - self.v.y.atan2(self.v.x));
        (speed * error * (1.6 * G * most.tan() / speed).min(0.25) / G)
            .atan()
            .clamp(-most, most)
    }

    /// Steers through the waypoints and goes to the next in time for the turn.
    fn navigate(&mut self, most: f64) -> f64 {
        let place = |k: usize| from_runway(ROUTE[k][0] * 1_000.0, ROUTE[k][1] * 1_000.0);
        let b = place(self.waypoint);
        let a = if self.waypoint == 0 {
            from_runway(0.0, 0.0)
        } else {
            place(self.waypoint - 1)
        };
        let left = v3(b.x - self.at.x, b.y - self.at.y, 0.0);
        let line = v3(b.x - a.x, b.y - a.y, 0.0).unit();
        let next = if self.waypoint + 1 < ROUTE.len() {
            place(self.waypoint + 1)
        } else {
            from_runway(0.0, 0.0)
        };
        let on = v3(next.x - b.x, next.y - b.y, 0.0).unit();
        let speed = self.v.x.hypot(self.v.y);
        let corner = line.dot(on).clamp(-1.0, 1.0).acos();
        let early = speed * speed / (G * most.tan()) * (corner / 2.0).tan() + speed * 2.0;
        if left.dot(line) < early {
            self.waypoint += 1;
        }
        self.follow(a, b, most)
    }

    /// The climb angle that comes to `height` and stays there.
    fn level(&self, height: f64, most: f64) -> f64 {
        let speed = self.v.length().max(30.0);
        ((height - self.height()) * 0.12 / speed).clamp(-most, most)
    }

    /// Decides what to do next, and asks for it.
    #[allow(clippy::too_many_lines)] // one arm for each part of the flight
    fn decide(&mut self) -> Wish {
        let [mach, ..] = self.air;
        let (height, speed) = (self.height(), self.v.length());
        let sound = sky(height).sound;
        let [along, aside] = on_runway(self.at);
        let [far, near] = [from_runway(-60_000.0, 0.0), from_runway(0.0, 0.0)];
        match self.phase {
            Phase::Ready => {
                if self.t > 10.0 {
                    self.begin(Phase::TakeOff);
                }
                Wish::default()
            }
            Phase::TakeOff => {
                if height > 25.0 {
                    self.begin(Phase::Climb);
                }
                let climb = if speed > 62.0 { 0.16 } else { 0.0 };
                Wish {
                    climb,
                    bank: 0.0,
                    speed: 400.0,
                }
            }
            Phase::Climb => {
                if height > 11_500.0 {
                    self.begin(Phase::Accelerate);
                }
                // The climb angle holds the speed: 210 m/s low down, Mach 0.92 above.
                let hold = (150.0 + height * 0.05).min(0.92 * sound);
                let climb = (0.12 + (speed - hold) * 0.012).clamp(0.03, 0.55);
                let bank = if height > 400.0 {
                    self.navigate(0.6)
                } else {
                    0.0
                };
                Wish {
                    climb,
                    bank,
                    speed: 400.0,
                }
            }
            Phase::Accelerate => {
                if mach > 2.6 {
                    self.begin(Phase::Run);
                }
                // Up along a line of nearly the same pressure of the moving air.
                let goal = (11_500.0 + (mach - 1.0).max(0.0) * 5_300.0).min(20_000.0);
                Wish {
                    climb: self.level(goal, 0.14),
                    bank: self.navigate(0.7),
                    speed: 2.8 * sound,
                }
            }
            Phase::Run => {
                if self.waypoint >= 4 {
                    self.begin(Phase::Descend);
                }
                Wish {
                    climb: self.level(20_000.0, 0.1),
                    bank: self.navigate(1.0),
                    speed: 2.8 * sound,
                }
            }
            Phase::Descend => {
                if self.waypoint >= ROUTE.len() {
                    self.begin(Phase::Return);
                }
                let hold = if height > 9_000.0 {
                    0.85 * sound
                } else {
                    190.0
                };
                let goal = match self.waypoint {
                    _ if mach > 1.6 => 16_000.0,
                    0..=4 => 10_000.0,
                    _ => 3_000.0,
                };
                let bank = if self.waypoint < ROUTE.len() {
                    self.navigate(0.75)
                } else {
                    0.0
                };
                Wish {
                    climb: self.level(goal, 0.13),
                    bank,
                    speed: hold,
                }
            }
            Phase::Return => {
                if aside.abs() < 150.0 && (-26_000.0..-10_000.0).contains(&along) {
                    self.begin(Phase::Approach);
                }
                let hold = if along > -34_000.0 && aside.abs() < 8_000.0 {
                    140.0
                } else {
                    175.0
                };
                Wish {
                    climb: self.level(1_100.0, 0.09),
                    bank: self.follow(far, near, 0.6),
                    speed: hold,
                }
            }
            Phase::Approach => {
                // The slope meets the ground 1,750 m before the runway's middle.
                let slope = 3_f64.to_radians();
                let want = (-1_750.0 - along) * slope.tan();
                if height < 20.0 {
                    self.begin(Phase::Flare);
                }
                let off = (want.min(1_100.0) - height) * 0.10 / speed;
                let climb = if want > 1_100.0 { off } else { off - slope };
                Wish {
                    climb: climb.clamp(-0.10, 0.06),
                    bank: self.follow(far, near, 0.4),
                    speed: 90.0,
                }
            }
            Phase::Flare => {
                if self.grounded {
                    self.begin(Phase::Rollout);
                }
                let sink = (0.3 + (height - STANDS - 0.8).max(0.0) * 0.21).min(4.5);
                Wish {
                    climb: -sink / speed,
                    bank: self.follow(far, near, 0.1),
                    speed: 0.0,
                }
            }
            Phase::Rollout => {
                if speed < 0.4 {
                    self.begin(Phase::Stopped);
                }
                Wish::default()
            }
            Phase::Stopped => Wish::default(),
        }
    }

    /// Moves the throttle, the gear, the wingtips and the brakes.
    fn manage(&mut self, wish: Wish) {
        use Phase::{
            Accelerate, Approach, Climb, Flare, Ready, Return, Rollout, Run, Stopped, TakeOff,
        };
        let speed = self.v.length();
        let error = wish.speed - speed;
        let (dry, burner) = match self.phase {
            Ready if self.t < 6.0 => (5.0, 0.0),
            Ready => (100.0, 0.0),
            Climb => (100.0, 25.0),
            TakeOff => (100.0, 40.0),
            Accelerate => (100.0, 100.0),
            Rollout | Stopped | Flare => (0.0, 0.0),
            _ => {
                self.trim = (self.trim + error * 0.0008 * STEP * 10.0).clamp(0.0, 1.7);
                let want = (self.trim + error * 0.03).clamp(0.0, 1.7);
                (want.min(1.0) * 100.0, (want - 1.0).max(0.0) / 0.7 * 100.0)
            }
        };
        self.engine[0] = towards(self.engine[0], dry.max(5.0), 22.0 * STEP);
        self.engine[1] = towards(
            self.engine[1],
            if self.engine[0] > 95.0 { burner } else { 0.0 },
            45.0 * STEP,
        );

        let near = self.phase == Return && on_runway(self.at)[0] > -31_000.0 && speed < 160.0;
        let out = matches!(
            self.phase,
            Ready | TakeOff | Approach | Flare | Rollout | Stopped
        ) || near;
        // The doors open first and close last.
        let doors = if out || self.moving[0] > 0.5 {
            100.0
        } else {
            0.0
        };
        self.moving[1] = towards(self.moving[1], doors, 60.0 * STEP);
        if self.moving[1] > 95.0 {
            self.moving[0] = towards(self.moving[0], if out { 100.0 } else { 0.0 }, 18.0 * STEP);
        }
        let fast = matches!(self.phase, Accelerate | Run) || self.phase == Phase::Descend;
        let tips = if fast {
            ((self.air[0] - 1.2) * 75.0).clamp(0.0, 60.0)
        } else {
            0.0
        };
        self.moving[2] = towards(self.moving[2], tips, 4.0 * STEP);
        let brake = match self.phase {
            Ready | Stopped => 1.0,
            Rollout if self.t > self.since + 2.5 => 0.75,
            _ => 0.0,
        };
        self.moving[3] = towards(self.moving[3], brake, 1.5 * STEP);
    }

    /// Lift for each radian, drag without lift, and drag for lift squared.
    fn shape(&self) -> [f64; 3] {
        let mach = self.air[0];
        let lift = if mach < 1.0 {
            2.6 + 0.5 * mach.powi(4)
        } else {
            (4.0 / (mach * mach - 1.0).max(0.01).sqrt()).min(3.1)
        };
        let rise = 0.018 * (-((mach - 1.08) / if mach < 1.08 { 0.09 } else { 0.7 }).powi(2)).exp();
        let gear = 0.018 * self.moving[0] * 0.01;
        [
            lift,
            0.0145 + rise + gear,
            if mach < 1.0 {
                0.17
            } else {
                0.17_f64.max(0.9 / lift)
            },
        ]
    }

    /// Turns what is wished into the positions of the surfaces.
    fn steer(&mut self, wish: Wish, load: f64, mass: f64) {
        let speed = self.v.length().max(20.0);
        let [_, attack, slip, ..] = self.air.map(f64::to_radians);
        let q = &self.q;
        let bank = q.y.z.atan2(q.z.z);
        let climb = (-self.v.z / speed).clamp(-1.0, 1.0).asin();
        let mut rate = v3(0.0, 0.0, 0.0);
        if self.grounded {
            // On its wheels: hold the nose, then let it down.
            let up = -q.x.z.clamp(-1.0, 1.0).asin();
            let goal = if self.phase == Phase::TakeOff && wish.climb > 0.0 {
                0.19
            } else {
                0.0
            };
            rate.y = ((goal - up) * 1.2).clamp(-0.07, 0.10);
        } else {
            let pull = climb.cos() / bank.cos().max(0.3) + speed * 0.7 * (wish.climb - climb) / G;
            let pull = pull.clamp(-0.5, 4.0);
            let lift = self.shape()[0];
            let want = (pull * mass * G / (load * lift + self.thrust)).clamp(-0.06, 0.26);
            rate.x = (wish.bank - bank).clamp(-0.6, 0.6) * 1.5;
            rate.y = (want - attack) * 1.8 + G / speed * (pull - bank.cos() * climb.cos());
            rate.z = G / speed * bank.sin() * climb.cos() + slip * 0.8;
        }
        let [_, aside] = on_runway(self.at);
        if self.grounded {
            let heading = turn(q.x.y.atan2(q.x.x) - RUNWAY.to_radians());
            rate.z = (-heading * 1.0 - aside * 0.02).clamp(-0.1, 0.1);
        }
        let [_, chord, span] = WING;
        let need = (rate - self.w) * 3.0;
        let load = load.max(20_000.0);
        let pitch = INERTIA.y * need.y / (load * chord)
            + 0.16 * attack
            + 1.2 * self.w.y * chord / (2.0 * speed);
        let roll = INERTIA.x * need.x / (load * span)
            + 0.05 * slip
            + 0.25 * self.w.x * span / (2.0 * speed);
        let yaw = INERTIA.z * need.z / (load * span) - 0.09 * slip
            + 0.30 * self.w.z * span / (2.0 * speed);
        // Trailing edge down lifts the tail; the foreplanes help with a third.
        let elevator = (-pitch / 0.0075).clamp(-25.0, 25.0);
        let aileron = (roll / 0.0022).clamp(-20.0, 20.0);
        let goal = [
            (elevator + aileron).clamp(-30.0, 30.0),
            (elevator - aileron).clamp(-30.0, 30.0),
            (-yaw / 0.0016).clamp(-25.0, 25.0),
            (-elevator * 0.5).clamp(-12.0, 12.0),
        ];
        for (now, goal) in self.surface.iter_mut().zip(goal) {
            // An actuator follows in 0.03 s, and moves 80 degrees a second at most.
            *now = towards(*now, *now + (goal - *now) * (STEP / 0.03), 80.0 * STEP);
        }
    }

    /// The force of the ground on the wheels, and how it turns the aircraft.
    fn ground(&mut self) -> [Vec3; 2] {
        let mut sum = [Vec3::default(); 2];
        self.grounded = false;
        if self.moving[0] < 95.0 {
            return sum;
        }
        let up = v3(0.0, 0.0, -1.0);
        let ahead = v3(self.q.x.x, self.q.x.y, 0.0).unit();
        let aside = v3(-ahead.y, ahead.x, 0.0);
        for (x, y, z, spring, grip) in WHEELS {
            let foot = v3(x, y, z);
            let deep = self.at.z + self.q.out(foot).z;
            if deep <= 0.0 {
                continue;
            }
            self.grounded = true;
            let v = self.v + self.q.out(self.w.cross(foot));
            let weight = (spring * deep + spring * 0.13 * v.z).max(0.0);
            let along =
                -(v.dot(ahead) / 0.3).clamp(-1.0, 1.0) * (0.015 + 0.42 * self.moving[3] * grip);
            // The nose wheel turns with the rudder.
            let steer = if x > 0.0 {
                -self.surface[2].to_radians() * 0.35 * v.dot(ahead).max(0.0)
            } else {
                0.0
            };
            let across = -((v.dot(aside) - steer) / 2.0).clamp(-1.0, 1.0) * 0.6;
            let push = self
                .q
                .into_body((up + ahead * along + aside * across) * weight);
            sum[0] += push;
            sum[1] += foot.cross(push);
        }
        sum
    }

    /// Flies one step.
    pub fn step(&mut self) {
        let air = sky(self.height());
        self.gust =
            self.gust * (1.0 - STEP / 2.5) + self.noise.vector(0.9 * (2.0 * STEP / 2.5_f64).sqrt());
        let share = (self.height() / 30.0).clamp(0.0, 1.0);
        let wind = v3(-2.0, 3.0, 0.0) * share + self.gust * share;
        let v = self.q.into_body(self.v - wind);
        let speed = v.length().max(0.1);
        let pressure = 0.5 * air.density * speed * speed;
        let load = pressure * WING[0];
        let mass = EMPTY + self.fuel;
        self.air[0] = speed / air.sound;
        self.air[1] = if speed > 5.0 {
            v.z.atan2(v.x).to_degrees()
        } else {
            0.0
        };
        self.air[2] = if speed > 5.0 {
            (v.y / speed).clamp(-1.0, 1.0).asin().to_degrees()
        } else {
            0.0
        };
        self.air[3] = pressure;

        let wish = self.decide();
        self.manage(wish);
        self.steer(wish, load, mass);

        let thin = (air.density / 1.225).powf(0.7) * (1.0 + 0.55 * self.air[0]);
        let dry = THRUST[0] * thin * self.engine[0] * 0.01;
        let wet = (THRUST[1] - THRUST[0]) * thin * self.engine[1] * 0.01;
        self.thrust = if self.fuel > 0.0 { dry + wet } else { 0.0 };
        self.fuel = (self.fuel - (dry * THIRST[0] + wet * THIRST[1]) * STEP).max(0.0);

        let (attack, slip) = (self.air[1].to_radians(), self.air[2].to_radians());
        let [slope, clean, bend] = self.shape();
        let lift = (slope * attack).clamp(-0.9, 0.9);
        let drag = clean + bend * lift * lift + 0.0004 * self.surface[2].abs();
        let (s, c) = attack.sin_cos();
        let mut force = v3(lift * s - drag * c, -0.9 * slip, -lift * c - drag * s) * load
            + v3(self.thrust, 0.0, 0.0);
        let [_, chord, span] = WING;
        let [elevon_l, elevon_r, rudder, _] = self.surface;
        let rate = self.w * (0.5 / speed);
        let mut torque = v3(
            (0.0011 * (elevon_l - elevon_r) - 0.05 * slip - 0.25 * rate.x * span) * span,
            (-0.003_75 * (elevon_l + elevon_r) - 0.16 * attack - 1.2 * rate.y * chord) * chord,
            (-0.0016 * rudder + 0.09 * slip - 0.30 * rate.z * span) * span,
        ) * load;
        let [push, twist] = self.ground();
        force += push;
        torque += twist;
        self.air[4] = -force.z / (mass * G);

        self.v += (self.q.out(force * (1.0 / mass)) + v3(0.0, 0.0, G)) * STEP;
        self.at += self.v * STEP;
        let own = v3(
            INERTIA.x * self.w.x,
            INERTIA.y * self.w.y,
            INERTIA.z * self.w.z,
        );
        let left_over = torque - self.w.cross(own);
        self.w += v3(
            left_over.x / INERTIA.x,
            left_over.y / INERTIA.y,
            left_over.z / INERTIA.z,
        ) * STEP;
        self.q = self.q.turned(self.w * STEP);
        self.t += STEP;
        if self.grounded && self.touchdown.is_none() && self.phase >= Phase::Flare {
            let [along, aside] = on_runway(self.at);
            self.touchdown = Some([self.v.z, along, aside]);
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

    /// The message sent 50 times a second: attitude, surfaces and what moves.
    #[must_use]
    pub fn fast(&self, t_ms: u32) -> Vec<u8> {
        let mut w = Writer::new(0x50, t_ms);
        w.bits(self.phase as u16);
        for part in self.q.quaternion() {
            w.share(part);
        }
        for angle in self.surface {
            w.angle(angle);
        }
        for value in [self.moving[0], self.moving[1], self.moving[2]] {
            w.angle(value);
        }
        w.angle(self.engine[1] * 0.12 + 1.0);
        w.finish()
    }

    /// The message sent 10 times a second: place, air, engine and fuel.
    #[must_use]
    pub fn slow(&self, t_ms: u32) -> Vec<u8> {
        let mut w = Writer::new(0x51, t_ms);
        for degrees in self.place() {
            w.i32(degrees * 1e7);
        }
        // Heights are those of the wheels, so it stands at 0.
        for value in [
            self.height() - STANDS,
            self.v.length(),
            -self.v.z,
            self.air[0],
            self.air[1],
            self.air[2],
            self.air[3] * 0.001,
            self.air[4],
            self.engine[0],
            self.engine[1],
            self.thrust * 0.001,
            self.fuel,
            // The nose's temperature: what the air reaches when it is stopped.
            sky(self.height()).heat * (1.0 + 0.18 * self.air[0] * self.air[0]) - 273.15,
        ] {
            w.f32(value);
        }
        w.bits(u16::try_from(self.waypoint.min(ROUTE.len() - 1) + 1).unwrap_or(0));
        w.finish()
    }
}

impl Flight for Petrel {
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
        self.phase == Phase::Stopped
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
        self.touchdown.map(|[sink, along, aside]| {
            format!("touched down {along:.0} m along the runway from its middle, {aside:.1} m aside, sinking {sink:.2} m/s")
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Flies until Petrel stands, or for an hour.
    fn flown(seed: u64) -> (Petrel, [f64; 3], Vec<Phase>) {
        let mut petrel = Petrel::new(seed);
        let (mut most, mut phases) = ([0.0_f64; 3], vec![petrel.phase]);
        while petrel.phase != Phase::Stopped && petrel.t < 3_600.0 {
            petrel.step();
            most[0] = most[0].max(petrel.air[0]);
            most[1] = most[1].max(petrel.height());
            if petrel.height() > 5.0 {
                most[2] = most[2].max(petrel.air[4]);
            }
            if phases.last() != Some(&petrel.phase) {
                phases.push(petrel.phase);
            }
        }
        (petrel, most, phases)
    }

    #[test]
    fn it_flies_its_route_and_lands_on_the_runway_in_any_gusts() {
        for seed in 1..=3 {
            let (petrel, [mach, height, load], phases) = flown(seed);
            assert_eq!(phases.len(), Phase::NAMES.len(), "{phases:?}");
            assert!(phases.is_sorted(), "{phases:?}");
            assert!((2.7..3.0).contains(&mach), "Mach {mach}");
            assert!((19_900.0..20_200.0).contains(&height), "{height} m");
            assert!(load < 5.0, "{load} g");
            let [sink, along, aside] = petrel.touchdown.unwrap();
            assert!(sink < 1.5, "sank {sink} m/s");
            assert!((-2_200.0..0.0).contains(&along), "{along} m along");
            assert!(aside.abs() < 10.0, "{aside} m aside");
            assert!(petrel.q.z.z > 0.99, "it stands upright");
            assert!(petrel.fuel > 1_000.0);
        }
    }

    #[test]
    fn the_attitude_sent_is_that_of_the_aircraft() {
        let petrel = Petrel::new(1);
        let [w, x, y, z] = petrel.q.quaternion();
        assert!((w * w + x * x + y * y + z * z - 1.0).abs() < 1e-9);
        let nose = [
            1.0 - 2.0 * (y * y + z * z),
            2.0 * (x * y + w * z),
            2.0 * (x * z - w * y),
        ];
        let own = petrel.q.x;
        for (sent, own) in nose.into_iter().zip([own.x, own.y, own.z]) {
            assert!((sent - own).abs() < 1e-9, "{sent} {own}");
        }
    }

    #[test]
    fn its_messages_are_as_long_as_the_device_file_says() {
        let petrel = Petrel::new(1);
        assert_eq!(petrel.fast(0).len(), 7 + 2 + 12 * 2 + 2);
        assert_eq!(petrel.slow(0).len(), 7 + 2 * 4 + 13 * 4 + 2 + 2);
    }
}
