//! # Plot Rows: Pieces
//!
//! What there is to draw of an on/off or state channel over a range of time:
//! its runs, the stretches too busy for runs, and those with no samples.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/rows/pieces.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Item`], [`items`] | enum, fn | runs, and busy stretches where runs are narrower than a pixel ([`octant_origin::lod::visible_runs`]) |
//! | [`missing_spans`] | fn | the visible stretches with no samples |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::lod`]; [`Channel`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::lod::{self, RunPiece};
use octant_origin::{Channel, StateRun, TimeRange, Timestamp};

/// What a row draws.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Item {
    /// A stretch of one state.
    Run(StateRun),
    /// Pixel columns too crowded for runs, merged: where it starts and ends
    /// and how many different states it holds.
    Busy {
        /// Where it starts.
        from: Timestamp,
        /// Where it ends.
        to: Timestamp,
        /// How many different states are in it.
        states: usize,
    },
}

/// Returns what to draw of `channel` over `visible` at `pixels` columns: the
/// runs of [`lod::visible_runs`], with adjacent dense pieces merged into one
/// busy stretch whatever their states.
pub(super) fn items(channel: &Channel, visible: &TimeRange, pixels: usize) -> Vec<Item> {
    let mut items: Vec<Item> = Vec::new();
    let mut codes: Vec<u32> = Vec::new();
    for piece in lod::visible_runs(channel, visible, pixels).pieces {
        match piece {
            RunPiece::Run(run) => items.push(Item::Run(run)),
            RunPiece::Dense {
                from,
                to,
                codes: held,
            } => match items.last_mut() {
                Some(Item::Busy {
                    to: ends, states, ..
                }) if *ends >= from => {
                    *ends = to.max(*ends);
                    codes.extend(held);
                    codes.sort_unstable();
                    codes.dedup();
                    *states = codes.len();
                }
                _ => {
                    codes = held;
                    items.push(Item::Busy {
                        from,
                        to,
                        states: codes.len(),
                    });
                }
            },
        }
    }
    items
}

/// Returns the stretches of `visible` where a channel sampled from `first` to
/// `last`, with the interior `gaps` (sorted), has no data. Gaps that start
/// less than `pixel` nanoseconds after the one before are joined as they are
/// collected, so the spans are bounded by the pixels.
pub(super) fn missing_spans(
    first: Timestamp,
    last: Timestamp,
    gaps: &[(Timestamp, Timestamp)],
    visible: &TimeRange,
    pixel: i64,
) -> Vec<(Timestamp, Timestamp)> {
    let (start, end) = (*visible.start(), *visible.end());
    let mut spans = Vec::new();
    if start < first {
        spans.push((start, first.min(end)));
    }
    let from = gaps.partition_point(|(_, to)| *to <= start);
    let edge = spans.len();
    for (gap_from, gap_to) in gaps[from..].iter().take_while(|(from, _)| *from < end) {
        let (gap_from, gap_to) = ((*gap_from).max(start), (*gap_to).min(end));
        let joins = spans.len() > edge
            && spans.last().is_some_and(|(_, last_to)| {
                gap_from.as_nanos().saturating_sub(last_to.as_nanos()) < pixel
            });
        if let (true, Some((_, last_to))) = (joins, spans.last_mut()) {
            *last_to = (*last_to).max(gap_to);
        } else {
            spans.push((gap_from, gap_to));
        }
    }
    if last < end {
        spans.push((last.max(start), end));
    }
    spans
}

#[cfg(test)]
mod tests {
    use super::super::label_of;
    use super::*;
    use octant_origin::ChannelId;

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_nanos(seconds * 1_000_000_000)
    }

    /// A health channel sampled every 10 ms for 30 s: WARN from 8.0 to 8.4 s
    /// and from 14.2 to 15.1 s, NOMINAL otherwise; the shape of the report.
    fn health() -> Channel {
        let ms = |ms: i64| Timestamp::from_nanos(ms * 1_000_000);
        let warn = |t: i64| (8_000..8_400).contains(&t) || (14_200..15_100).contains(&t);
        Channel::state(
            ChannelId::parse("a/health").unwrap(),
            vec!["NOMINAL".to_owned(), "WARN".to_owned()],
            (0..3_000).map(|k| (ms(k * 10), u32::from(warn(k * 10)))),
        )
        .unwrap()
    }

    #[test]
    fn a_moment_reads_the_same_state_at_every_zoom() {
        let channel = health();
        let ms = |ms: i64| Timestamp::from_nanos(ms * 1_000_000);
        let state_at = |runs: &[Item], t: Timestamp| {
            runs.iter().rev().find_map(|item| match item {
                Item::Run(run) if run.from <= t => Some(label_of(&channel, run.code).to_owned()),
                _ => None,
            })
        };
        // Many windows, as zooming and panning give, all around the moments
        // that matter.
        let windows: Vec<TimeRange> = (0..40)
            .map(|k| {
                let span = 200 + k * 731;
                let start = (k * 397) % 12_000;
                ms(start)..=ms(start + span)
            })
            .chain([ms(0)..=ms(30_000), ms(7_900)..=ms(8_500)])
            .collect();
        for window in &windows {
            let runs = items(&channel, window, 4_000);
            for t in (window.start().as_nanos()..=window.end().as_nanos())
                .step_by(37_000_000)
                .map(Timestamp::from_nanos)
            {
                let expected = match channel.value_at_or_before(t) {
                    Some((_, octant_origin::Value::State { label, .. })) => Some(label.to_owned()),
                    _ => None,
                };
                assert_eq!(state_at(&runs, t), expected, "{t:?} in {window:?}");
            }
        }
    }

    #[allow(clippy::cast_sign_loss)]
    #[test]
    fn adjacent_dense_pieces_merge_into_one_busy_stretch_whatever_their_states() {
        // Every millisecond a change among three states, over a 4-pixel row.
        let channel = Channel::state(
            ChannelId::parse("a/s").unwrap(),
            ["A", "B", "C"].map(String::from).to_vec(),
            (0..4_000_i64).map(|n| (Timestamp::from_nanos(n * 1_000_000), (n % 3) as u32)),
        )
        .unwrap();
        let range = Timestamp::from_nanos(0)..=Timestamp::from_nanos(3_999_000_000);
        let drawn = items(&channel, &range, 4);
        assert_eq!(drawn.len(), 1, "{drawn:?}");
        assert!(matches!(drawn[0], Item::Busy { states: 3, .. }));
    }

    #[test]
    fn missing_spans_are_the_edges_and_the_gaps_inside_the_visible_range() {
        let visible = at(0)..=at(30);
        let spans = missing_spans(at(2), at(25), &[(at(10), at(14))], &visible, 0);
        assert_eq!(
            spans,
            vec![(at(0), at(2)), (at(10), at(14)), (at(25), at(30))]
        );
        // Zoomed into the data: nothing missing.
        assert!(missing_spans(at(2), at(25), &[(at(10), at(14))], &(at(3)..=at(9)), 0).is_empty());
        // A gap partly in view is clipped to it.
        assert_eq!(
            missing_spans(at(0), at(30), &[(at(10), at(14))], &(at(12)..=at(30)), 0),
            vec![(at(12), at(14))]
        );
    }

    #[test]
    fn gaps_closer_than_a_pixel_are_one_missing_span() {
        let ns = Timestamp::from_nanos;
        let gaps: Vec<(Timestamp, Timestamp)> = (0..1_000)
            .map(|n| (ns(n * 100 + 10), ns(n * 100 + 60)))
            .collect();
        let visible = ns(0)..=ns(100_000);
        let spans = missing_spans(ns(0), ns(100_000), &gaps, &visible, 0);
        assert_eq!(spans.len(), 1_000, "no joining at no width");
        let joined = missing_spans(ns(0), ns(100_000), &gaps, &visible, 100);
        assert_eq!(joined, [(ns(10), ns(99_960))]);
        // The edges are kept apart from the gaps.
        let edges = missing_spans(ns(5), ns(99_999), &gaps, &visible, 100);
        assert_eq!(edges.first(), Some(&(ns(0), ns(5))));
        assert_eq!(edges.last(), Some(&(ns(99_999), ns(100_000))));
        assert_eq!(edges.len(), 3);
    }
}
