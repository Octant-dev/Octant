//! # Checks of the CSV Import
//!
//! What the tests and the fuzzer say of an import that is split over threads.
//! Only in a test or a `--cfg fuzzing` build.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/checks.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`check_split`] | fn | that a text imports the same split over threads as on one |
//! | `same_channels` | fn | channel equality in which a `NaN` is a `NaN` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::import`] |
//! | Used by | the tests of [`super`]; `fuzz/fuzz_targets/csv_split.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{import_split_from, CsvImport, CsvOptions};
use crate::{Channel, DataView};

/// Imports `bytes` on one thread and split over `threads`, however short they
/// are, and says that both give the same: the same channels, counts, time
/// column and format, or the same error.
///
/// # Panics
///
/// When they differ.
pub fn check_split(bytes: &[u8], threads: usize) {
    let import = |threads| {
        let options = CsvOptions {
            threads,
            ..CsvOptions::new("s")
        };
        import_split_from(bytes, &options, 0)
    };
    match (import(1), import(threads)) {
        (Ok(serial), Ok(split)) => {
            assert!(
                same_channels(&serial.channels, &split.channels),
                "other channels on {threads} threads"
            );
            let rest = |import: CsvImport| CsvImport {
                channels: Vec::new(),
                ..import
            };
            let (serial, split) = (rest(serial), rest(split));
            assert_eq!(
                format!("{serial:?}"),
                format!("{split:?}"),
                "on {threads} threads"
            );
        }
        (serial, split) => assert_eq!(serial.err(), split.err(), "on {threads} threads"),
    }
}

/// Whether two lists hold the same channels, a `NaN` sample being the same as a
/// `NaN` sample. `Channel` keeps `==` on floats, under which two imports of one
/// `nan` cell differ.
pub(super) fn same_channels(a: &[Channel], b: &[Channel]) -> bool {
    a.len() == b.len() && a.iter().zip(b).all(|(a, b)| same_channel(a, b))
}

/// [`same_channels`] of one channel.
#[allow(
    clippy::float_cmp,
    reason = "the same text parsed twice gives the same floats"
)]
fn same_channel(a: &Channel, b: &Channel) -> bool {
    let same_data = match (a.data(), b.data()) {
        (DataView::Float(a), DataView::Float(b)) => {
            let same = |(a, b): (&f64, &f64)| a == b || (a.is_nan() && b.is_nan());
            a.len() == b.len() && a.iter().zip(b.iter()).all(same)
        }
        (a, b) => a.to_data() == b.to_data(),
    };
    same_data
        && a.id() == b.id()
        && a.label() == b.label()
        && a.meta() == b.meta()
        && a.times() == b.times()
}
