//! # Tests of What the Columns Hold
//!
//! The kind of a column, told from its cells, and what happens to a cell that
//! is not of it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/kinds.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | booleans, integers, floats, text and states; columns that begin late; bad cells |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::layout`], [`super::super::values`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn types_are_inferred_and_widened() {
    let result = run("t,flag,count,mixed\n0,true,1,1\n1,FALSE,2,2.5\n");
    let types: Vec<_> = result.channels.iter().map(Channel::value_type).collect();
    assert_eq!(
        types,
        [ValueType::Boolean, ValueType::Integer, ValueType::Float]
    );
}

#[test]
fn a_text_column_is_a_state_column_when_its_values_repeat_enough() {
    let state = run("time,v\n0,A\n1,A\n2,A\n3,B\n");
    assert_eq!(state.channels[0].value_type(), ValueType::State);
    let text = run("time,v\n0,A\n1,B\n2,C\n");
    assert_eq!(text.channels[0].value_type(), ValueType::Text);
}

#[test]
fn a_column_empty_in_the_whole_sample_is_typed_from_later_rows() {
    let text = rows("time,x,y", 2_002, |row| match row {
        2_001 => format!("{row},OPEN,"),
        _ => format!("{row},,"),
    });
    let result = run(&text);
    let [x, y] = &result.channels[..] else {
        panic!("two channels");
    };
    assert!(
        matches!(x.value_type(), ValueType::Text | ValueType::State),
        "{:?}",
        x.value_type()
    );
    assert_eq!((x.len(), x.value(0)), (1, Some(Value::Text("OPEN"))));
    assert_eq!(result.bad_cells, 0);
    assert_eq!(y.value_type(), ValueType::Float, "empty in the whole file");
    assert!(y.is_empty());
}

#[test]
fn a_late_column_past_the_scan_budget_is_float_with_bad_cells() {
    // More than 16 MiB of rows with the column empty, then text.
    let mut text = String::from("time,x\n");
    let mut row = 0_u64;
    while text.len() < 17 * 1024 * 1024 {
        text.push_str(&format!("{row},\n"));
        row += 1;
    }
    text.push_str(&format!("{row},OPEN\n"));
    let result = run(&text);
    let x = &result.channels[0];
    assert_eq!(x.value_type(), ValueType::Float, "the scan stopped first");
    assert_eq!(result.bad_cells, 1, "the late text is a bad cell");
    assert!(x.is_empty());
}

#[test]
fn a_late_decimal_widens_an_integer_column() {
    let result = run(&rows("time,x", 3_001, |row| match row {
        3_000 => "3000,0.5".to_owned(),
        _ => format!("{row},{row}"),
    }));
    assert_eq!(result.channels[0].value_type(), ValueType::Float);
    assert_eq!(result.channels[0].len(), 3_001);
    assert_eq!(result.bad_cells, 0);
}

#[test]
fn bad_times_skip_rows_and_bad_cells_are_counted() {
    let result = run(&rows("time,x", 40, |row| match row {
        1 => "nope,2".to_owned(),
        2 => "2,abc".to_owned(),
        _ => format!("{row},{row}"),
    }));
    assert_eq!(result.rows, 39);
    assert_eq!(result.skipped_rows, 1);
    assert_eq!(result.bad_cells, 1);
    assert_eq!(result.channels[0].len(), 38);
}
