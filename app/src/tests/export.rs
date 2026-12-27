//! # Export Tests
//!
//! Exports each kind of source to CSV through the real app, then reads the
//! file back with the importer and compares channel by channel: ids, labels,
//! units, times and values.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/export.rs` | Tests | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_csv_source_exports_and_imports_back_equal` | test | the five-channel fixture, whole |
//! | `a_live_source_exports_what_it_holds_and_imports_back_equal` | test | injected live events, a source with units |
//! | `a_recording_source_exports_and_imports_back_equal` | test | an Octant recording opened, then exported |
//! | `the_visible_range_exports_only_its_rows` | test | the shared window narrowed, `visible: true` |
//! | `the_name_menu_exports_and_the_status_bar_and_a_notice_tell_it` | test | right click, the entry, the Save dialog, the notice |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_with_files`, `open_in_one_plot`, `fixture` from `app/src/tests/mod.rs`; `octant_origin::csv` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::write_recording;
use super::{fixture, headless_with_files, open_in_one_plot, step_until};
use crate::app::OctantApp;
use crate::files::Files;
use crate::requests::FileCommand;
use crate::state::app_state::testing::live::named_with_units;
use crate::state::{LiveEvent, LiveId, LiveKind};
use crate::tests::Folder;
use crate::ui::regions::source_explorer::menu::EXPORT_WHOLE;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::csv::{import, CsvOptions};
use octant_origin::ingest::ChannelSamples;
use octant_origin::ingest::Layout;
use octant_origin::{Channel, Timestamp, Value};
use std::path::PathBuf;
use std::time::Duration;

/// A window whose Export dialog answers `path`.
fn exporting_to(path: PathBuf) -> Harness<'static, OctantApp> {
    headless_with_files(move || {
        Files::with_picker(Box::new(|_| None))
            .with_export_picker(Box::new(move |_, _| Some(path.clone())))
    })
}

/// Steps frames until no export is running.
fn wait_for_the_export(harness: &mut Harness<'_, OctantApp>) {
    step_until(harness, "the export to end", |app| {
        app.state.exports().is_empty()
    });
}

/// Runs the export of the source `name` and waits for it.
fn export(harness: &mut Harness<'_, OctantApp>, name: &str, visible: bool) {
    let context = harness.ctx.clone();
    harness.state_mut().run_files(
        FileCommand::ExportCsv {
            source: name.to_owned(),
            visible,
        },
        &context,
    );
    wait_for_the_export(harness);
}

/// A value as a number, a label, or text, for comparing kinds a file does not
/// keep apart: a boolean is 0 or 1, an integer and a float are compared as
/// numbers.
#[derive(Debug, PartialEq)]
enum Plain {
    Number(u64),
    Text(String),
}

fn plain(channel: &Channel, index: usize) -> Plain {
    match channel.value(index).unwrap() {
        Value::Float(value) => Plain::Number(value.to_bits()),
        Value::Integer(value) => Plain::Number((value as f64).to_bits()),
        Value::Boolean(value) => Plain::Number(f64::from(u8::from(value)).to_bits()),
        Value::State { label, .. } | Value::Text(label) => Plain::Text(label.to_owned()),
    }
}

/// Asserts that the CSV at `path`, imported as `source`, holds the same
/// channels as `wanted`.
fn assert_the_same(path: &std::path::Path, source: &str, wanted: &[Channel]) {
    let bytes = std::fs::read(path).unwrap();
    let back = import(&bytes, &CsvOptions::new(source)).unwrap();
    assert_eq!(back.channels.len(), wanted.len(), "channels");
    for want in wanted {
        let got = back
            .channels
            .iter()
            .find(|channel| channel.id() == want.id())
            .unwrap_or_else(|| panic!("{} is not in the file", want.id()));
        assert_eq!(got.label(), want.label(), "{} label", want.id());
        assert_eq!(got.unit(), want.unit(), "{} unit", want.id());
        assert_eq!(got.times(), want.times(), "{} times", want.id());
        for index in 0..want.len() {
            assert_eq!(
                plain(got, index),
                plain(want, index),
                "{} at {index}",
                want.id()
            );
        }
    }
}

#[test]
fn a_csv_source_exports_and_imports_back_equal() {
    let folder = Folder::new("export-csv");
    let out = folder.0.join("out.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    let source = harness.state().state.sources()[0].clone();
    export(&mut harness, &source.name, false);
    assert_the_same(&out, &source.name, &source.channels);
    let notices = harness.state().state.notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.text.starts_with("Exported bench_run")),
        "{notices:?}"
    );
}

#[test]
fn a_live_source_exports_what_it_holds_and_imports_back_equal() {
    let folder = Folder::new("export-live");
    let out = folder.0.join("out.csv");
    let mut harness = exporting_to(out.clone());
    let id = LiveId(0);
    {
        let state = &mut harness.state_mut().state;
        let _ = state.receive_live(LiveEvent::Started {
            id,
            name: "sim".to_owned(),
            kind: LiveKind::Simulator,
            description: "sim".to_owned(),
        });
        let _ = state.receive_live(LiveEvent::Layout {
            id,
            layout: Layout {
                channels: named_with_units(&["lat", "load"], &[Some("ns"), Some("%")]),
                descriptions: None,
            },
        });
        let start = 1_780_000_000_000_000_000_i64;
        let times = |from: i64, count: i64| -> Vec<Timestamp> {
            (from..from + count)
                .map(|n| Timestamp::from_nanos(start + n * 10_000_000))
                .collect()
        };
        let _ = state.receive_live(LiveEvent::Samples {
            id,
            batches: vec![
                ChannelSamples {
                    channel: 0,
                    times: times(0, 300),
                    values: (0..300).map(|n| f64::from(n) * 0.1 + 1.0 / 3.0).collect(),
                },
                // The second channel has its own times, fewer of them.
                ChannelSamples {
                    channel: 1,
                    times: times(5, 100),
                    values: (0..100).map(|n| f64::from(n).sin()).collect(),
                },
            ],
        });
    }
    harness.run();
    let wanted = harness.state().state.sources()[0].channels.clone();
    export(&mut harness, "sim", false);
    assert_the_same(&out, "sim", &wanted);
}

#[test]
fn a_recording_source_exports_and_imports_back_equal() {
    let folder = Folder::new("export-octrec");
    let out = folder.0.join("out.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 500)]);
    let source = harness.state().state.sources()[0].clone();
    export(&mut harness, &source.name, false);
    assert_the_same(&out, &source.name, &source.channels);
}

#[test]
fn the_visible_range_exports_only_its_rows() {
    let folder = Folder::new("export-range");
    let out = folder.0.join("out.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 1_000)]);
    let extent = harness.state().state.time().unwrap().extent().clone();
    let from = *extent.start() + Duration::from_secs(2);
    let to = *extent.start() + Duration::from_secs(3);
    harness
        .state_mut()
        .state
        .apply(crate::state::Intent::SetVisibleRange(from..=to));
    export(&mut harness, "run", true);
    let text = std::fs::read_to_string(&out).unwrap();
    let rows: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(rows.len(), 101, "100 Hz over one second, both ends");
    let first: i64 = rows[0].split(',').next().unwrap().parse().unwrap();
    assert_eq!(first, from.as_nanos());
}

#[test]
fn the_visible_range_of_a_moved_source_exports_the_rows_it_shows() {
    let folder = Folder::new("export-moved");
    let out = folder.0.join("out.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 1_000)]);
    let start = *harness.state().state.time().unwrap().extent().start();
    let state = &mut harness.state_mut().state;
    state.apply(crate::state::Intent::SetOffset {
        source: "run".to_owned(),
        offset_ns: 2_000_000_000,
    });
    // As shown, 2 s to 3 s is the source's own 0 s to 1 s.
    let from = start + Duration::from_secs(2);
    state.apply(crate::state::Intent::SetVisibleRange(
        from..=start + Duration::from_secs(3),
    ));
    export(&mut harness, "run", true);
    let text = std::fs::read_to_string(&out).unwrap();
    let rows: Vec<&str> = text.lines().skip(1).collect();
    assert_eq!(rows.len(), 101);
    let first: i64 = rows[0].split(',').next().unwrap().parse().unwrap();
    assert_eq!(
        first,
        start.as_nanos(),
        "the file holds the source's own times"
    );
}

#[test]
fn the_name_menu_exports_and_the_status_bar_and_a_notice_tell_it() {
    let folder = Folder::new("export-menu");
    let out = folder.0.join("menu.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 200)]);
    harness.run();
    harness.get_by_label("run.octrec").click_secondary();
    harness.run();
    harness.get_by_label(EXPORT_WHOLE).click();
    wait_for_the_export(&mut harness);
    harness.run();
    assert!(out.exists(), "the file is there");
    let notices = harness.state().state.notices();
    assert!(
        notices
            .iter()
            .any(|notice| notice.text.contains("Exported run to")
                && notice.text.contains("menu.csv")),
        "{notices:?}"
    );
    assert_eq!(
        crate::ui::regions::status::pairs(&harness.state().state)[0].1,
        "Ready"
    );
}

#[test]
fn a_second_export_to_a_path_being_written_is_refused_with_a_notice() {
    let folder = Folder::new("export-twice");
    let out = folder.0.join("both.csv");
    let mut harness = exporting_to(out.clone());
    open_in_one_plot(
        &mut harness,
        vec![
            write_recording(&folder, "one", 200_000),
            write_recording(&folder, "two", 200),
        ],
    );
    let context = harness.ctx.clone();
    for name in ["one", "two"] {
        harness.state_mut().run_files(
            FileCommand::ExportCsv {
                source: name.to_owned(),
                visible: false,
            },
            &context,
        );
    }
    assert!(
        harness
            .state()
            .state
            .notices()
            .iter()
            .any(|notice| notice.text.contains("already being written")),
        "{:?}",
        harness.state().state.notices()
    );
    assert_eq!(
        harness.state().state.exports().len(),
        1,
        "only the first runs"
    );
    wait_for_the_export(&mut harness);
}
