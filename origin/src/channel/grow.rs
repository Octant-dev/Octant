//! # A Growing Channel
//!
//! How a channel that is fed live takes samples at its end and lets go of them
//! at its front, with everything derived from them kept up to date in place.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/grow.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Channel::append`] | fn | adds a batch at the end; all or nothing |
//! | [`Channel::drop_front`] | fn | drops the oldest samples, in whole blocks |
//! | [`Channel::trim_to`] | fn | lets go of whole chunks and moves nothing, keeping a live channel under its length and a chunk |
//! | [`Channel::reserve_open_chunk`] | fn | reserves the open chunk of every column whole, for a channel that is fed live |
//! | [`Channel::grow_state_labels`] | fn | a longer list of state names that begins with the one held |
//!
//! ## Design
//!
//! A cache that is built follows in time proportional to the batch, and one that is
//! not stays unbuilt, so a grown channel answers every query as one built whole from
//! the same samples. The gaps are the exception; see `gaps.rs`.
//!
//! A live channel keeps a window of its data: [`Channel::trim_to`] lets go of
//! the leading chunks it can spare, whole ones only, so no sample moves and a
//! channel holds fewer than its window and a chunk, and has allocated at most
//! its window and two chunks (the open chunk is reserved whole). [`Channel::drop_front`]
//! removes whole blocks (see [`crate::lod::BLOCK`]) so the indexes keep the
//! summaries they have.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::ChannelData`]; the numeric view ([`crate::lod::Numeric`]), the transitions, their index and the gaps, each of which knows how to follow |
//! | Used by | [`crate::ingest`] (live sources and recordings); the app's live door |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::data::StoredData;
use super::{transitions, Channel, ChannelData, ChannelError};
use crate::column::CHUNK;
use crate::convert::MAX_STATE_CODES;
use crate::lod::BLOCK;
use crate::Timestamp;
use std::sync::Arc;

impl Channel {
    /// Appends samples at the end of the channel, as live data arrives.
    ///
    /// `times` and `data` are one batch: the same length, ascending, none
    /// before the channel's last time (equal times are allowed, as in
    /// [`Channel::new`]), of the channel's value type, and for a state
    /// channel with the channel's own labels. An empty batch changes nothing.
    ///
    /// The channel's caches follow in place instead of being rebuilt, when
    /// they are built; when they are not, they stay unbuilt and are exact on
    /// first use. The numeric view and its indexes, the transitions and the
    /// state-mask index are brought up to date in `O(batch)`; the gaps are
    /// judged against the median found earlier, see [`Channel::gaps`].
    ///
    /// The chunks may be shared with other channels, as one recording's time
    /// column is, or with a snapshot. A full chunk is never written; the open
    /// one, when shared, is copied once (`O(chunk)`), and the channel owns the
    /// copy from then on; the others keep theirs.
    ///
    /// # Errors
    ///
    /// All-or-nothing: on `Err` the channel is unchanged.
    /// [`ChannelError::LengthMismatch`] when the batch's columns differ in
    /// length; [`ChannelError::TypeMismatch`] when its value type, or a state
    /// batch's labels, differ from the channel's;
    /// [`ChannelError::UnsortedTimes`] when the batch is not ascending or
    /// starts before the channel's last time;
    /// [`ChannelError::StateCodeOutOfRange`] for a code with no label.
    pub fn append(&mut self, times: &[Timestamp], data: ChannelData) -> Result<(), ChannelError> {
        data.check_len(times.len())?;
        if !self.data.accepts(&data) {
            return Err(ChannelError::TypeMismatch {
                expected: self.data.value_type(),
                found: data.value_type(),
            });
        }
        let starts_late = match (self.times.view().last(), times.first()) {
            (Some(last), Some(first)) => first >= last,
            _ => true,
        };
        if !times.is_sorted() || !starts_late {
            return Err(ChannelError::UnsortedTimes);
        }
        data.check_codes()?;
        if times.is_empty() {
            return Ok(());
        }
        let old_len = self.times.len();
        self.times.extend_from_slice(times);
        self.data.extend(data);
        self.extend_caches(old_len);
        Ok(())
    }

    /// Removes the oldest `count` samples, rounded down to a whole number of
    /// blocks ([`crate::lod::BLOCK`], 32 samples) so the indexes stay
    /// aligned, and returns how many were removed. A count above the length is
    /// the length; a partial last block is never removed, so fewer than a
    /// block may remain.
    ///
    /// The caches that are built follow in place, none is reset or rebuilt
    /// from the samples: the numeric view lets go of the chunks the front has
    /// passed and makes its summaries over the others again; the transitions
    /// drop those before the new first sample and the first that remains keeps
    /// the state in effect; the gaps that start before the new first sample
    /// go. After it the channel equals one built from the samples that
    /// remain, except that the gaps may be stale until
    /// [`Channel::refresh_gaps`], as after [`Channel::append`]. No sample
    /// moves: the cost is that of the chunks freed (and of the gaps and
    /// summaries over chunks), whatever the length.
    pub fn drop_front(&mut self, count: usize) -> usize {
        let count = count.min(self.len()) / BLOCK * BLOCK;
        if count == 0 {
            return 0;
        }
        self.times.drop_front(count);
        self.data.drop_front(count);
        self.drop_front_from_caches(count);
        count
    }

    /// Lets go of the leading chunks the channel can spare, whole ones only,
    /// so that at least `max_samples` remain, and returns how many samples
    /// were removed. It does nothing until a whole chunk can go, so most
    /// calls remove nothing, and a channel holds fewer than `max_samples`
    /// and a chunk once it has been trimmed.
    pub fn trim_to(&mut self, max_samples: usize) -> usize {
        let Some(spare) = self.len().checked_sub(max_samples) else {
            return 0;
        };
        // Dropping `chunks` leading chunks removes `chunks * CHUNK - head`
        // samples: the first chunk's dropped samples are already gone.
        let chunks = (spare + self.times.head()) / CHUNK;
        if chunks == 0 {
            return 0;
        }
        self.drop_front(chunks * CHUNK - self.times.head())
    }

    /// Reserves the open chunk of every column that is built whole, so that
    /// appending up to the chunk's end never reallocates: for a channel that
    /// is fed live, once after each batch (it opens the next chunk as the
    /// last one fills). A chunk that a snapshot shares is copied, reserved,
    /// then. A channel built from a file never calls it, and keeps its last
    /// chunk exact-sized. It also makes the columns keep a chunk a trim lets
    /// go of, to open the next in.
    pub fn reserve_open_chunk(&mut self) {
        self.times.reserve_open_chunk();
        self.data.reserve_open_chunk();
        if let Some(found) = self.transitions.get_mut() {
            found.keep_freed_chunk();
        }
        if let Some(Some(numeric)) = self.numeric.get_mut() {
            Arc::make_mut(numeric).reserve_open_chunk();
        }
    }

    /// Replaces the state labels of a state channel with a longer list that
    /// begins with the old one, so every code, the index and the transitions
    /// stay valid; later appends use the new labels. Never more than
    /// [`MAX_STATE_CODES`] labels.
    ///
    /// # Errors
    ///
    /// Returns [`ChannelError::StateLabelsNotExtended`] when the channel is
    /// not a state, when `labels` does not begin with the channel's labels,
    /// or when there would be more than [`MAX_STATE_CODES`].
    pub fn grow_state_labels(&mut self, labels: Arc<[String]>) -> Result<(), ChannelError> {
        let StoredData::State { labels: held, .. } = &mut self.data else {
            return Err(ChannelError::StateLabelsNotExtended);
        };
        if labels.len() > MAX_STATE_CODES || !labels.starts_with(held) {
            return Err(ChannelError::StateLabelsNotExtended);
        }
        *held = labels;
        Ok(())
    }

    /// Brings the caches that are built up to date after samples were
    /// appended to the columns, which held `old_len` before. Never resets a
    /// cache, and leaves an unbuilt one unbuilt.
    fn extend_caches(&mut self, old_len: usize) {
        if let Some(Some(numeric)) = self.numeric.get_mut() {
            Arc::make_mut(numeric).extend(&self.data, &self.times, old_len);
        }
        if let Some(found) = self.transitions.get_mut() {
            // The append may overwrite or drop the last transition it found.
            let unchanged = found.len().saturating_sub(1);
            transitions::extend(found, self.times.view(), self.data.view(), old_len);
            if let Some(index) = self.code_index.get_mut() {
                index.extend(found, unchanged);
            }
        }
        if let Some(list) = self.gaps.get_mut() {
            Arc::make_mut(list).extend(self.times.view(), old_len);
        }
    }

    /// Brings the caches that are built up to date after the first `count`
    /// samples were removed from the columns.
    fn drop_front_from_caches(&mut self, count: usize) {
        let first = self.times.view().first().copied();
        if let Some(Some(numeric)) = self.numeric.get_mut() {
            Arc::make_mut(numeric).drop_front(count);
        }
        if let Some(found) = self.transitions.get_mut() {
            let freed = transitions::drop_before(found, first);
            if let Some(index) = self.code_index.get_mut() {
                index.drop_chunks(freed);
            }
        }
        if let Some(list) = self.gaps.get_mut() {
            Arc::make_mut(list).drop_front(first);
        }
    }
}
