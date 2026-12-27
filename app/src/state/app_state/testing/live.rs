//! # State Test Connections
//!
//! What the tests of the state's doors share about live connections: one that
//! starts, gives its layout and delivers batches, as [`crate::live`] hands them
//! over.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/testing/live.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`start`], [`layout`], [`samples`], [`end`] | fn | the events of a connection |
//! | [`connect`] | fn | a whole connection: started, its channels learned, their first samples delivered |
//! | [`named`], [`named_with_units`], [`layout_of`] | fn | the channels a connection has learned |
//! | [`live_source_by_hand`] | fn | the same for a transport of any kind, for the tests of the interface |
//! | [`batch`] | fn | samples of one channel, one a nanosecond |
//! | [`connected`] | fn | a state with one connection whose channels are known |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`LiveEvent`]; [`AppState::receive_live`] |
//! | Used by | the tests of the live door and of the doors live sources reach |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::channel_id;
use crate::state::live::LiveReply;
use crate::state::{AppState, LiveEvent, LiveId, LiveKind};
use octant_origin::ingest::{ChannelNames, ChannelSamples, Layout, LiveEnd};
use octant_origin::{ChannelDescription, ChannelKind, Timestamp};
use std::sync::Arc;

/// The kind of every connection of these tests, unless one says otherwise.
pub(in crate::state::app_state) const KIND: LiveKind = LiveKind::Simulator;

/// Connection `n`.
pub(in crate::state::app_state) fn id(n: u64) -> LiveId {
    LiveId(n)
}

/// `nanos` nanoseconds.
pub(in crate::state::app_state) fn at(nanos: i64) -> Timestamp {
    Timestamp::from_nanos(nanos)
}

/// Connection `n` starts, to be named `base`.
pub(in crate::state::app_state) fn start(state: &mut AppState, n: u64, base: &str) {
    let reply = state.receive_live(LiveEvent::Started {
        id: id(n),
        name: base.to_owned(),
        kind: KIND,
        description: "the simulator".to_owned(),
    });
    assert_eq!(reply, LiveReply::Continue);
}

/// Connection `n` learns that its channels are `names`, with no units.
pub(crate) fn layout<S: AsRef<str>>(state: &mut AppState, n: u64, names: &[S]) -> LiveReply {
    state.receive_live(LiveEvent::Layout {
        id: id(n),
        layout: layout_of(names),
    })
}

/// Channels called `names`, with no units.
pub(crate) fn named<S: AsRef<str>>(names: &[S]) -> ChannelNames {
    let names: Vec<String> = names.iter().map(|name| name.as_ref().to_owned()).collect();
    ChannelNames {
        labels: names.clone(),
        units: vec![None; names.len()],
        names,
    }
}

/// Channels called `names`, with `units` in the same order.
pub(crate) fn named_with_units(names: &[&str], units: &[Option<&str>]) -> ChannelNames {
    ChannelNames {
        units: units.iter().map(|unit| unit.map(str::to_owned)).collect(),
        ..named(names)
    }
}

/// The layout of plain channels called `names`, with no units.
pub(crate) fn layout_of<S: AsRef<str>>(names: &[S]) -> Layout {
    Layout {
        channels: named(names),
        descriptions: None,
    }
}

/// One sample batch for `channel`: `count` samples from time `from`
/// nanoseconds, one nanosecond apart, valued twice their time.
pub(crate) fn batch(channel: usize, from: i64, count: i64) -> ChannelSamples {
    ChannelSamples {
        channel,
        times: (from..from + count).map(at).collect(),
        values: (from..from + count).map(|t| t as f64 * 2.0).collect(),
    }
}

/// `batches` arrive on connection `n`.
pub(in crate::state::app_state) fn samples(
    state: &mut AppState,
    n: u64,
    batches: Vec<ChannelSamples>,
) -> LiveReply {
    state.receive_live(LiveEvent::Samples { id: id(n), batches })
}

/// Connection `n` in full: it starts as `name`, learns `names`, and each
/// channel gets `count` samples from 0, one nanosecond apart.
pub(in crate::state::app_state) fn connect(
    state: &mut AppState,
    n: u64,
    name: &str,
    names: &[&str],
    count: i64,
) {
    start(state, n, name);
    layout(state, n, names);
    let batches = (0..names.len()).map(|channel| batch(channel, 0, count));
    samples(state, n, batches.collect());
}

/// A live source as its connection `id` makes it: called `name`, over a
/// transport of a kind and in words, with the channels of `layout` and
/// `batches` of their samples.
pub(crate) fn live_source_by_hand(
    state: &mut AppState,
    id: LiveId,
    name: &str,
    (kind, description): (LiveKind, &str),
    layout: Layout,
    batches: Vec<ChannelSamples>,
) {
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: name.to_owned(),
        kind,
        description: description.to_owned(),
    });
    let _ = state.receive_live(LiveEvent::Layout { id, layout });
    let _ = state.receive_live(LiveEvent::Samples { id, batches });
}

/// A state with connection 1 started as `sim`, three channels learned.
pub(in crate::state::app_state) fn connected() -> AppState {
    let mut state = AppState::default();
    start(&mut state, 1, "sim");
    layout(&mut state, 1, &["a", "b", "c"]);
    state
}

/// How many samples each channel of [`connected`] holds.
pub(in crate::state::app_state) fn lengths(state: &AppState) -> Vec<usize> {
    ["sim/a", "sim/b", "sim/c"]
        .iter()
        .map(|path| state.channel(&channel_id(path)).unwrap().len())
        .collect()
}

/// `seconds` in nanoseconds.
pub(in crate::state::app_state) fn secs(seconds: i64) -> i64 {
    seconds * 1_000_000_000
}

/// What the shared window shows.
pub(in crate::state::app_state) fn visible(
    state: &AppState,
) -> std::ops::RangeInclusive<Timestamp> {
    state.time().unwrap().visible().clone()
}

/// Appends one sample a second to channel 0 of connection 1, up to `until`
/// seconds (the first call from 0 s).
pub(in crate::state::app_state) fn data(state: &mut AppState, until: i64) {
    let next = i64::try_from(
        state
            .channel(&channel_id("sim/a"))
            .map_or(0, octant_origin::Channel::len),
    )
    .unwrap();
    let batch = ChannelSamples {
        channel: 0,
        times: (next..=until).map(|second| at(secs(second))).collect(),
        values: (next..=until).map(|second| second as f64).collect(),
    };
    samples(state, 1, vec![batch]);
}

/// Ends connection `n` as a stop.
pub(in crate::state::app_state) fn end(state: &mut AppState, n: u64) {
    let _ = state.receive_live(LiveEvent::Ended {
        id: id(n),
        end: LiveEnd::Stopped,
    });
}

/// The sources that came from a connection.
pub(in crate::state::app_state) fn live_sources(state: &AppState) -> Vec<&crate::state::Source> {
    state
        .sources()
        .iter()
        .filter(|source| source.is_live())
        .collect()
}

/// A layout of `names` with `units`, on connection `n`.
pub(in crate::state::app_state) fn layout_with_units(
    state: &mut AppState,
    n: u64,
    names: &[&str],
    units: &[Option<&str>],
) {
    let _ = state.receive_live(LiveEvent::Layout {
        id: id(n),
        layout: Layout {
            channels: named_with_units(names, units),
            descriptions: None,
        },
    });
}

/// The channels of each plot, in the order of the views.
pub(in crate::state::app_state) fn plots(state: &AppState) -> Vec<Vec<String>> {
    state
        .views()
        .iter()
        .filter_map(|view| view.kind.channels())
        .map(|channels| channels.iter().map(|c| c.as_str().to_owned()).collect())
        .collect()
}

/// The length of channel `index` of the first live source.
pub(in crate::state::app_state) fn lengths_of(state: &AppState, index: usize) -> usize {
    live_sources(state)[0].channels[index].len()
}

/// The three typed channels of a board: a state, an on/off and a number with
/// a warning limit.
pub(in crate::state::app_state) fn typed_descriptions() -> Vec<ChannelDescription> {
    vec![
        ChannelDescription {
            kind: ChannelKind::State(Arc::from(vec![
                "IDLE".to_owned(),
                "MASKED".to_owned(),
                "BUSY".to_owned(),
            ])),
            ..ChannelDescription::default()
        },
        ChannelDescription {
            kind: ChannelKind::Boolean,
            ..ChannelDescription::default()
        },
        ChannelDescription {
            warning: Some(octant_origin::Limits::new(None, Some(5_000.0)).unwrap()),
            range: Some(octant_origin::Limits::range(0.0, 30_000.0).unwrap()),
            ..ChannelDescription::default()
        },
    ]
}

/// Connection `n` as `dev`, with the typed layout `descriptions`.
pub(in crate::state::app_state) fn typed_layout(
    state: &mut AppState,
    n: u64,
    descriptions: Vec<ChannelDescription>,
) {
    start(state, n, "dev");
    state.receive_live(LiveEvent::Layout {
        id: id(n),
        layout: Layout {
            channels: named_with_units(&["mode", "btn", "lat"], &[None, None, Some("ns")]),
            descriptions: Some(descriptions),
        },
    });
}

/// One batch of `values` on `channel`, one nanosecond apart from `from`.
pub(in crate::state::app_state) fn values_batch(
    channel: usize,
    from: i64,
    values: &[f64],
) -> ChannelSamples {
    ChannelSamples {
        channel,
        times: (from..).take(values.len()).map(at).collect(),
        values: values.to_vec(),
    }
}

/// The channel `name` of the board `dev`.
pub(in crate::state::app_state) fn typed_channel_of(
    state: &AppState,
    name: &str,
) -> octant_origin::Channel {
    state
        .channel(&channel_id(&format!("dev/{name}")))
        .unwrap()
        .clone()
}

/// A workspace saved from a board whose header named `lat` and `load`,
/// opened in a fresh state; the board is not connected yet.
pub(in crate::state::app_state) fn workspace_of_a_named_board() -> AppState {
    use crate::state::LoadEvent;
    use crate::workspace_file::WorkspaceDocument;
    let mut state = AppState::default();
    start(&mut state, 1, "bd");
    layout(&mut state, 1, &["lat", "load"]);
    let _ = samples(&mut state, 1, vec![batch(0, 0, 3), batch(1, 0, 3)]);
    let text = WorkspaceDocument::capture(&state).to_json();
    let mut again = AppState::default();
    again.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/board.octant"),
        document: Box::new(WorkspaceDocument::from_json(&text).unwrap()),
    });
    again
}
