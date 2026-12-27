//! # Line decoder
//!
//! Turns one text frame, a line of delimited numbers as most microcontroller
//! firmware prints, into timestamped samples. It learns the layout from the
//! first usable line: a line whose fields are all text is a header naming the
//! channels, any other line gives them the names `ch1`, `ch2`, and so on. It
//! reads no clock: the arrival time is passed in with each line.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder.rs` | Core | Arturo de los Rios | 2026-11-21 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`LineDecoder`] | struct | [`LineDecoder::decode_line`] a frame into [`Decoded`] samples; [`LineDecoder::channels`], [`LineDecoder::take_relabel`] (the names a late header gave), [`LineDecoder::with_channels`] (channels fixed by a device) with [`LineDecoder::take_mismatch`], [`LineDecoder::stats`] |
//! | `line` | module | `Line`: the fields of a line, and what they hold |
//! | [`LineDecoderConfig`], [`TimeSource`], [`TimeUnit`] | struct, enums | the field delimiter and where time comes from: the host clock, or a first field of device time in a unit |
//! | [`Decoded`], [`ChannelNames`], [`LineStats`], [`RESTART_BACKSTEP`], [`JUMP_CONFIRM`] | re-exports | of [`super::decoded`] and [`super::clock`] |
//! | [`MAX_FIELDS`], [`MAX_NAME_LEN`] | const | the most fields a line may have; the longest channel name |
//!
//! ## Design
//!
//! - **Layout.** A header (a line whose fields are all non-empty and none
//!   reads as a number; `nan` and `inf` read as numbers) fixes the channels at
//!   once and gives no samples. With no header, the layout comes from **two
//!   consecutive non-blank data lines of the same width**: the first is held
//!   (counted once in `lines`), and when the second agrees both are decoded
//!   and the channels are `ch1`, `ch2`, ...; when it does not, the held line
//!   is one bad line and the new one is held in its place. So a stub at the
//!   start (stale bytes, a line glued to the middle of another) never fixes
//!   a wrong width; it costs one line of latency at the start and nothing
//!   after. A stream that sends one data line and then nothing yields no
//!   samples. Once the layout is known, a line with another number of fields
//!   is a bad line.
//! - **Fixed channels.** [`LineDecoder::with_channels`] gives the names,
//!   labels and units of a device before any line: the layout is known at the
//!   first sample, and a header-looking line is compared with it and never
//!   adopted. Its names (by the naming rule, a units suffix cut) equal to the
//!   device's make it a counted header; any other is a `header_mismatches`
//!   count, and the first is kept as text for [`LineDecoder::take_mismatch`].
//!   A line of other text than a header is read as values, as before.
//! - **Units.** As in a CSV file's header, a field ending in `[unit]` or
//!   `(unit)` gives the channel that unit and its name is what comes before
//!   it (`lat [ns]` is the channel `lat` in `ns`); the unit is cut to
//!   [`MAX_NAME_LEN`] characters.
//! - **A late header.** While the names were made up from data (`ch1`, `ch2`,
//!   ...), a later line of the same width that reads as a header names the
//!   channels and their units once ([`LineDecoder::take_relabel`]) and is
//!   counted as a header, not as a bad line; the channels keep their places.
//!   After that, a repeat of the same names is counted and ignored; a line of
//!   other text is read as values, as before (its text cells are bad cells).
//! - **Names.** A header's names are made channel-id segments and labels by
//!   the rule of [`crate::naming`], the one a CSV file's header uses: the
//!   segment is lowercase, every character outside `a-z 0-9 _ - .` becomes
//!   `_` (runs collapse), an empty name is `column`, the name is cut to
//!   [`MAX_NAME_LEN`] characters, and a name already taken gets `_2`, `_3`,
//!   and so on; the label is the header text as written. Channels named from
//!   data are `ch1`, `ch2`, ... with those as labels.
//! - **Values.** Every value is an `f64`. An empty field is a missing value:
//!   no sample. A field that is not a finite number (`abc`, `nan`, `inf`,
//!   `1e999`, `-`, `0x10`) is a bad cell: no sample, counted. A line with the
//!   wrong number of fields, or more than [`MAX_FIELDS`], is a bad line: no
//!   samples, counted. A line whose fields are all empty is blank.
//! - **Time.** With [`TimeSource::Host`] a sample is stamped with the arrival
//!   time passed in. With [`TimeSource::Column`] the first field is device
//!   time since some start, in the given unit, which the device clock
//!   (`clock/device_time.rs`) maps onto the host clock: a restart of the
//!   board is followed, and a line with a corrupted time gives no samples. A
//!   device time outside the range of a [`Timestamp`] (about 292 years either
//!   side of zero) is not a time: the line is a bad line. Samples are
//!   reported in arrival order.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`], [`super::clock`] (the device clock), [`super::decoded`], [`crate::naming`] (the naming rule) |
//! | Used by | [`crate::ingest`]; the live sources, which group the samples per channel to append to their channels |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod line;
#[cfg(test)]
mod tests;

pub use super::clock::{JUMP_CONFIRM, RESTART_BACKSTEP};
pub use super::decoded::{ChannelNames, Decoded, LineStats};
pub use crate::naming::MAX_NAME_LEN;
pub use crate::time::TimeUnit;

use super::clock::{ClockReport, DeviceTime};
use crate::Timestamp;
use line::{number, Line};

/// The most fields a line may have; a line with more is a bad line, so a
/// hostile line cannot make the decoder allocate without bound.
pub const MAX_FIELDS: usize = 4_096;

/// Where the time of a sample comes from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TimeSource {
    /// The arrival time passed to [`LineDecoder::decode_line`].
    #[default]
    Host,
    /// The first field of each line, device time since a start.
    Column(TimeUnit),
}

/// A line decoder's settings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LineDecoderConfig {
    /// The byte between fields: `b','` (the default), `b';'`, a tab or a space.
    pub delimiter: u8,
    /// Where time comes from.
    pub time: TimeSource,
}

impl Default for LineDecoderConfig {
    /// Comma-separated, stamped with the host clock.
    fn default() -> Self {
        Self {
            delimiter: b',',
            time: TimeSource::Host,
        }
    }
}

/// Decodes text lines into samples; see the [module documentation](self).
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::{Decoded, LineDecoder};
/// use octant_origin::Timestamp;
///
/// let mut decoder = LineDecoder::default();
/// let mut samples = Vec::new();
/// let now = Timestamp::from_nanos(5);
/// decoder.decode_line(b"temp,pressure", now, &mut samples);
/// decoder.decode_line(b"21.5,1.2", now, &mut samples);
/// assert_eq!(decoder.channels().unwrap().names, ["temp", "pressure"]);
/// assert_eq!(samples[1], Decoded { channel: 1, time: now, value: 1.2 });
/// ```
#[derive(Clone, Debug, Default)]
pub struct LineDecoder {
    /// The settings.
    config: LineDecoderConfig,
    /// What is known of the channels.
    layout: Layout,
    /// Maps device time onto the host clock.
    clock: DeviceTime,
    /// The counters.
    stats: LineStats,
    /// The channels a late header named, until taken.
    relabel: Option<ChannelNames>,
    /// The first header that differed from a device's channels, as text, until
    /// taken; later ones are only counted.
    mismatch: Option<String>,
}

/// What a decoder knows of the channels.
#[derive(Clone, Debug)]
enum Layout {
    /// Nothing yet. A data line, with its arrival, waits here for a second one
    /// of the same width, or for a header.
    Unknown(Option<(Vec<u8>, Timestamp)>),
    /// The channels, and what named them.
    Known(ChannelNames, NamedBy),
}

impl Default for Layout {
    fn default() -> Self {
        Self::Unknown(None)
    }
}

/// What named the channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NamedBy {
    /// Nothing: they are numbered, and a header may still name them.
    Number,
    /// A header line.
    Header,
    /// A device, whose names no header changes.
    Device,
}

impl LineDecoder {
    /// Creates a decoder.
    #[must_use]
    pub fn new(config: LineDecoderConfig) -> Self {
        Self {
            config,
            ..Self::default()
        }
    }

    /// Creates a decoder whose channels a device fixed: they are known before
    /// any line, a header line is compared with them and never adopted, and the
    /// first one that differs is kept for [`take_mismatch`](Self::take_mismatch).
    #[must_use]
    pub fn with_channels(config: LineDecoderConfig, channels: ChannelNames) -> Self {
        Self {
            config,
            layout: Layout::Known(channels, NamedBy::Device),
            ..Self::default()
        }
    }

    /// Returns the channels, once the layout is known.
    #[must_use]
    pub fn channels(&self) -> Option<&ChannelNames> {
        match &self.layout {
            Layout::Unknown(_) => None,
            Layout::Known(channels, _) => Some(channels),
        }
    }

    /// Returns the names and units a header line gave to channels that were
    /// numbered (`ch1`, `ch2`, ...), once, and `None` until then.
    pub fn take_relabel(&mut self) -> Option<ChannelNames> {
        self.relabel.take()
    }

    /// Returns the first header line, as text, whose names differed from the
    /// channels a device fixed; once, and `None` until then.
    pub fn take_mismatch(&mut self) -> Option<String> {
        self.mismatch.take()
    }

    /// Returns what the clock diagnostics have found: the drift of the
    /// device clock against the arrivals and the jitter of the arrivals.
    #[must_use]
    pub fn clock_report(&self) -> ClockReport {
        self.clock.clock_report()
    }

    /// Returns what the decoder has seen so far.
    #[must_use]
    pub fn stats(&self) -> LineStats {
        self.stats
    }

    /// Decodes one `line` (no line end) that arrived at `arrival`, appending
    /// its samples to `out`.
    pub fn decode_line(&mut self, line: &[u8], arrival: Timestamp, out: &mut Vec<Decoded>) {
        self.stats.lines += 1;
        let line = Line::new(line, self.config);
        if line.is_blank() {
            self.stats.blank += 1;
            return;
        }
        let Some(width) = line.width() else {
            self.stats.bad_lines += 1;
            return;
        };
        match &mut self.layout {
            Layout::Known(..) => self.read(line, width, arrival, out),
            Layout::Unknown(held) => {
                let held = held.take();
                self.learn(line, width, arrival, held.as_ref(), out);
            }
        }
    }

    /// Learns the channels from a line, and reads what can be read then: a
    /// header names them, and two data lines of the same width number them.
    /// `held` is the data line before, if one waits.
    fn learn(
        &mut self,
        line: Line<'_>,
        width: usize,
        arrival: Timestamp,
        held: Option<&(Vec<u8>, Timestamp)>,
        out: &mut Vec<Decoded>,
    ) {
        let held = held.map(|(text, arrival)| {
            let line = Line::new(text, self.config);
            (line, line.width().unwrap_or(0), *arrival)
        });
        if line.is_header() {
            self.stats.headers += 1;
            self.layout = Layout::Known(line.channels(), NamedBy::Header);
            if let Some((held, held_width, held_arrival)) = held {
                self.read(held, held_width, held_arrival, out);
            }
            return;
        }
        match held {
            Some((held, held_width, held_arrival)) if held_width == width => {
                self.layout = Layout::Known(ChannelNames::numbered(width), NamedBy::Number);
                self.read(held, width, held_arrival, out);
                self.read(line, width, arrival, out);
            }
            _ => {
                // A line held before this one was a stub (stale bytes, a glued
                // line): it is bad, and this one waits for a partner.
                self.stats.bad_lines += u64::from(held.is_some());
                self.layout = Layout::Unknown(Some((line.text().to_vec(), arrival)));
            }
        }
    }

    /// Reads a line of `width` fields once the channels are known.
    fn read(&mut self, line: Line<'_>, width: usize, arrival: Timestamp, out: &mut Vec<Decoded>) {
        let Layout::Known(channels, named_by) = &self.layout else {
            return;
        };
        let fits = width == channels.names.len();
        // A header of any width is compared with a device's channels.
        let comparable = fits || *named_by == NamedBy::Device;
        if comparable && line.is_header() && self.header_again(line) {
            return;
        }
        if !fits {
            self.stats.bad_lines += 1;
            return;
        }
        let time = match self.config.time {
            TimeSource::Host => arrival,
            TimeSource::Column(unit) => {
                let Some(device) = line.device_nanos(unit) else {
                    self.stats.bad_lines += 1;
                    return;
                };
                let Some(time) = self.clock.map(device, arrival, &mut self.stats) else {
                    return;
                };
                time
            }
        };
        self.clock.note(time, &mut self.stats);
        for (channel, field) in line.values().enumerate() {
            if field.is_empty() {
                continue;
            }
            if let Some(value) = number(field) {
                out.push(Decoded {
                    channel,
                    time,
                    value,
                });
                self.stats.samples += 1;
            } else {
                self.stats.bad_cells += 1;
            }
        }
    }

    /// Handles a header that comes when the channels are known. It names them
    /// while they are numbered; one that repeats their names is only counted;
    /// one that differs from a device's is a mismatch, and the first of these
    /// is kept as text. Returns `false` for any other, which is then read as a
    /// line of values: its text cells are bad cells.
    fn header_again(&mut self, line: Line<'_>) -> bool {
        let Layout::Known(channels, named_by) = &mut self.layout else {
            return false;
        };
        let header = line.channels();
        match named_by {
            NamedBy::Number => {
                *channels = header.clone();
                *named_by = NamedBy::Header;
                self.relabel = Some(header);
            }
            NamedBy::Header | NamedBy::Device if header.names == channels.names => {}
            NamedBy::Header => return false,
            NamedBy::Device => {
                if self.stats.header_mismatches == 0 {
                    self.mismatch = Some(crate::text::from_bytes(line.text()).into_owned());
                }
                self.stats.header_mismatches += 1;
                return true;
            }
        }
        self.stats.headers += 1;
        true
    }
}
