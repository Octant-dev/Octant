//! # flight-sim
//!
//! Flies the two flight computers of `flight/computer` through a simulated
//! launch: it moves the world, gives each computer its own sensors, and obeys
//! what they answer. The computers cannot tell it from a real flight.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/lib.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Mission`] | struct | the world with both computers in the loop |
//! | [`world`] | module | the truth: Earth, air, vehicle |
//! | [`cut`] | module | the coasts that are left out |
//! | [`glide`] | module | the spaceplane in the air and on the ground |
//! | [`frame`] | module | the bytes on the link |
//! | [`math`] | module | vectors, attitudes, noise |
//! | [`ports`] | module | the thruster table |
//! | [`petrel`] | module | an uncrewed aircraft with its autopilot, a flight of its own |
//! | [`kestrel`] | module | a small rocket that lands on its engine, a flight of its own |
//! | [`solo`] | module | the program that flies either of them |
//! | [`air`] | module | the standard atmosphere those two fly in |
//!
//! ## Design
//!
//! Every 20 ms each computer gets one inertial message and answers before the
//! world moves on, so a flight is the same at any speed and on any machine.
//! The computers run as processes that read standard input and write standard
//! output: the same bytes a board sees on its serial port.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub mod air;
pub mod cut;
pub mod frame;
pub mod glide;
pub mod kestrel;
pub mod math;
pub mod parts;
pub mod petrel;
pub mod ports;
pub mod solo;
pub mod world;

use frame::{Cutter, Reader, Writer};
use math::{Attitude, Noise, Vec3};
use std::io::{Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::time::{Duration, Instant};
use world::{does, Body, CraftCommand, RocketCommand, World, TURN};

/// Milliseconds between two inertial messages.
pub const PERIOD_MS: u32 = 20;
/// The serial speed of the boards.
const BAUD: u32 = 115_200;
/// How long one look at a serial port waits for a byte.
const GLANCE: Duration = Duration::from_millis(1);
/// How long a port may take to accept a message, and a board is waited for when nothing sets the pace.
const PATIENCE: Duration = Duration::from_millis(100);
/// World steps in one period.
const STEPS: u32 = 4;
/// The spaceplane computer's phase in which it waits for the way home.
const ORBIT: u8 = 4;
/// The one in which it falls towards the air.
const FALL: u8 = 6;
/// When a cut is made and when it is over, ms after it is announced.
const CUT_MS: [u32; 2] = [1_000, 3_000];
/// Milliseconds on the pad before the range gives the go.
const HOLD_MS: u32 = 10_000;

/// Where a flight computer runs.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum Place {
    /// In a process on this PC.
    #[default]
    Pc,
    /// On a board, behind this serial port.
    Board(String),
}

/// The way to a flight computer.
enum Link {
    /// A process and its pipes.
    Process {
        /// The process.
        child: Child,
        /// Where its sensors go in.
        input: ChildStdin,
        /// Where its answers come out.
        output: ChildStdout,
    },
    /// A serial port.
    Serial(Box<dyn serialport::SerialPort>),
}

/// How a computer has kept up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Service {
    /// Periods in which its answer came after the next step was due.
    pub late: u32,
    /// Its longest answer in time, microseconds from the sensor message going out.
    pub slowest_us: u32,
    /// Frames from it that could not be read.
    pub bad: u32,
}

/// A flight computer and the bytes to and from it.
struct Computer {
    /// The way to it.
    link: Link,
    /// Cuts the answers into frames.
    cutter: Cutter,
    /// The message that is its answer.
    answer: u8,
    /// How it has kept up.
    service: Service,
}

impl Computer {
    /// Starts `program`, or opens the port of the board that holds it.
    fn start(place: &Place, program: &str, answer: u8) -> Result<Self, String> {
        let link = match place {
            Place::Pc => {
                let mut child = Command::new(program)
                    .stdin(Stdio::piped())
                    .stdout(Stdio::piped())
                    .spawn()
                    .map_err(|error| format!("cannot start {program}: {error}"))?;
                let (Some(input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
                    return Err(format!("{program} has no pipes"));
                };
                Link::Process {
                    child,
                    input,
                    output,
                }
            }
            Place::Board(port) => {
                let open = serialport::new(port.as_str(), BAUD)
                    .timeout(GLANCE)
                    .open()
                    .and_then(|port| port.clear(serialport::ClearBuffer::All).map(|()| port))
                    .map_err(|error| format!("cannot open {port}: {error}"))?;
                Link::Serial(open)
            }
        };
        Ok(Self {
            link,
            cutter: Cutter::default(),
            answer,
            service: Service::default(),
        })
    }

    /// Sends `bytes`.
    fn send(&mut self, bytes: &[u8]) -> Result<(), String> {
        match &mut self.link {
            Link::Process { input, .. } => input.write_all(bytes).and_then(|()| input.flush()),
            Link::Serial(port) => port
                .set_timeout(PATIENCE)
                .map_err(std::io::Error::from)
                .and_then(|()| port.write_all(bytes))
                .and_then(|()| Ok(port.set_timeout(GLANCE)?)),
        }
        .map_err(|error| format!("a flight computer cannot be reached: {error}"))
    }

    /// Reads what has come: a process is waited for, a port for a millisecond.
    fn receive(&mut self) -> Result<(), String> {
        let mut buffer = [0_u8; 1024];
        let read = match &mut self.link {
            Link::Process { output, .. } => match output.read(&mut buffer) {
                Ok(0) => return Err("a flight computer ended".to_owned()),
                other => other,
            },
            Link::Serial(port) => match port.read(&mut buffer) {
                Err(error) if error.kind() == std::io::ErrorKind::TimedOut => Ok(0),
                other => other,
            },
        };
        let count = read.map_err(|error| format!("a flight computer was lost: {error}"))?;
        self.cutter.push(&buffer[..count]);
        self.service.bad = self.cutter.bad;
        Ok(())
    }

    /// Every frame that has come, up to and including the answer to the
    /// message of `t_ms`, sent at `sent`. After `deadline` a board is not
    /// waited for: the vehicle keeps its last commands.
    fn collect(
        &mut self,
        t_ms: u32,
        sent: Instant,
        deadline: Instant,
    ) -> Result<Vec<Vec<u8>>, String> {
        let mut frames = Vec::new();
        // Its port is read once more after the deadline: the answer may have
        // come while the other computer was waited for.
        let mut over = false;
        loop {
            while let Some(frame) = self.cutter.next_frame() {
                let last = frame[2] == self.answer && frame[3..7] == t_ms.to_le_bytes();
                frames.push(frame);
                if last {
                    let took = u32::try_from(sent.elapsed().as_micros()).unwrap_or(u32::MAX);
                    self.service.slowest_us = self.service.slowest_us.max(took);
                    return Ok(frames);
                }
            }
            if over {
                self.service.late += 1;
                return Ok(frames);
            }
            over = matches!(self.link, Link::Serial(_)) && Instant::now() >= deadline;
            self.receive()?;
        }
    }
}

impl Drop for Computer {
    fn drop(&mut self) {
        if let Link::Process { child, .. } = &mut self.link {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// The axes attitudes are measured against.
const INERTIAL: Attitude = Attitude {
    x: math::v3(1.0, 0.0, 0.0),
    y: math::v3(0.0, 1.0, 0.0),
    z: math::v3(0.0, 0.0, 1.0),
};

/// One computer's inertial unit and satellite receiver.
struct Sensors {
    /// Their noise.
    noise: Noise,
    /// Constant error of the accelerometers, m/s2.
    pull: Vec3,
    /// Constant error of the gyros, rad/s.
    drift: Vec3,
    /// Speed gained since the last message, m/s.
    dv: Vec3,
    /// Angle turned since the last message, rad.
    turn: Vec3,
}

impl Sensors {
    /// Sensors with their own errors.
    fn new(seed: u64) -> Self {
        let mut noise = Noise::new(seed);
        Self {
            pull: noise.vector(3e-4),
            drift: noise.vector(1e-7),
            noise,
            dv: Vec3::default(),
            turn: Vec3::default(),
        }
    }
    /// Feels `body` for `dt` seconds.
    fn feel(&mut self, body: &Body, dt: f64) {
        self.dv += (body.felt + self.pull) * dt;
        self.turn += (body.w + self.drift) * dt;
    }
    /// The message at `t_ms`.
    fn message(&mut self, t_ms: u32, body: &Body, flags: u16) -> Vec<u8> {
        let mut w = Writer::new(0x10, t_ms);
        let dv = self.dv + self.noise.vector(4e-4);
        let turn = self.turn + self.noise.vector(1e-6);
        self.dv = Vec3::default();
        self.turn = Vec3::default();
        w.f32(dv.x).f32(dv.y).f32(dv.z);
        w.f32(turn.x).f32(turn.y).f32(turn.z);
        let angle = -TURN * f64::from(t_ms) * 0.001;
        let still = body.v - math::v3(0.0, 0.0, TURN).cross(body.r);
        let r = body.r.about_z(angle) + self.noise.vector(1.5);
        let v = still.about_z(angle) + self.noise.vector(0.05);
        w.i32(r.x * 100.0).i32(r.y * 100.0).i32(r.z * 100.0);
        w.f32(v.x).f32(v.y).f32(v.z);
        let fix = u16::from(t_ms.is_multiple_of(200));
        w.bits(flags | fix);
        // A star tracker gives the attitude itself; its flag says when it can.
        for part in parts::quaternion(&INERTIAL, &body.q) {
            w.share(part);
        }
        w.finish()
    }
}

/// What one period produced.
pub struct Tick {
    /// Milliseconds since the start.
    pub t_ms: u32,
    /// Frames the rocket's computer sent.
    pub rocket: Vec<Vec<u8>>,
    /// Frames the spaceplane's computer sent.
    pub craft: Vec<Vec<u8>>,
}

/// The world with both computers in the loop.
pub struct Mission {
    /// The truth.
    pub world: World,
    /// Milliseconds since the start.
    t_ms: u32,
    /// The rocket's computer and the spaceplane's.
    computers: [Computer; 2],
    /// Their sensors.
    sensors: [Sensors; 2],
    /// Noise of the engine and position sensors.
    noise: Noise,
    /// The rocket computer's last commands.
    pub rocket: RocketCommand,
    /// The spaceplane computer's last commands.
    pub craft: CraftCommand,
    /// The phase each computer says it is in.
    pub phase: [u8; 2],
    /// How much coasting has been left out each time, s.
    pub cuts: Vec<f64>,
    /// How long the spaceplane has waited for the next cut, ms.
    waited: u32,
    /// The cut that is being announced: how much it leaves out, s, and since when, ms.
    cut: Option<(f64, u32)>,
}

impl Mission {
    /// A fuelled rocket on its pad; the same `seed` gives the same flight.
    ///
    /// # Errors
    ///
    /// When a flight computer's program cannot be started.
    pub fn new(seed: u64) -> Result<Self, String> {
        Self::with(seed, &[Place::Pc, Place::Pc])
    }

    /// The same with the rocket's computer and the spaceplane's where
    /// `places` says.
    ///
    /// # Errors
    ///
    /// When a program cannot be started or a port cannot be opened.
    pub fn with(seed: u64, places: &[Place; 2]) -> Result<Self, String> {
        Ok(Self {
            world: World::new(seed),
            t_ms: 0,
            computers: [
                Computer::start(&places[0], env!("ROCKET_COMPUTER"), 0x20)?,
                Computer::start(&places[1], env!("CRAFT_COMPUTER"), 0x30)?,
            ],
            sensors: [
                Sensors::new(seed.wrapping_add(101)),
                Sensors::new(seed.wrapping_add(202)),
            ],
            noise: Noise::new(seed.wrapping_add(303)),
            rocket: RocketCommand::default(),
            craft: CraftCommand {
                moving: [70.0, 0.0, 0.0],
                ..CraftCommand::default()
            },
            phase: [0; 2],
            cuts: Vec::new(),
            waited: 0,
            cut: None,
        })
    }

    /// How each computer has kept up.
    #[must_use]
    pub fn service(&self) -> [Service; 2] {
        [self.computers[0].service, self.computers[1].service]
    }

    /// Flies one period. A board has until `deadline`, when the next one is
    /// due, to answer; `None` gives it a tenth of a second.
    ///
    /// # Errors
    ///
    /// When a flight computer's program ends.
    pub fn tick(&mut self, deadline: Option<Instant>) -> Result<Tick, String> {
        let dt = f64::from(PERIOD_MS) * 0.001 / f64::from(STEPS);
        for _ in 0..STEPS {
            self.world.step(&self.rocket, &self.craft, dt);
            self.sensors[0].feel(&self.world.rocket, dt);
            let craft = self.world.craft.unwrap_or(self.world.rocket);
            self.sensors[1].feel(&craft, dt);
        }
        self.t_ms += PERIOD_MS;
        self.leave_out();
        let t_ms = self.t_ms;

        let attached = !self.world.has(does::CRAFT);
        let go = u16::from(t_ms >= HOLD_MS) << 1;
        // Stars are seen above the air, once the two fly apart.
        let stars = |body: &Body| u16::from(!attached && body.altitude() > 100_000.0) << 3;
        // The inertial message goes first, so the answer comes as early as it can.
        let mut to_rocket =
            self.sensors[0].message(t_ms, &self.world.rocket, go | stars(&self.world.rocket));
        let body = self.world.craft.unwrap_or(self.world.rocket);
        let mut to_craft =
            self.sensors[1].message(t_ms, &body, (u16::from(attached) << 2) | stars(&body));
        if t_ms.is_multiple_of(2 * PERIOD_MS) {
            to_rocket.extend(self.engine_message());
            to_craft.extend(self.actuator_message());
        }
        let sent = Instant::now();
        // A board has a whole period, also when this PC began the step late.
        let period = Duration::from_millis(u64::from(PERIOD_MS));
        let deadline = deadline.map_or(sent + PATIENCE, |due| due.max(sent + period));
        self.computers[0].send(&to_rocket)?;
        self.computers[1].send(&to_craft)?;
        let rocket = self.computers[0].collect(t_ms, sent, deadline)?;
        let craft = self.computers[1].collect(t_ms, sent, deadline)?;
        for frame in &rocket {
            if frame[2] == 0x20 {
                self.obey_rocket(frame);
            }
        }
        for frame in &craft {
            if frame[2] == 0x30 {
                self.obey_craft(frame);
            }
        }
        Ok(Tick {
            t_ms,
            rocket,
            craft,
        })
    }

    /// Leaves out the two coasts in which nothing happens: the wait for the way
    /// home, and the fall to the air. Each is announced before the vehicles are
    /// moved, so that a view of them can hide the jump.
    fn leave_out(&mut self) {
        if let Some((seconds, since)) = self.cut {
            let on = self.t_ms - since;
            if on == CUT_MS[0] {
                self.world.leave_out(seconds);
                self.cuts.push(seconds);
            } else if on >= CUT_MS[1] {
                self.cut = None;
            }
            return;
        }
        let Some(craft) = self.world.craft else {
            return;
        };
        // The phase it waits in, and how long it is watched before the cut, ms.
        let (phase, wait) = match self.cuts.len() {
            0 => (ORBIT, 15_000),
            1 => (FALL, 90_000),
            _ => return,
        };
        if self.phase[1] != phase {
            return;
        }
        self.waited += PERIOD_MS;
        if self.waited >= wait {
            let seconds = if phase == ORBIT {
                cut::to_the_burn(&craft, self.world.t)
            } else {
                cut::to_height(&craft, 128_000.0)
            };
            self.cut = Some((seconds, self.t_ms));
            self.waited = 0;
        }
    }

    /// Reads the rocket computer's commands.
    fn obey_rocket(&mut self, frame: &[u8]) {
        let mut r = Reader::new(frame);
        self.phase[0] = r.u8();
        for _ in 0..4 {
            r.u16();
        }
        let c = &mut self.rocket;
        for throttle in c.main.iter_mut().chain(&mut c.upper) {
            *throttle = f64::from(r.u16()) * 0.01;
        }
        for tilt in c.main_tilt.iter_mut().chain(&mut c.upper_tilt) {
            *tilt = [r.signed(0.001), r.signed(0.001)];
        }
        c.jets = r.u8();
        c.discretes = r.u16();
    }

    /// Reads the spaceplane computer's commands.
    fn obey_craft(&mut self, frame: &[u8]) {
        let mut r = Reader::new(frame);
        self.phase[1] = r.u8();
        for _ in 0..4 {
            r.u16();
        }
        let c = &mut self.craft;
        for angle in c.surface.iter_mut().chain(&mut c.moving) {
            *angle = r.signed(0.01);
        }
        c.thrusters = r.u32();
        c.discretes = r.u8();
    }

    /// Combustion and tank readings.
    fn engine_message(&mut self) -> Vec<u8> {
        let mut w = Writer::new(0x11, self.t_ms);
        let world = &self.world;
        let noise = &mut self.noise;
        // Pressure, temperature, flow, mixture of one liquid engine.
        let mut engine =
            |w: &mut Writer, power: f64, bar: f64, flow: f64, unit: f64, hot: f64, mix: f64| {
                let on = power > 0.02;
                let rough = if on { 1.0 + noise.normal(0.003) } else { 1.0 };
                let heat =
                    290.0 + (hot - 290.0) * power.max(0.0).powf(0.12) * f64::from(u8::from(on));
                let ratio = if on {
                    mix + 0.15 * (1.0 - power) + noise.normal(0.01)
                } else {
                    0.0
                };
                w.scaled((bar * rough).max(0.0), 0.01);
                w.scaled(heat + noise.normal(4.0), 1.0);
                w.scaled((flow * rough).max(0.0), unit).scaled(ratio, 0.001);
            };
        for i in 0..2 {
            engine(
                &mut w,
                world.main[i].power,
                world.main_pressure(i),
                world.main_flow(i),
                0.1,
                3_550.0,
                3.6,
            );
        }
        for i in 0..2 {
            engine(
                &mut w,
                world.upper[i].power,
                world.upper_pressure(i),
                world.upper_flow(i),
                0.01,
                3_250.0,
                5.7,
            );
        }
        for i in 0..4 {
            let bar = world.srb_pressure(i);
            let rough = if bar > 0.5 { noise.normal(0.25) } else { 0.0 };
            w.scaled((bar + rough).max(0.0), 0.01);
        }
        for i in 0..4 {
            let power = world.srb_pressure(i) / 90.0;
            let hot = if power > 0.01 {
                3_100.0 * power.powf(0.1)
            } else {
                0.0
            };
            w.scaled(290.0 + hot + noise.normal(4.0), 1.0);
        }
        w.f32(world.propellant[0] + noise.normal(150.0));
        w.f32((world.propellant[1] + noise.normal(20.0)).max(0.0));
        w.finish()
    }

    /// Measured angles of everything that moves on the spaceplane.
    fn actuator_message(&mut self) -> Vec<u8> {
        let mut w = Writer::new(0x12, self.t_ms);
        for angle in self.world.surface.iter().chain(&self.world.moving) {
            w.angle(angle + self.noise.normal(0.03));
        }
        let glider = &self.world.glider;
        let height = self.world.craft.map_or(0.0, |craft| craft.altitude());
        w.f32(height + self.noise.normal(0.05));
        w.f32((glider.air.pressure * (1.0 + self.noise.normal(0.01))).max(0.0));
        w.angle(glider.air.attack + self.noise.normal(0.1));
        w.angle(glider.air.slip + self.noise.normal(0.1));
        for heat in glider.heat {
            w.scaled(heat + self.noise.normal(2.0), 1.0);
        }
        w.bits(u16::from(glider.landed));
        w.finish()
    }

    /// The truth as a frame, for comparing with what the computers think.
    #[must_use]
    pub fn truth(&self) -> Vec<u8> {
        let world = &self.world;
        let body = world.craft.unwrap_or(world.rocket);
        let mut w = Writer::new(0x40, self.t_ms);
        // Of the spaceplane once it is free, of the rocket before.
        let air = world
            .craft
            .map_or([world.dynamic_pressure, world.mach, world.attack], |_| {
                let air = world.glider.air;
                [air.pressure, air.mach, air.attack]
            });
        w.f32(body.altitude())
            .f32(body.v.length())
            .f32(air[0] * 0.001)
            .f32(air[1])
            .f32(air[2])
            .f32(world.mass * 0.001)
            .f32(world.thrust * 0.001)
            .bits(world.done | u16::from(world.alone) << 6 | u16::from(world.burning) << 7);
        w.finish()
    }

    /// How many hours of coasting are being left out, as a frame; 0 when none.
    #[must_use]
    pub fn left_out(&self) -> Vec<u8> {
        let mut w = Writer::new(0x42, self.t_ms);
        w.f32(self.cut.map_or(0.0, |(seconds, _)| seconds / 3_600.0));
        w.finish()
    }

    /// Where the parts are that the rocket drops, the spaceplane and its
    /// module, as a frame.
    #[must_use]
    pub fn parts(&self) -> Vec<u8> {
        let world = &self.world;
        let mut w = Writer::new(0x41, self.t_ms);
        for (at, turn) in world.parts.seen(&world.rocket, world.craft.as_ref()) {
            w.f32(at.x).f32(at.y).f32(at.z);
            for part in turn {
                w.share(part);
            }
        }
        // The module is seen from the spaceplane.
        let craft = world.craft.as_ref().unwrap_or(&world.rocket);
        let (at, turn) = world.parts.module_seen(craft);
        w.f32(at.x).f32(at.y).f32(at.z);
        for part in turn {
            w.share(part);
        }
        // Where on the Earth the rocket and the spaceplane are, exactly.
        let zero = world
            .craft
            .map_or(world.rocket.r, |craft| world.parts.craft_zero(&craft));
        for place in [world.rocket.r, zero] {
            let [latitude, longitude, altitude] = world::on_earth(place, world.t);
            w.i32(latitude * 1e7).i32(longitude * 1e7).f32(altitude);
        }
        w.finish()
    }

    /// Highest and lowest point (km) and tilt (degrees) of the orbit `body` is on.
    #[must_use]
    pub fn orbit(body: &Body) -> [f64; 3] {
        let h = body.r.cross(body.v);
        let e = (body.v.cross(h) * (1.0 / world::MU) - body.r.unit()).length();
        let p = h.dot(h) / world::MU;
        let km = |r: f64| (r - world::RADIUS) * 0.001;
        [
            if e < 1.0 {
                km(p / (1.0 - e))
            } else {
                f64::INFINITY
            },
            km(p / (1.0 + e)),
            (h.z / h.length()).acos().to_degrees(),
        ]
    }
}
