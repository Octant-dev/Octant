//! # Measurement Cursors
//!
//! Defines [`Cursors`], the two measurement cursors A and B, and
//! [`CursorId`]. The cursors are times on the shared time axis, so every view
//! draws them at the same place, like the visible range. They are not saved
//! in the workspace file.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/cursors.rs` | State | Arturo de los Rios | 2026-11-16 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`CursorId`] | enum | `A` or `B` |
//! | [`Cursors`] | struct | the two cursors, each set or not |
//! | [`Cursors::get`] | fn | read accessor: cursor A or B, if placed |
//! | [`Cursors::delta`] | fn | B minus A in nanoseconds, signed; `None` unless both are set |
//! | [`Cursors::set`] | fn | places a cursor, clamped to the extent (not the visible range) |
//! | [`Cursors::clamp_to`] | fn | clamps both set cursors to a new extent |
//! | [`Cursors::clear`] | fn | removes both |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`TimeRange`], [`Timestamp`] from `octant_origin` |
//! | Used by | [`super::AppState`] (owns one, changes it through intents), the workspace page (reads and draws it) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::{TimeRange, Timestamp};

/// One of the two measurement cursors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CursorId {
    /// The first cursor.
    A,
    /// The second cursor.
    B,
}

/// The two measurement cursors; each is placed or not.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Cursors {
    /// Cursor A.
    a: Option<Timestamp>,
    /// Cursor B.
    b: Option<Timestamp>,
}

impl Cursors {
    /// No cursor placed: what a view without cursors has.
    pub(crate) const NONE: Self = Self { a: None, b: None };

    /// Returns the cursor `which`.
    pub(crate) fn get(&self, which: CursorId) -> Option<Timestamp> {
        match which {
            CursorId::A => self.a,
            CursorId::B => self.b,
        }
    }

    /// Returns B minus A in nanoseconds (negative when B is before A), or
    /// `None` unless both are set.
    pub(crate) fn delta(&self) -> Option<i128> {
        let (a, b) = (self.a?, self.b?);
        Some(i128::from(b.as_nanos()) - i128::from(a.as_nanos()))
    }

    /// Places the cursor `which` at `at`, clamped to `extent`. A cursor out
    /// of the visible range but inside the extent stays where it is put.
    pub(crate) fn set(&mut self, which: CursorId, at: Timestamp, extent: &TimeRange) {
        let at = at.clamp(*extent.start(), *extent.end());
        match which {
            CursorId::A => self.a = Some(at),
            CursorId::B => self.b = Some(at),
        }
    }

    /// Clamps each set cursor to `extent`, after the extent changed.
    pub(crate) fn clamp_to(&mut self, extent: &TimeRange) {
        for cursor in [&mut self.a, &mut self.b] {
            *cursor = cursor.map(|at| at.clamp(*extent.start(), *extent.end()));
        }
    }

    /// Removes both cursors.
    pub(crate) fn clear(&mut self) {
        *self = Self::default();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_nanos(seconds * 1_000_000_000)
    }

    fn extent(from: i64, to: i64) -> TimeRange {
        at(from)..=at(to)
    }

    #[test]
    fn cursors_are_clamped_to_the_extent() {
        let mut cursors = Cursors::default();
        cursors.set(CursorId::A, at(-5), &extent(0, 10));
        cursors.set(CursorId::B, at(50), &extent(0, 10));
        assert_eq!(
            (cursors.get(CursorId::A), cursors.get(CursorId::B)),
            (Some(at(0)), Some(at(10)))
        );
        cursors.set(CursorId::A, at(3), &extent(0, 10));
        assert_eq!(cursors.get(CursorId::A), Some(at(3)));
    }

    #[test]
    fn the_delta_is_signed_and_needs_both() {
        let mut cursors = Cursors::default();
        assert_eq!(cursors.delta(), None);
        cursors.set(CursorId::A, at(2), &extent(0, 10));
        assert_eq!(cursors.delta(), None, "one cursor is not enough");
        cursors.set(CursorId::B, at(5), &extent(0, 10));
        assert_eq!(cursors.delta(), Some(3_000_000_000));
        cursors.set(CursorId::B, at(1), &extent(0, 10));
        assert_eq!(cursors.delta(), Some(-1_000_000_000));
    }

    #[test]
    fn the_delta_does_not_overflow_at_the_ends_of_time() {
        let mut cursors = Cursors::default();
        let all = Timestamp::MIN..=Timestamp::MAX;
        cursors.set(CursorId::A, Timestamp::MIN, &all);
        cursors.set(CursorId::B, Timestamp::MAX, &all);
        assert_eq!(cursors.delta(), Some(i128::from(u64::MAX)));
    }

    #[test]
    fn a_new_extent_clamps_again() {
        let mut cursors = Cursors::default();
        cursors.set(CursorId::A, at(2), &extent(0, 10));
        cursors.set(CursorId::B, at(9), &extent(0, 10));
        cursors.clamp_to(&extent(3, 6));
        assert_eq!(
            (cursors.get(CursorId::A), cursors.get(CursorId::B)),
            (Some(at(3)), Some(at(6)))
        );
        cursors.clamp_to(&extent(0, 20));
        assert_eq!(
            (cursors.get(CursorId::A), cursors.get(CursorId::B)),
            (Some(at(3)), Some(at(6))),
            "growing moves nothing"
        );
    }

    #[test]
    fn clearing_removes_both() {
        let mut cursors = Cursors::default();
        cursors.set(CursorId::A, at(2), &extent(0, 10));
        cursors.clear();
        assert_eq!(cursors, Cursors::default());
    }
}
