//! # Look Door Tests
//!
//! Colors, widths, ranges, highlights, the legend and the hover, each where it
//! was asked for and nowhere else.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/look_door/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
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
use crate::state::ChannelDisplay;

#[test]
fn a_channels_style_changes_where_given_and_nowhere_else() {
    use crate::state::LineWidth;
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n1,2,3\n");
    let style = |state: &mut AppState, path: &str, trace, width| {
        state.apply(Intent::SetChannelStyle {
            channel: channel_id(path),
            trace,
            width,
        });
    };
    let display = |state: &AppState, path: &str| *state.display(&channel_id(path)).unwrap();

    style(&mut state, "a/x", Some(5), None);
    assert_eq!(display(&state, "a/x").trace, 5);
    assert_eq!(
        display(&state, "a/x").width,
        LineWidth::Normal,
        "None leaves it"
    );
    style(&mut state, "a/x", None, Some(LineWidth::Thick));
    assert_eq!(display(&state, "a/x").trace, 5, "None leaves it");
    assert_eq!(display(&state, "a/x").width, LineWidth::Thick);
    style(&mut state, "a/x", Some(11), None);
    assert_eq!(display(&state, "a/x").trace, 3, "modulo the palette");
    assert_eq!(
        display(&state, "a/y"),
        ChannelDisplay::new(1),
        "others stay"
    );

    let before = state.displays().count();
    style(&mut state, "a/ghost", Some(2), Some(LineWidth::Thin));
    assert_eq!(
        state.displays().count(),
        before,
        "an unknown channel adds nothing"
    );
}

#[test]
fn recoloring_does_not_shift_the_colors_later_channels_get() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n1,2,3\n");
    state.apply(Intent::SetChannelStyle {
        channel: channel_id("a/y"),
        trace: Some(0),
        width: None,
    });
    open(&mut state, 2, "b", "time_s,z\n0,1\n1,2\n");
    assert_eq!(
        state.display(&channel_id("b/z")).map(|d| d.trace),
        Some(2),
        "the next channel still gets the next index"
    );
}

#[test]
fn a_channel_takes_a_picked_color_and_a_palette_pick_clears_it() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n1,2\n");
    let id = channel_id("a/x");
    let green = Rgb([0x9f, 0xc8, 0x9a]);
    state.apply(Intent::SetChannelColor {
        channel: id.clone(),
        color: Some(green),
    });
    assert_eq!(state.display(&id).unwrap().color, Some(green));
    state.apply(Intent::SetChannelStyle {
        channel: id.clone(),
        trace: Some(3),
        width: None,
    });
    let display = state.display(&id).unwrap();
    assert_eq!(
        (display.trace, display.color),
        (3, None),
        "the palette's again"
    );
    state.apply(Intent::SetChannelColor {
        channel: id.clone(),
        color: Some(green),
    });
    state.apply(Intent::SetChannelColor {
        channel: id.clone(),
        color: None,
    });
    assert_eq!(state.display(&id).unwrap().color, None);
    // An unknown channel changes nothing.
    state.apply(Intent::SetChannelColor {
        channel: channel_id("a/nope"),
        color: Some(green),
    });
    assert!(state.display(&channel_id("a/nope")).is_none());
}

#[test]
fn a_state_color_keeps_the_highlight_and_the_default_stores_nothing() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,v\n0,true\n1,false\n");
    let stored = |state: &AppState, path: &str| {
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.highlight.get(&channel_id(path)).cloned()
    };
    let color = |state: &mut AppState, path: &str, label: &str, color| {
        state.apply(Intent::SetStateColor {
            view: ViewId(1),
            channel: channel_id(path),
            state: label.to_owned(),
            color,
        });
    };
    let (green, red) = (Rgb([0x9f, 0xc8, 0x9a]), Rgb([0xe0, 0x9a, 0x93]));
    color(&mut state, "a/v", "true", Some(green));
    color(&mut state, "a/v", "false", Some(red));
    let highlight = stored(&state, "a/v").expect("colors make it not the default");
    assert!(
        highlight.states.contains("true"),
        "the default highlight is kept"
    );
    assert_eq!(highlight.color_of("true"), Some(green));
    assert_eq!(highlight.color_of("false"), Some(red));
    // Choosing a highlight keeps the colors.
    state.apply(Intent::SetHighlight {
        view: ViewId(1),
        channel: channel_id("a/v"),
        states: vec!["false".to_owned()],
        only: true,
    });
    assert_eq!(stored(&state, "a/v").unwrap().color_of("true"), Some(green));
    // Back to the default highlight and no colors: nothing stored.
    state.apply(Intent::SetHighlight {
        view: ViewId(1),
        channel: channel_id("a/v"),
        states: vec!["true".to_owned()],
        only: false,
    });
    color(&mut state, "a/v", "true", None);
    color(&mut state, "a/v", "false", None);
    assert_eq!(stored(&state, "a/v"), None);
    // A label beyond the limit of a file: nothing changes.
    color(&mut state, "a/v", &"x".repeat(200), Some(green));
    assert_eq!(stored(&state, "a/v"), None);
}

#[test]
fn a_highlight_is_stored_only_when_it_is_not_the_default() {
    use crate::state::views::RowStyle;
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "a",
        "time_s,v,m
0,true,IDLE
1,false,IDLE
2,true,BURN
3,true,BURN
4,false,SAFE
5,true,SAFE
",
    );
    let stored = |state: &AppState, path: &str| {
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.highlight.get(&channel_id(path)).cloned()
    };
    let set = |state: &mut AppState, path: &str, states: &[&str], only| {
        state.apply(Intent::SetHighlight {
            view: ViewId(1),
            channel: channel_id(path),
            states: states.iter().map(|s| (*s).to_owned()).collect(),
            only,
        });
    };
    // The default for an on/off channel is {true}: choosing it stores nothing.
    set(&mut state, "a/v", &["true"], false);
    assert_eq!(stored(&state, "a/v"), None);
    set(&mut state, "a/v", &["false"], true);
    assert_eq!(stored(&state, "a/v").map(|h| h.only), Some(true));
    set(&mut state, "a/v", &["true"], false);
    assert_eq!(stored(&state, "a/v"), None, "back to the default");
    // For a state channel the default is none; `only` means nothing without a highlight.
    set(&mut state, "a/m", &[], true);
    assert_eq!(stored(&state, "a/m"), None);
    set(&mut state, "a/m", &["BURN"], true);
    assert_eq!(
        stored(&state, "a/m").unwrap().chip().as_deref(),
        Some("BURN only")
    );
    // A state the data does not contain is kept.
    set(&mut state, "a/m", &["BURN", "WARN"], false);
    assert_eq!(
        stored(&state, "a/m").unwrap().chip().as_deref(),
        Some("2 states")
    );
    // Unknown channels and hostile choices change nothing.
    let before = state.views().get(ViewId(1)).unwrap().clone();
    set(&mut state, "a/ghost", &["X"], false);
    let many: Vec<String> = (0..65).map(|n| n.to_string()).collect();
    let many: Vec<&str> = many.iter().map(String::as_str).collect();
    set(&mut state, "a/m", &many, false);
    assert_eq!(state.views().get(ViewId(1)).unwrap(), &before);
    // The row style.
    state.apply(Intent::SetRows {
        view: ViewId(1),
        rows: RowStyle::Steps,
    });
    let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
    assert_eq!(plot.rows, RowStyle::Steps);
}

#[test]
fn a_value_range_belongs_to_one_plot_and_follows_its_channel() {
    use crate::state::views::ValueRange;
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n1,2\n");
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    state.apply(Intent::SetChannelInView {
        view: second,
        channel: channel_id("a/x"),
        shown: true,
    });
    let range = ValueRange::new(0.0, 10.0).unwrap();
    let held = |state: &AppState, view| {
        let plot = state.views().get(view).unwrap().kind.plot().unwrap();
        plot.ranges.get(&channel_id("a/x")).copied()
    };
    let set = |state: &mut AppState, view, channel: &str, range| {
        state.apply(Intent::SetValueRange {
            view,
            channel: channel_id(channel),
            range,
        });
    };

    set(&mut state, second, "a/x", Some(range));
    assert_eq!(held(&state, second), Some(range));
    assert_eq!(held(&state, ViewId(1)), None, "the other plot is automatic");

    set(&mut state, second, "a/ghost", Some(range));
    set(&mut state, ViewId(99), "a/x", Some(range));
    assert_eq!(held(&state, ViewId(1)), None, "unknown view: nothing");
    let before = state.views().get(second).unwrap().clone();
    set(&mut state, second, "a/ghost", Some(range));
    assert_eq!(
        *state.views().get(second).unwrap(),
        before,
        "not shown: nothing"
    );

    state.apply(Intent::SetChannelInView {
        view: second,
        channel: channel_id("a/x"),
        shown: false,
    });
    state.apply(Intent::SetChannelInView {
        view: second,
        channel: channel_id("a/x"),
        shown: true,
    });
    assert_eq!(
        held(&state, second),
        None,
        "leaving the plot drops its range"
    );

    set(&mut state, second, "a/x", Some(range));
    set(&mut state, second, "a/x", None);
    assert_eq!(held(&state, second), None, "None is automatic");
}

#[test]
fn the_legend_and_hover_choices_are_per_plot() {
    use crate::state::views::{HoverInfo, LegendOptions, Marker};
    let mut state = AppState::default();
    let legend = LegendOptions {
        names: false,
        values: true,
        marker: Marker::Dot,
    };
    state.apply(Intent::SetLegend {
        view: ViewId(1),
        legend,
    });
    state.apply(Intent::SetHoverInfo {
        view: ViewId(1),
        hover: HoverInfo::Pinned,
    });
    let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
    assert_eq!((plot.legend, plot.hover), (legend, HoverInfo::Pinned));
    // An unknown view changes nothing.
    state.apply(Intent::SetHoverInfo {
        view: ViewId(99),
        hover: HoverInfo::Off,
    });
    let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
    assert_eq!(plot.hover, HoverInfo::Pinned);
}

#[test]
fn stacking_and_the_plot_range_are_set_per_view_and_unknown_views_change_nothing() {
    use crate::state::views::{Stacking, ValueRange};
    let mut state = AppState::default();
    let stacking = |state: &AppState, view| {
        let plot = state.views().get(view).unwrap().kind.plot().unwrap();
        (plot.stacking, plot.range)
    };
    assert_eq!(
        stacking(&state, ViewId(1)).0,
        Stacking::Overlay,
        "new plots overlay"
    );
    state.apply(Intent::SetStacking {
        view: ViewId(1),
        stacking: Stacking::Lanes,
    });
    assert_eq!(stacking(&state, ViewId(1)).0, Stacking::Lanes);

    let range = ValueRange::new(0.0, 10.0);
    state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range,
    });
    assert_eq!(stacking(&state, ViewId(1)).1, range);
    state.apply(Intent::SetPlotRange {
        view: ViewId(1),
        range: None,
    });
    assert_eq!(stacking(&state, ViewId(1)).1, None, "None is automatic");

    let before = state.views().get(ViewId(1)).unwrap().clone();
    state.apply(Intent::SetStacking {
        view: ViewId(99),
        stacking: Stacking::Overlay,
    });
    state.apply(Intent::SetPlotRange {
        view: ViewId(99),
        range,
    });
    assert_eq!(
        *state.views().get(ViewId(1)).unwrap(),
        before,
        "unknown view: nothing"
    );
}

#[test]
fn a_channel_is_hidden_per_plot_and_removing_it_forgets_the_flag() {
    let mut state = AppState::default();
    let channel = channel_id("a/x");
    let hidden = |state: &AppState| {
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.hidden.clone()
    };
    let hide = |state: &mut AppState, hidden| {
        state.apply(Intent::SetChannelHidden {
            view: ViewId(1),
            channel: channel.clone(),
            hidden,
        });
    };
    hide(&mut state, true);
    assert!(
        hidden(&state).is_empty(),
        "a channel the plot does not show"
    );
    // The plot shows it (the reducer adds channels once they are loaded).
    state.views.set_member(ViewId(1), &channel, true);
    hide(&mut state, true);
    assert!(hidden(&state).contains(&channel));
    hide(&mut state, false);
    assert!(hidden(&state).is_empty(), "shown again");
    hide(&mut state, true);
    state.views.set_member(ViewId(1), &channel, false);
    assert!(hidden(&state).is_empty(), "removed channels are forgotten");
    state.apply(Intent::SetChannelHidden {
        view: ViewId(99),
        channel,
        hidden: true,
    });
}

#[test]
fn a_plot_is_filled_on_its_own_and_unknown_views_change_nothing() {
    let mut state = AppState::default();
    let mut fill = |view, filled| {
        state.apply(Intent::SetPlotFill {
            view: ViewId(view),
            filled,
        });
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.fill
    };
    assert!(!fill(99, true), "off by default, and an unknown view");
    assert!(fill(1, true));
    assert!(!fill(1, false));
}

#[test]
fn samples_show_per_plot_and_unknown_views_change_nothing() {
    let mut state = AppState::default();
    let shown = |state: &AppState| {
        let plot = state.views().get(ViewId(1)).unwrap().kind.plot().unwrap();
        plot.show_samples
    };
    assert!(!shown(&state), "off by default");
    state.apply(Intent::SetShowSamples {
        view: ViewId(1),
        shown: true,
    });
    assert!(shown(&state));
    state.apply(Intent::SetShowSamples {
        view: ViewId(99),
        shown: false,
    });
    assert!(shown(&state), "an unknown view changes nothing");
    state.apply(Intent::SetShowSamples {
        view: ViewId(1),
        shown: false,
    });
    assert!(!shown(&state));
}

#[test]
fn a_setting_for_an_unknown_view_changes_nothing() {
    use crate::state::views::Stacking;
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n1,2\n");
    let before = state.views().clone();
    // A field setting, and one with a rule, for a view that does not exist.
    state.apply(Intent::SetStacking {
        view: ViewId(99),
        stacking: Stacking::Overlay,
    });
    state.apply(Intent::SetChannelHidden {
        view: ViewId(99),
        channel: channel_id("a/x"),
        hidden: true,
    });
    assert_eq!(state.views(), &before);
    // The rule holds for a known view too: a channel it does not show.
    state.apply(Intent::SetChannelHidden {
        view: ViewId(1),
        channel: channel_id("a/ghost"),
        hidden: true,
    });
    assert_eq!(state.views(), &before);
}
