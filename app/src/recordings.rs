//! # Recordings
//!
//! Where a live source's recording goes and what it is called: the user's
//! `Documents/Octant/Recordings` folder (the working folder when there is no
//! Documents folder, said in a notice), and `<source>_<YYYY-MM-DD_HH-MM-SS>.octrec`
//! for the file, the time in UTC. Also opens that folder in the system's file
//! manager. The names and paths are made here so a test can check them without
//! touching the user's folders.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/recordings.rs` | Entry | Arturo de los Rios | 2026-11-28 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`recordings_folder`] | fn | the folder a recording goes in, made if need be, and a note when it is not the Documents one |
//! | [`recording_file_name`] | fn | `<source>_<date>_<time>.octrec`, the source made safe for a file name, the time in UTC |
//! | [`create_recording_file`] | fn | makes a recording's file under that name, or with `_2`, `_3`, ... when it is taken; never replaces a file |
//! | [`octant_folder`], [`utc_text`] | fn | the folder `Documents/Octant/<name>`, made if need be; a time as UTC text |
//! | [`open_folder`] | fn | shows a folder in the system's file manager |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::env`, `std::fs`, `std::process` |
//! | Used by | [`crate::live`] (starts a recording) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::path::{Path, PathBuf};

/// The file extension of an Octant recording.
pub(crate) const EXTENSION: &str = "octrec";

/// Returns the folder recordings go in, created if it did not exist, and a
/// sentence for the user when it is not under the Documents folder (which
/// could not be found). The caller says it in a notice.
///
/// # Errors
///
/// Returns why the folder could not be made.
pub(crate) fn recordings_folder() -> Result<(PathBuf, Option<String>), String> {
    octant_folder("Recordings")
}

/// Returns the folder `Documents/Octant/<name>`, created if it did not exist,
/// and a sentence for the user when it is not under the Documents folder
/// (which could not be found): the working folder is used then.
///
/// # Errors
///
/// Returns why the folder could not be made.
pub(crate) fn octant_folder(name: &str) -> Result<(PathBuf, Option<String>), String> {
    let documents = documents_folder();
    let (root, note) = if let Some(documents) = documents {
        (documents, None)
    } else {
        let here = std::env::current_dir().map_err(|error| {
            format!("there is no Documents folder and the working folder is not known ({error})")
        })?;
        let note = format!(
            "The Documents folder was not found, so {} go under {}.",
            name.to_lowercase(),
            here.display()
        );
        (here, Some(note))
    };
    let folder = root.join("Octant").join(name);
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("{} could not be made ({error})", folder.display()))?;
    Ok((folder, note))
}

/// Returns the user's Documents folder, if it is there.
fn documents_folder() -> Option<PathBuf> {
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME"))?;
    let documents = PathBuf::from(home).join("Documents");
    documents.is_dir().then_some(documents)
}

/// Returns the file name of a recording of `source` begun at `unix_seconds`
/// (UTC): `board_2026-11-28_21-30-05.octrec`. Characters a file name should not
/// have, in the source's name, become `_`.
pub(crate) fn recording_file_name(source: &str, unix_seconds: i64) -> String {
    format!("{}.{EXTENSION}", stamped(source, unix_seconds, "recording"))
}

/// Returns `<source>_<YYYY-MM-DD_HH-MM-SS>` (UTC), the source's characters a
/// file name should not have replaced by `_`, and `fallback` for a source with
/// none left.
fn stamped(source: &str, unix_seconds: i64, fallback: &str) -> String {
    let safe: String = source
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || matches!(character, '_' | '-' | '.') {
                character
            } else {
                '_'
            }
        })
        .collect();
    let safe = if safe.is_empty() { fallback } else { &safe };
    let days = unix_seconds.div_euclid(86_400);
    let seconds = unix_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{safe}_{year:04}-{month:02}-{day:02}_{:02}-{:02}-{:02}",
        seconds / 3_600,
        seconds % 3_600 / 60,
        seconds % 60
    )
}

/// Creates the file of a recording of `source` begun at `unix_seconds` in
/// `folder`, named by [`recording_file_name`], or with `_2`, `_3`, ... before
/// the extension when that name is taken. The file is opened so that it
/// cannot replace one that is there, even one made a moment before.
///
/// # Errors
///
/// Returns why no file could be made.
pub(crate) fn create_recording_file(
    folder: &Path,
    source: &str,
    unix_seconds: i64,
) -> Result<(PathBuf, std::fs::File), String> {
    let stem = stamped(source, unix_seconds, "recording");
    crate::disk::create_new(folder, &stem, EXTENSION)
}

/// The file extension of a terminal capture.
pub(crate) const CAPTURE_EXTENSION: &str = "txt";

/// Returns the folder terminal captures go in, created if it did not exist,
/// and a sentence for the user when it is not under the Documents folder.
///
/// # Errors
///
/// Returns why the folder could not be made.
pub(crate) fn captures_folder() -> Result<(PathBuf, Option<String>), String> {
    octant_folder("Captures")
}

/// Returns the folder templates of views go in, created if it did not exist;
/// `None` when it could not be made.
pub(crate) fn templates_folder() -> Option<PathBuf> {
    octant_folder("Templates").ok().map(|(folder, _)| folder)
}

/// Creates the file of a capture of `source` begun at `unix_seconds` in
/// `folder`, named `<source>_<YYYY-MM-DD_HH-MM-SS>.txt` (UTC), or with `_2`,
/// `_3`, ... before the extension when that name is taken, opened so that it
/// cannot replace one that is there.
///
/// # Errors
///
/// Returns why no file could be made.
pub(crate) fn create_capture_file(
    folder: &Path,
    source: &str,
    unix_seconds: i64,
) -> Result<(PathBuf, std::fs::File), String> {
    let stem = stamped(source, unix_seconds, "capture");
    crate::disk::create_new(folder, &stem, CAPTURE_EXTENSION)
}

/// Returns `nanos` since 1970 as `2026-11-28 21:30:05` (UTC).
pub(crate) fn utc_text(nanos: i64) -> String {
    let seconds = nanos.div_euclid(1_000_000_000);
    let (year, month, day) = civil_from_days(seconds.div_euclid(86_400));
    let in_day = seconds.rem_euclid(86_400);
    format!(
        "{year:04}-{month:02}-{day:02} {:02}:{:02}:{:02}",
        in_day / 3_600,
        in_day % 3_600 / 60,
        in_day % 60
    )
}

/// Returns the year, month and day of the day `days` after 1970-01-01 (the
/// proleptic Gregorian calendar).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let shifted = days + 719_468;
    let era = shifted.div_euclid(146_097);
    let day_of_era = shifted.rem_euclid(146_097);
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_index = (5 * day_of_year + 2) / 153;
    let day = u32::try_from(day_of_year - (153 * month_index + 2) / 5 + 1).unwrap_or(1);
    let month = u32::try_from(if month_index < 10 {
        month_index + 3
    } else {
        month_index - 9
    })
    .unwrap_or(1);
    let year = year_of_era + era * 400 + i64::from(month <= 2);
    (year, month, day)
}

/// Shows `folder` in the system's file manager. Best effort: the caller does
/// not wait for it.
///
/// # Errors
///
/// Returns why the file manager could not be started.
pub(crate) fn open_folder(folder: &Path) -> Result<(), String> {
    let program = if cfg!(target_os = "windows") {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program)
        .arg(folder)
        .spawn()
        .map(|_| ())
        .map_err(|error| format!("{program} could not be started ({error})"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recording_is_named_after_its_source_and_the_utc_time() {
        // 2026-11-28 21:30:05 UTC.
        assert_eq!(
            recording_file_name("board", 1_795_901_405),
            "board_2026-11-28_21-30-05.octrec"
        );
        assert_eq!(
            recording_file_name("serial_COM3", 0),
            "serial_COM3_1970-01-01_00-00-00.octrec"
        );
        assert_eq!(
            recording_file_name("a b/c:d", 951_782_400),
            "a_b_c_d_2000-02-29_00-00-00.octrec",
            "a leap day; unsafe characters become _"
        );
        assert_eq!(
            recording_file_name("", -1),
            "recording_1969-12-31_23-59-59.octrec"
        );
    }

    #[test]
    fn two_recordings_in_the_same_second_get_two_files() {
        let folder = crate::tests::Folder::new("recording-names");
        let (first, mut file) = create_recording_file(&folder.0, "board", 0).unwrap();
        std::io::Write::write_all(&mut file, b"first").unwrap();
        drop(file);
        let (second, _file) = create_recording_file(&folder.0, "board", 0).unwrap();
        assert_eq!(
            first.file_name().unwrap(),
            "board_1970-01-01_00-00-00.octrec"
        );
        assert_eq!(
            second.file_name().unwrap(),
            "board_1970-01-01_00-00-00_2.octrec"
        );
        assert_eq!(
            std::fs::read(&first).unwrap(),
            b"first",
            "the first file is not replaced"
        );
    }

    #[test]
    fn the_civil_date_is_right_across_the_centuries() {
        assert_eq!(civil_from_days(0), (1970, 1, 1));
        assert_eq!(civil_from_days(-719_468), (0, 3, 1));
        assert_eq!(civil_from_days(11_016), (2000, 2, 29));
        assert_eq!(
            civil_from_days(47_541),
            (2100, 3, 1),
            "2100 is not a leap year"
        );
        assert_eq!(civil_from_days(20_785), (2026, 11, 28));
    }
}
