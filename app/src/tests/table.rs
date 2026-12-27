//! # Table View Tests
//!
//! The table view through the real app, with no GPU: adding it, its rows and
//! empty cells, a source with an offset, scrolling by wheel, keys and
//! scrollbar and the rows each frame builds, the marked row at cursor A and
//! at the playhead, following live data and its pause, limit colours, and Ctrl C.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/table.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `new_table_in_the_panel_menu_adds_a_table_tab_and_says_how_to_fill_it` | test | the menu, the title, the hint, the Selection panel |
//! | `a_table_has_a_row_for_each_distinct_time_and_an_empty_cell_where_a_channel_has_none` | test | the rows' times and cells, the header, a missing channel |
//! | `a_source_with_an_offset_has_its_rows_at_the_aligned_times` | test | two files, one moved |
//! | `numbers_past_a_limit_are_amber_and_red` | test | the cell colours by the limit check |
//! | `the_wheel_the_keys_and_the_scrollbar_scroll_by_time_and_each_frame_builds_only_what_fits` | test | rows built per frame over 20 000 rows |
//! | `the_row_at_cursor_a_is_marked_and_the_table_scrolls_to_it` | test | cursor A far away, then back |
//! | `the_row_at_the_playhead_is_marked_while_a_recording_replays` | test | `Scrub` |
//! | `a_table_follows_the_newest_row_of_a_live_source_until_it_is_scrolled_away` | test | pushes, a wheel, End |
//! | `ctrl_c_copies_the_selected_rows_as_tab_separated_text` | test | click, shift-click, the copied text |
//! | `a_column_menu_removes_the_channel` | test | the header's right-click menu |
//! | `every_name_and_value_is_inside_its_own_column` | test | the long names of a flight at six widths: whole while they fit, cut by an ellipsis at most a fifth, never past an edge |
//! | `a_longer_value_widens_its_column_and_a_shorter_one_leaves_it` | test | a value of 19 digits comes into sight and leaves it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot` from `app/src/tests/mod.rs`; `write_recording`, `START` from `app/src/tests/recorded.rs`; `crate::ui::views::table::{PAINTED, BUILT}`; `crate::tests::Folder` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{write_recording, START};
use super::{headless, open_in_one_plot};
use crate::app::OctantApp;
use crate::state::app_state::testing::live::layout_of;
use crate::state::limits::LimitSet;
use crate::state::views::TableView;
use crate::state::{CursorId, Intent, Place, ViewId, ViewKind};
use crate::tests::arrange::{add, show};
use crate::tests::Folder;
use crate::ui::dock::tabs::{MENU_LABEL, NEW_TABLE_LABEL};
use crate::ui::views::plot::EMPTY_HINT;
use crate::ui::views::table::header::{COLUMN_PREFIX, REMOVE_LABEL};
use crate::ui::views::table::seen::{Headed, Painted, BUILT, HEADED, PAINTED};
use crate::ui::views::table::TABLE_LABEL;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::{ChannelId, Limits, Timestamp};
use std::fmt::Write as _;
use std::path::PathBuf;

/// Four rows of three channels: uneven times, empty cells.
const SMALL: &str = "time_ms,a [bar],b,c
0,1.0,10,
100,2.0,,5.0
250,,30,6.0
400,90.0,40,
";

/// Writes `small.csv` and returns its path.
fn small(folder: &Folder) -> PathBuf {
    folder.file("small.csv", SMALL)
}

/// The ids of every channel the state holds.
fn every_channel(harness: &Harness<'_, OctantApp>) -> Vec<ChannelId> {
    harness
        .state()
        .state
        .sources()
        .iter()
        .flat_map(|source| source.channels.iter().map(|c| c.id().clone()))
        .collect()
}

/// Adds an empty table view as a tab of the first plot, active, and gives it
/// every channel there is.
fn add_table(harness: &mut Harness<'_, OctantApp>) -> ViewId {
    let channels = every_channel(harness);
    let kind = ViewKind::Table(TableView::default());
    let table = add(harness, Place::Tab(ViewId(1)), kind);
    show(harness, table, &channels);
    harness.run();
    table
}

/// The file `small.csv` in one plot, with a table of its channels active.
fn with_small_table(folder: &Folder) -> (Harness<'static, OctantApp>, ViewId) {
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![small(folder)]);
    let table = add_table(&mut harness);
    (harness, table)
}

/// The rows the last frame drew.
fn painted() -> Vec<Painted> {
    PAINTED.with(|painted| painted.borrow().clone())
}

/// The times of the rows the last frame drew.
fn times() -> Vec<String> {
    painted().into_iter().map(|row| row.time).collect()
}

/// The text of each cell of the rows drawn, `-` for an empty one.
fn texts() -> Vec<Vec<String>> {
    painted()
        .into_iter()
        .map(|row| {
            row.cells
                .into_iter()
                .map(|cell| cell.map_or_else(|| "-".to_owned(), |(text, _)| text))
                .collect()
        })
        .collect()
}

/// The table's body, where its rows are.
fn body(harness: &Harness<'_, OctantApp>) -> egui::Rect {
    harness.get_by_label(TABLE_LABEL).rect()
}

/// Clicks at `pos` with `modifiers`.
fn click(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2, modifiers: egui::Modifiers) {
    harness.hover_at(pos);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers,
        });
        harness.step();
    }
    harness.run_steps(2);
}

/// The middle of row `index` of the table, on a value column.
fn row_at(harness: &Harness<'_, OctantApp>, index: usize) -> egui::Pos2 {
    let body = body(harness);
    egui::pos2(
        body.left() + 160.0,
        body.top() + 20.0 * (index as f32 + 0.5),
    )
}

/// Scrolls the wheel by `points` (a positive number scrolls the page up) over
/// the table and lets the smooth scrolling finish.
fn wheel(harness: &mut Harness<'_, OctantApp>, points: f32) {
    harness.hover_at(body(harness).center());
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, points),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(14);
}

#[test]
fn new_table_in_the_panel_menu_adds_a_table_tab_and_says_how_to_fill_it() {
    let folder = Folder::new("table-menu");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![small(&folder)]);
    harness
        .query_all_by_label(MENU_LABEL)
        .next()
        .expect("a panel menu")
        .click();
    harness.run();
    harness.get_by_label(NEW_TABLE_LABEL).click();
    harness.run();
    let views = harness.state().state.views();
    assert_eq!(views.iter().count(), 2);
    assert!(matches!(views.active().kind, ViewKind::Table(_)));
    assert_eq!(views.active().title, "Table 2");
    harness.get_by_label(EMPTY_HINT);
    harness.get_by_label("table");
    harness.get_by_label(crate::ui::views::limits_editor::SECTION_TITLE);
}

#[test]
fn a_table_has_a_row_for_each_distinct_time_and_an_empty_cell_where_a_channel_has_none() {
    let folder = Folder::new("table-rows");
    let (harness, _) = with_small_table(&folder);
    assert_eq!(times(), ["0.000", "0.100", "0.250", "0.400"]);
    assert_eq!(
        texts(),
        [
            ["1.000", "10", "-"],
            ["2.000", "-", "5.000"],
            ["-", "30", "6.000"],
            ["90.00", "40", "-"],
        ]
    );
    // The header: the label and the unit, and the time's.
    for name in ["Time (s)", "a [bar]", "b", "c"] {
        harness.get_by_label(&format!("{COLUMN_PREFIX}{name}"));
    }
}

#[test]
fn a_source_with_an_offset_has_its_rows_at_the_aligned_times() {
    let folder = Folder::new("table-offset");
    let one = folder.file("one.csv", "time_ms,x\n0,1\n100,2\n200,3\n");
    let two = folder.file("two.csv", "time_ms,y\n0,4\n100,5\n200,6\n");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![one, two]);
    harness.state_mut().state.apply(Intent::SetOffset {
        source: "two".to_owned(),
        offset_ns: 50_000_000,
    });
    add_table(&mut harness);
    assert_eq!(
        times(),
        ["0.000", "0.050", "0.100", "0.150", "0.200", "0.250"]
    );
    assert_eq!(texts()[1], ["-", "4"]);
    assert_eq!(texts()[4], ["3", "-"]);
}

#[test]
fn numbers_past_a_limit_are_amber_and_red() {
    let folder = Folder::new("table-limits");
    let (mut harness, _) = with_small_table(&folder);
    let a = ChannelId::parse("small/a").unwrap();
    harness.state_mut().state.apply(Intent::SetChannelLimits {
        channel: a,
        limits: Some(LimitSet {
            warning: Some(Limits::new(None, Some(1.5)).unwrap()),
            alarm: Some(Limits::new(None, Some(50.0)).unwrap()),
            range: None,
            ..LimitSet::default()
        }),
    });
    harness.run();
    let palette = *crate::theme::active_palette(&harness.ctx);
    let colours: Vec<_> = painted()
        .iter()
        .map(|row| row.cells[0].as_ref().map(|(_, colour)| *colour))
        .collect();
    assert_eq!(
        colours,
        [
            Some(palette.text_primary),
            Some(palette.limit_warning),
            None,
            Some(palette.limit_alarm)
        ]
    );
    // A channel without limits keeps the text colour.
    assert_eq!(
        painted()[0].cells[1].as_ref().map(|(_, colour)| *colour),
        Some(palette.text_primary)
    );
}

/// Writes `rows` rows ten milliseconds apart of four channels.
fn long(folder: &Folder, rows: usize) -> PathBuf {
    let mut text = String::from("time_ms,a,b,c,d\n");
    for row in 0..rows {
        writeln!(
            text,
            "{},{},{},{},{}",
            row * 10,
            row,
            row * 2,
            row % 7,
            row % 11
        )
        .unwrap();
    }
    folder.file("long.csv", &text)
}

#[test]
fn a_key_pressed_while_typing_does_not_scroll_the_table_under_the_pointer() {
    let folder = Folder::new("table-typing");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![long(&folder, 20_000)]);
    add_table(&mut harness);
    harness
        .get_by_label(crate::ui::views::limits_editor::SECTION_TITLE)
        .click();
    harness.run_steps(3);
    harness.get_by_label("Warning low").focus();
    harness.hover_at(body(&harness).center());
    harness.run_steps(2);
    harness.key_press(egui::Key::End);
    harness.run_steps(3);
    assert_eq!(times()[0], "0.000", "End moved the caret");
}

#[test]
fn the_wheel_the_keys_and_the_scrollbar_scroll_by_time_and_each_frame_builds_only_what_fits() {
    const ROWS: usize = 20_000;
    let folder = Folder::new("table-scroll");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![long(&folder, ROWS)]);
    add_table(&mut harness);
    let fit = painted().len();
    assert!(fit > 10, "a screenful of rows: {fit}");
    assert_eq!(times()[0], "0.000");
    BUILT.with(|built| built.borrow_mut().clear());
    // The wheel: three rows down.
    wheel(&mut harness, -60.0);
    assert_eq!(times()[0], "0.030", "three rows of 10 ms");
    wheel(&mut harness, 40.0);
    assert_eq!(times()[0], "0.010", "two rows back");
    // The keys.
    harness.hover_at(body(&harness).center());
    harness.step();
    harness.key_press(egui::Key::End);
    harness.run_steps(3);
    assert_eq!(
        times().last().unwrap(),
        "199.990",
        "the last row at the bottom"
    );
    harness.key_press(egui::Key::PageUp);
    harness.run_steps(3);
    let paged = times().last().unwrap().clone();
    assert!(paged.as_str() < "199.990" && paged.as_str() > "199.000");
    harness.key_press(egui::Key::Home);
    harness.run_steps(3);
    assert_eq!(times()[0], "0.000");
    harness.key_press(egui::Key::PageDown);
    harness.run_steps(3);
    assert_eq!(
        times()[0],
        format!("0.{:03}", (fit - 1) * 10),
        "a page less one row"
    );
    // The scrollbar maps to time: a click halfway down the track.
    let body = body(&harness);
    click(
        &mut harness,
        egui::pos2(body.right() + 6.0, body.center().y),
        egui::Modifiers::NONE,
    );
    let middle: f64 = times()[0].parse().unwrap();
    assert!(
        (80.0..120.0).contains(&middle),
        "halfway through 200 s: {middle}"
    );
    // Never more rows than fit, however it was scrolled.
    let built = BUILT.with(|built| built.borrow().clone());
    assert!(!built.is_empty());
    assert!(
        built
            .iter()
            .all(|rows| *rows <= fit + every_channel(&harness).len()),
        "{built:?} against {fit} rows that fit"
    );
}

#[test]
fn the_row_at_cursor_a_is_marked_and_the_table_scrolls_to_it() {
    let folder = Folder::new("table-cursor");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![long(&folder, 20_000)]);
    add_table(&mut harness);
    assert!(
        painted().iter().all(|row| !row.marked),
        "no cursor, no mark"
    );
    let place = |harness: &mut Harness<'_, OctantApp>, millis: i64| {
        harness.state_mut().state.apply(Intent::SetCursor {
            view: ViewId(1),
            which: CursorId::A,
            at: Timestamp::from_nanos(millis * 1_000_000),
        });
        harness.run_steps(3);
    };
    // Far past the first screenful: the table scrolls, the row is marked.
    place(&mut harness, 100_005);
    let marked: Vec<_> = painted().into_iter().filter(|row| row.marked).collect();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].time, "100.000", "the row at or before 100.005 s");
    // Back to the start.
    place(&mut harness, 20);
    let marked: Vec<_> = painted().into_iter().filter(|row| row.marked).collect();
    assert_eq!(marked.len(), 1);
    assert_eq!(marked[0].time, "0.020");
    assert_eq!(times()[0], "0.000");
}

#[test]
fn the_row_at_the_playhead_is_marked_while_a_recording_replays() {
    let folder = Folder::new("table-playhead");
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![write_recording(&folder, "run", 6_000)]);
    add_table(&mut harness);
    // A recording replays from its start: the playhead is a time.
    harness.state_mut().state.apply(Intent::TogglePlay);
    harness.state_mut().state.apply(Intent::TogglePlay);
    harness
        .state_mut()
        .state
        .apply(Intent::Scrub(Timestamp::from_nanos(
            START + 30_000 * 1_000_000 + 4_000_000,
        )));
    harness.state_mut().state.apply(Intent::EndScrub);
    harness.run_steps(3);
    assert!(harness.state().state.replaying());
    let marked: Vec<_> = painted().into_iter().filter(|row| row.marked).collect();
    assert_eq!(marked.len(), 1, "one row is marked");
    assert_eq!(
        marked[0].time, "30.000",
        "the row at or before the playhead"
    );
}

#[test]
fn a_table_follows_the_newest_row_of_a_live_source_until_it_is_scrolled_away() {
    use crate::state::{LiveEvent, LiveId, LiveKind};
    use octant_origin::ingest::ChannelSamples;

    let mut harness = headless();
    let id = LiveId(0);
    let state = &mut harness.state_mut().state;
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: "sim".to_owned(),
        kind: LiveKind::Simulator,
        description: "the simulator".to_owned(),
    });
    let _ = state.receive_live(LiveEvent::Layout {
        id,
        layout: layout_of(&["a"]),
    });
    let push = |harness: &mut Harness<'_, OctantApp>, from: i64, to: i64| {
        let batch = ChannelSamples {
            channel: 0,
            times: (from..to)
                .map(|n| Timestamp::from_nanos(n * 10_000_000))
                .collect(),
            values: (from..to).map(|n| n as f64).collect(),
        };
        let _ = harness.state_mut().state.receive_live(LiveEvent::Samples {
            id,
            batches: vec![batch],
        });
        harness.run_steps(3);
    };
    push(&mut harness, 0, 100);
    harness
        .state_mut()
        .state
        .apply(Intent::SetFollow(Some(std::time::Duration::from_secs(10))));
    let kind = ViewKind::Table(TableView::default());
    let table = add(&mut harness, Place::Tab(ViewId(1)), kind);
    show(&mut harness, table, &["sim/a"]);
    harness.run_steps(3);
    assert_eq!(times().last().unwrap(), "0.990", "the newest row");
    push(&mut harness, 100, 140);
    assert_eq!(times().last().unwrap(), "1.390", "it follows");
    // Scrolling up stops it.
    wheel(&mut harness, 100.0);
    let held = times();
    push(&mut harness, 140, 200);
    assert_eq!(times(), held, "the table stays where the user put it");
    assert!(!times().contains(&"1.990".to_owned()));
    // Scrolling back to the end starts it again.
    harness.hover_at(body(&harness).center());
    harness.step();
    harness.key_press(egui::Key::End);
    harness.run_steps(3);
    assert_eq!(times().last().unwrap(), "1.990");
    push(&mut harness, 200, 230);
    assert_eq!(times().last().unwrap(), "2.290", "following again");
}

#[test]
fn ctrl_c_copies_the_selected_rows_as_tab_separated_text() {
    let folder = Folder::new("table-copy");
    let (mut harness, _) = with_small_table(&folder);
    let (second, fourth) = (row_at(&harness, 1), row_at(&harness, 3));
    click(&mut harness, second, egui::Modifiers::NONE);
    click(&mut harness, fourth, egui::Modifiers::SHIFT);
    let selected: Vec<bool> = painted().iter().map(|row| row.selected).collect();
    assert_eq!(selected, [false, true, true, true]);
    harness.hover_at(row_at(&harness, 2));
    harness.run();
    harness.event(egui::Event::Key {
        key: egui::Key::C,
        pressed: true,
        modifiers: egui::Modifiers::COMMAND,
        repeat: false,
        physical_key: None,
    });
    harness.step();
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
    assert_eq!(
        copied,
        ["Time (s)\ta [bar]\tb\tc\n0.100\t2.000\t\t5.000\n0.250\t\t30\t6.000\n0.400\t90.00\t40\t"]
    );
}

/// The headers the last frame drew.
fn headed() -> Vec<Headed> {
    HEADED.with(|headed| headed.borrow().clone())
}

/// Fails unless every name and every value drawn is inside its own column.
fn assert_all_inside(what: &str) {
    let heads = headed();
    assert!(!heads.is_empty(), "{what}");
    for head in &heads {
        assert!(
            head.text.left() >= head.cell.left() + 7.0,
            "{what}: {head:?}"
        );
        assert!(
            head.text.right() <= head.cell.right() - 7.0,
            "{what}: {head:?}"
        );
    }
    for row in painted() {
        for (head, start) in heads.iter().zip(row.starts.iter().flatten()) {
            assert!(
                start.0 >= head.cell.left() + 7.0,
                "{what}: {head:?} {row:?}"
            );
            assert!(!start.1, "a number is never cut: {what}: {head:?} {row:?}");
        }
    }
}

#[test]
fn every_name_and_value_is_inside_its_own_column() {
    let folder = Folder::new("table-names");
    let names = [
        "Altitude [m]",
        "Speed, inertial [m/s]",
        "Load [g]",
        "Dynamic pressure [kPa]",
        "Main engine 1 chamber pressure [bar]",
        "Main engine 1 chamber temperature [K]",
    ];
    let quoted = names.map(|name| format!("\"{name}\""));
    let row = "368739,4429,0.314,0.000,0.000,287.0";
    let text = format!("time_ms,{}\n0,{row}\n100,{row}\n", quoted.join(","));
    let file = folder.file("flight.csv", &text);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![file]);
    add_table(&mut harness);
    let mut kept_whole = 0;
    for width in [1_400.0, 1_250.0, 1_180.0, 1_100.0, 1_000.0, 860.0] {
        harness.set_size(egui::vec2(width, 700.0));
        harness.run();
        assert_all_inside(&format!("{width}"));
        let heads = headed();
        assert_eq!(heads[0].name, names[0]);
        if heads.iter().all(|head| !head.cut) {
            kept_whole += 1;
        }
        // Their names are drawn whole or for the most part.
        for head in heads.iter().filter(|head| head.cut) {
            assert!(head.text.width() > 50.0, "{width}: {head:?}");
        }
    }
    assert!(kept_whole >= 3, "whole where there is room: {kept_whole}");
}

#[test]
fn a_longer_value_widens_its_column_and_a_shorter_one_leaves_it() {
    use std::fmt::Write;
    let folder = Folder::new("table-digits");
    let mut text = "time_ms,a,b,c,d,e,f,g,h,i\n".to_owned();
    for at in 0..400 {
        let value = if at == 395 {
            "1234567890123456789"
        } else {
            "1"
        };
        writeln!(text, "{},{value},1,2,3,4,5,6,7,8", at * 100).unwrap();
    }
    let mut harness = headless();
    let file = folder.file("digits.csv", &text);
    open_in_one_plot(&mut harness, vec![file]);
    add_table(&mut harness);
    let width = || headed()[0].cell.width();
    let narrow = width();
    harness.hover_at(body(&harness).center());
    harness.step();
    harness.key_press(egui::Key::End);
    harness.run();
    assert_all_inside("the long value has its room");
    let wide = width();
    assert!(wide > narrow + 20.0, "{wide} after {narrow}");
    harness.key_press(egui::Key::Home);
    harness.run();
    assert_eq!(times()[0], "0.000", "back at the start");
    assert!((width() - wide).abs() < 0.01, "it stays as wide");
}

#[test]
fn a_table_scrolled_past_the_rows_that_are_left_shows_the_last_of_them() {
    let folder = Folder::new("table-rows-gone");
    let mut harness = headless();
    let files = vec![small(&folder), long(&folder, 20_000)];
    open_in_one_plot(&mut harness, files);
    let table = add_table(&mut harness);
    harness.hover_at(body(&harness).center());
    harness.step();
    harness.key_press(egui::Key::End);
    harness.run_steps(3);
    assert_eq!(times().last().unwrap(), "199.990");
    for channel in every_channel(&harness) {
        if channel.source() == "long" {
            harness.state_mut().state.apply(Intent::SetChannelInView {
                view: table,
                channel,
                shown: false,
            });
        }
    }
    harness.run_steps(3);
    assert_eq!(times(), ["0.000", "0.100", "0.250", "0.400"]);
}

#[test]
fn a_column_menu_removes_the_channel() {
    let folder = Folder::new("table-column-menu");
    let (mut harness, table) = with_small_table(&folder);
    harness
        .get_by_label(&format!("{COLUMN_PREFIX}b"))
        .click_secondary();
    harness.run();
    harness.get_by_label(REMOVE_LABEL).click();
    harness.run();
    let held = harness
        .state()
        .state
        .views()
        .get(table)
        .unwrap()
        .kind
        .channels()
        .unwrap()
        .to_vec();
    assert_eq!(
        held,
        [
            ChannelId::parse("small/a").unwrap(),
            ChannelId::parse("small/c").unwrap()
        ]
    );
    assert_eq!(texts()[0], ["1.000", "-"]);
}
