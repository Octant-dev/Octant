//! # Alerts
//!
//! When the channels of the open data were outside their limits or in a state
//! that is to be told of and when a source stopped sending, and which of those the user has seen.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/alerts.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Alerts`] | struct | what was found in each channel that has limits or states to be told of, and in each source that was listened to |
//! | [`Alerts::advance`] | fn | reads what is new; says whether there is more |
//! | [`Alerts::iter`], [`Alerts::get`] | fn | every alert, in no order; the one with an id |
//! | [`Alerts::of_source`], [`Alerts::within`] | fn | the alerts of one source and its channels; those that are of a channel, in a range of time |
//! | [`Alerts::revision`] | fn | changes when an alert comes, goes, gets worse or is acknowledged |
//! | [`Alerts::waiting`] | fn | how many the user has not acknowledged, and the most severe of them |
//! | [`Alerts::watched`], [`Alerts::total`], [`Alerts::dropped`] | fn | how many channels are watched, how many alerts there are, how many were too many to keep |
//! | [`Alerts::acknowledge`], [`Alerts::acknowledge_all`] | fn | the user has seen one, or all |
//! | [`Alerts::forget`], [`Alerts::forget_source`] | fn | the data of a channel, or of a source, is gone or is another |
//! | [`Alert`], [`Cause`] | struct, enum | one stretch that is not as it should be, and why |
//! | [`AlertId`], [`Subject`] | struct, enum | what an alert is known by: whose it is, and when it began |
//!
//! ## Design
//!
//! **No setting.** The limits a channel has, from its device file or set by the
//! user, are its rules: an alert is one stretch outside them
//! ([`octant_origin::watch`]) that lasted as long as their hold time, a warning or
//! an alarm by how far it went. In an on/off or state channel it is each time in
//! a state the user gave a level. What a
//! source did before says what is expected of it: a stretch without samples
//! ([`octant_origin::silence`]) is a warning, one for all that were silent
//! together. A file that was not listened to, such as a CSV, has none.
//!
//! **The same live as replayed.** An alert is known by whose it is and the
//! source's own time it began at, so it is the same one when a source is moved
//! in time or a workspace is opened again.
//!
//! **An alert that gets worse is new.** What was acknowledged is the level it
//! had: one that was seen as a warning and becomes an alarm waits again.
//!
//! **Bounded.** A pass reads at most about [`READ`] samples, shared by the
//! channels, and does [`LISTEN`] steps, shared by the sources. A source keeps
//! its [`MOST`] newest silences. A channel keeps its [`MOST`] newest alerts, fewer when so many
//! channels have limits that all would keep more than [`IN_ALL`], and the number
//! of those before. What waits is counted by channel, so that a change in one
//! costs nothing in the others.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::watch`]; [`silences`]; [`LimitSet`], [`StateLevels`]; [`Source`] |
//! | Used by | [`super::AppState`] (`alerts_door`) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod silences;

pub(crate) use silences::Quiet;

use super::limits::LimitSet;
use super::state_levels::StateLevels;
use super::Source;
use octant_origin::watch::{Excursion, LimitWatch, StateWatch};
use octant_origin::{Channel, ChannelId, LimitLevel, Limits, TimeRange, Timestamp};
use silences::Heard;
use std::collections::{BTreeMap, HashMap, VecDeque};
use std::sync::Arc;
use std::time::Duration;

/// How long a value must be back within its limits before its alert is over.
pub(crate) const SETTLE: Duration = Duration::from_secs(1);
/// The most alerts that are over a channel keeps, and a source of its own.
pub(crate) const MOST: usize = 500;
/// About the most that all channels keep.
const IN_ALL: usize = 20_000;
/// The least a channel keeps of them, however many there are.
const FEWEST: usize = 8;
/// About how many samples a pass reads one by one, for all channels: 1.5 ms.
const READ: usize = 100_000;
/// The least a channel gets of them, however many there are.
const LEAST: usize = 64;
/// About how many steps a pass takes to look for silences, for all sources: as
/// long as [`READ`] samples at most.
const LISTEN: usize = 5_000;

/// Whose an alert is.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Subject {
    /// A channel's that was outside its limits, or in a state to be told of.
    Limits(ChannelId),
    /// A source's that sent nothing.
    Source(Arc<str>),
    /// Some channels' that had no sample while others of their source had: the
    /// first of them.
    Silent(ChannelId),
}

/// What an alert is known by.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct AlertId {
    /// Whose it is.
    pub(crate) subject: Subject,
    /// The source's own time it began at: the first sample outside the limits,
    /// or the last one before a silence.
    pub(crate) from: Timestamp,
}

impl AlertId {
    /// Returns the name of the source it is of.
    pub(crate) fn source(&self) -> &str {
        match &self.subject {
            Subject::Limits(channel) | Subject::Silent(channel) => channel.source(),
            Subject::Source(name) => name,
        }
    }
}

/// Why there is an alert.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) enum Cause<'a> {
    /// The channel was outside its limits: when, and how far. For an on/off or
    /// state channel: it was in a state to be told of, whose code is the value.
    Limits(&'a ChannelId, Excursion),
    /// The source of this name sent nothing, or some of its channels had no
    /// sample.
    Silence(&'a Arc<str>, &'a Quiet),
}

/// One stretch of time that is not as it should be. Its times are the source's
/// own.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Alert<'a> {
    /// Why.
    pub(crate) cause: Cause<'a>,
    /// Whether the user has seen it at the level it has.
    pub(crate) acknowledged: bool,
}

impl Alert<'_> {
    /// Returns what it is known by.
    pub(crate) fn id(&self) -> AlertId {
        match self.cause {
            Cause::Limits(channel, excursion) => limits_id(channel, &excursion),
            Cause::Silence(source, quiet) => quiet.id(source),
        }
    }

    /// Returns the name of the source it is of.
    pub(crate) fn source(&self) -> &str {
        match self.cause {
            Cause::Limits(channel, _) => channel.source(),
            Cause::Silence(source, _) => source,
        }
    }

    /// Returns whether it is of `channel`, one of its source.
    pub(crate) fn is_of(&self, channel: &ChannelId) -> bool {
        match self.cause {
            Cause::Limits(own, _) => own == channel,
            Cause::Silence(_, quiet) => quiet.is_of(channel),
        }
    }

    /// Returns when it began.
    pub(crate) fn from(&self) -> Timestamp {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.from,
            Cause::Silence(_, quiet) => quiet.from,
        }
    }

    /// Returns when it ended, or how long it has lasted.
    pub(crate) fn until(&self) -> Timestamp {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.until,
            Cause::Silence(_, quiet) => quiet.until,
        }
    }

    /// Returns whether it has ended.
    pub(crate) fn is_over(&self) -> bool {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.over,
            Cause::Silence(_, quiet) => quiet.over,
        }
    }

    /// Returns how severe it is.
    pub(crate) fn level(&self) -> LimitLevel {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.level,
            Cause::Silence(..) => LimitLevel::Warning,
        }
    }

    /// Returns when it got as severe as it is.
    pub(crate) fn reached(&self) -> Timestamp {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.reached,
            Cause::Silence(_, quiet) => quiet.from,
        }
    }

    /// Returns when it was worst: a silence has its last sample there.
    pub(crate) fn worst_at(&self) -> Timestamp {
        match self.cause {
            Cause::Limits(_, excursion) => excursion.worst_at,
            Cause::Silence(_, quiet) => quiet.from,
        }
    }
}

/// Returns what `excursion` of `channel` is known by.
fn limits_id(channel: &ChannelId, excursion: &Excursion) -> AlertId {
    AlertId {
        subject: Subject::Limits(channel.clone()),
        from: excursion.from,
    }
}

/// What a channel is watched for.
#[derive(Clone, Debug, PartialEq)]
enum Rule {
    /// Outside its warning and its alarm limits, for this long.
    Limits(Option<Limits>, Option<Limits>, Duration),
    /// In a state with a level: the levels by code, those after the last normal.
    States(Vec<LimitLevel>),
}

impl Rule {
    /// Returns the rule of `channel`, whose limits are `limits` and the levels
    /// of whose states `levels`; `None` when there is nothing to watch.
    fn of(
        channel: &Channel,
        limits: Option<LimitSet>,
        levels: Option<&StateLevels>,
    ) -> Option<Self> {
        if let Some(levels) = levels {
            let levels = levels.by_code(channel);
            if !levels.is_empty() {
                return Some(Self::States(levels));
            }
        }
        let limits = limits.unwrap_or_else(|| LimitSet::of_meta(channel.meta()));
        let any = limits.warning.is_some() || limits.alarm.is_some();
        any.then_some(Self::Limits(limits.warning, limits.alarm, limits.hold))
    }

    /// Returns a watch for it that has read nothing.
    fn watch(&self) -> Watch {
        match self {
            Self::Limits(warning, alarm, hold) => {
                let watch = LimitWatch::new(*warning, *alarm, SETTLE);
                Watch::Limits(watch.held_for(*hold))
            }
            Self::States(_) => Watch::States(StateWatch::default()),
        }
    }
}

/// Reads a channel.
#[derive(Debug)]
enum Watch {
    /// For its limits.
    Limits(LimitWatch),
    /// For its states.
    States(StateWatch),
}

impl Watch {
    /// Returns the stretch that is not over.
    fn open(&self) -> Option<&Excursion> {
        match self {
            Self::Limits(watch) => watch.open(),
            Self::States(watch) => watch.open(),
        }
    }
}

/// What was found in one channel.
#[derive(Debug)]
struct Watched {
    /// What it was read for.
    rule: Rule,
    /// The last pass that found the channel with a rule.
    pass: u64,
    /// Reads it.
    watch: Watch,
    /// The alerts that are over, the oldest first.
    over: VecDeque<Excursion>,
    /// How many alerts before those it no longer keeps.
    dropped: usize,
    /// How many of them wait.
    waiting: Waiting,
}

impl Watched {
    /// Nothing read yet, for `rule`.
    fn new(rule: Rule) -> Self {
        Self {
            pass: 0,
            watch: rule.watch(),
            rule,
            over: VecDeque::new(),
            dropped: 0,
            waiting: Waiting::default(),
        }
    }

    /// Reads what is new in `channel`, about `most` samples or changes, and adds
    /// what is over to `found`. Returns whether there is more.
    fn read(&mut self, channel: &Channel, most: usize, found: &mut Vec<Excursion>) -> bool {
        match (&mut self.watch, &self.rule) {
            (Watch::States(watch), Rule::States(levels)) => {
                let level = |code: u32| {
                    let level = usize::try_from(code).ok().and_then(|code| levels.get(code));
                    level.copied().unwrap_or_default()
                };
                watch.read(channel, level, most, found)
            }
            (Watch::Limits(watch), _) => watch.read(channel, most, found),
            (Watch::States(_), Rule::Limits(..)) => false,
        }
    }

    /// Returns its alerts, the oldest first.
    fn iter(&self) -> impl DoubleEndedIterator<Item = &Excursion> {
        self.over.iter().chain(self.watch.open())
    }

    /// Returns the alert that began at `from`.
    fn get(&self, from: Timestamp) -> Option<&Excursion> {
        let open = self.watch.open().filter(|open| open.from == from);
        let over = || self.over.binary_search_by_key(&from, |one| one.from).ok();
        open.or_else(|| self.over.get(over()?))
    }
}

/// How many alerts wait for the user, and the most severe level of them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Waiting {
    /// How many.
    pub(crate) count: usize,
    /// The most severe; normal when none waits.
    pub(crate) level: LimitLevel,
}

impl Waiting {
    /// Returns both together.
    fn with(self, other: Self) -> Self {
        Self {
            count: self.count + other.count,
            level: self.level.max(other.level),
        }
    }
}

/// When the channels were outside their limits or in states to be told of, and when the sources
/// that were listened to were silent.
#[derive(Debug, Default)]
pub(crate) struct Alerts {
    /// What was found in the channels that have a rule.
    watched: HashMap<ChannelId, Watched>,
    /// What was found in the sources that were listened to, by their names.
    heard: HashMap<Arc<str>, Heard>,
    /// The level each acknowledged alert had then.
    acknowledged: Acknowledged,
    /// Counts the passes, to tell the channels that are gone.
    pass: u64,
    /// How many wait in all of them, kept so that a frame need not count them.
    waiting: Waiting,
    /// Changes when an alert comes, goes, gets worse or is acknowledged.
    revision: u64,
}

/// What the user has acknowledged, each at the level it had then.
type Acknowledged = BTreeMap<AlertId, LimitLevel>;

/// Returns the alert `cause` gives, seen when it is in `acknowledged` at the
/// level it has.
fn alert<'a>(acknowledged: &Acknowledged, cause: Cause<'a>) -> Alert<'a> {
    let mut alert = Alert {
        cause,
        acknowledged: false,
    };
    if !acknowledged.is_empty() {
        let level = acknowledged.get(&alert.id());
        alert.acknowledged = level.is_some_and(|level| *level >= alert.level());
    }
    alert
}

/// Counts those of `causes` that wait.
fn waiting_of<'a>(acknowledged: &Acknowledged, causes: impl Iterator<Item = Cause<'a>>) -> Waiting {
    let alerts = causes.map(|cause| alert(acknowledged, cause));
    let waits = alerts.filter(|alert| !alert.acknowledged);
    waits.fold(Waiting::default(), |waiting, alert| {
        waiting.with(Waiting {
            count: 1,
            level: alert.level(),
        })
    })
}

/// Returns what was found in `channel` as causes, the oldest first.
fn excursions<'a>(channel: &'a ChannelId, watched: &'a Watched) -> impl Iterator<Item = Cause<'a>> {
    let found = watched.iter();
    found.map(move |excursion| Cause::Limits(channel, *excursion))
}

/// What reading more of the data gave.
struct Read {
    /// Whether there is more to read.
    more: bool,
    /// Whether an alert came, went or got worse.
    changed: bool,
}

impl Alerts {
    /// Reads what is new in `sources`: in the channels that have limits, those
    /// in `set` by the user, else what the source says, in those that have states
    /// with a level in `levels`, and in the sources that were listened to. Returns whether there is more to read.
    pub(crate) fn advance(
        &mut self,
        sources: &[Source],
        set: &HashMap<&ChannelId, LimitSet>,
        levels: &BTreeMap<ChannelId, StateLevels>,
    ) -> bool {
        self.pass = self.pass.wrapping_add(1);
        let (outside, silent) = (self.watch(sources, set, levels), self.listen(sources));
        if outside.changed || silent.changed {
            self.note_change();
        }
        outside.more || silent.more
    }

    /// Reads what is new in the sources that were listened to.
    fn listen(&mut self, sources: &[Source]) -> Read {
        let share = (LISTEN / self.heard.len().max(1)).max(LEAST);
        let (mut more, mut changed) = (false, false);
        for source in sources {
            let Some(listened) = &source.listened else {
                continue;
            };
            let heard = match self.heard.get_mut(source.name.as_str()) {
                Some(heard) => heard,
                None => self
                    .heard
                    .entry(Arc::from(source.name.as_str()))
                    .or_insert_with_key(|name| Heard::new(Arc::clone(name))),
            };
            heard.pass = self.pass;
            let read = heard.read(source, listened, share, &mut self.acknowledged);
            if read.changed {
                heard.waiting = waiting_of(&self.acknowledged, heard.iter());
            }
            (more, changed) = (more | read.more, changed | read.changed);
        }
        let known = self.heard.len();
        self.heard.retain(|_, heard| heard.pass == self.pass);
        changed |= self.heard.len() != known;
        Read { more, changed }
    }

    /// Reads what is new in the channels of `sources` that have a rule.
    fn watch(
        &mut self,
        sources: &[Source],
        set: &HashMap<&ChannelId, LimitSet>,
        levels: &BTreeMap<ChannelId, StateLevels>,
    ) -> Read {
        let channels = self.watched.len().max(1);
        let share = (READ / channels).max(LEAST);
        let most = (IN_ALL / channels).clamp(FEWEST, MOST);
        let (mut more, mut changed, mut found) = (false, false, Vec::new());
        let channels = sources.iter().flat_map(|source| &source.channels);
        for channel in channels.filter(|channel| channel.is_numeric()) {
            let limits = (!set.is_empty()).then(|| set.get(channel.id()).copied());
            let levels = (!levels.is_empty()).then(|| levels.get(channel.id()));
            let Some(rule) = Rule::of(channel, limits.flatten(), levels.flatten()) else {
                continue;
            };
            let watched = match self.watched.get_mut(channel.id()) {
                Some(watched) => watched,
                None => self
                    .watched
                    .entry(channel.id().clone())
                    .or_insert_with(|| Watched::new(rule.clone())),
            };
            if watched.rule != rule {
                // What was found was found with another rule.
                *watched = Watched::new(rule);
                changed = true;
            }
            // How many new ones there are is known only after them: a new one
            // has the least at first.
            let share = if watched.pass == 0 { LEAST } else { share };
            watched.pass = self.pass;
            let level = |watch: &Watch| watch.open().map(|open| open.level);
            let before = level(&watched.watch);
            more |= watched.read(channel, share, &mut found);
            if found.is_empty() && level(&watched.watch) == before {
                continue;
            }
            watched.over.extend(found.drain(..));
            while watched.over.len() > most {
                watched.dropped += 1;
                if let Some(old) = watched.over.pop_front() {
                    self.acknowledged.remove(&limits_id(channel.id(), &old));
                }
            }
            watched.waiting = waiting_of(&self.acknowledged, excursions(channel.id(), watched));
            changed = true;
        }
        let known = self.watched.len();
        self.watched.retain(|_, watched| watched.pass == self.pass);
        changed |= self.watched.len() != known;
        Read { more, changed }
    }

    /// Adds up what waits, and says that something changed.
    fn note_change(&mut self) {
        let channels = self.watched.values().map(|watched| watched.waiting);
        let sources = self.heard.values().map(|heard| heard.waiting);
        let all = channels.chain(sources);
        self.waiting = all.fold(Waiting::default(), Waiting::with);
        self.revision = self.revision.wrapping_add(1);
    }

    /// Returns every alert: those of a channel together, and those of a source
    /// of its own, in no order; each the oldest first.
    pub(crate) fn iter(&self) -> impl Iterator<Item = Alert<'_>> {
        let watched = self.watched.iter();
        let outside = watched.flat_map(|(channel, watched)| excursions(channel, watched));
        let silent = self.heard.values().flat_map(Heard::iter);
        let causes = outside.chain(silent);
        causes.map(|cause| alert(&self.acknowledged, cause))
    }

    /// Returns the alerts of the source called `name` and of its channels.
    pub(crate) fn of_source<'a, 'n>(
        &'a self,
        name: &'n str,
    ) -> impl Iterator<Item = Alert<'a>> + use<'a, 'n> {
        let watched = self.watched.iter();
        let watched = watched.filter(move |(channel, _)| channel.source() == name);
        let outside = watched.flat_map(|(channel, watched)| excursions(channel, watched));
        let silent = self.heard.get(name).into_iter().flat_map(Heard::iter);
        let causes = outside.chain(silent);
        causes.map(|cause| alert(&self.acknowledged, cause))
    }

    /// Returns the alerts that are of `channel`, those of its source among them,
    /// and that have a part in `range`, of the source's own times.
    pub(crate) fn within<'a>(
        &'a self,
        channel: &'a ChannelId,
        range: &TimeRange,
    ) -> impl Iterator<Item = Alert<'a>> {
        let (from, until) = (*range.start(), *range.end());
        let watched = self.watched.get(channel);
        let alerts = watched.map(|watched| {
            let first = watched.over.partition_point(|one| one.until < from);
            let over = watched.over.range(first..);
            let open = watched.watch.open().filter(|open| open.until >= from);
            over.chain(open)
                .take_while(move |one| one.from <= until)
                .map(move |excursion| Cause::Limits(channel, *excursion))
        });
        let heard = self.heard.get(channel.source());
        let silent = heard.map(|heard| heard.within(channel, range));
        let causes = alerts.into_iter().flatten();
        let causes = causes.chain(silent.into_iter().flatten());
        causes.map(|cause| alert(&self.acknowledged, cause))
    }

    /// Returns the alert `id`, while it is kept.
    pub(crate) fn get(&self, id: &AlertId) -> Option<Alert<'_>> {
        let cause = if let Subject::Limits(channel) = &id.subject {
            let (channel, watched) = self.watched.get_key_value(channel)?;
            Cause::Limits(channel, *watched.get(id.from)?)
        } else {
            self.heard.get(id.source())?.get(id)?
        };
        Some(alert(&self.acknowledged, cause))
    }

    /// Returns a number that is another once an alert has come, gone, got worse
    /// or been acknowledged.
    pub(crate) fn revision(&self) -> u64 {
        self.revision
    }

    /// Returns how many alerts wait for the user, and how severe they are.
    pub(crate) fn waiting(&self) -> Waiting {
        self.waiting
    }

    /// Returns how many channels have limits or states to be told of.
    pub(crate) fn watched(&self) -> usize {
        self.watched.len()
    }

    /// Returns how many alerts there are.
    pub(crate) fn total(&self) -> usize {
        let outside = self.watched.values().map(|one| one.iter().count());
        outside.chain(self.heard.values().map(Heard::len)).sum()
    }

    /// Returns how many alerts were too many to keep.
    pub(crate) fn dropped(&self) -> usize {
        let outside = self.watched.values().map(|watched| watched.dropped);
        let silent = self.heard.values().map(|heard| heard.dropped);
        outside.chain(silent).sum()
    }

    /// The user has seen the alert `id`, as severe as it is now.
    pub(crate) fn acknowledge(&mut self, id: &AlertId) {
        let Some(level) = self.get(id).map(|alert| alert.level()) else {
            return;
        };
        self.acknowledged.insert(id.clone(), level);
        if let Subject::Limits(channel) = &id.subject {
            if let Some(watched) = self.watched.get_mut(channel) {
                watched.waiting = waiting_of(&self.acknowledged, excursions(channel, watched));
            }
        } else if let Some(heard) = self.heard.get_mut(id.source()) {
            heard.waiting = waiting_of(&self.acknowledged, heard.iter());
        }
        self.note_change();
    }

    /// The user has seen every alert, as severe as it is now.
    pub(crate) fn acknowledge_all(&mut self) {
        let waits = self.iter().filter(|alert| !alert.acknowledged);
        let seen: Vec<_> = waits.map(|alert| (alert.id(), alert.level())).collect();
        self.acknowledged.extend(seen);
        for watched in self.watched.values_mut() {
            watched.waiting = Waiting::default();
        }
        for heard in self.heard.values_mut() {
            heard.waiting = Waiting::default();
        }
        self.note_change();
    }

    /// Forgets what was found in `channel`: its data is gone or is another. What
    /// was acknowledged stays, for when the same data comes back.
    pub(crate) fn forget(&mut self, channel: &ChannelId) {
        if self.watched.remove(channel).is_some() {
            self.note_change();
        }
    }

    /// Forgets what was found in the source called `name` and in its channels,
    /// the same.
    pub(crate) fn forget_source(&mut self, name: &str) {
        let known = self.watched.len() + self.heard.len();
        self.watched.retain(|channel, _| channel.source() != name);
        self.heard.remove(name);
        if self.watched.len() + self.heard.len() != known {
            self.note_change();
        }
    }

    /// Returns the acknowledged alerts, for a workspace to keep.
    pub(crate) fn acknowledged(&self) -> impl Iterator<Item = (&AlertId, LimitLevel)> {
        self.acknowledged.iter().map(|(id, level)| (id, *level))
    }

    /// Begins again with nothing read and `acknowledged` as a workspace kept it.
    pub(crate) fn restore(&mut self, acknowledged: BTreeMap<AlertId, LimitLevel>) {
        *self = Self {
            acknowledged,
            revision: self.revision.wrapping_add(1),
            ..Self::default()
        };
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::source::tests::source;
    use std::fmt::Write as _;

    /// A source of one channel `temp`, a sample each 100 ms.
    fn rig(values: impl IntoIterator<Item = f64>) -> Source {
        let mut text = "time_s,temp\n".to_owned();
        for (step, value) in (0_u32..).zip(values) {
            let _ = writeln!(text, "{},{value}", f64::from(step) / 10.0);
        }
        source("rig", &text)
    }

    /// The limits: a warning above 10 and an alarm above 20.
    fn hot() -> LimitSet {
        LimitSet {
            warning: Limits::new(None, Some(10.0)).ok(),
            alarm: Limits::new(None, Some(20.0)).ok(),
            range: None,
            ..LimitSet::default()
        }
    }

    /// Reads all of `sources`, whose channel `rig/temp` has `limits`.
    fn read(alerts: &mut Alerts, sources: &[Source], limits: LimitSet) {
        let id = ChannelId::parse("rig/temp").unwrap();
        let set = HashMap::from([(&id, limits)]);
        while alerts.advance(sources, &set, &BTreeMap::new()) {}
    }

    /// Twelve quiet samples, `top`, and twelve quiet ones.
    fn bump(top: f64) -> Vec<f64> {
        let quiet = [5.0; 12];
        [&quiet[..], &[top], &quiet[..]].concat()
    }

    #[test]
    fn an_alert_waits_until_it_is_acknowledged() {
        let mut alerts = Alerts::default();
        let sources = [rig([bump(12.0), bump(25.0)].concat())];
        read(&mut alerts, &sources, hot());
        let levels: Vec<LimitLevel> = alerts.iter().map(|one| one.level()).collect();
        assert_eq!(levels, [LimitLevel::Warning, LimitLevel::Alarm]);
        let waiting = |count, level| Waiting { count, level };
        assert_eq!(alerts.waiting(), waiting(2, LimitLevel::Alarm));
        let second = alerts.iter().nth(1).unwrap().id();
        alerts.acknowledge(&second);
        assert_eq!(alerts.waiting(), waiting(1, LimitLevel::Warning));
        alerts.acknowledge_all();
        assert_eq!(alerts.waiting(), Waiting::default());
        assert_eq!(alerts.iter().count(), 2, "they are still there");
    }

    #[test]
    fn a_warning_that_was_seen_waits_again_when_it_becomes_an_alarm() {
        let mut alerts = Alerts::default();
        read(&mut alerts, &[rig([5.0, 12.0, 13.0])], hot());
        alerts.acknowledge_all();
        assert_eq!(alerts.waiting().count, 0);
        read(&mut alerts, &[rig([5.0, 12.0, 13.0, 14.0])], hot());
        assert_eq!(alerts.waiting().count, 0, "no worse than it was");
        read(&mut alerts, &[rig([5.0, 12.0, 13.0, 14.0, 21.0])], hot());
        assert_eq!(alerts.iter().count(), 1, "the same alert");
        assert_eq!(alerts.waiting().level, LimitLevel::Alarm);
    }

    #[test]
    fn other_limits_or_other_data_begin_again() {
        let mut alerts = Alerts::default();
        let sources = [rig(bump(12.0))];
        read(&mut alerts, &sources, hot());
        assert_eq!(alerts.iter().count(), 1);
        let higher = LimitSet {
            warning: Limits::new(None, Some(15.0)).ok(),
            ..hot()
        };
        read(&mut alerts, &sources, higher);
        assert_eq!((alerts.iter().count(), alerts.waiting().count), (0, 0));
        read(&mut alerts, &sources, hot());
        assert_eq!(alerts.waiting().count, 1);
        // Without limits, and without the source, there is nothing to say.
        read(&mut alerts, &sources, LimitSet::default());
        assert_eq!((alerts.iter().count(), alerts.waiting().count), (0, 0));
        read(&mut alerts, &sources, hot());
        read(&mut alerts, &[], hot());
        assert_eq!((alerts.iter().count(), alerts.waiting().count), (0, 0));
    }

    #[test]
    fn a_state_with_a_level_raises_an_alert_each_time_it_is_entered() {
        let mode = ["OFF", "HOT", "FAULT", "OFF", "HOT", "OFF"];
        let mut text = "time_s,mode\n".to_owned();
        for (step, mode) in mode.iter().enumerate() {
            let _ = writeln!(text, "{step},{mode}");
        }
        let sources = [source("rig", &text)];
        let id = ChannelId::parse("rig/mode").unwrap();
        let mut levels = StateLevels::default();
        levels.set("FAULT", LimitLevel::Alarm);
        let read = |alerts: &mut Alerts, levels: &StateLevels| {
            let levels = BTreeMap::from([(id.clone(), levels.clone())]);
            while alerts.advance(&sources, &HashMap::new(), &levels) {}
            let found = alerts.iter();
            let found = found.map(|one| (one.from().as_nanos() / 1_000_000_000, one.level()));
            found.collect::<Vec<_>>()
        };
        let mut alerts = Alerts::default();
        assert_eq!(read(&mut alerts, &levels), [(2, LimitLevel::Alarm)]);
        alerts.acknowledge_all();
        levels.set("HOT", LimitLevel::Warning);
        let (warning, alarm) = (LimitLevel::Warning, LimitLevel::Alarm);
        let all = [(1, warning), (2, alarm), (4, warning)];
        assert_eq!(read(&mut alerts, &levels), all);
        assert_eq!(alerts.waiting().count, 2, "the one seen stays seen");
        assert_eq!(read(&mut alerts, &StateLevels::default()), []);
    }

    #[test]
    fn a_value_has_to_be_outside_for_the_hold_time() {
        let mut alerts = Alerts::default();
        let long = [&[5.0; 12][..], &[12.0; 8], &[5.0; 12]].concat();
        let sources = [rig([bump(12.0), long].concat())];
        let held = |ms| LimitSet {
            hold: Duration::from_millis(ms),
            ..hot()
        };
        for (hold, count) in [(0, 2), (700, 1), (800, 0)] {
            read(&mut alerts, &sources, held(hold));
            assert_eq!(alerts.iter().count(), count, "held for {hold} ms");
        }
    }

    #[test]
    fn what_was_acknowledged_is_known_when_the_data_comes_back() {
        let mut alerts = Alerts::default();
        let sources = [rig([bump(12.0), bump(25.0)].concat())];
        read(&mut alerts, &sources, hot());
        let first = alerts.iter().next().unwrap().id();
        alerts.acknowledge(&first);
        let kept = alerts
            .acknowledged()
            .map(|(id, level)| (id.clone(), level))
            .collect();
        let mut again = Alerts::default();
        again.restore(kept);
        read(&mut again, &sources, hot());
        let seen: Vec<bool> = again.iter().map(|alert| alert.acknowledged).collect();
        assert_eq!(seen, [true, false]);
        again.forget(&ChannelId::parse("rig/temp").unwrap());
        assert_eq!(again.waiting().count, 0);
        read(&mut again, &sources, hot());
        assert_eq!(again.waiting().count, 1);
    }

    #[test]
    #[ignore = "a measurement"]
    fn the_cost_of_a_pass_over_many_channels() {
        let row = |count: usize, value: &str| vec![value; count].join(",");
        let names: Vec<String> = (0..10_000).map(|n| format!("c{n}")).collect();
        let mut text = format!("time_s,{}\n", names.join(","));
        for step in 0..100 {
            let value = if step == 50 { "12" } else { "5" };
            let _ = writeln!(text, "{step},{}", row(names.len(), value));
        }
        let mut sources = [source("rig", &text)];
        for channel in &mut sources[0].channels {
            let mut meta = channel.meta().clone();
            (meta.warning, meta.alarm) = (hot().warning, hot().alarm);
            *channel = channel.clone().with_meta(meta);
        }
        let ids: Vec<ChannelId> = sources[0].channels.iter().map(|c| c.id().clone()).collect();
        let set: HashMap<_, _> = ids.iter().map(|id| (id, hot())).collect();
        let mut alerts = Alerts::default();
        for pass in 0..8 {
            let set = if pass < 5 { &HashMap::new() } else { &set };
            let began = std::time::Instant::now();
            let more = alerts.advance(&sources, set, &BTreeMap::new());
            println!("pass {pass}: {:?}, more: {more}", began.elapsed());
        }
        assert_eq!(alerts.waiting().count, ids.len());
        let began = std::time::Instant::now();
        alerts.acknowledge_all();
        println!("all of them acknowledged: {:?}", began.elapsed());
    }

    #[test]
    fn a_channel_keeps_its_newest_alerts_and_counts_the_others() {
        let mut alerts = Alerts::default();
        let many: Vec<f64> = (0..MOST + 20).flat_map(|_| bump(12.0)).collect();
        read(&mut alerts, &[rig(many)], hot());
        assert_eq!((alerts.iter().count(), alerts.dropped()), (MOST, 20));
        let first = alerts.iter().next().unwrap().from();
        // The bump of the 21st stretch of 25 samples.
        assert_eq!(first.as_nanos(), (20 * 25 + 12) * 100_000_000);
    }
}
