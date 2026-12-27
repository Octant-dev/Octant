//! # The spaceplane comes home
//!
//! Whole missions, from the pad to standing still on the runway, in several
//! winds and with several sets of sensor errors.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/tests/landing.rs` | Flight simulator | Arturo de los Rios | 2026-12-23 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![allow(clippy::expect_used, reason = "a test that cannot start should stop")]

use flight_sim::cut::{on_runway, RUNWAY_LENGTH};
use flight_sim::Mission;

/// The spaceplane's last phase.
const STOPPED: u8 = 11;

/// What one way home showed.
#[derive(Debug, Default)]
struct Home {
    /// The highest nose temperature, K.
    heat: f64,
    /// The largest pressure of the air, Pa.
    pressure: f64,
    /// The largest slip while the air was thick, degrees.
    slip: f64,
    /// How fast the nose comes down onto its skid, m/s.
    slap: f64,
    /// How far the module was as it left, and the nearest it came from 10 s after, m.
    module: [f64; 2],
    /// When it stood, s.
    stood: f64,
}

/// Flies until the spaceplane stands, or an hour and a quarter has passed.
fn fly(seed: u64) -> (Mission, Home) {
    let mut mission = Mission::new(seed).expect("the computers start");
    let mut home = Home {
        module: [0.0, f64::INFINITY],
        ..Home::default()
    };
    let mut left = None;
    let mut before = None;
    while mission.world.t < 4_500.0 && mission.phase[1] != STOPPED {
        let dark =
            f32::from_le_bytes(mission.left_out()[7..11].try_into().expect("four bytes")) > 0.0;
        mission.tick(None).expect("the computers answer");
        let w = &mission.world;
        if let (Some(craft), Some(last)) = (w.craft, before) {
            let moved = (craft.r - last).length();
            assert!(dark || moved < 1_000.0, "it jumped {moved} m unannounced");
        }
        before = w.craft.map(|craft| craft.r);
        let Some(craft) = w.craft.filter(|_| w.alone) else {
            continue;
        };
        let away = w.parts.module_seen(&craft).0.length();
        let since = *left.get_or_insert(w.t);
        if w.t - since < 0.1 {
            home.module[0] = home.module[0].max(away);
        } else if w.t - since < 60.0 && w.t - since > 10.0 {
            home.module[1] = home.module[1].min(away);
        }
        let air = w.glider.air;
        home.heat = home.heat.max(w.glider.heat[0]);
        home.pressure = home.pressure.max(air.pressure);
        if air.pressure > 2_000.0 && w.glider.touchdown.is_none() {
            home.slip = home.slip.max(air.slip.abs());
        }
        // The skid touches at a little under half a degree.
        let nose = craft.q.x.dot(craft.r.unit()).asin().to_degrees();
        if w.glider.landed && (0.4..3.0).contains(&nose) {
            home.slap = home.slap.max(-craft.w.y * 4.9);
        }
        home.stood = w.t;
    }
    (mission, home)
}

#[test]
fn ten_missions_end_standing_on_the_runway() {
    let first = std::env::var("FIRST_SEED").map_or(1, |s| s.parse().expect("a number"));
    let flights: Vec<_> = (first..first + 10)
        .map(|seed| std::thread::spawn(move || (seed, fly(seed))))
        .collect();
    let mut failed = Vec::new();
    for flight in flights {
        let (seed, (mission, home)) = flight.join().expect("a flight ends");
        let w = &mission.world;
        let craft = w.craft.expect("the spaceplane is free");
        let [along, aside] = on_runway(craft.r, w.t);
        println!("{seed}: phase {} {home:.2?} at {along:.0} {aside:.1}, cuts {:.0?}, touch {:.1?} {:.2?}",
            mission.phase[1], mission.cuts, w.landed_on, w.glider.touchdown.map(|t| [t.sink, t.speed, t.attack]));
        let half = RUNWAY_LENGTH * 0.5;
        let good = mission.phase[1] == STOPPED
            && along.abs() < half
            && aside.abs() < 20.0
            && w.landed_on
                .is_some_and(|[along, aside]| along.abs() < half - 300.0 && aside.abs() < 15.0)
            // Landing gear is commonly built for 3 m/s.
            && w.glider.touchdown.is_some_and(|t| t.sink < 2.5)
            && home.pressure < 40_000.0
            && home.heat < 2_000.0
            && home.slip < 6.0
            && home.slap < 0.9
            && home.module[0] < 6.0
            && home.module[1] > 12.0
            && mission.service().iter().all(|s| s.bad == 0 && s.late == 0);
        if !good {
            failed.push(seed);
        }
    }
    assert!(
        failed.is_empty(),
        "flights {failed:?} did not come home well"
    );
}
