//! # Fuzz target: `device_file`
//!
//! Any bytes that are UTF-8 into the device-file reader, then the core's check
//! of what it accepted. It must not panic; a file the reader accepts must pass
//! `DeviceSpec::validate` and name no more channels than the core allows
//! (`MAX_FIELDS`; a live source holds fewer and refuses the rest at connection).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `fuzz/fuzz_targets/device_file.rs` | Fuzz | Arturo de los Rios | 2026-12-12 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `fuzz_target!` | fuzz target | the check above, run by `cargo fuzz run device_file` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant::fuzzing::device_file`; `libfuzzer-sys` |
//! | Used by | `.github/workflows/fuzz.yml` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|bytes: &[u8]| {
    octant::fuzzing::device_file(bytes);
});
