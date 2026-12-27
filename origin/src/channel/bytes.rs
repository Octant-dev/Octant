//! # A Channel's Bytes
//!
//! What a channel costs in memory: what its samples need, and what was
//! allocated for them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/bytes.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Channel::used_bytes`] | fn | the bytes a channel holds, counted from the lengths of its columns and built caches (not what the allocator reserved) |
//! | [`Channel::allocated_bytes`] | fn | the bytes it has allocated, from the capacities its columns report |
//! | [`Channel::largest_allocation_bytes`] | fn | its largest single allocation: a chunk, however long the channel is |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Column`]; [`CodeIndex`]; [`crate::lod::Numeric`] |
//! | Used by | the app's memory bound and the size it shows for a source; the memory tests |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Channel;
use crate::column::Column;
use crate::lod::CodeIndex;
use crate::Timestamp;

/// A gap, as the list of them holds it.
type Gap = (Timestamp, Timestamp);

impl Channel {
    /// Returns the bytes the channel holds, counted from the lengths of its
    /// columns and of the caches built so far (the numeric view, the gaps, the
    /// transitions and their index): what its samples cost, not what the allocator reserved
    /// ([`Channel::allocated_bytes`]). A time column shared with other
    /// channels is counted in full.
    #[must_use]
    pub fn used_bytes(&self) -> usize {
        let numeric = self.numeric.get().and_then(Option::as_ref);
        self.times.used_bytes()
            + self.data.used_bytes()
            + numeric.map_or(0, |numeric| numeric.used_bytes())
            + self
                .gaps
                .get()
                .map_or(0, |list| list.gaps.len() * size_of::<Gap>())
            + self.transitions.get().map_or(0, Column::used_bytes)
            + self.code_index.get().map_or(0, CodeIndex::used_bytes)
    }

    /// Returns the bytes the channel has allocated, from the capacities its
    /// columns and the caches built so far (the numeric view, the gaps, the
    /// transitions and their index) report: what the allocator was asked for,
    /// not what the samples need ([`Channel::used_bytes`]). A chunk shared with
    /// another channel or a snapshot is counted in full by each. Text counts
    /// its strings' handles, not their contents. It is what the memory bound of
    /// a live channel is checked against.
    #[must_use]
    pub fn allocated_bytes(&self) -> usize {
        let numeric = self.numeric.get().and_then(Option::as_ref);
        self.times.capacity_bytes()
            + self.data.capacity_bytes()
            + numeric.map_or(0, |numeric| numeric.capacity_bytes())
            + self
                .gaps
                .get()
                .map_or(0, |list| list.gaps.capacity() * size_of::<Gap>())
            + self.transitions.get().map_or(0, Column::capacity_bytes)
            + self.code_index.get().map_or(0, CodeIndex::capacity_bytes)
    }

    /// Returns the bytes of the largest single allocation of the time and
    /// value columns: a chunk, however long the channel is.
    #[must_use]
    pub fn largest_allocation_bytes(&self) -> usize {
        self.times
            .largest_chunk_bytes()
            .max(self.data.largest_chunk_bytes())
    }
}
