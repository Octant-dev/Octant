//! # Tests of Files That Are Not CSV
//!
//! What an import says of a file it cannot read, and that no input makes it
//! panic.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/tests/robust.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the three errors, and any bytes at all |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::super::import`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[test]
fn errors_are_reported() {
    let options = CsvOptions::new("src");
    assert_eq!(import(b"", &options).unwrap_err(), CsvError::Empty);
    assert_eq!(import(b"# c\n\n", &options).unwrap_err(), CsvError::Empty);
    assert_eq!(
        import(b"time\n1\n", &options).unwrap_err(),
        CsvError::NoValueColumns
    );
    assert_eq!(
        import(b"time,x\nfoo,1\n", &options).unwrap_err(),
        CsvError::NoRows
    );
    assert_eq!(
        import(b"time,x\n1,1\n", &CsvOptions::new("")).map(|r| r.rows),
        Ok(1),
        "an empty source name is sanitized to a placeholder"
    );
}

proptest! {
    /// Arbitrary input never panics.
    #[test]
    fn arbitrary_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..512)) {
        let _ = import(&bytes, &CsvOptions::new("fuzz"));
    }

    /// Arbitrary text lines shaped like CSV never panic.
    #[test]
    fn csv_shaped_text_never_panics(
        lines in proptest::collection::vec("[0-9a-zT:.,;\"\\- ]{0,40}", 0..30),
    ) {
        let _ = import(lines.join("\n").as_bytes(), &CsvOptions::new("fuzz"));
    }
}
