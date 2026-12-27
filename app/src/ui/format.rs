//! # Display Formats
//!
//! How values read on screen. The counts, sizes and durations come from
//! [`crate::numbers`], re-exported here so the interface has one place to
//! format from; a path as the user knows it is the one helper of its own.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/format.rs` | UI | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`count`], [`counted`], [`bytes`], [`duration`], [`rate`] | fn (re-export) | from [`crate::numbers`] |
//! | [`path`] | fn | a path as the user knows it, without Windows' `\\?\` prefix; "Built-in sample" for the sample's reserved path |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::numbers`]; [`crate::paths::without_extended_prefix`]; [`crate::state::source::SAMPLE_PATH`] |
//! | Used by | the Sources panel and the top bar |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) use crate::numbers::{bytes, count, counted, duration, rate, rounded_duration};

use crate::state::source::SAMPLE_PATH;
use std::path::Path;

/// Returns `value` as the user knows it: Windows' extended-length prefix
/// (`\\?\C:\…`, `\\?\UNC\server\…`), which resolving a path adds, is removed.
pub(crate) fn path(value: &Path) -> String {
    if value == Path::new(SAMPLE_PATH) {
        return "Built-in sample".to_owned();
    }
    crate::paths::without_extended_prefix(&value.display().to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_samples_reserved_path_reads_as_built_in() {
        assert_eq!(path(Path::new(SAMPLE_PATH)), "Built-in sample");
        assert_eq!(path(Path::new("data/run.csv")), "data/run.csv");
    }

    #[test]
    fn paths_lose_the_extended_length_prefix() {
        assert_eq!(path(Path::new(r"\\?\C:\data\run.csv")), r"C:\data\run.csv");
        assert_eq!(
            path(Path::new(r"\\?\UNC\server\share\run.csv")),
            r"\\server\share\run.csv"
        );
        assert_eq!(path(Path::new("/data/run.csv")), "/data/run.csv");
    }
}
