//! # CSV Export
//!
//! Writes channels to a CSV file that [`import`](super::import) reads back to
//! the same channels: a `time [ns]` column of integer nanoseconds, then one
//! column for each channel headed `label [unit]`, one row for each distinct
//! time, and an empty cell where a channel has no sample. The channels' times
//! are merged in one pass over the samples (never all sorted together), and the
//! rows are written to any [`std::io::Write`], so a worker thread can write a
//! file while the interface runs.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/csv/exporting.rs` | Core | Arturo de los Rios | 2026-11-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`export`] | fn | the channels, optionally over a time range, to a writer, with a progress callback that can cancel |
//! | [`ExportError`] | enum | the writer failed, or the caller cancelled |
//! | [`ExportOutcome`] | struct | the rows and cells written |
//! | [`TIME_HEADER`] | const | the first column's header, `time [ns]` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Channel`], [`crate::DataView`], [`crate::column::Samples`], [`crate::naming`] |
//! | Used by | the app's export worker (`app/src/export.rs`) |
//!
//! ## Design
//!
//! - **Header.** `label [unit]`, or `label` with no unit. If importing the
//!   header would not give back the channel's id segment under the one naming
//!   rule (or would read the label's own brackets as a unit), the header is
//!   the segment, so ids survive a re-import. A header with a comma, a
//!   semicolon, a tab, a quote or a line break, or that starts with a space,
//!   is quoted.
//! - **Values.** A float in Rust's shortest form that reads back exactly,
//!   with the `.0` of a whole number (so a float column stays one, and `-0.0`
//!   keeps its sign; `NaN` and the infinities as `NaN`, `inf`, `-inf`); an integer as it is;
//!   a boolean as `0` or `1`; a state as its label; text as it is, quoted when
//!   it needs it, with a line break written as a space (the importer reads a
//!   row as a line). A boolean or a state comes back as an integer or as text
//!   or a state channel: the file holds no types.
//! - **Rows.** One for each distinct time, in order. A channel with two
//!   samples at one time has its second one in a second row at that time, so
//!   no sample is lost. Channels whose time columns are equal are merged as
//!   one stream, so a recording of channels sampled together costs one pass
//!   over its times.
//! - **Range.** Only the samples whose time is inside an inclusive range.
//! - **Progress.** The callback gets the samples written and the samples to
//!   write, at most every 65 536 rows, and returns `false` to cancel.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::column::Samples;
use crate::{Channel, DataView, Timestamp};
use std::cmp::Reverse;
use std::collections::BinaryHeap;
use std::fmt::{self, Write as _};
use std::io::{self, BufWriter, Write};

/// The header of the time column.
pub const TIME_HEADER: &str = "time [ns]";

/// How often the progress callback is called, in rows.
const PROGRESS_ROWS: u64 = 65_536;

/// Why an export did not finish.
#[derive(Debug)]
pub enum ExportError {
    /// The writer failed.
    Io(io::Error),
    /// The progress callback asked to stop.
    Cancelled,
}

impl fmt::Display for ExportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io(error) => write!(formatter, "writing failed: {error}"),
            Self::Cancelled => formatter.write_str("cancelled"),
        }
    }
}

impl std::error::Error for ExportError {}

/// What an export wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExportOutcome {
    /// Rows, the header not counted.
    pub rows: u64,
    /// Samples written, one cell each.
    pub samples: u64,
}

/// Channels whose times are equal, merged as one stream.
struct Stream<'a> {
    /// The times in range.
    times: Samples<'a, Timestamp>,
    /// The channels that have them, with the index of the first sample in
    /// range (their values are indexed alike).
    members: Vec<(usize, usize)>,
    /// The next sample.
    next: usize,
}

/// Writes `channels` as CSV to `writer`; see the [module documentation](self).
/// `range` keeps the samples whose time is in it, both ends included.
/// `progress(done, total)` is called as the rows are written and returns whether
/// to go on.
///
/// # Errors
///
/// [`ExportError::Io`] when the writer fails, [`ExportError::Cancelled`] when
/// `progress` returned `false`.
///
/// # Examples
///
/// ```
/// use octant_origin::csv::{export, import, CsvOptions};
/// use octant_origin::{Channel, ChannelId, Timestamp};
///
/// let id = ChannelId::parse("run/speed").unwrap();
/// let speed = Channel::float(id, [(Timestamp::from_nanos(10), 1.5)]).with_unit("m/s");
/// let mut text = Vec::new();
/// export(&[&speed], None, &mut text, &mut |_, _| true).unwrap();
/// assert_eq!(String::from_utf8(text.clone()).unwrap(), "time [ns],speed [m/s]\n10,1.5\n");
/// let again = import(&text, &CsvOptions::new("run")).unwrap();
/// assert_eq!(again.channels[0].id(), speed.id());
/// ```
pub fn export<W: Write>(
    channels: &[&Channel],
    range: Option<(Timestamp, Timestamp)>,
    writer: W,
    progress: &mut dyn FnMut(u64, u64) -> bool,
) -> Result<ExportOutcome, ExportError> {
    let mut out = BufWriter::with_capacity(1 << 20, writer);
    let io = ExportError::Io;
    // The header.
    let mut line = String::from(TIME_HEADER);
    for channel in channels {
        line.push(',');
        push_cell(&mut line, &header(channel));
    }
    line.push('\n');
    out.write_all(line.as_bytes()).map_err(io)?;

    let mut streams = streams(channels, range);
    let total: u64 = streams
        .iter()
        .map(|stream| (stream.times.len() * stream.members.len()) as u64)
        .sum();
    let mut heap: BinaryHeap<Reverse<(i64, usize)>> = BinaryHeap::new();
    for (index, stream) in streams.iter().enumerate() {
        if let Some(time) = stream.times.first() {
            heap.push(Reverse((time.as_nanos(), index)));
        }
    }
    let mut outcome = ExportOutcome {
        rows: 0,
        samples: 0,
    };
    // The cell of each channel in the current row, by channel.
    let data: Vec<DataView<'_>> = channels.iter().map(|channel| channel.data()).collect();
    let mut cells: Vec<Option<usize>> = vec![None; channels.len()];
    // The streams with a sample in the current row.
    let mut advanced = Vec::with_capacity(streams.len());
    let mut since_report = 0_u64;
    while let Some(&Reverse((time, _))) = heap.peek() {
        cells.fill(None);
        // Every stream whose next sample is at this time gives its cell.
        advanced.clear();
        while let Some(&Reverse((at, index))) = heap.peek() {
            if at != time {
                break;
            }
            heap.pop();
            let stream = &streams[index];
            for &(channel, offset) in &stream.members {
                cells[channel] = Some(offset + stream.next);
            }
            advanced.push(index);
        }
        line.clear();
        let _ = write!(line, "{time}");
        for (data, cell) in data.iter().zip(&cells) {
            line.push(',');
            if let Some(at) = cell {
                push_value(&mut line, data, *at);
                outcome.samples += 1;
            }
        }
        line.push('\n');
        out.write_all(line.as_bytes()).map_err(io)?;
        outcome.rows += 1;
        for &index in &advanced {
            let stream = &mut streams[index];
            stream.next += 1;
            if let Some(next) = stream.times.get(stream.next) {
                heap.push(Reverse((next.as_nanos(), index)));
            }
        }
        since_report += 1;
        if since_report >= PROGRESS_ROWS {
            since_report = 0;
            if !progress(outcome.samples, total) {
                return Err(ExportError::Cancelled);
            }
        }
    }
    out.flush().map_err(ExportError::Io)?;
    if !progress(outcome.samples, total) {
        return Err(ExportError::Cancelled);
    }
    Ok(outcome)
}

/// Groups the channels with equal times (in range) into streams.
fn streams<'a>(channels: &[&'a Channel], range: Option<(Timestamp, Timestamp)>) -> Vec<Stream<'a>> {
    let mut streams: Vec<Stream<'a>> = Vec::new();
    for (index, channel) in channels.iter().enumerate() {
        let times = channel.times();
        let (from, to) = match range {
            Some((start, end)) => (
                times.partition_point(|time| *time < start),
                times.partition_point(|time| *time <= end),
            ),
            None => (0, times.len()),
        };
        let slice = times.range(from..to.max(from));
        // Channels that share their time storage are one stream without a look at
        // a sample; only the others are compared by value.
        let same =
            |stream: &Stream<'_>| stream.times.shares_storage(&slice) || stream.times == slice;
        match streams.iter_mut().find(|stream| same(stream)) {
            Some(stream) => stream.members.push((index, from)),
            None => streams.push(Stream {
                times: slice,
                members: vec![(index, from)],
                next: 0,
            }),
        }
    }
    streams
}

/// Returns the header of `channel`'s column: `label [unit]`, or the segment
/// when the label would not come back as it.
fn header(channel: &Channel) -> String {
    let segment = channel.id().name();
    let unit = channel.unit().filter(|unit| !unit.trim().is_empty());
    let attempts = [channel.label().trim(), segment];
    for name in attempts {
        let text = match unit {
            Some(unit) => format!("{name} [{unit}]"),
            None => name.to_owned(),
        };
        let (read_name, read_unit) = crate::naming::name_and_unit(&text);
        let comes_back = read_name == name
            && read_unit == unit.map(str::trim)
            && crate::naming::names([read_name])[0].segment == segment
            && !name.is_empty();
        if comes_back {
            return text;
        }
    }
    // The unit cannot be written in a way that reads back: keep the id.
    segment.to_owned()
}

/// Appends `text` as a CSV cell: quoted when it holds a comma, a semicolon, a
/// tab, a quote or a line break (written as a space), or starts with a space.
fn push_cell(line: &mut String, text: &str) {
    if text.contains([',', '"', '\n', '\r', ';', '\t']) || text.starts_with(' ') {
        line.push('"');
        for character in text.chars() {
            match character {
                '"' => line.push_str("\"\""),
                '\n' | '\r' => line.push(' '),
                other => line.push(other),
            }
        }
        line.push('"');
    } else {
        line.push_str(text);
    }
}

/// Appends the value at `at` of `data`.
fn push_value(line: &mut String, data: &DataView<'_>, at: usize) {
    match data {
        DataView::Float(values) => {
            let value = values[at];
            if value.is_nan() {
                line.push_str("NaN");
            } else {
                // Debug keeps the `.0` of a whole number, so a float column is
                // read back as floats (and `-0.0` keeps its sign).
                let _ = write!(line, "{value:?}");
            }
        }
        DataView::Integer(values) => {
            let _ = write!(line, "{}", values[at]);
        }
        DataView::Boolean(values) => line.push(if values[at] { '1' } else { '0' }),
        DataView::State { codes, labels } => {
            let label = labels
                .get(codes[at] as usize)
                .map_or("", std::string::String::as_str);
            push_cell(line, label);
        }
        DataView::Text(values) => push_cell(line, &values[at]),
    }
}

#[cfg(test)]
#[allow(
    clippy::cast_possible_wrap,
    reason = "test data is small and compared exactly"
)]
mod tests {
    use super::*;
    use crate::csv::{import, CsvOptions};
    use crate::{ChannelData, ChannelId, Value};
    use proptest::prelude::*;

    fn id(path: &str) -> ChannelId {
        ChannelId::parse(path).unwrap()
    }

    fn at(nanos: i64) -> Timestamp {
        Timestamp::from_nanos(nanos)
    }

    fn written(channels: &[&Channel], range: Option<(Timestamp, Timestamp)>) -> String {
        let mut bytes = Vec::new();
        export(channels, range, &mut bytes, &mut |_, _| true).unwrap();
        String::from_utf8(bytes).unwrap()
    }

    #[test]
    fn the_header_the_rows_and_the_empty_cells() {
        let a = Channel::float(id("s/a"), [(at(1), 1.5), (at(3), -2.0)]).with_unit("V");
        let b =
            Channel::integer(id("s/bee_the_b"), [(at(2), 7), (at(3), 8)]).with_label("Bee, the b");
        let text = written(&[&a, &b], None);
        assert_eq!(
            text,
            "time [ns],a [V],\"Bee, the b\"\n1,1.5,\n2,,7\n3,-2.0,8\n"
        );
    }

    #[test]
    fn a_label_that_would_not_come_back_as_the_segment_gives_the_segment() {
        let channel = Channel::float(id("s/temp_sensor"), [(at(1), 1.0)]).with_label("Other name");
        let plain = Channel::float(id("s/p"), [(at(1), 1.0)]).with_label("Speed (km/h)");
        let text = written(&[&channel, &plain], None);
        assert!(text.starts_with("time [ns],temp_sensor,p\n"), "{text}");
    }

    #[test]
    fn only_the_rows_in_the_range_are_written() {
        let a = Channel::float(id("s/a"), (0..10).map(|n| (at(n * 10), n as f64)));
        let text = written(&[&a], Some((at(25), at(60))));
        assert_eq!(text, "time [ns],a\n30,3.0\n40,4.0\n50,5.0\n60,6.0\n");
        assert_eq!(
            written(&[&a], Some((at(1_000), at(2_000)))),
            "time [ns],a\n"
        );
    }

    #[test]
    fn two_samples_at_one_time_are_two_rows_and_none_is_lost() {
        let a = Channel::float(id("s/a"), [(at(5), 1.0), (at(5), 2.0), (at(6), 3.0)]);
        let b = Channel::float(id("s/b"), [(at(5), 9.0)]);
        let text = written(&[&a, &b], None);
        assert_eq!(text, "time [ns],a,b\n5,1.0,9.0\n5,2.0,\n6,3.0,\n");
    }

    #[test]
    fn channels_with_equal_times_are_one_stream() {
        let shared = crate::column::Column::from_vec(vec![at(1), at(2), at(3)]);
        let a = Channel::with_shared_times(
            id("s/a"),
            shared.clone(),
            ChannelData::Float(vec![1.0, 2.0, 3.0]),
        )
        .unwrap();
        let b =
            Channel::with_shared_times(id("s/b"), shared, ChannelData::Float(vec![4.0, 5.0, 6.0]))
                .unwrap();
        let both = [&a, &b];
        assert_eq!(streams(&both, None).len(), 1);
        assert_eq!(
            written(&both, None),
            "time [ns],a,b\n1,1.0,4.0\n2,2.0,5.0\n3,3.0,6.0\n"
        );
    }

    #[test]
    fn progress_is_reported_and_can_cancel() {
        let a = Channel::float(id("s/a"), (0..200_000).map(|n| (at(n), n as f64)));
        let mut reports = Vec::new();
        let mut sink = Vec::new();
        let result = export(&[&a], None, &mut sink, &mut |done, total| {
            reports.push((done, total));
            reports.len() < 2
        });
        assert!(matches!(result, Err(ExportError::Cancelled)));
        assert_eq!(reports, [(65_536, 200_000), (131_072, 200_000)]);
    }

    #[test]
    fn a_writer_that_fails_is_an_error() {
        struct Full;
        impl Write for Full {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::Error::other("full"))
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let a = Channel::float(id("s/a"), [(at(1), 1.0)]);
        let result = export(&[&a], None, Full, &mut |_, _| true);
        assert!(matches!(result, Err(ExportError::Io(_))));
    }

    /// A channel's value at `index` as the importer would give it back, for
    /// comparing kinds the file does not hold: a boolean as 0 or 1, a state as
    /// its label.
    fn shown(channel: &Channel, index: usize) -> String {
        match channel.value(index).unwrap() {
            // Every NaN is written as `NaN`, so its payload does not come back.
            Value::Float(value) if value.is_nan() => "fNaN".to_owned(),
            Value::Float(value) => format!("f{:x}", value.to_bits()),
            Value::Integer(value) => format!("i{value}"),
            Value::Boolean(value) => format!("i{}", i64::from(value)),
            Value::State { label, .. } | Value::Text(label) => format!("t{label}"),
        }
    }

    /// The file's own reading of `shown`: an integer column may come back as
    /// integers, a float column as floats; both are compared by number.
    fn same(got: &Channel, want: &Channel, index: usize) -> bool {
        let (a, b) = (shown(got, index), shown(want, index));
        if a == b {
            return true;
        }
        // A float that is a whole number written as "2" may come back as the
        // integer 2 when the whole column is whole numbers.
        match (got.value(index).unwrap(), want.value(index).unwrap()) {
            (Value::Integer(i), Value::Float(f)) => (i as f64).to_bits() == f.to_bits(),
            _ => false,
        }
    }

    /// A state label that the importer reads back as text: it does not read
    /// as a number or a boolean and has no surrounding spaces.
    fn state_label() -> impl Strategy<Value = String> {
        "[A-Za-z][A-Za-z ,;\"]{0,6}[A-Za-z]".prop_filter("reads as text", |label| {
            label.parse::<f64>().is_err()
                && !label.eq_ignore_ascii_case("true")
                && !label.eq_ignore_ascii_case("false")
        })
    }

    proptest! {
        #[test]
        fn what_is_exported_is_imported_back_equal(
            lengths in proptest::collection::vec(0_usize..40, 1..5),
            steps in proptest::collection::vec(1_i64..50, 40),
            floats in proptest::collection::vec(any::<f64>(), 40),
            ints in proptest::collection::vec(any::<i64>(), 40),
            flags in proptest::collection::vec(any::<bool>(), 40),
            codes in proptest::collection::vec(0_u32..3, 40),
            labels in proptest::collection::vec(state_label(), 3),
            kinds in proptest::collection::vec(0_u8..4, 1..5),
            units in proptest::collection::vec(proptest::option::of("[a-zA-Z%/]{1,4}"), 1..5),
        ) {
            let mut channels = Vec::new();
            for (number, length) in lengths.iter().enumerate() {
                let mut time = 1_700_000_000_000_000_000_i64 + number as i64;
                let times: Vec<Timestamp> = (0..*length).map(|n| { time += steps[n]; at(time) }).collect();
                let kind = kinds[number % kinds.len()];
                let path = format!("run/ch_{number}");
                let data = match kind {
                    0 => ChannelData::Float(floats[..*length].to_vec()),
                    1 => ChannelData::Integer(ints[..*length].to_vec()),
                    2 => ChannelData::Boolean(flags[..*length].to_vec()),
                    _ => ChannelData::State {
                        codes: codes[..*length].to_vec(),
                        labels: labels.clone().into(),
                    },
                };
                let mut channel = Channel::new(id(&path), times, data).unwrap();
                channel = channel.with_label(format!("Ch {number}"));
                if let Some(unit) = &units[number % units.len()] {
                    channel = channel.with_unit(unit.clone());
                }
                channels.push(channel);
            }
            let refs: Vec<&Channel> = channels.iter().collect();
            let text = written(&refs, None);
            let Ok(back) = import(text.as_bytes(), &CsvOptions::new("run")) else {
                // Nothing to read: every channel is empty.
                prop_assert!(channels.iter().all(Channel::is_empty), "{text}");
                return Ok(());
            };
            for want in channels.iter().filter(|c| !c.is_empty()) {
                let got = back.channels.iter().find(|c| c.id() == want.id());
                let got = got.unwrap_or_else(|| panic!("{} is missing from\n{text}", want.id()));
                prop_assert_eq!(got.label(), want.label());
                prop_assert_eq!(got.unit(), want.unit());
                prop_assert_eq!(got.times(), want.times());
                for index in 0..want.len() {
                    prop_assert!(same(got, want, index), "{} at {index}\n{text}", want.id());
                }
            }
        }
    }
}
