//! # Readouts Tests
//!
//! Drives the readout cards through the real shell: the panel menu makes a
//! readouts view, a channel added from Sources becomes a card, a card's menu
//! removes it, and a card reads the time under a linked plot's pointer, else
//! its last sample.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/readouts.rs` | Tests | Arturo de los Rios | 2026-11-20 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `new_readouts_in_the_panel_menu_adds_a_readouts_tab` | the panel menu → New readouts → a second view, a readouts view, active, with the empty hint |
//! | `the_selection_panel_of_a_readouts_view_has_its_header_and_its_limits_and_no_measurement` | the plot's Selection has Measurement; the readouts view's has its title and kind, its Limits section and no Measurement |
//! | `a_channel_added_from_sources_appears_as_a_card` | the pressure's swatch → one card with its title, last value, unit, path and time |
//! | `a_cards_menu_removes_it_from_the_view` | hover a card, `⋯`, Remove from view → the channel leaves the view and the hint returns |
//! | `a_bar_chart_is_made_shown_as_cards_and_loses_a_channel_by_its_menu` | the panel menu → New bar chart → a channel's row; Show as ▸ Cards and back; a right-click on the row removes it |
//! | `a_late_header_channels_card_names_it_as_its_view_does` | a workspace readouts view holds `bd/lat`; the board connects with `ch1`, `ch2` and its header comes late (`Relabel`): the card is LAT and its footer reads `bd/lat`, not `bd/ch1` |
//! | `a_card_follows_a_linked_plots_pointer_and_returns_to_the_last_sample` | the pointer over the plot → the card's value changes; away from it → the last sample again |
//! | `cards_of_any_size_draw_without_panicking` | the cards drawn in areas shorter than a card's padding, and of no height or width, finish the frame |
//! | `nothing_in_a_card_touches_anything_else_at_any_size` | one to five cards (a gauge, a bar, a number, an on/off value and a state) in views from 170 × 90 to 2500 × 1300: the number, its unit and its bar lie between the title and the lines under them |
//! | `all_numbers_of_a_view_are_as_large_and_as_high_up_as_each_other` | the same views: one size of number, one height of it in every card, a gauge's at least 0.85 of it |
//! | `a_gauges_number_lies_inside_its_ring_or_before_it` | a gauge alone in a small card, the reference and a large one |
//! | `a_gauge_too_low_for_a_ring_around_its_number_has_it_at_the_right` | at 477 × 100 the number is where a number card has it and as large, and the ring after it; at 640 × 600 it is around the number |
//! | `all_values_start_at_one_left_edge_and_a_ring_ends_where_a_bar_does` | a gauge, a bar, a number and a gauge in low cards: every number at the card's left edge and at one height, each ring at the right edge, clear of the unit |
//! | `a_gauges_unit_is_centered_under_its_number_inside_the_ring` | at 640 × 600 |
//! | `a_bars_track_sits_a_scaled_gap_under_its_number_at_every_card_size` | the track 6 points times the scale under the number's line, under its left edge, wider than it |
//! | `a_cards_text_grows_with_the_card_above_the_reference` | the headline's font grows from the small card to the reference to the large one, and is 30 at the reference |
//! | `more_cards_than_have_room_scroll` | five cards in 400 × 120: they keep their least size, and those out of sight are not drawn |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `open_in_one_plot` from `app/src/tests/mod.rs`; the panel menu's, the cards' and the plot's accessible names |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::write_recording;
use super::{fixture, headless_choosing, open_in_one_plot, Folder};
use crate::app::OctantApp;
use crate::state::app_state::testing::live::{layout_of, named};
use crate::state::views::{CardStyle, ReadoutsView, ViewKind};
use crate::state::{Intent, ViewId};
use crate::tests::arrange::add_cards;
use crate::ui::dock::tabs::{MENU_LABEL, NEW_READOUTS_LABEL};
use crate::ui::regions::source_explorer::channel_row::SHOW_PREFIX;
use crate::ui::views::plot::{EMPTY_HINT, PLOT_LABEL};
use crate::ui::views::readouts::figure::Placed;
use crate::ui::views::readouts::gauge;
use crate::ui::views::readouts::header::{CARD_MENU_LABEL, REMOVE_LABEL};
use crate::ui::views::readouts::seen::{Seen, PLACED};
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::ChannelId;
use std::time::Duration;

/// The bench recording's last pressure, as a card shows it.
const LAST_PRESSURE: &str = "3.65";

/// The bench recording in one plot.
fn bench() -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// The bench recording with an empty readouts view, made through the panel
/// menu and active.
fn with_readouts() -> Harness<'static, OctantApp> {
    let mut harness = bench();
    harness
        .query_all_by_label(MENU_LABEL)
        .next()
        .expect("a panel menu")
        .click();
    harness.run();
    harness.get_by_label(NEW_READOUTS_LABEL).click();
    harness.run();
    harness
}

/// The bench pressure's id.
fn pressure() -> ChannelId {
    ChannelId::parse("bench_run/chamber_pressure").unwrap()
}

#[test]
fn new_readouts_in_the_panel_menu_adds_a_readouts_tab() {
    let harness = with_readouts();
    let views = harness.state().state.views();
    assert_eq!(views.iter().count(), 2);
    let active = views.active();
    assert!(matches!(active.kind, ViewKind::Readouts(_)));
    assert_eq!(active.title, "Readouts 2");
    harness.get_by_label(EMPTY_HINT);
}

#[test]
fn the_selection_panel_of_a_readouts_view_has_its_header_and_its_limits_and_no_measurement() {
    let mut harness = bench();
    harness.get_by_label("Measurement");
    harness
        .query_all_by_label(MENU_LABEL)
        .next()
        .expect("a panel menu")
        .click();
    harness.run();
    harness.get_by_label(NEW_READOUTS_LABEL).click();
    harness.run();
    assert!(harness.query_by_label("Measurement").is_none());
    harness.get_by_label(crate::ui::views::limits_editor::SECTION_TITLE);
    harness.get_by_label("readouts");
    assert!(harness.query_all_by_label("Readouts 2").count() >= 1);
}

#[test]
fn a_channel_added_from_sources_appears_as_a_card() {
    let mut harness = with_readouts();
    harness
        .get_by_label(&format!("{SHOW_PREFIX}chamber pressure"))
        .click();
    harness.run();
    let state = &harness.state().state;
    assert_eq!(
        state.views().active().kind.channels().unwrap(),
        [pressure()]
    );
    harness.get_by_label("CHAMBER PRESSURE");
    harness.get_by_label(LAST_PRESSURE);
    harness.get_by_label("BAR");
    harness.get_by_label("bench_run/chamber_pressure");
    assert!(harness.query_all_by_label("5.900 s").count() >= 1);
}

#[test]
fn a_cards_menu_removes_it_from_the_view() {
    let mut harness = with_readouts();
    harness
        .get_by_label(&format!("{SHOW_PREFIX}chamber pressure"))
        .click();
    harness.run();
    let value = harness.get_by_label(LAST_PRESSURE).rect();
    harness.hover_at(value.center());
    harness.run();
    harness.get_by_label(CARD_MENU_LABEL).click();
    harness.run();
    harness.get_by_label(REMOVE_LABEL).click();
    harness.run();
    let state = &harness.state().state;
    assert!(state.views().active().kind.channels().unwrap().is_empty());
    harness.get_by_label(EMPTY_HINT);
}

#[test]
fn a_bar_chart_is_made_shown_as_cards_and_loses_a_channel_by_its_menu() {
    use crate::ui::dock::tabs::NEW_CHART_LABEL;
    let mut harness = bench();
    harness.get_by_label(MENU_LABEL).click();
    harness.run();
    harness.get_by_label(NEW_CHART_LABEL).click();
    harness.run();
    let show = format!("{SHOW_PREFIX}chamber pressure");
    harness.get_by_label(&show).click();
    harness.run();
    let row = "chamber pressure: 3.65 BAR";
    let place = harness.get_by_label(row).rect();
    harness.get_by_label("Show as: Cards").click();
    harness.run();
    assert!(harness.query_by_label(row).is_none(), "a card now");
    harness.get_by_label("CHAMBER PRESSURE");
    harness.get_by_label("Show as: Bar chart").click();
    harness.run();
    harness.hover_at(place.center());
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos: place.center(),
            button: egui::PointerButton::Secondary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run();
    harness.get_by_label(REMOVE_LABEL).click();
    harness.run();
    let state = &harness.state().state;
    assert!(state.views().active().kind.channels().unwrap().is_empty());
}

#[test]
fn a_card_follows_a_linked_plots_pointer_and_returns_to_the_last_sample() {
    let mut harness = bench();
    add_cards(&mut harness, &[pressure()]);
    harness.run();
    harness.get_by_label(LAST_PRESSURE);

    let plot = harness.get_by_label(PLOT_LABEL).rect();
    harness.hover_at(egui::pos2(plot.left() + 40.0, plot.center().y));
    harness.run();
    assert!(
        harness.query_by_label(LAST_PRESSURE).is_none(),
        "over the plot's start the card shows an early value"
    );

    let card = harness.get_by_label("CHAMBER PRESSURE").rect();
    harness.hover_at(card.center());
    harness.run();
    harness.get_by_label(LAST_PRESSURE);
}

#[test]
fn a_card_follows_a_replay_and_returns_to_the_last_sample() {
    let folder = Folder::new("readouts-replay");
    let recording = write_recording(&folder, "counted", 1_000);
    let mut harness = headless_choosing(Vec::new());
    open_in_one_plot(&mut harness, vec![recording]);
    let counted = harness.state().state.sources()[0].channels[0].clone();
    add_cards(&mut harness, &[counted.id().clone()]);
    let moments = [2_500, 7_500, 60_000].map(Duration::from_millis);
    for (after, said) in moments.into_iter().zip(["250.0", "750.0", "999.0"]) {
        let state = &mut harness.state_mut().state;
        let start = *state.replay_extent().unwrap().start();
        state.apply(Intent::Scrub(start.saturating_add(after)));
        state.apply(Intent::EndScrub);
        // Longer than the digits are held.
        harness.run_steps(60);
        assert!(harness.query_by_label(said).is_some(), "{said}");
    }
}

#[test]
fn cards_of_any_size_draw_without_panicking() {
    let harness = bench();
    let state = &harness.state().state;
    let readouts = ReadoutsView {
        channels: vec![pressure(), ChannelId::parse("rig/absent").unwrap()],
        ..ReadoutsView::default()
    };
    let context = egui::Context::default();
    crate::theme::install(&context, crate::state::ColorScheme::Dark);
    // Cards 13, 5, 0 and 0.5 points tall, and one area of no width.
    for size in [
        egui::vec2(400.0, 13.0),
        egui::vec2(400.0, 5.0),
        egui::vec2(400.0, 0.0),
        egui::vec2(400.0, 0.5),
        egui::vec2(0.0, 200.0),
    ] {
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let area = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), size);
            let mut requests = crate::requests::Requests::default();
            crate::ui::views::readouts::show(ui, area, ViewId(2), &readouts, state, &mut requests);
        });
        output.textures_delta.clear();
    }
}

/// The cards of these bench channels, each drawn in its style, in an area of
/// `size` points on a screen with three pixels for two points.
fn laid_out(
    harness: &Harness<'static, OctantApp>,
    cards: &[(&str, CardStyle)],
    size: (f32, f32),
) -> Vec<Seen> {
    let id = |name: &str| ChannelId::parse(&format!("bench_run/{name}")).unwrap();
    let readouts = ReadoutsView {
        channels: cards.iter().map(|(name, _)| id(name)).collect(),
        styles: cards
            .iter()
            .map(|(name, style)| (id(name), *style))
            .collect(),
        ..ReadoutsView::default()
    };
    let context = egui::Context::default();
    crate::theme::install(&context, crate::state::ColorScheme::Dark);
    context.set_pixels_per_point(1.5);
    // The first frame takes the pixels up, the second is as all after it.
    for _ in 0..2 {
        PLACED.with(|placed| placed.borrow_mut().clear());
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let area = egui::Rect::from_min_size(egui::pos2(10.0, 10.0), size.into());
            let mut requests = crate::requests::Requests::default();
            crate::ui::views::readouts::show(
                ui,
                area,
                ViewId(2),
                &readouts,
                &harness.state().state,
                &mut requests,
            );
        });
        output.textures_delta.clear();
    }
    PLACED.with(|placed| placed.borrow_mut().split_off(0))
}

/// The bench pressure's card alone, `width` by `height` points, in `style`.
fn placed_in(
    harness: &Harness<'static, OctantApp>,
    style: CardStyle,
    size: (f32, f32),
) -> (f32, Placed) {
    let mut cards = laid_out(harness, &[("chamber_pressure", style)], size);
    let (_, (sheet, _), placed) = cards.pop().expect("the card was placed");
    (sheet.scale, placed)
}

/// Numbers, a gauge, a bar and a state in one view.
const MIXED: [(&str, CardStyle); 5] = [
    ("chamber_pressure", CardStyle::Gauge),
    ("chamber_temperature", CardStyle::Number),
    ("feed_flow", CardStyle::Bar),
    ("valve_open", CardStyle::Number),
    ("mode", CardStyle::Number),
];

/// Sizes of a view from one low card to a whole screen.
const VIEWS: [(f32, f32); 9] = [
    (170.0, 90.0),
    (300.0, 600.0),
    (420.0, 130.0),
    (637.0, 240.0),
    (900.0, 90.0),
    (1_240.0, 352.0),
    (1_910.0, 240.0),
    (1_910.0, 160.0),
    (2_500.0, 1_300.0),
];

#[test]
fn nothing_in_a_card_touches_anything_else_at_any_size() {
    let harness = bench();
    for count in 1..=MIXED.len() {
        for size in VIEWS {
            let cards = laid_out(&harness, &MIXED[..count], size);
            assert!(!cards.is_empty(), "{size:?}");
            for (title, (sheet, parts), placed) in cards {
                let what = format!("{title} of {count} in {size:?}: {placed:?} {parts:?}");
                // The letters of a number fill about seven tenths of its line.
                let digits = placed.headline.shrink2(egui::vec2(0.0, 5.0 * sheet.scale));
                let below = parts.path.or(parts.time);
                let floor = below.map_or(parts.content.bottom(), |line| line.top());
                let own = [Some(digits), placed.unit, placed.bar];
                for part in own.into_iter().flatten() {
                    assert!(part.top() >= parts.head.bottom() - 0.1, "{what}");
                    assert!(part.bottom() <= floor + 0.1, "{what}");
                    assert!(part.left() >= parts.content.left() - 0.1, "{what}");
                    assert!(part.right() <= parts.content.right() + 0.1, "{what}");
                }
                if let Some(track) = placed.bar {
                    assert!(digits.bottom() <= track.top(), "{what}");
                }
                if let Some(unit) = placed.unit {
                    assert!(!unit.intersects(digits.shrink(0.1)), "{what}");
                }
            }
        }
    }
}

#[test]
fn all_numbers_of_a_view_are_as_large_and_as_high_up_as_each_other() {
    let harness = bench();
    for size in VIEWS {
        let cards = laid_out(&harness, &MIXED, size);
        let number = |title: &str| {
            let card = cards.iter().find(|(name, ..)| name.contains(title));
            card.map(|(_, (_, parts), placed)| (parts, placed))
        };
        let (Some((_, plain)), Some((_, bar))) = (number("TEMPERATURE"), number("FLOW")) else {
            // Scrolled out of sight.
            continue;
        };
        assert!((plain.size - bar.size).abs() < 0.01, "{size:?}");
        let (_, gauge) = number("PRESSURE").expect("the first card is in sight");
        assert!(
            gauge.size >= plain.size * 0.85 - 0.01,
            "{size:?}: {} beside {}",
            gauge.size,
            plain.size
        );
        for (_, (_, parts), placed) in &cards {
            let line = parts.value.center().y - parts.content.top();
            let first = cards[0].1 .1;
            let expected = first.value.center().y - first.content.top();
            assert!((line - expected).abs() < 0.01, "{size:?}");
            assert!(placed.size > 0.0);
        }
    }
}

/// The sizes of card the gauge's tests draw: one narrow and low, the reference
/// and a large one.
const SIZES: [(f32, f32); 3] = [(170.0, 100.0), (400.0, 166.0), (640.0, 600.0)];

#[test]
fn a_gauges_number_lies_inside_its_ring_or_before_it() {
    let harness = bench();
    for size in SIZES {
        let (_, placed) = placed_in(&harness, CardStyle::Gauge, size);
        let square = placed.arc.expect("a gauge has an arc");
        let (thickness, middle) = gauge::arc_metrics(square.width());
        let inner = middle - thickness / 2.0;
        let number = placed.headline;
        if number.right() <= square.left() {
            continue;
        }
        let corners = [number.left_top(), number.right_bottom()];
        for corner in corners {
            let distance = (corner - square.center()).length();
            assert!(distance <= inner, "{size:?}: {distance} of {inner}");
        }
    }
}

#[test]
fn a_gauge_too_low_for_a_ring_around_its_number_has_it_at_the_right() {
    let harness = bench();
    let low = placed_in(&harness, CardStyle::Gauge, (477.0, 100.0)).1;
    let number = placed_in(&harness, CardStyle::Number, (477.0, 100.0)).1;
    let ring = low.arc.expect("a gauge has an arc");
    assert!(low.headline.right() < ring.left(), "{low:?}");
    let apart = low.headline.left_center() - number.headline.left_center();
    assert!(
        apart.length() < 0.01,
        "at the same place: {low:?} {number:?}"
    );
    assert!(ring.width() > 40.0, "large enough to read: {ring:?}");
    assert!((low.size - number.size).abs() < 0.01, "{low:?} {number:?}");
    // With room the ring is around the number.
    let high = placed_in(&harness, CardStyle::Gauge, (640.0, 600.0)).1;
    let ring = high.arc.expect("a gauge has an arc");
    assert!(ring.contains_rect(high.headline), "{high:?}");
}

#[test]
fn all_values_start_at_one_left_edge_and_a_ring_ends_where_a_bar_does() {
    let harness = bench();
    let mixed = [
        ("chamber_pressure", CardStyle::Gauge),
        ("feed_flow", CardStyle::Bar),
        ("chamber_temperature", CardStyle::Number),
        ("feed_flow", CardStyle::Gauge),
    ];
    for size in [(404.0, 151.0), (700.0, 220.0), (954.0, 240.0)] {
        let cards = laid_out(&harness, &mixed, size);
        let mut rings = 0;
        for (title, (sheet, parts), placed) in &cards {
            let what = format!("{title} in {size:?}: {placed:?}");
            let number = placed.headline;
            assert!(
                (number.left() - parts.content.left()).abs() < 0.01,
                "{what}"
            );
            let level = number.center().y - parts.value.center().y;
            assert!(level.abs() < 0.01, "{what}");
            if let Some(track) = placed.bar {
                assert!(
                    (track.right() - parts.content.right()).abs() < 0.01,
                    "{what}"
                );
            }
            if let Some(ring) = placed.arc {
                rings += 1;
                assert!(
                    (ring.right() - parts.content.right()).abs() < 0.01,
                    "{what}"
                );
                let unit = placed.unit.expect("each has a unit");
                assert!(ring.left() - unit.right() > 5.0 * sheet.scale, "{what}");
            }
        }
        assert!(rings > 0, "a gauge is in sight in {size:?}");
    }
}

#[test]
fn a_bars_track_sits_a_scaled_gap_under_its_number_at_every_card_size() {
    let harness = bench();
    for size in SIZES {
        let mut cards = laid_out(&harness, &[("chamber_pressure", CardStyle::Bar)], size);
        let (_, (sheet, parts), placed) = cards.pop().expect("the card was placed");
        let track = placed.bar.expect("a bar has a track");
        let gap = track.top() - parts.value.bottom();
        assert!((gap - 6.0 * sheet.scale).abs() < 0.01, "{size:?}: {gap}");
        assert!((track.left() - placed.headline.left()).abs() < 0.01);
        assert!(track.width() > placed.headline.width(), "{size:?}");
    }
}

#[test]
fn a_cards_text_grows_with_the_card_above_the_reference() {
    let harness = bench();
    let sizes: Vec<f32> = SIZES
        .iter()
        .map(|size| placed_in(&harness, CardStyle::Number, *size).1.size)
        .collect();
    assert!(sizes[0] < sizes[1] && sizes[1] < sizes[2], "{sizes:?}");
    assert!((sizes[1] - 30.0).abs() < 0.01, "full size at the reference");
}

#[test]
fn a_gauges_unit_is_centered_under_its_number_inside_the_ring() {
    let harness = bench();
    let placed = placed_in(&harness, CardStyle::Gauge, (640.0, 600.0)).1;
    let square = placed.arc.expect("a gauge has an arc");
    let unit = placed.unit.expect("the unit stays");
    assert!(unit.top() >= placed.headline.bottom(), "under");
    let middle = placed.headline.center();
    assert!((unit.center().x - middle.x).abs() < 0.01, "in the middle");
    assert!((middle - square.center()).length() < 0.01, "on the ring's");
    for corner in [unit.left_bottom(), unit.right_bottom()] {
        assert!((corner - square.center()).length() <= square.width() / 2.0);
    }
}

#[test]
fn more_cards_than_have_room_scroll() {
    let harness = bench();
    let cards = laid_out(&harness, &MIXED, (400.0, 120.0));
    assert!(
        cards.len() < MIXED.len(),
        "those out of sight are not drawn"
    );
    let (_, (sheet, _), _) = &cards[0];
    assert!(sheet.height() > 120.0, "{sheet:?}");
}

/// Connects the board `bd` as connection 1 with channels called `names` and
/// one sample on each.
fn connect_board(state: &mut crate::state::AppState, names: &[&str]) {
    use crate::state::{LiveEvent, LiveId, LiveKind};
    use octant_origin::ingest::ChannelSamples;
    use octant_origin::Timestamp;
    let id = LiveId(1);
    let _ = state.receive_live(LiveEvent::Started {
        id,
        name: "bd".to_owned(),
        kind: LiveKind::Simulator,
        description: "a board".to_owned(),
    });
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let _ = state.receive_live(LiveEvent::Layout {
        id,
        layout: layout_of(&names),
    });
    let batches = (0..names.len())
        .map(|channel| ChannelSamples {
            channel,
            times: vec![Timestamp::from_nanos(1_000_000_000)],
            values: vec![7.5],
        })
        .collect();
    let _ = state.receive_live(LiveEvent::Samples { id, batches });
}

#[test]
fn a_late_header_channels_card_names_it_as_its_view_does() {
    use crate::state::{LiveEvent, LiveId, LoadEvent, Place};
    use crate::workspace_file::WorkspaceDocument;

    // A workspace saved from a board whose header named `lat`: a readouts view
    // holds `bd/lat`.
    let mut saved = crate::state::AppState::default();
    connect_board(&mut saved, &["lat", "load"]);
    let lat = ChannelId::parse("bd/lat").unwrap();
    saved.apply(Intent::AddView {
        kind: ViewKind::Readouts(ReadoutsView::default()),
        place: Place::Tab(ViewId(1)),
    });
    let view = saved.views().active().id;
    saved.apply(Intent::SetChannelInView {
        view,
        channel: lat,
        shown: true,
    });
    let json = WorkspaceDocument::capture(&saved).to_json();

    // The board is connected again while it runs, and sent its data before its
    // header: its channels are named `ch1` and `ch2` until the header comes.
    let mut harness = headless_choosing(Vec::new());
    let state = &mut harness.state_mut().state;
    state.receive(LoadEvent::WorkspaceOpened {
        path: std::path::PathBuf::from("/w/board.octant"),
        document: Box::new(WorkspaceDocument::from_json(&json).unwrap()),
    });
    connect_board(state, &["ch1", "ch2"]);
    let _ = state.receive_live(LiveEvent::Relabel {
        id: LiveId(1),
        channels: named(&["lat", "load"]),
    });
    let readouts = state.views().active().id;
    state.apply(Intent::SetActiveView(readouts));
    harness.run();

    // The card is the channel the header named `lat` (its id is still `ch1`),
    // and its footer says `bd/lat`, as the view holds it.
    harness.get_by_label("LAT");
    harness.get_by_label("bd/lat");
    assert!(
        harness.query_by_label("bd/ch1").is_none(),
        "the footer does not show the channel's own id"
    );
}
