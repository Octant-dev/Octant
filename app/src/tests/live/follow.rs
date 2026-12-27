//! # Tests of Views That Follow Live Data
//!
//! What the plots, the cards and the time line do while data comes: scales that
//! hold, sizes that stay, and the Live selector.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/follow.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | scales that hold | `#[test]` | a plot, a card and an XY view of all the live data while it grows |
//! | the Live selector | `#[test]` | absent without a live source, follows and resumes, fits the smallest window, and keeps a zoomed length as a choice |
//! | `the_list_of_a_panels_tabs_stays_open_while_live_data_arrives` | `#[test]` | a new frame does not close it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super`] (its helpers); the real shell |
//! | Used by | `cargo test` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::*;
use crate::state::views::{ReadoutsView, Stacking, ViewKind, XyView};
use crate::state::{Follow, Place, ViewId};
use crate::tests::arrange::{add, show};
use crate::ui::dock::tabs::{ADD_TAB_LABEL, OVERFLOW_ITEM_PREFIX, OVERFLOW_LABEL};
use crate::ui::regions::timeline::{
    FOLLOW_ALL, FOLLOW_OFF, LIVE_LABEL, LIVE_PREFIX, RESUME_LABEL, SHOW_ALL_LABEL,
};
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use crate::ui::views::readouts::seen::PLACED;
use crate::ui::views::xy::seen::SHOWN;

/// Gives the source of [`inject`] the lines from `first` up to `end`: a climb
/// with noise on it.
fn climb(harness: &mut Harness<'_, OctantApp>, id: u64, (first, end): (i64, i64)) {
    let start = 1_780_000_000_000_000_000_i64;
    let time = |line| Timestamp::from_nanos(start + line * 10_000_000);
    let value = |line| line as f64 + ((line * 7_919) % 1_013) as f64 / 10.0;
    let batch = ChannelSamples {
        channel: 0,
        times: (first..end).map(time).collect(),
        values: (first..end).map(value).collect(),
    };
    let state = &mut harness.state_mut().state;
    let _ = state.receive_live(LiveEvent::Samples {
        id: LiveId(id),
        batches: vec![batch],
    });
}

#[test]
fn a_plot_of_all_the_live_data_holds_its_scale_and_its_size_while_it_grows() {
    for stacking in [Stacking::Overlay, Stacking::Lanes] {
        let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
        let receiving = health(LinkState::Receiving, 100.0);
        inject(&mut harness, 0, "sim", 6_000, receiving);
        let state = &mut harness.state_mut().state;
        let view = ViewId(1);
        state.apply(Intent::SetStacking { view, stacking });
        state.apply(Intent::FollowAll);
        climb(&mut harness, 0, (6_000, 6_010));
        harness.run_steps(30);
        let (mut scales, mut widths) = (Vec::new(), Vec::new());
        // Ten seconds at 60 frames a second, with ten lines in every sixth.
        for frame in 0..600_i64 {
            if frame % 6 == 0 {
                let first = 6_010 + frame / 6 * 10;
                climb(&mut harness, 0, (first, first + 10));
            }
            harness.step();
            let axis = harness.get_by_label_contains(VALUE_AXIS_SUFFIX);
            scales.push(axis.accesskit_node().label().unwrap_or_default());
            widths.push(axis.rect().right());
        }
        // The labels of the axis say its scale.
        scales.dedup();
        assert!(scales.len() <= 4, "{stacking:?}: {scales:?}");
        widths.dedup();
        // A value with a digit more takes its room once, and keeps it.
        let grows = widths.windows(2).all(|two| two[0] < two[1]);
        assert!(widths.len() <= 2 && grows, "{stacking:?}: {widths:?}");
    }
}

#[test]
fn a_cards_unit_comes_back_to_a_shorter_number_and_the_size_stays() {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    inject(
        &mut harness,
        0,
        "sim",
        10,
        health(LinkState::Receiving, 100.0),
    );
    let kind = ViewKind::Readouts(ReadoutsView::default());
    let view = add(&mut harness, Place::Tab(ViewId(1)), kind);
    show(&mut harness, view, &["sim/temperature"]);
    harness.state_mut().state.apply(Intent::FollowAll);
    // Gives the channel the value `value`, and returns the room of the number and
    // its size after `frames` more frames.
    let mut line = 10;
    let mut placed = |value: f64, frames: usize| {
        let start = 1_780_000_000_000_000_000_i64;
        let _ = harness.state_mut().state.receive_live(LiveEvent::Samples {
            id: LiveId(0),
            batches: vec![ChannelSamples {
                channel: 0,
                times: vec![Timestamp::from_nanos(start + line * 10_000_000)],
                values: vec![value],
            }],
        });
        line += 1;
        harness.run_steps(frames);
        let placed = PLACED.with(|placed| placed.borrow().last().unwrap().2);
        (placed.headline.width(), placed.size)
    };
    // A card takes new digits four times a second: in 15 frames.
    let long = placed(12_345.0, 20);
    assert_eq!(placed(5.0, 20), long, "not at every change of the digits");
    let short = placed(5.0, 90);
    assert!(short.0 < long.0 * 0.8, "{short:?} after {long:?}");
    assert!(
        (short.1 - long.1).abs() < f32::EPSILON,
        "{short:?} {long:?}"
    );
    assert_eq!(placed(12_345.0, 20), long, "with the digits");
}

#[test]
fn an_xy_view_of_all_the_live_data_holds_its_axes_while_it_grows() {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    for (id, name) in [(0, "sim"), (1, "other")] {
        inject(
            &mut harness,
            id,
            name,
            6_000,
            health(LinkState::Receiving, 100.0),
        );
    }
    let kind = ViewKind::Xy(XyView::default());
    let view = add(&mut harness, Place::Tab(ViewId(1)), kind);
    let channels = ["sim/temperature", "other/temperature"];
    show(&mut harness, view, &channels);
    harness.state_mut().state.apply(Intent::FollowAll);
    let mut fits = Vec::new();
    // Eight seconds at 60 frames a second, with ten lines in every sixth.
    for frame in 0..480_i64 {
        if frame % 6 == 0 {
            let first = 6_000 + frame / 6 * 10;
            climb(&mut harness, 0, (first, first + 10));
            climb(&mut harness, 1, (first, first + 10));
        }
        harness.step();
        fits.extend(SHOWN.with(|shown| shown.borrow().as_ref().map(|shown| shown.fit)));
    }
    assert!(fits.len() > 470, "{} pictures", fits.len());
    // It makes room once, in the first second or so, and then stands still.
    let still = &fits[fits.len() - 380..];
    assert!(
        still.iter().all(|fit| *fit == still[0]),
        "{:?}",
        &still[..20]
    );
}

#[test]
fn the_live_selector_is_absent_without_a_live_source() {
    let harness = headless();
    assert!(harness
        .query_by_label(&format!("{LIVE_PREFIX}{FOLLOW_OFF}"))
        .is_none());
}

#[test]
fn the_live_selector_follows_and_resume_goes_back() {
    let mut harness = headless();
    inject(
        &mut harness,
        0,
        "sim",
        3_000,
        health(LinkState::Receiving, 100.0),
    );
    harness.run();
    harness.get_by_label(&format!("{LIVE_PREFIX}{FOLLOW_OFF}"));
    assert!(harness.query_by_label(RESUME_LABEL).is_none());
    harness.get_by_label(&format!("{LIVE_PREFIX}10 s")).click();
    harness.run_steps(2);
    let state = &harness.state().state;
    assert_eq!(state.follow(), Follow::On(Duration::from_secs(10)));
    let window = state.time().unwrap();
    let span = window
        .visible()
        .end()
        .duration_since(*window.visible().start());
    assert_eq!(span, Duration::from_secs(10));
    // The user pans: following pauses and Resume shows.
    harness.state_mut().state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -3_000_000_000,
    });
    harness.run_steps(2);
    harness.get_by_label(RESUME_LABEL).click();
    harness.run_steps(2);
    assert!(!harness.state().state.follow_paused());
    assert!(harness.query_by_label(RESUME_LABEL).is_none());
    // The other lengths and Off.
    harness
        .get_by_label(&format!("{LIVE_PREFIX}10 min"))
        .click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.follow(),
        Follow::On(Duration::from_secs(600))
    );
    harness.get_by_label(&format!("{LIVE_PREFIX}1 min")).click();
    harness.run_steps(2);
    assert_eq!(
        harness.state().state.follow(),
        Follow::On(Duration::from_secs(60))
    );
    harness
        .get_by_label(&format!("{LIVE_PREFIX}{FOLLOW_OFF}"))
        .click();
    harness.run_steps(2);
    assert_eq!(harness.state().state.follow(), Follow::Off);
}

#[test]
fn the_selector_and_resume_fit_the_timeline_at_the_smallest_window() {
    let minimum = crate::theme::MIN_WINDOW_SIZE;
    let mut harness = headless_with(minimum, 1.0, BlankScreenshots);
    inject(
        &mut harness,
        0,
        "sim",
        9_000,
        health(LinkState::Receiving, 100.0),
    );
    harness
        .state_mut()
        .state
        .apply(Intent::SetFollow(Some(Duration::from_secs(10))));
    // A zoom makes a custom length, a pan then pauses: every item shows.
    harness.state_mut().state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 3.7,
        around: Timestamp::from_nanos(1_780_000_000_000_000_000),
    });
    harness.state_mut().state.apply(Intent::Pan {
        view: ViewId(1),
        shift: -1,
    });
    harness.run_steps(3);
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, minimum);
    let names = [
        format!("{LIVE_PREFIX}{FOLLOW_OFF}"),
        format!("{LIVE_PREFIX}10 s"),
        format!("{LIVE_PREFIX}1 min"),
        format!("{LIVE_PREFIX}10 min"),
        format!("{LIVE_PREFIX}37 s"),
        format!("{LIVE_PREFIX}{FOLLOW_ALL}"),
        RESUME_LABEL.to_owned(),
        SHOW_ALL_LABEL.to_owned(),
    ];
    let mut rects: Vec<egui::Rect> = names
        .iter()
        .map(|name| harness.get_by_label(name).rect())
        .collect();
    rects.push(harness.get_by_label(LIVE_LABEL).rect());
    for rect in &rects {
        assert!(
            window.contains_rect(*rect),
            "{rect:?} is outside {window:?}"
        );
    }
    // Nothing overlaps, and the timeline's own title and range are still there.
    for (index, rect) in rects.iter().enumerate() {
        for other in &rects[index + 1..] {
            let shared = rect.intersect(*other);
            assert!(
                shared.width() <= 0.5 || shared.height() <= 0.5,
                "{rect:?} overlaps {other:?}"
            );
        }
    }
    harness.get_by_label("Timeline");
    harness.get_by_label_contains(" \u{2013} ");
}

#[test]
fn a_zoomed_length_is_one_more_selected_choice_until_another_is_chosen_and_all_is_selectable() {
    let mut harness = headless();
    inject(
        &mut harness,
        0,
        "sim",
        9_000,
        health(LinkState::Receiving, 100.0),
    );
    harness.state_mut().state.apply(Intent::Zoom {
        view: ViewId(1),
        factor: 3.7,
        around: Timestamp::from_nanos(1_780_000_000_000_000_000),
    });
    harness.run_steps(3);
    let custom = format!("{LIVE_PREFIX}37 s");
    let after_ten = harness.get_by_label(&custom).rect();
    let ten_min = harness.get_by_label(&format!("{LIVE_PREFIX}10 min")).rect();
    let all = harness
        .get_by_label(&format!("{LIVE_PREFIX}{FOLLOW_ALL}"))
        .rect();
    assert!(
        ten_min.right() <= after_ten.left() + 0.5 && after_ten.right() <= all.left() + 0.5,
        "the custom length stands after 10 min and before All"
    );
    let Follow::On(length) = harness.state().state.follow() else {
        panic!("not following a length");
    };
    assert!((length.as_secs_f64() - 37.0).abs() < 0.001, "{length:?}");
    // Choosing another length removes it.
    harness.get_by_label(&format!("{LIVE_PREFIX}1 min")).click();
    harness.run_steps(3);
    assert!(harness.query_by_label(&custom).is_none(), "it went");
    assert_eq!(
        harness.state().state.follow(),
        Follow::On(Duration::from_secs(60))
    );
    // All is selectable, and the window is then the whole extent.
    harness
        .get_by_label(&format!("{LIVE_PREFIX}{FOLLOW_ALL}"))
        .click();
    harness.run_steps(3);
    let state = &harness.state().state;
    assert_eq!(state.follow(), Follow::All);
    let window = state.time().unwrap();
    assert_eq!(window.visible(), window.extent());
}

#[test]
fn the_list_of_a_panels_tabs_stays_open_while_live_data_arrives() {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    let receiving = health(LinkState::Receiving, 100.0);
    inject(&mut harness, 0, "sim", 6_000, receiving);
    harness.run_steps(5);
    for _ in 1..20 {
        harness.get_by_label(ADD_TAB_LABEL).click();
        harness.run_steps(3);
    }
    // One press of the pointer itself, with new samples in every frame.
    let button = harness.get_by_label(OVERFLOW_LABEL).rect().center();
    harness.event(egui::Event::PointerMoved(button));
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: button,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
    }
    for frame in 0..30 {
        climb(&mut harness, 0, (6_000 + frame, 6_001 + frame));
        harness.step();
        let listed = harness.query_all_by_label_contains(OVERFLOW_ITEM_PREFIX);
        assert_eq!(listed.count(), 20, "frame {frame}");
    }
}
