//! # Application State: Reused Layouts Tests
//!
//! Tests of a workspace's layout used for other data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/reuse_door/tests.rs` | State | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | the open source that stands for each; what is left out; when nothing changes |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`]; [`super::super::testing`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::app_state::testing::{channel_id, open};
use crate::state::limits::LimitSet;
use crate::state::views::{PlotTime, PlotView, ReadoutsView, ValueRange};
use crate::state::{Intent, LoadEvent, Place, Rgb, ViewKind};
use octant_origin::{Limits, Timestamp};

/// A recording of a flight: two channels at 1 Hz.
const FLIGHT: &str = "time_s,alt,vz\n0,1,2\n1,2,3\n2,3,4\n";

/// The workspace of the recording `monday`, as its file holds it: a plot of
/// both channels with a range and a time of its own, a card for `alt` on a
/// second page, a color and limits for `alt`.
fn monday() -> WorkspaceDocument {
    let mut state = AppState::default();
    open(&mut state, 1, "monday", FLIGHT);
    let (alt, vz) = (channel_id("monday/alt"), channel_id("monday/vz"));
    let view = state.views().active().id;
    for channel in [&alt, &vz] {
        state.apply(Intent::SetChannelInView {
            view,
            channel: channel.clone(),
            shown: true,
        });
    }
    state.apply(Intent::AddView {
        kind: ViewKind::Readouts(ReadoutsView {
            channels: vec![alt.clone()],
            ..ReadoutsView::default()
        }),
        place: Place::Page,
    });
    state.apply(Intent::SetActiveView(view));
    let limits = LimitSet {
        warning: Limits::new(None, Some(2.5)).ok(),
        ..LimitSet::default()
    };
    state.apply(Intent::SetChannelLimits {
        channel: alt.clone(),
        limits: Some(limits),
    });
    state.apply(Intent::SetChannelColor {
        channel: alt.clone(),
        color: Some(Rgb([1, 2, 3])),
    });
    if let Some(ViewKind::Plot(plot)) = state.views.kind_mut(view) {
        let range = ValueRange::new(0.0, 9.0).unwrap();
        plot.ranges.insert(vz, range);
        plot.time = PlotTime::Own(Timestamp::from_nanos(5), Timestamp::from_nanos(9));
    }
    WorkspaceDocument::from_json(&WorkspaceDocument::capture(&state).to_json()).unwrap()
}

/// Uses the layout of [`monday`] in `state`.
fn reuse(state: &mut AppState) {
    state.receive(LoadEvent::LayoutRead {
        file: "monday.octant".to_owned(),
        document: Box::new(monday()),
    });
}

/// The channels of each view, by their ids, in order.
fn shown(state: &AppState) -> Vec<Vec<&str>> {
    let views = state.views().iter();
    let channels = views.map(|view| view.kind.channels().unwrap_or_default());
    channels
        .map(|channels| channels.iter().map(ChannelId::as_str).collect())
        .collect()
}

#[test]
fn a_layout_shows_the_open_data_as_the_workspace_showed_its_own() {
    let mut state = AppState::default();
    open(&mut state, 1, "other", "time_s,vz,rpm\n0,1,5\n1,2,6\n");
    open(&mut state, 2, "tuesday", FLIGHT);
    reuse(&mut state);
    // Both have `vz`; one has all of them.
    let both = vec!["tuesday/alt", "tuesday/vz"];
    assert_eq!(shown(&state), [both, vec!["tuesday/alt"]]);
    assert_eq!(state.layout().pages(), 2);
    let alt = channel_id("tuesday/alt");
    let display = state.display(&alt).unwrap();
    assert_eq!(display.color, Some(Rgb([1, 2, 3])));
    let warning = state.limits_of(&alt).warning;
    assert_eq!(warning.and_then(|warning| warning.high()), Some(2.5));
    let plot: &PlotView = state.views().active().kind.plot().unwrap();
    assert_eq!(plot.ranges.len(), 1);
    assert!(plot.ranges.contains_key(&channel_id("tuesday/vz")));
    assert!(plot.time.is_linked(), "the times were those of other data");
    assert_eq!(state.sources().len(), 2, "what is open stays open");
    assert_eq!(state.workspace(), None, "it is not the workspace opened");
    let said = &state.notices()[0].text;
    assert_eq!(said, "The layout of monday.octant is used.");
}

#[test]
fn of_two_that_have_as_many_channels_the_one_of_the_same_name_stands() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", FLIGHT);
    open(&mut state, 2, "monday", FLIGHT);
    reuse(&mut state);
    assert_eq!(shown(&state)[1], ["monday/alt"]);
}

#[test]
fn a_channel_that_is_not_open_is_left_out_and_said() {
    let mut state = AppState::default();
    open(&mut state, 1, "tuesday", "time_s,vz\n0,1\n1,2\n");
    reuse(&mut state);
    assert_eq!(shown(&state), [["tuesday/vz"]], "the card had only `alt`");
    assert_eq!(state.layout().pages(), 1);
    let said = &state.notices()[0].text;
    assert!(
        said.ends_with("1 channel of it is not in the open data."),
        "{said}"
    );
}

#[test]
fn a_layout_of_none_of_the_open_channels_changes_nothing() {
    let mut state = AppState::default();
    open(&mut state, 1, "engine", "time_s,rpm\n0,1\n1,2\n");
    let (views, layout) = (state.views().clone(), state.layout().clone());
    reuse(&mut state);
    assert_eq!((state.views(), state.layout()), (&views, &layout));
    assert!(state.notices()[0].text.contains("was not used"));
}

/// Uses the plot of [`monday`]'s state as a template beside the active view.
fn use_plot_of_monday(state: &mut AppState) {
    let mut from = AppState::default();
    open(&mut from, 1, "monday", FLIGHT);
    let view = from.views().active().id;
    assert!(WorkspaceDocument::template_of(&from, ViewId(99)).is_none());
    for name in ["monday/alt", "monday/vz"] {
        from.apply(Intent::SetChannelInView {
            view,
            channel: channel_id(name),
            shown: true,
        });
    }
    from.apply(Intent::SetPlotFill { view, filled: true });
    from.apply(Intent::SetChannelColor {
        channel: channel_id("monday/alt"),
        color: Some(Rgb([1, 2, 3])),
    });
    let document = WorkspaceDocument::template_of(&from, view).unwrap();
    assert!(document.sources.is_empty() && document.visible.is_none());
    let read = WorkspaceDocument::from_json(&document.to_json()).unwrap();
    assert_eq!(read, document, "it is a workspace file like any other");
    let beside = state.views().active().id;
    state.receive(LoadEvent::TemplateRead {
        file: "climb.octant".to_owned(),
        document: Box::new(read),
        beside,
    });
}

#[test]
fn a_template_adds_a_view_like_its_own_and_leaves_the_rest() {
    let mut state = AppState::default();
    open(&mut state, 1, "tuesday", FLIGHT);
    let before = shown(&state).len();
    use_plot_of_monday(&mut state);
    let all = shown(&state);
    assert_eq!(all.len(), before + 1);
    let plot = state.views().active().kind.plot().unwrap();
    let ids = plot.channels.iter().map(ChannelId::as_str);
    assert_eq!(ids.collect::<Vec<_>>(), ["tuesday/alt", "tuesday/vz"]);
    assert!(plot.fill);
    let display = state.display(&channel_id("tuesday/alt")).unwrap();
    assert_eq!(display.color, None, "the channels keep their own look");
    assert_eq!(
        state.notices()[0].text,
        "The template climb.octant is used."
    );
}

#[test]
fn a_template_of_other_channels_says_what_is_missing() {
    let mut state = AppState::default();
    open(&mut state, 1, "tuesday", "time_s,vz\n0,1\n1,2\n");
    use_plot_of_monday(&mut state);
    let said = &state.notices()[0].text;
    assert!(
        said.ends_with("1 channel of it is not in the open data."),
        "{said}"
    );
    let mut state = AppState::default();
    open(&mut state, 1, "engine", "time_s,rpm\n0,1\n1,2\n");
    let before = shown(&state).len();
    use_plot_of_monday(&mut state);
    assert_eq!(shown(&state).len(), before);
    assert!(state.notices()[0].text.contains("was not used"));
}
