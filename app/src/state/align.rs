//! # Alignment
//!
//! The one place a source's time offset is added or taken away. A source sits
//! at its own recorded times; the user may move it by an offset to line it up
//! with another (a run started a quarter of a second later). Every query and
//! drawing of a channel goes through these functions, so that what the plot
//! shows, what the hover reads and what an export holds agree on where a
//! sample is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/align.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`to_view`] | fn | a source's own time as the views show it: plus the offset, saturating |
//! | [`to_own`] | fn | a view's time as the source holds it: minus the offset, saturating |
//! | [`own_range`] | fn | a view's time range as the source's own times |
//! | [`fits`] | fn | whether a span moved by an offset stays inside the times a [`Timestamp`] holds |
//! | [`visible_points`] | fn | [`lod::visible_points`] over a view's range, the answer in the view's times (a state row draws in the source's own times over [`crate::ui::views::plot::scale::TimeScale::aligned`] instead) |
//! | [`in_view_times`] | fn | the points of a source's own times in the views' times |
//! | [`own_gaps_in`] | fn | the same gaps in the source's own times, borrowed: what tells two channels with the same gaps without copying them |
//! | [`gaps_in`] | fn | a channel's gaps that reach into a range, both in the view's times |
//! | [`shifted_range`] | fn | a time range of the source in the view's times |
//! | [`label`] | fn | an offset as the Sources panel writes it (`+250 ms`) |
//! | [`parse`] | fn | an offset as the user types it (`250 ms`, `-1.5 s`, `0`), exact to the nanosecond |
//! | `counting::counted` | fn, tests only | the calls of [`visible_points`] on this thread since the last call, with their points and time, for the frame probe of `app/src/tests/timing.rs` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `octant_origin` (`lod`, [`Channel`], [`Timestamp`], [`TimeRange`]) |
//! | Used by | [`super::AppState`] (`SetOffset`, extents, events), the plots (`ui::views::plot`), the readouts, the export, the traces of a view ([`crate::ui::traces`]) |
//!
//! ## Design
//!
//! An offset is `i64` nanoseconds added to a source's own times to get the
//! times of the views. Zero is no offset and the reference: a live source is
//! never moved. Sums saturate at the ends of [`Timestamp`], so a time near
//! the ends is clamped rather than wrapped; [`fits`] is how the state refuses
//! an offset that would clamp the data itself.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::lod::{self, VisibleTrace};
use octant_origin::{Channel, TimeRange, Timestamp};

/// Returns the own time `own` of a source as the views show it.
pub(crate) fn to_view(own: Timestamp, offset_ns: i64) -> Timestamp {
    Timestamp::saturating_from_nanos(i128::from(own.as_nanos()) + i128::from(offset_ns))
}

/// Returns the time `view` of the views as the source holds it.
pub(crate) fn to_own(view: Timestamp, offset_ns: i64) -> Timestamp {
    Timestamp::saturating_from_nanos(i128::from(view.as_nanos()) - i128::from(offset_ns))
}

/// Returns `range` of the views as a range of the source's own times.
pub(crate) fn own_range(range: &TimeRange, offset_ns: i64) -> TimeRange {
    to_own(*range.start(), offset_ns)..=to_own(*range.end(), offset_ns)
}

/// Returns `range` of the source's own times as a range of the views'.
pub(crate) fn shifted_range(range: &TimeRange, offset_ns: i64) -> TimeRange {
    to_view(*range.start(), offset_ns)..=to_view(*range.end(), offset_ns)
}

/// Returns whether moving `span` by `offset_ns` keeps both ends inside the
/// times a [`Timestamp`] holds.
pub(crate) fn fits(span: &TimeRange, offset_ns: i64) -> bool {
    span.start().as_nanos().checked_add(offset_ns).is_some()
        && span.end().as_nanos().checked_add(offset_ns).is_some()
}

/// Returns `trace`, in a source's own times, in the views' times.
pub(crate) fn in_view_times(mut trace: VisibleTrace, offset_ns: i64) -> VisibleTrace {
    if offset_ns != 0 {
        for point in &mut trace.points {
            point.time = to_view(point.time, offset_ns);
        }
    }
    trace
}

/// Returns [`lod::visible_points`] of `channel` over `visible` (the views'
/// range), in the views' times.
pub(crate) fn visible_points(
    channel: &Channel,
    offset_ns: i64,
    visible: &TimeRange,
    pixels: usize,
) -> VisibleTrace {
    #[cfg(test)]
    let begun = std::time::Instant::now();
    let trace = lod::visible_points(channel, &own_range(visible, offset_ns), pixels);
    let trace = in_view_times(trace, offset_ns);
    #[cfg(test)]
    counting::add(trace.points.len(), begun.elapsed());
    trace
}

/// What the calls of [`visible_points`] on this thread cost, for the frame
/// probe: how many, how many points they returned and how long they took.
#[cfg(test)]
pub(crate) mod counting {
    use std::cell::Cell;
    use std::time::Duration;

    /// The calls counted since the last [`counted`].
    #[derive(Clone, Copy, Debug, Default)]
    pub(crate) struct Counted {
        /// How many calls.
        pub(crate) calls: u64,
        /// The trace points they returned, in all.
        pub(crate) points: u64,
        /// The time they took, in all.
        pub(crate) time: Duration,
    }

    thread_local! {
        /// The running count of this thread.
        static COUNT: Cell<Counted> = const { Cell::new(Counted { calls: 0, points: 0, time: Duration::ZERO }) };
    }

    /// Adds one call that returned `points` and took `time`.
    pub(crate) fn add(points: usize, time: Duration) {
        COUNT.with(|count| {
            let mut now = count.get();
            now.calls += 1;
            now.points += points as u64;
            now.time += time;
            count.set(now);
        });
    }

    /// Puts back `counted`, taken with [`counted`](fn).
    pub(crate) fn restore(counted: Counted) {
        COUNT.with(|count| count.set(counted));
    }

    /// Returns what was counted on this thread since the last call, and starts
    /// again from zero.
    pub(crate) fn counted() -> Counted {
        COUNT.with(Cell::take)
    }
}

/// Returns the gaps of `channel` that reach into `visible` (the views' range),
/// in the source's own times: found by bisection, so a long recording's other
/// gaps cost nothing.
pub(crate) fn own_gaps_in<'a>(
    channel: &'a Channel,
    offset_ns: i64,
    visible: &TimeRange,
) -> &'a [(Timestamp, Timestamp)] {
    let gaps = channel.gaps();
    let from = gaps.partition_point(|(_, to)| to_view(*to, offset_ns) <= *visible.start());
    let inside = &gaps[from..];
    let count = inside.partition_point(|(from, _)| to_view(*from, offset_ns) < *visible.end());
    &inside[..count]
}

/// Returns [`own_gaps_in`] in the views' times.
pub(crate) fn gaps_in(
    channel: &Channel,
    offset_ns: i64,
    visible: &TimeRange,
) -> Vec<(Timestamp, Timestamp)> {
    own_gaps_in(channel, offset_ns, visible)
        .iter()
        .map(|&(from, to)| (to_view(from, offset_ns), to_view(to, offset_ns)))
        .collect()
}

/// Returns `offset_ns` as the Sources panel writes it: a sign and the
/// shortest exact unit, such as `+250 ms`, `-1.5 s` or `+3 µs`; empty for 0.
pub(crate) fn label(offset_ns: i64) -> String {
    if offset_ns == 0 {
        return String::new();
    }
    let sign = if offset_ns < 0 { '-' } else { '+' };
    let nanos = offset_ns.unsigned_abs();
    let (unit, scale) = if nanos >= 1_000_000_000 {
        ("s", 1_000_000_000_u64)
    } else if nanos >= 1_000_000 {
        ("ms", 1_000_000)
    } else if nanos >= 1_000 {
        ("\u{b5}s", 1_000)
    } else {
        ("ns", 1)
    };
    let whole = nanos / scale;
    let fraction = nanos % scale;
    if fraction == 0 {
        format!("{sign}{whole} {unit}")
    } else {
        let digits = scale.to_string().len() - 1;
        let fraction = format!("{fraction:0digits$}");
        format!("{sign}{whole}.{} {unit}", fraction.trim_end_matches('0'))
    }
}

/// Returns the offset the text `text` says, in nanoseconds: a number with an
/// optional sign and decimals and a unit (`s`, `ms`, `us` or `µs`, `ns`; a
/// number alone is in seconds), such as `250 ms`, `-1.5 s` or `0`. The sum is
/// done in integers, so a figure is exact to the nanosecond. `None` for
/// anything else, for a fraction finer than a nanosecond and for a value past
/// `i64`.
pub(crate) fn parse(text: &str) -> Option<i64> {
    let text = text.trim();
    let (negative, rest) = match text.as_bytes().first()? {
        b'-' => (true, &text[1..]),
        b'+' => (false, &text[1..]),
        _ => (false, text),
    };
    let rest = rest.trim_start();
    let split = rest
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(rest.len());
    let (number, unit) = rest.split_at(split);
    let scale: i128 = match unit.trim().to_lowercase().as_str() {
        "" | "s" => 1_000_000_000,
        "ms" => 1_000_000,
        "us" | "\u{b5}s" | "\u{3bc}s" => 1_000,
        "ns" => 1,
        _ => return None,
    };
    let (whole, fraction) = number.split_once('.').unwrap_or((number, ""));
    if whole.is_empty() && fraction.is_empty() {
        return None;
    }
    if !whole
        .chars()
        .chain(fraction.chars())
        .all(|c| c.is_ascii_digit())
    {
        return None;
    }
    let whole: i128 = if whole.is_empty() {
        0
    } else {
        whole.parse().ok()?
    };
    let mut nanos = whole.checked_mul(scale)?;
    let mut place = scale;
    for digit in fraction.chars() {
        place /= 10;
        let value = i128::from(digit.to_digit(10)?);
        if place == 0 {
            if value != 0 {
                return None;
            }
            continue;
        }
        nanos = nanos.checked_add(value * place)?;
    }
    i64::try_from(if negative { -nanos } else { nanos }).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    #[test]
    fn a_time_goes_to_the_views_and_back() {
        assert_eq!(to_view(at(1_000), 250), at(1_250));
        assert_eq!(to_own(at(1_250), 250), at(1_000));
        assert_eq!(to_own(at(0), -7), at(7));
    }

    #[test]
    fn sums_saturate_at_the_ends() {
        assert_eq!(to_view(Timestamp::MAX, 5), Timestamp::MAX);
        assert_eq!(to_own(Timestamp::MIN, 5), Timestamp::MIN);
    }

    #[test]
    fn a_span_fits_unless_an_end_would_pass_the_limits() {
        let span = at(0)..=at(i64::MAX - 10);
        assert!(fits(&span, 10));
        assert!(!fits(&span, 11));
        assert!(fits(&span, -5));
    }

    #[test]
    fn an_offset_is_read_in_the_units_the_app_writes() {
        assert_eq!(parse("250 ms"), Some(250_000_000));
        assert_eq!(parse("-1.5 s"), Some(-1_500_000_000));
        assert_eq!(parse("+3\u{b5}s"), Some(3_000));
        assert_eq!(parse("0"), Some(0));
        assert_eq!(parse("2"), Some(2_000_000_000));
        assert_eq!(parse(".5 s"), Some(500_000_000));
        assert_eq!(parse("-42 ns"), Some(-42));
        assert_eq!(parse("1.000000001 s"), Some(1_000_000_001));
        assert_eq!(parse("0.0000000005 s"), None, "finer than a nanosecond");
        assert_eq!(parse("1.5 ns"), None);
        assert_eq!(parse("9300000000 s"), None, "past what i64 holds");
        for bad in ["", "ms", "abc", "1 x", "1..2 s", "--1", "1,5 s", "- "] {
            assert_eq!(parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn what_the_app_writes_it_reads_back() {
        for nanos in [250_000_000, -1_500_000_000, 3_000, -42, 1_000_000_001] {
            assert_eq!(parse(&label(nanos)), Some(nanos), "{nanos}");
        }
    }

    #[test]
    fn only_gaps_that_reach_into_the_range_are_returned_in_the_views_times() {
        let second = 1_000_000_000_i64;
        // A sample every 0.1 s, with a second missing after 2, 5 and 8 s.
        let tenths = (0..100_i64).filter(|at| ![2, 5, 8].contains(&(at / 10)));
        let times: Vec<Timestamp> = tenths
            .map(|at| Timestamp::from_nanos(at * second / 10))
            .collect();
        let values = vec![1.0; times.len()];
        let channel = Channel::new(
            octant_origin::ChannelId::parse("a/x").unwrap(),
            times,
            octant_origin::ChannelData::Float(values),
        )
        .unwrap();
        let all = channel.gaps().to_vec();
        assert_eq!(all.len(), 3);
        let at = |tenths: i64| Timestamp::from_nanos(tenths * second / 10);
        assert_eq!(gaps_in(&channel, 0, &(at(40)..=at(70))), all[1..2]);
        assert_eq!(gaps_in(&channel, 0, &(at(55)..=at(56))), all[1..2]);
        assert!(gaps_in(&channel, 0, &(at(30)..=at(45))).is_empty());
        // Shifted by 3 s, the first gap is where the second was.
        let shifted = gaps_in(&channel, 3 * second, &(at(40)..=at(70)));
        assert_eq!(shifted.len(), 1);
        assert_eq!(shifted[0].0.as_nanos(), all[0].0.as_nanos() + 3 * second);
    }

    #[test]
    fn an_offset_is_written_in_its_shortest_exact_unit() {
        assert_eq!(label(0), "");
        assert_eq!(label(250_000_000), "+250 ms");
        assert_eq!(label(-1_500_000_000), "-1.5 s");
        assert_eq!(label(3_000), "+3 \u{b5}s");
        assert_eq!(label(-42), "-42 ns");
        assert_eq!(label(1_000_000_001), "+1.000000001 s");
    }
}
