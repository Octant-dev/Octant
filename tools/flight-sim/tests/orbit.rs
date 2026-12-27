//! # The mission reaches orbit
//!
//! Whole flights with both flight computers in the loop, in several winds and
//! with several sets of sensor errors.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `tools/flight-sim/tests/orbit.rs` | Flight simulator | Arturo de los Rios | 2026-12-22 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![allow(clippy::expect_used, reason = "a test that cannot start should stop")]

use flight_sim::frame::Reader;
use flight_sim::world::{does, RADIUS};
use flight_sim::Mission;

/// What one flight showed.
#[derive(Debug, Default)]
struct Seen {
    /// Every fault bit either computer raised.
    faults: [u16; 2],
    /// The last reported altitude of each computer, m.
    altitude: [f64; 2],
    /// The largest difference between a computer's altitude and the truth, m.
    altitude_error: [f64; 2],
    /// Highest and lowest angle each surface was measured at.
    surface: [[f64; 2]; 7],
    /// The hardest push of the air, Pa.
    pressure: f64,
    /// The largest angle to the air while it mattered, degrees.
    attack: f64,
    /// Bytes each computer sent.
    bytes: [usize; 2],
}

/// Flies `seconds` with `seed`, or until the first coast is left out.
fn fly(seed: u64, seconds: f64) -> (Mission, Seen) {
    let mut mission = Mission::new(seed).expect("the computers start");
    let mut result = Seen::default();
    while mission.world.t < seconds {
        let tick = mission.tick(None).expect("the computers answer");
        if !mission.cuts.is_empty() {
            break;
        }
        let truth = [
            mission.world.rocket.altitude(),
            mission
                .world
                .craft
                .unwrap_or(mission.world.rocket)
                .altitude(),
        ];
        for (computer, frames) in [&tick.rocket, &tick.craft].into_iter().enumerate() {
            for frame in frames {
                result.bytes[computer] += frame.len();
                let mut r = Reader::new(frame);
                match frame[2] {
                    0x21 => {
                        r.u32();
                        r.u32();
                        result.altitude[computer] = r.f32();
                        let error = (result.altitude[computer] - truth[computer]).abs();
                        result.altitude_error[computer] =
                            result.altitude_error[computer].max(error);
                    }
                    0x23 => result.faults[computer] |= r.u16(),
                    0x31 => {
                        for range in &mut result.surface {
                            let angle = r.signed(0.01);
                            *range = [range[0].min(angle), range[1].max(angle)];
                        }
                    }
                    _ => {}
                }
            }
        }
        if mission.world.dynamic_pressure > 5_000.0 {
            result.attack = result.attack.max(mission.world.attack);
        }
        result.pressure = result.pressure.max(mission.world.dynamic_pressure);
    }
    (mission, result)
}

#[test]
fn ten_flights_reach_the_wanted_orbit_without_a_fault() {
    let flights: Vec<_> = (1..=10)
        .map(|seed| std::thread::spawn(move || (seed, fly(seed, 1_450.0))))
        .collect();
    for flight in flights {
        let (seed, (mission, result)) = flight.join().expect("a flight ends");
        let craft = mission.world.craft.expect("the spaceplane is free");
        let [apogee, perigee, tilt] = Mission::orbit(&craft);
        println!(
            "{seed}: {perigee:.1} x {apogee:.1} km at {tilt:.3} deg, upper {:.0} kg, {result:?}",
            mission.world.propellant[1]
        );
        assert!(
            perigee > 225.0 && apogee < 285.0,
            "flight {seed}: {perigee} x {apogee} km"
        );
        assert!((tilt - 51.6).abs() < 0.2, "flight {seed}: {tilt} degrees");
        assert!(mission.world.propellant[1] > 3_000.0);
        assert!(
            mission.service().iter().all(|s| s.bad == 0 && s.late == 0),
            "flight {seed}"
        );
        assert!(result.altitude.iter().all(|a| *a > 200_000.0));
        assert_eq!(result.faults, [0, 0], "flight {seed}");
        assert_eq!(
            mission.phase,
            [8, 4],
            "flight {seed}: both computers are done"
        );
        assert!(
            result.altitude_error.iter().all(|e| *e < 60.0),
            "flight {seed}: {:?}",
            result.altitude_error
        );
        assert!(result.pressure < 40_000.0);
    }
}

#[test]
fn every_surface_is_swept_through_its_range_and_the_link_has_room() {
    let (mission, seen) = fly(3, 1_450.0);
    let want = [
        [-30.0, 30.0],
        [-30.0, 30.0],
        [-30.0, 0.0],
        [-30.0, 0.0],
        [0.0, 30.0],
        [0.0, 30.0],
        [-30.0, 30.0],
    ];
    for (range, want) in seen.surface.iter().zip(want) {
        assert!(
            (range[0] - want[0]).abs() < 2.0 && (range[1] - want[1]).abs() < 2.0,
            "{range:?} {want:?}"
        );
    }
    assert!(
        mission.world.moving[..2].iter().all(|a| a.abs() < 1.0),
        "the wings are open"
    );
    for bytes in seen.bytes {
        let per_second = bytes as f64 / 1_450.0;
        assert!(
            per_second < 0.6 * 11_520.0,
            "{per_second} bytes a second at 115200 baud"
        );
    }
}

#[test]
fn the_same_seed_gives_the_same_flight() {
    let end = || {
        let (mission, _) = fly(7, 120.0);
        (mission.world.rocket.r, mission.world.rocket.v)
    };
    assert_eq!(end(), end());
}

#[test]
fn stages_leave_in_order_and_only_after_lift_off() {
    let mut mission = Mission::new(2).expect("the computers start");
    let order = [
        does::SRB_IGNITE | does::RELEASE,
        does::SRB_SEPARATE,
        does::FAIRING,
        does::STAGE,
        does::CRAFT,
    ];
    let mut seen = Vec::new();
    let mut before = 0;
    while mission.world.t < 1_400.0 {
        mission.tick(None).expect("the computers answer");
        if mission.world.done != before {
            seen.push(mission.world.done & !before);
            before = mission.world.done;
        }
        assert!(
            mission.world.rocket.r.length() > RADIUS - 1.0,
            "it stays off the ground"
        );
    }
    assert_eq!(seen, order);
}
