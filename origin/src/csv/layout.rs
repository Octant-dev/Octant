//! # The Layout of a CSV File
//!
//! What each column of the file is, told from the headers and the first rows.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/layout.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `Layout` | struct | the dialect, where the times are, and the value columns |
//! | `ValueColumn` | struct | a value column: its position and its kind |
//!
//! ## Design
//!
//! The cells are counted, not kept: a wide file costs a few numbers for each
//! column, whatever its first rows hold.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `text.rs`, `times.rs`, `values.rs` |
//! | Used by | [`super::import`], `parse.rs`, `channels.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::text::{rows, Dialect};
use super::times::Times;
use super::values::{Kind, Tally};

/// Rows looked at to tell what each column holds.
const SAMPLE_ROWS: usize = 2_000;

/// The most bytes of lines read past the sample to type a column that is empty
/// in the whole sample. The scan runs on one thread before the parallel parse,
/// so it is bounded: a column empty for longer than this (an unused optional
/// column) is float, and a later cell it cannot read is a bad cell.
const LATE_TYPING_BYTES: usize = 16 * 1024 * 1024;

/// What the workers need to know about the file.
#[derive(Debug)]
pub(super) struct Layout {
    /// How the rows are written.
    pub(super) dialect: Dialect,
    /// Where the times are, and how they are written.
    pub(super) times: Times,
    /// Every other column.
    pub(super) columns: Vec<ValueColumn>,
}

/// A column of values.
#[derive(Clone, Copy, Debug)]
pub(super) struct ValueColumn {
    /// Its position in a row.
    pub(super) position: usize,
    /// What it holds.
    pub(super) kind: Kind,
}

/// A column of values whose kind is being told from its cells.
struct Candidate {
    /// Its position in a row.
    position: usize,
    /// What its cells read as.
    tally: Tally,
    /// The rows looked at past the sample, from its first cell that is not
    /// empty on.
    late_rows: usize,
}

impl Layout {
    /// Returns the layout of the file with these column `headers`, from the
    /// first rows of its `body`.
    pub(super) fn of(dialect: Dialect, headers: &[String], body: &str) -> Self {
        let times = Times::of(headers, &first_cells(dialect, headers.len(), body));
        let mut columns: Vec<Candidate> = (0..headers.len())
            .filter(|position| !times.holds(*position))
            .map(|position| Candidate {
                position,
                tally: Tally::default(),
                late_rows: 0,
            })
            .collect();
        let mut rows = rows(body);
        let mut fields = Vec::new();
        for line in rows.by_ref().take(SAMPLE_ROWS) {
            dialect.split(line, &mut fields);
            for column in &mut columns {
                if let Some(field) = fields.get(column.position) {
                    column.tally.add(&dialect.cell(field));
                }
            }
        }
        look_further(&mut columns, rows, dialect);
        Self {
            dialect,
            times,
            columns: columns
                .into_iter()
                .map(|column| ValueColumn {
                    position: column.position,
                    kind: column.tally.kind(),
                })
                .collect(),
        }
    }
}

/// Returns the first cell that is not empty of each of the first `count`
/// columns, among the sample; empty for a column that has none.
fn first_cells(dialect: Dialect, count: usize, body: &str) -> Vec<String> {
    let mut firsts = vec![String::new(); count];
    let mut fields = Vec::new();
    for line in rows(body).take(SAMPLE_ROWS) {
        dialect.split(line, &mut fields);
        for (first, field) in firsts.iter_mut().zip(&fields) {
            if first.is_empty() {
                *first = dialect.cell(field).into_owned();
            }
        }
        if firsts.iter().all(|first| !first.is_empty()) {
            break;
        }
    }
    firsts
}

/// Tells the columns that are empty in the whole sample from the `rows` after
/// it: each from the [`SAMPLE_ROWS`] rows that start at its first cell that is
/// not empty. It ends when there is no such column left, at the end of the
/// file, or after [`LATE_TYPING_BYTES`] of lines.
fn look_further<'a>(
    columns: &mut [Candidate],
    rows: impl Iterator<Item = &'a str>,
    dialect: Dialect,
) {
    let empty = columns.iter_mut().filter(|column| column.tally.is_empty());
    let mut late: Vec<&mut Candidate> = empty.collect();
    let mut fields = Vec::new();
    let mut read = 0;
    for line in rows {
        read += line.len() + 1;
        if late.is_empty() || read > LATE_TYPING_BYTES {
            break;
        }
        dialect.split(line, &mut fields);
        late.retain_mut(|column| {
            if let Some(field) = fields.get(column.position) {
                column.tally.add(&dialect.cell(field));
            }
            column.late_rows += usize::from(!column.tally.is_empty());
            column.late_rows < SAMPLE_ROWS
        });
    }
}
