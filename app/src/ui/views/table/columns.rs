//! # Table Columns
//!
//! How wide the columns of a table are: wide enough for their name, their unit
//! and the longest value they have shown, so that nothing in a column is cut or
//! reaches into the one beside it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/table/columns.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Need`] | struct | what one column needs for its name and its values |
//! | [`fit`] | fn | whether all columns have what they need in the room there is |
//! | [`widths`] | fn | the width of each column in the room there is |
//! | [`PAD`] | const | space between a cell's text and its edge |
//! | [`MIN_COLUMN`], [`MAX_COLUMN`] | const | the narrowest and the widest a column asks to be |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | nothing: plain numbers |
//! | Used by | [`super`] |
//!
//! ## Design
//!
//! With room to spare the columns are equally wide, except one whose name or
//! values need more. With a little too few points the widest names are cut
//! short, by at most a fifth, so that all columns stay in view; a value is never
//! cut for that. When this is not enough either, every column has all it needs
//! and the table scrolls sideways.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// Space between a cell's text and its edge.
pub(super) const PAD: f32 = 8.0;
/// The narrowest a channel's column is.
pub(super) const MIN_COLUMN: f32 = 72.0;
/// The widest a column asks to be: a longer name or text is cut.
pub(super) const MAX_COLUMN: f32 = 260.0;
/// The least share of the room it needs that a name keeps.
const KEPT: f32 = 0.8;

/// What a column needs, in points, the space around its texts included.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Need {
    /// For its whole name and its values.
    full: f32,
    /// For its values and most of its name.
    least: f32,
}

impl Need {
    /// The need of a column whose name (or unit, if that is wider) is `name`
    /// wide, and whose widest value is `value` wide.
    pub(super) fn new(name: f32, value: f32) -> Self {
        let value = (value + 2.0 * PAD).clamp(MIN_COLUMN, MAX_COLUMN);
        let full = (name + 2.0 * PAD).clamp(value, MAX_COLUMN);
        Self {
            full,
            least: value.max(KEPT * full),
        }
    }

    /// The width of the column where the columns are levelled at `level`: at
    /// least its full need when all have `spare` room, else at most that.
    fn at(self, level: f32, spare: bool) -> f32 {
        if spare {
            self.full.max(level)
        } else {
            level.clamp(self.least, self.full)
        }
    }
}

/// Whether columns with these `needs` have all they need in `room` points.
pub(super) fn fit(needs: &[Need], room: f32) -> bool {
    needs.iter().map(|need| need.full).sum::<f32>() <= room
}

/// Returns the width of each column with these `needs` in `room` points. They
/// fill the room, or, where they do not fit, are as wide as each needs.
pub(super) fn widths(needs: &[Need], room: f32) -> Vec<f32> {
    let total = |width: &dyn Fn(&Need) -> f32| needs.iter().map(width).sum::<f32>();
    if total(&|need| need.least) > room {
        return needs.iter().map(|need| need.full).collect();
    }
    let spare = fit(needs, room);
    // The level at which they fill the room, found by halving.
    let (mut low, mut high) = (0.0, room);
    for _ in 0..32 {
        let level = f32::midpoint(low, high);
        if total(&|need| need.at(level, spare)) > room {
            high = level;
        } else {
            low = level;
        }
    }
    needs.iter().map(|need| need.at(low, spare)).collect()
}
