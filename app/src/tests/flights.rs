//! # Two Flights Tests
//!
//! Two recorded flights of one vehicle through the real app: chosen in the
//! Selection panel, drawn beside each other in the 3D view and told apart on the
//! map, plotted against each other, kept in the workspace and let go of with
//! their recordings.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/flights.rs` | Tests | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_flight_shown_is_read_from_its_own_recording` | test | chosen in the panel, the values follow |
//! | `the_flight_compared_is_a_line_beside_the_wall_of_the_first` | test | the path that is asked for |
//! | `the_flights_compared_are_kept_in_the_workspace` | test | saved and read back |
//! | `a_button_plots_both_flights_against_each_other` | test | from the Selection panel to the plot, once |
//! | `a_plot_of_two_flights_says_whose_each_value_is` | test | its legend, its table and the Selection panel |
//! | `only_what_both_flights_have_is_plotted` | test | the pairs left out, and a plot that is there already |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui_kittest`; [`super::scene`] (the glider and its scene) |
//! | Used by | [`super::snapshots`] ([`recorded_flights`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded};
use super::scene::{contents, scene, traveller_scene, TRAVELLER_DEVICE};
use super::{drop_files, headless_choosing_every, wait_for_loads, wait_until};
use crate::app::OctantApp;
use crate::state::flights::Side;
use crate::state::views::{PlotView, Stacking};
use crate::state::{CursorId, Intent, ViewId, ViewKind};
use crate::tests::Folder;
use crate::theme::palette::DARK;
use crate::ui::views::plot::axes::VALUE_AXIS_SUFFIX;
use crate::ui::views::scene::selection::{COMPARED_LABEL, FLIGHT_LABEL, PLOT_FLIGHTS_LABEL};
use crate::workspace_file::WorkspaceDocument;
use eframe::egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::run::{RunId, RunInfo};
use octant_origin::{ChannelId, Timestamp};
use std::path::PathBuf;

/// Seconds that each flight lasts.
const LASTS: i64 = 30;

/// Writes the flight `name`, recorded from the wall time `started` seconds on:
/// for 30 s the glider goes 0.001 degree east and `climb` metres up in each,
/// its motor on for the first 10 s, and its phase says so.
fn flight(folder: &Folder, name: &str, started: i64, climb: f64) -> PathBuf {
    let at = |tenth: i64| Timestamp::from_nanos(tenth * 100_000_000);
    let column = |name: &str, value: &dyn Fn(f64) -> f64| {
        Column::new(name, 0..=LASTS * 10, at, |tenth| value(tenth as f64 / 10.0))
    };
    let run = RunInfo {
        run_id: RunId::new(),
        operator: String::new(),
        device: Some(("glider.toml".to_owned(), TRAVELLER_DEVICE.to_owned())),
        before_record: 0,
    };
    Recorded::of("board", Timestamp::from_nanos(started * 1_000_000_000))
        .connected(at(0))
        .run(run)
        .column(column("latitude", &|_| 45.0).unit("deg"))
        .column(column("longitude", &|second| second * 0.001).unit("deg"))
        .column(column("altitude", &|second| second * climb).unit("m"))
        .column(column("throttle", &|second| if second < 10.0 { 80.0 } else { 0.0 }).unit("%"))
        .column(
            column("phase", &|second| f64::from(u8::from(second >= 10.0)))
                .states(&["Climb", "Glide"]),
        )
        .write(folder, name)
}

/// The recordings of two flights of the glider: the second climbs faster.
pub(super) fn recorded_flights(folder: &Folder) -> Vec<PathBuf> {
    vec![
        flight(folder, "Flight 1", 1_000, 50.0),
        flight(folder, "Flight 2", 9_000, 60.0),
    ]
}

/// The app with the glider's scene, and two flights of it. `None` on a computer
/// that cannot draw it.
fn two_flights(folder: &Folder) -> Option<(Harness<'static, OctantApp>, ViewId)> {
    let mut harness = headless_choosing_every(Vec::new(), 1.0 / 60.0);
    drop_files(&mut harness, recorded_flights(folder));
    wait_for_loads(&mut harness);
    drop_files(&mut harness, vec![traveller_scene(folder)]);
    harness.step();
    contents(&mut harness).ok()?;
    let (view, _) = scene(&harness);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetActiveView(view));
    state.apply(Intent::Scrub(Timestamp::from_nanos(20_000_000_000)));
    harness.run_steps(3);
    Some((harness, view))
}

/// The altitude the model was asked to be drawn at.
fn altitude(harness: &Harness<'_, OctantApp>) -> Option<f64> {
    let (view, open) = scene(harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let wanted = host.contents()?.ok()?.wanted.clone();
    let index = wanted.iter().position(|w| w.channel == "altitude")?;
    Some(host.asked()?.values[index]?.now)
}

/// Chooses `flight` for the choice `label` of the Selection panel.
fn choose(harness: &mut Harness<'_, OctantApp>, label: &str, flight: &str) {
    harness.get_by_role_and_label(Role::ComboBox, label).click();
    harness.run_steps(2);
    harness.get_by_role_and_label(Role::Button, flight).click();
    harness.run_steps(3);
}

#[test]
fn the_flight_shown_is_read_from_its_own_recording() {
    let folder = Folder::new("flights-shown");
    let Some((mut harness, _)) = two_flights(&folder) else {
        return;
    };
    let shown = |harness: &Harness<'_, OctantApp>| altitude(harness).unwrap().round();
    assert!(
        (shown(&harness) - 1_000.0).abs() < 1.0,
        "the first that has data"
    );
    choose(&mut harness, FLIGHT_LABEL, "Flight 2");
    assert!((shown(&harness) - 1_200.0).abs() < 1.0);
    // The other one is compared with it, and then the two change places.
    choose(&mut harness, COMPARED_LABEL, "Flight 1");
    assert!((shown(&harness) - 1_200.0).abs() < 1.0);
    choose(&mut harness, FLIGHT_LABEL, "Flight 1");
    assert!((shown(&harness) - 1_000.0).abs() < 1.0);
    let sides = harness.state().state.sides();
    assert_eq!(sides.of("flight_1"), Some(Side::A));
    assert_eq!(sides.of("flight_2"), Some(Side::B));

    // Without its recording there is nothing left to compare with.
    let state = &mut harness.state_mut().state;
    state.apply(Intent::RemoveSource("flight_2".to_owned()));
    harness.run_steps(2);
    assert_eq!(harness.state().state.sides().of("flight_1"), None);
    assert!((shown(&harness) - 1_000.0).abs() < 1.0);
    assert!(harness
        .query_by_role_and_label(Role::ComboBox, COMPARED_LABEL)
        .is_none());
}

#[test]
fn the_flight_compared_is_a_line_beside_the_wall_of_the_first() {
    let folder = Folder::new("flights-path");
    let Some((mut harness, view)) = two_flights(&folder) else {
        return;
    };
    for (side, source) in [(Side::A, "flight_1"), (Side::B, "flight_2")] {
        let source = Some(source.to_owned());
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetFlight { side, source });
    }
    let (_, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let orange = DARK.flight(Side::B);
    let orange = [orange.r(), orange.g(), orange.b()];
    wait_until("both ways", || {
        harness.step();
        let path = host.asked().and_then(|asked| asked.path);
        let path = path.ok_or("no path".to_owned())?;
        let ways: Vec<_> = path.flown.spots().collect();
        let [a, b] = ways[..] else {
            return Err(format!("{} ways", ways.len()));
        };
        let end = |way: &[octant_scene::Spot]| way[way.len() - 1].altitude.round();
        let ends = (end(a), end(b));
        let there = (ends.0 - 1_500.0).abs() < 1.0 && (ends.1 - 1_800.0).abs() < 1.0;
        let own = a.iter().all(|spot| spot.color != orange);
        let other = b.iter().all(|spot| spot.color == orange);
        let all = there && own && other;
        all.then_some(()).ok_or(format!("{ends:?} {own} {other}"))
    });
    // It was recorded: what comes after the moment shown is known.
    let now = host.asked().unwrap().path.unwrap().now;
    assert!((now - 20.0).abs() < 0.1, "{now}");
}

#[test]
fn the_flights_compared_are_kept_in_the_workspace() {
    let folder = Folder::new("flights-kept");
    let mut harness = super::headless();
    drop_files(&mut harness, recorded_flights(&folder));
    wait_for_loads(&mut harness);
    let state = &mut harness.state_mut().state;
    let source = Some("flight_1".to_owned());
    state.apply(Intent::SetFlight {
        side: Side::B,
        source,
    });
    let compared = state.compared().clone();
    let document = WorkspaceDocument::capture(state).beside(&folder.0);
    let file = folder.file("flights.octant", &document.to_json());

    let mut again = super::headless();
    drop_files(&mut again, vec![file]);
    wait_for_loads(&mut again);
    let state = &again.state().state;
    assert_eq!(state.compared(), &compared);
    // The other one is what it is compared with.
    let all = state.flights();
    let both = compared
        .find(&all)
        .map(|flight| flight.unwrap().name.as_str());
    assert_eq!(both, ["Flight 2", "Flight 1"]);
}

/// Compares the two flights in `harness` and plots `names` of both, with the
/// page to itself.
pub(super) fn plot_both(harness: &mut Harness<'_, OctantApp>, names: &[&str]) {
    let state = &mut harness.state_mut().state;
    for (side, source) in [(Side::A, "flight_1"), (Side::B, "flight_2")] {
        let source = Some(source.to_owned());
        state.apply(Intent::SetFlight { side, source });
    }
    let id = |source: &str, name: &str| ChannelId::parse(&format!("{source}/{name}")).unwrap();
    let pairs = names
        .iter()
        .map(|name| ["flight_1", "flight_2"].map(|source| id(source, name)));
    let under = state.views().active().id;
    state.apply(Intent::PlotFlights {
        under,
        pairs: pairs.collect(),
    });
    let plot = state.views().active().id;
    let others: Vec<_> = state.views().iter().map(|view| view.id).collect();
    for other in others.into_iter().filter(|other| *other != plot) {
        state.apply(Intent::RemoveView(other));
    }
    super::step_until(harness, "the difference", |app| {
        app.state.differences_running() == 0
    });
    harness.run_steps(2);
}

/// The plot that is active.
fn active_plot<'a>(harness: &'a Harness<'_, OctantApp>) -> (&'a str, &'a PlotView) {
    let view = harness.state().state.views().active();
    match &view.kind {
        ViewKind::Plot(plot) => (&view.title, plot),
        other => panic!("no plot is active but {other:?}"),
    }
}

#[test]
fn a_button_plots_both_flights_against_each_other() {
    let folder = Folder::new("flights-button");
    let Some((mut harness, view)) = two_flights(&folder) else {
        return;
    };
    let button = |harness: &Harness<'_, OctantApp>| {
        let all = harness.query_all_by_role_and_label(Role::Button, PLOT_FLIGHTS_LABEL);
        all.count()
    };
    assert_eq!(button(&harness), 0, "there is only one flight to plot");
    choose(&mut harness, FLIGHT_LABEL, "Flight 1");
    choose(&mut harness, COMPARED_LABEL, "Flight 2");
    let views = |harness: &Harness<'_, OctantApp>| harness.state().state.views().iter().count();
    let before = views(&harness);
    for _ in 0..2 {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetActiveView(view));
        harness.run_steps(2);
        harness
            .get_by_role_and_label(Role::Button, PLOT_FLIGHTS_LABEL)
            .click();
        harness.run_steps(3);
        // The second time it is there already.
        assert_eq!(views(&harness), before + 1);
        let (title, plot) = active_plot(&harness);
        assert_eq!(title, "Flight 1 and Flight 2");
        assert_eq!(plot.stacking, Stacking::Channels);
        let ids: Vec<&str> = plot.channels.iter().map(ChannelId::as_str).collect();
        assert_eq!(
            ids,
            [
                "flight_1/altitude",
                "flight_2/altitude",
                "derived/altitude_diff"
            ],
            "what the vehicle of the scene has"
        );
    }
}

#[test]
fn a_plot_of_two_flights_says_whose_each_value_is() {
    let folder = Folder::new("flights-legend");
    let mut harness = super::headless();
    drop_files(&mut harness, recorded_flights(&folder));
    wait_for_loads(&mut harness);
    plot_both(&mut harness, &["altitude", "phase"]);
    let state = &mut harness.state_mut().state;
    let view = state.views().active().id;
    let cursor = |which, second: i64| Intent::SetCursor {
        view,
        which,
        at: Timestamp::from_nanos(second * 1_000_000_000),
    };
    state.apply(cursor(CursorId::A, 5));
    harness.run_steps(3);
    // At the cursor A, each in a line with the other.
    let entry = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
    let a = entry("altitude, A 250.00");
    let b = entry("altitude, B 300.00");
    assert!((a.center().y - b.center().y).abs() < 1.0 && a.right() <= b.left() + 0.5);
    entry("altitude, B \u{2212} A +50.00 m");
    let (a, b) = (entry("phase, A Climb"), entry("phase, B Climb"));
    assert!(a.bottom() <= b.top() + 0.5, "a row each: {a} {b}");
    // One axis for both, and one that has zero in it.
    let axis = |of: &str| {
        let label = format!("{of} {VALUE_AXIS_SUFFIX}: 0, ");
        harness.get_by_label_contains(&label).rect()
    };
    axis("altitude");
    let last = axis("altitude, B \u{2212} A");
    assert!(last.top() > b.bottom(), "the difference is last");
    // In the Selection panel, and in the table of what is between two cursors.
    let names = ["altitude, A", "altitude, B", "altitude, B \u{2212} A"];
    let said = |harness: &Harness<'_, OctantApp>| {
        names.map(|name| harness.query_all_by_label(name).count())
    };
    let before = said(&harness);
    assert!(before.iter().all(|count| *count > 0), "{before:?}");
    harness.state_mut().state.apply(cursor(CursorId::B, 20));
    harness.run_steps(3);
    assert_eq!(said(&harness), before.map(|count| count + 1));
    let state = &mut harness.state_mut().state;
    state.apply(Intent::ClearCursors { view });
    state.apply(cursor(CursorId::A, 5));

    // The two change places: so do their names, and what is taken from what.
    for (side, source) in [(Side::A, "flight_2"), (Side::B, "flight_1")] {
        let source = Some(source.to_owned());
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetFlight { side, source });
    }
    harness.run_steps(2);
    let entry = |label: &str| harness.get_by_role_and_label(Role::Button, label).rect();
    entry("altitude, B 250.00");
    entry("altitude, A \u{2212} B +50.00 m");

    // A click hides one of them.
    harness
        .get_by_role_and_label(Role::Button, "altitude, B 250.00")
        .click();
    harness.run_steps(2);
    let (_, plot) = active_plot(&harness);
    let hidden: Vec<&str> = plot.hidden.iter().map(ChannelId::as_str).collect();
    assert_eq!(hidden, ["flight_1/altitude"]);
}

#[test]
fn only_what_both_flights_have_is_plotted() {
    let folder = Folder::new("flights-pairs");
    let mut harness = super::headless();
    drop_files(&mut harness, recorded_flights(&folder));
    wait_for_loads(&mut harness);
    let id = |id: &str| ChannelId::parse(id).unwrap();
    let state = &mut harness.state_mut().state;
    let under = state.views().active().id;
    let views = state.views().iter().count();
    let mut plot = |pairs: &[[&str; 2]]| {
        let pairs = pairs.iter().map(|pair| pair.map(id)).collect();
        state.apply(Intent::PlotFlights { under, pairs });
        let title = state.views().active().title.clone();
        let count = state.views().iter().count();
        (count - views, title, state.differences().len())
    };
    // Nothing, one that is not there, and a number with a phase.
    let none = [
        ["flight_1/altitude", "flight_2/height"],
        ["flight_1/altitude", "flight_2/phase"],
    ];
    assert_eq!(plot(&[]).0, 0);
    assert_eq!(plot(&none).0, 0);
    // No difference where there is no number.
    let (made, _, differences) = plot(&[["flight_1/phase", "flight_2/phase"]]);
    assert_eq!((made, differences), (1, 0));
    let some = [none[0], ["flight_1/altitude", "flight_2/altitude"]];
    let (made, _, differences) = plot(&some);
    assert_eq!((made, differences), (2, 1));
    let (_, plot) = active_plot(&harness);
    assert_eq!(plot.channels.len(), 3);
}

#[test]
fn a_flight_that_is_live_is_compared_with_a_recorded_one() {
    // A simulator that sends now, as a vehicle would, and the flight before it.
    let Some(mut harness) = super::scene::travelled(300) else {
        return;
    };
    let folder = Folder::new("flights-live");
    drop_files(&mut harness, vec![flight(&folder, "Flight 1", 1_000, 60.0)]);
    // A window with live data never comes to rest.
    wait_until("the recording", || {
        harness.step();
        let open = harness.state().state.sources().len();
        (open == 2).then_some(()).ok_or(open.to_string())
    });
    let state = &mut harness.state_mut().state;
    let is_live = |source: &&crate::state::source::Source| source.is_live();
    let live = state.sources().iter().find(is_live).unwrap().name.clone();
    for (side, source) in [(Side::A, "flight_1".to_owned()), (Side::B, live.clone())] {
        let source = Some(source);
        state.apply(Intent::SetFlight { side, source });
    }
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    wait_until("the way of each", || {
        harness.step();
        let path = host.asked().and_then(|asked| asked.path);
        let path = path.ok_or("no path".to_owned())?;
        let top = |way: &[octant_scene::Spot]| {
            let high = way.iter().map(|spot| spot.altitude);
            high.fold(0.0, f64::max).round()
        };
        let tops: Vec<f64> = path.flown.spots().map(top).collect();
        let there =
            tops.len() == 2 && (tops[0] - 1_800.0).abs() < 1.0 && (tops[1] - 1_500.0).abs() < 10.0;
        there.then_some(()).ok_or(format!("{tops:?}"))
    });
    // And their numbers in one plot, the one against the other.
    harness.state_mut().state.apply(Intent::SetActiveView(view));
    harness.run_steps(2);
    harness.get_by_label(PLOT_FLIGHTS_LABEL).click();
    harness.run_steps(3);
    let (_, plot) = active_plot(&harness);
    let has = |begin: &str| {
        let mut ids = plot.channels.iter().map(ChannelId::to_string);
        ids.any(|id| id.starts_with(begin))
    };
    let each = [has("flight_1/"), has(&format!("{live}/")), has("derived/")];
    assert_eq!(each, [true; 3], "{:?}", plot.channels);
}
