//! # Import Tests
//!
//! What the worker does to open a recording: the memory it asks for, the
//! sample, and the name a file gives its source.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/files/import/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::super::loads::{SAMPLE, SAMPLE_FILE};
use super::*;

#[test]
fn a_load_whose_memory_cannot_be_reserved_is_refused() {
    // Three times this overflows `usize`.
    assert_eq!(reserve_for(usize::MAX), Err(LoadError::TooLarge));
    // Three times this fits `usize` but exceeds the largest allocation.
    assert_eq!(
        reserve_for(usize::MAX / MEMORY_FACTOR),
        Err(LoadError::TooLarge)
    );
    // 96 TiB is within `isize::MAX`, so this one reaches the allocator,
    // which has to refuse it.
    assert_eq!(reserve_for(1 << 45), Err(LoadError::TooLarge));
    assert_eq!(reserve_for(1024), Ok(()));
}

#[test]
fn the_built_in_sample_imports_like_the_fixture_file() {
    let name = || "hop_test".to_owned();
    let embedded = import_bytes(
        SAMPLE.to_vec(),
        name(),
        SAMPLE_FILE.to_owned(),
        PathBuf::from(SAMPLE_PATH),
        Instant::now(),
    )
    .unwrap();
    let fixture = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/fixtures/hop_test.csv"
    ))
    .unwrap();
    let on_disk = import_bytes(
        fixture,
        name(),
        SAMPLE_FILE.to_owned(),
        PathBuf::new(),
        Instant::now(),
    )
    .unwrap();
    assert_eq!(embedded.channels, on_disk.channels);
    assert_eq!(embedded.rows, on_disk.rows);
    assert_eq!(embedded.channels.len(), 10);
}

#[test]
fn names_without_letters_or_digits_fall_back() {
    assert_eq!(base_name(Path::new("/data/Run 1.csv")), "run_1");
    assert_eq!(base_name(Path::new("/data/@@@.csv")), FALLBACK_NAME);
    assert_eq!(base_name(Path::new("/data/日本.csv")), FALLBACK_NAME);
}
