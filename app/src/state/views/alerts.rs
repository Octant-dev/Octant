//! # Alerts View
//!
//! Defines [`AlertsView`], the state of a list of alerts: which of them it
//! lists. The alerts themselves are the state's ([`crate::state::alerts`]).
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/views/alerts.rs` | State | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`AlertsView`] | struct | whether only the alerts that wait are listed |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `serde` |
//! | Used by | [`super::ViewKind`] (its `Alerts` variant) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use serde::{Deserialize, Serialize};

/// The state of a list of alerts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct AlertsView {
    /// Whether only those that were not acknowledged are listed.
    pub(crate) only_waiting: bool,
}
