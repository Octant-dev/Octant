//! # Plotting Tests
//!
//! Opens the fixture recording and drives the plot as a user would: the
//! page replaces the welcome page, every numeric channel gets a lane, and
//! scrolling, dragging, double-clicking and hovering do what the header
//! says.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/plotting.rs` | Tests | Arturo de los Rios | 2026-11-14 |
//!
//! ## Interface
//!
//! | Test | Path covered |
//! |---|---|
//! | `an_open_recording_replaces_the_welcome_page_with_the_plot` | the plot and a lane per numeric channel; the welcome page gone |
//! | `scrolling_zooms_around_the_pointer` | wheel up over the lanes → a shorter visible range containing the pointer's time |
//! | `dragging_pans_and_double_click_shows_all` | drag → the range moves, keeping its span; double-click → the whole extent |
//! | `hovering_shows_each_value_at_the_cursor` | the gutter shows the values under the pointer |
//! | `every_lane_is_in_view_from_the_start` | 10 channels in six lanes: each lane's first channel's legend entry inside the plot, at the minimum window and on a 125 % laptop |
//! | `a_recording_spanning_more_than_i64_nanoseconds_plots` | a corrupt time value 600 years out: the plot draws its lane in view and hovering does not panic |
//! | `a_lane_with_more_channels_than_fit_shows_what_fits_and_says_how_many_more` | 40 channels at the smallest window: the first is in its lane's legend, the last is not drawn, and the lane says `+n more` |
//! | `a_channels_swatch_hides_and_shows_its_lane` | the Sources swatch `Show label`: click → the lane goes and the checkbox reads unchecked; again → back |
//! | `hiding_every_channel_leaves_the_plot_page` | every channel hidden: still the plot, not the welcome page |
//! | `opening_a_second_file_keeps_the_first_files_colors` | the first file's trace indices survive a second load |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `headless_choosing`, `fixture`, `drop_files`, `wait_for_loads` from `app/src/tests/mod.rs`; `crate::tests::Folder`; the fixture `bench_run.csv`; [`PLOT_LABEL`] |
//! | Used by | `cargo test` (all platforms; no GPU needed) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::{
    add_plot, drop_files, fixture, headless_choosing, headless_choosing_every, open_in_one_plot,
    to_lanes, wait_for_loads, DEFAULT_STEP, REAL_STEP,
};
use crate::app::OctantApp;
use crate::tests::Folder;

use crate::ui::regions::workspace::welcome::TITLE;
use crate::ui::views::plot::{EMPTY_HINT, PLOT_LABEL};
use eframe::egui;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::Harness;
use octant_origin::TimeRange;

/// Returns a harness with the bench recording open.
fn bench() -> Harness<'static, OctantApp> {
    bench_every(DEFAULT_STEP)
}

/// Returns a harness with the bench recording open, advancing `step`
/// seconds per frame.
fn bench_every(step: f32) -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing_every(Vec::new(), step);
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    harness
}

/// Returns the visible range.
fn visible(harness: &Harness<'_, OctantApp>) -> TimeRange {
    harness.state().state.time().unwrap().visible().clone()
}

/// Returns the length of `range` in nanoseconds.
fn span(range: &TimeRange) -> i64 {
    range.end().as_nanos() - range.start().as_nanos()
}

#[test]
fn an_open_recording_replaces_the_welcome_page_with_the_plot() {
    let harness = bench();
    assert!(harness.query_by_label(PLOT_LABEL).is_some());
    assert!(
        harness.query_by_label(TITLE).is_none(),
        "the welcome page is gone"
    );
    // A new plot overlays: every channel is a legend entry (a name and a
    // value), on/off and state channels too: there are no strips.
    for (label, count) in [("chamber pressure", 3), ("feed flow", 2)] {
        assert_eq!(
            harness.query_all_by_label(label).count(),
            count,
            "{label}: in Sources and the Selection panel, the selected one twice there"
        );
        assert!(
            harness
                .query_all_by_label_contains(&format!("{label} "))
                .any(|node| node.accesskit_node().label().is_some()
                    || node.accesskit_node().value().is_some()),
            "{label}: in the legend with its value"
        );
    }
    for label in ["valve open", "mode"] {
        assert_eq!(
            harness.query_all_by_label(label).count(),
            2,
            "{label}: in Sources and the Selection panel, and no strip"
        );
        assert!(
            harness
                .query_all_by_label_contains(&format!("{label} "))
                .any(|node| {
                    node.accesskit_node()
                        .label()
                        .is_some_and(|text| text.starts_with(&format!("{label} ")))
                }),
            "{label}: a legend entry"
        );
    }
    assert!(
        harness
            .query_by_label("Scroll to zoom · drag to pan · double-click to show all")
            .is_none(),
        "the hint is painted, not a widget"
    );
}

#[test]
fn scrolling_zooms_around_the_pointer() {
    let mut harness = bench();
    let before = visible(&harness);
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    let pointer = egui::pos2(plot.left() + plot.width() * 0.25, plot.center().y);
    harness.hover_at(pointer);
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 200.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    // Smooth scrolling spreads the wheel over several frames.
    harness.run_steps(12);
    let after = visible(&harness);
    assert!(span(&after) < span(&before), "zoomed in: {after:?}");
    assert!(after.start() > before.start(), "the left edge moved in");
    let quarter = before.start().as_nanos() + span(&before) / 4;
    assert!(after.start().as_nanos() < quarter && after.end().as_nanos() > quarter);
}

#[test]
fn dragging_pans_and_double_click_shows_all() {
    // At 60 frames per second, so two clicks make a double-click.
    let mut harness = bench_every(REAL_STEP);
    let extent = harness.state().state.time().unwrap().extent().clone();
    let middle = extent.start().as_nanos() + span(&extent) / 2;
    let quarter = span(&extent) / 4;
    harness
        .state_mut()
        .state
        .apply(crate::state::Intent::SetVisibleRange(
            octant_origin::Timestamp::from_nanos(middle - quarter)
                ..=octant_origin::Timestamp::from_nanos(middle + quarter),
        ));
    harness.run();
    let before = visible(&harness);
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    let start = plot.center();
    harness.hover_at(start);
    harness.step();
    harness.event(egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
    for step in 1..=4 {
        harness.hover_at(start + egui::vec2(-40.0 * step as f32, 0.0));
        harness.step();
    }
    harness.event(egui::Event::PointerButton {
        pos: start + egui::vec2(-160.0, 0.0),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run();
    let after = visible(&harness);
    assert!(
        after.start() > before.start(),
        "dragging left shows later times"
    );
    assert_eq!(span(&after), span(&before), "the span stays");

    harness.get_by_label(PLOT_LABEL).hover();
    harness.step();
    let center = plot.center();
    for _ in 0..2 {
        for pressed in [true, false] {
            harness.event(egui::Event::PointerButton {
                pos: center,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
        }
        harness.step();
    }
    harness.run_steps(4);
    assert_eq!(visible(&harness), extent, "double-click shows everything");
}

#[test]
fn hovering_shows_each_value_at_the_cursor() {
    let mut harness = bench();
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    // Halfway through the bench run the valve is open and the mode is BURN.
    harness.hover_at(plot.center());
    harness.run();
    // The tooltip beside the pointer lists each channel with its value.
    assert!(
        harness
            .query_by_label_contains("valve open  true")
            .is_some(),
        "the valve's value"
    );
    assert!(
        harness.query_by_label_contains("mode  BURN").is_some(),
        "the mode's state"
    );
}

/// Every lane of a 10-channel recording is in view from the start, its first
/// channel's legend entry inside the plot, at the smallest window and on a
/// 125 % laptop.
#[test]
fn every_lane_is_in_view_from_the_start() {
    for (viewport, pixels_per_point) in [
        (crate::theme::MIN_WINDOW_SIZE, 1.0),
        (egui::vec2(1536.0, 888.0), 1.25),
    ] {
        let mut harness = super::headless_with(viewport, pixels_per_point, super::BlankScreenshots);
        open_in_one_plot(&mut harness, vec![fixture("hop_test.csv")]);
        to_lanes(&mut harness);
        for label in ["p1", "t1", "flow", "accel_x", "counter", "mode"] {
            // The lane's legend entry sits left of the plot area, between its
            // top and bottom.
            assert!(
                lane_in_view(&harness, label),
                "{label} lane out of view at {viewport:?} x {pixels_per_point}"
            );
        }
    }
}

/// One corrupt time value, centuries from the rest, must not crash the
/// plot: the visible range then spans more than `i64::MAX` nanoseconds.
#[test]
fn a_recording_spanning_more_than_i64_nanoseconds_plots() {
    let rows = (0..3_000)
        .map(|second| format!("{second},{}", second % 7))
        .collect::<Vec<_>>()
        .join("\n");
    let text = format!("time_s,pressure\n-9200000000,1\n{rows}\n9200000000,2\n");
    let folder = Folder::new("extreme-times");
    let path = folder.file("extreme.csv", &text);
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![path]);
    wait_for_loads(&mut harness);
    to_lanes(&mut harness);
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    harness.hover_at(plot.center());
    harness.run();
    assert!(lane_in_view(&harness, "pressure"), "the lane is drawn");
}

/// Returns `true` when a lane labelled `label` is drawn inside the plot's
/// height: its gutter copy of the label sits left of the plot area, between
/// the plot's top and bottom. The Sources panel's copy lies further left.
fn lane_in_view(harness: &Harness<'_, OctantApp>, label: &str) -> bool {
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    legend_entries(harness, label)
        .iter()
        .any(|rect| rect.top() >= plot.top() && rect.bottom() <= plot.bottom())
}

/// Returns the rectangles of the legend entries (in the column left of the
/// plot area, right of Sources) whose accessible name starts with `label`:
/// the name, then the value.
fn legend_entries(harness: &Harness<'_, OctantApp>, label: &str) -> Vec<egui::Rect> {
    use egui_kittest::kittest::NodeT;
    let plot = harness.get_by_label(PLOT_LABEL).rect();
    harness
        .query_all_by_label_contains(label)
        .filter(|node| {
            let accessible = node.accesskit_node();
            let text = accessible
                .label()
                .or_else(|| accessible.value())
                .unwrap_or_default();
            let rect = node.rect();
            text.starts_with(label)
                && !text.contains("value axis")
                && rect.right() <= plot.left()
                && rect.left() > 295.0
        })
        .map(|node| node.rect())
        .collect()
}

/// A recording of `count` numeric channels, `ch00`, `ch01`, and so on.
fn many_channels(count: usize) -> String {
    let names: Vec<String> = (0..count).map(|index| format!("ch{index:02}")).collect();
    let rows: Vec<String> = (0..50)
        .map(|row| {
            let cells: Vec<String> = (0..count)
                .map(|index| ((row + index) % 9).to_string())
                .collect();
            format!("{row},{}", cells.join(","))
        })
        .collect();
    format!("time_s,{}\n{}\n", names.join(","), rows.join("\n"))
}

/// A lane shows as many of its channels as its height holds.
#[test]
fn a_lane_with_more_channels_than_fit_shows_what_fits_and_says_how_many_more() {
    let folder = Folder::new("forty-channels");
    let path = folder.file("forty.csv", &many_channels(40));
    let mut harness =
        super::headless_with(crate::theme::MIN_WINDOW_SIZE, 1.0, super::BlankScreenshots);
    drop_files(&mut harness, vec![path]);
    wait_for_loads(&mut harness);
    // Forty channels of one unit open as two plots; this test is about one.
    super::gather_in_one_plot(&mut harness);
    to_lanes(&mut harness);

    assert!(
        lane_in_view(&harness, "ch00"),
        "the first channel is in its lane's legend"
    );
    assert!(
        !lane_in_view(&harness, "ch39"),
        "the last does not fit, so it is not drawn"
    );
    assert!(
        harness.query_by_label_contains("more").is_some(),
        "the lane says how many more there are"
    );
}

/// Returns `true` when the swatch named `Show {label}` reads as checked.
fn shown(harness: &Harness<'_, OctantApp>, label: &str) -> bool {
    let name = format!("Show {label}");
    harness.get_by_label(&name).accesskit_node().toggled() == Some(egui::accesskit::Toggled::True)
}

#[test]
fn a_channels_swatch_hides_and_shows_its_lane() {
    let mut harness = bench();
    to_lanes(&mut harness);
    assert!(lane_in_view(&harness, "chamber pressure"));
    assert!(shown(&harness, "chamber pressure"));

    harness.get_by_label("Show chamber pressure").click();
    harness.run();
    assert!(
        !lane_in_view(&harness, "chamber pressure"),
        "its lane is gone"
    );
    assert!(
        !shown(&harness, "chamber pressure"),
        "the swatch reads unchecked"
    );
    assert!(lane_in_view(&harness, "feed flow"), "the others stay");

    harness.get_by_label("Show chamber pressure").click();
    harness.run();
    assert!(
        lane_in_view(&harness, "chamber pressure"),
        "its lane is back"
    );
    assert!(shown(&harness, "chamber pressure"));
}

#[test]
fn hiding_every_channel_leaves_the_plot_page() {
    let mut harness = bench();
    for label in [
        "chamber pressure",
        "chamber temperature",
        "feed flow",
        "valve open",
        "mode",
    ] {
        harness.get_by_label(&format!("Show {label}")).click();
        harness.run();
    }
    assert!(
        harness.query_by_label(PLOT_LABEL).is_some(),
        "still the plot"
    );
    assert!(
        harness.query_by_label(TITLE).is_none(),
        "not the welcome page"
    );
    assert!(!lane_in_view(&harness, "feed flow"));
}

#[test]
fn opening_a_second_file_keeps_the_first_files_colors() {
    let mut harness = bench();
    let first: Vec<_> = harness.state().state.sources()[0]
        .channels
        .iter()
        .map(|channel| {
            (
                channel.id().clone(),
                harness.state().state.display(channel.id()).copied(),
            )
        })
        .collect();
    assert!(first.iter().any(|(_, display)| display.is_some()));

    open_in_one_plot(&mut harness, vec![fixture("hop_test.csv")]);
    let state = &harness.state().state;
    for (id, display) in &first {
        assert_eq!(state.display(id).copied(), *display, "{id:?}");
    }
    let last = state.sources()[1].channels[0].id();
    assert!(
        state.display(last).unwrap().trace >= first.len() - 1,
        "the second file's channels continue the numbering"
    );
}

/// Clicks at `pos`: the pointer moves there, presses and releases.
fn click_at(harness: &mut Harness<'_, OctantApp>, pos: egui::Pos2) {
    harness.hover_at(pos);
    harness.step();
    for pressed in [true, false] {
        harness.event(egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::NONE,
        });
        harness.step();
    }
    harness.run_steps(2);
}

/// Returns the titles of the views, in order.
fn view_titles(harness: &Harness<'_, OctantApp>) -> Vec<String> {
    harness
        .state()
        .state
        .views()
        .iter()
        .map(|view| view.title.clone())
        .collect()
}

/// Returns the title of the active view.
fn active_title(harness: &Harness<'_, OctantApp>) -> String {
    harness.state().state.views().active().title.clone()
}

#[test]
fn add_plot_makes_an_empty_active_plot_that_swatches_fill() {
    let mut harness = bench();
    add_plot(&mut harness);
    harness.run();
    assert_eq!(view_titles(&harness), ["Plot 1", "Plot 2"]);
    assert_eq!(active_title(&harness), "Plot 2");
    assert!(
        harness.query_by_label(EMPTY_HINT).is_some(),
        "the empty plot says how to fill it"
    );
    assert!(
        !shown(&harness, "chamber pressure"),
        "swatches follow Plot 2"
    );

    harness.get_by_label("Show chamber pressure").click();
    harness.run();
    assert!(harness.query_by_label(EMPTY_HINT).is_none());
    let views: Vec<usize> = harness
        .state()
        .state
        .views()
        .iter()
        .map(|view| view.kind.channels().map_or(0, <[_]>::len))
        .collect();
    assert_eq!(views, [5, 1], "only Plot 2 gained the channel");
}

#[test]
fn clicking_a_plot_makes_it_active_and_the_swatches_follow() {
    let mut harness = bench();
    add_plot(&mut harness);
    harness.run();
    assert!(!shown(&harness, "chamber pressure"));

    let first = harness
        .query_all_by_label(PLOT_LABEL)
        .next()
        .expect("the first plot")
        .rect();
    click_at(&mut harness, first.center());
    assert_eq!(active_title(&harness), "Plot 1");
    assert!(shown(&harness, "chamber pressure"), "Plot 1 shows it");
}

#[test]
fn scrolling_over_one_plot_moves_every_plot() {
    let mut harness = bench();
    add_plot(&mut harness);
    harness.run();
    let before = visible(&harness);
    let second = harness
        .query_all_by_label(PLOT_LABEL)
        .nth(1)
        .expect("the second plot")
        .rect();
    harness.hover_at(second.center());
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 200.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(12);
    assert!(
        span(&visible(&harness)) < span(&before),
        "the one time window zoomed, so Plot 1 shows less too"
    );
}

/// Opens the menu of the last panel and returns whether its Remove is
/// enabled.
fn remove_is_enabled(harness: &mut Harness<'_, OctantApp>) -> bool {
    use crate::ui::dock::tabs::{MENU_LABEL, REMOVE_LABEL};
    harness
        .query_all_by_label(MENU_LABEL)
        .last()
        .expect("a panel has a menu")
        .click();
    harness.run();
    !harness
        .get_by_label(REMOVE_LABEL)
        .accesskit_node()
        .is_disabled()
}

#[test]
fn removing_a_plot_returns_to_the_previous_and_the_last_has_no_remove() {
    let mut harness = bench();
    assert!(
        !remove_is_enabled(&mut harness),
        "one view: nothing to remove"
    );
    harness.key_press(egui::Key::Escape);
    harness.run();
    add_plot(&mut harness);
    harness.run();
    assert_eq!(active_title(&harness), "Plot 2");
    assert!(remove_is_enabled(&mut harness));

    harness
        .get_by_label(crate::ui::dock::tabs::REMOVE_LABEL)
        .click();
    harness.run();
    assert_eq!(view_titles(&harness), ["Plot 1"]);
    assert_eq!(active_title(&harness), "Plot 1");
}

#[test]
fn three_panels_keep_their_tab_bars_in_the_central_area_on_a_laptop() {
    let mut harness =
        super::headless_with(egui::vec2(1536.0, 888.0), 1.25, super::BlankScreenshots);
    open_in_one_plot(&mut harness, vec![fixture("bench_run.csv")]);
    for _ in 0..2 {
        add_plot(&mut harness);
        harness.run();
    }
    assert_eq!(view_titles(&harness).len(), 3);
    let plots: Vec<egui::Rect> = harness
        .query_all_by_label(PLOT_LABEL)
        .map(|node| node.rect())
        .collect();
    assert_eq!(plots.len(), 3, "a plot panel each");
    let first = plots[0];
    let last = plots[2];
    let titles: Vec<String> = (1..=3)
        .map(|id| super::tab_title(&harness, crate::state::ViewId(id)))
        .collect();
    for title in &titles {
        let tab = harness
            .query_all_by_label(title)
            .next()
            .expect("a tab")
            .rect();
        assert!(
            tab.height() > 0.0 && tab.top() >= first.top() - 100.0 && tab.bottom() <= last.bottom(),
            "{title}'s tab {tab:?} lies in the central area {first:?}..{last:?}"
        );
    }
}
