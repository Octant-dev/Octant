//! # Table Drawing Tests
//!
//! The parts of the table that need no window: a time as the first column
//! writes it, the width of the columns and the text Ctrl C copies.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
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
//! | Uses | [`super`] (the table's drawing) |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::columns::Need;
use super::grid::Column;
use super::select::copy_text;
use super::*;
use octant_origin::table::Merge;
use octant_origin::{Channel, ChannelId, Timestamp};

fn at(nanos: i64) -> Timestamp {
    Timestamp::from_nanos(nanos)
}

/// The widths of columns whose names and values are so wide, in `room`.
fn shared(texts: &[(f32, f32)], room: f32) -> Vec<f32> {
    let needs: Vec<Need> = texts
        .iter()
        .map(|(name, value)| Need::new(*name, *value))
        .collect();
    columns::widths(&needs, room)
}

fn assert_widths(found: &[f32], expected: &[f32]) {
    assert_eq!(found.len(), expected.len());
    for (one, other) in found.iter().zip(expected) {
        assert!((one - other).abs() < 0.01, "{found:?}, not {expected:?}");
    }
}

#[test]
fn columns_share_the_room_and_a_long_name_has_what_it_needs() {
    let short = (30.0, 40.0);
    assert_widths(&shared(&[short; 3], 900.0), &[300.0; 3]);
    assert_widths(&shared(&[], 900.0), &[]);
    // The one with the long name needs 216; the two others share the rest.
    let one_long = [short, (200.0, 40.0), short];
    assert_widths(&shared(&one_long, 416.0), &[100.0, 216.0, 100.0]);
    // A long value is as good a reason as a long name.
    let one_value = [short, (30.0, 200.0), short];
    assert_widths(&shared(&one_value, 416.0), &[100.0, 216.0, 100.0]);
}

#[test]
fn a_name_gives_up_a_fifth_at_most_and_a_value_nothing_before_the_table_scrolls() {
    let texts = [(184.0, 40.0), (184.0, 184.0), (30.0, 40.0)];
    // In full they need 200, 200 and 72.
    assert_widths(&shared(&texts, 472.0), &[200.0, 200.0, 72.0]);
    assert_widths(&shared(&texts, 440.0), &[168.0, 200.0, 72.0]);
    assert_widths(&shared(&texts, 432.0), &[160.0, 200.0, 72.0]);
    // One point less and they no longer fit: nothing is cut then.
    assert_widths(&shared(&texts, 431.0), &[200.0, 200.0, 72.0]);
}

#[test]
fn no_column_asks_for_more_than_the_widest_or_less_than_the_narrowest() {
    let texts = [(4_000.0, 10.0), (1.0, 1.0), (10.0, 4_000.0)];
    let expected = [
        columns::MAX_COLUMN,
        columns::MIN_COLUMN,
        columns::MAX_COLUMN,
    ];
    assert_widths(&shared(&texts, 100.0), &expected);
}

#[test]
fn a_tab_or_a_line_break_in_a_text_moves_no_cell_of_the_copy() {
    let id = ChannelId::parse("r/note").unwrap();
    let note = Channel::text(id.clone(), [(at(0), "one\ttwo\r\nthree".to_owned())]);
    let rows = Merge::new([(&note, 0)]).rows(RowKey::at(at(0)), 10);
    let columns = [Column {
        id: &id,
        channel: Some(&note),
        label: "a\tnote".to_owned(),
        unit: None,
        merged: Some(0),
    }];
    let text = copy_text(&rows, &columns, at(0));
    assert_eq!(text, "Time (s)\ta note\n0.000\tone two  three");
}

#[test]
fn the_copied_text_is_the_header_and_each_row_with_empty_cells_between_tabs() {
    let id = |path: &str| ChannelId::parse(path).unwrap();
    let a = Channel::float(id("r/a"), [(at(0), 1.5), (at(10_000_000), 2.0)]).with_unit("bar");
    let b = Channel::float(id("r/b"), [(at(10_000_000), 7.0)]);
    let merge = Merge::new([(&a, 0), (&b, 0)]);
    let rows = merge.rows(RowKey::at(at(0)), 10);
    let (a_id, b_id, gone) = (id("r/a"), id("r/b"), id("r/gone"));
    let columns = [
        (&a_id, Some(&a), "a", Some(0)),
        (&b_id, Some(&b), "b", Some(1)),
        (&gone, None, "gone", None),
    ];
    let columns = columns.map(|(id, channel, label, merged)| Column {
        id,
        channel,
        label: label.to_owned(),
        unit: channel.and_then(Channel::unit).map(str::to_owned),
        merged,
    });
    let text = copy_text(&rows, &columns, at(0));
    assert_eq!(
        text,
        "Time (s)\ta [bar]\tb\tgone\n0.000\t1.500\t\t\n0.010\t2.000\t7.000\t"
    );
}
