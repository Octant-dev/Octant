//! # Regions
//!
//! The areas of the shell. Each region is a `render` function; a region
//! that changes application state reads [`AppState`] and pushes [`Intent`]s,
//! never mutating it itself. This file declares the regions and the frame they
//! share.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/mod.rs` | UI regions | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`panel_frame`] | fn | the standard edge-panel frame: chrome fill and a separator border |
//! | [`top_bar`], [`status`], [`source_explorer`], [`inspector`], [`timeline`], [`workspace`] | modules | one region each; see the table below |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`] |
//! | Used by | [`crate::app::OctantApp`] (calls each region's `render`); [`panel_frame`] by the top bar, Sources, Selection and timeline |
//!
//! ## Screen layout
//!
//! egui lays panels out in the order they are shown: each claims an edge of
//! the remaining space, and the workspace takes what is left. The order in
//! [`OctantApp`](crate::app::OctantApp) is therefore part of the design.
//!
//! ```text
//! ┌──────────────── top_bar, with status in it ────────────────┐
//! │ source_explorer │ ┌───── workspace ─────┐ ┌ inspector ┐ │
//! │                 │ └─────────────────────┘ │           │ │
//! │                 │ ┌───── timeline ──────┐ │           │ │
//! │                 │ └─────────────────────┘ └───────────┘ │
//! └────────────────────────────────────────────────────────────┘
//! ```
//!
//! The order is top bar, edges, timeline, Sources, Selection,
//! workspace: the timeline lies between the side panels, or in a narrow window under
//! both side panels. Sources, the timeline and Selection can be hidden from
//! the top bar; the workspace takes their space.
//!
//! | Region | Shown | Shows | Emits |
//! |---|---|---|---|
//! | [`top_bar`] | always | the three panel toggles, the theme toggle and the Settings button | `SetColorScheme` (and flips panel visibility, and opens the Settings dialog) |
//! | [`find`] | in the top bar; its box while open | channels, views and commands by name | what the row taken does |
//! | [`pages`] | in the top bar, but on the welcome page | which page of views is shown, of how many | `TurnPage`, `AddView` |
//! | [`record`] | in the top bar with one live source, else in each one's row | Record or Stop | the commands to record and to stop |
//! | [`status`] | in the top bar | the logo with the version and the totals in its hover, the workspace and the active view, what Octant is busy with, the state of the live links | — |
//! | [`source_explorer`] | unless hidden | the open recordings and live sources with their channels, loads in progress | the commands to choose files, to connect and to disconnect |
//! | [`connect`] | while open | the Connect form of a live source, in the middle of the window | the command to connect |
//! | [`align_form`] | while open | the Align form of a file source: an event of it and one of another source to line up, or a typed offset | `SetOffset` |
//! | [`run_details`] | while open | the operator and notes of a source's run, over the Sources panel | `SetRunDetails` |
//! | [`settings_dialog`] | while open | the theme, the welcome picture and the live memory budget, in the middle of the window | `SetColorScheme`, `SetWelcomePicture`, `SetLiveMemory` |
//! | [`shortcuts_dialog`] | while open | what each key does, in the middle of the window | — |
//! | [`inspector`] | unless hidden | the "Selection" title | — |
//! | [`timeline`] | unless hidden | the "Timeline" title; under its rows, [`overview`] | — |
//! | [`overview`] | in the timeline, with a recording | the whole extent: a ruler, a lane for each source, the cursors and the brush that is the visible range | `SetVisibleRange`, `SetCursor`, and what going to an event asks |
//! | [`workspace`] | always | the welcome page: the open card, notices, the drop target | `DismissNotice`; the command to choose files |
//! | [`window_frame`] | always, over everything | the window buttons at the top bar's right end, and the edges that resize the window | — |
//! | [`drop_overlay`] | while files hover over the window | "Drop to open" | — |
//!
//! [`AppState`]: crate::state::AppState
//! [`Intent`]: crate::state::Intent
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod align_form;
pub(crate) mod connect;
pub(crate) mod drop_overlay;
pub(crate) mod find;
pub(crate) mod inspector;
pub(crate) mod overview;
pub(crate) mod pages;
pub(crate) mod record;
pub(crate) mod run_details;
pub(crate) mod settings_dialog;
pub(crate) mod shortcuts_dialog;
pub(crate) mod source_explorer;
pub(crate) mod status;
pub(crate) mod timeline;
pub(crate) mod top_bar;
pub(crate) mod window_frame;
pub(crate) mod workspace;

use crate::theme::Palette;
use eframe::egui;

/// Returns the frame of what lies on the window's ground in `palette`: the
/// bars, the rail and the Sources panel. It has no border; the sheets beside
/// it end it.
pub(crate) fn panel_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE.fill(palette.panel_background)
}

/// Returns the frame of a sheet in `palette`: a lighter surface with round
/// corners and a thin border that lies on the ground.
pub(crate) fn sheet_frame(palette: &Palette) -> egui::Frame {
    egui::Frame::NONE
        .fill(palette.plot_background)
        .stroke(egui::Stroke::new(1.0_f32, palette.separator))
        .corner_radius(crate::theme::SHEET_RADIUS)
}

/// Keeps the ground free at the window's right and bottom edges, so that the
/// sheets end before them.
pub(crate) fn edges(ui: &mut egui::Ui) {
    let frame = panel_frame(crate::theme::active_palette(ui.ctx()));
    egui::Panel::right("right_edge")
        .exact_size(crate::theme::SHEET_GAP)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |_| {});
    egui::Panel::bottom("bottom_edge")
        .exact_size(crate::theme::SHEET_GAP)
        .show_separator_line(false)
        .frame(frame)
        .show(ui, |_| {});
}
