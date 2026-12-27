//! # Level of Detail: States
//!
//! Which states are among any stretch of a channel's transitions, without
//! scanning it: mipmaps of masks with a bit for each state.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/lod/codes.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`CodeIndex`] | struct | the masks over a state channel's transitions, one mipmap for each chunk of them, built once and grown in place |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Column`], [`CHUNK`]; [`Transition`] |
//! | Used by | [`super::visible_runs`]; [`Channel::code_index`](crate::Channel::code_index) holds it |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::BLOCK;
use crate::column::{Column, CHUNK};
use crate::Transition;
use std::ops::Range;
use std::sync::Arc;

/// Codes below this fit a bit mask.
const MASK_CODES: u32 = 64;

/// The states found in a stretch of transitions: the codes below
/// [`MASK_CODES`] as a mask, the others listed.
#[derive(Default)]
struct Found {
    /// The codes below [`MASK_CODES`], one bit each.
    mask: u64,
    /// The other codes, in the order met, with repeats.
    wide: Vec<u32>,
}

impl Found {
    /// Adds the codes of `transitions`, scanned one by one.
    fn scan(&mut self, transitions: &[Transition]) {
        for transition in transitions {
            if transition.code < MASK_CODES {
                self.mask |= 1 << transition.code;
            } else {
                self.wide.push(transition.code);
            }
        }
    }

    /// Returns the sorted codes found.
    fn into_codes(mut self) -> Vec<u32> {
        let mut codes: Vec<u32> = (0..MASK_CODES)
            .filter(|bit| self.mask >> bit & 1 == 1)
            .collect();
        self.wide.sort_unstable();
        self.wide.dedup();
        codes.extend(self.wide);
        codes
    }
}

/// A mipmap of state-code masks over the transitions of one chunk. Level 0
/// holds one mask per [`BLOCK`] transitions, each higher level one per
/// [`BLOCK`] masks of the one below. Grown in place by
/// [`ChunkMasks::extend`] when transitions are appended, in time proportional
/// to the new transitions and the levels. A chunk with a code of 64 or more
/// (possible through [`crate::Channel::state`] and a live state channel, not from
/// the CSV importer) has no masks and is answered by scanning, which stays
/// correct.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct ChunkMasks {
    /// The masks, finest level first; empty when a code is too large.
    levels: Vec<Vec<u64>>,
    /// The position of the first transition whose code is 64 or more, if
    /// there is one.
    first_wide: Option<usize>,
}

/// Returns the mask of the codes of `transitions`, which are all below
/// [`MASK_CODES`].
fn mask_of(transitions: &[Transition]) -> u64 {
    transitions.iter().fold(0, |mask, t| mask | 1 << t.code)
}

/// Returns the codes that are in any of `masks`.
fn union_of(masks: &[u64]) -> u64 {
    masks.iter().fold(0, |all, mask| all | mask)
}

impl ChunkMasks {
    /// Builds the masks over the codes of `transitions`.
    fn build(transitions: &[Transition]) -> Self {
        let mut masks = Self::default();
        masks.extend(transitions, 0);
        masks
    }

    /// Brings the masks up to date with `transitions` after an append, given
    /// that `transitions[..from]` are the ones they were built over and
    /// unchanged. An append may overwrite or remove the last transition it
    /// found, so `from` is one before the old count. The result equals
    /// [`ChunkMasks::build`] over `transitions`; the cost is that of the
    /// blocks from `from` on and the blocks above them.
    fn extend(&mut self, transitions: &[Transition], from: usize) {
        if self.first_wide.is_some_and(|first| first < from) {
            // A wide code before the change is still there.
            return;
        }
        // With no masks to go on from, all are made: these are the first, or
        // the one wide code there was lies in the changed part.
        let from = if self.levels.is_empty() { 0 } else { from };
        let from = from.min(transitions.len());
        let wide = |transition: &Transition| transition.code >= MASK_CODES;
        self.first_wide = transitions[from..]
            .iter()
            .position(wide)
            .map(|at| from + at);
        if self.first_wide.is_some() {
            self.levels = Vec::new();
            return;
        }
        if self.levels.is_empty() {
            self.levels.push(Vec::new());
        }
        let mut changed = from / BLOCK;
        self.levels[0].truncate(changed);
        self.levels[0].extend(transitions[changed * BLOCK..].chunks(BLOCK).map(mask_of));
        let mut at = 0;
        while self.levels[at].len() > 1 {
            if self.levels.len() == at + 1 {
                self.levels.push(Vec::new());
            }
            changed /= BLOCK;
            let (below, above) = self.levels.split_at_mut(at + 1);
            above[0].truncate(changed);
            above[0].extend(below[at][changed * BLOCK..].chunks(BLOCK).map(union_of));
            at += 1;
        }
        // The top level holds at most one mask; levels above it are gone.
        self.levels.truncate(at + 1);
    }

    /// Adds to `found` the codes among `transitions[range]`.
    fn scan(&self, transitions: &[Transition], range: Range<usize>, found: &mut Found) {
        if self.first_wide.is_some() {
            found.scan(&transitions[range]);
            return;
        }
        let (mut low, mut high) = (range.start, range.end);
        // The unaligned ends are scanned in the transitions themselves.
        while low < high && low % BLOCK != 0 {
            found.mask |= 1 << transitions[low].code;
            low += 1;
        }
        while low < high && high % BLOCK != 0 {
            high -= 1;
            found.mask |= 1 << transitions[high].code;
        }
        // Then, level by level, in the masks.
        let (mut low, mut high) = (low / BLOCK, high / BLOCK);
        for level in &self.levels {
            if low >= high {
                break;
            }
            while low < high && low % BLOCK != 0 {
                found.mask |= level[low];
                low += 1;
            }
            while low < high && high % BLOCK != 0 {
                high -= 1;
                found.mask |= level[high];
            }
            (low, high) = (low / BLOCK, high / BLOCK);
        }
    }
}

/// An index of the states among a channel's transitions, so the states
/// present in any stretch of transitions are found without scanning it: one
/// set of masks for each chunk of the transitions (see [`ChunkMasks`]). Built
/// once per channel, in `O(transitions)`, and then grown in place by
/// [`CodeIndex::extend`] when transitions are appended, and let go of a chunk
/// at a time when the front of the channel is dropped. A chunk that is shared
/// with a snapshot keeps its masks shared too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CodeIndex {
    /// The masks of each chunk of the transitions, oldest first.
    chunks: Vec<Arc<ChunkMasks>>,
}

impl CodeIndex {
    /// Builds the index over the chunks of `transitions`.
    pub(crate) fn build(transitions: &Column<Transition>) -> Self {
        Self {
            chunks: transitions
                .chunks()
                .iter()
                .map(|chunk| Arc::new(ChunkMasks::build(chunk)))
                .collect(),
        }
    }

    /// Brings the index up to date with `transitions` after an append, given
    /// that its first `from` transitions are the ones it was built over and
    /// unchanged. An append may overwrite or remove the last transition it
    /// found, so `from` is one before the old count. The result equals
    /// [`CodeIndex::build`] over `transitions`; the cost is that of the
    /// blocks of the chunk that holds `from`, from there on, and of the
    /// chunks that were added.
    #[allow(
        clippy::needless_range_loop,
        reason = "the position also says which chunk of masks is meant"
    )]
    pub(crate) fn extend(&mut self, transitions: &Column<Transition>, from: usize) {
        let chunks = transitions.chunks();
        self.chunks.truncate(chunks.len());
        let physical = transitions.head() + from.min(transitions.len());
        let first = (physical / CHUNK).min(chunks.len());
        for at in first.min(self.chunks.len())..chunks.len() {
            let from = if at == first { physical % CHUNK } else { 0 };
            match self.chunks.get_mut(at) {
                Some(masks) => Arc::make_mut(masks).extend(&chunks[at], from),
                None => self.chunks.push(Arc::new(ChunkMasks::build(&chunks[at]))),
            }
        }
    }

    /// Returns the bytes of the masks the index holds.
    pub(crate) fn used_bytes(&self) -> usize {
        self.levels()
            .map(|level| level.len() * std::mem::size_of::<u64>())
            .sum()
    }

    /// Returns the bytes the masks have room for.
    pub(crate) fn capacity_bytes(&self) -> usize {
        self.levels()
            .map(|level| level.capacity() * std::mem::size_of::<u64>())
            .sum()
    }

    /// Returns every level of the masks of every chunk.
    fn levels(&self) -> impl Iterator<Item = &Vec<u64>> {
        self.chunks.iter().flat_map(|chunk| chunk.levels.iter())
    }

    /// Lets go of the masks of the first `count` chunks, which the
    /// transitions let go of.
    pub(crate) fn drop_chunks(&mut self, count: usize) {
        self.chunks.drain(..count.min(self.chunks.len()));
    }

    /// Returns the sorted codes among `transitions[range]`, of the column
    /// this index was built over.
    #[allow(
        clippy::needless_range_loop,
        reason = "the position also says which chunk of masks is meant"
    )]
    pub(super) fn codes(&self, transitions: &Column<Transition>, range: Range<usize>) -> Vec<u32> {
        let mut found = Found::default();
        let (start, end) = (
            transitions.head() + range.start,
            transitions.head() + range.end,
        );
        if start < end {
            let chunks = transitions.chunks();
            for at in start / CHUNK..=(end - 1) / CHUNK {
                let low = start.saturating_sub(at * CHUNK);
                let high = (end - at * CHUNK).min(chunks[at].len());
                self.chunks[at].scan(&chunks[at], low..high, &mut found);
            }
        }
        found.into_codes()
    }
}
