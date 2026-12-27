//! # Grouping
//!
//! Decides where the channels of a file that was just opened go: one plot
//! per unit, so a plot has one value axis by default, and one plot (in
//! lanes) for the on/off and state channels. A pure function of the new
//! channels and the plots already open; [`AppState`](super::AppState)
//! applies its answer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/grouping.rs` | State | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Group`] | enum | what shares a plot: the channels of one unit (or of none), or the on/off and state channels |
//! | [`Group::of`] | fn | a channel's group; `None` for text, which no plot shows |
//! | [`Plan`] | struct | where the new channels go: into plots already open, and into new plots |
//! | [`plan`] | fn | the plan for new channels, given the open plots in layout order |
//! | [`LaneKind`], [`lanes`] | enum, fn | what shares a lane in a plot drawn in lanes, and the lanes of a plot: numbers by unit, then on/off, then state |
//! | [`lanes_by_channel`] | fn | the lanes of a plot drawn by channel: one for each, shared by the same channel of several sources |
//!
//! ## The rule
//!
//! 1. Number channels (float and integer) are grouped by unit, in column
//!    order; channels with no unit form one group.
//! 2. On/off and state channels form one group, last, which is drawn in
//!    lanes so each keeps its own axis.
//! 3. A plot already open for the same group takes the channel (the first
//!    one in layout order) while it holds fewer than [`MAX_OPENED_CHANNELS`]
//!    (32); a group nothing holds, or whose plots are full, gets a new plot,
//!    and a group of more than 32 opens as several plots of 32 in column
//!    order.
//! 4. A plot's group is its first channel's. An empty plot holds none.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`ValueType`], [`ChannelId`] from `octant_origin`; [`ViewId`] |
//! | Used by | [`AppState`](super::AppState) (when a recording finishes opening) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::ViewId;
use octant_origin::{Channel, ChannelId, ValueType};
use std::collections::HashMap;

/// What shares a plot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Group {
    /// Number channels of one unit, or of none.
    Unit(Option<String>),
    /// On/off and state channels.
    Discrete,
}

impl Group {
    /// Returns `channel`'s group, or `None` for text, which has no plot.
    pub(crate) fn of(channel: &Channel) -> Option<Self> {
        match channel.value_type() {
            ValueType::Float | ValueType::Integer => {
                Some(Self::Unit(channel.unit().map(str::to_owned)))
            }
            ValueType::Boolean | ValueType::State => Some(Self::Discrete),
            ValueType::Text => None,
        }
    }
}

/// Where new channels go.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct Plan {
    /// Channels that join a plot already open, in channel order.
    pub(crate) joins: Vec<(ViewId, ChannelId)>,
    /// Plots to open, each with its channels: number groups in the order
    /// their first channel appears, then the on/off and state group.
    pub(crate) opens: Vec<(Group, Vec<ChannelId>)>,
}

/// Most channels the opening rule puts in a plot it makes or joins: a group
/// with more opens as several plots of the group, in column order, and a plot
/// of the group that already holds this many takes no more. Channels added by
/// hand are never limited.
pub(crate) const MAX_OPENED_CHANNELS: usize = 32;

/// A plot already open, as the rule sees it.
pub(crate) type OpenPlot = (ViewId, Option<Group>, usize);

/// Returns where `new` channels go, given the plots already open as
/// `(view, group, channels held)` in layout order (`None`: an empty plot). A
/// channel joins the first open plot of its group with room (fewer than
/// [`MAX_OPENED_CHANNELS`]), else the last plot the plan opens for the group
/// if it has room, else a new one.
pub(crate) fn plan(new: &[&Channel], open: &[OpenPlot]) -> Plan {
    let mut plan = Plan::default();
    // What each open plot holds once the joins so far are counted.
    let mut held: Vec<usize> = open.iter().map(|(_, _, count)| *count).collect();
    for channel in new {
        let Some(group) = Group::of(channel) else {
            continue;
        };
        let id = channel.id().clone();
        let room = open.iter().zip(&held).position(|((_, of, _), count)| {
            of.as_ref() == Some(&group) && *count < MAX_OPENED_CHANNELS
        });
        if let Some(position) = room {
            held[position] += 1;
            plan.joins.push((open[position].0, id));
        } else if let Some((_, ids)) = plan
            .opens
            .iter_mut()
            .rev()
            .find(|(of, ids)| *of == group && ids.len() < MAX_OPENED_CHANNELS)
        {
            ids.push(id);
        } else {
            plan.opens.push((group, vec![id]));
        }
    }
    // Stable: number groups keep their order, the discrete one goes last.
    plan.opens
        .sort_by_key(|(group, _)| matches!(group, Group::Discrete));
    plan
}

/// What shares a lane in a plot drawn in lanes: number channels of one unit
/// (or of none), all the on/off channels, or all the state channels.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum LaneKind {
    /// Number channels of one unit, or of none.
    Unit(Option<String>),
    /// On/off channels.
    OnOff,
    /// State channels.
    State,
}

impl LaneKind {
    /// Returns `channel`'s lane kind, or `None` for text, which has no lane.
    pub(crate) fn of(channel: &Channel) -> Option<Self> {
        match channel.value_type() {
            ValueType::Float | ValueType::Integer => {
                Some(Self::Unit(channel.unit().map(str::to_owned)))
            }
            ValueType::Boolean => Some(Self::OnOff),
            ValueType::State => Some(Self::State),
            ValueType::Text => None,
        }
    }
}

/// Returns the lanes of a plot holding `channels` (each with its kind), as
/// `(kind, indices into channels)`: number lanes in the order of their first
/// channel, then the on/off lane, then the state lane. A lane is made
/// whenever a channel needs it, so a channel added later joins the lane of
/// its unit or kind or opens a new one at the end of the number lanes.
pub(crate) fn lanes(channels: &[LaneKind]) -> Vec<(LaneKind, Vec<usize>)> {
    let mut lanes: Vec<(LaneKind, Vec<usize>)> = Vec::new();
    for (index, kind) in channels.iter().enumerate() {
        match lanes.iter_mut().find(|(held, _)| held == kind) {
            Some((_, members)) => members.push(index),
            None => lanes.push((kind.clone(), vec![index])),
        }
    }
    // Stable: number lanes keep their order; on/off, then state, go last.
    lanes.sort_by_key(|(kind, _)| match kind {
        LaneKind::Unit(_) => 0,
        LaneKind::OnOff => 1,
        LaneKind::State => 2,
    });
    lanes
}

/// Returns the lanes of a plot drawn by channel, holding `channels` (each with
/// its kind and its name in its source), as `(kind, indices into channels)`: a
/// lane for each name, in the order of the first channel with it. Channels of one
/// name that are not of one kind or unit have no axis in common, so a lane each.
pub(crate) fn lanes_by_channel(channels: &[(LaneKind, &str)]) -> Vec<(LaneKind, Vec<usize>)> {
    let mut lanes: Vec<(LaneKind, Vec<usize>)> = Vec::new();
    let mut known: HashMap<&(LaneKind, &str), usize> = HashMap::new();
    for (index, channel) in channels.iter().enumerate() {
        let lane = *known.entry(channel).or_insert(lanes.len());
        match lanes.get_mut(lane) {
            Some((_, members)) => members.push(index),
            None => lanes.push((channel.0.clone(), vec![index])),
        }
    }
    lanes
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::Timestamp;

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_nanos(seconds * 1_000_000_000)
    }

    fn id(name: &str) -> ChannelId {
        ChannelId::parse(name).unwrap()
    }

    fn float(name: &str, unit: Option<&str>) -> Channel {
        let channel = Channel::float(id(name), [(at(0), 1.0)]);
        match unit {
            Some(unit) => channel.with_unit(unit),
            None => channel,
        }
    }

    fn flag(name: &str) -> Channel {
        Channel::boolean(id(name), [(at(0), true)])
    }

    fn state(name: &str) -> Channel {
        Channel::state(id(name), vec!["IDLE".into(), "RUN".into()], [(at(0), 0)]).unwrap()
    }

    fn bench(source: &str) -> Vec<Channel> {
        vec![
            float(&format!("{source}/pressure"), Some("bar")),
            float(&format!("{source}/temperature"), Some("C")),
            float(&format!("{source}/flow"), Some("l/min")),
            flag(&format!("{source}/valve")),
            state(&format!("{source}/mode")),
        ]
    }

    fn plan_of(channels: &[Channel], open: &[OpenPlot]) -> Plan {
        let refs: Vec<&Channel> = channels.iter().collect();
        plan(&refs, open)
    }

    #[test]
    fn the_same_channel_of_two_sources_shares_a_lane() {
        let unit = |unit: &str| LaneKind::Unit(Some(unit.to_owned()));
        let channels = [
            (unit("km"), "altitude"),
            (LaneKind::State, "phase"),
            (unit("km"), "altitude"),
            (unit("km"), "range"),
            (LaneKind::State, "phase"),
            (unit("m"), "altitude"),
        ];
        let lanes = lanes_by_channel(&channels);
        let found: Vec<(&LaneKind, &[usize])> = lanes.iter().map(|(k, m)| (k, &m[..])).collect();
        assert_eq!(
            found,
            [
                (&unit("km"), &[0, 2][..]),
                (&LaneKind::State, &[1, 4]),
                (&unit("km"), &[3]),
                (&unit("m"), &[5]),
            ],
            "in their order, and what is in another unit apart"
        );
        assert!(lanes_by_channel(&[]).is_empty());
    }

    #[test]
    fn a_bench_file_makes_a_plot_per_unit_and_one_for_on_off_and_state() {
        let plan = plan_of(&bench("bench"), &[]);
        assert!(plan.joins.is_empty());
        let groups: Vec<_> = plan.opens.iter().map(|(group, _)| group.clone()).collect();
        assert_eq!(
            groups,
            [
                Group::Unit(Some("bar".into())),
                Group::Unit(Some("C".into())),
                Group::Unit(Some("l/min".into())),
                Group::Discrete,
            ]
        );
        assert_eq!(
            plan.opens[3].1,
            [id("bench/valve"), id("bench/mode")],
            "on/off and state share a plot"
        );
    }

    #[test]
    fn a_hop_test_file_makes_six_plots_with_the_unitless_one_before_the_state_plot() {
        let channels = vec![
            float("hop/p1", Some("bar")),
            float("hop/p2", Some("bar")),
            float("hop/t1", Some("C")),
            float("hop/flow", Some("kg/s")),
            float("hop/accel_x", Some("g")),
            state("hop/mode"),
            Channel::integer(id("hop/counter"), [(at(0), 1)]),
        ];
        let plan = plan_of(&channels, &[]);
        assert_eq!(plan.opens.len(), 6, "bar, C, kg/s, g, no unit, state");
        assert_eq!(plan.opens[4].0, Group::Unit(None));
        assert_eq!(plan.opens[5].0, Group::Discrete);
        assert_eq!(plan.opens[0].1, [id("hop/p1"), id("hop/p2")]);
    }

    #[test]
    fn a_second_file_with_the_same_units_joins_the_open_plots() {
        let open = [
            (ViewId(1), Some(Group::Unit(Some("bar".into()))), 1),
            (ViewId(2), Some(Group::Unit(Some("C".into()))), 1),
            (ViewId(3), Some(Group::Unit(Some("l/min".into()))), 1),
            (ViewId(4), Some(Group::Discrete), 1),
        ];
        let plan = plan_of(&bench("second"), &open);
        assert!(plan.opens.is_empty(), "no new plot");
        let views: Vec<ViewId> = plan.joins.iter().map(|(view, _)| *view).collect();
        assert_eq!(
            views,
            [ViewId(1), ViewId(2), ViewId(3), ViewId(4), ViewId(4)]
        );
    }

    #[test]
    fn the_first_open_plot_of_a_group_takes_the_channel_and_empty_plots_hold_none() {
        let open = [
            (ViewId(1), None, 0),
            (ViewId(2), Some(Group::Unit(Some("bar".into()))), 1),
            (ViewId(3), Some(Group::Unit(Some("bar".into()))), 1),
        ];
        let plan = plan_of(&[float("x/p", Some("bar")), float("x/t", Some("C"))], &open);
        assert_eq!(plan.joins, [(ViewId(2), id("x/p"))]);
        assert_eq!(plan.opens.len(), 1, "only the new unit opens a plot");
    }

    #[test]
    fn a_group_of_seventy_opens_as_plots_of_32_32_and_6_in_column_order() {
        let many: Vec<Channel> = (0..70)
            .map(|n| float(&format!("w/c{n:02}"), Some("bar")))
            .collect();
        let plan = plan_of(&many, &[]);
        let sizes: Vec<usize> = plan.opens.iter().map(|(_, ids)| ids.len()).collect();
        assert_eq!(sizes, [32, 32, 6]);
        let flat: Vec<ChannelId> = plan.opens.iter().flat_map(|(_, ids)| ids.clone()).collect();
        let expected: Vec<ChannelId> = many.iter().map(|c| c.id().clone()).collect();
        assert_eq!(flat, expected, "column order");
        let flags: Vec<Channel> = (0..70).map(|n| flag(&format!("w/v{n:02}"))).collect();
        let plan = plan_of(&flags, &[]);
        let sizes: Vec<usize> = plan.opens.iter().map(|(_, ids)| ids.len()).collect();
        assert_eq!(sizes, [32, 32, 6]);
        assert!(plan
            .opens
            .iter()
            .all(|(group, _)| *group == Group::Discrete));
    }

    #[test]
    fn a_plot_with_room_takes_what_fits_and_a_full_one_takes_nothing() {
        let more: Vec<Channel> = (0..5)
            .map(|n| float(&format!("x/p{n}"), Some("bar")))
            .collect();
        let bar = Some(Group::Unit(Some("bar".into())));
        // Holding 30: two join, the other three open a new plot.
        let plan = plan_of(&more, &[(ViewId(1), bar.clone(), 30)]);
        assert_eq!(plan.joins.len(), 2);
        assert_eq!(plan.opens.len(), 1);
        assert_eq!(plan.opens[0].1.len(), 3);
        // Full: none join.
        let plan = plan_of(&more, &[(ViewId(1), bar.clone(), 32)]);
        assert!(plan.joins.is_empty());
        assert_eq!(plan.opens[0].1.len(), 5);
        // Several open plots of the group fill in layout order.
        let plan = plan_of(&more, &[(ViewId(1), bar.clone(), 31), (ViewId(2), bar, 10)]);
        let to_first = plan
            .joins
            .iter()
            .filter(|(view, _)| *view == ViewId(1))
            .count();
        assert_eq!((to_first, plan.joins.len()), (1, 5));
    }

    #[test]
    fn text_goes_nowhere() {
        let text = Channel::text(id("x/note"), [(at(0), "hi".to_owned())]);
        assert_eq!(plan_of(&[text], &[]), Plan::default());
    }
    #[test]
    fn lanes_group_by_unit_then_on_off_then_state() {
        let kinds = [
            LaneKind::OnOff,
            LaneKind::Unit(Some("bar".into())),
            LaneKind::State,
            LaneKind::Unit(Some("C".into())),
            LaneKind::Unit(Some("bar".into())),
            LaneKind::OnOff,
        ];
        let lanes = lanes(&kinds);
        assert_eq!(
            lanes,
            [
                (LaneKind::Unit(Some("bar".into())), vec![1, 4]),
                (LaneKind::Unit(Some("C".into())), vec![3]),
                (LaneKind::OnOff, vec![0, 5]),
                (LaneKind::State, vec![2]),
            ],
            "two sources: one lane per unit; the second igniter joins the on/off lane"
        );
        assert!(super::lanes(&[]).is_empty());
    }

    #[test]
    fn a_lane_kind_follows_the_value_type() {
        assert_eq!(
            LaneKind::of(&float("a/p", Some("bar"))),
            Some(LaneKind::Unit(Some("bar".into())))
        );
        assert_eq!(LaneKind::of(&flag("a/v")), Some(LaneKind::OnOff));
        assert_eq!(LaneKind::of(&state("a/m")), Some(LaneKind::State));
        let text = Channel::text(id("a/n"), [(at(0), "x".to_owned())]);
        assert_eq!(LaneKind::of(&text), None);
    }
}
