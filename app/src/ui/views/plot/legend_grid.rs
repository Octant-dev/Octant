//! # Plot Legend Grid
//!
//! Where the entries of a plot's legend go: line by line, in columns that each
//! are as wide as their widest name and value. Values are right-aligned in the
//! room they keep, so nothing moves while they change.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/legend_grid.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Cell`] | struct | what one entry needs: its name's width and its value's |
//! | [`Grid`] | struct | the columns, which entry goes where, and how many did not fit |
//! | [`value_room`] | fn | the characters a value gets room for, in steps |
//! | [`NAME_AT`], [`VALUE_GAP`], [`MORE`] | const | the distances inside an entry; the room of the `+n more` text |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | nothing |
//! | Used by | [`super::overlay`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

/// Gap between two columns.
pub(super) const GAP: f32 = 24.0;
/// Room for the `+n more` of a legend that does not fit.
pub(super) const MORE: f32 = 56.0;
/// Where an entry's name starts, after its marker.
pub(super) const NAME_AT: f32 = 18.0;
/// Gap between an entry's name and its value.
pub(super) const VALUE_GAP: f32 = 7.0;
/// A value's room grows by this many characters at a time, so that a number
/// gaining a digit or a sign seldom moves a column.
const SLOT_STEP: usize = 4;
/// The fewest: `no data` always fits.
const SLOT_LEAST: usize = 8;
/// The most characters a value keeps room for: a longer one is cut.
const SLOT_MOST: usize = 24;

/// What one legend entry needs.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Cell {
    /// Width of its name; 0 when names are off.
    pub(super) name: f32,
    /// Width kept for its value; 0 when it shows none.
    pub(super) value: f32,
}

/// Where the entries of a legend go: row by row, in columns that each are as
/// wide as their widest name and value.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Grid {
    /// Each column's left edge, from the legend's, and its width.
    columns: Vec<(f32, f32)>,
    /// How many entries are shown: the first ones.
    pub(super) shown: usize,
    /// How many are not.
    pub(super) hidden: usize,
    /// How many lines it takes.
    pub(super) lines: usize,
}

impl Grid {
    /// Lays `cells` out in `width`, in as many columns as fit and at most
    /// `max_lines` lines. The last line of a legend that does not fit keeps
    /// room for the text that says so.
    pub(super) fn new(cells: &[Cell], width: f32, max_lines: usize) -> Self {
        if cells.is_empty() {
            return Self::default();
        }
        let max_lines = max_lines.max(1);
        let columns_of = |count: usize| {
            let shown = &cells[..cells.len().min(count * max_lines)];
            let mut left = 0.0;
            (0..count)
                .map(|column| {
                    let of = shown.iter().skip(column).step_by(count);
                    let (name, value) = of.fold((0.0_f32, 0.0_f32), |(name, value), cell| {
                        (name.max(cell.name), value.max(cell.value))
                    });
                    let gap = if name > 0.0 && value > 0.0 {
                        VALUE_GAP
                    } else {
                        0.0
                    };
                    let wide = NAME_AT + name + gap + value;
                    let at = left;
                    left += wide + GAP;
                    (at, wide)
                })
                .collect::<Vec<_>>()
        };
        let end = |columns: &[(f32, f32)]| columns.last().map_or(0.0, |(at, wide)| at + wide);
        // Even a column of markers alone takes room: a few dozen at most.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let most = ((width + GAP) / (NAME_AT + GAP)).max(1.0) as usize;
        let mut columns = (2..=cells.len().min(most))
            .rev()
            .map(columns_of)
            .find(|columns| end(columns) <= width)
            .unwrap_or_else(|| columns_of(1));
        if let [only] = columns.as_mut_slice() {
            // On a single line the text beside it needs its room as well.
            let beside = if max_lines == 1 && cells.len() > 1 {
                MORE + GAP / 2.0
            } else {
                0.0
            };
            only.1 = only.1.min((width - beside).max(0.0));
        }
        let mut shown = cells.len().min(columns.len() * max_lines);
        if shown < cells.len() && shown > 1 && end(&columns) + GAP + MORE > width {
            shown -= 1;
        }
        Self {
            shown,
            hidden: cells.len() - shown,
            lines: cells.len().div_ceil(columns.len()).min(max_lines),
            columns,
        }
    }

    /// Returns the line, the left edge and the width of the entry `index`.
    pub(super) fn cell(&self, index: usize) -> (usize, f32, f32) {
        let count = self.columns.len().max(1);
        let (left, width) = self.columns.get(index % count).copied().unwrap_or_default();
        (index / count, left, width)
    }

    /// Returns the line and the left edge of the `+n more` text, in a legend
    /// `width` wide.
    pub(super) fn more(&self, width: f32) -> (usize, f32) {
        let last = self.lines.saturating_sub(1);
        let (line, left, _) = self.cell(self.shown);
        let left = if line == last {
            left
        } else {
            self.columns
                .last()
                .map_or(0.0, |(at, wide)| at + wide + GAP)
        };
        (last, left.min((width - MORE).max(0.0)))
    }
}

/// Returns the characters to give `value` room for: its own, rounded up.
pub(super) fn value_room(value: &str) -> usize {
    let needed = value.chars().count().next_multiple_of(SLOT_STEP);
    needed.clamp(SLOT_LEAST, SLOT_MOST)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Cells of the given name widths, each with a value 50 wide.
    fn cells(names: &[f32]) -> Vec<Cell> {
        names
            .iter()
            .map(|name| Cell {
                name: *name,
                value: 50.0,
            })
            .collect()
    }

    #[test]
    fn entries_of_a_column_share_its_left_edge_and_width() {
        // Two columns: 18 + 100 + 7 + 50 and 18 + 80 + 7 + 50, and a gap.
        let grid = Grid::new(&cells(&[60.0, 80.0, 100.0, 30.0]), 360.0, 9);
        assert_eq!(grid.columns, [(0.0, 175.0), (199.0, 155.0)]);
        assert_eq!((grid.lines, grid.shown, grid.hidden), (2, 4, 0));
        assert_eq!(grid.cell(0), (0, 0.0, 175.0));
        assert_eq!(grid.cell(3), (1, 199.0, 155.0));
    }

    #[test]
    fn a_legend_that_does_not_fit_counts_the_rest_and_keeps_room_to_say_so() {
        let grid = Grid::new(&cells(&[80.0; 9]), 340.0, 2);
        // Two columns of two lines, one cell given up for the text.
        assert_eq!((grid.lines, grid.shown, grid.hidden), (2, 3, 6));
        assert_eq!(grid.more(340.0), (1, 179.0));
        // With room beside the last column nothing is given up.
        let grid = Grid::new(&cells(&[80.0; 9]), 420.0, 2);
        assert_eq!((grid.shown, grid.hidden), (4, 5));
        assert_eq!(grid.more(420.0), (1, 358.0));
    }

    #[test]
    fn the_only_entry_of_a_narrow_legend_leaves_room_to_count_the_rest() {
        for width in [120.0, 200.0, 240.0] {
            let grid = Grid::new(&cells(&[160.0; 6]), width, 1);
            assert_eq!((grid.shown, grid.hidden), (1, 5));
            let (_, left, wide) = grid.cell(0);
            let (line, more) = grid.more(width);
            assert_eq!(line, 0);
            assert!(left + wide + 10.0 <= more, "{width}: {grid:?}");
            assert!(more + MORE <= width + 0.01, "{width}: {grid:?}");
        }
        // Alone it has the whole line.
        let grid = Grid::new(&cells(&[160.0]), 200.0, 1);
        assert_eq!(grid.cell(0), (0, 0.0, 200.0));
    }

    #[test]
    fn a_name_wider_than_the_legend_gets_a_line_and_is_cut_there() {
        let grid = Grid::new(&cells(&[900.0, 20.0]), 200.0, 5);
        assert_eq!(grid.columns, [(0.0, 200.0)]);
        assert_eq!(grid.lines, 2);
        assert_eq!(Grid::new(&[], 200.0, 5), Grid::default());
    }

    #[test]
    fn a_value_has_room_for_a_digit_more_and_never_too_much() {
        assert_eq!(value_room("0.5"), 8);
        assert_eq!(value_room("9.500 deg"), 12);
        assert_eq!(value_room("-1000.25 deg"), 12);
        assert_eq!(value_room(&"x".repeat(99)), SLOT_MOST);
    }
}
