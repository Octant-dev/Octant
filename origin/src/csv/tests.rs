//! # Tests of the CSV Import
//!
//! What the tests of the import share: importing a text, whole or on some
//! threads.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `run`, `run_on` | fn | the import of a text, on every core or on so many threads |
//! | `rows` | fn | a text of a header and so many rows |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::import`] |
//! | Used by | the test files beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod cells;
mod channels;
mod kinds;
mod robust;
mod split;
mod times;

use super::*;
use crate::{ChannelId, Timestamp, Value, ValueType};
use proptest::prelude::*;

/// Imports `text`, which must be a file that can be.
fn run(text: &str) -> CsvImport {
    run_on(text, 0)
}

/// Imports `text` on `threads` threads.
fn run_on(text: &str, threads: usize) -> CsvImport {
    let options = CsvOptions {
        threads,
        ..CsvOptions::new("src")
    };
    import(text.as_bytes(), &options).unwrap()
}

/// Returns the text of `header` and `count` rows, each made by `row`.
fn rows(header: &str, count: usize, row: impl Fn(usize) -> String) -> String {
    let mut text = format!("{header}\n");
    for number in 0..count {
        text.push_str(&row(number));
        text.push('\n');
    }
    text
}
