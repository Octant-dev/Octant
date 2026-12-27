//! # Readouts: What a Test Sees
//!
//! What the cards of the last frames were drawn like, kept for the tests to
//! look at.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/seen.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`PAINTED`] | static | the title of each card and the color its value was painted in |
//! | [`PLACED`], [`Seen`] | static, type | the title of each card, the layout with its parts, and where the parts of its value were put |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::cell` |
//! | Used by | [`super::draw`] writes it; `app/src/tests/` empties and reads it |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::figure::Placed;
use super::sheet::{Parts, Sheet};
use eframe::egui;
use std::cell::RefCell;

/// What a test sees of a card: its title, the layout with its parts, and where
/// the parts of its value were put.
pub(crate) type Seen = (String, (Sheet, Parts), Placed);

thread_local! {
    pub(crate) static PAINTED: RefCell<Vec<(String, egui::Color32)>> =
        const { RefCell::new(Vec::new()) };
    pub(crate) static PLACED: RefCell<Vec<Seen>> = const { RefCell::new(Vec::new()) };
}

/// Keeps the `color` the value of the card titled `label` is painted in.
pub(super) fn painted(label: &str, color: egui::Color32) {
    PAINTED.with(|all| all.borrow_mut().push((label.to_owned(), color)));
}

/// Keeps where the parts of the card titled `label` and of its value are.
pub(super) fn placed(label: &str, sheet: (Sheet, Parts), placed: Placed) {
    PLACED.with(|all| all.borrow_mut().push((label.to_owned(), sheet, placed)));
}
