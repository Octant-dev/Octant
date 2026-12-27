//! # CSV Import
//!
//! Reads a delimited text recording into channels: finds the delimiter, the
//! header, the time column and its format, infers each column's value type,
//! and parses the rows on every available core.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv.rs` | Core | Arturo de los Rios | 2026-11-08 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`import`] | fn | parses CSV bytes into a [`CsvImport`] |
//! | [`export`], [`ExportError`], [`ExportOutcome`], [`TIME_HEADER`] | fn, enum, struct, const | writes channels as CSV that [`import`] reads back, in [`csv::exporting`](self::exporting) |
//! | [`CsvOptions`] | struct | id prefix for the channels, worker count |
//! | [`CsvImport`] | struct | the channels, row counts, the detected time column and format |
//! | [`TimeFormat`], [`TimeUnit`] | enum | how the time column was read |
//! | [`CsvError`] | enum | why nothing could be imported |
//! | [`parse_iso8601`] | fn | `2026-11-08T14:03:22.125Z` to a [`Timestamp`](crate::Timestamp) |
//! | `text`, `iso8601`, `times` | modules | the bytes as text, lines and cells; dates and times; the time column |
//! | `layout`, `values`, `parse`, `channels` | modules | what each column holds; its values; the rows on every core; the channels |
//! | `checks` | module | `check_split`, only in a test or `--cfg fuzzing` build (cargo-fuzz sets it): that a split import is the serial one |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] and its parts, [`crate::naming`], [`crate::column`]; `std::thread` |
//! | Used by | the app's file loader (`app/src/files.rs`) and `app/src/state/source.rs`; the parser property tests |
//!
//! ## Inference
//!
//! | Question | Rule |
//! |---|---|
//! | Delimiter | the most frequent of `,` `;` tab in the header line, outside double quotes; on a tie the first of `,` `;` tab |
//! | Encoding | UTF-8, a byte that is not UTF-8 being read as Windows-1252 (`°` in a file saved by Excel); UTF-16 when the file starts with its byte-order mark |
//! | Decimal comma | with a `;` or tab delimiter, a number written `1,25` reads as 1.25 |
//! | Header | the first line that is neither empty nor a `#` comment |
//! | Time column | the first header that is a time and nothing else (`time_ms`, `Date Time`, `Timestamp (UTC)`); else the first that is `t` (`t [s]`); else the first with such a word in it (`Elapsed Time`, `cpu_time`); else the first with a word made with one (`uptime`); else the first column |
//! | Time unit | a unit at the end of the header (`time_ms`, `t [us]`, `Time (seconds)`, `TimeUS`); otherwise integers are read by magnitude (≥ 10¹⁷ ns, ≥ 10¹⁴ µs, ≥ 10¹¹ ms, else s) and decimals as seconds; text as ISO 8601, with real dates and offsets up to `±23:59` |
//! | Value type | over the non-empty cells of the first 2 000 rows: all `true`/`false` (any case) → boolean, all integers → integer, integers and other numbers → float, otherwise text; a column stays boolean or numeric while at most one cell in 20 is unreadable; a column empty in all those rows is typed from the cells in the 2 000 rows that start at its first non-empty cell, reading at most 16 MiB past the first 2 000 rows, and is float when it has none there; a text column with at most 64 distinct values and at least twice as many values as distinct ones becomes a state channel |
//! | Unit | a trailing `[unit]` or `(unit)` in a header, such as `pressure [bar]` |
//!
//! Numbers are read with an exact decimal-to-nanosecond conversion, so
//! `1730000000.000000001` keeps its last nanosecond. A numeric time is an
//! optional sign, digits and an optional point with digits, or a number with
//! an exponent, inside the range of a [`Timestamp`](crate::Timestamp); any
//! other time cell skips its row. Empty cells are missing samples, not zeros. A cell that does not parse as its column's type is
//! counted in [`CsvImport::bad_cells`] and treated as missing; an integer
//! column that meets a decimal is widened to float.
//!
//! ## Parallel parsing
//!
//! ```mermaid
//! flowchart LR
//!     bytes["bytes"] --> head["header and<br/>2 000-row sample"]
//!     head --> split["split at line ends<br/>one chunk per core"]
//!     split --> workers["workers: times and<br/>typed columns"]
//!     workers --> merge["concatenate in order<br/>widen int → float"]
//!     merge --> channels["channels<br/>one time column for the same times"]
//! ```
//!
//! Quoted fields are supported, but a quoted field may not contain a line
//! break: chunks are split at line ends.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod channels;
#[cfg(any(test, fuzzing))]
mod checks;
pub mod exporting;
mod iso8601;
mod layout;
mod parse;
#[cfg(test)]
#[allow(
    clippy::format_push_string,
    reason = "test data is built by formatting"
)]
mod tests;
mod text;
mod times;
mod values;

#[cfg(any(test, fuzzing))]
#[doc(hidden)]
pub use checks::check_split;
pub use exporting::{export, ExportError, ExportOutcome, TIME_HEADER};
pub use iso8601::parse_iso8601;
pub use times::TimeFormat;

pub use crate::time::TimeUnit;
use crate::Channel;
use layout::Layout;
use std::fmt;
use text::Dialect;

/// Inputs smaller than this are parsed on one thread.
const PARALLEL_THRESHOLD: usize = 1 << 20;

/// How to import a file.
#[derive(Clone, Debug)]
pub struct CsvOptions {
    /// First id segment of every channel, such as the file name.
    pub source: String,
    /// Worker threads; `0` uses every available core.
    pub threads: usize,
}

impl CsvOptions {
    /// Options for a source named `source`, using every core.
    #[must_use]
    pub fn new(source: impl Into<String>) -> Self {
        Self {
            source: source.into(),
            threads: 0,
        }
    }

    /// Returns the first id segment the channels get: the source name with
    /// characters that are not allowed in an id replaced.
    #[must_use]
    pub fn source_name(&self) -> String {
        crate::naming::segment(&self.source)
    }
}

/// The result of an import.
#[derive(Debug)]
pub struct CsvImport {
    /// One channel per value column, in column order.
    pub channels: Vec<Channel>,
    /// Data rows with a valid time.
    pub rows: usize,
    /// Data rows skipped because their time did not parse.
    pub skipped_rows: usize,
    /// Cells that did not parse as their column's type.
    pub bad_cells: usize,
    /// Header of the time column, or of both: `Date and Time` when the date and
    /// the time of day are in two columns.
    pub time_column: String,
    /// How the time column was read.
    pub time_format: TimeFormat,
}

/// Why a file could not be imported.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CsvError {
    /// The input has no header line.
    Empty,
    /// The header has only a time column.
    NoValueColumns,
    /// No data row has a time that parses.
    NoRows,
}

impl fmt::Display for CsvError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Empty => formatter.write_str("the file has no header line"),
            Self::NoValueColumns => formatter.write_str("the file has no value columns"),
            Self::NoRows => formatter.write_str("no row has a readable time"),
        }
    }
}

impl std::error::Error for CsvError {}

/// Imports CSV `bytes` as channels named `<source>/<column>`.
///
/// # Errors
///
/// Returns a [`CsvError`] when there is no header, no value column, or no
/// row with a readable time.
///
/// # Examples
///
/// ```
/// use octant_origin::csv::{import, CsvOptions, TimeFormat, TimeUnit};
/// use octant_origin::ValueType;
///
/// let text = "time_ms,pressure [bar],valve\n0,1.5,OPEN\n10,1.75,OPEN\n20,,CLOSED\n30,2,CLOSED\n";
/// let result = import(text.as_bytes(), &CsvOptions::new("run_1")).unwrap();
/// assert_eq!(result.time_format, TimeFormat::Number(TimeUnit::Milliseconds));
/// let pressure = &result.channels[0];
/// assert_eq!(pressure.id().as_str(), "run_1/pressure");
/// assert_eq!(pressure.unit(), Some("bar"));
/// assert_eq!(pressure.len(), 3, "the empty cell is a missing sample");
/// assert_eq!(result.channels[1].value_type(), ValueType::State);
/// ```
pub fn import(bytes: &[u8], options: &CsvOptions) -> Result<CsvImport, CsvError> {
    import_split_from(bytes, options, PARALLEL_THRESHOLD)
}

/// [`import`], splitting a body of at least `split_from` bytes over the worker
/// threads: [`PARALLEL_THRESHOLD`] but for a check, which reaches the split with
/// a small input.
fn import_split_from(
    bytes: &[u8],
    options: &CsvOptions,
    split_from: usize,
) -> Result<CsvImport, CsvError> {
    let text = text::decode(bytes);
    let (header, body) = text::split_header(&text).ok_or(CsvError::Empty)?;
    let dialect = Dialect::of(header);
    let mut headers = Vec::new();
    dialect.split(header, &mut headers);
    let headers: Vec<String> = headers.iter().map(|name| name.trim().to_owned()).collect();
    if headers.len() < 2 {
        return Err(CsvError::NoValueColumns);
    }
    let layout = Layout::of(dialect, &headers, body);
    let mut parsed = parse::parse(body, &layout, options.threads, split_from);
    if layout.times.format == TimeFormat::TimeOfDay {
        times::over_midnights(&mut parsed.times);
    }
    if parsed.times.is_empty() {
        return Err(CsvError::NoRows);
    }
    Ok(CsvImport {
        rows: parsed.times.len(),
        skipped_rows: parsed.skipped_rows,
        bad_cells: parsed.bad_cells,
        time_column: layout.times.name(&headers),
        time_format: layout.times.format,
        channels: channels::channels(&options.source_name(), &headers, &layout.columns, parsed),
    })
}
