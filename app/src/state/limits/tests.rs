//! # Limits Tests
//!
//! The range rule, the checks of a set, the level of a value and the text of the six fields, without a window.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/state/limits/tests.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | the tests | `#[test]` fns | named for what they show, each traced by an LLR in `requirements/` |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (the limit set) |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;

#[allow(clippy::unnecessary_wraps, reason = "the sets take an Option")]
fn limits(low: Option<f64>, high: Option<f64>) -> Option<Limits> {
    Some(Limits::new(low, high).unwrap())
}

fn set(warning: Option<Limits>, alarm: Option<Limits>, range: Option<Limits>) -> LimitSet {
    LimitSet {
        warning,
        alarm,
        range,
        ..LimitSet::default()
    }
}

#[test]
fn the_range_is_the_channels_own_first() {
    let all = set(
        limits(Some(10.0), Some(20.0)),
        limits(Some(0.0), Some(30.0)),
        Some(Limits::range(-50.0, 50.0).unwrap()),
    );
    assert_eq!(all.card_range(Some((1.0, 2.0))), Some((-50.0, 50.0)));
}

#[test]
fn without_a_range_the_alarm_limits_when_both_sides_are_set() {
    let both = set(
        limits(Some(10.0), Some(20.0)),
        limits(Some(0.0), Some(30.0)),
        None,
    );
    assert_eq!(both.card_range(Some((1.0, 2.0))), Some((0.0, 30.0)));
    // An alarm with one side only is not an outer limit: the warning is.
    let one_side = set(
        limits(Some(10.0), Some(20.0)),
        limits(Some(0.0), None),
        None,
    );
    assert_eq!(one_side.card_range(Some((1.0, 2.0))), Some((10.0, 20.0)));
}

#[test]
fn without_alarm_limits_the_warning_limits_when_both_sides_are_set() {
    let warning = set(limits(Some(10.0), Some(20.0)), None, None);
    assert_eq!(warning.card_range(None), Some((10.0, 20.0)));
}

#[test]
fn without_either_the_values_seen_when_they_differ() {
    let one_side = set(limits(Some(10.0), None), limits(None, Some(30.0)), None);
    assert_eq!(one_side.card_range(Some((4.0, 9.0))), Some((4.0, 9.0)));
    let nothing = LimitSet::default();
    assert_eq!(nothing.card_range(Some((4.0, 9.0))), Some((4.0, 9.0)));
}

#[test]
fn with_nothing_there_is_no_range() {
    let nothing = LimitSet::default();
    assert_eq!(nothing.card_range(None), None);
    // A channel that never changed, or never held a number, has no span.
    assert_eq!(nothing.card_range(Some((5.0, 5.0))), None);
    assert_eq!(nothing.card_range(Some((f64::NAN, 5.0))), None);
    assert_eq!(nothing.card_range(Some((0.0, f64::INFINITY))), None);
}

#[test]
fn bounds_are_each_set_bound_with_its_level_lowest_first() {
    let all = set(
        limits(Some(10.0), Some(20.0)),
        limits(Some(0.0), None),
        None,
    );
    assert_eq!(
        all.bounds(),
        vec![
            (0.0, LimitLevel::Alarm),
            (10.0, LimitLevel::Warning),
            (20.0, LimitLevel::Warning),
        ]
    );
    assert!(LimitSet::default().bounds().is_empty());
}

#[test]
fn a_set_levels_a_value_as_the_core_check_does() {
    let all = set(
        limits(Some(10.0), Some(20.0)),
        limits(Some(0.0), Some(30.0)),
        None,
    );
    assert_eq!(all.level(15.0), LimitLevel::Normal);
    assert_eq!(all.level(25.0), LimitLevel::Warning);
    assert_eq!(all.level(-1.0), LimitLevel::Alarm);
    assert_eq!(all.level(f64::NAN), LimitLevel::Normal);
}

#[test]
fn a_set_the_user_types_is_read_and_an_empty_field_is_no_bound() {
    let read = LimitSet::from_text(&["10", "20", " 0 ", "30.5", "-50", "50", ""]).unwrap();
    assert_eq!(read.warning, limits(Some(10.0), Some(20.0)));
    assert_eq!(read.alarm, limits(Some(0.0), Some(30.5)));
    assert_eq!(read.range, Some(Limits::range(-50.0, 50.0).unwrap()));
    let partial = LimitSet::from_text(&["", "20", "", "", "", "", ""]).unwrap();
    assert_eq!(partial.warning, limits(None, Some(20.0)));
    assert_eq!((partial.alarm, partial.range), (None, None));
    assert_eq!(LimitSet::from_text(&[""; 7]).unwrap(), LimitSet::default());
}

#[test]
fn what_is_written_reads_back() {
    let all = set(
        limits(Some(10.5), Some(20.0)),
        limits(Some(0.0), Some(30.0)),
        Some(Limits::range(-50.0, 1e6).unwrap()),
    );
    let all = LimitSet {
        hold: Duration::from_millis(2_500),
        ..all
    };
    let texts = all.texts();
    let refs: [&str; 7] = std::array::from_fn(|index| texts[index].as_str());
    assert_eq!(LimitSet::from_text(&refs).unwrap(), all);
}

#[test]
fn each_refusal_names_its_field_and_gives_its_reason() {
    let refused = |texts: [&str; 7]| LimitSet::from_text(&texts).unwrap_err();
    let error = |field, reason| LimitError { field, reason };
    assert_eq!(
        refused(["x", "", "", "", "", "", ""]),
        error(LimitField::WarningLow, NOT_A_NUMBER)
    );
    assert_eq!(
        refused(["", "NaN", "", "", "", "", ""]),
        error(LimitField::WarningHigh, NOT_A_NUMBER)
    );
    assert_eq!(
        refused(["", "", "", "inf", "", "", ""]),
        error(LimitField::AlarmHigh, NOT_A_NUMBER)
    );
    assert_eq!(
        refused(["20", "10", "", "", "", "", ""]),
        error(LimitField::WarningHigh, LOW_ABOVE_HIGH)
    );
    // The alarm inside the warning, on each side.
    assert_eq!(
        refused(["10", "20", "11", "30", "", "", ""]),
        error(LimitField::AlarmLow, ALARM_LOW_INSIDE)
    );
    assert_eq!(
        refused(["10", "20", "0", "19", "", "", ""]),
        error(LimitField::AlarmHigh, ALARM_HIGH_INSIDE)
    );
    assert_eq!(
        refused(["", "", "", "", "5", "5", ""]),
        error(LimitField::RangeMax, MIN_NOT_BELOW_MAX)
    );
    assert_eq!(
        refused(["", "", "", "", "6", "5", ""]),
        error(LimitField::RangeMax, MIN_NOT_BELOW_MAX)
    );
    assert_eq!(
        refused(["", "", "", "", "1", "", ""]),
        error(LimitField::RangeMax, RANGE_NEEDS_BOTH)
    );
    assert_eq!(
        refused(["", "", "", "", "", "1", ""]),
        error(LimitField::RangeMin, RANGE_NEEDS_BOTH)
    );
    for hold in ["-1", "86401", "1e300"] {
        assert_eq!(
            refused(["", "", "", "", "", "", hold]),
            error(LimitField::Hold, HOLD_OUT_OF_RANGE)
        );
    }
}

#[test]
fn an_alarm_on_a_side_the_warning_leaves_open_is_fine() {
    assert!(LimitSet::from_text(&["", "20", "0", "30", "", "", ""]).is_ok());
    assert!(LimitSet::from_text(&["10", "20", "", "30", "", "", ""]).is_ok());
    // Touching is not inside.
    assert!(LimitSet::from_text(&["10", "20", "10", "20", "", "", ""]).is_ok());
}
