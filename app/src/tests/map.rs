//! # Map Tests
//!
//! The map through the real app: added from the menu, its gestures and
//! buttons, what it follows, the moment under the pointer, and its place in a
//! workspace.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/map.rs` | Tests | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_map_is_added_from_the_menu_and_says_what_it_needs` | test | menu, title, hint without data |
//! | `a_map_shows_all_of_a_flight_and_grows_with_it` | test | the camera with nothing set |
//! | `a_drag_holds_the_place_under_the_pointer_and_a_double_click_shows_all` | test | the pointer |
//! | `the_wheel_goes_nearer_to_what_is_under_the_pointer` | test | the pointer |
//! | `the_buttons_zoom_and_show_all_of_it` | test | the buttons on the map |
//! | `a_followed_vehicle_stays_in_the_middle_until_the_map_is_dragged` | test | the Selection panel's choice |
//! | `the_pointer_on_a_track_is_a_moment_for_the_other_views` | test | the shared time |
//! | `a_click_on_a_track_takes_a_replay_to_that_moment` | test | the playhead |
//! | `an_alert_is_marked_on_the_track_and_a_click_goes_to_it` | test | the alerts of the vehicle |
//! | `alerts_on_the_map` | ignored test | writes a picture of marked tracks |
//! | `a_map_comes_to_rest_and_asks_for_no_more_frames` | test | the repaint delay |
//! | `a_position_left_out_and_the_look_are_kept_in_a_workspace` | test | the Selection panel, saved and read back |
//! | `a_flight_on_the_map` | ignored test | writes pictures of the recordings in a folder |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui_kittest`; [`crate::map_host`]; [`crate::ui::views::map`] |
//! | Used by | None |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{line_at, recorded, Column, START};
use super::{drop_files, headless_choosing_every, wait_for_loads, REAL_STEP};
use crate::app::OctantApp;
use crate::state::limits::LimitSet;
use crate::state::views::{MapCamera, MapLook, MapPlace, MapView};
use crate::state::{ColorScheme, Intent, Place, ViewId, ViewKind};
use crate::tests::arrange::add;
use crate::tests::Folder;
use crate::ui::views::map;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use octant_origin::{ChannelId, Limits};
use std::fmt::Write as _;
use std::path::PathBuf;

/// A flight of `seconds` from the Cape: a hundredth of a degree north and two
/// east each second.
fn flight(seconds: u32) -> String {
    let mut text = "time_s,uav_latitude,uav_longitude,uav_altitude_m\n".to_owned();
    for second in 0..seconds {
        let gone = f64::from(second) / 100.0;
        let (north, east) = (28.6 + gone, -80.6 + 2.0 * gone);
        let _ = writeln!(text, "{second},{north},{east},{}", second * 100);
    }
    text
}

/// The app with a map alone in its window, and `text` open as a file.
fn opened(folder: &Folder, text: &str) -> Harness<'static, OctantApp> {
    with(folder.file("flight.csv", text))
}

/// The app with a map alone in its window, and the file at `path` open.
fn with(path: PathBuf) -> Harness<'static, OctantApp> {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    drop_files(&mut harness, vec![path]);
    wait_for_loads(&mut harness);
    let kind = ViewKind::Map(MapView::default());
    add(&mut harness, Place::Page, kind);
    harness.run_steps(60);
    harness
}

/// The map that is open.
fn shown(harness: &Harness<'_, OctantApp>) -> (ViewId, MapView) {
    let mut views = harness.state().state.views().iter();
    views
        .find_map(|view| match &view.kind {
            ViewKind::Map(map) => Some((view.id, map.clone())),
            _ => None,
        })
        .expect("a map")
}

/// What the map shows now.
fn frame(harness: &Harness<'_, OctantApp>) -> map::frame::Frame {
    map::frame_of(&harness.ctx, shown(harness).0).expect("a map that was drawn")
}

/// Moves the pointer to `at`.
fn point(harness: &mut Harness<'_, OctantApp>, at: egui::Pos2) {
    harness.event(egui::Event::PointerMoved(at));
    harness.step();
}

/// Presses the button at `at`, or lets go of it.
fn press(harness: &mut Harness<'_, OctantApp>, at: egui::Pos2, pressed: bool) {
    harness.event(egui::Event::PointerButton {
        pos: at,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    harness.step();
}

/// How far two places are from each other, degrees.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

#[test]
fn a_map_is_added_from_the_menu_and_says_what_it_needs() {
    let mut harness = headless_choosing_every(Vec::new(), REAL_STEP);
    let folder = Folder::new("map-menu");
    let file = folder.file("bench.csv", "time_s,pressure\n0,1\n1,2\n");
    drop_files(&mut harness, vec![file]);
    wait_for_loads(&mut harness);
    harness
        .get_by_label(crate::ui::dock::tabs::MENU_LABEL)
        .click();
    harness.run_steps(3);
    harness
        .get_by_label(crate::ui::dock::tabs::NEW_MAP_LABEL)
        .click();
    harness.run_steps(3);
    let (view, _) = shown(&harness);
    let views = harness.state().state.views();
    assert_eq!(views.active().id, view);
    assert!(views.active().title.starts_with("Map"));
    let whole = map::frame::whole(frame(&harness).rect);
    assert_eq!(frame(&harness).place, whole, "all of the Earth");
    let host = crate::map_host::host(&harness.ctx);
    if host.trouble().is_none() {
        let asked = host.asked(view).expect("a picture was asked for");
        assert!(asked.span[0] >= 180.0);
    }
}

#[test]
fn a_map_shows_all_of_a_flight_and_grows_with_it() {
    let folder = Folder::new("map-all");
    let harness = opened(&folder, &flight(200));
    let seen = frame(&harness);
    for (north, east) in [(28.6, -80.6), (30.59, -76.62)] {
        let point = seen.point_of(north, east);
        assert!(seen.rect.contains(point), "{north} {east}: {point}");
    }
    assert!(seen.place.height < 20.0, "{:?}", seen.place);
    assert_eq!(shown(&harness).1.camera, MapCamera::default());
}

#[test]
fn a_drag_holds_the_place_under_the_pointer_and_a_double_click_shows_all() {
    let folder = Folder::new("map-drag");
    let mut harness = opened(&folder, &flight(200));
    let all = frame(&harness);
    let from = all.rect.lerp_inside(egui::vec2(0.3, 0.7));
    let held = all.at(from);
    point(&mut harness, from);
    press(&mut harness, from, true);
    for step in 1..=5_u8 {
        let at = from + egui::vec2(30.0, -20.0) * f32::from(step);
        point(&mut harness, at);
        let there = frame(&harness).at(at);
        assert!(apart(there, held) < 1e-5, "{there:?} for {held:?}");
    }
    let to = from + egui::vec2(150.0, -100.0);
    press(&mut harness, to, false);
    harness.run_steps(40);
    assert!(apart(frame(&harness).at(to), held) < 1e-5, "it stays there");
    assert!(shown(&harness).1.camera.place.is_some());
    for pressed in [true, false, true, false] {
        press(&mut harness, to, pressed);
    }
    harness.run_steps(40);
    assert_eq!(shown(&harness).1.camera, MapCamera::default());
    assert_eq!(frame(&harness).place, all.place);
}

#[test]
fn the_wheel_goes_nearer_to_what_is_under_the_pointer() {
    let folder = Folder::new("map-wheel");
    let mut harness = opened(&folder, &flight(200));
    let before = frame(&harness);
    let at = before.rect.lerp_inside(egui::vec2(0.7, 0.3));
    let held = before.at(at);
    point(&mut harness, at);
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 300.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    harness.run_steps(40);
    let after = frame(&harness);
    assert!(after.place.height < before.place.height * 0.6);
    assert!(apart(after.at(at), held) < 1e-5);
}

#[test]
fn the_buttons_zoom_and_show_all_of_it() {
    let folder = Folder::new("map-buttons");
    let mut harness = opened(&folder, &flight(200));
    let all = frame(&harness).place;
    // The Selection panel has two of them as well: those on the map are first.
    let mut click = |label: &str| {
        let button = harness.get_all_by_label(label).next().expect("a button");
        button.click();
        harness.run_steps(40);
        frame(&harness)
    };
    let near = click(map::ZOOM_IN_LABEL).place;
    assert!((near.height - all.height / 2.0).abs() < 1e-9);
    assert!((near.latitude - all.latitude).abs() < 1e-9);
    let far = click(map::ZOOM_OUT_LABEL).place;
    assert!((far.height - all.height).abs() < 1e-9);
    let earth = click(map::WHOLE_EARTH_LABEL);
    assert_eq!(earth.place, map::frame::whole(earth.rect));
    assert_eq!(click(map::ALL_TRACKS_LABEL).place, all);
}

#[test]
fn a_followed_vehicle_stays_in_the_middle_until_the_map_is_dragged() {
    let folder = Folder::new("map-follow");
    let mut harness = opened(&folder, &flight(200));
    let state = &harness.state().state;
    let found = crate::state::positions::positions(state.sources());
    let id = found[0].id().clone();
    let follow = MapCamera {
        place: Some(MapPlace {
            latitude: 0.0,
            longitude: 0.0,
            height: 1.0,
        }),
        follow: Some(id),
    };
    let (view, _) = shown(&harness);
    let state = &mut harness.state_mut().state;
    state.apply(Intent::SetMapCamera {
        view,
        camera: follow,
    });
    harness.run_steps(40);
    // With no replay the last place is shown.
    let place = frame(&harness).place;
    assert!(apart([place.latitude, place.longitude], [30.59, -76.62]) < 1e-6);
    assert!((place.height - 1.0).abs() < 1e-9);
    let from = frame(&harness).rect.lerp_inside(egui::vec2(0.3, 0.3));
    point(&mut harness, from);
    press(&mut harness, from, true);
    point(&mut harness, from + egui::vec2(40.0, 0.0));
    press(&mut harness, from + egui::vec2(40.0, 0.0), false);
    harness.run_steps(40);
    let (_, open) = shown(&harness);
    assert_eq!(open.camera.follow, None);
    assert!((frame(&harness).place.height - 1.0).abs() < 1e-9);
}

#[test]
fn the_pointer_on_a_track_is_a_moment_for_the_other_views() {
    let folder = Folder::new("map-hover");
    let mut harness = opened(&folder, &flight(200));
    let seen = frame(&harness);
    let on = seen.point_of(29.6, -78.6) + egui::vec2(0.0, 4.0);
    point(&mut harness, on);
    harness.run_steps(2);
    let time = crate::ui::views::plot::panel::hover_now(&harness.ctx).expect("a time");
    let state = &harness.state().state;
    let start = *state.sources()[0].span().unwrap().start();
    let seconds = time.duration_since(start).as_secs_f64();
    assert!((seconds - 100.0).abs() < 1.0, "{seconds}");
    assert_eq!(frame(&harness).place, seen.place, "the map itself is still");
    point(&mut harness, seen.point_of(30.5, -80.5));
    harness.run_steps(2);
    assert!(crate::ui::views::plot::panel::hover_now(&harness.ctx).is_none());
}

#[test]
fn a_click_on_a_track_takes_a_replay_to_that_moment() {
    let folder = Folder::new("map-replay");
    let line = |name: &str, from: f64, each: f64| {
        Column::new(name, 0..2_000, line_at, |n| from + each * n as f64)
    };
    let recorded = recorded("run")
        .column(line("lat", 28.6, 0.001))
        .column(line("lon", -80.6, 0.002));
    let mut harness = with(recorded.write(&folder, "run"));
    let seen = frame(&harness);
    let click = |harness: &mut Harness<'_, OctantApp>, at: egui::Pos2| {
        point(harness, at);
        press(harness, at, true);
        press(harness, at, false);
        harness.step();
    };
    // Nothing is replayed yet: a click only chooses the view.
    let middle = seen.point_of(29.6, -78.6);
    click(&mut harness, middle);
    assert!(!harness.state().state.replaying());
    let state = &mut harness.state_mut().state;
    state.apply(Intent::TogglePlay);
    state.apply(Intent::TogglePlay);
    // Not a double click with the one before, which would show all tracks.
    harness.run_steps(40);
    click(&mut harness, middle);
    let state = &harness.state().state;
    let gone = state.playhead().expect("a playhead").time.as_nanos() - START;
    assert!((gone - 10_000_000_000).abs() < 200_000_000, "{gone} ns");
    assert!(!state.playing(), "it stays paused");
}

/// [`flight`] with the temperature of two parts: from the second 50 until 60
/// the motor's is a warning and then an alarm, and at 150 the bus's, once.
fn hot_flight() -> String {
    let mut text = String::new();
    for (index, line) in flight(200).lines().enumerate() {
        let (motor, bus) = match index.checked_sub(1) {
            None => ("uav_motor_temp", "uav_bus_temp"),
            Some(50..55) => ("85", "20"),
            Some(55..=60) => ("99", "20"),
            Some(150) => ("20", "85"),
            Some(_) => ("20", "20"),
        };
        let _ = writeln!(text, "{line},{motor},{bus}");
    }
    text
}

/// Gives both temperatures a warning above 80 and an alarm above 90.
fn limit(harness: &mut Harness<'_, OctantApp>) {
    for part in ["motor", "bus"] {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetChannelLimits {
            channel: ChannelId::parse(&format!("flight/uav_{part}_temp")).unwrap(),
            limits: Some(LimitSet {
                warning: Limits::new(None, Some(80.0)).ok(),
                alarm: Limits::new(None, Some(90.0)).ok(),
                range: None,
                ..LimitSet::default()
            }),
        });
    }
    harness.run_steps(3);
}

#[test]
fn an_alert_is_marked_on_the_track_and_a_click_goes_to_it() {
    let folder = Folder::new("map-alerts");
    let mut harness = opened(&folder, &hot_flight());
    limit(&mut harness);
    let state = &harness.state().state;
    let (seen, whole) = (frame(&harness), state.time().unwrap().visible().clone());
    let place = |second: f64| seen.point_of(28.6 + second / 100.0, -80.6 + second / 50.0);
    let click = |harness: &mut Harness<'_, OctantApp>, at: egui::Pos2| {
        point(harness, at);
        press(harness, at, true);
        press(harness, at, false);
        // Not a double click with the next one.
        harness.run_steps(40);
        harness.state().state.time().unwrap().visible().clone()
    };
    assert_eq!(
        click(&mut harness, place(100.0)),
        whole,
        "no alert is there"
    );
    // The bus's lasted one sample: near it is near enough.
    for (at, second) in [(57.0, 55), (150.0, 150)] {
        let shown = click(&mut harness, place(at));
        assert_ne!(shown, whole);
        let start = *harness.state().state.time().unwrap().extent().start();
        let worst = start.saturating_add(std::time::Duration::from_secs(second));
        assert!(shown.contains(&worst), "{second} is not in {shown:?}");
    }
    assert_eq!(frame(&harness).place, seen.place, "the map itself is still");
}

#[test]
fn where_a_vehicle_was_not_heard_is_marked_and_a_click_goes_to_it() {
    let folder = Folder::new("map-silent");
    // On its way for 100 s, not heard from 50 s until 54 s, and then no more.
    let sent = (0..1_000).filter(|step| !(501..540).contains(step));
    let along = |first: f64, each: f64| {
        let place = |step: i64| (step, first + step as f64 * each);
        sent.clone().map(place).collect::<Vec<_>>()
    };
    let channels = [
        ("latitude", along(28.6, 0.001)),
        ("longitude", along(-80.6, 0.002)),
        // It goes on a little longer than the place: the end of the source.
        ("temp", (0..1_005).map(|step| (step, 20.0)).collect()),
    ];
    let mut harness = with(super::alerts::recording(&folder, &channels, 1_100));
    let seen = frame(&harness);
    let shown = |harness: &Harness<'_, OctantApp>| {
        let shown = harness.state().state.time().unwrap().visible().clone();
        [shown.start(), shown.end()].map(|time| time.as_nanos() / 100_000_000)
    };
    assert_eq!(shown(&harness), [0, 1_004]);
    for (step, [from, until]) in [(520.0, [500, 540]), (999.0, [1_004, 1_004])] {
        let at = seen.point_of(28.6 + step / 1_000.0, -80.6 + step / 500.0);
        point(&mut harness, at);
        press(&mut harness, at, true);
        press(&mut harness, at, false);
        harness.run_steps(40);
        let [first, last] = shown(&harness);
        assert!(first <= from && last >= until, "{first}..{last}");
        assert!(last - first < 500, "{first}..{last}");
        let state = &mut harness.state_mut().state;
        let whole = state.time().unwrap().extent().clone();
        state.apply(Intent::SetVisibleRange(whole));
        harness.run_steps(2);
    }
}

/// Writes a picture of two flights with alerts, one of them acknowledged, and
/// the pointer on one, to `target/map/alerts.png`.
#[test]
#[ignore = "needs a graphics device; writes a picture to look at"]
fn alerts_on_the_map() {
    let folder = Folder::new("map-alerts-picture");
    let mut harness = super::desktop();
    drop_files(&mut harness, vec![folder.file("flight.csv", &hot_flight())]);
    wait_for_loads(&mut harness);
    limit(&mut harness);
    let kind = ViewKind::Map(MapView::default());
    add(&mut harness, Place::Page, kind);
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/map");
    std::fs::create_dir_all(&out).unwrap();
    for name in ["alerts", "alerts-seen"] {
        for _ in 0..90 {
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let on = frame(&harness).point_of(29.18, -79.44);
        point(&mut harness, on);
        harness.step();
        let picture = harness.render().unwrap();
        picture.save(out.join(format!("{name}.png"))).unwrap();
        let state = &mut harness.state_mut().state;
        state.apply(Intent::AcknowledgeAlerts);
    }
}

#[test]
fn a_map_comes_to_rest_and_asks_for_no_more_frames() {
    let folder = Folder::new("map-rest");
    let mut harness = opened(&folder, &flight(200));
    // Until the Earth is drawn, which another thread does.
    let rests = (0..500).any(|_| {
        std::thread::sleep(std::time::Duration::from_millis(20));
        harness.step();
        let output = &harness.output().viewport_output[&egui::ViewportId::ROOT];
        output.repaint_delay > std::time::Duration::from_millis(500)
    });
    assert!(rests, "it still moves after ten seconds");
}

#[test]
fn a_position_left_out_and_the_look_are_kept_in_a_workspace() {
    let folder = Folder::new("map-kept");
    let mut harness = opened(&folder, &flight(200));
    harness.get_by_label(map::SATELLITE_LABEL).click();
    harness.run_steps(2);
    harness.get_by_label("uav").click();
    harness.run_steps(2);
    let (_, open) = shown(&harness);
    assert_eq!(open.look, MapLook::Satellite);
    assert_eq!(open.hidden.len(), 1);
    let kind = ViewKind::Map(open);
    let text = serde_json::to_string(&kind).unwrap();
    assert!(text.contains("\"kind\":\"map\""), "{text}");
    assert_eq!(serde_json::from_str::<ViewKind>(&text).unwrap(), kind);
    // Nothing is left to show: all of the Earth.
    harness.run_steps(40);
    let seen = frame(&harness);
    assert_eq!(seen.place, map::frame::whole(seen.rect));
}

/// Opens every `.csv` file in the folder `OCTANT_MAP_DATA` and writes pictures
/// of a map of them to `target/map`: all of it, near the start, the whole
/// Earth, and as photographed, in both themes; at a moment within it, and with
/// the pointer on a track. Says how long frames took.
#[test]
#[ignore = "needs recordings and a graphics device; writes pictures to look at"]
fn a_flight_on_the_map() {
    let folder = PathBuf::from(std::env::var("OCTANT_MAP_DATA").expect("OCTANT_MAP_DATA"));
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|end| end == "csv"))
        .collect();
    files.sort();
    let mut harness = super::desktop();
    drop_files(&mut harness, files);
    wait_for_loads(&mut harness);
    let kind = ViewKind::Map(MapView::default());
    add(&mut harness, Place::Page, kind);
    harness.step();
    let (view, _) = shown(&harness);
    let place = |latitude, longitude, height| MapCamera {
        place: Some(MapPlace {
            latitude,
            longitude,
            height,
        }),
        follow: None,
    };
    let looks = [
        ("all", MapCamera::default(), MapLook::Drawn),
        ("cape", place(28.7, -80.3, 2.0), MapLook::Drawn),
        ("pad", place(28.608, -80.604, 0.05), MapLook::Drawn),
        ("earth", place(0.0, 0.0, 200.0), MapLook::Drawn),
        ("satellite", place(33.0, -70.0, 30.0), MapLook::Satellite),
        ("photograph", place(0.0, 0.0, 200.0), MapLook::Satellite),
    ];
    let out = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../target/map");
    std::fs::create_dir_all(&out).unwrap();
    // Half an hour into it, then with the pointer on a track.
    let extent = harness.state().state.time().unwrap().extent().clone();
    let time = extent
        .start()
        .saturating_add(std::time::Duration::from_mins(50));
    for name in ["moment", "pointer"] {
        for _ in 0..90 {
            if name == "moment" {
                crate::ui::views::plot::panel::share_hover(&harness.ctx, time);
            }
            harness.step();
            std::thread::sleep(std::time::Duration::from_millis(16));
        }
        let picture = harness.render().unwrap();
        picture.save(out.join(format!("{name}.png"))).unwrap();
        let on = frame(&harness).point_of(9.0, -101.0);
        point(&mut harness, on);
    }
    point(&mut harness, egui::pos2(5.0, 5.0));
    for theme in [ColorScheme::Dark, ColorScheme::Light] {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::SetColorScheme(theme));
        for (name, camera, look) in &looks {
            let state = &mut harness.state_mut().state;
            state.apply(Intent::SetMapLook { view, look: *look });
            let camera = camera.clone();
            state.apply(Intent::SetMapCamera { view, camera });
            let mut times = Vec::new();
            for _ in 0..90 {
                let begun = std::time::Instant::now();
                harness.step();
                times.push(begun.elapsed());
                std::thread::sleep(std::time::Duration::from_millis(16));
            }
            times.sort_unstable();
            println!("{theme:?} {name}: {:?}, at most {:?}", times[45], times[89]);
            let picture = harness.render().unwrap();
            picture
                .save(out.join(format!("{name}-{theme:?}.png")))
                .unwrap();
        }
    }
}
