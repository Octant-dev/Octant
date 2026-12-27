//! # Fuzz target: `run_file`
//!
//! Any bytes that are UTF-8 into `run_file::parse`. It must not panic; a file
//! used whole (nothing left out, no key this version does not know) must
//! write with the app's writer and read back equal. A file the app keeps as it
//! is only must not panic.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/run_file.rs` | Fuzz | Arturo de los Rios | 2026-12-12 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run run_file` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant::fuzzing::run_file`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    octant::fuzzing::run_file(bytes);
});
