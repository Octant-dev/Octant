//! # Fuzz target: `iso8601`
//!
//! Any UTF-8 text into `csv::parse_iso8601`. It must not panic.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/iso8601.rs` | Fuzz | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run iso8601` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::csv::parse_iso8601`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use octant_origin::csv::parse_iso8601;

fuzz_target!(|text: &str| {
    let _ = parse_iso8601(text);
});
