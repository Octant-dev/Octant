//! # XY View: Selection
//!
//! What the Selection panel has of an XY view: its X channel, points or a line,
//! equal aspect, the limit lines and the limits.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/selection.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the section |
//! | [`EQUAL_ASPECT_LABEL`], [`POINTS_LABEL`], [`LINES_LABEL`], [`X_LABEL`] | const | the names of the controls |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Intent`]; [`limits_editor`]; [`crate::ui::widgets`] |
//! | Used by | [`crate::ui::views`] (the kind's dispatch) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::requests::Requests;
use crate::state::views::{XyStyle, XyView};
use crate::state::{AppState, Intent, ViewId};
use crate::ui::views::limits_editor;
use crate::ui::views::plot::limits::LIMIT_LINES_LABEL;
use crate::ui::widgets::{button, chrome, field};
use eframe::egui;
use octant_origin::ChannelId;

/// The label of the equal aspect checkbox.
pub(crate) const EQUAL_ASPECT_LABEL: &str = "Equal aspect";
/// The label of the choice to draw dots.
pub(crate) const POINTS_LABEL: &str = "Points";
/// The label of the choice to draw lines.
pub(crate) const LINES_LABEL: &str = "Lines";
/// The label of the X channel's choice.
pub(crate) const X_LABEL: &str = "X channel";

/// Draws what the Selection panel shows for the XY view `xy`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    view: ViewId,
    xy: &XyView,
    state: &AppState,
    requests: &mut Requests,
) {
    let names = state.names_among(&xy.channels);
    let name = |id: &ChannelId| state.name_of(id, &names);
    if let Some(current) = xy.x() {
        chrome::setting(ui, X_LABEL, |ui| {
            let channels = xy.channels.iter();
            let channels = channels.map(|id| (id, name(id), id == current));
            let id = (("xy_x", view), X_LABEL);
            if let Some(id) = field::list(ui, id, &name(current), channels) {
                requests.intents.push(Intent::SetXyX {
                    view,
                    channel: id.clone(),
                });
            }
        });
    }
    button::segments(ui, |ui| {
        for (style, label) in [
            (XyStyle::Points, POINTS_LABEL),
            (XyStyle::Lines, LINES_LABEL),
        ] {
            let on = xy.style == style;
            let item = button::segment(ui, on, label, label);
            if item.clicked() && !on {
                requests.intents.push(Intent::SetXyStyle { view, style });
            }
        }
    });
    let mut equal = xy.equal_aspect;
    if button::checkbox(ui, &mut equal, EQUAL_ASPECT_LABEL).changed() {
        requests
            .intents
            .push(Intent::SetXyEqualAspect { view, equal });
    }
    let mut lines = !xy.hide_limit_lines;
    if button::checkbox(ui, &mut lines, LIMIT_LINES_LABEL).changed() {
        requests
            .intents
            .push(Intent::SetLimitLines { view, shown: lines });
    }
    limits_editor::section(ui, view, &xy.channels, state, requests);
}
