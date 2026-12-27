//! # Tests of the Hover of a Live Source
//!
//! What the hover of a live source says of its transport, its counters, its
//! history and its clock.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/hover.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the counters | `#[test]` | samples, bad lines, drops, lines too long, refused times and other senders, each only when there are some; how many connections they cover |
//! | the history | `#[test]` | how many samples are kept, and for about how long |
//! | the clock | `#[test]` | drift, offset and jitter, and one warning for a clock or a time unit that is wrong |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); [`live_source_by_hand`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::live::batch;
use octant_origin::ingest::{ClockReport, LiveEnd, LiveStats};

/// Moves the pointer off the row and along it again: its hover is made anew.
fn hover_again(harness: &mut Harness<'_, OctantApp>, y: f32, text: &str) {
    harness.hover_at(egui::pos2(10.0, 10.0));
    harness.run_steps(4);
    hover_along(harness, y, text);
}

/// Connection `n` on UDP port 5000 gives one sample, at `at` nanoseconds.
fn one_datagram(harness: &mut Harness<'_, OctantApp>, n: u64, at: i64) {
    live_source_by_hand(
        &mut harness.state_mut().state,
        LiveId(n),
        "udp_5000",
        (LiveKind::Udp, "UDP port 5000"),
        layout_of(&["a"]),
        vec![batch(0, at, 1)],
    );
}

/// The height of the row of the source of [`one_datagram`], whose hover shows
/// now.
fn hovered_row(harness: &mut Harness<'_, OctantApp>) -> f32 {
    harness.run();
    let y = harness.get_by_label("udp_5000").rect().center().y;
    hover_along(harness, y, "Live: UDP port 5000");
    y
}

/// The counters of connection 0 are `stats` from now on.
fn count(harness: &mut Harness<'_, OctantApp>, stats: &LiveStats) {
    let event = LiveEvent::Health {
        id: LiveId(0),
        stats: *stats,
    };
    let _ = harness.state_mut().state.receive_live(event);
}

#[test]
fn hovering_a_live_source_shows_its_counters_and_the_window() {
    let mut harness = headless();
    let id = LiveId(0);
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        "sim",
        (LiveKind::Simulator, "the simulator, 100 Hz, 2 channels"),
        layout_of(&["a", "b"]),
        vec![batch(0, 0, 50), batch(1, 0, 50)],
    );
    let mut counters = LiveStats::default();
    counters.decoder.samples = 100;
    counters.decoder.bad_lines = 3;
    counters.dropped_samples = 12;
    counters.out_of_order = 2;
    count(&mut harness, &counters);
    harness.run();
    // The row's details show as the pointer moves along it.
    let y = harness.get_by_label("sim").rect().center().y;
    hover_along(&mut harness, y, "Live: the simulator");
    harness.get_by_label_contains("Live: the simulator, 100 Hz, 2 channels");
    harness.get_by_label("100 samples received");
    harness.get_by_label("12 samples dropped");
    harness.get_by_label("3 lines bad");
    harness.get_by_label("2 samples out of order");
    assert!(
        harness.query_by_label_contains("Keeps the last").is_none(),
        "nothing was trimmed yet"
    );
    // Once the oldest samples begin to go, the details say how many are kept.
    let state = &mut harness.state_mut().state;
    state.set_live_window(64);
    let batches = vec![batch(0, 50, 20_000), batch(1, 50, 20_000)];
    let _ = state.receive_live(LiveEvent::Samples { id, batches });
    hover_again(&mut harness, y, "Keeps the last");
    harness.get_by_label_contains("Keeps the last 64 samples per channel");
}

#[test]
fn hovering_a_udp_source_shows_the_ignored_datagrams_only_when_there_are_some() {
    let mut harness = headless();
    one_datagram(&mut harness, 0, 1);
    let y = hovered_row(&mut harness);
    assert!(harness.query_by_label_contains("other senders").is_none());
    let counters = LiveStats {
        foreign_datagrams: 7,
        sender: Some(SocketAddr::from(([192, 168, 1, 40], 5001))),
        ..LiveStats::default()
    };
    count(&mut harness, &counters);
    hover_again(&mut harness, y, "other senders");
    harness.get_by_label_contains("192.168.1.40");
    harness.get_by_label("7 datagrams from other senders ignored");
}

#[test]
fn hovering_a_reconnected_source_says_its_counters_add_up() {
    let mut harness = headless();
    one_datagram(&mut harness, 0, 0);
    let _ = harness.state_mut().state.receive_live(LiveEvent::Ended {
        id: LiveId(0),
        end: LiveEnd::Stopped,
    });
    one_datagram(&mut harness, 1, 100);
    hovered_row(&mut harness);
    harness.get_by_label("Counters add up over 2 connections");
}

#[test]
fn hovering_a_receiving_live_source_says_how_much_history_it_keeps_and_for_how_long() {
    let mut harness = headless();
    let state = &mut harness.state_mut().state;
    // A window of 36 000 samples; 50 000 arrive, so a chunk has gone and trimming has begun.
    state.set_live_window(36_000);
    let id = LiveId(0);
    live_source_by_hand(
        state,
        id,
        "board",
        (LiveKind::Simulator, "the simulator"),
        layout_of(&["a"]),
        vec![batch(0, 0, 50_000)],
    );
    // At 100 samples a second 36 000 samples are 6 minutes.
    let health = health(LinkState::Receiving, 100.0);
    let _ = state.receive_live(LiveEvent::Link { id, health });
    harness.run();
    let y = harness.get_by_label("board").rect().center().y;
    hover_along(&mut harness, y, "Keeps the last");
    harness.get_by_label_contains(
        "Keeps the last 36\u{202f}000 samples per channel (about 6 min at the current rate)",
    );
}

#[test]
fn hovering_a_live_source_shows_lines_too_long_only_when_there_are_some() {
    let mut harness = headless();
    one_datagram(&mut harness, 0, 1);
    let y = hovered_row(&mut harness);
    assert!(
        harness.query_by_label_contains("too long").is_none(),
        "no line was too long"
    );
    assert!(harness.query_by_label_contains("skipped").is_none());
    let mut counters = LiveStats::default();
    counters.framer.oversize = 2;
    counters.framer.skipped = 140_000;
    count(&mut harness, &counters);
    hover_again(&mut harness, y, "too long");
    harness.get_by_label("2 lines too long");
    harness.get_by_label("140.0 kB skipped");
}

#[test]
fn a_device_time_that_jumps_ahead_is_refused_and_the_hover_counts_it() {
    let mut harness = headless();
    one_datagram(&mut harness, 0, 1);
    let y = hovered_row(&mut harness);
    assert!(
        harness.query_by_label_contains("jumped ahead").is_none(),
        "no line jumped"
    );
    let mut counters = LiveStats::default();
    counters.decoder.time_jumps = 2;
    count(&mut harness, &counters);
    hover_again(&mut harness, y, "jumped ahead");
    harness.get_by_label("2 lines refused for a time that jumped ahead");
}

/// Connection 0, a serial port, gives some samples of one channel.
fn serial_with_samples(harness: &mut Harness<'_, OctantApp>) -> LiveId {
    let id = LiveId(0);
    live_source_by_hand(
        &mut harness.state_mut().state,
        id,
        "serial_com5",
        (LiveKind::Serial, "COM5, 115200 8N1"),
        layout_of(&["a"]),
        vec![batch(0, 0, 50)],
    );
    harness.run();
    id
}

/// Tells the state the clock diagnostics of the source `id`.
fn tell_clock(harness: &mut Harness<'_, OctantApp>, id: LiveId, clock: ClockReport) {
    let stats = LiveStats {
        clock,
        ..LiveStats::default()
    };
    let _ = harness
        .state_mut()
        .state
        .receive_live(LiveEvent::Health { id, stats });
}

#[test]
fn the_hover_tells_the_drift_the_offset_and_the_jitter_and_a_clock_far_off_warns_once() {
    let mut harness = headless();
    let id = serial_with_samples(&mut harness);
    let row = harness.get_by_label("serial_com5").rect();
    let measured = ClockReport {
        windows: 3,
        device_clock: true,
        jitter_p99_ns: Some(4_100_000),
        ..ClockReport::default()
    };
    // Before six windows: being measured.
    tell_clock(&mut harness, id, measured);
    hover_along(&mut harness, row.center().y, "Device clock");
    harness.get_by_label_contains("Device clock: measuring");
    // A clock 35 ppm fast and gained 3.2 ms.
    tell_clock(
        &mut harness,
        id,
        ClockReport {
            drift_ppb: Some(35_000),
            offset_ns: Some(3_200_000),
            windows: 12,
            ..measured
        },
    );
    hover_again(&mut harness, row.center().y, "35 ppm fast \u{b7}");
    harness.get_by_label(
        "Device clock 35 ppm fast \u{b7} gained 3.2 ms \u{b7} jitter p99 4.1 ms (10 min)",
    );
    assert!(
        harness.query_by_label_contains("% off").is_none(),
        "35 ppm is a clock"
    );
    assert!(harness.state().state.notices().is_empty());
    // A clock 0.4 % slow: the hover says so, and one Warning, however many
    // times it is told.
    for _ in 0..3 {
        tell_clock(
            &mut harness,
            id,
            ClockReport {
                drift_ppb: Some(-4_000_000),
                offset_ns: Some(-2_000_000),
                windows: 20,
                ..measured
            },
        );
    }
    hover_again(&mut harness, row.center().y, "The device clock is");
    harness.get_by_label_contains(
        "The device clock is 0.4 % off: check its time unit or its crystal.",
    );
    harness.get_by_label_contains("Device clock 4000 ppm slow");
    let warnings: Vec<String> = harness
        .state()
        .state
        .notices()
        .iter()
        .filter(|notice| notice.level == NoticeLevel::Warning)
        .map(|notice| notice.text.clone())
        .collect();
    assert_eq!(
        warnings,
        ["The device clock of serial_com5 is 0.4 % off: check its time unit or its crystal."]
    );
}

#[test]
fn a_source_timed_by_the_arrival_tells_only_its_jitter() {
    let mut harness = headless();
    let id = serial_with_samples(&mut harness);
    let row = harness.get_by_label("serial_com5").rect();
    tell_clock(
        &mut harness,
        id,
        ClockReport {
            windows: 8,
            jitter_p99_ns: Some(2_500_000),
            ..ClockReport::default()
        },
    );
    hover_along(&mut harness, row.center().y, "Jitter p99");
    harness.get_by_label("Jitter p99 2.5 ms");
    assert!(harness.query_by_label_contains("Device clock").is_none());
}

#[test]
fn a_time_unit_that_is_wrong_warns_once_and_the_hover_says_so() {
    let mut harness = headless();
    let id = serial_with_samples(&mut harness);
    let row = harness.get_by_label("serial_com5").rect();
    let ahead = ClockReport {
        device_clock: true,
        forward_restarts: 5,
        ..ClockReport::default()
    };
    for _ in 0..3 {
        tell_clock(&mut harness, id, ahead);
    }
    hover_along(&mut harness, row.center().y, "The device time runs far");
    harness.get_by_label_contains(
        "The device time runs far ahead of the arrivals: check its time unit.",
    );
    let warnings: Vec<String> = harness
        .state()
        .state
        .notices()
        .iter()
        .filter(|notice| notice.level == NoticeLevel::Warning)
        .map(|notice| notice.text.clone())
        .collect();
    assert_eq!(
        warnings,
        ["The device time of serial_com5 runs far ahead of the arrivals: check its time unit."]
    );
}
