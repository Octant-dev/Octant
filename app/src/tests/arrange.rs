//! # Arranging the Views in Tests
//!
//! What tests do to the views before they look at them, by the intents the
//! interface sends.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/arrange.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `show`, `hide` | fn | channels put into a view, or taken out of it |
//! | `add`, `add_beside` | fn | a view added anywhere, or under the first plot or to its right |
//! | `add_cards`, `add_plot_of` | fn | cards under the first plot, or one more plot, with their channels |
//! | `place_cursors`, `place_cursor` | fn | both cursors of a view, or one of them |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Intent`] |
//! | Used by | the tests beside this one |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::app::OctantApp;
use crate::state::views::ReadoutsView;
use crate::state::{CursorId, Intent, Place, SplitAxis, ViewId, ViewKind};
use egui_kittest::Harness;
use octant_origin::ChannelId;
use std::fmt::Display;
use std::time::Duration;

/// Puts the channels `ids` into `view`, in this order.
pub(super) fn show(harness: &mut Harness<'_, OctantApp>, view: ViewId, ids: &[impl Display]) {
    set_shown(harness, view, ids, true);
}

/// Takes the channels `ids` out of `view`.
pub(super) fn hide(harness: &mut Harness<'_, OctantApp>, view: ViewId, ids: &[impl Display]) {
    set_shown(harness, view, ids, false);
}

fn set_shown(
    harness: &mut Harness<'_, OctantApp>,
    view: ViewId,
    ids: &[impl Display],
    shown: bool,
) {
    for id in ids {
        harness.state_mut().state.apply(Intent::SetChannelInView {
            view,
            channel: ChannelId::parse(&id.to_string()).unwrap(),
            shown,
        });
    }
}

/// Splits the first plot along `axis` for a view of `kind`, which is active
/// then, and returns its id.
pub(super) fn add_beside(
    harness: &mut Harness<'_, OctantApp>,
    axis: SplitAxis,
    kind: ViewKind,
) -> ViewId {
    add(harness, Place::Split(ViewId(1), axis), kind)
}

/// Adds a view of `kind` at `place`, which is active then, and returns its id.
pub(super) fn add(harness: &mut Harness<'_, OctantApp>, place: Place, kind: ViewKind) -> ViewId {
    let state = &mut harness.state_mut().state;
    state.apply(Intent::AddView { kind, place });
    state.views().active().id
}

/// Adds a readouts view with the cards of `ids` under the first plot, which is
/// active then, and returns its id.
pub(super) fn add_cards(harness: &mut Harness<'_, OctantApp>, ids: &[impl Display]) -> ViewId {
    let kind = ViewKind::Readouts(ReadoutsView::default());
    let cards = add_beside(harness, SplitAxis::Column, kind);
    show(harness, cards, ids);
    cards
}

/// Adds a plot of the channels `ids`, which is active then, and returns its
/// id.
pub(super) fn add_plot_of(harness: &mut Harness<'_, OctantApp>, ids: &[impl Display]) -> ViewId {
    let state = &mut harness.state_mut().state;
    state.apply(Intent::add_plot());
    let plot = state.views().active().id;
    show(harness, plot, ids);
    plot
}

/// Places the cursors of `view` `a_ms` and `b_ms` after the data begins.
pub(super) fn place_cursors(
    harness: &mut Harness<'_, OctantApp>,
    view: ViewId,
    a_ms: u64,
    b_ms: u64,
) {
    place_cursor(harness, view, CursorId::A, a_ms);
    place_cursor(harness, view, CursorId::B, b_ms);
}

/// Places one cursor of `view` `ms` after the data begins.
pub(super) fn place_cursor(
    harness: &mut Harness<'_, OctantApp>,
    view: ViewId,
    which: CursorId,
    ms: u64,
) {
    let state = &mut harness.state_mut().state;
    let at = *state.time().unwrap().extent().start() + Duration::from_millis(ms);
    state.apply(Intent::SetCursor { view, which, at });
}
