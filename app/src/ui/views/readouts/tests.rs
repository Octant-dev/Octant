//! # Readouts: Tests
//!
//! Tests of what a card says, of how short a number is, and of how long its
//! digits hold.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/tests.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | tests | `#[test]` | headlines by size; the card of each kind of channel, with no sample, in a gap and missing; digits that hold, and what does not |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::card`], [`super::headline`](super::headline::headline), [`super::hold`] |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;
use super::headline::headline;
use super::hold::Hold;
use crate::state::limits::LimitSet;
use crate::state::views::CardStyle;
use crate::ui::views::plot::legend::NO_DATA;
use crate::ui::widgets::Icon;
use octant_origin::{Channel, ChannelId, ChannelMeta, LimitLevel, Limits, Timestamp, Value};
use std::time::Duration;

fn at(millis: u64) -> Timestamp {
    Timestamp::UNIX_EPOCH + Duration::from_millis(millis)
}

fn id(path: &str) -> ChannelId {
    ChannelId::parse(path).unwrap()
}

fn pressure() -> Channel {
    Channel::float(
        id("chamber/pressure"),
        [(at(0), 22.0), (at(1_000), 36.0), (at(2_000), -1.0)],
    )
    .with_label("Chamber pressure")
    .with_meta(ChannelMeta {
        unit: Some("bar".to_owned()),
        ..ChannelMeta::default()
    })
}

#[test]
fn headline_numbers_shorten_with_magnitude() {
    let number = |value: f64| headline(Value::Float(value));
    assert_eq!(number(0.75), "0.75");
    assert_eq!(number(1.543), "1.54");
    assert_eq!(number(22.151), "22.2");
    assert_eq!(number(605.209), "605.2");
    assert_eq!(number(2_840.4), "2,840");
    assert_eq!(number(1_234_567.0), "1,234,567");
    assert_eq!(number(-12_840.5), "-12,840");
}

#[test]
fn headline_precision_follows_the_rounded_magnitude() {
    let number = |value: f64| headline(Value::Float(value));
    assert_eq!(number(9.994), "9.99");
    assert_eq!(number(9.996), "10.0");
    assert_eq!(number(999.94), "999.9");
    assert_eq!(number(999.96), "1,000");
    // 9.995 is stored as 9.99499…: it rounds to 9.99, so two decimals.
    assert_eq!(number(9.995), "9.99");
    assert_eq!(number(-9.996), "-10.0");
}

#[test]
fn headlines_never_show_a_negative_zero() {
    assert_eq!(headline(Value::Float(-0.001)), "0.00");
    assert_eq!(headline(Value::Float(-0.2)), "-0.20");
}

#[test]
fn the_card_of_a_float_shows_value_unit_path_and_time() {
    let card = Card::read((&pressure(), 0), Some(at(500)), Timestamp::UNIX_EPOCH);
    assert_eq!(card.label, "CHAMBER PRESSURE");
    assert_eq!(card.value, "22.0");
    assert_eq!(card.unit, "BAR");
    assert_eq!(card.detail, "chamber/pressure");
    assert_eq!(card.time, "0.000 s");
    assert_eq!(card.icon, Icon::TimeSeries);
    assert!(!card.missing);
}

#[test]
fn the_card_of_an_integer_groups_thousands() {
    let channel = Channel::integer(id("a/count"), [(at(0), 1_234_567)]);
    let card = Card::read((&channel, 0), None, Timestamp::UNIX_EPOCH);
    assert_eq!(card.value, "1,234,567");
    assert_eq!(card.unit, "");
    assert_eq!(card.icon, Icon::TimeSeries);
}

#[test]
fn the_card_of_an_on_off_channel_reads_true_or_false() {
    let channel = Channel::boolean(id("a/valve"), [(at(0), true), (at(1_000), false)]);
    let on = Card::read((&channel, 0), Some(at(500)), Timestamp::UNIX_EPOCH);
    let off = Card::read((&channel, 0), Some(at(1_000)), Timestamp::UNIX_EPOCH);
    assert_eq!((on.value.as_str(), off.value.as_str()), ("true", "false"));
    assert_eq!(on.icon, Icon::StateTimeline);
}

#[test]
fn the_card_of_a_state_channel_reads_its_label() {
    let channel = Channel::state(
        id("a/mode"),
        vec!["IDLE".to_owned(), "BURN".to_owned()],
        [(at(0), 0), (at(1_000), 1)],
    )
    .unwrap();
    let card = Card::read((&channel, 0), Some(at(1_000)), Timestamp::UNIX_EPOCH);
    assert_eq!(card.value, "BURN");
    assert_eq!(card.time, "1.000 s");
    assert_eq!(card.icon, Icon::StateTimeline);
}

#[test]
fn a_card_before_the_first_sample_has_no_value() {
    let late = Channel::float(id("a/b"), [(at(5_000), 1.0)]);
    let card = Card::read((&late, 0), Some(at(0)), Timestamp::UNIX_EPOCH);
    assert_eq!(
        card.value, NO_DATA,
        "the pointer is before its first sample"
    );
    assert_eq!(card.time, NO_DATA, "the footer says so too");
    // With no pointer a channel that has samples shows its last; one with
    // none shows the dash.
    let last = Card::read((&late, 0), None, Timestamp::UNIX_EPOCH);
    assert_eq!(last.value, "1.00");
    let empty = Channel::float(id("a/e"), std::iter::empty::<(Timestamp, f64)>());
    assert_eq!(
        Card::read((&empty, 0), None, Timestamp::UNIX_EPOCH).value,
        "—"
    );
}

#[test]
fn the_card_of_a_missing_channel_is_marked_missing() {
    let card = Card::missing(&id("rig/pressure"), "missing");
    assert_eq!(card.label, "PRESSURE");
    assert_eq!(card.value, "—");
    assert_eq!(card.detail, "rig/pressure");
    assert_eq!(card.time, "missing");
    assert!(card.missing);
    let said = Card::missing(&id("bd/lat"), "missing: bd sent no header");
    assert_eq!(said.time, "missing: bd sent no header");
}

#[test]
fn a_card_reads_the_hover_time_when_there_is_one_else_the_last_sample() {
    let origin = Timestamp::UNIX_EPOCH;
    let hovered = Card::read((&pressure(), 0), Some(at(1_200)), origin);
    assert_eq!(
        (hovered.value.as_str(), hovered.time.as_str()),
        ("36.0", "1.000 s")
    );
    let resting = Card::read((&pressure(), 0), None, origin);
    assert_eq!(
        (resting.value.as_str(), resting.time.as_str()),
        ("-1.00", "2.000 s")
    );
}

#[test]
fn a_card_in_a_gap_or_after_the_last_sample_says_no_data() {
    // Samples every 100 ms, then a 2 s gap, then two more.
    let gapped = Channel::float(
        id("a/gapped"),
        [
            (at(0), 1.0),
            (at(100), 2.0),
            (at(200), 3.0),
            (at(300), 4.0),
            (at(2_300), 5.0),
            (at(2_400), 6.0),
        ],
    );
    let origin = Timestamp::UNIX_EPOCH;
    for time in [at(1_300), at(9_000)] {
        let card = Card::read((&gapped, 0), Some(time), origin);
        assert_eq!(
            (card.value.as_str(), card.time.as_str()),
            (NO_DATA, NO_DATA),
            "at {time:?}"
        );
    }
    let inside = Card::read((&gapped, 0), Some(at(150)), origin);
    assert_eq!(
        (inside.value.as_str(), inside.time.as_str()),
        ("2.00", "0.100 s")
    );
}

#[test]
fn a_channel_with_no_samples_has_no_last_sample() {
    let empty = Channel::float(id("a/none"), []);
    let card = Card::read((&empty, 0), None, Timestamp::UNIX_EPOCH);
    assert_eq!(
        (card.value.as_str(), card.time.as_str()),
        ("—", "no value yet")
    );
}

/// A gauge card of a channel whose samples every 10 ms are `values`, read
/// at its last, with a range of 0 to 100 and a warning above 50.
fn ranged_card(values: &[f64]) -> Card {
    let samples = values
        .iter()
        .enumerate()
        .map(|(index, value)| (at(10 * index as u64), *value));
    let channel = Channel::float(id("a/b"), samples);
    let limits = LimitSet {
        warning: Some(Limits::new(None, Some(50.0)).unwrap()),
        range: Some(Limits::new(Some(0.0), Some(100.0)).unwrap()),
        ..LimitSet::default()
    };
    Card::read((&channel, 0), None, Timestamp::UNIX_EPOCH).looked(
        &limits,
        || None,
        CardStyle::Gauge,
    )
}

#[test]
fn digits_change_at_most_once_in_a_quarter_second() {
    // A sample every 10 ms for a second, each a different number.
    let mut hold = Hold::default();
    let mut shown = Vec::new();
    for step in 0..100_u32 {
        let now = 10.0 + f64::from(step) * 0.01;
        let mut card = ranged_card(&[1.0 + f64::from(step)]);
        hold.apply(now, &mut card, false);
        shown.push((now, card.value.clone()));
    }
    let changes: Vec<f64> = shown
        .windows(2)
        .filter(|pair| pair[0].1 != pair[1].1)
        .map(|pair| pair[1].0)
        .collect();
    assert!(changes.len() >= 3, "it does refresh: {changes:?}");
    assert!(
        changes
            .windows(2)
            .all(|pair| pair[1] - pair[0] >= 0.25 - 1e-9),
        "no two changes closer than 250 ms: {changes:?}"
    );
    for (index, start) in changes.iter().enumerate() {
        let window = shown
            .iter()
            .filter(|(time, _)| time >= start && *time < start + 0.25 - 1e-9);
        let distinct: std::collections::BTreeSet<_> =
            window.map(|(_, text)| text.clone()).collect();
        assert_eq!(distinct.len(), 1, "window {index} holds one reading");
    }
}

#[test]
fn the_arc_the_level_and_the_footer_of_a_held_card_are_not_held_but_its_digits_are() {
    let mut hold = Hold::default();
    let mut first = ranged_card(&[10.0]);
    assert_eq!(hold.apply(5.0, &mut first, false), None, "the first shows");
    assert_eq!(first.level, LimitLevel::Normal);
    // 40 ms later the sample is 80: past the warning, the arc nearly full.
    let mut second = ranged_card(&[80.0]);
    let live_fill = second.gauge.as_ref().unwrap().filled();
    let wait = hold.apply(5.04, &mut second, false);
    assert!(
        wait.is_some_and(|wait| (wait - 0.21).abs() < 1e-6),
        "{wait:?}"
    );
    assert_eq!(second.value, "10.0", "the digits hold");
    assert_eq!(second.level, LimitLevel::Warning, "the level does not");
    assert_eq!(second.gauge.as_ref().unwrap().filled(), live_fill);
    assert!(live_fill.is_some_and(|fill| fill > 0.79));
    // 250 ms after the first, the digits take the latest.
    let mut third = ranged_card(&[80.0]);
    assert_eq!(hold.apply(5.25, &mut third, false), None);
    assert_eq!(third.value, "80.0");
}

#[test]
fn a_state_or_an_on_off_value_shows_at_once_when_it_changes() {
    let channel = Channel::state(
        id("a/mode"),
        vec!["IDLE".to_owned(), "BURN".to_owned()],
        [(at(0), 0), (at(10), 1)],
    )
    .unwrap();
    let mut hold = Hold::default();
    let mut idle = Card::read((&channel, 0), Some(at(0)), Timestamp::UNIX_EPOCH);
    hold.apply(1.0, &mut idle, false);
    let mut burn = Card::read((&channel, 0), Some(at(10)), Timestamp::UNIX_EPOCH);
    assert_eq!(hold.apply(1.01, &mut burn, false), None);
    assert_eq!(burn.value, "BURN", "10 ms later, not 250 ms");
}

#[test]
fn under_a_plots_pointer_the_card_shows_the_value_there_every_frame_and_holds_again_after() {
    let mut hold = Hold::default();
    let mut resting = ranged_card(&[1.0]);
    hold.apply(0.0, &mut resting, false);
    for (step, text) in ["2.00", "3.00", "4.00"].into_iter().enumerate() {
        let mut card = ranged_card(&[f64::from(u32::try_from(step).unwrap()) + 2.0]);
        assert_eq!(
            hold.apply(0.01 * (step as f64 + 1.0), &mut card, true),
            None
        );
        assert_eq!(card.value, text, "every frame under the pointer");
    }
    // The pointer leaves: the latest sample at once, then the hold again.
    let mut left = ranged_card(&[9.0]);
    assert_eq!(hold.apply(0.05, &mut left, false), None);
    assert_eq!(left.value, "9.00");
    let mut after = ranged_card(&[10.0]);
    assert!(hold.apply(0.06, &mut after, false).is_some());
    assert_eq!(after.value, "9.00", "held for 250 ms from the return");
}
