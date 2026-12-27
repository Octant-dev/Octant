//! # Cut
//!
//! Leaves out the parts of the flight in which nothing happens.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/src/cut.rs` | Flight simulator | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`World::leave_out`] | fn | moves both vehicles on by some hours, but not the clock |
//! | [`on_runway`] | fn | where a place is on the runway |
//! | [`to_the_burn`] | fn | how long to coast until the way home passes the runway |
//!
//! ## Design
//!
//! In orbit the spaceplane waits, for hours or days, until its path passes over
//! the runway. A cut moves it along its true orbit for that time while the Earth
//! turns below, and holds its attitude to the ground. The clock goes on as if
//! nothing had happened, so a plot has no gap of a day in it: the whole world is
//! turned back about the Earth's axis by what the Earth has turned.
//!
//! The flight computers are not told. Their satellite receivers and star
//! trackers show them the new place, as after any interruption.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::math::{v3, Attitude, Vec3};
use crate::world::{Body, World, MU, RADIUS, TURN};

/// The runway's middle, degrees north and east: the Cape's own.
pub const RUNWAY: (f64, f64) = (28.615, -80.694);
/// The way it runs, degrees from north.
const RUNWAY_HEADING: f64 = 330.0;
/// Its length, m.
pub const RUNWAY_LENGTH: f64 = 4_572.0;
/// How far before the runway the burn begins, degrees along the orbit.
const BURN: f64 = 192.0;
/// How much earlier a cut ends, for the turn that goes before the burn.
const EARLY: f64 = 15.0;
/// Seconds from the burn to the runway.
const HOME: f64 = 3_300.0;
/// The longest coast looked through, s.
const LONGEST: f64 = 72.0 * 3_600.0;
/// The shortest, s.
const SHORTEST: f64 = 2.0 * 3_600.0;
/// One step of a coast, s.
const STEP: f64 = 10.0;

/// The runway's direction from the Earth's middle after `t` seconds.
fn runway(t: f64) -> Vec3 {
    let (lat, lon) = (RUNWAY.0.to_radians(), RUNWAY.1.to_radians() + TURN * t);
    v3(lat.cos() * lon.cos(), lat.cos() * lon.sin(), lat.sin())
}

/// Where `r` is after `t` seconds: metres from the runway's middle along it,
/// towards the north-west, and to the right of its middle line.
#[must_use]
pub fn on_runway(r: Vec3, t: f64) -> [f64; 2] {
    let up = runway(t);
    let east = v3(0.0, 0.0, 1.0).cross(up).unit();
    let north = up.cross(east);
    let (s, c) = RUNWAY_HEADING.to_radians().sin_cos();
    let along = north * c + east * s;
    [r.dot(along), r.dot(along.cross(up))]
}

/// Moves a place and a speed on by `dt` seconds of free fall (Runge-Kutta).
fn fall(r: Vec3, v: Vec3, dt: f64) -> (Vec3, Vec3) {
    let pull = |r: Vec3| r * (-MU / r.length().powi(3));
    let (a1, v1) = (pull(r), v);
    let (a2, v2) = (pull(r + v1 * (dt * 0.5)), v + a1 * (dt * 0.5));
    let (a3, v3) = (pull(r + v2 * (dt * 0.5)), v + a2 * (dt * 0.5));
    let (a4, v4) = (pull(r + v3 * dt), v + a3 * dt);
    (
        r + (v1 + v2 * 2.0 + v3 * 2.0 + v4) * (dt / 6.0),
        v + (a1 + a2 * 2.0 + a3 * 2.0 + a4) * (dt / 6.0),
    )
}

/// The way it flies, the orbit's normal and up.
fn orbit_axes(r: Vec3, v: Vec3) -> Attitude {
    let up = r.unit();
    let normal = r.cross(v).unit();
    Attitude {
        x: normal.cross(up),
        y: normal,
        z: up,
    }
}

impl Body {
    /// Moves on by `seconds` of free fall, with the attitude held to the orbit,
    /// and turns back with the Earth.
    fn leave_out(&mut self, seconds: f64) {
        let before = orbit_axes(self.r, self.v);
        let held = [self.q.x, self.q.y, self.q.z].map(|axis| before.into_body(axis));
        let steps = (seconds / STEP).ceil().max(1.0);
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        for _ in 0..steps as u32 {
            (self.r, self.v) = fall(self.r, self.v, seconds / steps);
        }
        let after = orbit_axes(self.r, self.v);
        let back = |v: Vec3| v.about_z(-TURN * seconds);
        let [x, y, z] = held.map(|axis| back(after.out(axis)));
        self.q = Attitude { x, y, z };
        self.r = back(self.r);
        self.v = back(self.v);
    }
}

impl World {
    /// Moves both vehicles on by `seconds`, but not the clock.
    pub fn leave_out(&mut self, seconds: f64) {
        self.rocket.leave_out(seconds);
        if let Some(craft) = &mut self.craft {
            craft.leave_out(seconds);
        }
    }
}

/// How long `body` coasts from `t` until it is time to turn for the burn that
/// takes it closest to the runway, s.
#[must_use]
pub fn to_the_burn(body: &Body, t: f64) -> f64 {
    let (mut r, mut v) = (body.r, body.v);
    let mut best = (f64::INFINITY, SHORTEST);
    let mut last = f64::NAN;
    let mut coast = 0.0;
    while coast < LONGEST {
        (r, v) = fall(r, v, STEP);
        coast += STEP;
        let axes = orbit_axes(r, v);
        let there = axes.into_body(runway(t + coast + HOME));
        // Degrees still to fly, less those at which the turn begins.
        let ahead = there.x.atan2(there.z).to_degrees().rem_euclid(360.0) - (BURN + EARLY);
        if coast > SHORTEST && last > 0.0 && ahead <= 0.0 && last < 10.0 && there.y.abs() < best.0 {
            best = (there.y.abs(), coast);
        }
        last = ahead;
    }
    best.1
}

/// How long `body` falls until it is `height` metres high, s.
#[must_use]
pub fn to_height(body: &Body, height: f64) -> f64 {
    let (mut r, mut v) = (body.r, body.v);
    let mut coast = 0.0;
    while r.length() - RADIUS > height && coast < LONGEST {
        (r, v) = fall(r, v, 1.0);
        coast += 1.0;
    }
    coast
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A body in the mission's orbit.
    fn body() -> Body {
        let r = RADIUS + 250_000.0;
        let (s, c) = 51.6_f64.to_radians().sin_cos();
        let v = (MU / r).sqrt();
        Body {
            r: v3(r, 0.0, 0.0),
            v: v3(0.0, v * c, v * s),
            q: Attitude::facing(v3(0.0, c, s), v3(0.0, s, -c)),
            w: Vec3::default(),
            felt: Vec3::default(),
        }
    }

    #[test]
    fn a_cut_keeps_the_orbit_and_the_attitude_to_the_ground() {
        let start = body();
        let mut later = start;
        later.leave_out(40_000.0);
        assert!((later.altitude() - start.altitude()).abs() < 200.0);
        let level = |b: &Body| orbit_axes(b.r, b.v).into_body(b.q.x);
        assert!((level(&later) - level(&start)).length() < 1e-9);
    }

    #[test]
    fn the_way_home_passes_near_the_runway() {
        let start = body();
        let coast = to_the_burn(&start, 1_400.0);
        let mut there = start;
        there.leave_out(coast);
        // After the cut the clock has not moved, so nor has the runway.
        let axes = orbit_axes(there.r, there.v);
        let aside = axes.into_body(runway(1_400.0 + HOME)).y * RADIUS;
        assert!(aside.abs() < 150_000.0, "{aside} m");
    }
}
