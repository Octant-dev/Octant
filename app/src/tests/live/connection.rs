//! # Tests of a Live Connection
//!
//! The simulator through the real reader threads: every value, a stop, a hidden
//! window and a closing app.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/connection.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_simulator_fills_four_channels_exactly_and_ends` | `#[test]` | `LiveCommand::Connect` → reader thread → state → plot; every value equals the simulator's function; the connection ends with `Finished` and no thread remains |
//! | `disconnect_stops_the_thread_and_keeps_the_data` | `#[test]` | the Disconnect button → stop → join in `poll` → `Disconnected` text, data kept |
//! | `a_hidden_window_keeps_reading_live_data_through_logic` | `#[test]` | the simulator at 1 kHz with 4 channels while only `App::logic` runs, every 100 ms for 2 s, as eframe does for a minimized window: the source fills, and after Disconnect every decoded sample is in it and none was dropped |
//! | `dropping_the_app_joins_every_connection` | `#[test]` | a running connection is stopped and joined when the app is dropped |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); the real shell |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn the_simulator_fills_four_channels_exactly_and_ends() {
    let mut harness = headless();
    connect(&mut harness, simulator(Some(2_000)));
    step_until(&mut harness, "the end of the simulator", |app| {
        app.live_open() == 0 && live_source(app).is_some()
    });
    let app = harness.state();
    let source = live_source(app).unwrap();
    assert_eq!(source.name, "sim");
    assert_eq!(source.channels.len(), 4);
    assert!(!source.live_info().unwrap().connected);
    for (index, name) in ["temperature", "pressure", "flow", "vibration"]
        .iter()
        .enumerate()
    {
        let channel = &source.channels[index];
        assert_eq!(channel.id().as_str(), format!("sim/{name}"));
        assert_eq!(channel.len(), 2_000);
        for line in 0..2_000_u64 {
            let value = channel.value(usize::try_from(line).unwrap()).unwrap();
            assert_eq!(
                value,
                Value::Float(simulated_value(1, index, line)),
                "{name} at line {line}"
            );
        }
        assert!(channel.times().is_sorted());
    }
    assert_eq!(app.live_open(), 0, "no thread remains");
    assert!(app.state.notices().is_empty(), "{:?}", app.state.notices());
    let stats = source.live_info().unwrap().stats;
    assert_eq!(
        stats.decoder.samples, 8_000,
        "the report's final counters arrived"
    );
    assert_eq!(stats.dropped_samples, 0);
    // The plot shows the four channels, each with its swatch in the panel.
    harness.run();
    for name in ["temperature", "pressure", "flow", "vibration"] {
        harness.get_by_label(&format!("Show {name}"));
    }
    // The marker beside the name and the top bar both say it.
    assert!(harness.get_all_by_label("Ended").count() >= 2);
    harness.get_by_label(DISCONNECTED_TEXT);
}

#[test]
fn disconnect_stops_the_thread_and_keeps_the_data() {
    let mut harness = headless();
    connect(&mut harness, simulator(None));
    step_until(&mut harness, "samples", |app| {
        live_source(app).is_some_and(|source| source.rows > 50)
    });
    harness.run_steps(2);
    harness.get_by_label(DISCONNECT_BUTTON).click();
    step_until(&mut harness, "the thread to be joined", |app| {
        app.live_open() == 0
    });
    harness.run_steps(2);
    let app = harness.state();
    let source = live_source(app).unwrap();
    assert!(!source.live_info().unwrap().connected);
    let kept = source.rows;
    assert!(kept > 50);
    harness.get_by_label(DISCONNECTED_TEXT);
    assert!(harness.query_by_label(DISCONNECT_BUTTON).is_none());
    harness.run_steps(5);
    assert_eq!(
        live_source(harness.state()).unwrap().rows,
        kept,
        "nothing more arrives"
    );
}

/// Calls only `App::logic`, as eframe does while the window is minimized or
/// covered and no frame is drawn.
fn logic_only(harness: &mut Harness<'_, OctantApp>, frame: &mut eframe::Frame) {
    let context = harness.ctx.clone();
    eframe::App::logic(harness.state_mut(), &context, frame);
}

#[test]
fn a_hidden_window_keeps_reading_live_data_through_logic() {
    /// The rows `logic` must have read.
    const WANTED: usize = 1_000;

    let mut harness = headless();
    let mut frame = eframe::Frame::_new_kittest();
    connect(
        &mut harness,
        ConnectRequest::Simulator {
            rate_hz: 1_000,
            channels: 4,
            line_limit: None,
        },
    );
    // Only `logic` runs, as while the window is hidden: it alone must take
    // the queue's lines into the state.
    wait_until("logic alone to read a thousand rows", || {
        logic_only(&mut harness, &mut frame);
        let rows = live_source(harness.state()).map_or(0, |source| source.rows);
        if rows >= WANTED {
            Ok(())
        } else {
            Err(format!("{rows} of {WANTED} rows"))
        }
    });
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::Disconnect(LiveId(0)), &context);
    wait_until("logic to join the thread", || {
        logic_only(&mut harness, &mut frame);
        let open = harness.state().live_open();
        if open == 0 {
            Ok(())
        } else {
            Err(format!("{open} connections open"))
        }
    });
    let source = live_source(harness.state()).unwrap();
    let stats = source.live_info().unwrap().stats;
    assert_eq!(stats.dropped_samples, 0, "{stats:?}");
    for channel in &source.channels {
        assert_eq!(
            channel.len() as u64 * 4,
            stats.decoder.samples,
            "every sample decoded reached {}",
            channel.id().as_str()
        );
    }
}

#[test]
fn dropping_the_app_joins_every_connection() {
    let mut harness = headless();
    connect(&mut harness, simulator(None));
    connect(&mut harness, simulator(None));
    step_until(&mut harness, "two connections", |app| {
        app.state.sources().iter().filter(|s| s.is_live()).count() == 2
    });
    assert_eq!(harness.state().live_open(), 2);
    let mut names: Vec<&str> = harness
        .state()
        .state
        .sources()
        .iter()
        .map(|source| source.name.as_str())
        .collect();
    names.sort_unstable();
    assert_eq!(names, ["sim", "sim_2"]);
    // Dropping the app stops every reader and waits for it: the drop returning
    // is every thread joined. The guard only catches a drop that never returns.
    let guard = crate::tests::hang_guard("the app to drop and join every connection");
    drop(harness);
    drop(guard);
}
