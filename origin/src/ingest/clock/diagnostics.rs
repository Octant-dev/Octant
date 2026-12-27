//! # Clock Diagnostics
//!
//! Measures how far a clock drifts from the arrivals and how much the arrivals
//! jitter, in memory that does not grow.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/ingest/clock/diagnostics.rs` | Core | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ClockDiagnostics`] | struct | notes the arrival and the clock time of each line |
//! | [`ClockReport`] | struct | the drift, the offset gained and the jitter |
//! | [`DRIFT_WINDOW`], [`DRIFT_WINDOWS`], [`DRIFT_MIN_WINDOWS`] | const | the windows it measures in |
//! | [`DRIFT_WARNING_PPM`], [`FORWARD_RESTARTS_WARNING`] | const | from when a link is flagged |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `std` only |
//! | Used by | `device_time.rs`; the live reader, for host time |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use std::collections::VecDeque;

/// How long one window of the clock diagnostics is, in nanoseconds of
/// arrival time: 10 s.
pub const DRIFT_WINDOW: i64 = 10_000_000_000;

/// How many windows the diagnostics keep: 60, ten minutes.
pub const DRIFT_WINDOWS: usize = 60;

/// How many windows a drift needs before it is reported: 6, a minute.
pub const DRIFT_MIN_WINDOWS: usize = 6;

/// This many forward-jump restarts within one [`DRIFT_WINDOW`] mean the device
/// time runs far ahead of the arrivals (a time unit that is wrong), not a clock
/// that was set once.
pub const FORWARD_RESTARTS_WARNING: u32 = 3;

/// A drift beyond this many parts per million (0.1 %) is a wrong time unit or
/// a bad crystal, not a clock: the link is flagged.
pub const DRIFT_WARNING_PPM: i64 = 1_000;

/// The width of a bin of the latency histogram of a window: 100 microseconds.
const JITTER_BIN: i64 = 100_000;

/// How many bins the latency histogram of a window has: 4 096, so up to
/// 409.6 ms above the smallest offset (what is more is counted in the last
/// bin).
const JITTER_BINS: usize = 4_096;

/// What the clock diagnostics have found so far.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ClockReport {
    /// How fast the device clock runs against the arrivals, in parts per
    /// billion: positive when the device clock runs **fast** (its time moves
    /// ahead of the computer's, so the offset shrinks), negative when it runs
    /// slow. `None` before [`DRIFT_MIN_WINDOWS`] windows, after a restart and
    /// for a host-timed source.
    pub drift_ppb: Option<i64>,
    /// How far the device clock has moved ahead of the arrivals since the
    /// estimate began, in nanoseconds: the first window's smallest
    /// `arrival - device time` minus the newest window's. Positive for a
    /// clock that gained (runs fast), negative for one that lost. It is a
    /// change, not a position: a board's time counts from its boot and the
    /// arrivals from 1970, so the difference itself means nothing. `None` as
    /// the drift.
    pub offset_ns: Option<i64>,
    /// The 99th percentile of the latency above the window's smallest, in
    /// nanoseconds: the median of the newest windows' (up to
    /// [`DRIFT_WINDOWS`]). `None` before one window has closed.
    pub jitter_p99_ns: Option<i64>,
    /// How many windows have closed since the last start.
    pub windows: u32,
    /// How many times the device clock was taken as set forward (a restart by
    /// a forward jump) within [`DRIFT_WINDOW`] of the newest line (the count
    /// ages only when a line arrives): a device
    /// time read in the wrong unit runs far ahead of the arrivals again and
    /// again. A board's own restart backward is not counted.
    pub forward_restarts: u32,
    /// Whether this measures a device's clock (it may still be measuring) and
    /// not only the jitter of the arrivals of a host-timed source.
    pub device_clock: bool,
}

/// A closed window.
#[derive(Clone, Copy, Debug)]
struct ClosedWindow {
    /// When it began, in nanoseconds of arrival time.
    start: i64,
    /// The smallest offset in it.
    smallest: i64,
    /// The 99th percentile of the offsets above the smallest.
    p99: i64,
}

/// The window being filled.
#[derive(Clone, Debug)]
struct OpenWindow {
    /// When it began, in nanoseconds of arrival time.
    start: i64,
    /// The smallest offset so far.
    smallest: i64,
    /// How many offsets it holds.
    count: u32,
    /// How many of them are above the smallest by each bin of
    /// [`JITTER_BIN`]; the last bin holds all that are more.
    bins: Vec<u32>,
}

impl OpenWindow {
    /// A window that begins with the offset `offset` at `start`.
    fn new(start: i64, offset: i64) -> Self {
        let mut bins = vec![0; JITTER_BINS];
        bins[0] = 1;
        Self {
            start,
            smallest: offset,
            count: 1,
            bins,
        }
    }

    /// Adds `offset`: a new smallest moves what was counted up by the
    /// difference, so the bins always count the excess over the smallest.
    fn add(&mut self, offset: i64) {
        self.count = self.count.saturating_add(1);
        if offset < self.smallest {
            let shift =
                usize::try_from((self.smallest - offset) / JITTER_BIN).unwrap_or(JITTER_BINS);
            if shift > 0 {
                let mut moved = vec![0_u32; JITTER_BINS];
                for (bin, count) in self.bins.iter().enumerate() {
                    let to = (bin + shift).min(JITTER_BINS - 1);
                    moved[to] = moved[to].saturating_add(*count);
                }
                self.bins = moved;
            }
            self.smallest = offset;
            self.bins[0] = self.bins[0].saturating_add(1);
            return;
        }
        let bin = usize::try_from((offset - self.smallest) / JITTER_BIN)
            .unwrap_or(JITTER_BINS - 1)
            .min(JITTER_BINS - 1);
        self.bins[bin] = self.bins[bin].saturating_add(1);
    }

    /// Closes the window: its smallest offset and the 99th percentile of the
    /// excess over it.
    fn close(&self) -> ClosedWindow {
        let wanted = (u64::from(self.count) * 99).div_ceil(100);
        let mut seen = 0_u64;
        let mut bin = 0;
        for (index, count) in self.bins.iter().enumerate() {
            seen += u64::from(*count);
            bin = index;
            if seen >= wanted {
                break;
            }
        }
        ClosedWindow {
            start: self.start,
            smallest: self.smallest,
            p99: i64::try_from(bin).unwrap_or(0) * JITTER_BIN + JITTER_BIN / 2,
        }
    }
}

/// Measures how far a clock drifts from the arrivals and how much the
/// arrivals jitter, in memory that does not grow.
///
/// Every line or frame gives its `offset = arrival - clock time`. Time is cut
/// into windows of [`DRIFT_WINDOW`] of arrival time. A window keeps only its
/// **smallest** offset (a line that was not delayed has the smallest, so it is
/// the clock's offset plus the transport's best latency; a mean would be
/// dragged by every stall) and a histogram of how
/// far the other offsets were above it, for the 99th percentile, the jitter.
/// Over the newest [`DRIFT_WINDOWS`] windows the **drift** is the slope of the
/// smallest offsets by the window times, from a least-squares line; it is
/// reported from [`DRIFT_MIN_WINDOWS`] windows. A restart of the clock
/// ([`ClockDiagnostics::restart`]) forgets everything, so no estimate mixes
/// the two clocks. A host-timed source feeds `arrival - smoothed time` and
/// reports only the jitter. Diagnostics only: no time is changed.
///
/// # Examples
///
/// ```
/// use octant_origin::ingest::ClockDiagnostics;
///
/// let mut diagnostics = ClockDiagnostics::default();
/// // A device clock that runs 100 ppm fast, read for 2 minutes at 10 Hz, with
/// // 1 ms of latency.
/// for tenth in 0..1_200_i64 {
///     let true_time = tenth * 100_000_000;
///     let device = true_time + true_time / 10_000; // +100 ppm
///     diagnostics.note(true_time + 1_000_000, device);
/// }
/// let report = diagnostics.report();
/// let ppm = report.drift_ppb.unwrap() as f64 / 1_000.0;
/// assert!((ppm - 100.0).abs() < 1.0, "{ppm}");
/// ```
#[derive(Clone, Debug, Default)]
pub struct ClockDiagnostics {
    /// The closed windows, oldest first, at most [`DRIFT_WINDOWS`].
    windows: VecDeque<ClosedWindow>,
    /// The window being filled.
    open: Option<OpenWindow>,
    /// Whether only the jitter is reported (a host-timed source).
    jitter_only: bool,
    /// The smallest offset of the first window since the last start, kept
    /// when that window rolls out of the newest [`DRIFT_WINDOWS`].
    first_smallest: Option<i64>,
}

impl ClockDiagnostics {
    /// Returns diagnostics that report the jitter only, for a source that
    /// takes its time from the arrival.
    #[must_use]
    pub fn jitter_only() -> Self {
        Self {
            jitter_only: true,
            ..Self::default()
        }
    }

    /// Forgets everything: the clock began again, or was set.
    pub fn restart(&mut self) {
        self.windows.clear();
        self.open = None;
        self.first_smallest = None;
    }

    /// Notes a line that arrived at `arrival` and carried the clock time
    /// `clock`, both in nanoseconds.
    pub fn note(&mut self, arrival: i64, clock: i64) {
        let offset = arrival.saturating_sub(clock);
        match &mut self.open {
            Some(open) if arrival.saturating_sub(open.start) < DRIFT_WINDOW => open.add(offset),
            _ => {
                if let Some(open) = self.open.take() {
                    if self.windows.len() == DRIFT_WINDOWS {
                        self.windows.pop_front();
                    }
                    let closed = open.close();
                    self.first_smallest.get_or_insert(closed.smallest);
                    self.windows.push_back(closed);
                }
                self.open = Some(OpenWindow::new(arrival, offset));
            }
        }
    }

    /// Returns what has been found.
    #[must_use]
    #[allow(
        clippy::cast_possible_truncation,
        reason = "window times are taken from the first, so the sums are small; the drift is rounded to a part per billion"
    )]
    pub fn report(&self) -> ClockReport {
        let mut p99: Vec<i64> = self.windows.iter().map(|window| window.p99).collect();
        p99.sort_unstable();
        let jitter = p99.get(p99.len() / 2).copied();
        let windows = u32::try_from(self.windows.len()).unwrap_or(u32::MAX);
        if self.jitter_only || self.windows.len() < DRIFT_MIN_WINDOWS {
            return ClockReport {
                drift_ppb: None,
                offset_ns: None,
                jitter_p99_ns: jitter,
                windows,
                device_clock: !self.jitter_only,
                forward_restarts: 0,
            };
        }
        // Least squares of the smallest offsets against the window starts,
        // both taken from the first window so that the sums stay small.
        let first = self.windows[0];
        let n = self.windows.len() as f64;
        let (mut total_x, mut total_y, mut cross, mut square) = (0.0, 0.0, 0.0, 0.0);
        for window in &self.windows {
            let x = (window.start - first.start) as f64;
            let y = (window.smallest - first.smallest) as f64;
            total_x += x;
            total_y += y;
            cross += x * y;
            square += x * x;
        }
        let denominator = n * square - total_x * total_x;
        let slope = if denominator.abs() < f64::EPSILON {
            0.0
        } else {
            (n * cross - total_x * total_y) / denominator
        };
        // The offset shrinks when the clock runs fast: the sign is the other
        // way.
        let drift_ppb = (-slope * 1.0e9).round() as i64;
        ClockReport {
            drift_ppb: Some(drift_ppb),
            offset_ns: self
                .first_smallest
                .zip(self.windows.back())
                .map(|(first, newest)| first.saturating_sub(newest.smallest)),
            jitter_p99_ns: jitter,
            windows,
            device_clock: true,
            forward_restarts: 0,
        }
    }
}
