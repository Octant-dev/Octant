//! # Measurement Table Tests
//!
//! The table's own parts without a window: the room it takes, its text, the
//! cells of a number row by time and by sample, and a range with no sample.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/measure/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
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
//! | Uses | [`super`] (the measurement table) |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

/// The time `ms` milliseconds after the start.
fn at(ms: i64) -> Timestamp {
    Timestamp::from_nanos(ms * 1_000_000)
}

/// What `channel` has at the cursors `a` and `b`, its own times.
fn ends(channel: &Channel, a: Timestamp, b: Timestamp) -> [Option<Value<'_>>; 2] {
    [a, b].map(|time| value_at(channel, time))
}

/// Returns whether two heights are the same to a thousandth of a point.
fn close(a: f32, b: f32) -> bool {
    (a - b).abs() < 1e-3
}

#[test]
fn a_plot_keeps_room_for_itself_and_gives_the_table_no_more_than_half() {
    // Too short to spare any room: no table.
    assert!(close(height(3, 60.0), 0.0));
    assert!(close(height(3, LEAST_PLOT), 0.0));
    // Rows that fit take what they need.
    let wanted = HEAD_HEIGHT + 3.0 * ROW_HEIGHT + 3.0 * SECTION_GAP + FRAME;
    assert!(close(height(3, 1_000.0), wanted));
    // Many rows take half of the plot, and scroll.
    assert!(close(height(100, 400.0), 200.0));
    assert!(height(100, 400.0) < 100.0 * ROW_HEIGHT);
    // And a plot never goes under its least.
    for plot in [90.0_f32, 120.0, 160.0, 400.0] {
        assert!(plot - height(100, plot) >= LEAST_PLOT.min(plot), "{plot}");
    }
}

#[test]
fn the_text_has_a_header_for_each_section_and_a_blank_line_between() {
    let table = Table {
        head: "A to B: 1.000 s · by time".to_owned(),
        sections: vec![
            Section {
                columns: &COLUMNS,
                rows: vec![Row {
                    name: "p".to_owned(),
                    cells: vec!["3".to_owned(); 9],
                }],
            },
            Section {
                columns: &STATE_COLUMNS,
                rows: vec![
                    Row {
                        name: "m".to_owned(),
                        cells: ["RUN", "A and B", "1.000 s", "2"]
                            .map(str::to_owned)
                            .to_vec(),
                    },
                    Row {
                        name: "m".to_owned(),
                        cells: ["IDLE", "\u{2014}", "0.500 s", "1"]
                            .map(str::to_owned)
                            .to_vec(),
                    },
                ],
            },
        ],
    };
    assert_eq!(table.lines(), 5, "two headers and three rows");
    assert_eq!(
        table.text(),
        "Channel\tAt A\tAt B\tΔ (B − A)\tMin\tMax\tMean\tRMS\tσ\tSamples\n\
         p\t3\t3\t3\t3\t3\t3\t3\t3\t3\n\
         \n\
         Channel\tState\tHeld at\tTime\tEntries\n\
         m\tRUN\tA and B\t1.000 s\t2\n\
         m\tIDLE\t—\t0.500 s\t1\n"
    );
}

#[test]
fn a_number_row_has_a_cell_for_each_column_after_its_name() {
    let channel = Channel::float(
        octant_origin::ChannelId::parse("a/x").unwrap(),
        (0..10).map(|n| (Timestamp::from_nanos(n * 1_000_000), n as f64)),
    )
    .with_unit("bar");
    let (a, b) = (
        Timestamp::from_nanos(2_000_000),
        Timestamp::from_nanos(6_000_000),
    );
    let (kind, rows) = channel_rows(
        &channel,
        channel.label(),
        &(a..=b),
        Basis::Time,
        ends(&channel, a, b),
    );
    assert_eq!(kind, 0);
    assert_eq!(rows[0].cells.len(), COLUMNS.len() - 1);
    assert_eq!(
        rows[0].cells,
        [
            "2.000 bar",
            "6.000 bar",
            "+4.000 bar",
            "2.000 bar",
            "6.000 bar",
            "4.000 bar",
            "4.183 bar",
            "1.225 bar",
            "5"
        ]
    );
    // By sample the five values 2..6 each count once.
    let (_, by_sample) = channel_rows(
        &channel,
        channel.label(),
        &(a..=b),
        Basis::Sample,
        ends(&channel, a, b),
    );
    assert_eq!(
        by_sample[0].cells,
        [
            "2.000 bar",
            "6.000 bar",
            "+4.000 bar",
            "2.000 bar",
            "6.000 bar",
            "4.000 bar",
            "4.243 bar",
            "1.414 bar",
            "5"
        ]
    );
}

#[test]
fn a_range_with_no_sample_says_so_with_a_zero_and_dashes() {
    let channel = Channel::float(
        octant_origin::ChannelId::parse("a/x").unwrap(),
        (0..3).map(|n| (Timestamp::from_nanos(n * 1_000_000), 1.0)),
    );
    let (a, b) = (
        Timestamp::from_nanos(50_000_000),
        Timestamp::from_nanos(60_000_000),
    );
    let (_, rows) = channel_rows(
        &channel,
        channel.label(),
        &(a..=b),
        Basis::Time,
        ends(&channel, a, b),
    );
    let cells = &rows[0].cells;
    assert_eq!(cells[..2], [NO_DATA, NO_DATA], "after the last sample");
    assert!(cells[2..8].iter().all(|cell| cell == NONE));
    assert_eq!(cells[8], "0");
}

#[test]
fn a_value_held_between_two_samples_is_there_though_no_sample_is() {
    let id = octant_origin::ChannelId::parse("a/x").unwrap();
    let channel = Channel::float(id, (0..5).map(|n| (at(n * 1_000), n as f64)));
    let (a, b) = (at(1_200), at(1_800));
    let (_, rows) = channel_rows(
        &channel,
        channel.label(),
        &(a..=b),
        Basis::Time,
        ends(&channel, a, b),
    );
    let cells = &rows[0].cells;
    assert_eq!(cells[..3], ["1.000", "1.000", "+0.000"]);
    assert_eq!(cells[8], "0");
}

#[test]
fn a_cursor_in_a_gap_has_no_data_and_no_change() {
    let id = octant_origin::ChannelId::parse("a/x").unwrap();
    let times = (0..10).chain(60..70);
    let channel = Channel::float(id, times.map(|n| (at(n), n as f64)));
    let cells = |a, b| {
        let at = ends(&channel, at(a), at(b));
        let (_, rows) = channel_rows(
            &channel,
            channel.label(),
            &(self::at(a)..=self::at(b)),
            Basis::Time,
            at,
        );
        rows[0].cells[..3].to_vec()
    };
    assert_eq!(cells(2, 65), ["2.000", "65.00", "+63.00"]);
    assert_eq!(cells(2, 40), ["2.000", NO_DATA, NONE], "in the gap");
    assert_eq!(cells(-3, 2), [NO_DATA, "2.000", NONE], "before the first");
}

#[test]
fn whole_numbers_are_whole_and_a_change_has_its_sign() {
    let id = octant_origin::ChannelId::parse("a/n").unwrap();
    let data = octant_origin::ChannelData::Integer(vec![3, i64::MAX, 8]);
    let channel = Channel::new(id, vec![at(0), at(1), at(2)], data).unwrap();
    let ends = ends(&channel, at(0), at(2));
    let (_, rows) = channel_rows(
        &channel,
        channel.label(),
        &(at(0)..=at(2)),
        Basis::Time,
        ends,
    );
    let cells = &rows[0].cells;
    assert_eq!(cells[..4], ["3", "8", "+5", "3"]);
    let value = |number: i64| Some(Value::Integer(number));
    let change = change_cell(value(1), value(i64::MAX), Some("count"));
    assert_eq!(change, "+9223372036854775806 count", "to the last digit");
    let float = |number: f64| Some(Value::Float(number));
    assert_eq!(change_cell(float(2.733), float(2.727), None), "-0.006");
    assert_eq!(change_cell(float(f64::NAN), float(1.0), None), NONE);
    assert_eq!(change_cell(None, float(1.0), None), NONE);
}

#[test]
fn on_off_and_state_rows_say_what_they_are_at_the_cursors() {
    let id = |name: &str| octant_origin::ChannelId::parse(name).unwrap();
    let times = || (0..6).map(|n| at(n * 1_000)).collect::<Vec<_>>();
    let on = octant_origin::ChannelData::Boolean(vec![false, false, true, true, false, false]);
    let on = Channel::new(id("a/on"), times(), on).unwrap();
    let rows = |channel: &Channel, a: i64, b: i64| {
        let own = at(a)..=at(b);
        let ends = ends(channel, at(a), at(b));
        channel_rows(channel, channel.label(), &own, Basis::Time, ends).1
    };
    assert_eq!(rows(&on, 1_000, 3_000)[0].cells[..2], ["false", "true"]);
    assert_eq!(rows(&on, -5, 3_000)[0].cells[..2], [NO_DATA, "true"]);
    assert_eq!(BOOLEAN_COLUMNS.len(), 1 + rows(&on, 0, 1)[0].cells.len());

    let labels = ["IDLE", "RUN", "STOP"].map(str::to_owned);
    let codes = times().into_iter().zip([0, 1, 1, 2, 2, 0]);
    let mode = Channel::state(id("a/mode"), labels.into(), codes).unwrap();
    let held = |a: i64, b: i64| -> Vec<String> {
        let rows = rows(&mode, a, b);
        let row = |row: &Row| format!("{} {}", row.cells[0], row.cells[1]);
        rows.iter().map(row).collect()
    };
    assert_eq!(held(500, 3_500), ["IDLE A", "RUN \u{2014}", "STOP B"]);
    assert_eq!(held(1_200, 1_800), ["RUN A and B"]);
}

#[test]
fn columns_are_a_cell_wide_while_they_fit() {
    // A name and four numbers, the widest text of each narrower than a cell.
    let naturals = [60.0, 30.0, 40.0, 40.0, 50.0];
    let widths = column_widths(&naturals, 1_000.0);
    assert_eq!(widths, vec![CELL_WIDTH; 5]);
    // A text wider than a cell keeps its width.
    let wide = column_widths(&[150.0, 30.0], 1_000.0);
    assert_eq!(wide, vec![150.0, CELL_WIDTH]);
}

#[test]
fn when_they_do_not_fit_the_name_gives_way_first_and_a_number_is_not_cut() {
    let naturals = [200.0, 50.0, 60.0, 70.0];
    let ideal: f32 = 200.0 + 3.0 * CELL_WIDTH + 3.0 * COLUMN_GAP;
    // A little short: only the name column shrinks.
    let widths = column_widths(&naturals, ideal - 30.0);
    assert!((widths[0] - 170.0).abs() < 1e-3, "{widths:?}");
    assert!(widths[1..].iter().all(|w| (*w - CELL_WIDTH).abs() < 1e-3));
    // Short enough that the name is at its least: the numbers come down, but
    // never below their text.
    let room = MIN_NAME + 3.0 * COLUMN_GAP + 50.0 + 60.0 + 70.0 + 20.0;
    let widths = column_widths(&naturals, room);
    assert!((widths[0] - MIN_NAME).abs() < 1e-3, "{widths:?}");
    for (width, natural) in widths.iter().zip(naturals).skip(1) {
        assert!(*width >= natural - 1e-3, "{widths:?}");
    }
    let total: f32 = widths.iter().sum::<f32>() + 3.0 * COLUMN_GAP;
    assert!((total - room).abs() < 0.5, "{total} in {room}");
    // Narrower than that nothing gives: the table scrolls.
    let least = column_widths(&naturals, 10.0);
    assert!((least[0] - MIN_NAME).abs() < 1e-3);
    for (width, natural) in least.iter().zip(naturals).skip(1) {
        assert!((*width - natural).abs() < 1e-3, "{least:?}");
    }
    assert!(column_widths(&[], 100.0).is_empty());
}
