//! # Snapshots of Compared Sources
//!
//! Sources moved, aligned and compared, two flights, the overview of them, and
//! the events marked on them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/compare.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `an_aligned_source_matches_baseline` | `octant_shell_aligned.png` | 1920 × 1080 at 100 %, two 6 s recordings in one plot, the second moved by 1 s through the intent: its trace starts 1 s to the right, its event `mine` lies on the first's `theirs`, the Sources panel shows `+1 s` by its name |
//! | `the_overview_with_two_aligned_runs_matches_baseline` | `octant_shell_overview.png` | 1920 × 1080 at 100 %, two 4 s runs, the second 250 ms later and aligned, with a gap in it, an event in each, the cursors and the brush over the middle half: the ruler, a lane for each source with the gap hatched, the events' ticks |
//! | `the_overview_with_a_source_opened_matches_baseline` | `octant_shell_overview_channels.png` | the same, with the first source opened to a thin lane for each of its channels |
//! | `a_comparison_matches_baseline` | `octant_shell_compare.png` | 1920 × 1080 at 100 %, two 4 s runs of the simulator, the second started 250 ms later, 3 bar higher and aligned on a transition: the plots of the channels in common with the second run dashed, the difference (a line at −3 bar) in a plot under them, and the derived source in the Sources panel |
//! | `the_guides_comparison_matches_baseline` | `guide_compare.png` | 1920 × 1080 at 100 %, the user guide's picture: the sample runs `motor_run_a.csv` and `motor_run_b.csv`, aligned and compared |
//! | `an_event_and_a_span_match_baseline` | `octant_shell_events.png` | 1920 × 1080 at 100 %, a 6 s recording with a point event `spike` at 1 s and a span `settling` from 2.5 s to 4 s: a line with its label, a shaded band with a line at its start |
//! | `two_thousand_events_match_baseline` | `octant_shell_events_dense.png` | the same recording with 2 000 events in 6 s: lines closer than 3 px merged (a label only where there is room for it) |
//! | `two_flights_by_channel_match_baseline` | `octant_shell_flights.png`, `octant_shell_flights_light.png` | two flights by channel in both themes: a lane for each channel with both in it, and how far they are apart |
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
use crate::state::CursorId;
use crate::tests::compare::run_started;
use crate::tests::events::{event, recording_with_events};
use crate::tests::overview::recording;
use crate::tests::step_until;
use crate::ui::regions::overview::OPEN_PREFIX;
use egui_kittest::kittest::Queryable;
use octant_origin::run::Event;
use octant_origin::Timestamp;

/// A recording with a point event and a span on its plot.
#[test]
fn an_event_and_a_span_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-events");
    let mut span = event(250, "settling");
    span.end = Some(event(400, "x").at);
    let data = recording_with_events(&folder, "run", &[event(100, "spike"), span]);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    assert_matches(&mut harness, "octant_shell_events");
}

/// A recording with 2 000 events: the lines merge into marks with counts.
#[test]
fn two_thousand_events_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-events-dense");
    let events: Vec<_> = (0..2_000)
        .map(|index| event(index * 3 / 10, &format!("e{index}")))
        .collect();
    let data = recording_with_events(&folder, "run", &events);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![data]);
    harness.run();
    assert_matches(&mut harness, "octant_shell_events_dense");
}

/// Two recordings in one plot, the second moved by a second: its trace and its
/// event are shown 1 s later, and the Sources panel names the offset.
#[test]
fn an_aligned_source_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-aligned");
    let a = recording_with_events(&folder, "a", &[event(200, "theirs")]);
    let b = recording_with_events(&folder, "b", &[event(100, "mine")]);
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: 1_000_000_000,
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_aligned");
}

/// Two runs aligned and compared: B dashed, and the difference under them.
#[test]
fn a_comparison_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-compare");
    let a = run_started(&folder, "a", 0, 0.0);
    let b = run_started(&folder, "b", 250, 3.0);
    let mut harness = desktop();
    drop_files(&mut harness, vec![a, b]);
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: -250_000_000,
    });
    state.apply(Intent::Compare {
        a: "a".to_owned(),
        b: "b".to_owned(),
    });
    step_until(&mut harness, "the difference", |app| {
        app.state.differences_running() == 0
    });
    harness.run();
    assert_matches(&mut harness, "octant_shell_compare");
}

/// Two flights by channel, in both themes: a lane for each channel with both in
/// it, a row for the phase of each, and how far they are apart filled to zero.
#[test]
fn two_flights_by_channel_match_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-flights");
    let mut harness = desktop();
    drop_files(
        &mut harness,
        crate::tests::flights::recorded_flights(&folder),
    );
    wait_for_loads(&mut harness);
    crate::tests::flights::plot_both(&mut harness, &["altitude", "throttle", "phase"]);
    harness.run();
    assert_matches(&mut harness, "octant_shell_flights");
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetColorScheme(ColorScheme::Light));
    harness.run();
    assert_matches(&mut harness, "octant_shell_flights_light");
}

/// The picture of the user guide's comparison: the two sample runs, aligned
/// and compared.
#[test]
fn the_guides_comparison_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-guide");
    let mut harness = desktop();
    drop_files(&mut harness, crate::tests::guide::sample_runs(&folder));
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetOffset {
        source: "motor_run_b".to_owned(),
        offset_ns: -1_200_000_000,
    });
    state.apply(Intent::Compare {
        a: "motor_run_a".to_owned(),
        b: "motor_run_b".to_owned(),
    });
    step_until(&mut harness, "the difference", |app| {
        app.state.differences_running() == 0
    });
    harness.run();
    assert_matches(&mut harness, "guide_compare");
}

/// The overview of two aligned runs, one with a gap, with events, the
/// cursors and the brush over the middle half of the extent.
fn overview_harness(folder: &Folder) -> Harness<'static, OctantApp> {
    let a = recording(folder, "a", 0, None);
    let b = recording(folder, "b", 250, Some((150, 230)));
    let mut harness = desktop();
    drop_files(&mut harness, vec![a, b]);
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetOffset {
        source: "b".to_owned(),
        offset_ns: -250_000_000,
    });
    let start = crate::tests::recorded::START;
    for (source, line, label) in [("a", 120, "valve open"), ("b", 300, "valve shut")] {
        state.apply(Intent::AddEvent {
            source: source.to_owned(),
            event: Event::new(Timestamp::from_nanos(start + line * 10_000_000), label).unwrap(),
        });
    }
    // In tenths of a second.
    let at = |tenths: i64| Timestamp::from_nanos(start + tenths * 100_000_000);
    state.apply(Intent::SetVisibleRange(at(10)..=at(30)));
    for (which, seconds) in [(CursorId::A, 14), (CursorId::B, 22)] {
        state.apply(Intent::SetCursor {
            view: ViewId(1),
            which,
            at: at(seconds),
        });
    }
    harness.run_steps(8);
    harness
}

#[test]
fn the_overview_with_two_aligned_runs_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-overview");
    let mut harness = overview_harness(&folder);
    assert_matches(&mut harness, "octant_shell_overview");
}

#[test]
fn the_overview_with_a_source_opened_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("snapshot-overview-open");
    let mut harness = overview_harness(&folder);
    harness
        .get_by_label(&format!("{OPEN_PREFIX}a.octrec"))
        .click();
    harness.run();
    assert_matches(&mut harness, "octant_shell_overview_channels");
}
