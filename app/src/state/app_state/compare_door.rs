//! # Compare door
//!
//! The state's side of comparing two sources: the intent `Compare`, which
//! opens plots that overlay the channels the two have in common and a plot
//! of their differences under them; the derived source that holds the
//! differences; and the jobs that compute them on a worker. A difference is
//! recomputed when the offset of either source changes, and goes with either
//! source when it is removed. The workspace keeps the definitions and not the
//! values; they are computed again when the sources have opened.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/compare_door.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `AppState::compare` | fn | the intent `Compare`: the plots of the channels in common, the differences, and their jobs; a notice and nothing else when no channel is in common |
//! | [`AppState::differences`], [`AppState::differences_running`] | fn | the differences and how many are being computed |
//! | `AppState::take_difference_jobs_up_to` | fn | at most that many jobs for the differences that wait, the oldest first, with snapshots of their channels (they share every chunk, so taking one copies none) made only now, for the runner to start; the rest wait in the queue |
//! | [`AppState::receive_difference`] | fn | takes the result of a job: the channel, unless a newer job was started |
//! | `AppState::recompute_differences_of`, `AppState::drop_differences_of` | fn | what a change of offset, or a removed source, does to the differences that read it |
//! | [`AppState::saved_differences`], `AppState::resolve_pending_differences` | fn | the definitions a workspace keeps, and bringing back those whose sources have opened |
//! | [`AppState::selected_sources`] | fn | the sources chosen for a comparison, the first being the reference |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::AppState`], [`crate::state::difference`], [`crate::state::grouping`] |
//! | Used by | [`AppState::apply`](super::AppState), [`crate::files`] (runs the jobs), the Sources panel, the workspace |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::AppState;
use crate::state::difference::{
    segment, Difference, DifferenceJob, DifferenceResult, Status, DERIVED,
};
use crate::state::grouping::{self, Group};
use crate::state::layout::Dock;
use crate::state::source::Source;
use crate::state::{ChannelDisplay, NoticeLevel, ViewId};
use crate::workspace_file::SavedDifference;
use octant_origin::{Channel, ChannelId};
use std::collections::HashSet;

/// Whether `a` and `b` can be compared: both numbers, or both on/off, or both
/// states.
pub(super) fn comparable(a: &Channel, b: &Channel) -> bool {
    match (Group::of(a), Group::of(b)) {
        (Some(Group::Unit(_)), Some(Group::Unit(_))) => true,
        (Some(Group::Discrete), Some(Group::Discrete)) => a.value_type() == b.value_type(),
        _ => false,
    }
}

/// Whether `channel` is a number channel (float or integer), the only kind
/// that has a difference.
pub(super) fn is_number(channel: &Channel) -> bool {
    matches!(Group::of(channel), Some(Group::Unit(_)))
}

impl AppState {
    /// Returns the differences, in the order they were made.
    pub(crate) fn differences(&self) -> &[Difference] {
        &self.differences
    }

    /// Returns the difference shown as the channel `id`, if it is one.
    pub(crate) fn difference(&self, id: &ChannelId) -> Option<&Difference> {
        self.differences.get(*self.difference_at.get(id)?)
    }

    /// Returns how many differences are being computed.
    pub(crate) fn differences_running(&self) -> usize {
        self.differences
            .iter()
            .filter(|difference| difference.status == Status::Computing)
            .count()
    }

    /// Returns the sources chosen for a comparison, in the order they were
    /// chosen: the first is the reference.
    pub(crate) fn selected_sources(&self) -> &[String] {
        &self.selected_sources
    }

    /// The intent `ToggleSourceSelected`: chooses the source called `name`
    /// for a comparison, or takes it out of the choice. A derived source is
    /// not compared.
    pub(super) fn toggle_source_selected(&mut self, name: &str) {
        if let Some(at) = self
            .selected_sources
            .iter()
            .position(|chosen| chosen == name)
        {
            self.selected_sources.remove(at);
        } else if self
            .sources
            .iter()
            .any(|source| source.name == name && !source.is_derived())
        {
            self.selected_sources.push(name.to_owned());
        }
    }

    /// The intent `Compare`: opens one plot for each group of the channels
    /// that the sources called `a` and `b` have in common (matched by the
    /// part of the id after the source's name), with `b`'s number channels
    /// dashed, adds the difference of each pair of number channels to a plot
    /// under them, and starts computing the differences.
    pub(super) fn compare(&mut self, a: &str, b: &str) {
        let (Some(first), Some(second)) = (self.source_called(a), self.source_called(b)) else {
            return;
        };
        if a == b || first.is_derived() || second.is_derived() {
            self.notify(
                NoticeLevel::Warning,
                "Compare two different sources that are not computed.".to_owned(),
            );
            return;
        }
        let pairs: Vec<(ChannelId, ChannelId)> = first
            .channels
            .iter()
            .filter_map(|left| {
                second
                    .channels
                    .iter()
                    .find(|right| {
                        segment(right.id()) == segment(left.id()) && comparable(left, right)
                    })
                    .map(|right| (left.id().clone(), right.id().clone()))
            })
            .collect();
        if pairs.is_empty() {
            let text = format!(
                "{} and {} have no channel in common.",
                first.file, second.file
            );
            self.notify(NoticeLevel::Info, text);
            return;
        }
        let both: Vec<&Channel> = pairs
            .iter()
            .flat_map(|(left, right)| [self.channel(left), self.channel(right)])
            .flatten()
            .collect();
        let plan = grouping::plan(&both, &[]);
        let before: Vec<ViewId> = self.views.iter().map(|view| view.id).collect();
        for (_, right) in &pairs {
            if self.channel(right).is_some_and(is_number) {
                if let Some(display) = self.display.get_mut(right) {
                    display.dashed = true;
                }
            }
        }
        let left_out = self.place(&plan, false);
        let compared: Vec<ViewId> = self
            .views
            .iter()
            .map(|view| view.id)
            .filter(|id| !before.contains(id))
            .collect();
        let numbers: Vec<&(ChannelId, ChannelId)> = pairs
            .iter()
            .filter(|(left, _)| self.channel(left).is_some_and(is_number))
            .collect();
        let mut made: Vec<ChannelId> = Vec::new();
        for (left, right) in numbers {
            made.extend(self.add_difference(left, right, None));
        }
        self.refresh_derived_label();
        let before: Vec<ViewId> = self.views.iter().map(|view| view.id).collect();
        let shown: Vec<&Channel> = made.iter().filter_map(|id| self.channel(id)).collect();
        let plan = grouping::plan(&shown, &[]);
        self.place(&plan, false);
        let under: Vec<ViewId> = self
            .views
            .iter()
            .map(|view| view.id)
            .filter(|id| !before.contains(id))
            .collect();
        if let (Some(&top), Some(&bottom)) = (compared.first(), under.first()) {
            self.layout.move_view(bottom, top, Dock::Bottom);
        }
        if left_out > 0 {
            self.notify(
                NoticeLevel::Warning,
                format!("{left_out} channels are in no plot: the plots are full."),
            );
        }
    }

    /// Returns the source called `name`.
    fn source_called(&self, name: &str) -> Option<&Source> {
        self.sources.iter().find(|source| source.name == name)
    }

    /// Makes the difference of the channels `a` and `b` (the result is shown
    /// as the channel `wanted` when that is free), puts an empty channel for
    /// it in the derived source, and queues its job. Returns the channel's id,
    /// the existing one when the pair already has a difference.
    pub(super) fn add_difference(
        &mut self,
        a: &ChannelId,
        b: &ChannelId,
        wanted: Option<ChannelId>,
    ) -> Option<ChannelId> {
        if let Some(&at) = self.difference_pairs.get(&(a.clone(), b.clone())) {
            return Some(self.differences[at].id.clone());
        }
        let unit = self.channel(a)?.unit().map(str::to_owned);
        let id = wanted
            .filter(|id| id.source() == DERIVED && self.channel(id).is_none())
            .or_else(|| self.free_difference_id(a))?;
        let mut channel = Channel::float(id.clone(), std::iter::empty());
        if let Some(unit) = unit {
            channel = channel.with_unit(unit);
        }
        let position = if let Some(position) = self.sources.iter().position(Source::is_derived) {
            position
        } else {
            self.sources.push(Source::derived(
                DERIVED.to_owned(),
                String::new(),
                Vec::new(),
            ));
            self.sources.len() - 1
        };
        self.sources[position].channels.push(channel);
        self.channel_index.insert(
            id.clone(),
            (position, self.sources[position].channels.len() - 1),
        );
        if !self.display.contains_key(&id) {
            self.display
                .insert(id.clone(), ChannelDisplay::new(self.next_trace));
            self.next_trace = self.next_trace.saturating_add(1);
        }
        self.next_generation += 1;
        let at = self.differences.len();
        self.differences.push(Difference {
            a: a.clone(),
            b: b.clone(),
            id: id.clone(),
            status: Status::Computing,
            generation: self.next_generation,
        });
        self.difference_at.insert(id.clone(), at);
        self.difference_pairs.insert((a.clone(), b.clone()), at);
        self.enqueue_difference(&id);
        Some(id)
    }

    /// Puts the difference shown as `id` in the queue of jobs, once.
    fn enqueue_difference(&mut self, id: &ChannelId) {
        if self.difference_queued.insert(id.clone()) {
            self.difference_queue.push_back(id.clone());
        }
    }

    /// Rebuilds the positions of the differences after some were removed.
    pub(super) fn reindex_differences(&mut self) {
        self.difference_at.clear();
        self.difference_pairs.clear();
        for (at, difference) in self.differences.iter().enumerate() {
            self.difference_at.insert(difference.id.clone(), at);
            self.difference_pairs
                .insert((difference.a.clone(), difference.b.clone()), at);
        }
        if self.differences.is_empty() {
            self.difference_suffix.clear();
        }
    }

    /// Returns `derived/<segment>_diff` for the channel `a`, with a number
    /// after it when that is taken.
    fn free_difference_id(&mut self, a: &ChannelId) -> Option<ChannelId> {
        let base = format!("{DERIVED}/{}_diff", segment(a));
        // Numbers below the counter were taken when it was set: a free id is
        // found from it, not from 1 each time.
        let start = self.difference_suffix.get(&base).copied().unwrap_or(1);
        for n in start..start.saturating_add(1_000) {
            let text = if n == 1 {
                base.clone()
            } else {
                format!("{base}_{n}")
            };
            let Ok(id) = ChannelId::parse(&text) else {
                continue;
            };
            if self.channel(&id).is_none() {
                self.difference_suffix.insert(base, n + 1);
                return Some(id);
            }
        }
        None
    }

    /// Names the derived source after what it holds: `a.csv − b.csv`, for
    /// each pair of sources, joined by commas.
    pub(super) fn refresh_derived_label(&mut self) {
        let file_of = |name: &str| {
            self.sources
                .iter()
                .find(|source| source.name == name)
                .map_or_else(|| name.to_owned(), |source| source.file.clone())
        };
        let mut pairs: Vec<(String, String)> = Vec::new();
        for difference in &self.differences {
            let pair = (
                file_of(difference.a.source()),
                file_of(difference.b.source()),
            );
            if !pairs.contains(&pair) {
                pairs.push(pair);
            }
        }
        let label = pairs
            .iter()
            .map(|(a, b)| format!("{a} \u{2212} {b}"))
            .collect::<Vec<_>>()
            .join(", ");
        if let Some(derived) = self.sources.iter_mut().find(|source| source.is_derived()) {
            derived.file = label;
        }
    }

    /// Rebuilds where each channel is: by its id first, in every source, and
    /// then by the names a late header gave it, which never displace an id.
    /// The one place the index is built, so it is a function of the sources.
    pub(super) fn rebuild_channel_index(&mut self) {
        self.channel_index.clear();
        for (position, source) in self.sources.iter().enumerate() {
            for (at, channel) in source.channels.iter().enumerate() {
                self.channel_index
                    .entry(channel.id().clone())
                    .or_insert((position, at));
            }
        }
        for (position, source) in self.sources.iter().enumerate() {
            for (at, alias) in source.aliases.iter().enumerate() {
                self.channel_index
                    .entry(alias.clone())
                    .or_insert((position, at));
            }
        }
    }

    /// Returns the jobs for the differences that wait to be computed, each
    /// with snapshots of its two channels and the offsets of their sources. A
    /// difference whose channels are gone fails.
    #[cfg(test)]
    pub(crate) fn take_difference_jobs(&mut self) -> Vec<DifferenceJob> {
        self.take_difference_jobs_up_to(usize::MAX)
    }

    /// Returns at most `limit` jobs for the differences that wait, the oldest
    /// first, each with snapshots of its two channels and the offsets of their
    /// sources. A snapshot shares every chunk of the channel and copies at most
    /// the open one when either side is written, so taking a job costs the
    /// chunks' pointers, not the samples; it is made only here, for the jobs
    /// returned, and the rest wait in the queue. A difference whose channels are gone fails and does
    /// not count against `limit`.
    pub(crate) fn take_difference_jobs_up_to(&mut self, limit: usize) -> Vec<DifferenceJob> {
        let mut jobs = Vec::new();
        while jobs.len() < limit {
            let Some(target) = self.difference_queue.pop_front() else {
                break;
            };
            self.difference_queued.remove(&target);
            let Some(difference) = self
                .difference_at
                .get(&target)
                .and_then(|&at| self.differences.get(at))
            else {
                continue;
            };
            let (a, b, generation) = (
                difference.a.clone(),
                difference.b.clone(),
                difference.generation,
            );
            let channels = self.channel(&a).cloned().zip(self.channel(&b).cloned());
            match channels {
                Some((first, second)) => jobs.push(DifferenceJob {
                    target,
                    generation,
                    a_offset_ns: self.offset_of(&a),
                    b_offset_ns: self.offset_of(&b),
                    a: first,
                    b: second,
                }),
                None => {
                    if let Some(&at) = self.difference_at.get(&target) {
                        self.differences[at].status =
                            Status::Failed("a channel is gone".to_owned());
                    }
                }
            }
        }
        jobs
    }

    /// Takes the result of a job: the channel replaces the placeholder or the
    /// earlier values, unless a newer job was started for it, or the
    /// difference is gone.
    pub(crate) fn receive_difference(&mut self, result: DifferenceResult) {
        let Some(difference) = self
            .difference_at
            .get(&result.target)
            .and_then(|&at| self.differences.get_mut(at))
            .filter(|difference| difference.generation == result.generation)
        else {
            return;
        };
        match result.channel {
            Ok(channel) => {
                difference.status = Status::Ready;
                if let Some((position, at)) = self.channel_index.get(&result.target).copied() {
                    let source = &mut self.sources[position];
                    source.channels[at] = channel;
                    self.alerts.forget(&result.target);
                    source.rows = source.channels.iter().map(Channel::len).max().unwrap_or(0);
                }
            }
            Err(reason) => {
                difference.status = Status::Failed(reason.clone());
                let text = format!("{} could not be computed ({reason}).", result.target);
                self.notify(NoticeLevel::Warning, text);
            }
        }
    }

    /// Starts computing again the differences that read the source called
    /// `name`, whose offset changed.
    pub(super) fn recompute_differences_of(&mut self, name: &str) {
        let mut again = Vec::new();
        for difference in &mut self.differences {
            if difference.a.source() == name || difference.b.source() == name {
                self.next_generation += 1;
                difference.generation = self.next_generation;
                difference.status = Status::Computing;
                again.push(difference.id.clone());
            }
        }
        for id in &again {
            self.enqueue_difference(id);
        }
    }

    /// Takes away the differences that read the source called `name`, which
    /// is going: their channels leave the derived source and every view, and a
    /// notice says so. The derived source goes with its last channel.
    pub(super) fn drop_differences_of(&mut self, name: &str) {
        self.pending_differences
            .retain(|saved| saved.difference.iter().all(|id| id.source() != name));
        let gone: Vec<ChannelId> = self
            .differences
            .iter()
            .filter(|difference| difference.a.source() == name || difference.b.source() == name)
            .map(|difference| difference.id.clone())
            .collect();
        if gone.is_empty() {
            return;
        }
        let gone_set: HashSet<&ChannelId> = gone.iter().collect();
        self.differences
            .retain(|difference| !gone_set.contains(&difference.id));
        self.difference_queue.retain(|id| !gone_set.contains(id));
        self.difference_queued.retain(|id| !gone_set.contains(id));
        self.reindex_differences();
        for id in &gone {
            self.display.remove(id);
        }
        self.views.forget_channels(&gone);
        let file = self.source_called(name).map(|source| source.file.clone());
        if let Some(position) = self.sources.iter().position(Source::is_derived) {
            self.sources[position]
                .channels
                .retain(|channel| !gone_set.contains(channel.id()));
            if self.sources[position].channels.is_empty() {
                self.forget_source(DERIVED);
            } else {
                self.rebuild_channel_index();
                self.refresh_derived_label();
            }
        }
        let text = format!(
            "{} went with {}.",
            crate::numbers::counted(gone.len(), "difference", "differences"),
            file.unwrap_or_else(|| name.to_owned())
        );
        self.notify(NoticeLevel::Info, text);
    }

    /// Takes away every difference (the derived source is being removed).
    pub(super) fn drop_all_differences(&mut self) {
        self.differences.clear();
        self.difference_queue.clear();
        self.difference_queued.clear();
        self.reindex_differences();
        self.pending_differences.clear();
    }

    /// Returns the definitions a workspace keeps: each difference made, and
    /// those a workspace named whose sources have not opened yet.
    pub(crate) fn saved_differences(&self) -> Vec<SavedDifference> {
        self.differences
            .iter()
            .map(|difference| SavedDifference {
                difference: [difference.a.clone(), difference.b.clone()],
                id: Some(difference.id.clone()),
            })
            .chain(self.pending_differences.iter().cloned())
            .collect()
    }

    /// Brings back the differences a workspace named whose two channels are
    /// now open: each is computed again, and shown where the workspace's
    /// views already say.
    pub(super) fn resolve_pending_differences(&mut self) {
        let pending = std::mem::take(&mut self.pending_differences);
        let (mut made, mut dropped) = (false, 0_usize);
        for saved in pending {
            let [a, b] = &saved.difference;
            let (Some(first), Some(second)) = (self.channel(a), self.channel(b)) else {
                self.pending_differences.push(saved);
                continue;
            };
            // Only a sensible definition is brought back: two number channels
            // of two sources, and not a pair that has a difference already.
            let sensible = a.source() != b.source()
                && is_number(first)
                && is_number(second)
                && !self.difference_pairs.contains_key(&(a.clone(), b.clone()));
            if sensible {
                made |= self.add_difference(a, b, saved.id.clone()).is_some();
            } else {
                dropped += 1;
            }
        }
        if made {
            self.refresh_derived_label();
        }
        if dropped > 0 {
            let text = if dropped == 1 {
                "1 saved difference was not restored: its channels cannot be compared.".to_owned()
            } else {
                format!(
                    "{dropped} saved differences were not restored: their channels cannot be compared."
                )
            };
            self.notify(NoticeLevel::Warning, text);
        }
    }
}

#[cfg(test)]
mod tests;
