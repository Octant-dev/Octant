//! # Fuzz target: `csv_split`
//!
//! The parallel split of the CSV parser, which production reaches only for
//! bodies over a mebibyte, which a fuzzer never produces. The first input
//! byte picks 2 to 8 threads; the rest is imported once on one thread and
//! once split into pieces with the split threshold at zero. The two results
//! must be equal, or both errors; a `NaN` sample equals a `NaN` sample.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/csv_split.rs` | Fuzz | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the comparison above, run by `cargo fuzz run csv_split` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::csv::check_split` (present only in a build with `--cfg fuzzing`, which cargo-fuzz sets); `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;
use octant_origin::csv::check_split;

/// Fewest pieces the body is split into.
const MIN_THREADS: usize = 2;
/// Most pieces the body is split into.
const MAX_THREADS: usize = 8;

fuzz_target!(|data: &[u8]| {
    let Some((&first, bytes)) = data.split_first() else {
        return;
    };
    let threads = MIN_THREADS + usize::from(first) % (MAX_THREADS - MIN_THREADS + 1);
    check_split(bytes, threads);
});
