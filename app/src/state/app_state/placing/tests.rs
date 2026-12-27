//! # Channel Placing Tests
//!
//! Files whose channels join the plot of their unit, fill it, and open further
//! plots.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/app_state/placing/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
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
use crate::state::app_state::testing::{channel_id, members, open};
use crate::state::{ChannelDisplay, Intent};
use crate::workspace_file::WorkspaceDocument;

#[test]
fn numeric_channels_get_displays_in_order_and_join_the_active_view() {
    let mut state = AppState::default();
    open(
        &mut state,
        1,
        "a",
        "time_s,x,note,y\n0,1,hello,2\n1,2,world,3\n",
    );
    let display = |path: &str| state.display(&channel_id(path)).copied();
    assert_eq!(display("a/x"), Some(ChannelDisplay::new(0)));
    assert_eq!(display("a/y"), Some(ChannelDisplay::new(1)));
    assert_eq!(display("a/note"), None, "a text channel has no display");
    assert_eq!(
        members(&state, ViewId(1)),
        [channel_id("a/x"), channel_id("a/y")],
        "numeric channels only, in column order"
    );
}

#[test]
fn a_second_load_keeps_the_first_files_colors() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x,y\n0,1,2\n1,2,3\n");
    open(&mut state, 2, "b", "time_s,z\n0,1\n1,2\n");
    let trace = |path: &str| state.display(&channel_id(path)).map(|d| d.trace);
    assert_eq!(trace("a/x"), Some(0));
    assert_eq!(trace("a/y"), Some(1));
    assert_eq!(trace("b/z"), Some(2), "counted over every channel so far");
}

#[test]
fn a_file_opened_while_another_view_is_active_joins_the_plot_of_its_unit() {
    let mut state = AppState::default();
    open(&mut state, 1, "a", "time_s,x\n0,1\n1,2\n");
    state.apply(Intent::add_plot());
    let second = state.views().active().id;
    assert_ne!(second, ViewId(1));
    open(&mut state, 2, "b", "time_s,z\n0,1\n1,2\n");
    assert_eq!(
        members(&state, ViewId(1)),
        [channel_id("a/x"), channel_id("b/z")],
        "the plot holding channels of the same (no) unit takes it, active or not"
    );
    assert!(members(&state, second).is_empty());
    assert_eq!(
        state.display(&channel_id("b/z")).map(|d| d.trace),
        Some(1),
        "trace indices do not depend on the view"
    );
}

#[test]
fn a_seventy_column_file_opens_as_three_plots_of_at_most_32() {
    let header: Vec<String> = (0..70).map(|n| format!("c{n:02} [bar]")).collect();
    let row = |t: usize| -> String {
        let cells: Vec<String> = (0..70).map(|n| ((t + n) % 9).to_string()).collect();
        format!("{t},{}\n", cells.join(","))
    };
    let text = format!(
        "time_s,{}\n{}{}{}",
        header.join(","),
        row(0),
        row(1),
        row(2)
    );
    let mut state = AppState::default();
    open(&mut state, 1, "w", &text);
    let held: Vec<Vec<ChannelId>> = state
        .views()
        .iter()
        .map(|view| view.kind.channels().unwrap().to_vec())
        .collect();
    assert_eq!(held.iter().map(Vec::len).collect::<Vec<_>>(), [32, 32, 6]);
    let mut every: Vec<ChannelId> = held.into_iter().flatten().collect();
    every.sort();
    every.dedup();
    assert_eq!(every.len(), 70, "each channel is in exactly one plot");
    assert_eq!(state.layout().check(state.views()), Ok(()));
    // A by-hand add is not limited.
    state.apply(Intent::SetChannelInView {
        view: ViewId(3),
        channel: channel_id("w/c00"),
        shown: true,
    });
    assert_eq!(members(&state, ViewId(3)).len(), 7);
}

#[test]
fn a_file_past_the_last_plots_cap_stays_out_and_the_workspace_reopens() {
    use crate::state::views::{MAX_VIEWS, MAX_VIEW_CHANNELS};
    let columns = MAX_VIEW_CHANNELS + 32;
    let header: Vec<String> = (0..columns).map(|n| format!("c{n} [bar]")).collect();
    let row: Vec<String> = (0..columns).map(|n| n.to_string()).collect();
    let text = format!(
        "time_s,{}\n0,{}\n1,{}\n",
        header.join(","),
        row.join(","),
        row.join(",")
    );
    let mut state = AppState::default();
    for _ in 1..MAX_VIEWS {
        state.apply(Intent::add_plot());
    }
    // At the most views every group joins the last plot, which takes
    // 4 096 and no more.
    open(&mut state, 1, "w", &text);
    let widest = state
        .views()
        .iter()
        .filter_map(|view| view.kind.channels())
        .map(<[ChannelId]>::len)
        .max();
    assert_eq!(widest, Some(MAX_VIEW_CHANNELS));
    assert_eq!(
        state.notices().last().map(|notice| notice.text.as_str()),
        Some("32 channels of w are not in any plot: the last plot is full.")
    );
    let saved = WorkspaceDocument::capture(&state).to_json();
    assert!(
        WorkspaceDocument::from_json(&saved).is_ok(),
        "the saved workspace opens again"
    );
}
