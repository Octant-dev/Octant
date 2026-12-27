//! # Device files
//!
//! Reads and writes the device file: one TOML file per device in the user's
//! `Documents/Octant/Devices` folder that says how to find a device, how to
//! open it, how its bytes are cut and read and what its channels are called
//! (the format is in `docs/DEVICE-FORMAT.md`). The core holds the model
//! and its rules (`octant_origin::ingest::DeviceSpec`); the TOML is the app's.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/devices.rs` | Entry | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`read`] | mod | the text of a file into a checked device |
//! | [`write`](mod@write) | mod | a device into a commented file that reads back as itself |
//! | [`binary`], [`detail`] | mod | the parts both share: the messages of a binary device, and what a channel says of itself |
//! | [`folder`] | mod | the files of the folder, and which device a port is |
//! | [`remember`] | mod | a device file written from a connection |
//! | [`DeviceFileError`] | struct | what is wrong and where |
//! | [`FORMAT_VERSION`] | const | the format version this Octant reads and writes: 1 |
//!
//! ## Design
//!
//! - **Version first.** The `octant-device` number is read before anything
//!   else, so a file made by a newer Octant is refused as that and not for
//!   the keys it added.
//! - **Positions.** Values whose errors need a place are read with their
//!   span; a rule of the core a device breaks is mapped to the key it came from
//!   (a duplicate channel points at the second name).
//! - **Checked once.** Reading gives a `ValidDevice` and writing takes one, so
//!   no caller checks a device again.
//! - **Round trip.** Every setting is written explicitly, so what is written
//!   reads back as the same device; a frame delimiter that is not text is
//!   written as a list of bytes.
//! - **Off the UI thread.** The folder is listed on a thread of its own and
//!   the frame drains its answer, as the serial ports are ([`crate::live`]).
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin::ingest` (the device and its rules); `toml`, `serde`; [`crate::disk`]; [`crate::worker`]; [`crate::recordings`] (the Octant folder) |
//! | Used by | [`crate::ui::regions::connect`] (the Device choice), [`crate::live`] (a connection reads a device; Remember writes one) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod binary;
pub(crate) mod detail;
pub(crate) mod folder;
pub(crate) mod read;
pub(crate) mod remember;
#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod write;

use std::ops::Range;

/// The format version this Octant reads and writes.
pub(crate) const FORMAT_VERSION: i64 = 1;

/// What is wrong with a device file, and where.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DeviceFileError {
    /// The line, from 1, when the place is known.
    pub(crate) line: Option<usize>,
    /// The column, from 1, when the place is known.
    pub(crate) column: Option<usize>,
    /// What is wrong.
    pub(crate) message: String,
}

impl std::fmt::Display for DeviceFileError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (self.line, self.column) {
            (Some(line), Some(column)) => {
                write!(formatter, "line {line}, column {column}: {}", self.message)
            }
            _ => formatter.write_str(&self.message),
        }
    }
}

/// The error for `message` at byte `offset` of `text`.
fn error_at(
    text: &str,
    span: Option<&Range<usize>>,
    message: impl Into<String>,
) -> DeviceFileError {
    let position = span.map(|span| {
        let before = &text[..span.start.min(text.len())];
        let line = before.matches('\n').count() + 1;
        let column = before
            .rsplit('\n')
            .next()
            .map_or(0, |last| last.chars().count())
            + 1;
        (line, column)
    });
    DeviceFileError {
        line: position.map(|(line, _)| line),
        column: position.map(|(_, column)| column),
        message: message.into(),
    }
}
