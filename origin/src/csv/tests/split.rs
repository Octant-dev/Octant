//! # Tests of the Split Import
//!
//! That a file read on several threads is the file read on one.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/split.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | big files split as they are in use, and small ones split wherever a line ends |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::parse`], [`super::super::checks`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::csv::checks::{check_split, same_channels};

#[test]
fn parallel_and_serial_parses_agree() {
    let text = rows("time,a,b,c", 60_000, |row| {
        let b = match row % 7 {
            0 => String::new(),
            _ => (row * 2).to_string(),
        };
        format!("{row}.5,{},{b},{}", row % 13, ["ON", "OFF"][row % 2])
    });
    let (serial, parallel) = (run_on(&text, 1), run_on(&text, 8));
    assert_eq!(serial.channels, parallel.channels);
    assert_eq!(serial.channels[1].len(), 60_000 - 60_000_usize.div_ceil(7));
    assert_eq!(serial.channels[2].value_type(), ValueType::State);
}

#[test]
fn parallel_split_never_lands_inside_a_character() {
    let text = rows("time,temp [°C]", 120_000, |row| format!("{row},1.5,°C"));
    let serial = run_on(&text, 1);
    for threads in 2..=16 {
        let parallel = run_on(&text, threads);
        assert_eq!(parallel.channels, serial.channels, "{threads} threads");
    }
}

#[test]
fn non_ascii_labels_and_units_parse_the_same_in_parallel() {
    let text = rows("time,temp [°C],valve", 60_000, |row| {
        format!("{row},{},{}", row % 13, ["ÖFFEN", "開"][row % 2])
    });
    let (serial, parallel) = (run_on(&text, 1), run_on(&text, 8));
    assert_eq!(serial.channels, parallel.channels);
    assert_eq!(serial.channels[0].unit(), Some("°C"));
    assert_eq!(serial.channels[1].value_type(), ValueType::State);
}

/// The input proptest found: a `nan` cell makes a float sample that is not
/// equal to itself, so two equal imports differed under `==`.
#[test]
fn split_import_of_a_nan_cell_equals_serial() {
    for threads in 2..=8 {
        check_split("time,a [°C],b\n0,,nAN".as_bytes(), threads);
    }
}

/// The comparison still tells imports apart: a changed float, a `NaN` against a
/// number, a changed time, a missing sample, and itself equal.
#[test]
fn the_nan_aware_comparison_still_sees_a_difference() {
    let base = run("time,a\n0,1\n1,nan\n").channels;
    assert!(same_channels(&base, &run("time,a\n0,1\n1,nan\n").channels));
    for other in [
        "time,a\n0,2\n1,nan\n",
        "time,a\n0,1\n1,2\n",
        "time,a\n0,nan\n1,nan\n",
        "time,a\n0,1\n2,nan\n",
        "time,a\n0,1\n",
    ] {
        assert!(!same_channels(&base, &run(other).channels), "{other:?}");
    }
    assert!(!same_channels(&base, &[]));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(16))]

    /// Rows mixing ASCII and multi-byte cells, padded past the length from which
    /// a file is split, parse the same on any thread count. Few cases: each
    /// builds a megabyte of text and parses it twice.
    #[test]
    fn parallel_parse_equals_serial_for_mixed_text(
        cells in proptest::collection::vec("[a-z0-9°µ開Ö ]{1,8}", 1..6),
        threads in 2_usize..=16,
    ) {
        let count = PARALLEL_THRESHOLD / 8;
        let text = rows("time,unit [°C],label", count, |row| {
            format!("{row},{},{}", row % 17, cells[row % cells.len()])
        });
        prop_assert!(text.len() > PARALLEL_THRESHOLD);
        let (serial, parallel) = (run_on(&text, 1), run_on(&text, threads));
        prop_assert!(
            same_channels(&serial.channels, &parallel.channels),
            "{cells:?} on {threads} threads"
        );
    }
}

proptest! {
    /// A few lines of CSV-shaped text (rows that parse, rows that do not,
    /// multi-byte characters, `\n` and `\r\n`) import the same on 2 to 8 threads
    /// as on one. This is the stable twin of the fuzzer's `csv_split` target; the
    /// test above splits a file as long as those that are split in use.
    #[test]
    fn split_import_equals_serial_for_csv_shaped_text(
        lines in proptest::collection::vec(
            prop_oneof![
                (0_u32..1_000, "[0-9a-z.°µ開Ö]{0,6}", "[A-Za-zÖ開 ]{0,4}")
                    .prop_map(|(time, number, label)| format!("{time},{number},{label}")),
                "[0-9a-zT:.,;\"°µ開Ö \\-]{0,30}",
            ],
            0..40,
        ),
        crlf in any::<bool>(),
        threads in 2_usize..=8,
    ) {
        let newline = if crlf { "\r\n" } else { "\n" };
        let text = format!("time,a [°C],b{newline}{}", lines.join(newline));
        check_split(text.as_bytes(), threads);
    }
}
