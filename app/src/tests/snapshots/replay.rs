//! # Snapshots of a Replay
//!
//! A replay draws what the live session drew, and the transport under it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/snapshots/replay.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Test | Baseline | What it shows |
//! |---|---|---|
//! | `a_recording_with_its_transport_matches_baseline` | `octant_replay_transport.png` | the transport bar, the speeds and the scrub bar with the playhead at the middle |
//! | `a_replay_draws_the_plot_the_live_session_drew` | none | the live plot and its replay are the same, pixel for pixel |
//! | `a_typed_replay_draws_the_plot_the_typed_live_session_drew` | none | the same with the channels of a device file |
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

use super::live::{
    live_desktop, simulated, typed_descriptions, typed_live_desktop, typed_value, TYPED,
};
use super::*;
use crate::state::LinkState;
use crate::tests::recorded::{line_at, recorded, Column};
use image::RgbaImage;
use octant_origin::ingest::simulator::channel_name;
use std::path::{Path, PathBuf};
use std::time::Duration;

/// The plot area of a desktop frame: between the Sources panel and the
/// Selection panel, below the tab strip and above the Timeline.
fn plot_area(image: &RgbaImage) -> RgbaImage {
    image::imageops::crop_imm(image, 342, 40, 1236, 762).to_image()
}

/// Hides the timeline, whose playback row only a replay has, so that the plots
/// of a live session and its replay have one size.
fn without_timeline(harness: &mut Harness<'_, OctantApp>) {
    harness.state_mut().ui_state.panels.timeline = false;
    harness.run_steps(8);
}

/// Writes the recording `sim.octrec` of the session [`live_desktop`] injects:
/// the same four channels, times and values.
fn write_session_recording(folder: &Folder, lines: i64) -> PathBuf {
    let columns = (0..4).map(|channel| {
        let value = |line| simulated(channel, line);
        Column::new(&channel_name(channel), 0..lines, line_at, value)
    });
    recorded("sim").columns(columns).write(folder, "sim")
}

/// Asserts that the replay of `recording`, with the playhead where the session
/// `live` ended, draws the plot `live` draws, pixel for pixel. The two frames
/// are written to `target/live-<name>.png` and `target/replay-<name>.png` for
/// a person to look at.
fn assert_replays(live: &mut Harness<'_, OctantApp>, recording: PathBuf, name: &str) {
    without_timeline(live);
    let live_image = live.render().unwrap();
    let time = live.state().state.time().unwrap();
    let (newest, window) = (*time.extent().end(), time.visible().clone());
    assert_eq!(*window.end(), newest);

    let mut replay = desktop();
    drop_files(&mut replay, vec![recording]);
    wait_for_loads(&mut replay);
    replay.state_mut().state.apply(Intent::Scrub(newest));
    replay.state_mut().state.apply(Intent::EndScrub);
    replay.run();
    without_timeline(&mut replay);
    let replay_image = replay.render().unwrap();
    let replayed = replay.state().state.time().unwrap().visible();
    assert_eq!(*replayed, window, "the same window");

    let (a, b) = (plot_area(&live_image), plot_area(&replay_image));
    let pictures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target");
    if pictures.is_dir() {
        a.save(pictures.join(format!("live-{name}.png"))).unwrap();
        b.save(pictures.join(format!("replay-{name}.png"))).unwrap();
    }
    let pixels = a.pixels().zip(b.pixels());
    let differing = pixels.filter(|(left, right)| left != right).count();
    assert_eq!(differing, 0, "{differing} pixels of the plot differ");
}

/// A live session following a 10 s window, and the replay
/// of its recording with the playhead at the same time and the same window,
/// draw the same plot, pixel for pixel.
#[test]
fn a_replay_draws_the_plot_the_live_session_drew() {
    const LINES: i64 = 2_000;
    let _guard = renderer_guard();
    let folder = Folder::new("replay-done");
    let mut live = live_desktop(LINES, LinkState::Receiving);
    let recording = write_session_recording(&folder, LINES);
    assert_replays(&mut live, recording, "plot");
}

/// The recording of the typed live session replays the
/// same plot the live view drew, pixel for pixel, at the same window.
#[test]
fn a_typed_replay_draws_the_plot_the_typed_live_session_drew() {
    let _guard = renderer_guard();
    let folder = Folder::new("typed-replay-done");
    let mut live = typed_live_desktop("sim");
    let mut recording = recorded("sim");
    let channels = TYPED.iter().zip(typed_descriptions()).enumerate();
    for (channel, ((name, unit), said)) in channels {
        let value = |line| typed_value(channel, line);
        let column = Column::new(name, 0..600, line_at, value).said(said);
        recording = recording.column(match unit {
            Some(unit) => column.unit(unit),
            None => column,
        });
    }
    assert_replays(&mut live, recording.write(&folder, "sim"), "typed");
}

/// A recording open: the transport bar in the Timeline, play, the speeds and
/// the scrub bar with the playhead at the middle.
#[test]
fn a_recording_with_its_transport_matches_baseline() {
    let _guard = renderer_guard();
    let folder = Folder::new("replay-bar-shot");
    let mut harness = desktop();
    open_in_one_plot(&mut harness, vec![write_session_recording(&folder, 2_000)]);
    let middle = {
        let extent = harness.state().state.replay_extent().unwrap();
        *extent.start() + Duration::from_secs(10)
    };
    harness.state_mut().state.apply(Intent::Scrub(middle));
    harness.state_mut().state.apply(Intent::EndScrub);
    harness.run();
    assert_matches(&mut harness, "octant_replay_transport");
}
