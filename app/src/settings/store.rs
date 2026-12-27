//! # Settings: Store
//!
//! The settings file of one window: reads it when the window opens, and writes
//! what the window changed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/settings/store.rs` | Persistence | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Store`] | struct | [`Store::open`] reads the file, [`Store::save`] writes the keys this window changed; [`Store::none`] reads and writes nothing |
//! | [`Note`] | struct | a message for the user, with its level, that reading or writing produced |
//!
//! ## Writing
//!
//! A write happens when a remembered value changed (the theme, the picture, the budget, a
//! dialog's folder, the files opened last) and once when the window closes (its rectangle). It never
//! writes the window's whole copy: the file is read again, the keys this
//! window changed since it last read or wrote them are replaced, and the rest
//! is kept, so a second window's change to another key survives. The same
//! rules judge the file that was just read: a file that has become damaged is
//! set aside, one that has become newer or holds unknown keys is left as it
//! is, and neither is written. There is no lock: the last change of one key
//! wins. The text goes through [`crate::disk::replace`], so a
//! failed write leaves the old file as it was; the keys then stay changed and
//! are tried again at the next write.
//!
//! Tests never touch the user's folder: [`Store::none`] is what every harness
//! uses, and [`Store::open`] takes the file's path as an argument.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::read`], [`super::write`], [`super::memory`]; [`crate::disk::replace`]; [`NoticeLevel`]; `std::fs` |
//! | Used by | [`crate::app`] (reads it before the window opens and writes it as values change) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::memory::ceiling_from;
use super::read::{parse, Parsed, FORMAT_VERSION};
use super::write::{adopt, changed_keys, put, to_text};
use super::Settings;
use crate::state::NoticeLevel;
use std::ffi::OsString;
use std::io::Read as _;
use std::path::{Path, PathBuf};
use toml::Table;

/// The largest settings file Octant reads, in bytes; a larger one is damaged.
const MAX_BYTES: u64 = 1 << 20;

/// A message for the user that reading or writing the file produced.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Note {
    /// How serious it is.
    pub(crate) level: NoticeLevel,
    /// The message.
    pub(crate) text: String,
}

impl Note {
    /// A note of `level` saying `text`.
    fn new(level: NoticeLevel, text: String) -> Self {
        Self { level, text }
    }
}

/// What reading the file from the disk found.
#[allow(
    clippy::large_enum_variant,
    reason = "one value is made for each read, and is matched at once"
)]
enum Disk {
    /// There is no file.
    Missing,
    /// It could not be read; why.
    Unreadable(String),
    /// Its text, read against the budget's ceiling.
    Read(Parsed),
}

/// Reads the file at `path`, within [`MAX_BYTES`], against `ceiling` (MiB).
fn read_file(path: &Path, ceiling: u64) -> Disk {
    let file = match std::fs::File::open(path) {
        Ok(file) => file,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Disk::Missing,
        Err(error) => return Disk::Unreadable(error.to_string()),
    };
    let mut bytes = Vec::new();
    if let Err(error) = file.take(MAX_BYTES + 1).read_to_end(&mut bytes) {
        return Disk::Unreadable(error.to_string());
    }
    if bytes.len() as u64 > MAX_BYTES {
        return Disk::Read(Parsed::Damaged("it is larger than 1 MiB".to_owned()));
    }
    match String::from_utf8(bytes) {
        Ok(text) => Disk::Read(parse(&text, ceiling)),
        Err(_) => Disk::Read(Parsed::Damaged("it is not UTF-8 text".to_owned())),
    }
}

/// What a notice says of a file that holds `count` keys this build does not
/// know, after the file's path.
fn holds_unknown(count: usize) -> String {
    format!(
        "holds {} this Octant does not know",
        crate::numbers::counted(count, "key", "keys")
    )
}

/// What a notice says of a file of `version`, after the file's path.
fn is_newer(version: i64) -> String {
    format!("is of version {version}; this Octant reads up to {FORMAT_VERSION}")
}

/// The settings file of one window, and what the window last knew of it.
#[derive(Debug)]
pub(crate) struct Store {
    /// The file; `None` reads and writes nothing.
    path: Option<PathBuf>,
    /// What this window last read from the file or wrote to it: a write
    /// replaces only the keys that now differ from it.
    saved: Settings,
    /// Whether the file is never written this session.
    kept: bool,
    /// The most the live budget may be, in MiB.
    ceiling: u64,
}

impl Store {
    /// A store that reads and writes nothing: no file, the defaults, and
    /// every harness's.
    pub(crate) fn none() -> Self {
        Self {
            path: None,
            saved: Settings::default(),
            kept: false,
            ceiling: ceiling_from(None),
        }
    }

    /// Returns the most the live budget may be, in MiB.
    pub(crate) fn ceiling_mib(&self) -> u64 {
        self.ceiling
    }

    /// Returns the path of the file, if this store has one.
    #[cfg(test)]
    pub(crate) fn path(&self) -> Option<&Path> {
        self.path.as_deref()
    }

    /// Returns whether this store has a file it may still write.
    #[cfg(test)]
    pub(crate) fn has_file(&self) -> bool {
        self.path.is_some() && !self.kept
    }

    /// Reads the file at `path` (`None`: no file, the defaults) with the
    /// budget's `ceiling` in MiB, and returns the store, the settings to start
    /// with and what to tell the user.
    pub(crate) fn open(path: Option<PathBuf>, ceiling: u64) -> (Self, Settings, Vec<Note>) {
        let mut store = Self {
            path,
            saved: Settings::default(),
            kept: false,
            ceiling,
        };
        let mut notes = Vec::new();
        let Some(path) = store.path.clone() else {
            return (store, Settings::default(), notes);
        };
        let settings = match read_file(&path, ceiling) {
            Disk::Missing => Settings::default(),
            Disk::Unreadable(why) => {
                store.leave(&path, &why, &mut notes);
                Settings::default()
            }
            Disk::Read(parsed) => store.judge(&path, parsed, &mut notes),
        };
        store.saved = settings.clone();
        (store, settings, notes)
    }

    /// Judges what the file at `path` held: returns its settings, and sets the
    /// file aside, or keeps it, as its rules say, adding what to tell.
    fn judge(&mut self, path: &Path, parsed: Parsed, notes: &mut Vec<Note>) -> Settings {
        match parsed {
            Parsed::Good {
                settings,
                unknown,
                clamped,
                ..
            } => {
                if !clamped.is_empty() {
                    notes.push(Note::new(
                        NoticeLevel::Info,
                        format!(
                            "{} held values outside their range, which were adjusted: {}.",
                            path.display(),
                            clamped.join("; ")
                        ),
                    ));
                }
                if unknown > 0 {
                    self.keep(path, &holds_unknown(unknown), notes);
                }
                settings
            }
            Parsed::Newer { settings, version } => {
                self.keep(path, &is_newer(version), notes);
                settings
            }
            Parsed::Damaged(why) => {
                self.set_aside(path, &why, notes);
                Settings::default()
            }
        }
    }

    /// Leaves a file that could not be read alone for this session.
    fn leave(&mut self, path: &Path, why: &str, notes: &mut Vec<Note>) {
        self.kept = true;
        notes.push(Note::new(
            NoticeLevel::Warning,
            format!(
                "{} could not be read ({why}); Octant keeps it as it is, and this session's changes will not be remembered.",
                path.display()
            ),
        ));
    }

    /// Keeps the file as it is for this session, and says so once.
    fn keep(&mut self, path: &Path, why: &str, notes: &mut Vec<Note>) {
        if self.kept {
            return;
        }
        self.kept = true;
        notes.push(Note::new(
            NoticeLevel::Info,
            format!(
                "{} {why}. Octant keeps the file as it is, and this session's changes will not be remembered.",
                path.display()
            ),
        ));
    }

    /// Renames the damaged file at `path` to `<name>.bad`, replacing an older
    /// one, and says so; a file that cannot be renamed is kept.
    fn set_aside(&mut self, path: &Path, why: &str, notes: &mut Vec<Note>) {
        let mut name = path.file_name().map(OsString::from).unwrap_or_default();
        name.push(".bad");
        let bad = path.with_file_name(name);
        match std::fs::rename(path, &bad) {
            Ok(()) => notes.push(Note::new(
                NoticeLevel::Warning,
                format!(
                    "{} could not be used ({why}). It was kept as {}, and the defaults are used.",
                    path.display(),
                    bad.display()
                ),
            )),
            Err(error) => {
                self.kept = true;
                notes.push(Note::new(
                    NoticeLevel::Warning,
                    format!(
                        "{} could not be used ({why}), and could not be set aside ({error}). Octant keeps it as it is, and this session's changes will not be remembered.",
                        path.display()
                    ),
                ));
            }
        }
    }

    /// Reads the file at `path` again for a write, as a table; or returns
    /// `None` when it is not to be written, which was then told.
    fn table_now(&mut self, path: &Path, notes: &mut Vec<Note>) -> Option<Table> {
        match read_file(path, self.ceiling) {
            Disk::Missing => return Some(Table::new()),
            Disk::Read(Parsed::Good {
                table, unknown: 0, ..
            }) => return Some(table),
            Disk::Unreadable(why) => self.leave(path, &why, notes),
            Disk::Read(Parsed::Good { unknown, .. }) => {
                self.keep(path, &holds_unknown(unknown), notes);
            }
            Disk::Read(Parsed::Newer { version, .. }) => {
                self.keep(path, &is_newer(version), notes);
            }
            Disk::Read(Parsed::Damaged(why)) => self.set_aside(path, &why, notes),
        }
        None
    }

    /// Writes what `current` changed since this window last read or wrote the
    /// file, and returns what to tell the user. The file is read again first,
    /// so a key another window changed stays as it set it.
    pub(crate) fn save(&mut self, current: &Settings) -> Vec<Note> {
        let mut notes = Vec::new();
        let Some(path) = self.path.clone() else {
            return notes;
        };
        if self.kept {
            return notes;
        }
        let changes = changed_keys(&self.saved, current);
        if changes.is_empty() {
            return notes;
        }
        let Some(mut table) = self.table_now(&path, &mut notes) else {
            return notes;
        };
        for key in &changes {
            put(&mut table, *key, current);
        }
        let text = match to_text(&table) {
            Ok(text) => text,
            Err(why) => {
                notes.push(Note::new(
                    NoticeLevel::Warning,
                    format!("{} was not written ({why}).", path.display()),
                ));
                return notes;
            }
        };
        let written = path
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .map_err(|error| error.to_string())
            .and_then(|()| crate::disk::replace(&path, text.as_bytes()));
        match written {
            Ok(()) => {
                for key in changes {
                    adopt(&mut self.saved, key, current);
                }
            }
            Err(why) => notes.push(Note::new(
                NoticeLevel::Warning,
                format!(
                    "{} was not written ({why}); this session's changes may not be remembered.",
                    path.display()
                ),
            )),
        }
        notes
    }
}

#[cfg(test)]
mod tests;
