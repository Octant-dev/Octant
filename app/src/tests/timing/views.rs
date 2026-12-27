//! # View Probes
//!
//! How long the views take to draw much data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/timing/views.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `lanes_frame_time_with_a_million_transitions` | `#[test]` | a file with a transition of an on/off and a state channel on every row, in lanes, of 2 000, 200 000 and 1 000 000 rows: at most 5 ms a frame at a million |
//! | `wide_file_frame_time` | `#[test]` | a file of 100 to 4 000 same-unit columns: at most 16.7 ms a frame at 4 000; at 2 000 the Sources panel costs at most 3 ms, and one empty plot with Sources shown at most 5 ms |
//! | `two_thousand_events_frame_time` | `#[test]` | 2 000 events in one plot: at most 16 ms a frame |
//! | `probe_the_difference_of_two_ten_million_sample_channels` | `#[test]` | the time a worker is busy with a difference. Numbers only |
//! | `probe_the_measurement_table_over_eight_channels_of_ten_million_samples` | `#[test]` | frames with the cursors a second apart, across everything, and without the table. Numbers only |
//! | `a_table_over_four_channels_of_ten_million_rows_scrolls_within_a_frame` | `#[test]` | the longest of the first frames, of 100 pages down, of a jump to the end and of a drag of the scrollbar across: under 16 ms |
//! | `an_xy_view_of_ten_million_pairs_draws_a_density_without_a_long_frame` | `#[test]` | the longest frame and the time to the whole density, for the first picture and for a pan by a tenth: no frame of 16 ms |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::state`], the views of [`crate::ui`]; the helpers of [`super`] |
//! | Used by | `cargo test -- --ignored` in release mode |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::views::{TableView, XyView};
use crate::state::Place;
use crate::tests::arrange::{add, hide, place_cursors, show};
use crate::tests::events::{event, recording_with_events};
use crate::tests::{gather_in_one_plot, headless, open_in_one_plot, to_lanes};
use crate::ui::views::table::TABLE_LABEL;
use crate::ui::views::xy::seen::SHOWN;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use octant_origin::compute;
use std::fmt::Display;

/// Opens `path` in a window, everything in one plot.
fn opened(path: PathBuf) -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open(&mut harness, path);
    gather_in_one_plot(&mut harness);
    harness
}

/// The ids of every channel that is open.
fn every_channel(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    let sources = harness.state().state.sources();
    let channels = sources.iter().flat_map(|source| &source.channels);
    channels.map(|channel| channel.id().to_string()).collect()
}

/// Shows the channels `ids` in a new view of `kind`, in a tab over the plot.
fn show_in(harness: &mut Harness<'_, OctantApp>, kind: ViewKind, ids: &[impl Display]) {
    let view = add(harness, Place::Tab(ViewId(1)), kind);
    show(harness, view, ids);
}

#[test]
#[ignore = "timing: run in release mode"]
fn lanes_frame_time_with_a_million_transitions() {
    let mut last = 0.0;
    for rows in [2_000, 200_000, 1_000_000] {
        let folder = Folder::new(&format!("transitions-{rows}"));
        let header = "time_s,flag,mode,value";
        let path = write_rows(&folder, "busy.csv", header, rows, |out, row| {
            let mode = ["IDLE", "RUN", "HOLD", "SAFE"][row % 4];
            write!(out, "{row},{},{mode},{}", row % 2 == 0, row % 10)
        });
        let mut harness = opened(path);
        to_lanes(&mut harness);
        last = frames(&mut harness);
        println!("{rows} rows: {last:.2} ms a frame");
    }
    assert!(last <= 5.0, "{last:.2} ms a frame at a million rows");
}

/// Opens a file of `columns` same-unit columns of 200 rows as it is.
fn wide_file(columns: usize) -> Harness<'static, OctantApp> {
    let folder = Folder::new(&format!("wide-{columns}"));
    let names: Vec<String> = (0..columns).map(|c| format!("c{c} [bar]")).collect();
    let header = format!("time_s,{}", names.join(","));
    let path = write_rows(&folder, "wide.csv", &header, 200, |out, row| {
        write!(out, "{row}")?;
        (0..columns).try_for_each(|column| write!(out, ",{}", (row + column) % 17))
    });
    let mut harness = headless_choosing(Vec::new());
    open(&mut harness, path);
    harness
}

#[test]
#[ignore = "timing: run in release mode"]
fn wide_file_frame_time() {
    let mut last = 0.0;
    for columns in [100, 1_000, 2_000, 4_000] {
        last = frames(&mut wide_file(columns));
        println!("{columns} columns: {last:.2} ms a frame");
    }
    assert!(last <= 16.7, "{last:.2} ms a frame with 4 000 columns");
    let mut harness = wide_file(2_000);
    let shown = frames(&mut harness);
    harness.state_mut().ui_state.panels.sources = false;
    harness.run();
    let hidden = frames(&mut harness);
    harness.state_mut().ui_state.panels.sources = true;
    // The file opens as many plots on many pages: one plot, then nothing in it.
    gather_in_one_plot(&mut harness);
    let ids = every_channel(&harness);
    hide(&mut harness, ViewId(1), &ids);
    harness.run();
    let emptied = frames(&mut harness);
    let panel = shown - hidden;
    println!(
        "2000 columns: Sources shown {shown:.2} ms, hidden {hidden:.2} ms (difference {panel:.2}); one empty plot with Sources shown {emptied:.2} ms"
    );
    assert!(panel <= 3.0, "Sources cost {panel:.2} ms");
    assert!(emptied <= 5.0, "an empty plot takes {emptied:.2} ms");
}

#[test]
#[ignore = "timing: run in release mode"]
fn two_thousand_events_frame_time() {
    let folder = Folder::new("events-many-timing");
    let events: Vec<_> = (0..2_000)
        .map(|index| event(index * 3 / 10, &format!("e{index}")))
        .collect();
    let data = recording_with_events(&folder, "run", &events);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![data]);
    // Warm up, then time the frames.
    harness.run();
    let took = frames(&mut harness);
    println!("2 000 events: {took:.2} ms a frame");
    assert!(took < 16.0, "a frame took {took:.2} ms");
}

/// The difference of two channels of 10 million samples, `b` shown a little
/// later and with a gap, on one thread: the time the worker is busy, which
/// the frame never waits for.
#[test]
#[ignore = "a timing probe: run in release with --ignored --nocapture"]
fn probe_the_difference_of_two_ten_million_sample_channels() {
    let samples = probe_rows(10_000_000);
    let channel = |name: &str, skip: bool| {
        let numbers = (0..samples).filter(|n| !skip || n % 1_000_003 != 0);
        let sample = |n| (time_of(n, 10_000_000), (n % 977) as f64);
        Channel::float(ChannelId::parse(name).unwrap(), numbers.map(sample))
    };
    let (a, b) = (channel("a/x", false), channel("b/x", true));
    let _ = b.gaps();
    let mut values = 0;
    let took = milliseconds(|| values = compute::difference(&a, &b, 3_000_000).len());
    println!("difference of {samples} samples: {took:.0} ms ({values} values)");
    assert_eq!(values, samples);
}

/// A plot of 8 channels of 10 million samples with the cursors 1 s apart and
/// then across everything: the frame time with the measurement table, and
/// without it for comparison. The table is worked out from `compute` each
/// frame, with no cache.
#[test]
#[ignore = "a timing probe: run in release with --ignored --nocapture"]
fn probe_the_measurement_table_over_eight_channels_of_ten_million_samples() {
    let rows = probe_rows(10_000_000);
    let mut harness = headless();
    open_big(&mut harness, 8, rows, 1_000_000);
    gather_in_one_plot(&mut harness);
    println!("without the table: {:.2} ms a frame", frames(&mut harness));
    let all = rows as u64;
    for (label, from, to) in [
        ("1 s apart", all / 2, all / 2 + 1_000),
        ("across everything", 0, all),
    ] {
        place_cursors(&mut harness, ViewId(1), from, to);
        harness.run();
        let drawn = harness.query_by_label("Samples").is_some();
        assert!(drawn, "the table is drawn");
        println!("cursors {label}: {:.2} ms a frame", frames(&mut harness));
    }
}

/// Writes `rows` rows ten milliseconds apart of four integer channels, and
/// returns the path.
fn write_table_file(folder: &Folder, rows: usize) -> PathBuf {
    let path = write_rows(folder, "table.csv", "time_ms,a,b,c,d", rows, |out, row| {
        let (a, b, c, d) = (row % 1_000, row % 977, row % 7, row % 11);
        write!(out, "{},{a},{b},{c},{d}", row * 10)
    });
    println!(
        "{rows} rows of 4 channels, {:.0} MiB; {}",
        mib(&path),
        peak()
    );
    path
}

/// Does `act` before each of `count` frames, prints the longest of them under
/// `label`, and returns it in milliseconds.
fn longest_of(
    harness: &mut Harness<'_, OctantApp>,
    label: &str,
    count: usize,
    act: impl Fn(&mut Harness<'_, OctantApp>, usize),
) -> f64 {
    let times = (0..count).map(|frame| {
        milliseconds(|| {
            act(harness, frame);
            harness.step();
        })
    });
    let longest = Times(times.collect()).longest();
    println!("{label}: longest frame {longest:.2} ms");
    longest
}

#[test]
#[ignore = "probe: run in release mode"]
fn a_table_over_four_channels_of_ten_million_rows_scrolls_within_a_frame() {
    let folder = Folder::new("table-probe");
    let path = write_table_file(&folder, probe_rows(10_000_000));
    let mut harness = opened(path);
    let ids = every_channel(&harness);
    show_in(&mut harness, ViewKind::Table(TableView::default()), &ids);
    // The first frames build the table over the index.
    let first = longest_of(&mut harness, "first frames", 3, |_, _| {});
    let body = harness.get_by_label(TABLE_LABEL).rect();
    harness.hover_at(body.center());
    harness.step();
    let pages = longest_of(&mut harness, "100 pages down", 100, |harness, _| {
        harness.key_press(egui::Key::PageDown);
    });
    let jump = longest_of(&mut harness, "jump to the end", 3, |harness, frame| {
        if frame == 0 {
            harness.key_press(egui::Key::End);
        }
    });
    // Drag the scrollbar from the top of its track to the bottom.
    let at = |share: f32| {
        let (top, bottom) = (body.top() + 14.0, body.bottom() - 14.0);
        egui::pos2(body.right() + 6.0, top + (bottom - top) * share)
    };
    harness.hover_at(at(0.0));
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: at(0.0),
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    let drag = longest_of(
        &mut harness,
        "drag the scrollbar across",
        60,
        |harness, n| {
            harness.hover_at(at(n as f32 / 59.0));
        },
    );
    let longest = Times(vec![first, pages, jump, drag]).longest();
    println!("longest of all: {longest:.2} ms; {}", peak());
    assert!(longest < 16.0, "a table frame took {longest:.2} ms");
}

/// An XY view over two channels of ten million rows: the first picture and a
/// pan. The pairs are walked a few milliseconds a frame, so no frame is long;
/// what the view takes in all to have every pair counted is printed too.
#[test]
#[ignore = "probe: run in release mode"]
fn an_xy_view_of_ten_million_pairs_draws_a_density_without_a_long_frame() {
    /// Draws frames until all of the `wanted` pairs are counted, and returns
    /// the longest in milliseconds.
    fn walk(harness: &mut Harness<'_, OctantApp>, label: &str, wanted: u64) -> f64 {
        let begun = Instant::now();
        let mut times = Times::default();
        let counted = || {
            SHOWN.with_borrow(|shown| shown.as_ref().is_some_and(|it| it.columns[0].0 == wanted))
        };
        loop {
            times.0.push(milliseconds(|| harness.step()));
            if counted() {
                break;
            }
            let limit = Duration::from_secs(600);
            assert!(begun.elapsed() < limit, "the pairs were never all counted");
        }
        println!(
            "{label}: longest frame {:.2} ms, every pair counted after {:.2} s; {}",
            times.longest(),
            begun.elapsed().as_secs_f64(),
            peak()
        );
        times.longest()
    }
    let rows = probe_rows(10_000_000);
    let folder = Folder::new("xy-probe");
    let mut harness = opened(write_table_file(&folder, rows));
    let channels = ["table/a", "table/b"];
    show_in(&mut harness, ViewKind::Xy(XyView::default()), &channels);
    let rows = rows as u64;
    let first = walk(&mut harness, "first picture", rows);
    let state = &mut harness.state_mut().state;
    let (start, end) = state.time().unwrap().extent().clone().into_inner();
    let tenth = (end.as_nanos() - start.as_nanos()) / 10;
    let start = Timestamp::from_nanos(start.as_nanos() + tenth);
    state.apply(Intent::SetVisibleRange(start..=end));
    let pan = walk(&mut harness, "a pan of a tenth", rows - rows / 10);
    let longest = first.max(pan);
    assert!(longest < 16.0, "an XY frame took {longest:.2} ms");
}
