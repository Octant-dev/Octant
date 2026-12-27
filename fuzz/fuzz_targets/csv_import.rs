//! # Fuzz target: `csv_import`
//!
//! Any bytes into `csv::import`. It must not panic, and an import that
//! succeeds must hold together: every channel's times ascend, its value count
//! equals its time count, and no channel holds more samples than the import's
//! row count.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/csv_import.rs` | Fuzz | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run csv_import` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::csv::{import, CsvOptions}`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use octant_origin::csv::{import, CsvOptions};

fuzz_target!(|bytes: &[u8]| {
    let Ok(result) = import(bytes, &CsvOptions::new("fuzz")) else {
        return;
    };
    for channel in &result.channels {
        assert!(
            channel.times().is_sorted(),
            "times of {} are not ascending",
            channel.id()
        );
        assert_eq!(
            channel.data().len(),
            channel.times().len(),
            "{} holds a different number of values and times",
            channel.id()
        );
        assert!(
            channel.len() <= result.rows,
            "{} holds more samples than the import has rows",
            channel.id()
        );
    }
});
