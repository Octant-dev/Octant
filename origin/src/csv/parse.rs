//! # The Rows of a CSV File
//!
//! Reads the rows into times and typed columns, on every core.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/parse.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `parse` | fn | the rows of a body, on one thread or split over several |
//! | `Parsed`, `ParsedColumn` | struct | the times, the columns, and the rows and cells that did not parse |
//!
//! ## Design
//!
//! A column lists the rows that have a value only from its first empty cell on: a
//! full column has no list, and its channel takes the times of every row as they
//! are.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `layout.rs`, `text.rs`, `values.rs`; `std::thread` |
//! | Used by | [`super::import`], `channels.rs` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::layout::Layout;
use super::text::rows;
use super::values::Values;
use crate::Timestamp;

/// The rows read from a piece of the file, or from all of it.
#[derive(Debug)]
pub(super) struct Parsed {
    /// The time of every row that has one.
    pub(super) times: Vec<Timestamp>,
    /// The value columns, in the layout's order.
    pub(super) columns: Vec<ParsedColumn>,
    /// Rows left out because their time did not parse.
    pub(super) skipped_rows: usize,
    /// Cells that did not parse as their column's kind.
    pub(super) bad_cells: usize,
}

/// One value column of [`Parsed`] rows: its values and the rows that have one.
#[derive(Debug)]
pub(super) struct ParsedColumn {
    /// The values.
    pub(super) values: Values,
    /// The row of every value; `None` while every row has one.
    pub(super) rows: Option<Vec<usize>>,
}

/// Parses the rows of `body` on up to `threads` threads (`0` for every core),
/// or on this one when it is shorter than `split_from` bytes.
pub(super) fn parse(body: &str, layout: &Layout, threads: usize, split_from: usize) -> Parsed {
    let threads = match threads {
        0 => std::thread::available_parallelism().map_or(1, usize::from),
        threads => threads,
    };
    if threads == 1 || body.len() < split_from {
        return Parsed::read(body, layout);
    }
    std::thread::scope(|scope| {
        let workers: Vec<_> = pieces(body, threads)
            .into_iter()
            .map(|piece| scope.spawn(|| Parsed::read(piece, layout)))
            .collect();
        let mut parsed = Parsed::new(layout);
        for worker in workers {
            match worker.join() {
                Ok(piece) => parsed.append(piece),
                Err(panic) => std::panic::resume_unwind(panic),
            }
        }
        parsed
    })
}

/// Splits `body` at line ends into about `count` pieces of the same length.
fn pieces(body: &str, count: usize) -> Vec<&str> {
    let length = body.len() / count;
    let mut pieces = Vec::with_capacity(count);
    let mut rest = body;
    while !rest.is_empty() {
        // Found in bytes: a newline is one ASCII byte, so what follows it is
        // the start of a character, wherever the search began.
        let tail = rest.as_bytes().get(length..).unwrap_or_default();
        let newline = tail.iter().position(|&byte| byte == b'\n');
        let end = newline.map_or(rest.len(), |offset| length + offset + 1);
        let (piece, after) = rest.split_at(end);
        pieces.push(piece);
        rest = after;
    }
    pieces
}

impl Parsed {
    /// No rows.
    fn new(layout: &Layout) -> Self {
        let columns = layout.columns.iter().map(|column| ParsedColumn {
            values: Values::new(column.kind),
            rows: None,
        });
        Self {
            times: Vec::new(),
            columns: columns.collect(),
            skipped_rows: 0,
            bad_cells: 0,
        }
    }

    /// Reads the rows of `text`, which is whole lines.
    fn read(text: &str, layout: &Layout) -> Self {
        let mut parsed = Self::new(layout);
        let dialect = layout.dialect;
        let mut fields = Vec::new();
        for line in rows(text) {
            dialect.split(line, &mut fields);
            let Some(time) = layout.times.read(dialect, &fields) else {
                parsed.skipped_rows += 1;
                continue;
            };
            let row = parsed.times.len();
            parsed.times.push(time);
            for (parsed_column, column) in parsed.columns.iter_mut().zip(&layout.columns) {
                // A short row has no cell here, which is as an empty one.
                let field = fields.get(column.position).map_or("", |field| field);
                let cell = dialect.cell(field);
                let has_value = !cell.is_empty() && parsed_column.values.push(&cell);
                parsed_column.mark(row, has_value);
                parsed.bad_cells += usize::from(!has_value && !cell.is_empty());
            }
        }
        parsed
    }

    /// Appends the rows of the `next` piece of the file.
    fn append(&mut self, next: Self) {
        let before = self.times.len();
        let all = before + next.times.len();
        self.times.extend(next.times);
        self.skipped_rows += next.skipped_rows;
        self.bad_cells += next.bad_cells;
        for (column, next) in self.columns.iter_mut().zip(next.columns) {
            if column.rows.is_some() || next.rows.is_some() {
                let rows = column.rows.get_or_insert_with(|| (0..before).collect());
                match next.rows {
                    Some(next) => rows.extend(next.into_iter().map(|row| before + row)),
                    None => rows.extend(before..all),
                }
            }
            column.values.append(next.values);
        }
    }
}

impl ParsedColumn {
    /// Notes whether `row`, the next one, has a value. The rows are listed from
    /// the first one without.
    fn mark(&mut self, row: usize, has_value: bool) {
        match (&mut self.rows, has_value) {
            (Some(rows), true) => rows.push(row),
            (None, false) => self.rows = Some((0..row).collect()),
            (Some(_), false) | (None, true) => {}
        }
    }
}
