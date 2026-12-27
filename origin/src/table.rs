//! # Table Rows
//!
//! The rows of a table of channels, read from any place in time without
//! building the rows before it: one row for each distinct time over the
//! channels, in the order and with the cells the CSV export writes
//! ([`csv::export`](crate::csv::export)), found by binary search in each
//! channel and merged only as far as a caller asks.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/table.rs` | Core | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Merge`] | struct | the columns of a table: channels, each with the offset that puts its times where the views show them |
//! | [`Merge::rows`] | fn | up to a count of rows from a [`RowKey`] on |
//! | [`Merge::first`], [`Merge::last`] | fn | the key of the first and the last row |
//! | [`Merge::previous`], [`Merge::back`] | fn | the key of the row before one, and of the row some rows before one |
//! | [`Merge::at_or_before`] | fn | the key of the last row at or before a time |
//! | [`RowKey`] | struct | where a row is: its time, and which of the rows at that time it is |
//! | [`Row`] | struct | a row's key and its cells |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`] (its time column, as a view), [`Timestamp`] |
//! | Used by | the app's table view (`app/src/ui/views/table.rs`) |
//!
//! ## Design
//!
//! - **Rows.** One for each distinct time. A channel with two samples at one
//!   time has the second in a second row at that time, as in the export: the
//!   `n`th row at a time holds the `n`th sample at that time of each channel
//!   that has one. A [`RowKey`] is the time and `n`.
//! - **Where.** A row is found from its key alone. Each channel is searched
//!   for the first sample at the key's time (`O(log n)`), and the rows are
//!   merged from there, so reading a screenful at any time of any length of
//!   data costs the screenful and one search for each channel. No count of rows
//!   is ever computed, and none is stored.
//! - **Offsets.** A column's times are its channel's plus its offset
//!   (saturating at the ends of [`Timestamp`]), which is how an aligned
//!   source is shown at its aligned time.
//! - **Cells.** A row holds only the cells that exist, as the column and the
//!   index of the sample in its channel.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::{Channel, Timestamp};

/// Where a row is: its time, and which of the rows at that time it is, from 0.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RowKey {
    /// The row's time, in the views' time.
    pub time: Timestamp,
    /// How many rows at `time` come before it.
    pub repeat: u32,
}

impl RowKey {
    /// Returns the key of the first row at `time`.
    #[must_use]
    pub const fn at(time: Timestamp) -> Self {
        Self { time, repeat: 0 }
    }
}

/// One row: its key and the cells it has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    /// Where the row is.
    pub key: RowKey,
    /// The cells it has, by column, in column order: the column and the index
    /// of the sample in the column's channel.
    pub cells: Vec<(usize, usize)>,
}

impl Row {
    /// Returns the index of the sample that `column` has in the row, if any.
    #[must_use]
    pub fn sample(&self, column: usize) -> Option<usize> {
        let place = self.cells.binary_search_by_key(&column, |cell| cell.0);
        place.ok().map(|place| self.cells[place].1)
    }
}

/// The columns of a table: each a channel and the offset of its times.
#[derive(Clone, Debug)]
pub struct Merge<'a> {
    /// The columns, in order.
    columns: Vec<(&'a Channel, i64)>,
}

impl<'a> Merge<'a> {
    /// Returns the table of `columns`: each a channel and the nanoseconds added
    /// to its times to give the times the table shows.
    pub fn new(columns: impl IntoIterator<Item = (&'a Channel, i64)>) -> Self {
        Self {
            columns: columns.into_iter().collect(),
        }
    }

    /// Returns how many columns the table has.
    #[must_use]
    pub fn columns(&self) -> usize {
        self.columns.len()
    }

    /// Returns the time of sample `at` of column `column`, as the table shows it.
    fn time_of(&self, column: usize, at: usize) -> Option<Timestamp> {
        let (channel, offset) = self.columns[column];
        channel.times().get(at).map(|time| shifted(*time, offset))
    }

    /// Returns the index of the first sample of `column` whose time is not
    /// before `time`, and of the first whose time is after it.
    fn bounds(&self, column: usize, time: Timestamp) -> (usize, usize) {
        let (channel, offset) = self.columns[column];
        let times = channel.times();
        (
            times.partition_point(|sample| shifted(*sample, offset) < time),
            times.partition_point(|sample| shifted(*sample, offset) <= time),
        )
    }

    /// Returns the key of the first row, or `None` when no column has a
    /// sample.
    #[must_use]
    pub fn first(&self) -> Option<RowKey> {
        (0..self.columns.len())
            .filter_map(|column| self.time_of(column, 0))
            .min()
            .map(RowKey::at)
    }

    /// Returns the key of the last row, or `None` when no column has a sample.
    #[must_use]
    pub fn last(&self) -> Option<RowKey> {
        let time = (0..self.columns.len())
            .filter_map(|column| {
                let len = self.columns[column].0.len();
                len.checked_sub(1)
                    .and_then(|last| self.time_of(column, last))
            })
            .max()?;
        Some(RowKey {
            time,
            repeat: self.repeats_at(time).saturating_sub(1),
        })
    }

    /// Returns how many rows there are at `time`: the most samples a column
    /// has there.
    fn repeats_at(&self, time: Timestamp) -> u32 {
        (0..self.columns.len())
            .map(|column| {
                let (from, to) = self.bounds(column, time);
                u32::try_from(to - from).unwrap_or(u32::MAX)
            })
            .max()
            .unwrap_or(0)
    }

    /// Returns the key of the row before `key`, or `None` when it is the first
    /// (or when no row is before it).
    #[must_use]
    pub fn previous(&self, key: RowKey) -> Option<RowKey> {
        if key.repeat > 0 {
            return Some(RowKey {
                time: key.time,
                repeat: key.repeat - 1,
            });
        }
        let time = (0..self.columns.len())
            .filter_map(|column| {
                let (before, _) = self.bounds(column, key.time);
                before
                    .checked_sub(1)
                    .and_then(|last| self.time_of(column, last))
            })
            .max()?;
        Some(RowKey {
            time,
            repeat: self.repeats_at(time).saturating_sub(1),
        })
    }

    /// Returns the key of the row `rows` rows before `key`, or of the first
    /// row when there are fewer.
    #[must_use]
    pub fn back(&self, key: RowKey, rows: usize) -> RowKey {
        let mut at = key;
        for _ in 0..rows {
            match self.previous(at) {
                Some(before) => at = before,
                None => break,
            }
        }
        at
    }

    /// Returns the key of the last row whose time is at or before `time`
    /// (its first row at that time), or `None` when every row is after it.
    #[must_use]
    pub fn at_or_before(&self, time: Timestamp) -> Option<RowKey> {
        let found = (0..self.columns.len())
            .filter_map(|column| {
                let (_, after) = self.bounds(column, time);
                after
                    .checked_sub(1)
                    .and_then(|last| self.time_of(column, last))
            })
            .max()?;
        Some(RowKey::at(found))
    }

    /// Returns up to `limit` rows from `from` on, in order: the first is the
    /// first row at or after `from`. Builds only those rows.
    #[must_use]
    pub fn rows(&self, from: RowKey, limit: usize) -> Vec<Row> {
        // The next sample of each column: the first at the key's time that the
        // key's rows before it have not used.
        let mut next: Vec<usize> = (0..self.columns.len())
            .map(|column| {
                let (start, end) = self.bounds(column, from.time);
                start + (from.repeat as usize).min(end - start)
            })
            .collect();
        let mut rows: Vec<Row> = Vec::with_capacity(limit.min(1_024));
        while rows.len() < limit {
            let Some(time) = (0..next.len())
                .filter_map(|column| self.time_of(column, next[column]))
                .min()
            else {
                break;
            };
            let repeat = match rows.last() {
                Some(last) if last.key.time == time => last.key.repeat + 1,
                _ if time == from.time => from.repeat,
                _ => 0,
            };
            let mut cells = Vec::new();
            for (column, at) in next.iter_mut().enumerate() {
                if self.time_of(column, *at) == Some(time) {
                    cells.push((column, *at));
                    *at += 1;
                }
            }
            rows.push(Row {
                key: RowKey { time, repeat },
                cells,
            });
        }
        rows
    }
}

/// Returns `time` moved by `offset` nanoseconds, saturating.
fn shifted(time: Timestamp, offset: i64) -> Timestamp {
    Timestamp::saturating_from_nanos(i128::from(time.as_nanos()) + i128::from(offset))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::csv::export;
    use crate::ChannelId;

    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    fn float(path: &str, samples: &[(i64, f64)]) -> Channel {
        Channel::float(
            ChannelId::parse(path).unwrap(),
            samples.iter().map(|(time, value)| (at(*time), *value)),
        )
    }

    /// Channels with uneven, shared and missing times, and two samples at one time.
    fn channels() -> Vec<Channel> {
        vec![
            float("r/a", &[(0, 1.0), (10, 2.0), (20, 3.0), (30, 4.0)]),
            float("r/b", &[(0, 5.0), (10, 6.0), (20, 7.0), (30, 8.0)]),
            float("r/c", &[(5, 1.5), (10, 2.5), (10, 2.75), (25, 3.5)]),
            float("r/d", &[]),
            float("r/e", &[(30, 9.0), (40, 9.5)]),
        ]
    }

    fn merge(channels: &[Channel]) -> Merge<'_> {
        Merge::new(channels.iter().map(|channel| (channel, 0)))
    }

    /// The export's rows: the time and which cells have text.
    fn exported(channels: &[Channel]) -> Vec<(i64, Vec<bool>)> {
        let refs: Vec<&Channel> = channels.iter().collect();
        let mut out = Vec::new();
        export(&refs, None, &mut out, &mut |_, _| true).unwrap();
        String::from_utf8(out)
            .unwrap()
            .lines()
            .skip(1)
            .map(|line| {
                let mut cells = line.split(',');
                let time = cells.next().unwrap().parse().unwrap();
                (time, cells.map(|cell| !cell.is_empty()).collect())
            })
            .collect()
    }

    fn shown(rows: &[Row], columns: usize) -> Vec<(i64, Vec<bool>)> {
        rows.iter()
            .map(|row| {
                let mut present = vec![false; columns];
                for (column, _) in &row.cells {
                    present[*column] = true;
                }
                (row.key.time.as_nanos(), present)
            })
            .collect()
    }

    #[test]
    fn the_rows_are_the_exports_rows_for_uneven_shared_and_missing_times() {
        let channels = channels();
        let table = merge(&channels);
        let rows = table.rows(table.first().unwrap(), usize::MAX);
        assert_eq!(shown(&rows, channels.len()), exported(&channels));
        // The second sample of c at 10 is a second row, with its repeat counted.
        let ten: Vec<u32> = rows
            .iter()
            .filter(|row| row.key.time == at(10))
            .map(|row| row.key.repeat)
            .collect();
        assert_eq!(ten, [0, 1]);
        // Each cell is the sample of its column at that time, in order.
        let second = rows
            .iter()
            .find(|row| {
                row.key
                    == RowKey {
                        time: at(10),
                        repeat: 1,
                    }
            })
            .unwrap();
        assert_eq!(second.cells, [(2, 2)]);
        assert_eq!((second.sample(2), second.sample(0)), (Some(2), None));
    }

    #[test]
    fn reading_from_any_row_gives_the_rest_of_the_rows() {
        let channels = channels();
        let table = merge(&channels);
        let all = table.rows(table.first().unwrap(), usize::MAX);
        for (index, row) in all.iter().enumerate() {
            assert_eq!(
                table.rows(row.key, usize::MAX),
                all[index..],
                "from {:?}",
                row.key
            );
        }
        // A time between rows starts at the next row; one past the end gives none.
        assert_eq!(table.rows(RowKey::at(at(11)), 1)[0].key, RowKey::at(at(20)));
        assert!(table.rows(RowKey::at(at(41)), 5).is_empty());
        assert!(table.rows(RowKey::at(at(0)), 0).is_empty());
        // A repeat the time does not have starts at the next time.
        assert_eq!(
            table.rows(
                RowKey {
                    time: at(20),
                    repeat: 3
                },
                1
            )[0]
            .key,
            RowKey::at(at(25))
        );
    }

    #[test]
    fn a_limit_builds_that_many_rows_and_no_more() {
        let channels = channels();
        let table = merge(&channels);
        let three = table.rows(RowKey::at(at(0)), 3);
        assert_eq!(three.len(), 3);
        assert_eq!(three[2].key.time, at(10));
    }

    #[test]
    fn stepping_back_from_the_last_row_walks_the_rows_in_reverse() {
        let channels = channels();
        let table = merge(&channels);
        let all = table.rows(table.first().unwrap(), usize::MAX);
        let mut keys = vec![table.last().unwrap()];
        while let Some(before) = table.previous(*keys.last().unwrap()) {
            keys.push(before);
        }
        keys.reverse();
        assert_eq!(keys, all.iter().map(|row| row.key).collect::<Vec<_>>());
        assert_eq!(table.back(table.last().unwrap(), 3), all[all.len() - 4].key);
        assert_eq!(
            table.back(table.last().unwrap(), 1_000),
            table.first().unwrap()
        );
    }

    #[test]
    fn the_first_and_last_rows_and_an_empty_table() {
        let channels = channels();
        let table = merge(&channels);
        assert_eq!(table.first(), Some(RowKey::at(at(0))));
        assert_eq!(table.last(), Some(RowKey::at(at(40))));
        let none = [float("r/x", &[])];
        let empty = merge(&none);
        assert_eq!((empty.first(), empty.last()), (None, None));
        assert!(empty.rows(RowKey::at(at(0)), 10).is_empty());
        assert_eq!(empty.previous(RowKey::at(at(0))), None);
        assert_eq!(Merge::new([]).columns(), 0);
    }

    #[test]
    fn the_row_at_or_before_a_time_is_the_last_one_that_has_begun() {
        let channels = channels();
        let table = merge(&channels);
        assert_eq!(table.at_or_before(at(-1)), None);
        assert_eq!(table.at_or_before(at(0)), Some(RowKey::at(at(0))));
        assert_eq!(table.at_or_before(at(12)), Some(RowKey::at(at(10))));
        assert_eq!(table.at_or_before(at(1_000)), Some(RowKey::at(at(40))));
    }

    #[test]
    fn a_column_shows_its_times_moved_by_its_offset() {
        let a = float("r/a", &[(0, 1.0), (10, 2.0)]);
        let b = float("s/b", &[(0, 5.0), (10, 6.0)]);
        let table = Merge::new([(&a, 0), (&b, 4)]);
        let rows = table.rows(table.first().unwrap(), 10);
        let times: Vec<i64> = rows.iter().map(|row| row.key.time.as_nanos()).collect();
        assert_eq!(times, [0, 4, 10, 14]);
        assert_eq!(rows[1].cells, [(1, 0)]);
        // Reading from a shown time finds the same rows as reading all.
        assert_eq!(table.rows(RowKey::at(at(4)), 10), rows[1..]);
        assert_eq!(table.at_or_before(at(13)), Some(RowKey::at(at(10))));
        // An offset past the end of time saturates instead of wrapping.
        let far = Merge::new([(&a, i64::MAX)]);
        assert_eq!(far.first(), Some(RowKey::at(Timestamp::MAX)));
    }
}
