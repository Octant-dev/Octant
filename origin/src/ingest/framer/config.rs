//! # Framer Settings
//!
//! How the frames of a stream end, and which settings can frame nothing.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/framer/config.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`FrameMode`], [`FramerConfig`] | enum, struct | how frames end, how long they may be, and whether a partial first line is skipped; [`FramerConfig::validate`] |
//! | [`FramerError`] | enum | why settings are refused |
//! | [`DEFAULT_MAX_FRAME`] | const | 64 KiB |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | [`super::Framer`]; the device description ([`crate::ingest::DeviceSpec`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::fmt;

/// The default longest frame, in bytes.
pub const DEFAULT_MAX_FRAME: usize = 64 * 1024;

/// How a frame ends.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FrameMode {
    /// A frame is the bytes up to a delimiter, which is not part of it.
    Delimiter(Vec<u8>),
    /// A frame is exactly this many bytes.
    FixedLength(usize),
    /// A frame starts with `marker` and is `length` bytes in all, the marker
    /// included; bytes outside a frame are skipped.
    StartMarker {
        /// The bytes every frame starts with.
        marker: Vec<u8>,
        /// The frame's whole length, at least the marker's.
        length: usize,
    },
    /// A frame starts with `marker`, and the byte at `id_offset` (counted from
    /// the first byte of the frame, the marker included) says which kind it
    /// is and so how long: `lengths` lists each id with its frame length. A
    /// frame with an id the list does not hold is counted and skipped one
    /// byte at a time, looking for the next marker; bytes outside a frame are
    /// skipped.
    MarkerById {
        /// The bytes every frame starts with.
        marker: Vec<u8>,
        /// Where the id byte is, from the start of the frame: not inside the
        /// marker.
        id_offset: usize,
        /// Each id and the frame's whole length, marker included: more than
        /// `id_offset`, and no more than the longest frame.
        lengths: Vec<(u8, usize)>,
    },
}

/// A framer's settings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FramerConfig {
    /// How a frame ends.
    pub mode: FrameMode,
    /// The longest frame, in bytes: a stretch longer than this without a
    /// frame end is dropped. A fixed or marked frame's length must not
    /// exceed it.
    pub max_frame: usize,
    /// Whether the bytes before the first delimiter are thrown away, counted
    /// in [`FramerStats::skipped`](super::FramerStats::skipped) with that delimiter: for a stream that is
    /// opened in the middle of a line (a serial port), whose first line would
    /// otherwise be cut. Only a delimiter framer does it; a fixed-length or
    /// marked framer ignores it. A stream that starts exactly at a line start
    /// loses its first whole line.
    pub skip_first_partial: bool,
}

impl Default for FramerConfig {
    /// Lines ending in `\n`, at most [`DEFAULT_MAX_FRAME`] bytes.
    fn default() -> Self {
        Self {
            mode: FrameMode::Delimiter(vec![b'\n']),
            max_frame: DEFAULT_MAX_FRAME,
            skip_first_partial: false,
        }
    }
}

impl FramerConfig {
    /// Checks that the settings can frame something.
    ///
    /// # Errors
    ///
    /// Returns a [`FramerError`] when the delimiter or marker is empty, the
    /// longest frame is zero, a frame length is zero, shorter than its marker
    /// (or than where its id is) or above the longest frame, or the ids of an
    /// id-framed stream are none, are listed twice or are inside the marker.
    pub fn validate(&self) -> Result<(), FramerError> {
        if self.max_frame == 0 {
            return Err(FramerError::ZeroMaxFrame);
        }
        match &self.mode {
            FrameMode::Delimiter(delimiter) if delimiter.is_empty() => {
                Err(FramerError::EmptyDelimiter)
            }
            FrameMode::StartMarker { marker, .. } | FrameMode::MarkerById { marker, .. }
                if marker.is_empty() =>
            {
                Err(FramerError::EmptyMarker)
            }
            FrameMode::Delimiter(_) => Ok(()),
            FrameMode::FixedLength(length) => self.validate_length(*length, 1),
            FrameMode::StartMarker { marker, length } => {
                self.validate_length(*length, marker.len())
            }
            FrameMode::MarkerById {
                marker,
                id_offset,
                lengths,
            } => {
                if lengths.is_empty() {
                    return Err(FramerError::EmptyIdTable);
                }
                if *id_offset < marker.len() {
                    return Err(FramerError::IdOffsetInsideMarker);
                }
                for (index, (id, length)) in lengths.iter().enumerate() {
                    if lengths[..index].iter().any(|(other, _)| other == id) {
                        return Err(FramerError::DuplicateId);
                    }
                    self.validate_length(*length, id_offset + 1)?;
                }
                Ok(())
            }
        }
    }

    /// Checks that a frame of `length` has at least the `least` bytes it needs
    /// and is no longer than the longest.
    fn validate_length(&self, length: usize, least: usize) -> Result<(), FramerError> {
        let max_frame = self.max_frame;
        if length < least {
            Err(FramerError::LengthTooShort)
        } else if length > max_frame {
            Err(FramerError::LengthAboveMax { length, max_frame })
        } else {
            Ok(())
        }
    }
}

/// Why a [`FramerConfig`] was refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramerError {
    /// The delimiter has no bytes.
    EmptyDelimiter,
    /// The start marker has no bytes.
    EmptyMarker,
    /// A frame length is zero, or shorter than its marker.
    LengthTooShort,
    /// A frame length is longer than `max_frame`.
    LengthAboveMax {
        /// The frame length asked for.
        length: usize,
        /// The longest frame.
        max_frame: usize,
    },
    /// `max_frame` is zero.
    ZeroMaxFrame,
    /// An id-framed stream lists no id.
    EmptyIdTable,
    /// The id byte is inside the marker.
    IdOffsetInsideMarker,
    /// An id is listed twice.
    DuplicateId,
}

impl fmt::Display for FramerError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyDelimiter => formatter.write_str("the delimiter has no bytes"),
            Self::EmptyMarker => formatter.write_str("the start marker has no bytes"),
            Self::LengthTooShort => {
                formatter.write_str("the frame length is zero or shorter than its marker")
            }
            Self::LengthAboveMax { length, max_frame } => {
                write!(
                    formatter,
                    "the frame length {length} is above the longest frame {max_frame}"
                )
            }
            Self::ZeroMaxFrame => formatter.write_str("the longest frame is zero"),
            Self::EmptyIdTable => formatter.write_str("the id table lists no id"),
            Self::IdOffsetInsideMarker => {
                formatter.write_str("the id byte is inside the start marker")
            }
            Self::DuplicateId => formatter.write_str("an id is listed twice in the id table"),
        }
    }
}

impl std::error::Error for FramerError {}
