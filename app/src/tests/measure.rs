//! # Measurement Table Tests
//!
//! The table between the cursors through the real app, with no GPU: its
//! numbers against `compute`, when it shows and when it does not, the
//! by-time and by-sample switch and its workspace, a source with an offset,
//! the on/off and state rows, 16 channels in a narrow plot, and Ctrl C.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/measure.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_table_holds_what_compute_gives_for_the_range` | test | every cell against `compute::statistics`, read off the painted text |
//! | `channels_of_one_name_in_two_sources_are_told_apart_by_their_source` | test | `level · m` and `level · n`, as the legend names them |
//! | `the_table_shows_with_both_cursors_and_never_with_one` | test | placing, clearing and the table |
//! | `the_switch_changes_the_values_of_an_uneven_channel_and_is_saved` | test | by time, by sample, a workspace round trip |
//! | `a_source_with_an_offset_is_measured_over_its_own_stretch` | test | the row equals the statistics of the own range |
//! | `an_on_off_channel_and_a_state_channel_have_rows_of_their_own` | test | share on, rising edges, time and entries of each state |
//! | `sixteen_channels_in_a_narrow_plot_scroll_to_the_last_row` | test | reachability |
//! | `ctrl_c_over_the_table_copies_it_as_tab_separated_text` | test | the copied text |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `headless_with_files`, `open_in_one_plot`, `step_until` from `app/src/tests/mod.rs`; `START` from `app/src/tests/recorded.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded, START};
use super::{drop_files, headless, headless_with_files, open_in_one_plot, wait_for_loads};
use crate::app::OctantApp;
use crate::files::Files;
use crate::state::views::Basis;
use crate::state::{align, CursorId, Intent, ViewId};
use crate::tests::Folder;
use crate::ui::views::plot::measure::{Table, BOOLEAN_COLUMNS, COLUMNS, COPY_LABEL, STATE_COLUMNS};
use crate::ui::views::plot::text::number_text;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::{compute, ChannelId, Timestamp};
use std::path::PathBuf;

/// Lines of a recording.
const LINES: i64 = 100;

/// The time of line `line` of a recording that starts `late_ms` after `START`:
/// the lines come closer to each other and then further apart, never evenly,
/// so that a mean by time and a mean by sample are not the same.
fn line_time(line: i64, late_ms: i64) -> Timestamp {
    Timestamp::from_nanos(START + late_ms * 1_000_000 + line * line * 100_000)
}

/// Writes `name`.octrec with `extra` more float channels: `level` (bar) that
/// is the line's number, `ready` (on for the first five lines of each
/// twenty), `mode` (a state of three: IDLE, RUN, STOP, in turn every thirty
/// lines) and `extra` channels `x0`, `x1`, ... Returns its path.
pub(super) fn recording(folder: &Folder, name: &str, late_ms: i64, extra: usize) -> PathBuf {
    let at = |line: i64| line_time(line, late_ms);
    let ready = |line: i64| f64::from(u8::from(line % 20 < 5));
    let mode = |line: i64| ((line / 30) % 3) as f64;
    let spare = |index| Column::new(&format!("x{index}"), 0..LINES, at, |line| (line * 3) as f64);
    Recorded::of(name, at(0))
        .run_by("Ana")
        .column(Column::new("level", 0..LINES, at, |line| line as f64).unit("bar"))
        .column(Column::new("ready", 0..LINES, at, ready).on_off())
        .column(Column::new("mode", 0..LINES, at, mode).states(&["IDLE", "RUN", "STOP"]))
        .columns((0..extra).map(spare))
        .write(folder, name)
}

/// The first plot's id.
fn plot_view(harness: &Harness<'_, OctantApp>) -> ViewId {
    harness
        .state()
        .state
        .views()
        .iter()
        .find(|view| view.kind.plot().is_some())
        .map(|view| view.id)
        .unwrap()
}

/// Places the cursors of the first plot `a_ms` and `b_ms` after `START`.
pub(super) fn place(harness: &mut Harness<'_, OctantApp>, a_ms: i64, b_ms: i64) {
    let view = plot_view(harness);
    for (which, ms) in [(CursorId::A, a_ms), (CursorId::B, b_ms)] {
        harness.state_mut().state.apply(Intent::SetCursor {
            view,
            which,
            at: Timestamp::from_nanos(START + ms * 1_000_000),
        });
    }
    harness.run();
}

/// The table of the first plot.
fn table(harness: &Harness<'_, OctantApp>) -> Option<Table> {
    let view = plot_view(harness);
    let state = &harness.state().state;
    let plot = state.views().get(view).and_then(|view| view.kind.plot())?;
    Table::of(state, view, plot)
}

/// The id of a channel of the recording `name`.
fn id(text: &str) -> ChannelId {
    ChannelId::parse(text).unwrap()
}

/// Which cell of a row, after its name, is under `title`.
fn cell_of(title: &str, columns: &[&str]) -> usize {
    columns.iter().position(|column| *column == title).unwrap() - 1
}

/// The cells of the number row of `label`.
fn number_cells(table: &Table, label: &str) -> Vec<String> {
    let row = table.sections[0]
        .rows
        .iter()
        .find(|row| row.name == label)
        .unwrap();
    row.cells.clone()
}

#[test]
fn the_table_holds_what_compute_gives_for_the_range() {
    let folder = Folder::new("measure-values");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    // From line 10 to line 50.
    place(&mut harness, 10 * 10 / 10, 50 * 50 / 10);
    let (a, b) = (line_time(10, 0), line_time(50, 0));
    let own = a..=b;
    let channel = harness.state().state.channel(&id("m/level")).unwrap();
    let stats = compute::statistics(channel, &own).unwrap();
    let time = stats.by_time.unwrap();
    let table = table(&harness).unwrap();
    // The cells, from the data.
    let bar = |value: f64| format!("{} bar", number_text(value));
    assert_eq!(
        number_cells(&table, "level"),
        vec![
            bar(10.0),
            bar(50.0),
            format!("+{}", bar(40.0)),
            bar(stats.min),
            bar(stats.max),
            bar(time.mean),
            bar(time.rms),
            bar(time.std_dev),
            stats.samples.to_string(),
        ]
    );
    // And the same text painted.
    for text in [
        stats.samples.to_string(),
        bar(stats.min),
        bar(stats.max),
        bar(time.mean),
        bar(time.rms),
        bar(time.std_dev),
        format!("+{}", bar(40.0)),
    ] {
        assert!(
            harness.get_all_by_label(&text).next().is_some(),
            "{text} is painted in the table"
        );
    }
    for title in COLUMNS {
        assert!(harness.get_all_by_label(title).next().is_some(), "{title}");
    }
}

#[test]
fn channels_of_one_name_in_two_sources_are_told_apart_by_their_source() {
    let folder = Folder::new("measure-twins");
    let mut harness = headless();
    open_in_one_plot(
        &mut harness,
        vec![recording(&folder, "m", 0, 0), recording(&folder, "n", 0, 0)],
    );
    place(&mut harness, 10, 500);
    let table = table(&harness).unwrap();
    let names: Vec<&str> = table.sections[0]
        .rows
        .iter()
        .map(|row| row.name.as_str())
        .collect();
    assert_eq!(names, ["level \u{b7} m", "level \u{b7} n"]);
    for section in &table.sections {
        let names: std::collections::BTreeSet<&str> =
            section.rows.iter().map(|row| row.name.as_str()).collect();
        assert!(names
            .iter()
            .all(|name| name.ends_with(" m") || name.ends_with(" n")));
    }
}

#[test]
fn the_table_shows_with_both_cursors_and_never_with_one() {
    let folder = Folder::new("measure-cursors");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    let view = plot_view(&harness);
    harness.run();
    assert!(table(&harness).is_none());
    assert!(harness.query_by_label("Rising edges").is_none());
    // One cursor is not enough, whichever it is.
    for which in [CursorId::A, CursorId::B] {
        harness
            .state_mut()
            .state
            .apply(Intent::ClearCursors { view });
        harness.state_mut().state.apply(Intent::SetCursor {
            view,
            which,
            at: line_time(20, 0),
        });
        harness.run();
        assert!(table(&harness).is_none(), "only {which:?}");
        assert!(
            harness.query_by_label("Samples").is_none(),
            "only {which:?}"
        );
    }
    place(&mut harness, 10, 200);
    assert!(table(&harness).is_some());
    assert!(harness.query_by_label("Samples").is_some());
    // Cleared, it goes and takes no room.
    harness
        .state_mut()
        .state
        .apply(Intent::ClearCursors { view });
    harness.run();
    assert!(harness.query_by_label("Samples").is_none());
    assert!(table(&harness).is_none());
}

#[test]
fn the_switch_changes_the_values_of_an_uneven_channel_and_is_saved() {
    let folder = Folder::new("measure-basis");
    let data = recording(&folder, "m", 0, 0);
    let workspace = folder.0.join("measured.octant");
    let by_time = {
        let path = workspace.clone();
        let mut harness = headless_with_files(move || {
            Files::with_picker(Box::new(|_| None))
                .with_save_picker(Box::new(move |_, _| Some(path.clone())))
        });
        open_in_one_plot(&mut harness, vec![data]);
        place(&mut harness, 10, 100);
        assert!(harness.query_by_label("By time").is_some());
        let by_time = number_cells(&table(&harness).unwrap(), "level");
        harness.get_by_label("By sample").click();
        harness.run();
        let plot = harness
            .state()
            .state
            .views()
            .get(plot_view(&harness))
            .and_then(|view| view.kind.plot().cloned())
            .unwrap();
        assert_eq!(plot.basis, Basis::Sample);
        let by_sample = number_cells(&table(&harness).unwrap(), "level");
        // Values, extremes and counts do not depend on it; the mean and σ do.
        for title in ["At A", "At B", "Min", "Max", "Samples"] {
            let cell = cell_of(title, &COLUMNS);
            assert_eq!(by_time[cell], by_sample[cell], "{title}");
        }
        for title in ["Mean", "σ"] {
            let cell = cell_of(title, &COLUMNS);
            assert_ne!(by_time[cell], by_sample[cell], "{title}");
        }
        harness.key_press_modifiers(
            egui::Modifiers::COMMAND | egui::Modifiers::SHIFT,
            egui::Key::S,
        );
        harness.run();
        harness.run();
        by_time
    };
    let text = std::fs::read_to_string(&workspace).unwrap();
    assert!(
        text.replace(' ', "").contains("\"basis\":\"sample\""),
        "{text}"
    );
    let mut harness = headless();
    drop_files(&mut harness, vec![workspace]);
    wait_for_loads(&mut harness);
    let plot = harness
        .state()
        .state
        .views()
        .iter()
        .find_map(|view| view.kind.plot().cloned())
        .unwrap();
    assert_eq!(plot.basis, Basis::Sample, "kept by the workspace");
    place(&mut harness, 10, 100);
    let by_sample = number_cells(&table(&harness).unwrap(), "level");
    let mean = cell_of("Mean", &COLUMNS);
    assert_ne!(by_sample[mean], by_time[mean]);
}

#[test]
fn a_source_with_an_offset_is_measured_over_its_own_stretch() {
    let folder = Folder::new("measure-offset");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    let offset = 40_000_000_i64;
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "m".to_owned(),
        offset_ns: offset,
    });
    harness.run();
    // The cursors in the time the views show: 40 ms later than the data.
    place(&mut harness, 40 + 10, 40 + 250);
    let (a, b) = (
        Timestamp::from_nanos(START + 50_000_000),
        Timestamp::from_nanos(START + 290_000_000),
    );
    let own = align::own_range(&(a..=b), offset);
    let channel = harness.state().state.channel(&id("m/level")).unwrap();
    let stats = compute::statistics(channel, &own).unwrap();
    let time = stats.by_time.unwrap();
    let cells = number_cells(&table(&harness).unwrap(), "level");
    let bar = |value: f64| format!("{} bar", number_text(value));
    let cell = |title: &str| cells[cell_of(title, &COLUMNS)].as_str();
    assert_eq!(cell("Samples"), stats.samples.to_string());
    assert_eq!(cell("Min"), bar(stats.min));
    assert_eq!(cell("Max"), bar(stats.max));
    assert_eq!(cell("Mean"), bar(time.mean));
    // Not what the unshifted range would hold.
    let unshifted = compute::statistics(channel, &(a..=b)).unwrap();
    assert!((unshifted.min - stats.min).abs() > 1.0);
}

#[test]
fn an_on_off_channel_and_a_state_channel_have_rows_of_their_own() {
    let folder = Folder::new("measure-kinds");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    // From line 0 to line 99: the whole recording.
    place(&mut harness, -1, 2_000);
    let table = table(&harness).unwrap();
    let state = &harness.state().state;
    let ready = compute::boolean_statistics(
        state.channel(&id("m/ready")).unwrap(),
        &(line_time(0, 0)..=line_time(LINES, 0)),
    )
    .unwrap();
    let ready_row = &table.sections[1].rows[0];
    assert_eq!(ready_row.name, "ready");
    let cell = |title: &str| ready_row.cells[cell_of(title, &BOOLEAN_COLUMNS)].as_str();
    assert_eq!(cell("On"), format!("{:.1} %", ready.share_true * 100.0));
    assert_eq!(cell("Rising edges"), ready.rising_edges.to_string());
    assert!(ready.rising_edges >= 4, "it rises every twenty lines");
    // One row for each state that has time in the range, with its entries.
    let entries = cell_of("Entries", &STATE_COLUMNS);
    let states: Vec<(&str, &str)> = table.sections[2]
        .rows
        .iter()
        .map(|row| (row.cells[0].as_str(), row.cells[entries].as_str()))
        .collect();
    assert_eq!(states, [("IDLE", "1"), ("RUN", "1"), ("STOP", "1")]);
    for title in ["On", "Time on", "Rising edges", "State", "Entries"] {
        assert!(harness.query_by_label(title).is_some(), "{title}");
    }
    // Narrow to a stretch inside RUN: the other states have no row.
    place(&mut harness, 205, 225);
    let narrowed = self::table(&harness).unwrap();
    assert_eq!(narrowed.sections[2].rows.len(), 1, "{narrowed:?}");
    assert_eq!(narrowed.sections[2].rows[0].cells[0], "RUN");
}

#[test]
fn sixteen_channels_in_a_narrow_plot_scroll_to_the_last_row() {
    let folder = Folder::new("measure-narrow");
    // A small window, so the plot is as narrow and as short as it gets.
    let mut harness = super::harness(egui::vec2(900.0, 560.0), 1.0);
    harness.run();
    // 3 channels and 13 more make 16.
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 13)]);
    place(&mut harness, 10, 500);
    let table = table(&harness).unwrap();
    let rows: usize = table
        .sections
        .iter()
        .map(|section| section.rows.len())
        .sum();
    assert!(rows >= 16, "{rows} rows");
    // The panels of Sources and Selection list it too: the table's is the one
    // between them, whose names begin left of the plot, under its value axis.
    let plot = harness
        .get_by_label(crate::ui::views::plot::PLOT_LABEL)
        .rect();
    let sources = harness.get_by_label("Sources").rect();
    let in_table = |rect: egui::Rect| {
        rect.left() > sources.left() + crate::theme::SOURCES_MIN_WIDTH && rect.left() < plot.right()
    };
    let in_the_table = |harness: &Harness<'_, OctantApp>| {
        harness
            .get_all_by_label("x12")
            .map(|node| node.rect())
            .find(|rect| in_table(*rect))
            .unwrap()
    };
    let before = in_the_table(&harness);
    harness
        .get_all_by_label("x12")
        .find(|node| in_table(node.rect()))
        .unwrap()
        .scroll_to_me();
    harness.run();
    let last = in_the_table(&harness);
    assert_ne!(before, last, "the table scrolled");
    let screen = harness.ctx.content_rect();
    assert!(
        screen.contains_rect(last),
        "the last row {last:?} is on the screen {screen:?}"
    );
    assert!(
        last.top() >= plot.bottom(),
        "the row {last:?} is under the plot {plot:?}"
    );
}

/// Presses Ctrl C and runs the frame of the press, whose output is the one
/// that holds a copy.
fn press_ctrl_c(harness: &mut Harness<'_, OctantApp>) {
    harness.event(egui::Event::Key {
        key: egui::Key::C,
        pressed: true,
        modifiers: egui::Modifiers::COMMAND,
        repeat: false,
        physical_key: None,
    });
    harness.step();
}

#[test]
fn ctrl_c_over_the_table_copies_it_as_tab_separated_text() {
    let folder = Folder::new("measure-copy");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![recording(&folder, "m", 0, 0)]);
    place(&mut harness, 10, 500);
    let expected = table(&harness).unwrap().text();
    let spot = harness.get_by_label("Samples").rect().center();
    harness.hover_at(spot);
    harness.run();
    press_ctrl_c(&mut harness);
    let copied: Vec<String> = harness
        .output()
        .platform_output
        .commands
        .iter()
        .filter_map(|command| match command {
            egui::OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(copied, std::slice::from_ref(&expected));
    assert!(
        expected.starts_with("Channel\tAt A\tAt B\tΔ (B − A)\tMin\tMax\tMean\tRMS\tσ\tSamples\n"),
        "{expected}"
    );
    assert!(expected.contains("\nlevel\t"));
    // The button copies the same, wherever the pointer was.
    harness.get_by_label(COPY_LABEL).click();
    harness.run_steps(1);
    let commands = &harness.output().platform_output.commands;
    assert!(commands.iter().any(|command| matches!(
        command,
        egui::OutputCommand::CopyText(text) if *text == expected
    )));
    // Not hovered: nothing is copied.
    harness.hover_at(egui::pos2(2.0, 2.0));
    harness.run();
    press_ctrl_c(&mut harness);
    assert!(!harness
        .output()
        .platform_output
        .commands
        .iter()
        .any(|command| matches!(command, egui::OutputCommand::CopyText(_))));
}

#[test]
fn in_a_narrow_plot_the_columns_shrink_to_fit_and_the_name_is_cut() {
    let folder = Folder::new("measure-fit");
    // The same channel of two sources with long names: their rows are told
    // apart by the source, which makes a long name.
    let mut harness = super::harness(egui::vec2(1500.0, 800.0), 1.0);
    harness.run();
    open_in_one_plot(
        &mut harness,
        vec![
            recording(&folder, "a_source_with_a_rather_long_name", 0, 0),
            recording(&folder, "another_source_with_a_long_name", 50, 0),
        ],
    );
    place(&mut harness, 10, 500);
    let table = table(&harness).unwrap();
    let long = table.sections[0]
        .rows
        .iter()
        .map(|row| row.name.clone())
        .max_by_key(String::len)
        .unwrap();
    assert!(
        long.contains("a_source") || long.contains("another"),
        "{long}"
    );
    let plot = harness
        .get_by_label(crate::ui::views::plot::PLOT_LABEL)
        .rect();
    // The table's header row: the cells of the first section lie under the
    // plot, and none of them goes off its right side.
    let header = harness.get_all_by_label("At A").next().unwrap().rect();
    assert!(header.top() >= plot.bottom(), "{header:?} under {plot:?}");
    // The name column is cut to the room it has: the numbers start well
    // before the 210 points the longest name takes, and not on its edge.
    let name_column = header.left() - plot.left();
    assert!(
        (60.0..170.0).contains(&name_column),
        "the name column is {name_column} points wide"
    );
    let selection = harness.get_by_label("Selection").rect().left();
    // Every number of the row is whole and inside the plot's width.
    for cell in number_cells(&table, &long) {
        let at = harness
            .get_all_by_label(&cell)
            .filter(|node| node.rect().top() >= plot.bottom() && node.rect().left() >= plot.left())
            // The Selection panel shows some of the same numbers.
            .filter(|node| node.rect().left() < selection)
            .map(|node| node.rect())
            .next()
            .unwrap_or_else(|| panic!("the cell {cell:?} of the long row is whole"));
        // The table ends at the panel's padding, a little right of the area.
        assert!(
            at.right() <= plot.right() + 5.0,
            "the cell {cell:?} {at:?} runs past the plot {plot:?}"
        );
    }
}
