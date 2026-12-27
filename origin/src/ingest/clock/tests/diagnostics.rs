//! # Tests of the Clock Diagnostics
//!
//! That a drift is found through jitter and stalls, and nothing is said too
//! early.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/tests/diagnostics.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | clocks that run fast, a board that counts from its boot, a restart |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ClockDiagnostics`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

/// Feeds the diagnostics a device clock that runs `ppm` fast, read every
/// 10 ms for `seconds`: each line arrives 1 ms and an exponential jitter
/// (mean 3 ms) after it was sent, never before the line before, and
/// every 30 s a stall of 200 ms holds every line sent during it until
/// its end.
fn drifting(ppm: f64, seconds: i64, seed: u64) -> (ClockDiagnostics, i64) {
    // A device clock near the arrivals.
    drifting_from(ppm, seconds, seed, 5_000_000_000, 5_000_000_000)
}

/// [`drifting`] with the arrivals beginning at `first` and the device
/// clock at `device_start`: a board that counts from its boot against
/// arrivals in 2026.
fn drifting_from(
    ppm: f64,
    seconds: i64,
    seed: u64,
    first: i64,
    device_start: i64,
) -> (ClockDiagnostics, i64) {
    let mut rng = Rng(seed);
    let mut diagnostics = ClockDiagnostics::default();
    let mut previous = 0;
    let lines = seconds * 100;
    for line in 0..lines {
        let sent = line * 10_000_000;
        // A stall: the lines sent in the first 200 ms of every 30 s wait
        // until its end.
        let stall_end = (sent / 30_000_000_000) * 30_000_000_000 + 200_000_000;
        let held = if sent % 30_000_000_000 < 200_000_000 && sent >= 30_000_000_000 {
            stall_end
        } else {
            0
        };
        let own = (sent + 1_000_000 + rng.exponential(3_000_000.0)).max(held + 1_000_000);
        previous = previous.max(own);
        #[allow(clippy::cast_possible_truncation, reason = "a test's device clock")]
        let device = sent + (sent as f64 * ppm * 1e-6) as i64;
        diagnostics.note(first + previous, device + device_start);
    }
    (diagnostics, first)
}

#[test]
fn a_device_clock_50_ppm_fast_is_found_despite_jitter_and_stalls() {
    let (diagnostics, first) = drifting(50.0, 600, 0xDEAD_BEEF_1234_5678);
    let report = diagnostics.report();
    eprintln!("{report:?}");
    let ppm = report.drift_ppb.unwrap() as f64 / 1_000.0;
    assert!((ppm - 50.0).abs() < 2.0, "drift {ppm} ppm");
    // What the clock has gained since the first window: 50 ppm of the
    // time between the first and the newest.
    let windows = i64::from(report.windows);
    let elapsed = (windows - 1) * 10_000_000_000;
    let expected = 50e-6 * elapsed as f64;
    let offset = report.offset_ns.unwrap() as f64;
    assert!(
        (offset - expected).abs() < 500_000.0,
        "offset {offset} against {expected}"
    );
    // The jitter: the 99th percentile of an exponential of mean 3 ms is
    // 3 ms * ln(100) = 13.8 ms.
    let jitter = report.jitter_p99_ns.unwrap() as f64;
    assert!(
        (jitter - 13_815_510.0).abs() < 0.2 * 13_815_510.0,
        "jitter {jitter}"
    );
    assert_eq!(
        report.windows, 59,
        "ten minutes of 10 s windows, the newest still open"
    );
    let _ = first;
    // A clock that is right reports no drift and no change.
    let (right, _) = drifting(0.0, 600, 0xDEAD_BEEF_1234_5678);
    let report = right.report();
    let ppm = report.drift_ppb.unwrap() as f64 / 1_000.0;
    assert!(ppm.abs() < 2.0, "{ppm}");
    assert!(report.offset_ns.unwrap().abs() < 500_000, "{report:?}");
}

#[test]
fn a_board_counting_from_its_boot_reports_what_its_clock_gained_not_the_epoch() {
    // The device clock starts at 5 s; the arrivals are in 2026 (1.78e18 ns).
    let (diagnostics, _) = drifting_from(
        50.0,
        600,
        0xC0FF_EE00_1234_5678,
        1_780_000_000_000_000_000,
        5_000_000_000,
    );
    let report = diagnostics.report();
    let elapsed = (i64::from(report.windows) - 1) * 10_000_000_000;
    let expected = 50e-6 * elapsed as f64;
    let gained = report.offset_ns.unwrap() as f64;
    assert!(
        (gained - expected).abs() < 500_000.0,
        "gained {gained} against {expected}"
    );
    let ppm = report.drift_ppb.unwrap() as f64 / 1_000.0;
    assert!((ppm - 50.0).abs() < 2.0, "{ppm}");
    // A slow clock lost.
    let (slow, _) = drifting_from(-50.0, 600, 3, 1_780_000_000_000_000_000, 5_000_000_000);
    assert!(slow.report().offset_ns.unwrap() < -25_000_000);
}

#[test]
fn a_clock_two_tenths_of_a_percent_off_is_beyond_the_warning() {
    let (diagnostics, _) = drifting(2_000.0, 120, 7);
    let ppm = diagnostics.report().drift_ppb.unwrap() / 1_000;
    assert!((ppm - 2_000).abs() < 40, "{ppm}");
    assert!(ppm > DRIFT_WARNING_PPM);
    // Slow is the other sign.
    let (slow, _) = drifting(-2_000.0, 120, 7);
    assert!(slow.report().drift_ppb.unwrap() / 1_000 < -DRIFT_WARNING_PPM);
}

#[test]
fn nothing_is_reported_before_a_minute_and_a_restart_forgets_everything() {
    let mut diagnostics = ClockDiagnostics::default();
    for line in 0..500_i64 {
        diagnostics.note(line * 100_000_000, line * 100_000_000 - 1_000_000);
    }
    let report = diagnostics.report();
    assert_eq!(
        (report.drift_ppb, report.offset_ns),
        (None, None),
        "{report:?}"
    );
    assert!(report.jitter_p99_ns.is_some(), "the jitter after a window");
    for line in 500..1_200_i64 {
        diagnostics.note(line * 100_000_000, line * 100_000_000 - 1_000_000);
    }
    assert!(diagnostics.report().drift_ppb.is_some());
    diagnostics.restart();
    assert_eq!(
        diagnostics.report(),
        ClockReport {
            device_clock: true,
            ..ClockReport::default()
        }
    );
    // A host-timed source reports the jitter only.
    let mut host = ClockDiagnostics::jitter_only();
    for line in 0..1_500_i64 {
        host.note(line * 100_000_000, line * 100_000_000 - 3_000_000);
    }
    let report = host.report();
    assert_eq!((report.drift_ppb, report.offset_ns), (None, None));
    assert!(report.jitter_p99_ns.is_some() && report.windows > 6);
}
