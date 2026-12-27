//! # Sizing
//!
//! Layout dimensions shared across regions, in logical points: the size of
//! every shell region, and the rows and icons inside them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/theme/sizing.rs` | Theme | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Token | Value | Used for |
//! |---|---|---|
//! | [`PANEL_CONTENT_MARGIN`] | 12 | horizontal inset of side-panel content |
//! | [`PANEL_ROW_HEIGHT`] | 24 | default interactive widget height |
//! | [`TITLE_ROW_HEIGHT`] | 28 | panel title rows |
//! | [`ICON_SIZE`] | 14 | standard icon side |
//! | [`TOP_BAR_HEIGHT`] | 36 | the top bar |
//! | [`SOURCES_WIDTH`], [`SOURCES_MIN_WIDTH`], [`SOURCES_MAX_WIDTH`] | 300, 220–440 | the Sources panel: default width, resizable range |
//! | [`SELECTION_WIDTH`], [`SELECTION_MIN_WIDTH`], [`SELECTION_MAX_WIDTH`] | 340, 240–480 | the Selection panel: default width, resizable range |
//! | [`TIMELINE_HEIGHT`], [`TIMELINE_REPLAY_HEIGHT`], [`TIMELINE_MIN_HEIGHT`], [`TIMELINE_MAX_HEIGHT`] | 136, 190, 120–480 | the timeline: default height, least height with the replay controls on a row of their own, resizable range |
//! | [`MIN_WINDOW_SIZE`] | 968 × 482 | the smallest window: every region at its default size around a 320 × 240 central area |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui::Vec2` |
//! | Used by | [`crate::theme`] (style, re-exports), and through it the regions, widgets and [`crate::app::run`] ([`MIN_WINDOW_SIZE`]) |
//!
//! ## Window anatomy
//!
//! ```text
//! ┌────────────────────────── top bar 44 ──────────────────────────┐
//! │ Sources 300 │ ┌──────────── workspace ──────────┐ ┌ Selection ┐ │
//! │             │ └─────────────────────────────────┘ │    340    │ │
//! │             │ ┌────────── timeline 136 ─────────┐ │           │ │
//! │             │ └─────────────────────────────────┘ └───────────┘ │
//! └────────────────────────────────────────────────────────────────┘
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Corner radius of dialogs, menus and other sheets.
pub(crate) const SHEET_RADIUS: u8 = 0;
/// Corner radius of buttons, fields, tooltips and highlighted rows.
pub(crate) const CONTROL_RADIUS: u8 = 0;
/// Corner radius of key caps, badges and other small parts.
pub(crate) const SMALL_RADIUS: u8 = 0;
/// Corner radius of a channel's color swatch.
pub(crate) const SWATCH_RADIUS: u8 = 0;
/// Space between two sheets, and between a sheet and the window's edge.
pub(crate) const SHEET_GAP: f32 = 8.0;
/// [`SHEET_GAP`] as a margin.
pub(crate) const SHEET_GAP_MARGIN: i8 = 8;
/// Narrowest space in which the timeline lies between the
/// side panels; its controls would not fit there in less.
pub(crate) const TIMELINE_BETWEEN_PANELS: f32 = 1300.0;
/// Horizontal inset of side-panel content.
pub(crate) const PANEL_CONTENT_MARGIN: i8 = 12;
/// Height of default interactive widgets.
pub(crate) const PANEL_ROW_HEIGHT: f32 = 24.0;
/// Height of panel title rows.
pub(crate) const TITLE_ROW_HEIGHT: f32 = 34.0;
/// Room in a field around its text, which makes it as high as a button.
pub(crate) const FIELD_MARGIN: egui::Margin = egui::Margin {
    left: 7,
    right: 7,
    top: 4,
    bottom: 4,
};
/// Standard icon side.
pub(crate) const ICON_SIZE: f32 = 14.0;
/// Height of the top bar.
pub(crate) const TOP_BAR_HEIGHT: f32 = 44.0;
/// Default width of the Sources panel.
pub(crate) const SOURCES_WIDTH: f32 = 300.0;
/// Narrowest the Sources panel can be dragged.
pub(crate) const SOURCES_MIN_WIDTH: f32 = 220.0;
/// Widest the Sources panel can be dragged.
pub(crate) const SOURCES_MAX_WIDTH: f32 = 440.0;
/// Default width of the Selection panel.
pub(crate) const SELECTION_WIDTH: f32 = 340.0;
/// Narrowest the Selection panel can be dragged.
pub(crate) const SELECTION_MIN_WIDTH: f32 = 240.0;
/// Widest the Selection panel can be dragged.
pub(crate) const SELECTION_MAX_WIDTH: f32 = 480.0;
/// Default height of the timeline.
pub(crate) const TIMELINE_HEIGHT: f32 = 136.0;
/// What the timeline needs with a recording open: its playback row too.
pub(crate) const TIMELINE_REPLAY_HEIGHT: f32 = 190.0;
/// Lowest the timeline can be dragged.
pub(crate) const TIMELINE_MIN_HEIGHT: f32 = 120.0;
/// Tallest the timeline can be dragged.
pub(crate) const TIMELINE_MAX_HEIGHT: f32 = 480.0;
/// Smallest central area the window keeps when every panel is shown at its
/// default size.
const WORKSPACE_MIN_SIZE: egui::Vec2 = egui::vec2(320.0, 240.0);
/// Smallest the window can be made: every region at its default size plus
/// [`WORKSPACE_MIN_SIZE`], so no panel is ever squeezed out of view.
pub(crate) const MIN_WINDOW_SIZE: egui::Vec2 = egui::vec2(
    SOURCES_WIDTH + SELECTION_WIDTH + SHEET_GAP + WORKSPACE_MIN_SIZE.x,
    TOP_BAR_HEIGHT + SHEET_GAP + TIMELINE_REPLAY_HEIGHT + WORKSPACE_MIN_SIZE.y,
);
