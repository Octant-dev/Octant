//! # Silences
//!
//! When a source that was listened to sent nothing, or some of its channels had
//! no sample while others had: what was found in one source, for the alerts.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/alerts/silences.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Quiet`] | struct | a stretch of time without samples, and whose they would have been |
//! | [`Heard`] | struct | the stretches found in one source |
//! | [`Heard::read`] | fn | reads what is new; says whether there is more, and whether any came or went |
//! | [`Heard::iter`], [`Heard::get`], [`Heard::within`] | fn | the stretches, the oldest first; the one known by an id; those of a channel in a range of time |
//!
//! ## Design
//!
//! What a silence is, [`octant_origin::silence`] says. Here its channels get
//! their names, so that it is known without the source, and the [`MOST`] newest
//! are kept. They are in the order they began: a channel that comes back late
//! has one that began before others that were over long ago.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::silence`]; [`Source`] |
//! | Used by | [`super::Alerts`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{Acknowledged, AlertId, Cause, Read, Subject, Waiting, MOST};
use crate::state::Source;
use octant_origin::silence::{Listened, Silence, SilenceWatch, Silent};
use octant_origin::{ChannelId, TimeRange, Timestamp};
use std::sync::Arc;

/// A stretch of time in which no sample came from a source, or from some of its
/// channels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Quiet {
    /// The source's own time of the last sample before it.
    pub(crate) from: Timestamp,
    /// The first sample after it, or as long as none had come.
    pub(crate) until: Timestamp,
    /// Whether samples came again, or the connection ended.
    pub(crate) over: bool,
    /// The channels, in the order the source has them; none when it is every
    /// one of the source.
    pub(crate) channels: Vec<ChannelId>,
}

impl Quiet {
    /// Returns `silence` of `source` with the names of its channels.
    fn new(silence: &Silence, source: &Source) -> Self {
        let name = |at: &usize| Some(source.channels.get(*at)?.id().clone());
        Self {
            from: silence.from,
            until: silence.until,
            over: silence.over,
            channels: match &silence.silent {
                Silent::All => Vec::new(),
                Silent::Some(places) => places.iter().filter_map(name).collect(),
            },
        }
    }

    /// Returns what it is known by, when it is of the source called `source`.
    pub(super) fn id(&self, source: &Arc<str>) -> AlertId {
        let first = self.channels.first().cloned();
        AlertId {
            subject: first.map_or_else(|| Subject::Source(Arc::clone(source)), Subject::Silent),
            from: self.from,
        }
    }

    /// Returns whether `channel`, one of its source, had no sample then.
    pub(crate) fn is_of(&self, channel: &ChannelId) -> bool {
        self.channels.is_empty() || self.channels.contains(channel)
    }

    /// Returns its place among others: when it began, then whose it is.
    fn place(&self) -> (Timestamp, Option<&ChannelId>) {
        (self.from, self.channels.first())
    }
}

/// The silences found in one source.
#[derive(Debug)]
pub(super) struct Heard {
    /// The source's name.
    source: Arc<str>,
    /// The last pass that found the source listened to.
    pub(super) pass: u64,
    /// Reads it.
    watch: SilenceWatch,
    /// The silences that are over, by [`Quiet::place`].
    over: Vec<Quiet>,
    /// Those that are not, the same.
    open: Vec<Quiet>,
    /// How many before those it no longer keeps.
    pub(super) dropped: usize,
    /// How many of them wait.
    pub(super) waiting: Waiting,
}

impl Heard {
    /// Nothing read yet of the source called `source`.
    pub(super) fn new(source: Arc<str>) -> Self {
        Self {
            source,
            pass: 0,
            watch: SilenceWatch::default(),
            over: Vec::new(),
            open: Vec::new(),
            dropped: 0,
            waiting: Waiting::default(),
        }
    }

    /// Reads what is new in `source`, which was listened to as `listened` says,
    /// in about `most` steps. A silence that is too old to keep leaves
    /// `acknowledged` too.
    pub(super) fn read(
        &mut self,
        source: &Source,
        listened: &Listened,
        most: usize,
        acknowledged: &mut Acknowledged,
    ) -> Read {
        let mut found = Vec::new();
        let more = self
            .watch
            .read(&source.channels, listened, most, &mut found);
        if more {
            // What is open is known once all is read; until then it is as it was.
            return Read {
                more,
                changed: false,
            };
        }
        let mut changed = !found.is_empty();
        for silence in &found {
            let quiet = Quiet::new(silence, source);
            let at = self
                .over
                .partition_point(|one| one.place() <= quiet.place());
            self.over.insert(at, quiet);
        }
        let old = self.over.len().saturating_sub(MOST);
        for quiet in self.over.drain(..old) {
            acknowledged.remove(&quiet.id(&self.source));
        }
        self.dropped += old;
        let open = self.watch.open().iter();
        let open: Vec<Quiet> = open.map(|one| Quiet::new(one, source)).collect();
        // One that only lasts longer is the same.
        let same = |(a, b): (&Quiet, &Quiet)| a.from == b.from && a.channels == b.channels;
        changed |= self.open.len() != open.len() || !self.open.iter().zip(&open).all(same);
        self.open = open;
        Read { more, changed }
    }

    /// Returns `quiet`, one of its silences, as the cause of an alert.
    fn cause<'a>(&'a self, quiet: &'a Quiet) -> Cause<'a> {
        Cause::Silence(&self.source, quiet)
    }

    /// Returns the silences: those that are over, then those that are not, each
    /// the oldest first.
    pub(super) fn iter(&self) -> impl Iterator<Item = Cause<'_>> {
        let all = self.over.iter().chain(&self.open);
        all.map(|quiet| self.cause(quiet))
    }

    /// Returns how many there are.
    pub(super) fn len(&self) -> usize {
        self.over.len() + self.open.len()
    }

    /// Returns the silence that is known by `id`.
    pub(super) fn get(&self, id: &AlertId) -> Option<Cause<'_>> {
        let channel = match &id.subject {
            Subject::Limits(_) => return None,
            Subject::Source(_) => None,
            Subject::Silent(channel) => Some(channel),
        };
        let place = (id.from, channel);
        let over = self.over.binary_search_by(|one| one.place().cmp(&place));
        let over = over.ok().map(|at| &self.over[at]);
        let quiet = over.or_else(|| self.open.iter().find(|one| one.place() == place));
        Some(self.cause(quiet?))
    }

    /// Returns the silences of `channel` that have a part in `range`.
    pub(super) fn within<'a>(
        &'a self,
        channel: &'a ChannelId,
        range: &TimeRange,
    ) -> impl Iterator<Item = Cause<'a>> + use<'a> {
        let (from, until) = (*range.start(), *range.end());
        let all = self.over.iter().chain(&self.open);
        all.filter(move |one| one.from <= until && one.until >= from && one.is_of(channel))
            .map(|quiet| self.cause(quiet))
    }
}

#[cfg(test)]
mod tests {
    use super::super::Alerts;
    use super::*;
    use octant_origin::{Channel, LimitLevel};
    use std::collections::HashMap;

    /// The time `tenths` tenths of a second after the epoch.
    fn at(tenths: i64) -> Timestamp {
        Timestamp::from_nanos(tenths * 100_000_000)
    }

    /// The id of the channel `name` of the source `board`.
    fn id(name: &str) -> ChannelId {
        ChannelId::parse(&format!("board/{name}")).unwrap()
    }

    /// The source `board`, that was listened to, with samples of `temp`,
    /// `alt` and `vz` at the times that are given, tenths of a second.
    fn board(temp: &[i64], alt: &[i64]) -> Source {
        let mut board = crate::state::source::tests::source("board", "time_s,temp\n0,1\n");
        let of = |name: &str, times: &[i64]| {
            Channel::float(id(name), times.iter().map(|time| (at(*time), 1.0)))
        };
        board.channels = vec![of("temp", temp), of("alt", alt), of("vz", alt)];
        board.listened = Some(Listened::default());
        board
    }

    /// Reads all of `source`.
    fn read(alerts: &mut Alerts, source: &Source) {
        while alerts.advance(
            std::slice::from_ref(source),
            &HashMap::new(),
            &std::collections::BTreeMap::new(),
        ) {}
    }

    /// Ten samples a second from `from` until `until`.
    fn steady(from: i64, until: i64) -> Vec<i64> {
        (from..until).collect()
    }

    /// Whose the alerts are, when each began and ended, and whether it is over.
    fn found(alerts: &Alerts) -> Vec<(Subject, i64, i64, bool)> {
        let tenths = |time: Timestamp| time.as_nanos() / 100_000_000;
        let all = alerts.iter().map(|alert| {
            let times = (tenths(alert.from()), tenths(alert.until()));
            (alert.id().subject, times.0, times.1, alert.is_over())
        });
        all.collect()
    }

    #[test]
    fn a_source_that_stops_is_one_alert_that_lasts_until_it_sends_again() {
        let all = Subject::Source(Arc::from("board"));
        let mut alerts = Alerts::default();
        let mut source = board(&steady(0, 100), &steady(0, 100));
        read(&mut alerts, &source);
        assert_eq!(found(&alerts), []);
        let quiet_until = |source: &mut Source, tenths| {
            source.listened.as_mut().unwrap().note_quiet(at(tenths));
        };
        quiet_until(&mut source, 130);
        read(&mut alerts, &source);
        assert_eq!(found(&alerts), [(all.clone(), 99, 130, false)]);
        assert_eq!(alerts.waiting().level, LimitLevel::Warning);
        let alert = alerts.iter().next().unwrap().id();
        alerts.acknowledge(&alert);
        // It goes on: the same alert, and nothing to make a list again for.
        let revision = alerts.revision();
        quiet_until(&mut source, 200);
        read(&mut alerts, &source);
        assert_eq!(found(&alerts), [(all.clone(), 99, 200, false)]);
        assert_eq!((alerts.revision(), alerts.waiting().count), (revision, 0));
        // It is over, and still the one that was acknowledged.
        let times = [steady(0, 100), steady(250, 300)].concat();
        let mut again = board(&times, &times);
        again.listened = source.listened;
        read(&mut alerts, &again);
        assert_eq!(found(&alerts), [(all, 99, 250, true)]);
        assert!(alerts.get(&alert).unwrap().acknowledged);
        assert_eq!((alerts.total(), alerts.waiting().count), (1, 0));
        // Without its source it is gone.
        alerts.forget_source("board");
        assert_eq!((alerts.total(), alerts.waiting().count), (0, 0));
    }

    #[test]
    fn channels_that_stop_while_others_go_on_are_one_alert_of_theirs() {
        let mut alerts = Alerts::default();
        let source = board(
            &steady(0, 300),
            &[steady(0, 100), steady(200, 300)].concat(),
        );
        read(&mut alerts, &source);
        assert_eq!(
            found(&alerts),
            [(Subject::Silent(id("alt")), 99, 200, true)]
        );
        let alert = alerts.iter().next().unwrap();
        let of = [id("temp"), id("alt"), id("vz")].map(|id| alert.is_of(&id));
        assert_eq!((of, alert.source()), ([false, true, true], "board"));
        assert_eq!(alerts.get(&alert.id()), Some(alert));
        let within = |name: &str, from: i64, until: i64| {
            let id = id(name);
            alerts.within(&id, &(at(from)..=at(until))).count()
        };
        assert_eq!(within("vz", 150, 160), 1);
        assert_eq!(within("temp", 150, 160), 0, "it went on");
        assert_eq!((within("vz", 0, 98), within("vz", 201, 300)), (0, 0));
        assert_eq!(alerts.of_source("board").count(), 1);
        assert_eq!(alerts.of_source("other").count(), 0);
    }

    #[test]
    fn a_channel_that_comes_back_late_is_in_its_place_among_the_others() {
        // The altitude is gone from the start of three stops of the others.
        let temp = [0..100, 150..250, 300..400, 450..460];
        let temp: Vec<i64> = temp.into_iter().flatten().collect();
        let alt = [steady(0, 90), steady(455, 460)].concat();
        let mut alerts = Alerts::default();
        read(&mut alerts, &board(&temp, &alt));
        let all = || Subject::Source(Arc::from("board"));
        assert_eq!(
            found(&alerts),
            [
                (Subject::Silent(id("alt")), 89, 455, true),
                (all(), 99, 150, true),
                (all(), 249, 300, true),
                (all(), 399, 450, true),
            ]
        );
        for alert in alerts.iter() {
            assert_eq!(alerts.get(&alert.id()), Some(alert));
        }
    }

    #[test]
    fn a_file_that_was_not_listened_to_is_never_silent() {
        let mut alerts = Alerts::default();
        let times = [steady(0, 100), steady(500, 600)].concat();
        let mut source = board(&times, &times);
        source.listened = None;
        read(&mut alerts, &source);
        assert_eq!(alerts.total(), 0);
    }

    #[test]
    fn a_source_keeps_its_newest_silences_and_counts_the_others() {
        let stops = i64::try_from(MOST).unwrap() + 20;
        let times: Vec<i64> = (0..=stops)
            .flat_map(|stop| steady(stop * 100, stop * 100 + 60))
            .collect();
        let source = board(&times, &times);
        let mut alerts = Alerts::default();
        read(&mut alerts, &source);
        assert_eq!((alerts.total(), alerts.dropped()), (MOST, 20));
        assert_eq!(found(&alerts)[0].1, 20 * 100 + 59);
    }
}
