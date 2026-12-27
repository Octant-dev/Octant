//! # State Watch
//!
//! Finds when an on/off or state channel was in a state that is to be told of:
//! as its samples arrive, or over a whole recording at once.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/watch/states.rs` | Core | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`StateWatch`] | struct | reads a channel and says when it was in one of some states |
//! | [`StateWatch::read`] | fn | reads what is new, up to a number of changes; says whether there is more |
//! | [`StateWatch::open`] | fn | the stretch that is not over |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel::transitions`]; [`Excursion`] |
//! | Used by | the app's alerts (`app/src/state/alerts.rs`) |
//!
//! ## Design
//!
//! **Each time in a state is one.** A stretch begins with the sample that sets
//! the state and lasts until the next change, or until the newest sample. Going
//! from one state to be told of into another is two stretches. One that the
//! channel begins with counts too: nobody was told of it.
//!
//! **What is let go of was read.** The live memory drops the oldest samples, and
//! moves the change that is still in effect to the first one left. A stretch
//! keeps the time it began at.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Excursion;
use crate::{Channel, LimitLevel, Transition};

/// Reads an on/off or state channel and says when it was in a state that has a
/// level. The value of an [`Excursion`] it finds is the state's code.
///
/// # Examples
///
/// ```
/// use octant_origin::watch::StateWatch;
/// use octant_origin::{Channel, ChannelId, LimitLevel, Timestamp};
/// use std::time::Duration;
///
/// let second = |s| Timestamp::UNIX_EPOCH + Duration::from_secs(s);
/// let samples = [false, true, true, false];
/// let samples = (0..).map(second).zip(samples);
/// let channel = Channel::boolean(ChannelId::parse("motor/fault").unwrap(), samples);
///
/// let mut watch = StateWatch::default();
/// let mut found = Vec::new();
/// let fault = |code| if code == 1 { LimitLevel::Alarm } else { LimitLevel::Normal };
/// watch.read(&channel, fault, usize::MAX, &mut found);
/// assert_eq!((found[0].from, found[0].until), (second(1), second(3)));
/// ```
#[derive(Clone, Debug, Default)]
pub struct StateWatch {
    /// The last change read: the state in effect.
    last: Option<Transition>,
    /// The stretch in that state, when it is one to be told of.
    open: Option<Excursion>,
}

impl StateWatch {
    /// Returns the stretch that is not over, as far as it was read.
    #[must_use]
    pub fn open(&self) -> Option<&Excursion> {
        self.open.as_ref()
    }

    /// Reads the changes of `channel` that are new since the last call and adds
    /// each stretch that is over to `found`; `level` says of a state's code how
    /// severe it is, and has to say the same at each call. Reads at most `most`
    /// changes, and returns whether there are more.
    ///
    /// `channel` is the one read before, with samples appended or its oldest
    /// ones dropped. A channel that is neither on/off nor a state has none.
    pub fn read(
        &mut self,
        channel: &Channel,
        level: impl Fn(u32) -> LimitLevel,
        most: usize,
        found: &mut Vec<Excursion>,
    ) -> bool {
        let changes = channel.transitions();
        let Some(&newest) = channel.times().last() else {
            return false;
        };
        let mut next = self.last.map_or(0, |last| {
            changes.partition_point_back(|change| change.at < last.at)
        });
        self.take_back(next, |index| changes.get(index).copied());
        // The last change is read again, on top of those that are new.
        let end = next.saturating_add(most.max(1)).saturating_add(1);
        let end = end.min(changes.len());
        while next < end {
            let Some(&change) = changes.get(next) else {
                break;
            };
            next += 1;
            if self.last.is_some_and(|last| last.code == change.code) {
                // The one in effect, or it moved to the first sample left.
                self.last = Some(change);
                continue;
            }
            let replaced = self.last.is_some_and(|last| last.at == change.at);
            if let Some(open) = self.open.take().filter(|_| !replaced) {
                found.push(Excursion {
                    until: change.at,
                    over: true,
                    ..open
                });
            }
            self.last = Some(change);
            let level = level(change.code);
            self.open = (level > LimitLevel::Normal).then(|| Excursion {
                from: change.at,
                until: change.at,
                level,
                reached: change.at,
                worst: f64::from(change.code),
                worst_at: change.at,
                over: false,
            });
        }
        let more = next < changes.len();
        if let Some(open) = &mut self.open {
            open.until = changes.get(next).map_or(newest, |after| after.at);
        }
        more
    }

    /// Forgets the last change when the channel has it no more: a later sample
    /// of the same time put back the state before it. `next` is where it was.
    fn take_back(&mut self, next: usize, change: impl Fn(usize) -> Option<Transition>) {
        let Some(last) = self.last else {
            return;
        };
        let is_there = change(next).is_some_and(|change| change.at == last.at);
        let before = next.checked_sub(1).and_then(&change);
        if let Some(before) = before.filter(|_| !is_there) {
            self.last = Some(before);
            self.open = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChannelData, ChannelId, Timestamp};
    use proptest::prelude::*;

    /// The time `ms` milliseconds in.
    fn at(ms: usize) -> Timestamp {
        Timestamp::from_nanos(i64::try_from(ms).unwrap() * 1_000_000)
    }

    /// OFF is as it should be, HOT a warning and FAULT an alarm.
    fn level(code: u32) -> LimitLevel {
        [LimitLevel::Normal, LimitLevel::Warning, LimitLevel::Alarm][code as usize]
    }

    /// A channel in these states, a sample each 100 ms.
    fn channel(codes: &[u32]) -> Channel {
        let labels = ["OFF", "HOT", "FAULT"].map(str::to_owned).to_vec();
        let samples = codes.iter().enumerate();
        let samples = samples.map(|(step, code)| (at(step * 100), *code));
        Channel::state(ChannelId::parse("rig/mode").unwrap(), labels, samples).unwrap()
    }

    /// What a watch finds in `channel`, with the stretch that is not over.
    fn all(channel: &Channel) -> Vec<Excursion> {
        let (mut watch, mut found) = (StateWatch::default(), Vec::new());
        assert!(!watch.read(channel, level, usize::MAX, &mut found));
        found.extend(watch.open().copied());
        found
    }

    #[test]
    fn each_time_in_a_state_with_a_level_is_a_stretch() {
        let found = all(&channel(&[1, 0, 0, 2, 2, 1, 0, 2]));
        let seen: Vec<_> = found
            .iter()
            .map(|one| (one.from, one.until, one.worst, one.level, one.over))
            .collect();
        let (warning, alarm) = (LimitLevel::Warning, LimitLevel::Alarm);
        assert_eq!(
            seen,
            [
                (at(0), at(100), 1.0, warning, true),
                (at(300), at(500), 2.0, alarm, true),
                (at(500), at(600), 1.0, warning, true),
                (at(700), at(700), 2.0, alarm, false),
            ]
        );
        assert!(all(&channel(&[0; 5])).is_empty());
        assert!(all(&channel(&[])).is_empty());
    }

    #[test]
    fn a_number_channel_is_in_no_state() {
        let samples = [(at(0), 1.0), (at(100), 2.0)];
        let id = ChannelId::parse("rig/temp").unwrap();
        assert!(all(&Channel::float(id, samples)).is_empty());
    }

    #[test]
    fn a_state_put_back_at_the_same_time_was_never_entered() {
        let mut channel = channel(&[0, 0]);
        let (mut watch, mut found) = (StateWatch::default(), Vec::new());
        for (ms, code) in [(200, 2), (200, 0), (300, 0)] {
            channel.append(&[at(ms)], codes(&[code])).unwrap();
            watch.read(&channel, level, usize::MAX, &mut found);
        }
        assert_eq!((found.len(), watch.open()), (0, None));
    }

    /// The values of a batch of samples.
    fn codes(codes: &[u32]) -> ChannelData {
        ChannelData::State {
            codes: codes.to_vec(),
            labels: ["OFF", "HOT", "FAULT"].map(str::to_owned).to_vec().into(),
        }
    }

    proptest! {
        #[test]
        fn the_same_samples_give_the_same_stretches_however_they_arrive(
            values in prop::collection::vec(0_u32..3, 1..60),
            batch in 1_usize..9,
            most in 1_usize..4,
            kept in 1_usize..20,
        ) {
            let mut live = channel(&[]);
            let (mut watch, mut found) = (StateWatch::default(), Vec::new());
            for (number, part) in values.chunks(batch).enumerate() {
                let first = number * batch;
                let times: Vec<_> = (first..first + part.len()).map(|step| at(step * 100)).collect();
                live.append(&times, codes(part)).unwrap();
                while watch.read(&live, level, most, &mut found) {}
                live.trim_to(kept);
            }
            found.extend(watch.open().copied());
            prop_assert_eq!(found, all(&channel(&values)));
        }
    }
}
