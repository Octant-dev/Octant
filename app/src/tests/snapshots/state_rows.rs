//! # Snapshots of State Rows
//!
//! On/off and state channels as bars and as steps, few of them and very many.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/state_rows.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `state_rows_match_baseline` | `octant_shell_state_rows.png` | 1920 × 1080 at 100 %, `hot_fire.csv` in lanes with highlights (health WARN, sequence IGNITION and MAINSTAGE, igniter true only): bars, chips, no data |
//! | `state_steps_match_baseline` | `octant_shell_state_steps.png` | the same rows as steps |
//! | `dense_rows_match_baseline` | `octant_shell_dense_rows.png` | 1920 × 1080 at 100 %, 120 000 rows with a transition on every row for a minute: the busy texture, then runs |
//! | `dense_steps_match_baseline` | `octant_shell_dense_steps.png` | the same rows as steps |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; baselines in `app/tests/snapshots/` |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::views::{RowStyle, Stacking};
use crate::state::CursorId;
use crate::tests::arrange::place_cursor;
use octant_origin::ChannelId;

/// The hot fire recording in lanes with highlights: the health's `WARN`, the
/// sequence's `IGNITION` and `MAINSTAGE`, the igniter's `true` only; cursor A
/// at 10 s. The health's gap reads as no data.
fn hot_fire_with_highlights() -> Harness<'static, OctantApp> {
    let mut harness = desktop();
    crate::tests::state_rows::open_hot_fire(&mut harness);
    let state = &mut harness.state_mut().state;
    for (name, states, only) in [
        ("health", vec!["WARN"], false),
        ("sequence", vec!["IGNITION", "MAINSTAGE"], false),
        ("igniter", vec!["true"], true),
    ] {
        state.apply(Intent::SetHighlight {
            view: ViewId(1),
            channel: ChannelId::parse(&format!("hot_fire/{name}")).unwrap(),
            states: states.into_iter().map(str::to_owned).collect(),
            only,
        });
    }
    place_cursor(&mut harness, ViewId(1), CursorId::A, 10_000);
    harness.run();
    harness
}

/// On/off and state rows as bars: highlighted segments in the trace color, the
/// others low and muted (or a hairline with `only`), chips in the legend, and
/// the health's gap hatched.
#[test]
fn state_rows_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = hot_fire_with_highlights();
    assert_matches(&mut harness, "octant_shell_state_rows");
}

/// The same rows as steps.
#[test]
fn state_steps_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = hot_fire_with_highlights();
    harness.state_mut().state.apply(Intent::SetRows {
        view: ViewId(1),
        rows: RowStyle::Steps,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_state_steps");
}

#[allow(clippy::format_push_string)]
/// The auditor's recording: 120 000 rows, a transition on every row for the
/// first 60 s (the valve on 70 % of the time for 30 s, then 20 %) and one
/// every 12 s after, `mode` highlighting `RUN`, one plot in lanes.
fn dense_recording() -> Harness<'static, OctantApp> {
    let folder = Folder::new("dense-rows");
    let mut text = String::from("time_s,valve,mode,pressure [bar]\n");
    for row in 0..120_000_u32 {
        let seconds = f64::from(row) / 1_000.0;
        let (valve, mode) = if row < 60_000 {
            let duty = if row < 30_000 { 7 } else { 2 };
            (
                row % 10 < duty,
                ["IDLE", "ARM", "RUN", "SAFE"][(row % 4) as usize],
            )
        } else {
            let slot = (row - 60_000) / 12_000;
            (
                slot % 2 == 0,
                ["IDLE", "ARM", "RUN", "SAFE", "RUN"][(slot % 5) as usize],
            )
        };
        text.push_str(&format!(
            "{seconds},{valve},{mode},{:.3}\n",
            1.0 + seconds / 30.0
        ));
    }
    let path = folder.file("dense.csv", &text);
    let mut harness = desktop();
    drop_files(&mut harness, vec![path]);
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.gather_in_first_plot();
    state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    state.apply(Intent::SetHighlight {
        view: ViewId(1),
        channel: ChannelId::parse("dense/mode").unwrap(),
        states: vec!["RUN".to_owned()],
        only: false,
    });
    harness.run();
    harness
}

/// Rows with a transition on every row for a minute: the busy texture where
/// runs are narrower than a pixel, runs where they are not.
#[test]
fn dense_rows_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = dense_recording();
    assert_matches(&mut harness, "octant_shell_dense_rows");
}

/// The same rows as steps.
#[test]
fn dense_steps_match_baseline() {
    let _guard = renderer_guard();
    let mut harness = dense_recording();
    harness.state_mut().state.apply(Intent::SetRows {
        view: ViewId(1),
        rows: RowStyle::Steps,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_dense_steps");
}
