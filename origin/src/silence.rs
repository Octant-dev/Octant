//! # Silence Watch
//!
//! Finds when a source stopped sending, or some of its channels did while the
//! others went on: as the samples arrive, or over a whole recording at once,
//! with the same result.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/silence.rs` | Core | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Silence`], [`Silent`] | struct, enum | a stretch of time without samples: from, until, whether it is over, and whose |
//! | [`Listened`] | struct | what a source's samples do not say: how long it was listened to after the last one, and where a connection ended |
//! | [`Listened::note_quiet`], [`Listened::begin_again`] | fn | nothing had come by a time; samples come again, over a new connection |
//! | [`SilenceWatch`] | struct | reads the channels of a source and says when they were silent |
//! | [`SilenceWatch::read`] | fn | reads what is new, up to a number of steps; says whether there is more |
//! | [`SilenceWatch::open`] | fn | the silences that are not over |
//! | [`SILENT_AFTER`] | const | the least that is a silence: 2 s |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (its times), [`Samples`] |
//! | Used by | the app's alerts (`app/src/state/alerts.rs`); [`crate::ingest`] (says what was [`Listened`] to) |
//!
//! ## Design
//!
//! **Only the data decides.** What is found depends on the times of the samples
//! and on what was [`Listened`] to, which a recording keeps: not on the clock,
//! nor on how many samples arrive together. So a live source and its recording
//! give the same silences.
//!
//! **What a channel does is what is expected of it.** No sample for
//! [`SILENT_AFTER`] is a silence, unless the channel is a slow one: then it is
//! one after [`TIMES`] of the intervals it had before. The longest of those are
//! left out, one in [`UNUSUAL`], so that a silence does not make the next one
//! usual, while a device that sends in bursts is known for its pauses. Nothing
//! is expected of a channel that has hardly begun.
//!
//! **One silence for one event.** When no channel of the source has a sample,
//! that is one silence, the source's. A channel has one of its own only when it
//! was silent for so long while others were not; channels that stop and come
//! back at the same samples, those of one message, have it together.
//!
//! **A connection that was ended is not a silence.** What is between it and the
//! next one was not listened to. A silence it broke off lasts until its end.
//!
//! **What is near together is passed over.** Times ascend, so when a sample
//! and one a thousand samples later are less than [`SILENT_AFTER`] apart, no
//! two between them are farther apart. The steps grow while that is so: a
//! recording of an hour takes a few thousand, however many samples it has.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::column::Samples;
use crate::{Channel, Timestamp};
use std::collections::HashMap;
use std::time::Duration;

/// Nothing for this long is a silence, unless the channel is a slow one.
pub const SILENT_AFTER: Duration = Duration::from_secs(2);
/// The same in nanoseconds.
const LEAST: i64 = 2_000_000_000;
/// For a slow one it is this many of its usual intervals.
const TIMES: i64 = 5;
/// How many of the intervals before say what is usual.
const RECENT: usize = 64;
/// One in this many of them is not usual: the longest are left out.
const UNUSUAL: usize = 16;
/// With fewer of them nothing is expected of a channel yet.
const FEWEST: usize = 8;
/// They are looked for in this many samples: several can have one time.
const LOOK_BACK: usize = 4_096;

/// Whose samples did not come.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum Silent {
    /// Those of every channel of the source.
    All,
    /// Those of some, by their place among the source's channels, ascending.
    /// Others had samples in that time.
    Some(Vec<usize>),
}

/// A stretch of time without samples.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Silence {
    /// The last sample before it.
    pub from: Timestamp,
    /// The first one after it, or the end of the connection; else how long
    /// there was none so far.
    pub until: Timestamp,
    /// Whose samples did not come.
    pub silent: Silent,
    /// Whether samples came again, or the connection ended.
    pub over: bool,
}

/// What the samples of a source do not say of how long it was listened to.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Listened {
    /// Nothing had come by this time.
    quiet: Option<Timestamp>,
    /// Where each connection ended that another one followed, ascending.
    ends: Vec<Timestamp>,
}

impl Listened {
    /// The source was listened to until `until`, in the time of its samples, and
    /// had none since the last one.
    pub fn note_quiet(&mut self, until: Timestamp) {
        self.quiet = self.quiet.max(Some(until));
    }

    /// Samples come again over a new connection, where `newest` is the last one
    /// before it.
    pub fn begin_again(&mut self, newest: Timestamp) {
        let end = self.quiet.map_or(newest, |quiet| quiet.max(newest));
        if self.ends.last().is_none_or(|last| *last < end) {
            self.ends.push(end);
        }
    }

    /// Returns how long the source, whose last sample is at `newest`, was
    /// listened to.
    #[must_use]
    pub fn until(&self, newest: Timestamp) -> Timestamp {
        self.quiet.map_or(newest, |quiet| quiet.max(newest))
    }

    /// Returns where the first connection ended after the sample at `from` and
    /// before the next one, at `until`, if one did.
    fn end_within(&self, from: Timestamp, until: Option<Timestamp>) -> Option<Timestamp> {
        let first = self.ends.partition_point(|end| *end < from);
        let end = self.ends.get(first).copied()?;
        until.is_none_or(|until| end < until).then_some(end)
    }
}

/// What comes next in a channel, or in all of them, after a time.
#[derive(Clone, Copy, Debug)]
enum Next {
    /// No sample for more than [`LEAST`] after this one, or after the time that
    /// was asked for, until that one; none when it was the last.
    Gap(Timestamp, Option<Timestamp>),
    /// The steps are used up; there is no gap before this time.
    Unread(Timestamp),
}

/// Returns how long after `from` the time `until` is, nanoseconds.
fn since(from: Timestamp, until: Timestamp) -> i64 {
    until.as_nanos().saturating_sub(from.as_nanos())
}

/// Returns the first stretch longer than [`LEAST`], from `from` on, that has
/// none of `times`.
fn next_gap(times: Samples<'_, Timestamp>, from: Timestamp, steps: &mut usize) -> Next {
    let mut next = times.partition_point_back(|time| *time <= from);
    let (mut here, mut step) = (from, 1);
    while let Some(last) = times.len().checked_sub(1).filter(|last| next <= *last) {
        if *steps == 0 {
            return Next::Unread(here);
        }
        *steps -= 1;
        let reach = next.saturating_add(step - 1).min(last);
        let time = times[reach];
        if since(here, time) <= LEAST {
            (here, next) = (time, reach + 1);
            step = step.saturating_mul(2);
        } else if reach == next {
            return Next::Gap(here, Some(time));
        } else {
            step = (reach - next).div_ceil(2);
        }
    }
    Next::Gap(here, None)
}

/// The same for all of `columns` together: a stretch that has no sample of any.
fn next_gap_of_all(columns: &[Samples<'_, Timestamp>], from: Timestamp, steps: &mut usize) -> Next {
    let (mut here, mut until, mut agree) = (from, None, 0);
    for times in columns.iter().cycle() {
        match next_gap(*times, here, steps) {
            Next::Unread(time) => return Next::Unread(time),
            Next::Gap(from, end) if from > here => (here, until, agree) = (from, end, 1),
            Next::Gap(_, end) => {
                until = until.into_iter().chain(end).min();
                agree += 1;
            }
        }
        if let Some(end) = until.filter(|end| since(here, *end) <= LEAST) {
            (here, until, agree) = (end, None, 0);
        }
        if agree == columns.len() {
            break;
        }
    }
    Next::Gap(here, until)
}

/// Returns whether nothing for `long` nanoseconds after `from` is a silence for
/// the channel of `times`.
fn is_silence(times: Samples<'_, Timestamp>, from: Timestamp, long: i64) -> bool {
    if long <= LEAST {
        return false;
    }
    let before = times.partition_point_back(|time| *time <= from);
    let recent = times.range(before.saturating_sub(LOOK_BACK)..before);
    let mut newer = recent.iter().rev();
    let older = newer.clone().skip(1);
    let intervals = older
        .zip(&mut newer)
        .map(|(older, newer)| since(*older, *newer));
    let (mut known, mut as_long) = (0, 0);
    for interval in intervals.filter(|interval| *interval > 0).take(RECENT) {
        known += 1;
        as_long += usize::from(interval.saturating_mul(TIMES) >= long);
        if as_long > RECENT / UNUSUAL {
            return false;
        }
    }
    known >= FEWEST && as_long <= known / UNUSUAL
}

/// The channels of a source that share their times, and how far they were read.
#[derive(Clone, Debug)]
struct Column {
    /// The channels, ascending.
    channels: Vec<usize>,
    /// The time of the last sample read.
    read: Option<Timestamp>,
}

/// Reads the channels of a source and says when they were silent.
///
/// # Examples
///
/// ```
/// use octant_origin::silence::{Listened, Silent, SilenceWatch};
/// use octant_origin::{Channel, ChannelId, Timestamp};
/// use std::time::Duration;
///
/// // Ten samples a second, but none from 2 s until 7 s.
/// let at = |tenths: u64| Timestamp::UNIX_EPOCH + Duration::from_millis(100 * tenths);
/// let times = (0..=20).chain(70..100).map(at);
/// let id = ChannelId::parse("board/temp").unwrap();
/// let channel = Channel::float(id, times.map(|time| (time, 21.5)));
///
/// let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
/// watch.read(&[channel], &Listened::default(), usize::MAX, &mut found);
///
/// assert_eq!(found.len(), 1);
/// assert_eq!((found[0].from, found[0].until), (at(20), at(70)));
/// assert_eq!(found[0].silent, Silent::All);
/// ```
#[derive(Clone, Debug, Default)]
pub struct SilenceWatch {
    /// How many channels the source has.
    channels: usize,
    /// Those of them that have times of their own.
    columns: Vec<Column>,
    /// Up to when they were read together.
    read: Option<Timestamp>,
    /// How long the source had been listened to when all was read.
    now: Option<Timestamp>,
    /// The silences of the whole source that are over and that a channel which
    /// has not come back since may have been silent in.
    whole: Vec<(Timestamp, Timestamp)>,
    /// What was found and not given out, because not all was read.
    fresh: Vec<Silence>,
    /// The silences that are not over.
    open: Vec<Silence>,
}

impl SilenceWatch {
    /// Returns the silences that are not over, as far as was read, the oldest
    /// first.
    #[must_use]
    pub fn open(&self) -> &[Silence] {
        &self.open
    }

    /// Reads the samples of `channels`, those of one source, that are new since
    /// the last call, and adds each silence that is over to `found`, the oldest
    /// first. Takes about `most` steps, and returns whether there is more to
    /// read; what was found is given out once there is not.
    ///
    /// `channels` are those read before, with samples appended or their oldest
    /// ones dropped, and `listened` says how long the source was listened to.
    pub fn read(
        &mut self,
        channels: &[Channel],
        listened: &Listened,
        most: usize,
        found: &mut Vec<Silence>,
    ) -> bool {
        self.group(channels);
        let last = |column: &Column| channels[column.channels[0]].times().last().copied();
        let Some(newest) = self.columns.iter().filter_map(last).max() else {
            return false;
        };
        let now = Some(listened.until(newest));
        if self.now == now
            && self
                .columns
                .iter()
                .all(|column| column.read == last(column))
        {
            return false;
        }
        let columns = self.columns.iter();
        let times: Vec<_> = columns
            .map(|column| channels[column.channels[0]].times())
            .collect();
        // At least one for each, so that every call gets on.
        let mut steps = most.max(times.len() + 1);
        self.now = None;
        self.open.clear();
        if self.read_together(&times, listened, newest, &mut steps)
            || self.read_alone(&times, listened, newest, &mut steps)
        {
            self.open.clear();
            return true;
        }
        self.now = now;
        // Nothing read from now on goes back before what every channel has.
        let oldest = self.columns.iter().filter_map(|column| column.read).min();
        self.whole.retain(|(_, until)| Some(*until) > oldest);
        together(&mut self.fresh);
        together(&mut self.open);
        found.append(&mut self.fresh);
        false
    }

    /// Finds out which of `channels` share their times, when they are not those
    /// it knows.
    fn group(&mut self, channels: &[Channel]) {
        if self.channels == channels.len() {
            return;
        }
        *self = Self {
            channels: channels.len(),
            ..Self::default()
        };
        // Two that share them have their last sample at the same place.
        let mut known: HashMap<*const Timestamp, usize> = HashMap::new();
        for (at, channel) in channels.iter().enumerate() {
            let times = channel.times();
            let place = times.last().map(std::ptr::from_ref);
            let same = place.and_then(|place| known.get(&place)).copied();
            let same = same.filter(|column| {
                let first = self.columns[*column].channels[0];
                channels[first].times().shares_storage(&times)
            });
            if let Some(column) = same {
                self.columns[column].channels.push(at);
                continue;
            }
            if let Some(place) = place {
                known.insert(place, self.columns.len());
            }
            self.columns.push(Column {
                channels: vec![at],
                read: None,
            });
        }
    }

    /// Finds when no channel had a sample. Returns whether there is more to
    /// read.
    fn read_together(
        &mut self,
        times: &[Samples<'_, Timestamp>],
        listened: &Listened,
        newest: Timestamp,
        steps: &mut usize,
    ) -> bool {
        let first = || times.iter().filter_map(Samples::first).min().copied();
        let Some(mut here) = self.read.or_else(first) else {
            return false;
        };
        loop {
            let (from, until) = match next_gap_of_all(times, here, steps) {
                Next::Unread(time) => {
                    self.read = Some(time);
                    return true;
                }
                Next::Gap(from, until) => (from, until),
            };
            let end = listened.end_within(from, until).or(until);
            let end = end.unwrap_or_else(|| listened.until(newest));
            let long = since(from, end);
            if times.iter().any(|times| is_silence(*times, from, long)) {
                let silences = if until.is_some() {
                    self.whole.push((from, end));
                    &mut self.fresh
                } else {
                    &mut self.open
                };
                silences.push(Silence {
                    from,
                    until: end,
                    silent: Silent::All,
                    over: until.is_some(),
                });
            }
            here = until.unwrap_or(from);
            self.read = Some(here);
            if until.is_none() {
                return false;
            }
        }
    }

    /// Finds when a channel had no sample while others had. Returns whether
    /// there is more to read.
    fn read_alone(
        &mut self,
        times: &[Samples<'_, Timestamp>],
        listened: &Listened,
        newest: Timestamp,
        steps: &mut usize,
    ) -> bool {
        let still = self.open.first().map(|open| (open.from, open.until));
        for (column, times) in self.columns.iter_mut().zip(times) {
            let first = || times.first().copied();
            let Some(mut here) = column.read.or_else(first) else {
                continue;
            };
            loop {
                let (from, until) = match next_gap(*times, here, steps) {
                    Next::Unread(time) => {
                        column.read = Some(time);
                        return true;
                    }
                    Next::Gap(from, until) => (from, until),
                };
                let ended = listened.end_within(from, until);
                let end = ended.or(until);
                let end = end.unwrap_or_else(|| listened.until(newest));
                let alone = since(from, end) - silent_within(&self.whole, still, from, end);
                if is_silence(*times, from, alone) {
                    let silences = if until.is_some() {
                        &mut self.fresh
                    } else {
                        &mut self.open
                    };
                    silences.push(Silence {
                        from,
                        until: end,
                        silent: Silent::Some(column.channels.clone()),
                        over: until.or(ended).is_some(),
                    });
                }
                here = until.unwrap_or(from);
                column.read = Some(here);
                if until.is_none() {
                    break;
                }
            }
        }
        false
    }
}

/// Returns how much of the time from `from` until `until` the whole source was
/// silent, nanoseconds: in `whole`, which ascend, and in `still`.
fn silent_within(
    whole: &[(Timestamp, Timestamp)],
    still: Option<(Timestamp, Timestamp)>,
    from: Timestamp,
    until: Timestamp,
) -> i64 {
    let first = whole.partition_point(|silence| silence.1 <= from);
    let silences = whole[first..].iter().copied().chain(still);
    silences
        .take_while(|silence| silence.0 < until)
        .map(|silence| since(silence.0.max(from), silence.1.min(until)).max(0))
        .sum()
}

/// Sorts `silences`, and makes one of those of several channels that have the
/// same time.
fn together(silences: &mut Vec<Silence>) {
    silences.sort_unstable();
    silences.dedup_by(|next, last| {
        let same = (next.from, next.until, next.over) == (last.from, last.until, last.over);
        match (&mut last.silent, &mut next.silent) {
            (Silent::Some(all), Silent::Some(more)) if same => {
                all.append(more);
                all.sort_unstable();
                true
            }
            _ => false,
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChannelData, ChannelId};
    use proptest::prelude::*;

    /// The time `tenths` tenths of a second after the epoch.
    fn at(tenths: i64) -> Timestamp {
        Timestamp::from_nanos(tenths * 100_000_000)
    }

    /// Channels with samples at `times`, tenths of a second.
    fn channels(times: &[Vec<i64>]) -> Vec<Channel> {
        let channels = times.iter().enumerate().map(|(place, times)| {
            let id = ChannelId::parse(&format!("board/ch{place}")).unwrap();
            Channel::float(id, times.iter().map(|time| (at(*time), 1.0)))
        });
        channels.collect()
    }

    /// Every silence of `channels`, those that are not over last.
    fn all(channels: &[Channel], listened: &Listened) -> Vec<Silence> {
        let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
        assert!(!watch.read(channels, listened, usize::MAX, &mut found));
        found.extend_from_slice(watch.open());
        found
    }

    /// A silence from one tenth of a second until another.
    fn silence(from: i64, until: i64, silent: Silent, over: bool) -> Silence {
        let (from, until) = (at(from), at(until));
        Silence {
            from,
            until,
            silent,
            over,
        }
    }

    /// The same from the definition alone: every interval is looked at, and
    /// nothing is kept. `ends` are where connections ended, `now` is how long
    /// the source was listened to.
    fn by_definition(columns: &[Vec<i64>], ends: &[i64], now: i64) -> Vec<Silence> {
        let is_silence = |column: &[i64], from: i64, long: i64| {
            let before: Vec<i64> = column.iter().copied().filter(|t| *t <= from).collect();
            let steps = before.windows(2).map(|two| two[1] - two[0]);
            let mut steps: Vec<i64> = steps.filter(|step| *step > 0).collect();
            steps.reverse();
            steps.truncate(RECENT);
            steps.sort_unstable_by(|a, b| b.cmp(a));
            let usual = steps.get(steps.len() / UNUSUAL);
            let known = steps.len() >= FEWEST;
            known && long > 20 && usual.is_some_and(|usual| long > 5 * usual)
        };
        // Each interval, until its end or that of the connection.
        let gaps = |times: &[i64]| {
            let after = times.iter().skip(1).copied().map(Some).chain([None]);
            let gaps = times.iter().copied().zip(after).map(|(from, until)| {
                let mut ends = ends.iter().copied();
                let end = ends.find(|end| *end >= from && until.is_none_or(|until| *end < until));
                let over = end.or(until);
                (from, over.unwrap_or(now), over.is_some())
            });
            gaps.collect::<Vec<(i64, i64, bool)>>()
        };
        let mut together: Vec<i64> = columns.concat();
        together.sort_unstable();
        together.dedup();
        let mut whole = gaps(&together);
        whole.retain(|(from, until, _)| {
            let mut columns = columns.iter();
            columns.any(|column| is_silence(column, *from, until - from))
        });
        let mut found: Vec<Silence> = whole
            .iter()
            .map(|(from, until, over)| silence(*from, *until, Silent::All, *over))
            .collect();
        for (place, column) in columns.iter().enumerate() {
            for (from, until, over) in gaps(column) {
                let shared = whole.iter().map(|one| one.1.min(until) - one.0.max(from));
                let shared: i64 = shared.map(|shared| shared.max(0)).sum();
                if !is_silence(column, from, until - from - shared) {
                    continue;
                }
                let one = silence(from, until, Silent::Some(vec![place]), over);
                let same = found.iter_mut().find(|known| {
                    matches!(known.silent, Silent::Some(_))
                        && (known.from, known.until, known.over) == (one.from, one.until, one.over)
                });
                match same {
                    Some(Silence {
                        silent: Silent::Some(places),
                        ..
                    }) => places.push(place),
                    _ => found.push(one),
                }
            }
        }
        found.sort_unstable();
        found
    }

    #[test]
    fn a_source_that_stops_is_silent_after_two_seconds() {
        let quiet = |tenths| {
            let mut listened = Listened::default();
            listened.note_quiet(at(tenths));
            all(&channels(&[(0..=50).collect()]), &listened)
        };
        assert!(all(&channels(&[(0..=50).collect()]), &Listened::default()).is_empty());
        assert!(quiet(70).is_empty(), "two seconds are not more than two");
        assert_eq!(quiet(71), [silence(50, 71, Silent::All, false)]);
        assert_eq!(quiet(400), [silence(50, 400, Silent::All, false)]);
    }

    #[test]
    fn a_slow_source_is_silent_after_five_of_its_intervals() {
        let slow = |last: i64| {
            let times = (0..=20).map(|n| n * 30).chain([last]);
            all(&channels(&[times.collect()]), &Listened::default())
        };
        assert!(slow(600 + 150).is_empty());
        assert_eq!(slow(600 + 151), [silence(600, 751, Silent::All, true)]);
    }

    #[test]
    fn nothing_is_expected_of_a_channel_that_has_hardly_begun() {
        let begun = |intervals: i64| {
            let times = (0..=intervals).chain([100]).collect();
            all(&channels(&[times]), &Listened::default()).len()
        };
        assert_eq!((begun(7), begun(8)), (0, 1));
    }

    #[test]
    fn a_silence_does_not_hide_the_next_and_pauses_that_are_usual_are_none() {
        // Ten samples a second with four silences near each other.
        let times = (0..200).filter(|n| !matches!(n % 50, 10..40)).collect();
        let found = all(&channels(&[times]), &Listened::default());
        assert_eq!(found.len(), 4);
        // Ten samples at once, then six seconds of nothing: that is its way.
        let bursts = (0..1_000).filter(|n| n % 70 < 10).collect();
        let found = all(&channels(&[bursts]), &Listened::default());
        assert!(found.len() <= 5, "{} of 14", found.len());
        assert!(found.iter().all(|one| one.from < at(400)));
    }

    #[test]
    fn a_message_that_stops_while_others_come_is_silent_on_its_own() {
        // Two channels of one message, and one of another that goes on.
        let first: Vec<i64> = (0..=30).chain(80..100).collect();
        let columns = [first.clone(), (0..100).collect(), first];
        let found = all(&channels(&columns), &Listened::default());
        assert_eq!(found, [silence(30, 80, Silent::Some(vec![0, 2]), true)]);
    }

    #[test]
    fn a_board_that_stops_is_one_silence_however_many_messages_it_sends() {
        // One message each tenth of a second, one each second, one each ten.
        let stops = |step: i64| {
            let times = (0..100).map(move |n| n * step);
            times.filter(|time| !(301..350).contains(time)).collect()
        };
        let columns: Vec<Vec<i64>> = [1, 10, 100].map(stops).to_vec();
        let mut columns: Vec<Vec<i64>> = columns;
        columns[0].extend(100..=300);
        columns[0].extend(350..990);
        let found = all(&channels(&columns), &Listened::default());
        assert_eq!(found[0], silence(300, 350, Silent::All, true));
        // One of its messages does not come back with the others.
        columns[1].retain(|time| *time <= 300 || *time > 500);
        let found = all(&channels(&columns), &Listened::default());
        let late = silence(300, 510, Silent::Some(vec![1]), true);
        assert!(found.contains(&silence(300, 350, Silent::All, true)));
        assert!(found.contains(&late), "{found:?}");
    }

    #[test]
    fn what_is_between_two_connections_was_not_listened_to() {
        let times: Vec<i64> = (0..=50).chain(500..550).collect();
        // Ended while samples came: no silence.
        let mut listened = Listened::default();
        listened.begin_again(at(50));
        assert!(all(&channels(std::slice::from_ref(&times)), &listened).is_empty());
        // Ended after nothing had come for five seconds.
        let mut listened = Listened::default();
        listened.note_quiet(at(100));
        listened.begin_again(at(50));
        let expected = [silence(50, 100, Silent::All, true)];
        assert_eq!(all(&channels(&[times]), &listened), expected);
    }

    #[test]
    fn a_long_recording_is_read_in_a_few_steps() {
        // A thousand samples a second for twenty minutes, with one hole.
        let times = (0..1_200_000).filter(|ms| !(700_001..703_000).contains(ms));
        let time = |ms: i64| Timestamp::from_nanos(ms * 1_000_000);
        let id = ChannelId::parse("board/temp").unwrap();
        let channel = [Channel::float(id, times.map(|ms| (time(ms), 0.0)))];
        let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
        assert!(!watch.read(&channel, &Listened::default(), 5_000, &mut found));
        assert_eq!(found.len(), 1);
        let [one] = &found[..] else { return };
        assert_eq!((one.from, one.until), (time(700_000), time(703_000)));
    }

    #[test]
    fn channels_that_share_their_times_are_read_once() {
        let times: Vec<Timestamp> = (0..50).chain(100..150).map(at).collect();
        let id = |place: usize| ChannelId::parse(&format!("board/ch{place}")).unwrap();
        let first = Channel::float(id(0), times.iter().map(|time| (*time, 0.0)));
        let mut all = vec![first.clone()];
        all.extend((1..100).map(|place| {
            let values = ChannelData::Float(vec![0.0; times.len()]);
            Channel::with_shared_times(id(place), first.shared_times(), values).unwrap()
        }));
        let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
        assert!(!watch.read(&all, &Listened::default(), usize::MAX, &mut found));
        assert_eq!((watch.columns.len(), found.len()), (1, 1));
    }

    #[test]
    fn what_the_live_memory_lets_go_of_changes_nothing_that_was_read() {
        // Every hundred seconds nothing comes for four.
        let times: Vec<i64> = (0..60_000).filter(|n| n % 1_000 >= 40).collect();
        let expected = all(
            &channels(std::slice::from_ref(&times)),
            &Listened::default(),
        );
        assert_eq!(expected.len(), 59);
        let mut live = channels(&[times[..777].to_vec()]);
        let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
        assert!(!watch.read(&live, &Listened::default(), usize::MAX, &mut found));
        for batch in times[777..].chunks(777) {
            let times: Vec<Timestamp> = batch.iter().map(|time| at(*time)).collect();
            let values = ChannelData::Float(vec![1.0; times.len()]);
            live[0].append(&times, values).unwrap();
            assert!(!watch.read(&live, &Listened::default(), usize::MAX, &mut found));
            live[0].trim_to(LOOK_BACK);
        }
        assert!(live[0].len() < 30_000, "{} are still there", live[0].len());
        assert_eq!(found, expected);
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn the_same_samples_give_the_same_silences_however_they_arrive(
            messages in prop::collection::vec((0_usize..12, 0_usize..8), 1..400),
            batches in prop::collection::vec((1_usize..60, 0_i64..40, any::<bool>()), 1..12),
            most in 1_usize..60,
        ) {
            // Three messages of a board, the first of two channels: how long
            // after the one before each comes, tenths of a second.
            const STEPS: [i64; 12] = [0, 1, 1, 1, 1, 1, 2, 2, 5, 21, 30, 90];
            const WHO: [&[usize]; 8] = [&[0, 1], &[0, 1], &[0, 1], &[2], &[2], &[3], &[0, 1, 2], &[]];
            let mut now = 0;
            let samples: Vec<(i64, &[usize])> = messages
                .iter()
                .map(|(step, who)| {
                    now += STEPS[*step];
                    (now, WHO[*who])
                })
                .collect();

            // Live: a batch at a time, between some of which nothing came for a
            // while or the source was connected to again.
            let mut live = channels(&[vec![], vec![], vec![], vec![]]);
            let mut columns: [Vec<i64>; 4] = Default::default();
            let (mut watch, mut found) = (SilenceWatch::default(), Vec::new());
            let (mut listened, mut ends) = (Listened::default(), Vec::new());
            let mut newest: Option<i64> = None;
            let mut heard = None;
            let (mut next, mut turns) = (0, batches.iter().cycle());
            while next < samples.len() {
                let (count, quiet, again) = turns.next().unwrap();
                let batch = &samples[next..(next + count).min(samples.len())];
                if let Some(last) = newest {
                    let until = (last + quiet).min(batch[0].0);
                    listened.note_quiet(at(until));
                    heard = heard.max(Some(until));
                    while watch.read(&live, &listened, most, &mut found) {}
                    if *again {
                        listened.begin_again(at(last));
                        ends.push(heard.unwrap_or(last).max(last));
                    }
                }
                for (place, channel) in live.iter_mut().enumerate() {
                    let mine = batch.iter().filter(|(_, who)| who.contains(&place));
                    let mine: Vec<i64> = mine.map(|(time, _)| *time).collect();
                    let times: Vec<Timestamp> = mine.iter().map(|time| at(*time)).collect();
                    let values = ChannelData::Float(vec![0.0; times.len()]);
                    channel.append(&times, values).unwrap();
                    columns[place].extend(mine);
                }
                newest = columns.iter().filter_map(|column| column.last()).max().copied();
                next += batch.len();
                while watch.read(&live, &listened, most, &mut found) {}
            }
            found.extend_from_slice(watch.open());
            found.sort_unstable();

            // The same at once, and from the definition.
            let whole = channels(&columns);
            let mut at_once = all(&whole, &listened);
            at_once.sort_unstable();
            prop_assert_eq!(&found, &at_once);
            let until = heard.max(newest).unwrap_or(0);
            prop_assert_eq!(&found, &by_definition(&columns, &ends, until));
        }
    }
}
