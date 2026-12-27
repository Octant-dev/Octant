//! # What a Test Sees of a Table
//!
//! What the last frame drew of a table, kept for the tests of the app.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/seen.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Painted`], [`PAINTED`] | struct, static | the rows drawn: their texts, colors and places |
//! | [`Headed`], [`HEADED`] | struct, static | the headers drawn |
//! | [`BUILT`] | static | how many rows each frame built |
//! | [`clear`], [`row`], [`value`] | fn | forget the frame before; note a row, and a value in it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`RowKey`] |
//! | Used by | [`super`] and its parts; `app/src/tests/table.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use octant_origin::table::RowKey;
use std::cell::RefCell;

/// A row as it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Painted {
    /// The row's key.
    pub(crate) key: RowKey,
    /// The time column's text.
    pub(crate) time: String,
    /// The text and colour of each column's cell, `None` where it is empty.
    pub(crate) cells: Vec<Option<(String, egui::Color32)>>,
    /// The left edge of each of those texts, and whether it was cut.
    pub(crate) starts: Vec<Option<(f32, bool)>>,
    /// Whether it is the marked row.
    pub(crate) marked: bool,
    /// Whether it is selected.
    pub(crate) selected: bool,
}

/// A column's header as it was drawn.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Headed {
    /// Its name and unit.
    pub(crate) name: String,
    /// Its whole width, whether all of it is in sight or not.
    pub(crate) cell: egui::Rect,
    /// Where the letters of its name are.
    pub(crate) text: egui::Rect,
    /// Whether the name was cut.
    pub(crate) cut: bool,
}

thread_local! {
    /// The rows the last frame drew.
    pub(crate) static PAINTED: RefCell<Vec<Painted>> = const { RefCell::new(Vec::new()) };
    /// The headers it drew.
    pub(crate) static HEADED: RefCell<Vec<Headed>> = const { RefCell::new(Vec::new()) };
    /// How many rows each frame built.
    pub(crate) static BUILT: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Forgets the rows and the headers of the frame before.
pub(super) fn clear() {
    PAINTED.with(|painted| painted.borrow_mut().clear());
    HEADED.with(|headed| headed.borrow_mut().clear());
}

/// Notes the row `key` at `time`, with no value yet in any of its `columns`.
pub(super) fn row(key: RowKey, time: &str, columns: usize, (marked, selected): (bool, bool)) {
    let row = Painted {
        key,
        time: time.to_owned(),
        cells: vec![None; columns],
        starts: vec![None; columns],
        marked,
        selected,
    };
    PAINTED.with(|painted| painted.borrow_mut().push(row));
}

/// Notes the value in the column `index` of the row noted last: its text and
/// color, where it starts, and whether it was cut.
pub(super) fn value(index: usize, (text, color): (&str, egui::Color32), start: (f32, bool)) {
    PAINTED.with(|painted| {
        if let Some(row) = painted.borrow_mut().last_mut() {
            row.cells[index] = Some((text.to_owned(), color));
            row.starts[index] = Some(start);
        }
    });
}
