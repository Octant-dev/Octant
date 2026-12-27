//! # Disk
//!
//! How Octant writes a file the user cares about: whole or not at all. The
//! bytes go to a temporary name beside the file, are flushed to the disk, and
//! that file is renamed over the old one, so a full disk, a crash or a power
//! cut leaves the file that was there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/disk.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`replace`] | fn | writes a file whole, or leaves the one that was there and says why |
//! | [`create_new`] | fn | makes a new file that replaces nothing: `_2`, `_3` when its name is taken |
//! | [`part_path`] | fn | the temporary name beside a file: its whole name and `.part` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::fs` |
//! | Used by | [`crate::files`] (workspaces, pictures, the terminal's text); [`crate::run_file`]; [`crate::settings`]; [`crate::devices`]; [`crate::recordings`] (a new file); [`crate::export`] (the temporary name) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::fs::File;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};

/// Returns the temporary name beside `path`: its whole file name and `.part`,
/// so `x.txt` and `x.csv` never share one.
pub(crate) fn part_path(path: &Path) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(".part");
    PathBuf::from(name)
}

/// Writes `bytes` as the file `target`, in place of the one that is there.
///
/// # Errors
///
/// Returns why it could not be written; the old file is as it was, and no
/// temporary file is left.
pub(crate) fn replace(target: &Path, bytes: &[u8]) -> Result<(), String> {
    let part = part_path(target);
    let written = write_synced(&part, bytes).and_then(|()| std::fs::rename(&part, target));
    if written.is_err() {
        // Best effort: the temporary file is ours, and may not exist.
        let _ = std::fs::remove_file(&part);
    }
    written.map_err(|error| error.to_string())
}

/// Writes `bytes` to a new file at `path` and flushes them to the disk before
/// returning, so the rename that follows never publishes a file whose content
/// is still only in the system's cache.
fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

/// The most names tried for one new file: `_2` up to `_999`.
const NAMES_TRIED: u32 = 999;

/// Creates the file `stem.extension` in `folder`, or with `_2`, `_3`, ...
/// before the extension when that name is taken, and returns it with its path.
/// It is opened so that it cannot replace a file that is there, even one made
/// a moment before.
///
/// # Errors
///
/// Returns why no file could be made.
pub(crate) fn create_new(
    folder: &Path,
    stem: &str,
    extension: &str,
) -> Result<(PathBuf, File), String> {
    for n in 1..=NAMES_TRIED {
        let path = if n == 1 {
            folder.join(format!("{stem}.{extension}"))
        } else {
            folder.join(format!("{stem}_{n}.{extension}"))
        };
        match File::options().write(true).create_new(true).open(&path) {
            Ok(file) => return Ok((path, file)),
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(format!("{} could not be made ({error})", path.display())),
        }
    }
    Err(format!(
        "{NAMES_TRIED} files named {stem} are already in {}",
        folder.display()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::Folder;

    #[test]
    fn a_file_is_replaced_whole_and_no_temporary_file_is_left() {
        let folder = Folder::new("disk-replace");
        let path = folder.file("a.txt", "the old text, which is longer");
        assert_eq!(replace(&path, b"new"), Ok(()));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "new");
        assert!(!part_path(&path).exists());
    }

    #[test]
    fn a_file_that_cannot_be_written_stays_as_it_was() {
        let folder = Folder::new("disk-refused");
        let path = folder.file("a.txt", "the old text");
        // A folder has the temporary name: the file cannot be made.
        std::fs::create_dir(part_path(&path)).unwrap();
        assert!(replace(&path, b"new").is_err());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "the old text");
    }

    #[test]
    fn the_part_name_keeps_the_whole_file_name_so_two_paths_never_share_one() {
        let (txt, csv) = (part_path(Path::new("x.txt")), part_path(Path::new("x.csv")));
        assert_ne!(txt, csv);
        assert_eq!(txt, PathBuf::from("x.txt.part"));
    }
}
