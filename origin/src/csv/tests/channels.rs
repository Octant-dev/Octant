//! # Tests of the Channels of a File
//!
//! The ids, labels, units and times of the channels made of a file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/channels.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | ids that never repeat, units, sorted samples, and time columns held once |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::channels`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn duplicate_and_odd_names_get_unique_ids() {
    let result = run("time,Speed (km/h),speed,???\n0,1,2,3\n");
    let ids: Vec<_> = result
        .channels
        .iter()
        .map(|c| c.id().as_str().to_owned())
        .collect();
    assert_eq!(ids, ["src/speed", "src/speed_2", "src/column"]);
    assert_eq!(result.channels[0].unit(), Some("km/h"));
    assert_eq!(result.channels[0].label(), "Speed");
}

#[test]
fn a_repeated_name_never_makes_an_id_that_exists() {
    let result = run("time,a,a_2,a\n0,1,2,3\n");
    let ids: Vec<_> = result.channels.iter().map(|c| c.id().as_str()).collect();
    assert_eq!(ids, ["src/a", "src/a_2", "src/a_3"]);
}

#[test]
fn unsorted_rows_are_sorted_per_channel() {
    let result = run("time,x\n2,20\n1,10\n");
    assert_eq!(result.channels[0].value(0), Some(Value::Integer(10)));
}

#[test]
fn dense_columns_share_one_time_column() {
    let result = run("time,a,b\n0,1,2\n1,3,4\n");
    assert!(result.channels[0]
        .times()
        .shares_storage(&result.channels[1].times()));
}

#[test]
fn columns_with_the_same_empty_cells_share_one_time_column() {
    let result = run("time,fast,a,b,c\n0,1,1,1,\n1,2,,,1\n2,3,2,2,\n");
    let [fast, a, b, c] = &result.channels[..] else {
        panic!("four channels");
    };
    assert_eq!((fast.len(), a.len(), c.len()), (3, 2, 1));
    assert!(a.times().shares_storage(&b.times()));
    assert!(!a.times().shares_storage(&fast.times()));
    assert!(!a.times().shares_storage(&c.times()));
}
