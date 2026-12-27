//! # Channel Transitions
//!
//! Where an on/off or state channel changes its value: the changes themselves,
//! the runs of one value between them, and how both follow a channel that grows
//! and loses its front.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/channel/transitions.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Transition`], [`StateRun`] | struct | a change of value; a stretch over which one value holds |
//! | [`Channel::transitions`] | fn | every change, found once and kept, in chunks |
//! | [`Channel::transitions_to`] | fn | the exact time of each change into one value; the first sample is never a change |
//! | [`Channel::runs_in`] | fn | the runs that overlap a time range, exact at every zoom |
//! | [`Channel::code_index`] | fn | the index of the states among the transitions, for [`crate::lod::visible_runs`], built once |
//! | `extend`, `drop_before` | fn | the one rule that finds the changes, from any sample on; what a trim leaves of them |
//!
//! ## Design
//!
//! A channel built whole and one grown in batches have the same transitions,
//! because both are found by one function: a channel that is built continues an
//! empty list from its first sample.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::column`]; [`CodeIndex`] |
//! | Used by | [`Channel::append`], [`Channel::drop_front`]; [`crate::lod`], [`crate::compute`]; the plot's rows and events |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{Channel, DataView};
use crate::column::{Column, Samples, CHUNK};
use crate::lod::CodeIndex;
use crate::{TimeRange, Timestamp};

/// A change of an on/off or state channel's value: from `at` on it holds
/// `code` (0 or 1 for false or true, else the state's index into its
/// labels) until the next transition.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Transition {
    /// When the value starts.
    pub at: Timestamp,
    /// The value: 0 or 1 for an on/off channel, a state's code.
    pub code: u32,
}

/// A stretch over which an on/off or state channel holds one value, as
/// [`Channel::runs_in`] returns it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StateRun {
    /// When it starts: the sample that set the value.
    pub from: Timestamp,
    /// When it ends: the next change, or the last sample.
    pub to: Timestamp,
    /// The value, as in [`Transition::code`].
    pub code: u32,
}

/// Continues `found`, the transitions of the samples before `from`, over
/// the samples from there on; an on/off channel's codes are 0 and 1, and a
/// channel that is neither on/off nor a state has none.
pub(super) fn extend(
    found: &mut Column<Transition>,
    times: Samples<'_, Timestamp>,
    data: DataView<'_>,
    from: usize,
) {
    let times = times.range(from..);
    match data {
        DataView::Boolean(values) => extend_over(found, times, values.range(from..), u32::from),
        DataView::State { codes, .. } => {
            extend_over(found, times, codes.range(from..), |code| code);
        }
        _ => {}
    }
}

/// Continues `found`, the transitions of the samples before `times`, over
/// the samples `times` and `values` add after them: the first sample of all,
/// and each sample whose code (`code_of` its value) differs from the one
/// before. Samples sharing a time keep the last one's code, as
/// [`Channel::value_at_or_before`] reads it.
///
/// Both views are cut from columns whose chunks line up, so they are read a
/// pair of plain slices at a time.
fn extend_over<T: Copy>(
    found: &mut Column<Transition>,
    times: Samples<'_, Timestamp>,
    values: Samples<'_, T>,
    code_of: impl Fn(T) -> u32,
) {
    // The transitions found now wait here, and go into `found` a chunk's worth
    // at a time, so a sample costs a comparison with the last one, held in a
    // local, and not a read of the column.
    let mut pending: Vec<Transition> = Vec::new();
    let mut last = found.view().last().copied();
    let pieces = times.slices().zip(values.slices());
    let samples = pieces.flat_map(|(times, values)| {
        debug_assert_eq!(times.len(), values.len(), "the chunks line up");
        times.iter().zip(values)
    });
    for (&at, &value) in samples {
        let code = code_of(value);
        match last {
            Some(held) if held.at == at => {
                // The same time again: the last transition takes the new code,
                // which is rare, so `found` is made whole to take it.
                found.extend_from_slice(&pending);
                pending.clear();
                if let Some(held) = found.last_mut() {
                    held.code = code;
                }
                // The overwrite may have made it equal to the one before.
                let len = found.len();
                if len >= 2 && found.view()[len - 2].code == code {
                    found.pop();
                }
                last = found.view().last().copied();
            }
            Some(held) if held.code == code => {}
            _ => {
                let transition = Transition { at, code };
                if pending.capacity() == 0 {
                    pending.reserve(times.len().min(CHUNK));
                }
                pending.push(transition);
                last = Some(transition);
                if pending.len() >= CHUNK {
                    found.extend_from_slice(&pending);
                    pending.clear();
                }
            }
        }
    }
    found.extend_from_slice(&pending);
}

/// Drops the transitions before `first`, the time of the first sample that
/// remains, and returns how many leading chunks went with them. The state in
/// effect there is that of the last transition at or before it, which now
/// starts there. With no sample left there is none.
pub(super) fn drop_before(found: &mut Column<Transition>, first: Option<Timestamp>) -> usize {
    let chunks = found.chunks().len();
    if let Some(first) = first {
        let current = found.view().partition_point(|t| t.at <= first);
        found.drop_front(current.saturating_sub(1));
        if let Some(head) = found.first_mut() {
            head.at = first;
        }
    } else {
        *found = Column::new();
    }
    chunks - found.chunks().len().min(chunks)
}

impl Channel {
    /// Returns where an on/off or state channel's value changes, in time
    /// order: the first sample, then each change (see [`Transition`]); empty
    /// for other channels. Found on the first call, in `O(n)`, and kept, in
    /// chunks of its own.
    pub fn transitions(&self) -> Samples<'_, Transition> {
        self.transition_column().view()
    }

    /// Returns the transitions as the column they are kept in.
    pub(crate) fn transition_column(&self) -> &Column<Transition> {
        self.transitions.get_or_init(|| {
            let mut found = Column::new();
            extend(&mut found, self.times.view(), self.data.view(), 0);
            found
        })
    }

    /// Returns the exact time of each change *into* `code` (0 or 1 for an
    /// on/off channel, a state's code), in time order, over the whole
    /// channel: a sample whose value is `code` and whose previous sample's is
    /// not. The first sample is never a change, whatever its value; empty for
    /// other channels. Read from [`Channel::transitions`], in `O(changes)`.
    #[must_use]
    pub fn transitions_to(&self, code: u32) -> Vec<Timestamp> {
        self.transitions()
            .iter()
            .skip(1)
            .filter(|transition| transition.code == code)
            .map(|transition| transition.at)
            .collect()
    }

    /// Returns the index of the states among the transitions, for
    /// [`crate::lod::visible_runs`]. Built on the first call, in `O(n)`, and
    /// kept; a loader can build it off the UI thread.
    pub fn code_index(&self) -> &CodeIndex {
        self.code_index
            .get_or_init(|| CodeIndex::build(self.transition_column()))
    }

    /// Returns the runs of one value of an on/off or state channel that
    /// overlap `range` (a run covers `[from, to)`; the last, to the last
    /// sample, is closed), in time order: each from the sample that set its
    /// value to the next change (the last to the last sample). They are the
    /// samples' own values, not a summary, so they are the same at every
    /// zoom. Runs in `O(log n)` plus the runs returned; empty for other
    /// channels.
    #[must_use]
    pub fn runs_in(&self, range: &TimeRange) -> Vec<StateRun> {
        let transitions = self.transitions();
        let Some(last) = self.times.view().last().copied() else {
            return Vec::new();
        };
        // The run holding the range's start, or the first one after it.
        let first = transitions
            .partition_point(|transition| transition.at <= *range.start())
            .saturating_sub(1);
        transitions
            .range(first..)
            .iter()
            .enumerate()
            .take_while(|(_, transition)| transition.at <= *range.end())
            .map(|(offset, transition)| StateRun {
                from: transition.at,
                to: transitions
                    .get(first + offset + 1)
                    .map_or(last, |next| next.at),
                code: transition.code,
            })
            .filter(|run| run.to >= *range.start())
            .collect()
    }
}
