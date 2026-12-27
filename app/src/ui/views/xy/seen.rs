//! # XY View: What a Test Sees
//!
//! What the last frame of an XY view drew, kept for the tests to look at.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/seen.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`SHOWN`], [`Shown`] | static, struct | the values at the edges, and the pairs of each Y |
//! | [`LINES`], [`Along`] | static, enum | the limit lines |
//! | [`HOVERED`], [`Hovered`] | static, struct | what the pointer was over |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std::cell` |
//! | Used by | [`super`] and its parts write it; `app/src/tests/` reads it |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pairs::{Computed, Fit};
use eframe::egui;
use octant_origin::LimitLevel;
use std::cell::RefCell;

/// Which axis a limit line crosses.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Along {
    /// A vertical line at an X value.
    X,
    /// A horizontal line at a Y value.
    Y,
}

// What a test sees of the last frame.
thread_local! {
    pub(crate) static LINES: RefCell<Vec<(Along, f64, LimitLevel)>> =
        const { RefCell::new(Vec::new()) };
    pub(crate) static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    pub(crate) static HOVERED: RefCell<Option<Hovered>> = const { RefCell::new(None) };
}

/// Forgets the frame before.
pub(super) fn begin() {
    LINES.with(|lines| lines.borrow_mut().clear());
    SHOWN.with(|shown| *shown.borrow_mut() = None);
    HOVERED.with(|hovered| *hovered.borrow_mut() = None);
}

/// Keeps a limit line at `value`, across X or along Y.
pub(super) fn line(is_x: bool, value: f64, level: LimitLevel) {
    let along = if is_x { Along::X } else { Along::Y };
    LINES.with(|lines| lines.borrow_mut().push((along, value, level)));
}

/// Keeps what the pointer is over.
pub(super) fn hovered(what: Hovered) {
    HOVERED.with(|hovered| *hovered.borrow_mut() = Some(what));
}

/// Keeps `computed`, drawn in `rect` with `pictures` in these colors.
pub(super) fn shown(computed: &Computed, pictures: Vec<egui::Color32>, rect: egui::Rect) {
    let columns = computed.columns.iter();
    let grid = columns.clone().next().map(|column| &column.density);
    let drawn = Shown {
        fit: computed.fit,
        columns: columns
            .map(|column| {
                let points = column.points.is_some();
                (column.pairs, column.counted(), column.off_grid, points)
            })
            .collect(),
        grid: grid.map_or((0, 0), |grid| (grid.width, grid.height)),
        pictures,
        rect,
    };
    SHOWN.with(|shown| *shown.borrow_mut() = Some(drawn));
}

/// What the last frame drew.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    /// The values at the edges.
    pub(crate) fit: Fit,
    /// For each Y: its pairs, how many were counted in the grid and how many
    /// are in no cell, and whether it was drawn as points.
    pub(crate) columns: Vec<(u64, u64, u64, bool)>,
    /// How big the grid was.
    pub(crate) grid: (usize, usize),
    /// The colors of the pictures of the densities.
    pub(crate) pictures: Vec<egui::Color32>,
    /// The area the values were laid over.
    pub(crate) rect: egui::Rect,
}

/// What the pointer was over.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Hovered {
    /// The X value.
    pub(crate) x: f64,
    /// The Y value.
    pub(crate) y: f64,
    /// The time text, for a point; `None` for a cell of a density.
    pub(crate) time: Option<String>,
    /// The pairs in the cell, for a density.
    pub(crate) count: Option<u32>,
}
