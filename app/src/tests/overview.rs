//! # Timeline Overview Tests
//!
//! The overview under the Timeline panel through the real app, with no GPU:
//! the bound on the shapes a frame paints however many samples a source
//! holds (the first version's GPU timeout), a drag of the brush's middle
//! that is a plot's pan, its edges, a new range drawn on the empty canvas, a
//! click that sets cursor A, a click on an event that centres on it, a lane
//! for each source and the derived one, the channels opened, and the lanes
//! that scroll past four sources.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/overview.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_frame_paints_no_more_shapes_for_ten_million_samples_than_for_ten` | test | the prototype's regression, counted at the canvas's pen |
//! | `a_drag_of_the_brush_is_the_pan_of_a_plot` | test | the same range for the same shift |
//! | `the_edges_change_the_range_and_the_empty_canvas_draws_a_new_one` | test | start, end, new |
//! | `a_click_sets_cursor_a_and_a_click_on_an_event_centres_on_it` | test | the pointer |
//! | `there_is_a_lane_for_each_source_and_the_derived_one_and_it_opens` | test | the lanes and their disclosure |
//! | `the_lanes_scroll_past_four_sources` | test | twelve sources, the last reached |
//! | `the_canvas_the_brush_and_its_edges_have_names` | test | the accessible names |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot`, `step_until` from `app/src/tests/mod.rs`; `START` from `app/src/tests/recorded.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded, START};
use super::{headless, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::difference::DERIVED;
use crate::state::{CursorId, Intent, ViewId};
use crate::tests::Folder;
use crate::ui::regions::overview::{
    drawn, BRUSH_END_LABEL, BRUSH_LABEL, BRUSH_START_LABEL, CLOSE_PREFIX, OPEN_PREFIX,
    OVERVIEW_LABEL,
};
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::run::Event;
use octant_origin::Timestamp;
use std::path::PathBuf;

/// Lines of a recording, 10 ms apart.
const LINES: i64 = 400;

/// Writes `name`.octrec: `LINES` lines starting `late_ms` after `START`,
/// without those from `gap.0` to `gap.1` if given, with a number `level` and
/// an on/off `ready`. Returns its path.
pub(super) fn recording(
    folder: &Folder,
    name: &str,
    late_ms: i64,
    gap: Option<(i64, i64)>,
) -> PathBuf {
    let start = START + late_ms * 1_000_000;
    let at = |line: i64| Timestamp::from_nanos(start + line * 10_000_000);
    let kept = (0..LINES).filter(|line| gap.is_none_or(|(from, to)| *line < from || *line >= to));
    let level = |line: i64| (line as f64 * 0.05).sin();
    let ready = |line: i64| f64::from(u8::from(line % 100 < 40));
    Recorded::of(name, at(0))
        .run_by("Ana")
        .column(Column::new("level", kept.clone(), at, level).unit("bar"))
        .column(Column::new("ready", kept, at, ready).on_off())
        .write(folder, name)
}

/// The rectangle of the node called `label`.
fn rect(harness: &Harness<'_, OctantApp>, label: &str) -> egui::Rect {
    harness.get_by_label(label).rect()
}

/// The visible range, in nanoseconds.
fn visible(harness: &Harness<'_, OctantApp>) -> (i64, i64) {
    let range = harness.state().state.time().unwrap().visible().clone();
    (range.start().as_nanos(), range.end().as_nanos())
}

/// The extent, in nanoseconds.
fn extent(harness: &Harness<'_, OctantApp>) -> (i64, i64) {
    let range = harness.state().state.time().unwrap().extent().clone();
    (range.start().as_nanos(), range.end().as_nanos())
}

/// The time at screen `x` on the canvas.
fn time_at(harness: &Harness<'_, OctantApp>, x: f32) -> i64 {
    let canvas = rect(harness, OVERVIEW_LABEL);
    let (start, end) = extent(harness);
    let share = f64::from((x - canvas.left()) / canvas.width());
    start + nanos(share * (end - start) as f64)
}

/// `value` rounded to whole nanoseconds.
#[allow(clippy::cast_possible_truncation)]
fn nanos(value: f64) -> i64 {
    value.round() as i64
}

/// Presses at `from`, moves once to `to` and releases, with a frame after
/// each: one move, so one frame holds the whole delta.
fn drag(harness: &mut Harness<'_, OctantApp>, from: egui::Pos2, to: egui::Pos2) {
    harness.hover_at(from);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: from,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    harness.hover_at(to);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: to,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(2);
}

/// A press and a release at `pos`.
fn click(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
}

/// A harness with `names` recorded, each `late_ms` after the one before,
/// opened in one plot, and the visible range the middle half of the extent
/// so the brush has room on both sides.
fn opened(folder: &Folder, names: &[&str]) -> Harness<'static, OctantApp> {
    let mut harness = headless();
    let paths = names
        .iter()
        .enumerate()
        .map(|(index, name)| recording(folder, name, i64::try_from(index).unwrap() * 100, None))
        .collect();
    open_in_one_plot(&mut harness, paths);
    let (start, end) = extent(&harness);
    let span = end - start;
    harness.state_mut().state.apply(Intent::SetVisibleRange(
        Timestamp::from_nanos(start + span / 4)..=Timestamp::from_nanos(start + span / 4 * 3),
    ));
    harness.run();
    harness
}

#[test]
fn the_canvas_the_brush_and_its_edges_have_names() {
    let folder = Folder::new("overview-names");
    let harness = opened(&folder, &["a"]);
    for label in [
        OVERVIEW_LABEL,
        BRUSH_LABEL,
        BRUSH_START_LABEL,
        BRUSH_END_LABEL,
    ] {
        assert!(harness.query_by_label(label).is_some(), "{label}");
    }
    // The brush lies inside the canvas, and the edges at its sides.
    let (canvas, brush) = (rect(&harness, OVERVIEW_LABEL), rect(&harness, BRUSH_LABEL));
    assert!(canvas.contains_rect(brush));
    let start = rect(&harness, BRUSH_START_LABEL);
    let end = rect(&harness, BRUSH_END_LABEL);
    assert!((start.center().x - brush.left()).abs() < 1.0);
    assert!((end.center().x - brush.right()).abs() < 1.0);
}

#[test]
fn a_drag_of_the_brush_is_the_pan_of_a_plot() {
    let folder = Folder::new("overview-pan");
    let mut harness = opened(&folder, &["a", "b"]);
    let before = visible(&harness);
    let brush = rect(&harness, BRUSH_LABEL);
    let canvas = rect(&harness, OVERVIEW_LABEL);
    let d = 37.0_f32;
    drag(
        &mut harness,
        brush.center(),
        brush.center() + egui::vec2(d, 0.0),
    );
    let dragged = visible(&harness);
    // The same shift as a plot's pan of that many nanoseconds, in a state
    // that never saw the brush.
    let (start, end) = extent(&harness);
    let shift = nanos(f64::from(d) / f64::from(canvas.width()) * (end - start) as f64);
    let mut other = opened(&folder, &["a", "b"]);
    assert_eq!(visible(&other), before);
    other.state_mut().state.apply(Intent::Pan {
        view: ViewId(1),
        shift,
    });
    other.run();
    assert_eq!(
        dragged,
        visible(&other),
        "the brush asked for the plot's pan"
    );
    assert!(dragged.0 > before.0, "later: the range went right");
    assert_eq!(dragged.1 - dragged.0, before.1 - before.0, "the span stays");
}

#[test]
fn the_edges_change_the_range_and_the_empty_canvas_draws_a_new_one() {
    let folder = Folder::new("overview-edges");
    let mut harness = opened(&folder, &["a"]);
    let (_, before_end) = visible(&harness);
    // The left edge, dragged left.
    let handle = rect(&harness, BRUSH_START_LABEL).center();
    let to = handle + egui::vec2(-40.0, 0.0);
    drag(&mut harness, handle, to);
    let (start, end) = visible(&harness);
    assert!((start - time_at(&harness, to.x)).abs() < 1_000, "{start}");
    assert_eq!(end, before_end, "the other edge stays");
    // The right edge, dragged left.
    let handle = rect(&harness, BRUSH_END_LABEL).center();
    let to = handle + egui::vec2(-30.0, 0.0);
    drag(&mut harness, handle, to);
    let (_, end) = visible(&harness);
    assert!((end - time_at(&harness, to.x)).abs() < 1_000, "{end}");
    // Empty canvas: right of the brush.
    let canvas = rect(&harness, OVERVIEW_LABEL);
    let brush = rect(&harness, BRUSH_LABEL);
    let y = canvas.center().y;
    let from = egui::pos2(brush.right() + 40.0, y);
    let to = egui::pos2(brush.right() + 90.0, y);
    assert!(canvas.contains(to));
    drag(&mut harness, from, to);
    let (start, end) = visible(&harness);
    assert!((start - time_at(&harness, from.x)).abs() < 1_000, "{start}");
    assert!((end - time_at(&harness, to.x)).abs() < 1_000, "{end}");
    // And the other way round.
    let (from, to) = (to, from);
    drag(&mut harness, from, to);
    let (start, end) = visible(&harness);
    assert!(start < end);
    assert!((start - time_at(&harness, to.x)).abs() < 1_000);
}

#[test]
fn a_click_sets_cursor_a_and_a_click_on_an_event_centres_on_it() {
    let folder = Folder::new("overview-click");
    let mut harness = opened(&folder, &["a"]);
    let canvas = rect(&harness, OVERVIEW_LABEL);
    let brush = rect(&harness, BRUSH_LABEL);
    // A click on the empty canvas.
    let spot = egui::pos2(brush.right() + 60.0, canvas.center().y);
    click(&mut harness, spot);
    let a = harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(CursorId::A)
        .unwrap()
        .as_nanos();
    assert!((a - time_at(&harness, spot.x)).abs() < 1_000);
    // An event, then a click on its tick.
    let (start, end) = extent(&harness);
    let at = Timestamp::from_nanos(start + (end - start) / 2);
    let event = Event::new(at, "pressure up").unwrap();
    harness.state_mut().state.apply(Intent::AddEvent {
        source: "a".to_owned(),
        event,
    });
    harness.run();
    // The tick is a line in the source's lane, at the middle of the canvas.
    let lane = rect(&harness, &format!("{OPEN_PREFIX}a.octrec"));
    let tick = egui::pos2(canvas.center().x, lane.center().y);
    click(&mut harness, tick);
    let a = harness
        .state()
        .state
        .cursors_for(ViewId(1))
        .get(CursorId::A)
        .unwrap();
    assert_eq!(a, at, "cursor A goes to the event");
    let (low, high) = visible(&harness);
    assert!(
        (low.midpoint(high) - at.as_nanos()).abs() < 1_000,
        "the window is centred on it"
    );
}

#[test]
fn there_is_a_lane_for_each_source_and_the_derived_one_and_it_opens() {
    let folder = Folder::new("overview-lanes");
    let mut harness = opened(&folder, &["a", "b"]);
    harness.state_mut().state.apply(Intent::Compare {
        a: "a".to_owned(),
        b: "b".to_owned(),
    });
    super::step_until(&mut harness, "the difference", |app| {
        app.state.differences_running() == 0 && !app.state.differences().is_empty()
    });
    harness.run();
    let opening =
        |harness: &Harness<'_, OctantApp>| harness.query_all_by_label_contains(OPEN_PREFIX).count();
    assert_eq!(
        opening(&harness),
        3,
        "a, b and {DERIVED}: a lane for each source"
    );
    assert!(harness.query_by_label_contains(CLOSE_PREFIX).is_none());
    // Open a: its two channels have thin lanes under it.
    harness
        .get_by_label(&format!("{OPEN_PREFIX}a.octrec"))
        .click();
    harness.run();
    assert!(harness
        .query_by_label(&format!("{CLOSE_PREFIX}a.octrec"))
        .is_some());
    assert_eq!(opening(&harness), 2);
    harness
        .get_by_label(&format!("{CLOSE_PREFIX}a.octrec"))
        .click();
    harness.run();
    assert_eq!(opening(&harness), 3);
}

/// Whether `lane` (a name in the gutter, left of the canvas) is as high as
/// the canvas lets a row be.
fn in_rows(canvas: egui::Rect, lane: egui::Rect) -> bool {
    lane.top() >= canvas.top() && lane.bottom() <= canvas.bottom()
}

#[test]
fn the_lanes_scroll_past_four_sources() {
    let folder = Folder::new("overview-scroll");
    let names = ["a", "b", "c", "d", "e", "f", "g", "h", "i", "j", "k", "l"];
    let mut harness = opened(&folder, &names);
    let canvas = rect(&harness, OVERVIEW_LABEL);
    let first = harness
        .get_by_label(&format!("{OPEN_PREFIX}a.octrec"))
        .rect();
    assert!(
        first.bottom() <= canvas.bottom(),
        "the first lane is in view"
    );
    let lane = format!("{OPEN_PREFIX}l.octrec");
    assert!(
        harness
            .query_by_label(&lane)
            .is_none_or(|node| !in_rows(canvas, node.rect())),
        "the twelfth lane is below the canvas at first"
    );
    harness.event(egui::Event::PointerMoved(canvas.center()));
    harness.run();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, -2000.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(30);
    let last = harness.get_by_label(&lane).rect();
    assert!(
        in_rows(canvas, last),
        "the last lane {last:?} is in the canvas {canvas:?} once scrolled"
    );
    // Four fit without scrolling.
    let harness = opened(&folder, &["a", "b", "c", "d"]);
    let canvas = rect(&harness, OVERVIEW_LABEL);
    let fourth = harness
        .get_by_label(&format!("{OPEN_PREFIX}d.octrec"))
        .rect();
    assert!(in_rows(canvas, fourth), "{fourth:?} in {canvas:?}");
}

/// The shapes the overview paints in one frame of a state that holds one
/// source of `samples` samples spanning 100 s.
fn shapes_for(samples: usize) -> usize {
    use crate::state::{LoadEvent, LoadId, Source};
    use octant_origin::column::Column;
    use octant_origin::{Channel, ChannelData, ChannelId};
    let mut harness = headless();
    let step = 100_000_000_000_i64 / i64::try_from(samples).unwrap();
    let times: Column<Timestamp> = Column::from_vec(
        (0..samples)
            .map(|n| Timestamp::from_nanos(START + i64::try_from(n).unwrap_or(0) * step))
            .collect(),
    );
    let values: Vec<f64> = (0..samples).map(|n| (n % 977) as f64).collect();
    let channel = Channel::with_shared_times(
        ChannelId::parse("big/x").unwrap(),
        times,
        ChannelData::Float(values),
    )
    .unwrap();
    let facts = crate::state::RecordingFacts {
        device: None,
        source: "probe".to_owned(),
        description: String::new(),
        version: String::new(),
        started: 0,
        connections: 1,
        ended_cleanly: true,
        tail: 0,
        lost: 0,
        out_of_order: 0,
        rejected: 0,
        left_out_channels: 0,
    };
    let source = Source::from_recording(
        "big".to_owned(),
        "big.octrec".to_owned(),
        PathBuf::from("/data/big.octrec"),
        0,
        vec![channel],
        facts,
    );
    harness.state_mut().state.receive(LoadEvent::Started {
        id: LoadId(1),
        name: "big".to_owned(),
        file: "big.octrec".to_owned(),
        path: PathBuf::from("/data/big.octrec"),
    });
    harness.state_mut().state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source)),
    });
    harness.run();
    drawn::take();
    harness.step();
    drawn::take()
}

#[test]
fn a_frame_paints_no_more_shapes_for_ten_million_samples_than_for_ten() {
    let few = shapes_for(10);
    let many = shapes_for(10_000_000);
    println!("overview shapes: {few} for 10 samples, {many} for 10 000 000");
    assert!(few > 0, "the overview painted something");
    assert!(many <= few, "{many} shapes for 10 M samples, {few} for 10");
}
