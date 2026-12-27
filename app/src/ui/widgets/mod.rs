//! # Widgets
//!
//! Reusable building blocks. Widgets know the [theme](crate::theme) but not
//! the application: they take plain values and return egui responses or new
//! values, never [`AppState`](crate::state::AppState) or intents. This file
//! declares them.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/mod.rs` | UI widgets | Arturo de los Rios | 2026-10-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Icon`] | re-export | the embedded SVG icon catalog |
//! | [`icon`] | module | [`Icon`], pixel-snapped painting |
//! | [`axis`] | module | round tick values and labels for a value axis |
//! | [`button`] | module | bare icon buttons |
//! | [`chrome`] | module | panel inset and title row |
//! | [`color`] | module | the color square and its popover of pale sets and a custom picker |
//! | [`field`] | module | text fields and list boxes, each with a name |
//! | [`mod@line`] | module | one line of text in the room it has: its width, and cut with `…` |
//! | [`logo`] | module | Octant's mark, drawn in the active palette |
//! | [`note`] | module | words over a view that is a picture |
//! | [`popup`] | module | a small form over a panel, for one thing the user pointed at |
//! | [`scale`] | module | the scale of a graph of live data, which holds still as long as it can |
//! | [`scroll`] | module | names for the bars of scroll areas |
//! | [`steady`] | module | room that keeps changing text from moving its neighbors |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::theme`]; `eframe::egui` |
//! | Used by | the modules in [`crate::ui::regions`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod axis;
pub(crate) mod button;
pub(crate) mod chrome;
pub(crate) mod color;
pub(crate) mod field;
pub(crate) mod icon;
pub(crate) mod line;
pub(crate) mod logo;
pub(crate) mod note;
pub(crate) mod popup;
pub(crate) mod scale;
pub(crate) mod scroll;
pub(crate) mod steady;

pub(crate) use icon::Icon;
