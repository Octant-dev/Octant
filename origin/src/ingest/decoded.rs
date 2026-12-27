//! # What a Decoder Gives
//!
//! The samples, the channels and the counters that the line decoder and the
//! binary decoder have in common.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/decoded.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Decoded`] | struct | one sample: channel index, time, value |
//! | [`ChannelNames`] | struct | the names, labels and units of the channels of a source |
//! | [`LineStats`] | struct | what was read, refused and corrected: lines, bad lines and cells, samples, times, headers, checksums |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`] |
//! | Used by | [`super::line_decoder`], [`super::binary_decoder`], [`super::clock`]; the live reader, the recorder and the app |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::Timestamp;

/// One decoded sample.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decoded {
    /// The channel's index among the source's [`ChannelNames`].
    pub channel: usize,
    /// When the value was taken.
    pub time: Timestamp,
    /// The value.
    pub value: f64,
}

/// What a line decoder has seen so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct LineStats {
    /// Lines passed in (frames, for a binary device).
    pub lines: u64,
    /// Lines with no content: every field empty.
    pub blank: u64,
    /// Lines refused: another number of fields than the layout, too many
    /// fields, or a time field that is not a finite number.
    pub bad_lines: u64,
    /// Fields that were not finite numbers.
    pub bad_cells: u64,
    /// Samples produced.
    pub samples: u64,
    /// Lines whose time was before the previous line's by no more than
    /// [`RESTART_BACKSTEP`](super::RESTART_BACKSTEP).
    pub time_reversals: u64,
    /// Lines whose device time was before the previous line's by more than
    /// [`RESTART_BACKSTEP`](super::RESTART_BACKSTEP): the device was reset.
    pub restarts: u64,
    /// Lines whose device time ran ahead of the last line taken by more than
    /// their arrival did plus [`RESTART_BACKSTEP`](super::RESTART_BACKSTEP), and that [`JUMP_CONFIRM`](super::JUMP_CONFIRM)
    /// did not confirm: refused, with no samples.
    pub time_jumps: u64,
    /// Header lines taken as such: the first one, a late one that named
    /// channels learned from data, and repeats of the names; with channels
    /// fixed by a device, the headers that agree with them.
    pub headers: u64,
    /// Binary frames whose checksum did not match what is stored in them:
    /// counted and not decoded.
    pub bad_checksums: u64,
    /// Binary frames of another length than the message's: counted and not
    /// decoded.
    pub short_frames: u64,
    /// With channels fixed by a device: header lines whose names differ from
    /// the device's, which are left out and keep the device's names.
    pub header_mismatches: u64,
}

/// The names, labels and units of a source's channels, in order: from a header, a
/// device file, or made up when nothing names them.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChannelNames {
    /// The channel-id segments, valid and unique (see [`crate::naming`]).
    pub names: Vec<String>,
    /// The label of each channel: what a header or a device file calls it.
    pub labels: Vec<String>,
    /// The unit of each channel.
    pub units: Vec<Option<String>>,
}

impl ChannelNames {
    /// Returns the names `ch1` to `ch<count>`, for channels that nothing
    /// names.
    pub(super) fn numbered(count: usize) -> Self {
        let names: Vec<String> = (1..=count).map(|number| format!("ch{number}")).collect();
        Self {
            labels: names.clone(),
            units: vec![None; count],
            names,
        }
    }
}
