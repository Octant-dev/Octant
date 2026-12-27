//! # Timeline Overview Tests
//!
//! The overview's parts without a window: what a lane has in each pixel
//! column (data, gaps, nothing), the runs those make, the offset that moves a
//! lane, the ranges a drag of the brush asks for, and the height that keeps
//! four lanes.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/overview/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the overview) |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

/// Seconds as a time.
fn at(seconds: i64) -> Timestamp {
    Timestamp::from_nanos(seconds * 1_000_000_000)
}

/// A scale of `0..=100 s` over 100 columns from x 0: a second a column.
fn scale() -> TimeScale {
    TimeScale::new(at(0)..=at(100), egui::Rangef::new(0.0, 100.0))
}

/// Half a second after `seconds`: samples a column's middle from its edges,
/// where a float's rounding would decide.
fn half(seconds: i64) -> Timestamp {
    Timestamp::from_nanos(seconds * 1_000_000_000 + 500_000_000)
}

/// The times 10.5, 11.5, ... 19.5 s and 40.5, ... 59.5 s, with the gap between.
fn times() -> Vec<Timestamp> {
    (10..20).chain(40..60).map(half).collect()
}

#[test]
fn a_lane_is_empty_outside_its_span_filled_inside_and_hatched_across_a_gap() {
    let times = times();
    let gaps = [(half(19), half(40))];
    let lane = Lane {
        columns: vec![(Samples::from(&times), &gaps)],
        offset_ns: 0,
    };
    let cells = classify(&lane, &scale(), 0.0, 100);
    assert!(cells[..9].iter().all(|cell| *cell == Cell::Empty));
    assert!(cells[10..19].iter().all(|cell| *cell == Cell::Filled));
    assert!(cells[20..39].iter().all(|cell| *cell == Cell::Gap));
    assert!(cells[41..59].iter().all(|cell| *cell == Cell::Filled));
    assert!(cells[61..].iter().all(|cell| *cell == Cell::Empty));
    assert_eq!(
        runs(&cells)
            .iter()
            .map(|run| (run.from, run.to, run.cell))
            .collect::<Vec<_>>()
            .len(),
        3,
        "a run for the first stretch, the gap and the second stretch"
    );
}

#[test]
fn a_gap_narrower_than_a_column_is_not_hatched() {
    let times: Vec<Timestamp> = [10, 11, 12, 40, 41].into_iter().map(at).collect();
    // Half a second wide, on a scale of a second a column.
    let gaps = [(at(12), Timestamp::from_nanos(12_500_000_000))];
    let lane = Lane {
        columns: vec![(Samples::from(&times), &gaps)],
        offset_ns: 0,
    };
    let cells = classify(&lane, &scale(), 0.0, 100);
    assert!(cells.iter().all(|cell| *cell != Cell::Gap));
}

#[test]
fn a_lane_with_a_column_that_has_data_is_not_hatched_by_the_gap_of_another() {
    let (a, b) = (times(), (0..100).map(at).collect::<Vec<_>>());
    let gaps = [(half(19), half(40))];
    let lane = Lane {
        columns: vec![(Samples::from(&a), &gaps), (Samples::from(&b), &[])],
        offset_ns: 0,
    };
    let cells = classify(&lane, &scale(), 0.0, 100);
    assert!(cells[20..39].iter().all(|cell| *cell == Cell::Filled));
}

#[test]
fn an_offset_moves_a_lane_by_that_much_of_the_ruler() {
    let times = times();
    let gaps: [(Timestamp, Timestamp); 0] = [];
    let first_filled = |offset_ns: i64| {
        let lane = Lane {
            columns: vec![(Samples::from(&times), &gaps)],
            offset_ns,
        };
        runs(&classify(&lane, &scale(), 0.0, 100))
            .iter()
            .find(|run| run.cell == Cell::Filled)
            .map(|run| run.from)
            .unwrap()
    };
    // A second a column: +25 s is 25 columns.
    assert_eq!(first_filled(25_000_000_000) - first_filled(0), 25);
    assert_eq!(first_filled(0) - first_filled(-5_000_000_000), 5);
}

#[test]
fn runs_join_the_columns_that_agree_and_leave_the_empty_out() {
    use Cell::{Empty, Filled, Gap};
    let found = runs(&[Empty, Filled, Filled, Gap, Gap, Gap, Filled, Empty]);
    assert_eq!(
        found,
        [
            Run {
                from: 1,
                to: 3,
                cell: Filled
            },
            Run {
                from: 3,
                to: 6,
                cell: Gap
            },
            Run {
                from: 6,
                to: 7,
                cell: Filled
            },
        ]
    );
    assert!(runs(&[]).is_empty());
    assert!(runs(&[Empty, Empty]).is_empty());
}

#[test]
fn a_lane_is_worked_out_from_its_columns_never_its_samples() {
    // 10 million samples and 10: the same cells, the same work.
    let many: Vec<Timestamp> = (0..10_000_000)
        .map(|n| Timestamp::from_nanos(n * 10_000))
        .collect();
    let few: Vec<Timestamp> = (0..10)
        .map(|n| Timestamp::from_nanos(n * 11_111_111))
        .collect();
    let gaps: [(Timestamp, Timestamp); 0] = [];
    let scale = TimeScale::new(
        Timestamp::from_nanos(0)..=Timestamp::from_nanos(100_000_000),
        egui::Rangef::new(0.0, 500.0),
    );
    let of = |times: &[Timestamp]| {
        runs(&classify(
            &Lane {
                columns: vec![(Samples::from(times), &gaps)],
                offset_ns: 0,
            },
            &scale,
            0.0,
            500,
        ))
    };
    assert_eq!(of(&many).len(), 1);
    assert_eq!(of(&few).len(), 1);
}

/// A window of `0..=100 s` showing `from..=to`.
fn window(from: i64, to: i64) -> TimeWindow {
    let mut window = TimeWindow::new(at(0)..=at(100));
    window.set_visible(at(from)..=at(to));
    window
}

#[test]
fn the_middle_of_the_brush_pans_as_the_window_does() {
    let window = window(20, 30);
    let shift = 7_000_000_000;
    let asked = brush_range(&window, Drag::Body, at(20), shift).unwrap();
    let mut panned = window.clone();
    panned.pan(shift);
    assert_eq!(&asked, panned.visible());
    assert_eq!(asked, at(27)..=at(37));
    // At the end of the extent the span stays.
    let asked = brush_range(&window, Drag::Body, at(20), 500_000_000_000).unwrap();
    assert_eq!(
        asked.end().duration_since(*asked.start()),
        std::time::Duration::from_secs(10)
    );
    assert_eq!(*asked.end(), at(100));
}

#[test]
fn an_edge_moves_one_end_and_pushes_the_other_when_they_cross() {
    let window = window(20, 30);
    assert_eq!(
        brush_range(&window, Drag::Start, at(25), 0).unwrap(),
        at(25)..=at(30)
    );
    assert_eq!(
        brush_range(&window, Drag::End, at(50), 0).unwrap(),
        at(20)..=at(50)
    );
    // The start dragged past the end carries the end along; then the range
    // is as short as it may be, or nothing.
    let crossed = brush_range(&window, Drag::Start, at(60), 0);
    assert!(crossed.is_none_or(|range| range.start() <= range.end()));
    // Both edges stay in the extent.
    assert_eq!(
        brush_range(&window, Drag::End, at(500), 0).unwrap(),
        at(20)..=at(100)
    );
    assert_eq!(
        brush_range(&window, Drag::Start, at(-5), 0).unwrap(),
        at(0)..=at(30)
    );
}

#[test]
fn a_drag_on_the_empty_canvas_draws_a_range_either_way() {
    let window = window(20, 30);
    assert_eq!(
        brush_range(&window, Drag::New(at(60)), at(70), 0).unwrap(),
        at(60)..=at(70)
    );
    assert_eq!(
        brush_range(&window, Drag::New(at(70)), at(60), 0).unwrap(),
        at(60)..=at(70)
    );
    // No span, no range.
    assert!(brush_range(&window, Drag::New(at(60)), at(60), 0).is_none());
}

#[test]
fn the_canvas_keeps_a_lane_for_each_of_four_sources() {
    assert!(min_height() >= RULER_HEIGHT + 4.0 * (LANE_HEIGHT + LANE_GAP));
}

#[test]
fn a_lane_moved_past_an_edge_of_the_canvas_is_clipped_there() {
    let times = times();
    let gaps: [(Timestamp, Timestamp); 0] = [];
    let cells = |offset_ns: i64| {
        let lane = Lane {
            columns: vec![(Samples::from(&times), &gaps)],
            offset_ns,
        };
        classify(&lane, &scale(), 0.0, 100)
    };
    // Wholly past the right end (the data is at 10 to 60 s, the scale ends at
    // 100 s) or the left end: no column holds it, and there are 100 columns.
    for offset in [1_000_000_000_000, -1_000_000_000_000] {
        let cells = cells(offset);
        assert_eq!(cells.len(), 100);
        assert!(cells.iter().all(|cell| *cell == Cell::Empty), "{offset}");
    }
    // Partly past the right end: filled up to the last column and no further.
    let right = cells(70_000_000_000);
    assert_eq!(right.len(), 100);
    assert_eq!(right[99], Cell::Filled, "to the edge");
    assert_eq!(right[79], Cell::Empty, "10 s plus 70 s is the first");
    assert!(right[80..].iter().all(|cell| *cell != Cell::Empty));
    // Partly past the left end.
    let left = cells(-30_000_000_000);
    assert_eq!(left.len(), 100);
    assert_eq!(left[0], Cell::Filled, "from the edge");
    assert!(left.iter().filter(|cell| **cell == Cell::Filled).count() < 100);
    // The runs a clipped lane draws never leave the canvas.
    for run in runs(&right).iter().chain(runs(&left).iter()) {
        assert!(run.from <= run.to && run.to <= 100, "{run:?}");
    }
}

/// A source of the channels `a` and `b`, which started on one time column of
/// two chunks and a few samples: `a` has then been appended to alone, as two
/// channels fed apart are.
#[allow(clippy::cast_possible_wrap, reason = "test sizes are small")]
fn source_of_two_clones(extra_for_a: usize, extra_for_b: usize) -> Source {
    use octant_origin::column::{Column, CHUNK};
    use octant_origin::{ChannelData, ChannelId};
    let start = Column::from_vec(
        (0..2 * CHUNK as i64 + 5)
            .map(Timestamp::from_nanos)
            .collect::<Vec<_>>(),
    );
    let values = || ChannelData::Float(vec![1.0; 2 * CHUNK + 5]);
    let mut channels = Vec::new();
    for (name, extra) in [("a", extra_for_a), ("b", extra_for_b)] {
        let mut channel = Channel::with_shared_times(
            ChannelId::parse(&format!("s/{name}")).unwrap(),
            start.clone(),
            values(),
        )
        .unwrap();
        let from = 2 * CHUNK as i64 + 5;
        let times: Vec<Timestamp> = (from..from + extra as i64)
            .map(Timestamp::from_nanos)
            .collect();
        channel
            .append(&times, ChannelData::Float(vec![2.0; extra]))
            .unwrap();
        channels.push(channel);
    }
    let facts = crate::state::RecordingFacts {
        device: None,
        source: "s".to_owned(),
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
    Source::from_recording(
        "s".to_owned(),
        "s.octrec".to_owned(),
        std::path::PathBuf::from("/data/s.octrec"),
        0,
        channels,
        facts,
    )
}

#[test]
fn a_lane_keeps_the_time_columns_of_channels_that_went_on_apart() {
    // Equal lengths, equal samples, different storage after the first chunk
    // that was written to: both columns are kept (the first chunk is shared,
    // which is all the old check looked at); and different lengths too.
    for (a, b) in [(CHUNK_AND_A_BIT, CHUNK_AND_A_BIT), (CHUNK_AND_A_BIT, 7)] {
        let source = source_of_two_clones(a, b);
        assert_eq!(Lane::of_source(&source).columns.len(), 2, "{a} and {b}");
    }
    // Two channels still on the one column are one.
    let together = source_of_two_clones(0, 0);
    assert_eq!(Lane::of_source(&together).columns.len(), 1);
}

/// Samples appended, enough to open a fourth chunk.
const CHUNK_AND_A_BIT: usize = 8_192 + 9;

#[test]
fn a_lane_draws_the_first_number_channel_the_active_view_shows() {
    use crate::state::source::tests::source;
    use crate::state::{LoadEvent, LoadId};
    let mut state = AppState::default();
    state.receive(LoadEvent::Started {
        id: LoadId(1),
        name: "a".to_owned(),
        file: "a.csv".to_owned(),
        path: std::path::PathBuf::from("/a.csv"),
    });
    state.receive(LoadEvent::Finished {
        id: LoadId(1),
        result: Ok(Box::new(source(
            "a",
            "time,on,x,y\n0,true,1,2\n1,false,3,4\n",
        ))),
    });
    let label = |state: &AppState| {
        outlined(state, &state.sources()[0]).map(|channel| channel.label().to_owned())
    };
    let view = state.views().active().id;
    let shown: Vec<_> = state.views().active().kind.channels().unwrap().to_vec();
    for channel in shown {
        state.apply(Intent::SetChannelInView {
            view,
            channel,
            shown: false,
        });
    }
    assert_eq!(state.views().active().id, view);
    assert_eq!(label(&state).as_deref(), Some("x"), "the source's first");
    state.apply(Intent::SetChannelInView {
        view,
        channel: octant_origin::ChannelId::parse("a/y").unwrap(),
        shown: true,
    });
    assert_eq!(label(&state).as_deref(), Some("y"), "the one shown");
}

#[test]
fn a_lane_takes_the_free_height_within_its_limits() {
    let context = egui::Context::default();
    let state = AppState::default();
    // No source: the whole room, at most the largest lane.
    assert!((lane_height(&state, &context, 500.0) - LANE_MAX_HEIGHT).abs() < f32::EPSILON);
    assert!((lane_height(&state, &context, 10.0) - LANE_HEIGHT).abs() < f32::EPSILON);
    assert!((lane_height(&state, &context, 53.0) - 50.0).abs() < f32::EPSILON);
}

#[test]
fn every_label_of_the_ruler_is_whole_and_inside_it() {
    let ruler = egui::Rect::from_min_max(egui::pos2(100.0, 0.0), egui::pos2(512.0, 18.0));
    // The canvas, whose end is a tick, ends short of the ruler.
    let scale = TimeScale::new(at(0)..=at(10), egui::Rangef::new(100.0, 500.0));
    let context = egui::Context::default();
    let mut output = context.run_ui(egui::RawInput::default(), |ui| {
        let palette = theme::active_palette(ui.ctx());
        let pen = Pen::new(ui.painter().clone());
        draw_ruler(&pen, ruler, &scale, &window(0, 10), palette);
    });
    output.textures_delta.clear();
    let labels = output.shapes.iter().filter_map(|shape| match &shape.shape {
        egui::Shape::Text(text) => Some((text.galley.text(), text.visual_bounding_rect())),
        _ => None,
    });
    let labels: Vec<_> = labels.collect();
    assert_eq!(labels.last().unwrap().0, "10 s");
    for (text, rect) in &labels {
        assert!(
            rect.right() <= ruler.right(),
            "{text} ends at {}",
            rect.right()
        );
        assert!(
            rect.left() >= ruler.left(),
            "{text} begins at {}",
            rect.left()
        );
    }
    let apart = labels
        .windows(2)
        .all(|two| two[0].1.right() < two[1].1.left());
    assert!(apart, "no label runs into the next: {labels:?}");
}
