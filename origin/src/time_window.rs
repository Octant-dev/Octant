//! # Time Window
//!
//! Defines [`TimeWindow`], the single owner of "which time are we looking
//! at": the full extent, the visible range within it, and the cursor.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `origin/src/time_window.rs` | Core | Arturo de los Rios | 2026-10-29 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`TimeWindow`] | struct | extent, visible range and cursor, kept consistent (all [`Timestamp`]s; spans are `Duration`s) |
//! | [`TimeWindow::new`] | fn | shows the whole extent, cursor at its start; reorders an inverted extent |
//! | [`TimeWindow::extent`], [`TimeWindow::visible`], [`TimeWindow::current`] | fn | accessors |
//! | [`TimeWindow::set_current`] | fn | moves the cursor, clamped to the visible range |
//! | [`TimeWindow::set_visible`] | fn | replaces the visible range, clamped to the extent |
//! | [`TimeWindow::set_visible_start`], [`TimeWindow::set_visible_end`] | fn | moves one edge; the other yields instead of crossing |
//! | [`TimeWindow::zoom`] | fn | scales the visible span by a factor around a time, which keeps its place in the range |
//! | [`TimeWindow::pan`] | fn | shifts the visible range and cursor by a signed number of nanoseconds |
//! | [`TimeWindow::extend_to`] | fn | grows the extent's end to a later time; the visible range and the cursor do not move, so a growing recording costs a constant |
//! | [`MIN_VISIBLE_SPAN`] | const | the shortest range a zoom produces: one microsecond |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Timestamp`], [`TimeRange`] |
//! | Used by | in the app: `AppState` (owns the window; the `SetVisibleRange`, `ShowAll`, `Zoom` and `Pan` intents change it), the plot and its header (read it) |
//!
//! ## Invariants
//!
//! Every public operation re-establishes, before it returns:
//!
//! 1. `extent.start <= extent.end`
//! 2. `extent.start <= visible.start <= visible.end <= extent.end`
//! 3. `visible.start <= current <= visible.end`
//!
//! A property test applies random sequences of every operation to random
//! extents and checks all three after each step.
//!
//! ```mermaid
//! flowchart LR
//!     ES(["extent start"]) --- VS
//!     subgraph visible["visible range (on screen)"]
//!         VS(["start"]) --- C(("cursor")) --- VE(["end"])
//!     end
//!     VE --- EE(["extent end"])
//! ```
//!
//! ## Navigation
//!
//! [`TimeWindow::zoom`] scales the visible span by a factor around a time that
//! keeps its relative position; [`TimeWindow::pan`] shifts the visible range
//! by a signed number of nanoseconds and moves the cursor with it. The span
//! never drops below [`MIN_VISIBLE_SPAN`] or exceeds the extent, and neither
//! operation leaves the extent: a zoom that would cross an edge is shifted
//! back inside, a pan stops at it. Offsets are computed in `i128` from the
//! pivot, so any extent a [`Timestamp`] can hold works and a microsecond
//! window near today's date is exact.
//!
//! ```mermaid
//! stateDiagram-v2
//!     direction LR
//!     [*] --> Full: new(extent)
//!     Full --> Zoomed: zoom(factor < 1, around)
//!     Zoomed --> Zoomed: zoom(factor, around) / pan(shift)
//!     Zoomed --> Full: zoom(factor > 1, around) reaches the extent
//!     Full --> Full: zoom(factor > 1, around) / pan(shift)
//! ```
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::{TimeRange, Timestamp};
use std::time::Duration;

/// Shortest visible range a zoom produces: one microsecond.
pub const MIN_VISIBLE_SPAN: Duration = Duration::from_micros(1);

/// [`MIN_VISIBLE_SPAN`] in nanoseconds, for the `i128` arithmetic.
// One microsecond: far below `i128::MAX`, so the cast cannot wrap.
#[allow(clippy::cast_possible_wrap)]
const MIN_VISIBLE_SPAN_NANOS: i128 = MIN_VISIBLE_SPAN.as_nanos() as i128;

/// Returns the length of `range` in nanoseconds. Wider than `i64`: a range
/// from [`Timestamp::MIN`] to [`Timestamp::MAX`] is almost `2^64` long.
fn span_of(range: &TimeRange) -> i128 {
    i128::from(range.end().as_nanos()) - i128::from(range.start().as_nanos())
}

/// Holds the extent, the visible range within it, and the cursor time.
///
/// See the [module documentation](self) for the invariants every operation
/// maintains.
///
/// # Examples
///
/// ```
/// use octant_origin::{TimeWindow, Timestamp};
/// use std::time::Duration;
///
/// let at = |seconds| Timestamp::UNIX_EPOCH + Duration::from_secs(seconds);
/// let mut window = TimeWindow::new(at(0)..=at(60));
/// window.set_current(at(30));
///
/// window.zoom(0.5, at(30));
/// assert_eq!(*window.visible(), at(15)..=at(45));
///
/// window.pan(15_000_000_000);
/// assert_eq!(*window.visible(), at(30)..=at(60));
/// assert_eq!(window.current(), at(45));
/// ```
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct TimeWindow {
    /// Full time range of the loaded data.
    extent: TimeRange,
    /// Portion of the extent currently on screen.
    visible: TimeRange,
    /// Cursor time, inside the visible range.
    current: Timestamp,
}

impl TimeWindow {
    /// Creates a window that shows the whole `extent` with the cursor at its
    /// start.
    ///
    /// An inverted extent (start after end) is reordered, so the window's
    /// invariants hold for any input.
    #[must_use]
    pub fn new(extent: TimeRange) -> Self {
        let (start, end) = (*extent.start(), *extent.end());
        let extent = start.min(end)..=start.max(end);
        Self {
            visible: extent.clone(),
            current: *extent.start(),
            extent,
        }
    }

    /// Returns the full time extent.
    #[must_use]
    pub fn extent(&self) -> &TimeRange {
        &self.extent
    }

    /// Returns the visible time range.
    #[must_use]
    pub fn visible(&self) -> &TimeRange {
        &self.visible
    }

    /// Returns the cursor time.
    #[must_use]
    pub fn current(&self) -> Timestamp {
        self.current
    }

    /// Moves the cursor, clamped to the visible range.
    pub fn set_current(&mut self, time: Timestamp) {
        self.current = time;
        self.constrain_current();
    }

    /// Replaces the visible range, clamped to the extent; the cursor is pulled
    /// inside it if needed.
    pub fn set_visible(&mut self, range: TimeRange) {
        self.visible = range;
        self.constrain_visible();
        self.constrain_current();
    }

    /// Moves the visible start, pushing the end later if they would cross.
    pub fn set_visible_start(&mut self, start: Timestamp) {
        let end = (*self.visible.end()).max(start);
        self.set_visible(start..=end);
    }

    /// Moves the visible end, pulling the start earlier if they would cross.
    pub fn set_visible_end(&mut self, end: Timestamp) {
        let start = (*self.visible.start()).min(end);
        self.set_visible(start..=end);
    }

    /// Scales the visible span by `factor` around `around`, which keeps its
    /// relative position in the range.
    ///
    /// A `factor` below one zooms in, above one zooms out. The span stays
    /// between [`MIN_VISIBLE_SPAN`] and the extent's span (the extent's span
    /// alone when that is shorter). A range that would cross an extent edge
    /// is shifted back inside, keeping its span. `around` outside the visible
    /// range is clamped into it; a zero-length range opens around it. A
    /// `factor` that is not finite and positive changes nothing.
    ///
    /// Offsets are computed from the visible start and the pivot, never from
    /// absolute nanoseconds in floating point, so a microsecond window near
    /// today's date stays exact.
    pub fn zoom(&mut self, factor: f64, around: Timestamp) {
        if !(factor.is_finite() && factor > 0.0) {
            return;
        }
        let extent_start = i128::from(self.extent.start().as_nanos());
        let extent_span = span_of(&self.extent);
        let visible_start = i128::from(self.visible.start().as_nanos());
        let visible_span = span_of(&self.visible);
        let around =
            i128::from(around.as_nanos()).clamp(visible_start, visible_start + visible_span);

        let minimum = MIN_VISIBLE_SPAN_NANOS.min(extent_span);
        // Rounded to whole nanoseconds; a float above `i128::MAX` saturates.
        #[allow(clippy::cast_possible_truncation)]
        let scaled = (visible_span as f64 * factor).round() as i128;
        let target = scaled.clamp(minimum, extent_span);

        // The pivot keeps its share of the span.
        let offset = if visible_span == 0 {
            target / 2
        } else {
            #[allow(clippy::cast_possible_truncation)]
            let moved = ((around - visible_start) as f64 * (target as f64 / visible_span as f64))
                .round() as i128;
            moved.clamp(0, target)
        };
        let start = (around - offset).clamp(extent_start, extent_start + extent_span - target);
        self.set_visible(
            Timestamp::saturating_from_nanos(start)
                ..=Timestamp::saturating_from_nanos(start + target),
        );
    }

    /// Shifts the visible range by `shift` nanoseconds (negative is earlier),
    /// keeping its span and stopping at the extent edges. The cursor moves by
    /// the shift actually applied.
    pub fn pan(&mut self, shift: i64) {
        let extent_start = i128::from(self.extent.start().as_nanos());
        let extent_span = span_of(&self.extent);
        let visible_start = i128::from(self.visible.start().as_nanos());
        let visible_span = span_of(&self.visible);

        let start = (visible_start + i128::from(shift))
            .clamp(extent_start, extent_start + extent_span - visible_span);
        let applied = start - visible_start;
        self.current =
            Timestamp::saturating_from_nanos(i128::from(self.current.as_nanos()) + applied);
        self.set_visible(
            Timestamp::saturating_from_nanos(start)
                ..=Timestamp::saturating_from_nanos(start + visible_span),
        );
    }

    /// Grows the extent so that it ends no earlier than `end`. A time inside
    /// the extent changes nothing, and the extent never shrinks. The visible
    /// range and the cursor stay where they are, so it is a constant-time
    /// update for a recording that grows at its end.
    pub fn extend_to(&mut self, end: Timestamp) {
        if end > *self.extent.end() {
            self.extent = *self.extent.start()..=end;
        }
    }

    /// Keeps the visible range ordered and within the extent.
    fn constrain_visible(&mut self) {
        let clamp = |time: Timestamp| time.clamp(*self.extent.start(), *self.extent.end());
        let start = clamp(*self.visible.start());
        let end = clamp(*self.visible.end()).max(start);
        self.visible = start..=end;
    }

    /// Keeps the cursor within the visible range (and so within the extent).
    fn constrain_current(&mut self) {
        self.current = self
            .current
            .clamp(*self.visible.start(), *self.visible.end());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    const SECOND: i64 = 1_000_000_000;

    fn at(value: u64) -> Timestamp {
        Timestamp::UNIX_EPOCH + Duration::from_secs(value)
    }

    fn window() -> TimeWindow {
        TimeWindow::new(at(0)..=at(60))
    }

    /// Returns the visible span in nanoseconds.
    fn visible_span(window: &TimeWindow) -> i128 {
        span_of(window.visible())
    }

    /// Asserts the three documented invariants.
    fn assert_invariants(window: &TimeWindow) {
        let (extent, visible) = (window.extent(), window.visible());
        assert!(extent.start() <= extent.end(), "extent ordered: {window:?}");
        assert!(
            extent.start() <= visible.start(),
            "visible after extent start: {window:?}"
        );
        assert!(
            visible.start() <= visible.end(),
            "visible ordered: {window:?}"
        );
        assert!(
            visible.end() <= extent.end(),
            "visible before extent end: {window:?}"
        );
        assert!(
            visible.contains(&window.current()),
            "cursor visible: {window:?}"
        );
    }

    #[test]
    fn new_window_shows_whole_extent_with_cursor_at_start() {
        let window = window();
        assert_eq!(*window.extent(), at(0)..=at(60));
        assert_eq!(*window.visible(), at(0)..=at(60));
        assert_eq!(window.current(), at(0));
    }

    #[test]
    fn inverted_extent_is_reordered() {
        let window = TimeWindow::new(at(9)..=at(3));
        assert_eq!(*window.extent(), at(3)..=at(9));
        assert_invariants(&window);
    }

    #[test]
    fn set_current_is_clamped_to_the_visible_range() {
        let mut window = window();
        window.set_current(at(100));
        assert_eq!(window.current(), at(60));
        window.set_visible(at(10)..=at(20));
        window.set_current(at(5));
        assert_eq!(window.current(), at(10));
    }

    #[test]
    fn zooming_in_keeps_the_pivots_relative_position() {
        let mut window = window();
        window.zoom(0.5, at(20));
        // 20 s was a third of the way across; it still is.
        assert_eq!(*window.visible(), at(10)..=at(40));
        window.zoom(0.1, at(16));
        // 16 s was a fifth of the way across 10 s..40 s; it still is, to the
        // nanosecond: the range is now 3 s long and starts 0.6 s before it.
        assert_eq!(visible_span(&window), 3 * i128::from(SECOND));
        assert_eq!(
            *window.visible().start(),
            Timestamp::from_nanos(15 * SECOND + 400_000_000)
        );
    }

    #[test]
    fn zooming_out_near_an_edge_shifts_and_keeps_the_requested_span() {
        let mut window = window();
        window.set_visible(at(5)..=at(35));
        // Zoomed out around its end, the range would begin before the
        // extent: it is shifted, not cut.
        window.zoom(1.5, at(35));
        assert_eq!(visible_span(&window), 45 * i128::from(SECOND));
        assert_eq!(*window.visible(), at(0)..=at(45));

        window.set_visible(at(25)..=at(55));
        window.zoom(1.5, at(25));
        assert_eq!(visible_span(&window), 45 * i128::from(SECOND));
        assert_eq!(*window.visible(), at(15)..=at(60));
    }

    #[test]
    fn zooming_out_past_the_extent_shows_the_whole_extent() {
        let mut window = window();
        window.zoom(0.5, at(30));
        window.zoom(100.0, at(30));
        assert_eq!(*window.visible(), *window.extent());
    }

    #[test]
    fn zooming_never_goes_below_the_minimum_span() {
        let mut window = window();
        window.zoom(1e-12, at(30));
        assert_eq!(visible_span(&window), MIN_VISIBLE_SPAN_NANOS);
        assert!(window.visible().contains(&at(30)));
    }

    #[test]
    fn an_extent_shorter_than_the_minimum_caps_the_span() {
        let mut window = TimeWindow::new(Timestamp::UNIX_EPOCH..=Timestamp::from_nanos(500));
        window.zoom(0.001, Timestamp::from_nanos(250));
        assert_eq!(*window.visible(), *window.extent());
    }

    #[test]
    fn a_zero_span_zoomed_out_opens_to_the_minimum() {
        let mut window = window();
        window.set_visible(at(30)..=at(30));
        window.zoom(2.0, at(30));
        assert_eq!(visible_span(&window), MIN_VISIBLE_SPAN_NANOS);
        assert!(window.visible().contains(&at(30)));
    }

    #[test]
    fn a_bad_factor_changes_nothing() {
        let mut window = window();
        window.zoom(0.5, at(30));
        let before = window.clone();
        for factor in [0.0, -1.0, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            window.zoom(factor, at(30));
            assert_eq!(window, before, "factor {factor}");
        }
    }

    #[test]
    fn a_pivot_outside_the_visible_range_is_clamped_into_it() {
        let mut window = window();
        window.set_visible(at(20)..=at(40));
        window.zoom(0.5, at(100));
        assert_eq!(*window.visible(), at(30)..=at(40));
    }

    #[test]
    fn a_microsecond_window_near_today_is_exact() {
        // 2026-01-01 in epoch nanoseconds, far past where `f64` is exact.
        let start = 1_767_225_600 * SECOND;
        let extent = Timestamp::from_nanos(start)..=Timestamp::from_nanos(start + 3_600 * SECOND);
        let mut window = TimeWindow::new(extent);
        let pivot = Timestamp::from_nanos(start + 1_800 * SECOND + 337);
        window.zoom(1_000.0 / (3_600.0 * 1e9), pivot);
        assert_eq!(visible_span(&window), 1_000);
        assert!(window.visible().contains(&pivot));
    }

    #[test]
    fn navigation_works_over_the_full_timestamp_range() {
        let mut window = TimeWindow::new(Timestamp::MIN..=Timestamp::MAX);
        window.zoom(0.5, Timestamp::UNIX_EPOCH);
        assert_invariants(&window);
        assert!(visible_span(&window) > i128::from(i64::MAX) / 2);
        window.pan(i64::MAX);
        assert_eq!(*window.visible().end(), Timestamp::MAX);
        window.pan(i64::MIN);
        assert_eq!(*window.visible().start(), Timestamp::MIN);
        window.zoom(2.0, Timestamp::UNIX_EPOCH);
        assert_eq!(*window.visible(), *window.extent());
        assert_invariants(&window);
    }

    #[test]
    fn panning_stops_at_both_edges_and_keeps_the_span() {
        let mut window = window();
        window.zoom(0.5, at(30));
        let span = visible_span(&window);

        window.pan(100 * SECOND);
        assert_eq!(*window.visible(), at(30)..=at(60));
        window.pan(-100 * SECOND);
        assert_eq!(*window.visible(), at(0)..=at(30));
        window.pan(5 * SECOND);
        assert_eq!(*window.visible(), at(5)..=at(35));
        assert_eq!(visible_span(&window), span);
    }

    #[test]
    fn panning_moves_the_cursor_by_the_applied_shift() {
        let mut window = window();
        window.zoom(0.5, at(30));
        window.set_current(at(30));

        window.pan(10 * SECOND);
        assert_eq!(*window.visible(), at(25)..=at(55));
        assert_eq!(window.current(), at(40));

        // Only 5 s of the requested 20 s fit before the edge.
        window.pan(20 * SECOND);
        assert_eq!(*window.visible(), at(30)..=at(60));
        assert_eq!(window.current(), at(45));
    }

    #[test]
    fn extending_grows_the_end_and_leaves_what_is_visible_alone() {
        let mut window = window();
        window.set_visible(at(10)..=at(20));
        window.set_current(at(15));
        window.extend_to(at(90));
        assert_eq!(*window.extent(), at(0)..=at(90));
        assert_eq!(*window.visible(), at(10)..=at(20));
        assert_eq!(window.current(), at(15));
        assert_invariants(&window);
    }

    #[test]
    fn extending_to_a_time_inside_the_extent_changes_nothing() {
        let mut window = window();
        let before = window.clone();
        window.extend_to(at(60));
        window.extend_to(at(30));
        window.extend_to(at(0));
        assert_eq!(window.extent(), before.extent());
        assert_eq!(window.visible(), before.visible());
    }

    #[test]
    fn set_visible_is_clamped_and_keeps_the_cursor_inside() {
        let mut window = window();
        window.set_current(at(10));
        window.set_visible(at(20)..=at(500));
        assert_eq!(*window.visible(), at(20)..=at(60));
        assert_eq!(window.current(), at(20));
    }

    #[test]
    fn visible_edges_never_cross_and_stay_in_extent() {
        let mut window = window();
        window.set_visible_start(at(40));
        window.set_visible_end(at(20));
        assert_eq!(*window.visible(), at(20)..=at(20));

        window.set_visible_end(at(500));
        assert_eq!(*window.visible(), at(20)..=at(60));
    }

    /// One randomly generated window operation, in epoch nanoseconds.
    #[derive(Clone, Debug)]
    enum Operation {
        SetCurrent(i64),
        SetVisible(i64, i64),
        SetVisibleStart(i64),
        SetVisibleEnd(i64),
        Zoom(f64, i64),
        Pan(i64),
        ExtendTo(i64),
    }

    /// A time near the epoch or anywhere in the `i64` range.
    fn time() -> impl Strategy<Value = i64> {
        prop_oneof![0_i64..200 * SECOND, any::<i64>()]
    }

    fn operation() -> impl Strategy<Value = Operation> {
        prop_oneof![
            time().prop_map(Operation::SetCurrent),
            (time(), time()).prop_map(|(a, b)| Operation::SetVisible(a, b)),
            time().prop_map(Operation::SetVisibleStart),
            time().prop_map(Operation::SetVisibleEnd),
            (0.01_f64..100.0, time()).prop_map(|(factor, around)| Operation::Zoom(factor, around)),
            any::<i64>().prop_map(Operation::Pan),
            time().prop_map(Operation::ExtendTo),
        ]
    }

    /// A window over the extent between two nanosecond times.
    fn window_over(a: i64, b: i64) -> TimeWindow {
        TimeWindow::new(Timestamp::from_nanos(a)..=Timestamp::from_nanos(b))
    }

    proptest! {
        /// Any sequence of operations on any extent preserves the invariants.
        #[test]
        fn invariants_hold_after_any_operation_sequence(
            extent_start in time(),
            extent_end in time(),
            operations in proptest::collection::vec(operation(), 0..32),
        ) {
            let mut window = window_over(extent_start, extent_end);
            assert_invariants(&window);
            for operation in operations {
                match operation {
                    Operation::SetCurrent(time) => window.set_current(Timestamp::from_nanos(time)),
                    Operation::SetVisible(start, end) => {
                        window.set_visible(Timestamp::from_nanos(start)..=Timestamp::from_nanos(end));
                    }
                    Operation::SetVisibleStart(time) => {
                        window.set_visible_start(Timestamp::from_nanos(time));
                    }
                    Operation::SetVisibleEnd(time) => {
                        window.set_visible_end(Timestamp::from_nanos(time));
                    }
                    Operation::Zoom(factor, around) => {
                        window.zoom(factor, Timestamp::from_nanos(around));
                    }
                    Operation::Pan(shift) => window.pan(shift),
                    Operation::ExtendTo(time) => window.extend_to(Timestamp::from_nanos(time)),
                }
                assert_invariants(&window);
            }
        }

        /// A zoom leaves the span between the minimum and the extent, and a
        /// pan leaves it unchanged.
        #[test]
        fn zoom_bounds_the_span_and_pan_keeps_it(
            extent_start in time(),
            extent_end in time(),
            factor in 0.01_f64..100.0,
            around in time(),
            shift in any::<i64>(),
        ) {
            let mut window = window_over(extent_start, extent_end);
            window.zoom(factor, Timestamp::from_nanos(around));
            let span = visible_span(&window);
            let extent_span = span_of(window.extent());
            prop_assert!(span <= extent_span);
            prop_assert!(span >= MIN_VISIBLE_SPAN_NANOS.min(extent_span));
            window.pan(shift);
            prop_assert_eq!(visible_span(&window), span);
        }
    }
}
