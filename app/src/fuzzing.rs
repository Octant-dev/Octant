//! # Fuzzing seam
//!
//! The three text-file parsers of the app, as functions of bytes, for the fuzz
//! targets in `fuzz/`. It exists only with the `fuzzing` feature, which nothing
//! but the fuzz crate turns on; without it the crate is the same as before and
//! nothing else is public.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/fuzzing.rs` | Fuzz seam | Arturo de los Rios | 2026-12-12 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`device_file`] | fn | bytes through the device-file reader and the core's check; an accepted file validates and names no more channels than the core allows |
//! | [`run_file`] | fn | bytes through the run-file reader; a file used whole writes and reads back equal |
//! | [`workspace_file`] | fn | bytes through the workspace reader; an accepted document writes and reads back equal in what is saved, and the second reading reports nothing |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::devices::read::read_device`], [`crate::run_file`], [`crate::workspace_file`], `octant_origin::ingest::line_decoder::MAX_FIELDS` |
//! | Used by | `fuzz/fuzz_targets/device_file.rs`, `run_file.rs`, `workspace_file.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::ingest::line_decoder::MAX_FIELDS;

/// Reads `bytes` as a device file. Input that is not UTF-8 is skipped.
///
/// # Panics
///
/// When a file the reader accepted describes more channels than the core
/// allows: a defect the fuzzer is looking for.
pub fn device_file(bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let Ok(device) = crate::devices::read::read_device(text) else {
        return;
    };
    // A live source holds fewer (`MAX_LIVE_CHANNELS`) and refuses the rest at
    // connection with a notice; the core's own limit is what a file may name.
    let channels = device.descriptions().map_or(0, <[_]>::len);
    assert!(
        channels <= MAX_FIELDS,
        "a device file names {channels} channels"
    );
}

/// Reads `bytes` as a run file. A file used whole (nothing left out, no key
/// this version does not know) must write and read back equal; any other is
/// kept as it is by the app, so it only must not panic. Input that is not
/// UTF-8 is skipped.
///
/// # Panics
///
/// When a file used whole does not read back equal.
pub fn run_file(bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let Ok(loaded) = crate::run_file::parse(text) else {
        return;
    };
    if loaded.left_out != 0 || loaded.unknown_keys != 0 {
        return;
    }
    let written = crate::run_file::to_json(loaded.id, &loaded.changes);
    let again = crate::run_file::parse(&written)
        .unwrap_or_else(|error| panic!("a run file written does not read back: {error:?}"));
    assert_eq!(again, loaded, "a run file does not round trip");
}

/// Reads `bytes` as a workspace file. A document it accepts must write and
/// read back equal in everything that is saved, and the second reading must
/// report nothing. The two reports of a reading (`skipped_views` and
/// `layout_reset`) are not saved, so the first reading's are cleared before
/// the comparison. Input that is not UTF-8 is skipped.
///
/// # Panics
///
/// When an accepted document does not read back equal, or its second reading
/// skips a view or resets the layout.
pub fn workspace_file(bytes: &[u8]) {
    let Ok(text) = std::str::from_utf8(bytes) else {
        return;
    };
    let Ok(mut document) = crate::workspace_file::WorkspaceDocument::from_json(text) else {
        return;
    };
    let written = document.to_json();
    let again = crate::workspace_file::WorkspaceDocument::from_json(&written)
        .unwrap_or_else(|error| panic!("a workspace written does not read back: {error:?}"));
    assert_eq!(
        (again.skipped_views, again.layout_reset),
        (0, false),
        "a workspace written reports something on its second reading"
    );
    document.skipped_views = 0;
    document.layout_reset = false;
    assert_eq!(again, document, "a workspace does not round trip");
}

#[cfg(test)]
mod tests {
    //! The seeds of the three fuzz targets pass their checks, and so do a few
    //! inputs a fuzzer reaches first. Run with `--features fuzzing`.

    use super::{device_file, run_file, workspace_file};

    /// Calls `check` with every seed of the fuzz target `target`, and returns
    /// how many there were.
    fn each_seed(target: &str, check: fn(&[u8])) -> usize {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../fuzz/corpus")
            .join(target);
        let mut count = 0;
        for entry in std::fs::read_dir(&folder).expect("the seed folder exists") {
            let bytes = std::fs::read(entry.expect("a seed").path()).expect("a seed reads");
            check(&bytes);
            count += 1;
        }
        count
    }

    #[test]
    fn the_seeds_of_each_target_pass_its_check() {
        assert!(each_seed("device_file", device_file) >= 3);
        assert!(each_seed("run_file", run_file) >= 3);
        assert!(each_seed("workspace_file", workspace_file) >= 3);
    }

    #[test]
    fn the_seeds_are_files_the_readers_accept() {
        let corpus = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../fuzz/corpus");
        let text = |target: &str, file: &str| {
            std::fs::read_to_string(corpus.join(target).join(file)).expect("a seed reads")
        };
        let whole = crate::run_file::parse(&text("run_file", "events.octrun")).expect("a run file");
        assert_eq!((whole.left_out, whole.unknown_keys), (0, 0));
        assert_eq!(whole.changes.added.len(), 2);
        let kept =
            crate::run_file::parse(&text("run_file", "unknown_key.octrun")).expect("a run file");
        assert_eq!(kept.unknown_keys, 2, "one at the top and one in the event");
        assert!(crate::devices::read::read_device(&text("device_file", "reference.toml")).is_ok());
        assert!(
            crate::devices::read::read_device(&text("device_file", "simulator-binary.toml"))
                .is_ok()
        );
        assert!(crate::workspace_file::WorkspaceDocument::from_json(&text(
            "workspace_file",
            "workspace_v1.octant"
        ))
        .is_ok());
    }

    /// The input the fuzzer found: a layout with a misspelled key is replaced
    /// by the default arrangement, so the first reading reports a reset that
    /// the saved file, read again, does not.
    #[test]
    fn a_replaced_layout_is_a_report_of_one_reading_not_a_difference() {
        let seed = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../fuzz/corpus/workspace_file/workspace_v1_misspelled_layout.octant");
        let text = std::fs::read_to_string(seed).expect("the seed reads");
        let document =
            crate::workspace_file::WorkspaceDocument::from_json(&text).expect("a workspace");
        assert!(document.layout_reset, "the seed's layout is replaced");
        workspace_file(text.as_bytes());
    }

    #[test]
    fn nothing_a_fuzzer_reaches_first_panics() {
        for bytes in [
            &b""[..],
            b"\xff\xfe",
            b"{",
            b"[]",
            b"null",
            b"octant-device = 1",
            b"{\"format_version\": 1}",
        ] {
            device_file(bytes);
            run_file(bytes);
            workspace_file(bytes);
        }
    }
}
