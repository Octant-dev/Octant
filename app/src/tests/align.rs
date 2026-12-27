//! # Alignment Tests
//!
//! Aligning a source through the real app: the Align form on an event of each
//! of two recordings, the form by a typed time, the reset, and the badge the
//! Sources panel shows for a moved source.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/align.rs` | Tests | Arturo de los Rios | 2026-12-06 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `aligning_on_two_events_moves_the_source_so_that_they_coincide` | test | the form's two lists and its button, the offset, the events at one time |
//! | `a_typed_offset_is_set_and_reset_through_the_form` | test | the field, a bad entry, the reset |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless`, `open_in_one_plot` from `app/src/tests/mod.rs`; `recording_with_events` from `app/src/tests/events.rs` |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::events::{event, recording_with_events};
use super::{headless, open_in_one_plot};
use crate::tests::Folder;
use crate::ui::regions::align_form::{
    ALIGN, ALIGN_BY_TIME, ALIGN_ON_EVENTS, ALIGN_RESET, BAD_OFFSET, OFFSET_FIELD,
};
use eframe::egui;
use egui_kittest::kittest::Queryable;

#[test]
fn aligning_on_two_events_moves_the_source_so_that_they_coincide() {
    let folder = Folder::new("align-events");
    let a = recording_with_events(&folder, "a", &[event(100, "theirs")]);
    let b = recording_with_events(&folder, "b", &[event(125, "mine")]);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    harness.get_by_label("b.octrec").click_secondary();
    harness.run();
    harness.get_by_label(ALIGN).click();
    harness.run();
    assert!(
        harness.query_by_label(ALIGN_ON_EVENTS).is_some(),
        "the button is there"
    );
    harness.get_by_label_contains("mine").click();
    harness.run();
    harness.get_by_label_contains("theirs").click();
    harness.run();
    harness.get_by_label(ALIGN_ON_EVENTS).click();
    harness.run();
    let state = &harness.state().state;
    assert_eq!(state.source_offset("b"), -250_000_000);
    assert_eq!(state.source_offset("a"), 0);
    let channels: Vec<_> = state
        .sources()
        .iter()
        .flat_map(|source| source.channels.iter().map(|channel| channel.id().clone()))
        .collect();
    let times: Vec<_> = state
        .events_among(&channels)
        .iter()
        .map(|event| event.at)
        .collect();
    assert_eq!(times.len(), 2);
    assert_eq!(times[0], times[1], "the two events are at one time");
    assert!(
        harness.query_by_label_contains("-250 ms").is_some(),
        "the Sources panel names the offset"
    );
}

#[test]
fn a_typed_offset_is_set_and_reset_through_the_form() {
    let folder = Folder::new("align-typed");
    let a = recording_with_events(&folder, "a", &[]);
    let b = recording_with_events(&folder, "b", &[]);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    let open = |harness: &mut egui_kittest::Harness<'_, crate::app::OctantApp>| {
        harness.get_by_label("b.octrec").click_secondary();
        harness.run();
        harness.get_by_label(ALIGN).click();
        harness.run();
    };
    open(&mut harness);
    let field = harness.get_by_role_and_label(egui::accesskit::Role::TextInput, OFFSET_FIELD);
    field.click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, OFFSET_FIELD)
        .type_text("soon");
    harness.run();
    harness.get_by_label(ALIGN_BY_TIME).click();
    harness.run();
    assert!(harness.query_by_label(BAD_OFFSET).is_some(), "says why");
    assert_eq!(harness.state().state.source_offset("b"), 0);
    harness.key_press(egui::Key::Escape);
    harness.run();
    open(&mut harness);
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, OFFSET_FIELD)
        .click();
    harness.run();
    harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, OFFSET_FIELD)
        .type_text("1.5 s");
    harness.run();
    harness.get_by_label(ALIGN_BY_TIME).click();
    harness.run();
    assert_eq!(harness.state().state.source_offset("b"), 1_500_000_000);
    open(&mut harness);
    harness.get_by_label(ALIGN_RESET).click();
    harness.run();
    assert_eq!(harness.state().state.source_offset("b"), 0);
}

#[test]
fn a_source_moved_past_the_visible_range_draws_nothing_there_and_one_half_in_draws_its_half() {
    use crate::state::align;
    use crate::state::Intent;
    use octant_origin::{Channel, ChannelId, Timestamp};

    let at = |millis: i64| Timestamp::from_nanos(millis * 1_000_000);
    let channel = Channel::float(
        ChannelId::parse("a/x").unwrap(),
        (0..100_i64).map(|step| (at(step * 10), step as f64)),
    );
    // The source spans 0 to 990 ms; the views show 0 to 500 ms.
    let visible = at(0)..=at(500);
    let points_in = |offset_ms: i64| {
        align::visible_points(&channel, offset_ms * 1_000_000, &visible, 1_000)
            .points
            .iter()
            .map(|point| point.time)
            .collect::<Vec<_>>()
    };
    // Past the end of the range, and before its start: nothing in it. (The
    // trace may keep the sample next to the range, which the plot clips.)
    for offset in [10_000, -10_000] {
        let points = points_in(offset);
        assert!(points.len() <= 2, "{offset}: {points:?}");
        assert!(
            points.iter().all(|time| !visible.contains(time)),
            "{offset}: {points:?}"
        );
    }
    // Half in: the half that is, in the views' times, and at most the samples
    // next to the range's ends past it.
    let half = points_in(250);
    assert!(half.iter().any(|time| visible.contains(time)));
    assert!(
        half.iter().all(|time| (at(240)..=at(510)).contains(time)),
        "{half:?}"
    );
    assert!(half.len() < 100);

    // Through the app: the extent follows the offset, the range stays, and the
    // frame draws without a trace for the source that is not in it.
    let folder = Folder::new("align-past-extent");
    let a = recording_with_events(&folder, "a", &[event(100, "theirs")]);
    let b = recording_with_events(&folder, "b", &[event(125, "mine")]);
    let mut harness = headless();
    open_in_one_plot(&mut harness, vec![a, b]);
    harness.run();
    let state = &mut harness.state_mut().state;
    let b_channel = state
        .sources()
        .iter()
        .find(|source| source.name == "b")
        .map(|source| source.channels[0].id().clone())
        .unwrap();
    let id = state
        .sources()
        .iter()
        .position(|source| source.name == "b")
        .unwrap();
    let before = state.time().unwrap().extent().clone();
    state.apply(Intent::SetOffset {
        source: state.sources()[id].name.clone(),
        offset_ns: 3_600_000_000_000,
    });
    let after = state.time().unwrap().extent().clone();
    assert!(after.end() > before.end(), "the extent follows the offset");
    state.apply(Intent::SetVisibleRange(before.clone()));
    harness.run();
    // Nothing of `b` lies in the range the views show.
    let state = &harness.state().state;
    let channel = state.channel(&b_channel).unwrap();
    let offset = state.offset_of(&b_channel);
    assert_eq!(offset, 3_600_000_000_000);
    let visible = state.time().unwrap().visible().clone();
    let trace = align::visible_points(channel, offset, &visible, 1_000);
    assert!(
        trace
            .points
            .iter()
            .all(|point| !visible.contains(&point.time)),
        "no point of it inside the range"
    );
}
