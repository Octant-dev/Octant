//! # Limit Watch
//!
//! Finds when a channel was outside its limits: as its samples arrive, or over
//! a whole recording at once, with the same result.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/watch.rs` | Core | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Excursion`] | struct | a stretch of time outside the limits: from, until, how far, and whether it is over |
//! | [`LimitWatch`] | struct | reads a channel and says what was outside |
//! | [`LimitWatch::new`] | fn | a watch over limits, with how long a value must be back before it is over |
//! | [`LimitWatch::read`] | fn | reads what is new, up to a number of samples; says whether there is more |
//! | [`LimitWatch::open`] | fn | the excursion that is not over |
//! | [`LimitWatch::held_for`] | fn | leaves out what was outside for less than a time |
//! | [`StateWatch`] | struct | reads an on/off or state channel and says when it was in a state to be told of |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], its min/max index ([`crate::lod`]); [`limit_level`] |
//! | Used by | the app's alerts (`app/src/state/alerts.rs`) |
//!
//! ## Design
//!
//! **Only the samples decide.** What is found depends on the times and values
//! of the samples and on nothing else: not on the clock, nor on how many
//! arrive together. So a live stream and its replay give the same excursions.
//!
//! **One excursion for one event.** A value near its limit crosses it again
//! and again. Two samples outside belong together when none between them is
//! inside, or when they are less than the settling time apart; an excursion is
//! over with the first sample inside that is so much later than the last one
//! outside. It lasts until that last one, not until it was found to be over.
//!
//! **Held for a time.** A watch may ask that a value is outside for a time
//! before that counts. An excursion that is shorter is not told of; one that
//! lasts so long is, from its first sample.
//!
//! **What is inside is passed over.** The channel's min/max index says of a run
//! of blocks whether any sample in it is outside. So while nothing is, a
//! recording of millions of samples is read in a few steps, and only the blocks
//! where something happens are looked at sample by sample.
//!
//! `NaN` is no reading: it neither begins an excursion nor ends one.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::column::Samples;
use crate::lod::{NumericIndex, BLOCK};
use crate::{limit_level, Channel, LimitLevel, Limits, Timestamp};
use std::ops::Range;
use std::time::Duration;

mod states;

pub use states::StateWatch;

/// What finding the next excursion costs, in samples looked at one by one.
const SEARCH: usize = 256;

/// A stretch of time in which a channel was outside its limits.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Excursion {
    /// The first sample outside.
    pub from: Timestamp,
    /// The last sample outside, so far or at all.
    pub until: Timestamp,
    /// The most severe level it reached.
    pub level: LimitLevel,
    /// The first sample at that level.
    pub reached: Timestamp,
    /// The value farthest outside the limits of that level.
    pub worst: f64,
    /// When it was that far, the first time.
    pub worst_at: Timestamp,
    /// Whether the value came back and stayed.
    pub over: bool,
}

/// How far a watch has read.
#[derive(Clone, Copy, Debug)]
struct Mark {
    /// The time of the last sample read.
    time: Timestamp,
    /// How many samples of that time were read: several may share one.
    same: usize,
}

/// Reads a channel and says when it was outside its limits.
///
/// # Examples
///
/// ```
/// use octant_origin::watch::LimitWatch;
/// use octant_origin::{Channel, ChannelId, LimitLevel, Limits, Timestamp};
/// use std::time::Duration;
///
/// let second = |s| Timestamp::UNIX_EPOCH + Duration::from_secs(s);
/// let samples = [20.0, 31.0, 42.0, 25.0, 24.0, 23.0];
/// let samples = (0..).map(second).zip(samples);
/// let channel = Channel::float(ChannelId::parse("motor/temp").unwrap(), samples);
///
/// let warning = Limits::new(None, Some(30.0)).unwrap();
/// let alarm = Limits::new(None, Some(40.0)).unwrap();
/// let mut watch = LimitWatch::new(Some(warning), Some(alarm), Duration::from_secs(1));
/// let mut found = Vec::new();
/// watch.read(&channel, usize::MAX, &mut found);
///
/// assert_eq!(found.len(), 1);
/// assert_eq!((found[0].from, found[0].until), (second(1), second(2)));
/// assert_eq!((found[0].level, found[0].worst), (LimitLevel::Alarm, 42.0));
/// assert!(watch.open().is_none());
/// ```
#[derive(Clone, Debug)]
pub struct LimitWatch {
    /// Outside these a value is at warning.
    warning: Option<Limits>,
    /// Outside these a value is at alarm.
    alarm: Option<Limits>,
    /// How long after the last sample outside one inside ends an excursion,
    /// nanoseconds.
    settle: i64,
    /// How long an excursion lasts at least to be told of, nanoseconds.
    hold: i64,
    /// How far it has read; `None` before the first sample.
    mark: Option<Mark>,
    /// The excursion that is not over.
    open: Option<Excursion>,
    /// Whether a sample was inside since the last one outside.
    back: bool,
}

impl LimitWatch {
    /// Makes a watch over `warning` and `alarm`, whose excursions are over once
    /// the value has been inside for `settle`.
    #[must_use]
    pub fn new(warning: Option<Limits>, alarm: Option<Limits>, settle: Duration) -> Self {
        Self {
            warning,
            alarm,
            settle: i64::try_from(settle.as_nanos()).unwrap_or(i64::MAX),
            hold: 0,
            mark: None,
            open: None,
            back: false,
        }
    }

    /// Makes the watch leave out the excursions that last less than `hold`, from
    /// their first sample outside to their last.
    #[must_use]
    pub fn held_for(mut self, hold: Duration) -> Self {
        self.hold = i64::try_from(hold.as_nanos()).unwrap_or(i64::MAX);
        self
    }

    /// Returns the excursion that is not over, as far as it was read, once it
    /// has lasted as long as the watch asks.
    #[must_use]
    pub fn open(&self) -> Option<&Excursion> {
        self.open.as_ref().filter(|open| self.is_held(open))
    }

    /// Returns whether `excursion` has lasted as long as the watch asks.
    fn is_held(&self, excursion: &Excursion) -> bool {
        let from = excursion.from.as_nanos();
        excursion.until.as_nanos().saturating_sub(from) >= self.hold
    }

    /// Reads the samples of `channel` that are new since the last call and adds
    /// each excursion that is over to `found`. Does about as much
    /// as looking at `most` samples one by one, and returns whether there are
    /// more to read.
    ///
    /// `channel` is the one read before, with samples appended or its oldest
    /// ones dropped. A channel that is not numeric has no limits to be outside
    /// of.
    pub fn read(&mut self, channel: &Channel, most: usize, found: &mut Vec<Excursion>) -> bool {
        let times = channel.times();
        let begun = self.next(times);
        if begun >= times.len() {
            // Nothing is new: the values are not looked at.
            return false;
        }
        let Some(numeric) = channel.numeric() else {
            return false;
        };
        let values = numeric.values(channel);
        let end = times.len().min(values.len());
        let begun = begun.min(end);
        let mut next = begun;
        let mut left = most.max(1);
        while next < end {
            if self.open.is_none() {
                let outside = self.first_outside(values, numeric.index(), next..end);
                let Some(at) = outside else {
                    next = end;
                    break;
                };
                next = at;
                // At least one, so that every call gets on.
                left = left.saturating_sub(SEARCH).max(usize::from(left > 0));
            }
            if left == 0 {
                break;
            }
            let stop = next.saturating_add(left.min(BLOCK)).min(end);
            left -= stop - next;
            let samples = times
                .range(next..stop)
                .iter()
                .zip(values.range(next..stop).iter());
            for (&time, &value) in samples {
                self.take(time, value, found);
                next += 1;
                // Nothing is open: the index finds the next one sooner.
                if self.open.is_none() {
                    break;
                }
            }
        }
        if next > begun {
            self.mark = times.get(next - 1).map(|&time| Mark {
                time,
                same: same_time(times, next - 1),
            });
        }
        next < end
    }

    /// Returns where the first sample is that was not read.
    fn next(&self, times: Samples<'_, Timestamp>) -> usize {
        let Some(mark) = self.mark else {
            return 0;
        };
        let past = times.partition_point_back(|time| *time <= mark.time);
        // Those of its time are the last ones that were read, unless more of
        // that time came.
        let before = past.checked_sub(mark.same + 1);
        if before.is_none_or(|at| times.get(at).is_none_or(|time| *time < mark.time)) {
            return past;
        }
        let first = times.partition_point(|time| *time < mark.time);
        (first + mark.same).min(past)
    }

    /// Takes the next sample.
    fn take(&mut self, time: Timestamp, value: f64, found: &mut Vec<Excursion>) {
        if value.is_nan() {
            return;
        }
        let level = limit_level(value, self.warning.as_ref(), self.alarm.as_ref());
        let outside = level > LimitLevel::Normal;
        if let Some(open) = self.open {
            let since = time.as_nanos().saturating_sub(open.until.as_nanos());
            // One outside goes on with it unless the value was back so long.
            let settled = since >= self.settle && (self.back || !outside);
            if settled {
                if self.is_held(&open) {
                    found.push(Excursion { over: true, ..open });
                }
                self.open = None;
            }
        }
        self.back = !outside;
        if !outside {
            return;
        }
        let far = self.beyond(value, level);
        let known = self.open.map(|open| self.beyond(open.worst, open.level));
        let open = self.open.get_or_insert(Excursion {
            from: time,
            until: time,
            level,
            reached: time,
            worst: value,
            worst_at: time,
            over: false,
        });
        open.until = time;
        if level > open.level {
            (open.level, open.reached) = (level, time);
            (open.worst, open.worst_at) = (value, time);
        } else if level == open.level && known.is_some_and(|known| far > known) {
            (open.worst, open.worst_at) = (value, time);
        }
    }

    /// Returns how far `value` is outside the limits that put it at `level`.
    fn beyond(&self, value: f64, level: LimitLevel) -> f64 {
        let limits = match level {
            LimitLevel::Alarm => self.alarm,
            LimitLevel::Warning | LimitLevel::Normal => self.warning,
        };
        let below = limits
            .and_then(|limits| limits.low())
            .map(|low| low - value);
        let above = limits
            .and_then(|limits| limits.high())
            .map(|high| value - high);
        below.into_iter().chain(above).fold(0.0, f64::max)
    }

    /// Returns where the first sample in `range` is that is outside, asking the
    /// index about runs of blocks and looking at samples only where it says
    /// that one is.
    fn first_outside(
        &self,
        values: Samples<'_, f64>,
        index: NumericIndex<'_>,
        range: Range<usize>,
    ) -> Option<usize> {
        let level = |value| limit_level(value, self.warning.as_ref(), self.alarm.as_ref());
        let any = |part: &Range<usize>| {
            let (low, high) = index.range(values, part.clone())?;
            (level(low).max(level(high)) > LimitLevel::Normal).then_some(())
        };
        // In steps that grow, so that one nearby is found at once; each ends on
        // a block's edge, where the index answers without a scan.
        let (mut start, mut length) = (range.start, BLOCK);
        let mut end = loop {
            if start >= range.end {
                return None;
            }
            let stop = (start + length).next_multiple_of(BLOCK).min(range.end);
            if any(&(start..stop)).is_some() {
                break stop;
            }
            (start, length) = (stop, length.saturating_mul(2));
        };
        while end - start > BLOCK {
            let middle = (start + (end - start) / 2).next_multiple_of(BLOCK);
            let middle = if middle < end { middle } else { middle - BLOCK };
            if any(&(start..middle)).is_some() {
                end = middle;
            } else {
                start = middle;
            }
        }
        let mut part = values.range(start..end).iter();
        part.position(|value| level(*value) > LimitLevel::Normal)
            .map(|at| start + at)
    }
}

/// Returns how many samples up to the one `at` have its time.
fn same_time(times: Samples<'_, Timestamp>, at: usize) -> usize {
    let time = times.get(at);
    let alone = at == 0 || times.get(at - 1) != time;
    if alone {
        return 1;
    }
    at + 1 - times.partition_point(|other| Some(other) < time)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChannelData, ChannelId};
    use proptest::prelude::*;

    /// How long a value must be back, in the tests' milliseconds.
    const SETTLE: i64 = 5;

    /// The time `ms` milliseconds after the epoch.
    fn at(ms: i64) -> Timestamp {
        Timestamp::from_nanos(ms * 1_000_000)
    }

    /// The channel of `samples`: milliseconds and values.
    fn channel(samples: &[(i64, f64)]) -> Channel {
        let samples = samples.iter().map(|(ms, value)| (at(*ms), *value));
        Channel::float(ChannelId::parse("rig/temp").unwrap(), samples)
    }

    /// A watch for warnings outside 0 to 10 and alarms outside -5 to 20.
    fn watch() -> LimitWatch {
        let limits = |low, high| Limits::new(Some(low), Some(high)).ok();
        let settle = Duration::from_millis(SETTLE.unsigned_abs());
        LimitWatch::new(limits(0.0, 10.0), limits(-5.0, 20.0), settle)
    }

    /// Everything `watch` finds in `channel`, the one that is open last.
    fn all(mut watch: LimitWatch, channel: &Channel) -> Vec<Excursion> {
        let mut found = Vec::new();
        assert!(!watch.read(channel, usize::MAX, &mut found));
        found.extend(watch.open().copied());
        found
    }

    /// The same from the definition alone: no index, no state kept between
    /// samples.
    fn by_definition(samples: &[(i64, f64)]) -> Vec<Excursion> {
        let rules = watch();
        let level = |v: f64| limit_level(v, rules.warning.as_ref(), rules.alarm.as_ref());
        let read: Vec<(i64, f64)> = samples.iter().copied().filter(|s| !s.1.is_nan()).collect();
        let outside = |s: &(i64, f64)| level(s.1) > LimitLevel::Normal;
        let mut groups: Vec<Vec<usize>> = Vec::new();
        for index in (0..read.len()).filter(|index| outside(&read[*index])) {
            let together = groups
                .last()
                .and_then(|group| group.last())
                .is_some_and(|last| {
                    let settled = |s: &(i64, f64)| s.0 - read[*last].0 >= SETTLE;
                    let between = &read[last + 1..index];
                    between.is_empty() || !settled(&read[index])
                });
            match groups.last_mut().filter(|_| together) {
                Some(group) => group.push(index),
                None => groups.push(vec![index]),
            }
        }
        let excursion = |group: &Vec<usize>| {
            let all = || group.iter().map(|index| read[*index]);
            let top = all().map(|s| level(s.1)).max().unwrap();
            let reached = all().find(|s| level(s.1) == top).unwrap();
            let mut worst = reached;
            for one in all().filter(|s| level(s.1) == top) {
                if rules.beyond(one.1, top) > rules.beyond(worst.1, top) {
                    worst = one;
                }
            }
            let last = *group.last().unwrap();
            let after = &read[last + 1..];
            Excursion {
                from: at(read[group[0]].0),
                until: at(read[last].0),
                level: top,
                reached: at(reached.0),
                worst: worst.1,
                worst_at: at(worst.0),
                over: after.iter().any(|s| s.0 - read[last].0 >= SETTLE),
            }
        };
        groups.iter().map(excursion).collect()
    }

    #[test]
    fn a_value_that_chatters_at_its_limit_is_one_excursion() {
        let samples = [
            (0, 9.0),
            (1, 11.0),
            (2, 9.0),
            (3, 12.0),
            (4, 9.0),
            (8, 9.0),
            (9, 9.0),
        ];
        let found = all(watch(), &channel(&samples));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].from, found[0].until), (at(1), at(3)));
        assert_eq!((found[0].worst, found[0].worst_at), (12.0, at(3)));
        assert!(found[0].over, "at 8 ms it was back for 5 ms");
        let open = all(watch(), &channel(&samples[..5]));
        assert!(!open[0].over, "at 4 ms it was back for one");
    }

    #[test]
    fn a_warning_that_becomes_an_alarm_is_one_excursion_at_alarm() {
        let found = all(
            watch(),
            &channel(&[(0, 15.0), (1, 21.0), (2, 25.0), (3, 19.9)]),
        );
        assert_eq!(found.len(), 1);
        let one = found[0];
        assert_eq!(
            (one.level, one.from, one.reached),
            (LimitLevel::Alarm, at(0), at(1))
        );
        assert_eq!((one.worst, one.worst_at, one.until), (25.0, at(2), at(3)));
        // Below as well as above, and farther below than above.
        let found = all(watch(), &channel(&[(0, 21.0), (1, -30.0), (2, 22.0)]));
        assert_eq!((found[0].worst, found[0].worst_at), (-30.0, at(1)));
    }

    #[test]
    fn a_value_outside_for_less_than_the_hold_time_is_left_out() {
        // Outside for 200 ms, back for two seconds, then outside for 900 ms.
        let samples: Vec<(i64, f64)> = (0..60)
            .map(|step| {
                let outside = (5..=7).contains(&step) || (30..=39).contains(&step);
                (step * 100, if outside { 12.0 } else { 5.0 })
            })
            .collect();
        let spans = |watch: LimitWatch| -> Vec<_> {
            let found = all(watch, &channel(&samples));
            found.iter().map(|one| (one.from, one.until)).collect()
        };
        let (short, long) = ((at(500), at(700)), (at(3_000), at(3_900)));
        assert_eq!(spans(watch()), [short, long]);
        let held = |ms| watch().held_for(Duration::from_millis(ms));
        assert_eq!(spans(held(200)), [short, long], "as long is enough");
        assert_eq!(spans(held(201)), [long], "it begins at its first sample");
        assert_eq!(spans(held(901)), []);
        // One that goes on is told of once it has lasted so long.
        let mut watch = held(300);
        let mut open = |until: usize| {
            watch.read(&channel(&samples[..until]), usize::MAX, &mut Vec::new());
            watch.open().map(|open| open.from)
        };
        assert_eq!((open(33), open(34)), (None, Some(at(3_000))));
    }

    #[test]
    fn no_reading_neither_begins_an_excursion_nor_ends_one() {
        let none = f64::NAN;
        assert!(all(watch(), &channel(&[(0, none), (1, 5.0), (2, none)])).is_empty());
        let found = all(
            watch(),
            &channel(&[(0, 11.0), (1, none), (50, none), (60, 11.0)]),
        );
        assert_eq!(found.len(), 1, "nothing says it was back");
        assert_eq!(
            (found[0].from, found[0].until, found[0].over),
            (at(0), at(60), false)
        );
    }

    #[test]
    fn a_long_recording_is_passed_over_and_its_one_sample_outside_found() {
        let mut samples: Vec<(i64, f64)> = (0..300_000).map(|ms| (ms, 5.0)).collect();
        samples[217_013].1 = 10.5;
        let mut watch = watch();
        let mut found = Vec::new();
        // One search and a block of samples, of the 300 000.
        let most = SEARCH + BLOCK;
        assert!(!watch.read(&channel(&samples), most, &mut found));
        assert_eq!(found.len(), 1);
        assert_eq!((found[0].from, found[0].until), (at(217_013), at(217_013)));
    }

    #[test]
    fn what_the_live_memory_lets_go_of_changes_nothing_that_was_read() {
        // Outside for 40 ms of every 1 000, and chattering where it comes back.
        let value = |ms: i64| match ms % 1_000 {
            0..40 => 12.0,
            40..60 if ms % 2 == 0 => 10.5,
            _ => 5.0,
        };
        let samples: Vec<(i64, f64)> = (0..100_000).map(|ms| (ms / 2, value(ms))).collect();
        let expected = all(watch(), &channel(&samples));
        assert_eq!(expected.len(), 100);
        let mut live = channel(&samples[..777]);
        let (mut one, mut found) = (watch(), Vec::new());
        assert!(!one.read(&live, usize::MAX, &mut found));
        for batch in samples[777..].chunks(777) {
            let times: Vec<Timestamp> = batch.iter().map(|s| at(s.0)).collect();
            let values = batch.iter().map(|s| s.1).collect();
            live.append(&times, ChannelData::Float(values)).unwrap();
            assert!(!one.read(&live, usize::MAX, &mut found));
            live.trim_to(1_000);
        }
        assert!(live.len() < 20_000, "{} are still there", live.len());
        found.extend(one.open().copied());
        assert_eq!(found, expected);
    }

    #[test]
    fn a_channel_without_numbers_or_limits_has_no_excursions() {
        let id = ChannelId::parse("rig/mode").unwrap();
        let words = Channel::text(id, [(at(0), "on".to_owned())]);
        assert!(all(watch(), &words).is_empty());
        let free = LimitWatch::new(None, None, Duration::ZERO);
        assert!(all(free, &channel(&[(0, 1e9), (1, f64::INFINITY)])).is_empty());
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(512))]

        #[test]
        fn the_same_samples_give_the_same_excursions_however_they_arrive(
            steps in prop::collection::vec((0_i64..4, 0_usize..12), 1..700),
            batches in prop::collection::vec(1_usize..90, 1..40),
            most in 1_usize..200,
                    ) {
            // Times that repeat, and values on, inside and far outside the limits.
            const VALUES: [f64; 12] = [
                5.0, 5.0, 5.0, 5.0, 0.0, 10.0, 10.5, -0.5, 20.0, 21.0, -40.0, f64::NAN,
            ];
            let mut ms = 0;
            let samples: Vec<(i64, f64)> = steps
                .iter()
                .map(|(step, value)| {
                    ms += step;
                    (ms, VALUES[*value])
                })
                .collect();
            let expected = by_definition(&samples);
            prop_assert_eq!(&all(watch(), &channel(&samples)), &expected);

            // The same live: in batches, a few samples a call.
            let first = batches[0].min(samples.len());
            let mut live = channel(&samples[..first]);
            let (mut one, mut found) = (watch(), Vec::new());
            let mut sizes = batches.iter().copied().cycle();
            let mut next = first;
            loop {
                while one.read(&live, most, &mut found) {}
                if next == samples.len() {
                    break;
                }
                let end = (next + sizes.next().unwrap()).min(samples.len());
                let (times, values) = samples[next..end].iter().map(|s| (at(s.0), s.1)).unzip::<_, _, Vec<_>, Vec<_>>();
                live.append(&times, ChannelData::Float(values)).unwrap();
                next = end;
            }
            found.extend(one.open().copied());
            prop_assert_eq!(&found, &expected);
        }
    }
}
