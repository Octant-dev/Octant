//! # Tests of the Rows of Live Sources
//!
//! What a live source and a waiting connection say in the Sources panel and in
//! the status bar, at every width.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/live/rows.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_pending_connection_hides_the_welcome_page_and_shows_connecting_in_the_status_bar`, `a_pending_row_with_a_long_name_never_overlaps_at_any_panel_width` | `#[test]` | the empty-state and status-bar rules; the row at the default and the minimum width |
//! | `a_stale_source_says_stale_in_its_row_and_the_status_bar_shows_the_worst_of_three`, `the_status_bar_shows_the_rate_and_what_was_dropped` | `#[test]` | the link's word in the row and the worst state, rate and drops in the top bar |
//! | `a_long_name_never_overlaps_the_link_word_or_disconnect_at_any_panel_width`, `the_name_row_does_not_move_as_the_count_and_the_rate_change` | `#[test]` | the row keeps its places at every width and while its numbers change |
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
use crate::ui::regions::workspace::welcome::TITLE;
use octant_origin::ingest::{LiveEnd, LiveStats};

#[test]
fn a_stale_source_says_stale_in_its_row_and_the_status_bar_shows_the_worst_of_three() {
    let minimum = crate::theme::MIN_WINDOW_SIZE;
    let mut harness = headless_with(minimum, 1.0, BlankScreenshots);
    inject(
        &mut harness,
        0,
        "sim",
        50,
        health(LinkState::Receiving, 100.0),
    );
    inject(&mut harness, 1, "sim", 50, health(LinkState::Stale, 100.0));
    inject(
        &mut harness,
        2,
        "sim",
        50,
        health(LinkState::Connecting, 0.0),
    );
    harness.run_steps(3);
    // The rows each say their state; the top bar the worst.
    harness.get_by_label("Receiving");
    harness.get_by_label("Connecting");
    let stale = harness.get_all_by_label("Stale").count();
    assert_eq!(stale, 2, "the stale row and the top bar");
    let status = harness
        .query_all_by_label_contains("Stale")
        .map(|node| node.rect())
        .max_by(|a, b| a.top().total_cmp(&b.top()))
        .unwrap();
    let window = egui::Rect::from_min_size(egui::Pos2::ZERO, minimum);
    assert!(window.contains_rect(status), "{status:?}");
    // One source fails: the top bar says Failed, and the row too.
    let _ = harness.state_mut().state.receive_live(LiveEvent::Ended {
        id: LiveId(0),
        end: LiveEnd::Failed("the cable fell out".to_owned()),
    });
    harness.run_steps(3);
    assert_eq!(harness.get_all_by_label("Failed").count(), 2);
}

#[test]
fn the_status_bar_shows_the_rate_and_what_was_dropped() {
    let mut harness = headless();
    inject(
        &mut harness,
        0,
        "sim",
        50,
        health(LinkState::Receiving, 1_000.0),
    );
    harness.run_steps(3);
    harness.get_by_label("Receiving 1.0 kHz");
    let stats = LiveStats {
        dropped_samples: 12,
        ..LiveStats::default()
    };
    let _ = harness.state_mut().state.receive_live(LiveEvent::Health {
        id: LiveId(0),
        stats,
    });
    harness.run_steps(3);
    harness.get_by_label("Receiving 1.0 kHz \u{b7} 12 dropped");
}

#[test]
fn a_pending_connection_hides_the_welcome_page_and_shows_connecting_in_the_status_bar() {
    let mut harness = headless();
    harness.get_by_label(TITLE);
    let _ = harness.state_mut().state.receive_live(LiveEvent::Started {
        id: LiveId(0),
        name: "udp_5000".to_owned(),
        kind: LiveKind::Udp,
        description: "UDP port 5000".to_owned(),
    });
    harness.run_steps(3);
    assert!(harness.query_by_label(TITLE).is_none());
    harness.get_by_label("udp_5000");
    // The row's word and the top bar's `Live: Connecting`.
    assert_eq!(harness.get_all_by_label("Connecting").count(), 2);
    harness.get_by_label("Live:");
    let _ = harness.state_mut().state.receive_live(LiveEvent::Ended {
        id: LiveId(0),
        end: LiveEnd::Stopped,
    });
    harness.run_steps(3);
    harness.get_by_label(TITLE);
    assert!(harness.query_by_label("Live:").is_none());
}

/// The name used to test a source row that does not fit.
const LONG_NAME: &str = "udp_5000_bench_rig_controller";

/// Injects the long-named live source, with `rows` samples shown and the link
/// receiving at `rate`.
fn long_row(harness: &mut Harness<'_, OctantApp>, rows: usize, rate: f64) {
    inject(
        harness,
        0,
        LONG_NAME,
        50,
        health(LinkState::Receiving, rate),
    );
    harness.state_mut().state.set_source_rows(0, rows);
    harness.run_steps(3);
}

/// The rectangles of the name row's widgets: the name, the link word and the
/// Disconnect button.
fn name_row(harness: &Harness<'_, OctantApp>) -> [egui::Rect; 3] {
    [
        harness.get_by_label(LONG_NAME).rect(),
        harness.get_by_label("Receiving").rect(),
        harness.get_by_label(DISCONNECT_BUTTON).rect(),
    ]
}

/// Drags the Sources panel's right edge to `x`, so the panel takes that
/// width, clamped to its limits.
fn drag_sources_edge(harness: &mut Harness<'_, OctantApp>, from: f32, to: f32) {
    let y = 400.0;
    let press = |harness: &mut Harness<'_, OctantApp>, at: f32, pressed: bool| {
        harness.event(egui::Event::PointerButton {
            pos: egui::pos2(at, y),
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    };
    harness.hover_at(egui::pos2(from, y));
    harness.run_steps(2);
    press(harness, from, true);
    harness.hover_at(egui::pos2(to, y));
    harness.step();
    press(harness, to, false);
    harness.run_steps(3);
}

/// Checks that the name, the link word and Disconnect do not overlap and lie
/// inside the panel, which ends at `panel_right`.
fn assert_row_is_clean(rects: [egui::Rect; 3], panel_right: f32) {
    let panel = egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(panel_right, 2_000.0));
    for (index, rect) in rects.iter().enumerate() {
        assert!(
            panel.contains_rect(*rect),
            "{rect:?} is outside the panel {panel:?}"
        );
        for other in &rects[index + 1..] {
            let shared = rect.intersect(*other);
            assert!(
                shared.width() <= 0.5 || shared.height() <= 0.5,
                "{rect:?} overlaps {other:?}"
            );
        }
    }
}

#[test]
fn a_long_name_never_overlaps_the_link_word_or_disconnect_at_any_panel_width() {
    let mut harness = headless();
    long_row(&mut harness, 12_345_678, 100.0);
    let default_right = crate::theme::SOURCES_WIDTH;
    assert_row_is_clean(name_row(&harness), default_right);
    // The count and rate are on the line under the name, as painted text.
    let expected = crate::ui::format::counted(12_345_678_usize, "sample", "samples");
    let line = harness.get_by_label(&expected).rect();
    // The rate is on the same line, before it, and in the Link block below.
    let rates: Vec<_> = harness.query_all_by_label("100 Hz").collect();
    assert!(rates.iter().any(|rate| {
        rate.rect().right() < line.left() && (rate.rect().top() - line.top()).abs() < 2.0
    }));
    let name = harness.get_by_label(LONG_NAME).rect();
    assert!(
        line.top() >= name.bottom() - 1.0,
        "{line:?} is under {name:?}"
    );
    // At the panel's minimum width.
    drag_sources_edge(&mut harness, default_right, 100.0);
    let min_right = crate::theme::SOURCES_MIN_WIDTH;
    let rects = name_row(&harness);
    assert!(
        rects[2].right() < default_right - 20.0,
        "the panel did not narrow: {rects:?}"
    );
    assert_row_is_clean(rects, min_right);
    harness.get_by_label(&expected);
}

#[test]
fn the_name_row_does_not_move_as_the_count_and_the_rate_change() {
    let mut harness = headless();
    long_row(&mut harness, 9, 1.0);
    let before = name_row(&harness);
    harness.state_mut().state.set_source_rows(0, 10_000_000);
    let _ = harness.state_mut().state.receive_live(LiveEvent::Link {
        id: LiveId(0),
        health: health(LinkState::Receiving, 20_000.0),
    });
    harness.run_steps(3);
    assert_eq!(
        name_row(&harness),
        before,
        "the name row's widgets stayed put"
    );
    // The second line did change.
    assert!(harness.query_all_by_label("20.0 kHz").count() > 0);
    harness.get_by_label(&crate::ui::format::counted(
        10_000_000_usize,
        "sample",
        "samples",
    ));
}

#[test]
fn a_pending_row_with_a_long_name_never_overlaps_at_any_panel_width() {
    let mut harness = headless();
    let _ = harness.state_mut().state.receive_live(LiveEvent::Started {
        id: LiveId(0),
        name: LONG_NAME.to_owned(),
        kind: LiveKind::Udp,
        description: "UDP port 5000".to_owned(),
    });
    harness.run_steps(3);
    // The row's word is the lowest `Connecting`; the other is the top bar's.
    let rects = |harness: &Harness<'_, OctantApp>| -> [egui::Rect; 3] {
        let word = harness
            .get_all_by_label("Connecting")
            .max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()))
            .unwrap()
            .rect();
        [
            harness.get_by_label(LONG_NAME).rect(),
            word,
            harness.get_by_label(DISCONNECT_BUTTON).rect(),
        ]
    };
    let default_right = crate::theme::SOURCES_WIDTH;
    assert_row_is_clean(rects(&harness), default_right);
    drag_sources_edge(&mut harness, default_right, 100.0);
    let narrow = rects(&harness);
    assert!(
        narrow[2].right() < default_right - 20.0,
        "the panel narrowed"
    );
    assert_row_is_clean(narrow, crate::theme::SOURCES_MIN_WIDTH);
}
