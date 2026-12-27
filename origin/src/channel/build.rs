//! # Building a Channel
//!
//! The ways to make a channel from columns or pairs, and to give it its label
//! and metadata.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/build.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Channel::new`] | fn | from columns; validates lengths and state codes; sorts by time (stable) |
//! | [`Channel::with_shared_times`] | fn | on a time column shared with other channels, such as the columns of one recording |
//! | [`Channel::float`], [`Channel::integer`], [`Channel::boolean`], [`Channel::text`], [`Channel::state`] | fn | from `(time, value)` pairs of one type |
//! | [`Channel::with_label`], [`Channel::with_id`], [`Channel::with_meta`], [`Channel::with_unit`] | fn | the channel with another label, id, metadata or unit |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ChannelData`]; [`Column`] |
//! | Used by | [`crate::csv`], [`crate::ingest`]; every test that needs a channel |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::data::StoredData;
use super::{Channel, ChannelData, ChannelError};
use crate::column::Column;
use crate::{ChannelId, ChannelMeta, Timestamp};
use std::sync::OnceLock;

impl Channel {
    /// Builds a channel from a time column and a value column, sorting both
    /// by time. The label defaults to the id's last segment.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelError::LengthMismatch`] when the columns differ in
    /// length, and [`ChannelError::StateCodeOutOfRange`] when a state code
    /// has no label.
    pub fn new(
        id: ChannelId,
        times: Vec<Timestamp>,
        data: ChannelData,
    ) -> Result<Self, ChannelError> {
        data.check_len(times.len())?;
        data.check_codes()?;
        Ok(Self::sorted(id, times, data))
    }

    /// Builds a channel on `times`, a time column it may share with other
    /// channels sampled at the same instants, such as the columns of one
    /// recording. The label defaults to the id's last segment.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelError::LengthMismatch`] when the columns differ in
    /// length, [`ChannelError::StateCodeOutOfRange`] when a state code has no
    /// label, and [`ChannelError::UnsortedTimes`] when `times` is not in
    /// ascending order (a shared column cannot be reordered for one channel).
    pub fn with_shared_times(
        id: ChannelId,
        times: Column<Timestamp>,
        data: ChannelData,
    ) -> Result<Self, ChannelError> {
        data.check_len(times.len())?;
        data.check_codes()?;
        if !times.view().is_sorted() {
            return Err(ChannelError::UnsortedTimes);
        }
        let data = StoredData::new(data, times.head());
        Ok(Self::assemble(id, times, data))
    }

    /// Builds a floating-point channel from `(time, value)` pairs.
    #[must_use]
    pub fn float(id: ChannelId, samples: impl IntoIterator<Item = (Timestamp, f64)>) -> Self {
        let (times, values): (Vec<Timestamp>, Vec<_>) = samples.into_iter().unzip();
        Self::sorted(id, times, ChannelData::Float(values))
    }

    /// Builds an integer channel from `(time, value)` pairs.
    #[must_use]
    pub fn integer(id: ChannelId, samples: impl IntoIterator<Item = (Timestamp, i64)>) -> Self {
        let (times, values): (Vec<Timestamp>, Vec<_>) = samples.into_iter().unzip();
        Self::sorted(id, times, ChannelData::Integer(values))
    }

    /// Builds a boolean channel from `(time, value)` pairs.
    #[must_use]
    pub fn boolean(id: ChannelId, samples: impl IntoIterator<Item = (Timestamp, bool)>) -> Self {
        let (times, values): (Vec<Timestamp>, Vec<_>) = samples.into_iter().unzip();
        Self::sorted(id, times, ChannelData::Boolean(values))
    }

    /// Builds a text channel from `(time, value)` pairs.
    #[must_use]
    pub fn text(id: ChannelId, samples: impl IntoIterator<Item = (Timestamp, String)>) -> Self {
        let (times, values): (Vec<Timestamp>, Vec<_>) = samples.into_iter().unzip();
        Self::sorted(id, times, ChannelData::Text(values))
    }

    /// Builds a state channel from `labels` and `(time, code)` pairs, where
    /// each code indexes `labels`.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelError::StateCodeOutOfRange`] when a code has no
    /// label.
    pub fn state(
        id: ChannelId,
        labels: Vec<String>,
        samples: impl IntoIterator<Item = (Timestamp, u32)>,
    ) -> Result<Self, ChannelError> {
        let (times, codes) = samples.into_iter().unzip();
        Self::new(
            id,
            times,
            ChannelData::State {
                codes,
                labels: labels.into(),
            },
        )
    }

    /// Sorts already-validated columns by time (stable) and builds the
    /// channel.
    ///
    /// Recorded data almost always arrives in time order, so an `O(n)` check
    /// skips the sort, and the copy of both columns, in that common case.
    fn sorted(id: ChannelId, mut times: Vec<Timestamp>, mut data: ChannelData) -> Self {
        if !times.is_sorted() {
            let mut order: Vec<usize> = (0..times.len()).collect();
            order.sort_by_key(|&index| times[index]);
            times = order.iter().map(|&index| times[index]).collect();
            data.permute(&order);
        }
        Self::assemble(id, Column::from_vec(times), StoredData::new(data, 0))
    }

    /// Puts a channel together from columns that fit, with no cache built and
    /// the label its id gives.
    fn assemble(id: ChannelId, times: Column<Timestamp>, data: StoredData) -> Self {
        Self {
            label: id.name().to_owned(),
            id,
            meta: ChannelMeta::default(),
            times,
            data,
            numeric: OnceLock::new(),
            gaps: OnceLock::new(),
            transitions: OnceLock::new(),
            code_index: OnceLock::new(),
        }
    }

    /// Replaces the display label.
    #[must_use]
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }

    /// Returns the channel under another id; the label follows when it was
    /// the old id's last segment. Nothing is copied.
    #[must_use]
    pub fn with_id(mut self, id: ChannelId) -> Self {
        if self.label == self.id.name() {
            id.name().clone_into(&mut self.label);
        }
        self.id = id;
        self
    }

    /// Replaces the metadata.
    #[must_use]
    pub fn with_meta(mut self, meta: ChannelMeta) -> Self {
        self.meta = meta;
        self
    }

    /// Sets the display unit.
    #[must_use]
    pub fn with_unit(mut self, unit: impl Into<String>) -> Self {
        self.meta.unit = Some(unit.into());
        self
    }
}
