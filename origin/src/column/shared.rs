//! # Shared Columns
//!
//! Gives readers of the same data one column of it, so that the channels
//! sampled at the same instants hold their times once.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/column/shared.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `SharedColumns` | struct | columns given out by their values, equal ones once |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Column`] |
//! | Used by | [`crate::csv`], [`crate::ingest::recording`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::Column;

/// Columns that several readers of the same data can share, each held once.
#[derive(Debug)]
pub(crate) struct SharedColumns<T> {
    /// The columns given out, no two of them equal.
    columns: Vec<Column<T>>,
}

impl<T> Default for SharedColumns<T> {
    fn default() -> Self {
        Self {
            columns: Vec::new(),
        }
    }
}

impl<T: Clone + PartialEq> SharedColumns<T> {
    /// Returns a column of `values`: the one given out before for equal values,
    /// if there is one.
    pub(crate) fn column(&mut self, values: Vec<T>) -> Column<T> {
        let same = self.columns.iter().find(|column| column.view() == values);
        if let Some(column) = same {
            return column.clone();
        }
        let column = Column::from_vec(values);
        self.columns.push(column.clone());
        column
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_values_are_one_column_and_other_values_another() {
        let mut shared = SharedColumns::default();
        let first = shared.column(vec![1, 2, 3]);
        let same = shared.column(vec![1, 2, 3]);
        let other = shared.column(vec![1, 2, 4]);
        assert!(first.view().shares_storage(&same.view()));
        assert!(!first.view().shares_storage(&other.view()));
        assert_eq!(other.view().to_vec(), [1, 2, 4]);
    }
}
