//! # Kept Columns
//!
//! The drawable form of a channel that grows, kept from one frame to the next.
//! [`crate::lod::visible_points`] cuts the range it is asked for into columns,
//! so a range that moves by a little gives other columns everywhere. Here the
//! columns lie on a fixed grid of times: when the range moves with new data,
//! as a live plot's does, every column but the newest stays what it was, and
//! only the new ones are worked out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/kept.rs` | Core | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`KeptColumns`] | struct | the columns of one channel at one width, kept between calls |
//! | [`KeptColumns::visible_points`] | fn | what to draw of the channel over a range, from the kept columns and the new |
//! | [`KeptColumns::columns_to_read`] | fn | how many of those columns are new: how much work it is |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`crate::lod`] (the index of a channel's values, the trace it returns) |
//! | Used by | the app (`app/src/ui/traces.rs`), for the channels of live sources |
//!
//! ## Design
//!
//! Column `n` holds the samples from `n · width` up to `(n + 1) · width`
//! nanoseconds, or, when columns hold many blocks, from the first block that
//! starts at or after the one to the first at or after the other, as
//! [`crate::lod::visible_points`] snaps them. A channel only grows at its end
//! (an append before its last time is refused) and is only trimmed at its
//! front, so a column is final once a sample (or a block) lies at or after its
//! upper edge, and until its lower edge is trimmed. The columns that are not
//! final are worked out again each time.
//!
//! **The width** is rounded down to one of a few ([`steady_width`]). A range
//! that grows, as one that shows all of a live channel does, would otherwise
//! give another width at every sample, and with it another place to every edge:
//! `n` is counted from 1970, so the smallest change moves them all by any part
//! of a column. The columns are so up to a quarter narrower than asked for.
//!
//! The first and the last column can reach past the range by up to one column;
//! the plot's clipping cuts them.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::lod::{self, Reader, TracePoint, VisibleTrace};
use crate::{Channel, TimeRange};
use std::ops::RangeInclusive;

/// The columns of one channel, kept between the calls that draw it.
///
/// Use one for one channel: it cannot tell that another, or other data under
/// the same name, was given to it. Make a new one then.
///
/// # Examples
///
/// ```
/// use octant_origin::kept::KeptColumns;
/// use octant_origin::{Channel, ChannelId, Timestamp};
/// use std::time::Duration;
///
/// let at = |ms| Timestamp::UNIX_EPOCH + Duration::from_millis(ms);
/// let channel = Channel::float(
///     ChannelId::parse("a/b").unwrap(),
///     (0..100_000).map(|i| (at(i), (i % 10) as f64)),
/// );
/// let mut kept = KeptColumns::default();
/// let trace = kept.visible_points(&channel, &(at(0)..=at(50_000)), 500);
/// assert!(trace.decimated);
/// assert_eq!((trace.points[1].min, trace.points[1].max), (0.0, 9.0));
/// ```
#[derive(Clone, Debug, Default)]
pub struct KeptColumns {
    /// The width of a column in nanoseconds; 0 before the first.
    width: i64,
    /// Whether the edges are moved to blocks.
    snapped: bool,
    /// The number of the first column kept.
    first: i64,
    /// The final columns from it on, one after another; `None` holds no
    /// number.
    columns: Vec<Option<TracePoint>>,
}

/// Returns the width of the columns for one of `width` nanoseconds: the most
/// that is not more and has no other digits than its first three in binary, so
/// four of them between a width and twice that.
fn steady_width(width: i64) -> i64 {
    let digits = i64::BITS - width.max(1).leading_zeros();
    let rest = digits.saturating_sub(3);
    (width.max(1) >> rest) << rest
}

/// How a range of a channel is cut into columns.
struct Cut<'a> {
    /// Reads a column of the channel.
    reader: Reader<'a>,
    /// The width of a column in nanoseconds.
    width: i64,
    /// The number of the first column and of the last.
    columns: RangeInclusive<i64>,
    /// How many samples the range holds.
    samples: usize,
}

impl<'a> Cut<'a> {
    /// Cuts `range` into at least `count` columns; `None` when it holds so few
    /// samples that they are drawn as they are.
    fn new(channel: &'a Channel, range: &TimeRange, count: usize) -> Option<Self> {
        let samples = channel.range_in(range).len();
        if samples <= 2 * count {
            return None;
        }
        let reader = Reader::new(channel, samples, count)?;
        let (start, end) = (range.start().as_nanos(), range.end().as_nanos());
        let span = i128::from(end) - i128::from(start);
        let width = steady_width(i64::try_from(span / count as i128).unwrap_or(i64::MAX));
        Some(Self {
            reader,
            width,
            columns: start.div_euclid(width)..=end.div_euclid(width),
            samples,
        })
    }
}

/// Returns the time at the lower edge of `column`.
fn edge(column: i64, width: i64) -> i64 {
    column.saturating_mul(width)
}

impl KeptColumns {
    /// Returns what to draw of `channel` over `range` at `pixel_width`
    /// columns or up to a quarter more, as [`crate::lod::visible_points`] does,
    /// on columns that stay where they are when the range moves or grows.
    #[must_use]
    pub fn visible_points(
        &mut self,
        channel: &Channel,
        range: &TimeRange,
        pixel_width: usize,
    ) -> VisibleTrace {
        let count = pixel_width.max(1);
        let Some(cut) = Cut::new(channel, range, count) else {
            self.columns.clear();
            return lod::visible_points(channel, range, pixel_width);
        };
        if !self.are_of(&cut) {
            self.columns.clear();
            (self.width, self.snapped) = (cut.width, cut.reader.snapped);
        }
        let points = self.points(&cut.reader, cut.columns);
        let (start, end) = (range.start().as_nanos(), range.end().as_nanos());
        let breaks = lod::trace_breaks(channel, &points, start, end, count);
        VisibleTrace {
            points,
            decimated: true,
            samples: cut.samples,
            breaks,
        }
    }

    /// Returns how many columns [`visible_points`](Self::visible_points) would
    /// have to read, given the same: those it has not kept, or none when it
    /// draws the samples as they are. It tells, for a fraction of the work, how
    /// much work the call is.
    #[must_use]
    pub fn columns_to_read(
        &self,
        channel: &Channel,
        range: &TimeRange,
        pixel_width: usize,
    ) -> usize {
        let Some(cut) = Cut::new(channel, range, pixel_width.max(1)) else {
            return 0;
        };
        let count = |from: i64, to: i64| {
            let last_and_one = to.saturating_sub(from).saturating_add(1);
            usize::try_from(last_and_one).unwrap_or(0)
        };
        let (from, to) = cut.columns.clone().into_inner();
        let held = if self.are_of(&cut) {
            let after = self
                .first
                .saturating_add_unsigned(self.columns.len() as u64);
            count(from.max(self.first), to.min(after - 1))
        } else {
            0
        };
        count(from, to) - held
    }

    /// Whether the columns kept, if there are any, are as wide as those of
    /// `cut`.
    fn are_of(&self, cut: &Cut<'_>) -> bool {
        (self.width, self.snapped) == (cut.width, cut.reader.snapped)
    }

    /// Returns the points of `columns`, with the sample before them and the
    /// one after, and keeps those that are final.
    fn points(&mut self, reader: &Reader<'_>, columns: RangeInclusive<i64>) -> Vec<TracePoint> {
        let (from, to) = (*columns.start(), *columns.end());
        let begins = reader.times[0].as_nanos();
        let limit = reader.times.len();
        let old = std::mem::take(&mut self.columns);
        let old_first = std::mem::replace(&mut self.first, from);
        let mut points = Vec::with_capacity(old.len() + 4);
        let mut final_so_far = true;
        // The position the next column starts at, once it is known.
        let mut lower = None;
        let first = reader.position(0, limit, edge(from, self.width));
        if first > 0 {
            points.push(reader.sample(first - 1));
        }
        let mut after = first;
        for column in from..=to {
            let kept = usize::try_from(column - old_first)
                .ok()
                .and_then(|index| old.get(index))
                // A column whose front was trimmed is not what it was.
                .filter(|_| edge(column, self.width) >= begins);
            let point = if let Some(point) = kept {
                lower = None;
                *point
            } else {
                let start = lower
                    .unwrap_or_else(|| reader.position(first, limit, edge(column, self.width)));
                let upper = reader.position(start, limit, edge(column + 1, self.width));
                lower = Some(upper);
                after = upper;
                final_so_far &= upper < limit;
                reader.point(start, upper)
            };
            if final_so_far {
                self.columns.push(point);
            }
            points.extend(point);
        }
        if lower.is_none() {
            after = reader.position(first, limit, edge(to + 1, self.width));
        }
        if after < limit {
            points.push(reader.sample(after));
        }
        points
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{ChannelData, ChannelId, Timestamp};
    use proptest::prelude::*;

    /// The time `nanos`.
    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    /// A channel of `values` at `times`.
    fn channel(times: &[i64], values: &[f64]) -> Channel {
        let samples = times.iter().map(|time| at(*time));
        Channel::float(
            ChannelId::parse("a/b").unwrap(),
            samples.zip(values.iter().copied()),
        )
    }

    /// `count` samples from `from`, `step` apart, of a bent line.
    fn stretch(from: i64, step: i64, count: usize) -> (Vec<i64>, Vec<f64>) {
        (0..i64::try_from(count).unwrap())
            .map(|index| (from + index * step, ((index * 7_919) % 1_013) as f64))
            .unzip()
    }

    #[test]
    fn the_columns_hold_every_sample_in_the_range() {
        let (times, values) = stretch(5, 10, 40_000);
        let channel = channel(&times, &values);
        let range = at(100_003)..=at(300_007);
        for width in [50, 300, 999] {
            let trace = KeptColumns::default().visible_points(&channel, &range, width);
            assert!(trace.decimated && trace.points.len() <= width * 5 / 4 + 4);
            for pair in trace.points.windows(2) {
                let inside: Vec<f64> = channel
                    .samples_in(&(pair[0].time..=at(pair[1].time.as_nanos() - 1)))
                    .filter_map(|(_, value)| value.as_f64())
                    .collect();
                let low = inside.iter().copied().fold(f64::INFINITY, f64::min);
                let high = inside.iter().copied().fold(f64::NEG_INFINITY, f64::max);
                assert_eq!((pair[0].min, pair[0].max), (low, high));
                assert_eq!(pair[0].first.to_bits(), inside[0].to_bits());
                assert_eq!(pair[0].last.to_bits(), inside[inside.len() - 1].to_bits());
            }
            assert!(trace.points[0].time <= *range.start());
            assert!(trace.points[trace.points.len() - 1].time >= *range.end());
        }
    }

    #[test]
    fn what_is_to_be_read_is_known_before_it_is() {
        let (times, values) = stretch(0, 1, 100_000);
        let channel = channel(&times, &values);
        let mut kept = KeptColumns::default();
        let range = at(10_000)..=at(50_000);
        let all = kept.columns_to_read(&channel, &range, 500);
        assert!((500..=640).contains(&all), "{all} columns of 500 asked for");
        let _ = kept.visible_points(&channel, &range, 500);
        assert_eq!(kept.columns_to_read(&channel, &range, 500), 0);
        let on = at(14_000)..=at(54_000);
        let new = kept.columns_to_read(&channel, &on, 500);
        assert!(
            (all / 10 - 1..=all / 10 + 1).contains(&new),
            "{new} are new"
        );
        let elsewhere = at(55_000)..=at(95_000);
        assert_eq!(kept.columns_to_read(&channel, &elsewhere, 500), all);
        let narrower = kept.columns_to_read(&channel, &range, 1_000);
        assert!(narrower >= 1_000, "{narrower} of another width");
        let few = at(10_000)..=at(10_900);
        assert_eq!(kept.columns_to_read(&channel, &few, 500), 0, "as they are");
    }

    #[test]
    fn a_range_that_moves_keeps_the_columns_it_still_shows() {
        let (times, values) = stretch(0, 10, 40_000);
        let channel = channel(&times, &values);
        let mut kept = KeptColumns::default();
        let before = kept.visible_points(&channel, &(at(100_000)..=at(300_000)), 400);
        let after = kept.visible_points(&channel, &(at(100_730)..=at(300_730)), 400);
        let same = after
            .points
            .iter()
            .filter(|point| before.points.contains(point))
            .count();
        assert!(same >= 398, "{same} of {}", after.points.len());
        assert_eq!(steady_width(700), 640);
        assert_eq!(steady_width(1), 1);
        assert_eq!(steady_width(i64::MAX), 7 << 60);
    }

    #[test]
    fn what_was_drawn_stays_where_it_is_while_the_range_grows() {
        // All of a recording that goes on, today: 50 samples a second, shown
        // from its start to its newest sample.
        let begin = 1_798_000_000_000_000_000;
        let (times, values) = stretch(begin, 20_000_000, 40_000);
        let channel = channel(&times, &values);
        let mut kept = KeptColumns::default();
        let mut before: Option<VisibleTrace> = None;
        let mut changes = 0;
        for newest in &times[30_000..31_000] {
            let range = at(begin)..=at(*newest);
            let trace = kept.visible_points(&channel, &range, 900);
            if let Some(before) = before.replace(trace.clone()) {
                // All but the sample after them, and the column still growing.
                let old = &before.points[..before.points.len() - 2];
                changes += usize::from(!trace.points.starts_with(old));
            }
        }
        assert!(changes <= 1, "what was drawn moved in {changes} pictures");
    }

    proptest! {
        #![proptest_config(ProptestConfig::with_cases(96))]

        /// Whatever is appended, trimmed and shown, the kept columns give what
        /// new ones do.
        #[test]
        fn kept_columns_equal_new_ones(
            step in 1_i64..40,
            width in 1_usize..300,
            span in 1_000_i64..400_000,
            moves in proptest::collection::vec(
                (0_usize..9_000, 0_i64..3_000, 0_i64..30_000, prop::bool::weighted(0.2)),
                1..12,
            ),
        ) {
            let (times, values) = stretch(-50_000, step, 20_000);
            let mut channel = channel(&times, &values);
            let _ = channel.gaps();
            let mut kept = KeptColumns::default();
            for (count, gap, behind, trim) in moves {
                let last = channel.times().last().unwrap().as_nanos();
                let (times, values) = stretch(last + gap, step, count);
                let times: Vec<_> = times.into_iter().map(at).collect();
                channel.append(&times, ChannelData::Float(values)).unwrap();
                if trim {
                    channel.trim_to(channel.len() / 2);
                }
                let end = channel.times().last().unwrap().as_nanos() - behind;
                let range = at(end - span)..=at(end);
                let got = kept.visible_points(&channel, &range, width);
                let new = KeptColumns::default().visible_points(&channel, &range, width);
                prop_assert_eq!(got, new);
            }
        }
    }
}
