//! # Fuzz target: `workspace_file`
//!
//! Any bytes that are UTF-8 into `WorkspaceDocument::from_json`. It must not
//! panic; a document it accepts must write with `to_json` and read back
//! equal in what is saved, and the second reading must report nothing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/workspace_file.rs` | Fuzz | Arturo de los Rios | 2026-12-12 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run workspace_file` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant::fuzzing::workspace_file`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    octant::fuzzing::workspace_file(bytes);
});
