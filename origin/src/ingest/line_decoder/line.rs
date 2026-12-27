//! # A Line of Text Fields
//!
//! Cuts a line into fields and says what they are: a time, values, or the
//! header of the channels.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/line_decoder/line.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Line` | struct | the fields of a line, their count, the time and the names in them |
//! | `number` | fn | the finite number in a field |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::naming`], [`crate::text`], [`TimeUnit`] |
//! | Used by | [`super::LineDecoder`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{LineDecoderConfig, TimeSource, MAX_FIELDS, MAX_NAME_LEN};
use crate::ingest::decoded::ChannelNames;
use crate::naming::{name_and_unit, names};
use crate::TimeUnit;

/// A line, cut into fields at its delimiter.
#[derive(Clone, Copy)]
pub(super) struct Line<'a> {
    /// The line, with no line end.
    text: &'a [u8],
    /// The byte between two fields.
    delimiter: u8,
    /// How many of the first fields are the time: one or none.
    time_fields: usize,
}

impl<'a> Line<'a> {
    /// Returns the line in `text`, written as `config` says.
    pub(super) fn new(text: &'a [u8], config: LineDecoderConfig) -> Self {
        Self {
            text,
            delimiter: config.delimiter,
            time_fields: usize::from(config.time != TimeSource::Host),
        }
    }

    /// Returns the line as it came.
    pub(super) fn text(self) -> &'a [u8] {
        self.text
    }

    /// Returns every field, without the spaces around it.
    fn fields(self) -> impl Iterator<Item = &'a [u8]> {
        let fields = self.text.split(move |byte| *byte == self.delimiter);
        fields.map(<[u8]>::trim_ascii)
    }

    /// Returns the fields after the time: one for each channel.
    pub(super) fn values(self) -> impl Iterator<Item = &'a [u8]> {
        self.fields().skip(self.time_fields)
    }

    /// Returns how many channels the line has a field for; `None` when it has
    /// none, or more than [`MAX_FIELDS`] fields.
    pub(super) fn width(self) -> Option<usize> {
        let fields = self.fields().take(MAX_FIELDS + 1).count();
        let width = fields.checked_sub(self.time_fields)?;
        (width > 0 && fields <= MAX_FIELDS).then_some(width)
    }

    /// Whether every field is empty.
    pub(super) fn is_blank(self) -> bool {
        self.fields().all(<[u8]>::is_empty)
    }

    /// Whether the line is a header: every field is text, and none reads as a
    /// number, finite or not.
    pub(super) fn is_header(self) -> bool {
        self.fields()
            .all(|field| !field.is_empty() && read::<f64>(field).is_none())
    }

    /// Returns the channels the line names as a header: a trailing `[unit]` or
    /// `(unit)` is the unit, as in a CSV file's header, and the rest is the
    /// name, which [`crate::naming::names`] makes a unique segment and a label.
    pub(super) fn channels(self) -> ChannelNames {
        let texts: Vec<_> = self.values().map(crate::text::from_bytes).collect();
        let (texts, units): (Vec<_>, Vec<_>) = texts.iter().map(|text| name_and_unit(text)).unzip();
        let cut = |unit: &str| unit.chars().take(MAX_NAME_LEN).collect();
        let parts = names(texts).into_iter();
        let (names, labels) = parts.map(|name| (name.segment, name.label)).unzip();
        ChannelNames {
            names,
            labels,
            units: units.into_iter().map(|unit| unit.map(cut)).collect(),
        }
    }

    /// Returns the device time in the first field as nanoseconds, if it is a
    /// finite number of `unit`s within the range of a [`Timestamp`](crate::Timestamp)
    /// (about 292 years either side of zero). Whole numbers are exact; others
    /// are rounded to a nanosecond.
    #[allow(
        clippy::cast_possible_truncation,
        reason = "a float beyond the range saturates and is then refused; the rest is rounded to a nanosecond"
    )]
    pub(super) fn device_nanos(self, unit: TimeUnit) -> Option<i128> {
        let field = self.fields().next()?;
        let nanos = if let Some(whole) = read::<i64>(field) {
            i128::from(whole) * i128::from(unit.nanos())
        } else {
            (number(field)? * unit.nanos() as f64).round() as i128
        };
        // Within the range, every sum and difference with a host time fits.
        i64::try_from(nanos).ok().map(i128::from)
    }
}

/// Returns the finite number `field` holds, if it holds one.
pub(super) fn number(field: &[u8]) -> Option<f64> {
    read(field).filter(|value: &f64| value.is_finite())
}

/// Reads all of `field` as a `T`.
fn read<T: std::str::FromStr>(field: &[u8]) -> Option<T> {
    std::str::from_utf8(field).ok()?.parse().ok()
}
