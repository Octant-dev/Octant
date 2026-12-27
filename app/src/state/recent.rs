//! # Recent Files
//!
//! The recordings and workspaces opened last, the newest first, for the list
//! on the welcome page.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/recent.rs` | State | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`RecentFiles`] | struct | the list: [`RecentFiles::new`], [`RecentFiles::paths`], [`RecentFiles::add`], [`RecentFiles::remove`] |
//! | [`MAX_RECENT`] | const | the most files it holds |
//!
//! It holds paths as a person writes them, without the prefix Windows gives a
//! resolved path, each once. Whether a file is still there is only known when
//! it is opened: a missing one is refused with a notice, and stays until the
//! user takes it off the list.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::paths`] |
//! | Used by | [`super::app_state`] (adds what opens); [`crate::settings`] (keeps the list between launches) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::paths::without_extended_prefix;
use std::path::{Path, PathBuf};

/// The most files the list holds.
pub(crate) const MAX_RECENT: usize = 5;

/// The files opened last, the newest first.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct RecentFiles(Vec<PathBuf>);

impl RecentFiles {
    /// A list of `paths`, the newest first: each once, at most
    /// [`MAX_RECENT`].
    pub(crate) fn new(paths: impl IntoIterator<Item = PathBuf>) -> Self {
        let mut list = Self::default();
        for path in paths {
            if list.0.len() < MAX_RECENT && !path.as_os_str().is_empty() && !list.0.contains(&path)
            {
                list.0.push(path);
            }
        }
        list
    }

    /// Returns the files, the newest first.
    pub(crate) fn paths(&self) -> &[PathBuf] {
        &self.0
    }

    /// Puts `path` first; the oldest file goes when there are too many.
    pub(crate) fn add(&mut self, path: &Path) {
        // A path that is not text keeps its form: the text would name
        // another file.
        let path = path.to_str().map_or_else(
            || path.to_path_buf(),
            |text| PathBuf::from(without_extended_prefix(text)),
        );
        self.remove(&path);
        self.0.insert(0, path);
        self.0.truncate(MAX_RECENT);
    }

    /// Takes `path` off the list.
    pub(crate) fn remove(&mut self, path: &Path) {
        self.0.retain(|held| held != path);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_is_first_each_file_is_there_once_and_the_oldest_goes() {
        let mut list = RecentFiles::default();
        for name in ["a", "b", "c", "d", "e", "f", "c"] {
            list.add(Path::new(name));
        }
        let names: Vec<_> = list.paths().iter().map(|path| path.to_str()).collect();
        assert_eq!(names, ["c", "f", "e", "d", "b"].map(Some));
        list.remove(Path::new("e"));
        assert_eq!(list.paths().len(), 4);
    }

    #[test]
    fn a_resolved_windows_path_is_kept_as_a_person_writes_it() {
        let mut list = RecentFiles::default();
        list.add(Path::new(r"\\?\C:\data\run.csv"));
        list.add(Path::new(r"C:\data\run.csv"));
        assert_eq!(list.paths(), [PathBuf::from(r"C:\data\run.csv")]);
    }

    #[test]
    fn a_list_read_from_a_file_is_bounded_and_has_no_doubles() {
        let read = ["a", "", "a", "b", "c", "d", "e", "f"].map(PathBuf::from);
        let list = RecentFiles::new(read);
        assert_eq!(list.paths(), ["a", "b", "c", "d", "e"].map(PathBuf::from));
    }
}
