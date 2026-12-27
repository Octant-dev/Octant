//! # Difference
//!
//! What the state keeps of a difference between two channels: its definition
//! (the two channels and where the result is shown), whether it is being
//! computed, and the job that a worker runs to compute it. The result is a
//! channel of the derived source ([`DERIVED`]); [`octant_origin::compute::difference`]
//! does the arithmetic and [`DifferenceJob::run`] puts its answer in the
//! views' times.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/difference.rs` | State | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`DERIVED`] | const | the name of the derived source, `derived` |
//! | [`Difference`], [`Status`] | struct, enum | one difference: `a`, `b` and the channel `id` that shows it, and whether it is computing, ready or failed |
//! | [`DifferenceJob`] | struct | the two channels (copied) and offsets a worker needs; [`DifferenceJob::run`] computes it |
//! | [`DifferenceResult`] | struct | the channel a job made, or why it could not, for the generation it was started for |
//! | [`segment`] | fn | the part of a channel's id after its source's name |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`octant_origin::compute::difference`], [`super::align`] |
//! | Used by | [`super::AppState`] (keeps the definitions and queues the jobs), [`crate::files`] (runs the jobs) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::align;
use octant_origin::{Channel, ChannelId};

/// The name of the derived source, which holds every difference.
pub(crate) const DERIVED: &str = "derived";

/// Where a difference is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Status {
    /// A worker is computing it; the channel holds what it held before, or
    /// nothing.
    Computing,
    /// The channel holds its values.
    Ready,
    /// It could not be computed, and why.
    Failed(String),
}

/// One difference: `a − b`, shown as the channel `id` of the derived source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Difference {
    /// The channel the difference is taken from.
    pub(crate) a: ChannelId,
    /// The channel that is taken away, read at the times of `a`.
    pub(crate) b: ChannelId,
    /// The channel of the derived source that shows it.
    pub(crate) id: ChannelId,
    /// Whether it is computing, ready or failed.
    pub(crate) status: Status,
    /// The number of the newest job started for it; a result of an older one
    /// is out of date and dropped.
    pub(crate) generation: u64,
}

/// Returns the part of `id` after the name of its source: `level` of
/// `a/level`.
pub(crate) fn segment(id: &ChannelId) -> &str {
    id.as_str()
        .strip_prefix(id.source())
        .and_then(|rest| rest.strip_prefix('/'))
        .unwrap_or_else(|| id.as_str())
}

/// What a worker needs to compute one difference: snapshots of the two channels
/// (the state goes on changing meanwhile) and where each source is shown.
#[derive(Clone, Debug)]
pub(crate) struct DifferenceJob {
    /// The channel of the derived source the result is for.
    pub(crate) target: ChannelId,
    /// The generation it was started for.
    pub(crate) generation: u64,
    /// The channel taken from.
    pub(crate) a: Channel,
    /// The channel taken away.
    pub(crate) b: Channel,
    /// How far `a`'s source is shown from its own times.
    pub(crate) a_offset_ns: i64,
    /// How far `b`'s source is shown from its own times.
    pub(crate) b_offset_ns: i64,
}

/// What a finished job reports.
#[derive(Debug)]
pub(crate) struct DifferenceResult {
    /// The channel of the derived source it is for.
    pub(crate) target: ChannelId,
    /// The generation the job was started for.
    pub(crate) generation: u64,
    /// The difference at the times of `a` as the views show them, or why not.
    pub(crate) channel: Result<Channel, String>,
}

impl DifferenceJob {
    /// Computes the difference with `compute` (which is
    /// [`octant_origin::compute::difference`], or a stand-in in a test): `b`
    /// read where `a` is shown, so after the two offsets are taken into
    /// account, and the result at the times of `a` as the views show them.
    pub(crate) fn run(
        self,
        compute: impl Fn(&Channel, &Channel, i64) -> Channel,
    ) -> DifferenceResult {
        let relative = self.b_offset_ns.saturating_sub(self.a_offset_ns);
        let raw = compute(&self.a, &self.b, relative).with_id(self.target.clone());
        let channel = if self.a_offset_ns == 0 {
            Ok(raw)
        } else {
            let times = raw
                .times()
                .iter()
                .map(|&time| align::to_view(time, self.a_offset_ns))
                .collect();
            let unit = raw.unit().map(str::to_owned);
            let label = raw.label().to_owned();
            Channel::new(self.target.clone(), times, raw.data().to_data())
                .map(|moved| {
                    let moved = moved.with_label(label);
                    match unit {
                        Some(unit) => moved.with_unit(unit),
                        None => moved,
                    }
                })
                .map_err(|error| error.to_string())
        };
        DifferenceResult {
            target: self.target,
            generation: self.generation,
            channel,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::{compute, Timestamp};

    fn at(ms: i64) -> Timestamp {
        Timestamp::from_nanos(ms * 1_000_000)
    }

    fn id(text: &str) -> ChannelId {
        ChannelId::parse(text).unwrap()
    }

    fn job(a_offset_ns: i64, b_offset_ns: i64) -> DifferenceJob {
        let samples = || (0..5_i32).map(|n| (at(i64::from(n) * 10), f64::from(n)));
        DifferenceJob {
            target: id("derived/x_diff"),
            generation: 3,
            a: Channel::float(id("a/x"), samples()).with_unit("bar"),
            b: Channel::float(id("b/x"), samples()),
            a_offset_ns,
            b_offset_ns,
        }
    }

    #[test]
    fn the_segment_is_what_follows_the_source() {
        assert_eq!(segment(&id("a/level")), "level");
        assert_eq!(segment(&id("a/engine/level")), "engine/level");
    }

    #[test]
    fn a_job_names_its_target_and_keeps_the_unit() {
        let done = job(0, 0).run(compute::difference);
        let channel = done.channel.unwrap();
        assert_eq!(done.generation, 3);
        assert_eq!(done.target, id("derived/x_diff"));
        assert_eq!(channel.id(), &id("derived/x_diff"));
        assert_eq!(channel.label(), "x_diff");
        assert_eq!(channel.unit(), Some("bar"));
        assert_eq!(channel.len(), 5);
    }

    #[test]
    fn the_result_is_at_the_times_of_a_as_the_views_show_them() {
        // A shown 7 ms late, B at 0: B is read 7 ms before A's own times.
        let done = job(7_000_000, 0).run(compute::difference);
        let channel = done.channel.unwrap();
        assert_eq!(channel.times()[0], at(7));
        assert_eq!(channel.times()[4], at(47));
        assert_eq!(channel.unit(), Some("bar"));
        // Both shown by the same offset: the samples line up, exactly 0.
        let same = job(7_000_000, 7_000_000).run(compute::difference);
        let channel = same.channel.unwrap();
        let octant_origin::DataView::Float(values) = channel.data() else {
            panic!("floats");
        };
        assert!(values
            .iter()
            .all(|value| value.to_bits() == 0.0_f64.to_bits()));
    }
}
