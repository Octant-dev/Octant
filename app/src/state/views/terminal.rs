//! # Terminal View
//!
//! Defines [`TerminalView`], the state of the terminal's view in the dock.
//! It holds nothing: what the terminal shows (its source, lines, mode and
//! pause) is the model, [`crate::state::Terminal`], which the state keeps
//! together with the view (one view at most, present exactly while the model
//! is open). A workspace never saves it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/terminal.rs` | State | Arturo de los Rios | 2026-11-30 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TerminalView`] | struct | the terminal's view; no fields |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `serde` |
//! | Used by | [`super::ViewKind`] (its `Terminal` variant) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use serde::{Deserialize, Serialize};

/// The state of the terminal's view: none, the model has it all.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct TerminalView;
