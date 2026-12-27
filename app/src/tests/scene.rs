//! # 3D View Tests
//!
//! The 3D view through the real app: opening a scene file, its camera, a file
//! that cannot be shown, its place in a workspace, and the demo flight drawn
//! from live data.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/scene.rs` | Tests | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `a_scene_file_opens_as_a_3d_view_and_the_plot_stays_the_target_of_channels` | test | drop, title, swatches |
//! | `the_camera_can_be_set_before_any_data_is_open` | test | the Selection panel |
//! | `plots_of_new_data_do_not_cover_a_3d_view` | test | a file opened after the scene |
//! | `dragging_and_the_wheel_move_the_camera_and_a_double_click_puts_it_back` | test | the camera |
//! | `a_scene_that_cannot_be_read_says_why_and_the_app_goes_on` | test | a broken file |
//! | `a_workspace_keeps_the_scene_and_its_camera` | test | saved and read back |
//! | `a_replayed_recording_moves_the_model_to_the_playhead` | test | recorded over UDP, opened again and scrubbed |
//! | `the_path_flown_is_a_wall_whose_places_and_times_are_the_datas` | test | drawn, seen as a whole, pointed at |
//! | `the_demo_flight_moves_the_rocket` | ignored test | the simulator into the app; writes pictures |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui_kittest`; [`crate::scene_host`]; `docs/examples/glider.scene.toml` |
//! | Used by | None |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::live::{
    connect_id, device_of, first_line_over_udp, stop_recording, udp_with, wait_for_recording_file,
    BY_MILLISECONDS,
};
use super::{drop_files, headless, step_until, wait_until};
use crate::app::OctantApp;
use crate::requests::LiveCommand;
use crate::state::limits::LimitSet;
use crate::state::views::{SceneCamera, SceneView, WholeCamera};
use crate::state::{Intent, ViewId, ViewKind};
use crate::tests::Folder;
use eframe::egui;
use egui_kittest::Harness;
use std::path::{Path, PathBuf};

/// A file of the repository.
pub(super) fn repository(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .join(name)
}

/// The app with the example scene open.
fn glider() -> Harness<'static, OctantApp> {
    // Frames short enough for a double click.
    let mut harness = super::headless_choosing_every(Vec::new(), 1.0 / 60.0);
    drop_files(
        &mut harness,
        vec![repository("docs/examples/glider.scene.toml")],
    );
    harness.step();
    harness.step();
    harness
}

/// The 3D view that is open.
pub(super) fn scene(harness: &Harness<'_, OctantApp>) -> (ViewId, SceneView) {
    let views = harness.state().state.views();
    views
        .iter()
        .find_map(|view| match &view.kind {
            ViewKind::Scene(scene) => Some((view.id, scene.clone())),
            _ => None,
        })
        .expect("a 3D view")
}

/// What the scene of the view says, once it has been read.
pub(super) fn contents(harness: &mut Harness<'_, OctantApp>) -> Result<String, String> {
    let (view, scene) = scene(harness);
    let mut said = None;
    wait_until("the scene to be read", || {
        harness.step();
        said = crate::scene_host::host(&harness.ctx, view, &scene.file).contents();
        said.is_some().then_some(()).ok_or("reading".to_owned())
    });
    said.unwrap().map(|contents| contents.name.clone())
}

#[test]
fn a_scene_file_opens_as_a_3d_view_and_the_plot_stays_the_target_of_channels() {
    let harness = glider();
    let (view, _) = scene(&harness);
    let views = harness.state().state.views();
    assert_eq!(views.active().id, view);
    assert_eq!(views.active().title, "3D 2");
    assert_eq!(views.data_view().id, ViewId(1));
}

#[test]
fn the_camera_can_be_set_before_any_data_is_open() {
    use egui_kittest::kittest::Queryable;
    let mut harness = glider();
    if contents(&mut harness).is_err() {
        return;
    }
    harness.step();
    harness.get_by_label(crate::ui::views::scene::selection::RESET_LABEL);
    // A plot has nothing to set until something is open.
    let plot = Intent::SetActiveView(ViewId(1));
    harness.state_mut().state.apply(plot);
    harness.run_steps(2);
    assert!(harness.query_by_label("Display").is_none());
}

#[test]
fn plots_of_new_data_do_not_cover_a_3d_view() {
    let mut harness = glider();
    let (view, _) = scene(&harness);
    for name in ["bench_run.csv", "hot_fire.csv"] {
        drop_files(&mut harness, vec![super::fixture(name)]);
        super::wait_for_loads(&mut harness);
    }
    let state = &harness.state().state;
    let alone = crate::state::layout::Node::Tabs {
        views: vec![view],
        active: view,
    };
    let crate::state::layout::Node::Split { children, .. } = state.layout().page() else {
        panic!("two panels");
    };
    assert_eq!(children.last(), Some(&alone));
    let first = state.views().get(ViewId(1)).unwrap();
    assert!(
        !first.kind.channels().unwrap().is_empty(),
        "the empty plot is used"
    );
}

#[test]
fn dragging_and_the_wheel_move_the_camera_and_a_double_click_puts_it_back() {
    let mut harness = glider();
    // A computer without graphics says so, and has no camera to move.
    if contents(&mut harness).is_err() {
        return;
    }
    let centre = harness
        .ctx
        .content_rect()
        .lerp_inside(egui::vec2(0.62, 0.4));
    let button = |pressed, pos| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    };
    harness.event(egui::Event::PointerMoved(centre));
    harness.step();
    harness.event(button(true, centre));
    harness.step();
    let there = centre + egui::vec2(-50.0, 30.0);
    harness.event(egui::Event::PointerMoved(there));
    harness.step();
    harness.event(button(false, there));
    harness.step();
    harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: egui::vec2(0.0, 100.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    for _ in 0..30 {
        harness.step();
    }
    let camera = scene(&harness).1.camera;
    assert!(camera.heading < 320.0 && camera.height > 8.0, "{camera:?}");
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let asked = host.contents().unwrap().unwrap().follows[0].distance;
    let distance = camera.distance.expect("it keeps the distance it was given");
    assert!(distance < asked, "nearer: {camera:?}");
    for _ in 0..30 {
        harness.step();
    }
    for _ in 0..60 {
        harness.step();
    }
    for pressed in [true, false, true, false] {
        harness.event(button(pressed, there));
        harness.step();
    }
    harness.step();
    assert_eq!(scene(&harness).1.camera, SceneCamera::default());
}

#[test]
fn a_scene_that_cannot_be_read_says_why_and_the_app_goes_on() {
    let folder = Folder::new("scene-broken");
    let file = folder.file("broken.scene.toml", "octant-scene = 1\n");
    let mut harness = headless();
    drop_files(&mut harness, vec![file]);
    harness.step();
    let reason = contents(&mut harness).unwrap_err();
    assert!(reason.contains("name"), "{reason}");
    harness.step();
}

#[test]
fn a_workspace_keeps_the_scene_and_its_camera() {
    let view = SceneView {
        file: PathBuf::from("flight.scene.toml"),
        relative_file: None,
        camera: SceneCamera {
            distance: Some(2.0),
            follow: Some("Tail".to_owned()),
            whole: Some(WholeCamera::default()),
            ..SceneCamera::default()
        },
        path: false,
    };
    let kind = ViewKind::Scene(view);
    let text = serde_json::to_string(&kind).unwrap();
    assert!(text.contains("\"kind\":\"scene\""), "{text}");
    assert_eq!(serde_json::from_str::<ViewKind>(&text).unwrap(), kind);
}

/// The device of the glider's scene, with two of its values.
const GLIDER_DEVICE: &str = r#"
octant-device = 1
name = "Glider board"
[framing]
skip_first_partial = false
[lines]
time = { column = 0, unit = "ms" }
channels = [
  { name = "altitude", unit = "m" },
  { name = "rudder", unit = "deg" },
]
"#;

#[test]
fn a_replayed_recording_moves_the_model_to_the_playhead() {
    let folder = Folder::new("scene-replay");
    let recordings = folder.0.as_path();
    let mut harness = headless();
    harness
        .state_mut()
        .set_recordings_folder(recordings.to_path_buf());
    let device = device_of("glider.toml", GLIDER_DEVICE);
    let sender = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    // The rudder turns by 0.1 degree each 10 ms.
    let line = |tick: u32| format!("{},120.5,{}\n", 1_000 + tick * 10, f64::from(tick) * 0.1);
    let ticks = std::cell::Cell::new(0);
    let (address, id) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, Some(&device)),
        |tick| {
            ticks.set(tick);
            line(tick).into_bytes()
        },
    );
    let context = harness.ctx.clone();
    harness
        .state_mut()
        .run_live(LiveCommand::Record(id), &context);
    let file = wait_for_recording_file(&mut harness, recordings);
    let bytes = |app: &OctantApp| {
        let info = app.state.sources().first()?.live_info()?;
        info.recording.as_ref().map(|recording| recording.bytes)
    };
    let begun = bytes(harness.state()).unwrap_or(0);
    wait_until("two seconds of data in the recording", || {
        ticks.set(ticks.get() + 1);
        sender
            .send_to(line(ticks.get()).as_bytes(), address)
            .unwrap();
        std::thread::sleep(std::time::Duration::from_millis(2));
        harness.step();
        let now = bytes(harness.state()).unwrap_or(0);
        if now > begun + 8_000 {
            Ok(())
        } else {
            Err(format!("{now} bytes"))
        }
    });
    stop_recording(&mut harness, id);
    drop(harness);

    let mut harness = glider();
    if contents(&mut harness).is_err() {
        return;
    }
    drop_files(&mut harness, vec![file]);
    super::wait_for_loads(&mut harness);
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let wanted = host.contents().unwrap().unwrap().wanted.clone();
    let rudder = wanted.iter().position(|w| w.channel == "rudder").unwrap();
    let extent = harness.state().state.replay_extent().expect("a recording");
    let length = extent.end().duration_since(*extent.start());
    let source = &harness.state().state.sources()[0];
    let recorded = source.channels.iter().find(|c| c.id().name() == "rudder");
    let Some(octant_origin::Value::Float(first)) = recorded.and_then(|c| c.value(0)) else {
        panic!("the first angle");
    };
    for part in [0.25, 0.75] {
        let time = extent.start().saturating_add(length.mul_f64(part));
        harness.state_mut().state.apply(Intent::Scrub(time));
        harness.run_steps(2);
        let shown = host.asked().unwrap().values[rudder].expect("the rudder's angle");
        let expected = first + length.mul_f64(part).as_secs_f64() * 10.0;
        let angle = shown.now + (shown.next - shown.now) * shown.part;
        assert!((angle - expected).abs() < 0.02, "{angle} at {expected}");
    }
}

/// A glider that says where it is.
pub(super) const TRAVELLER_DEVICE: &str = r#"
octant-device = 1
name = "Glider board"
[framing]
skip_first_partial = false
[lines]
time = { column = 0, unit = "ms" }
channels = [
  { name = "latitude", unit = "deg" },
  { name = "longitude", unit = "deg" },
  { name = "altitude", unit = "m" },
  { name = "throttle", unit = "%" },
]
"#;

/// What [`TRAVELLER_DEVICE`] sends at the tenth of a second `tick`: it goes
/// 0.0001 degree east and 5 m up in each, its motor on for the first 10 s.
fn traveller_line(tick: u32) -> String {
    let (east, up) = (f64::from(tick) * 1e-4, f64::from(tick) * 5.0);
    let throttle = if tick < 100 { 80 } else { 0 };
    format!("{},45.0,{east:.5},{up},{throttle}\n", tick * 100)
}

/// The file of a scene of that glider in `folder`, with its model beside it.
pub(super) fn traveller_scene(folder: &Folder) -> PathBuf {
    let text = std::fs::read_to_string(repository("docs/examples/glider.scene.toml")).unwrap();
    let altitude = "altitude = \"board/altitude\"\n";
    let place = "place = [\"board/latitude\", \"board/longitude\"]\n";
    let text = text.replace(altitude, &format!("{altitude}{place}"));
    let model = repository("docs/examples/glider.glb");
    std::fs::copy(model, folder.0.join("glider.glb")).unwrap();
    folder.file("glider.scene.toml", &text)
}

/// The app with that scene, whose glider has flown for `ticks` tenths of a
/// second; `None` on a computer that cannot draw it.
pub(super) fn travelled(ticks: u32) -> Option<Harness<'static, OctantApp>> {
    let folder = Folder::new("scene-path");
    let file = traveller_scene(&folder);
    let mut harness = super::headless_choosing_every(Vec::new(), 1.0 / 60.0);
    let device = device_of("glider.toml", TRAVELLER_DEVICE);
    let sender = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let last = std::cell::Cell::new(0);
    let (address, _) = first_line_over_udp(
        &mut harness,
        &sender,
        |bind| udp_with(bind, BY_MILLISECONDS, Some(&device)),
        |tick| {
            last.set(tick);
            traveller_line(tick).into_bytes()
        },
    );
    for tick in last.get() + 1..=ticks {
        let line = traveller_line(tick);
        sender.send_to(line.as_bytes(), address).unwrap();
        if tick % 50 == 0 {
            harness.step();
        }
    }
    wait_until("all of the flight", || {
        harness.step();
        let source = &harness.state().state.sources()[0];
        let up = |channel: &&octant_origin::Channel| channel.id().name() == "altitude";
        let altitude = source.channels.iter().find(up);
        let last = altitude.and_then(|channel| channel.value(channel.times().len() - 1));
        let all = last == Some(octant_origin::Value::Float(f64::from(ticks) * 5.0));
        all.then_some(()).ok_or(format!("{last:?}"))
    });
    drop_files(&mut harness, vec![file]);
    harness.step();
    contents(&mut harness).ok()?;
    Some(harness)
}

#[test]
fn the_path_flown_is_a_wall_whose_places_and_times_are_the_datas() {
    use egui_kittest::kittest::Queryable;
    let Some(mut harness) = travelled(300) else {
        return;
    };
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    // The path ends at the vehicle, which comes to the newest data a moment
    // after it.
    wait_until("the path", || {
        harness.step();
        let path = host.asked().and_then(|asked| asked.path);
        let end = path.and_then(|path| path.flown.spots().next()?.last().copied());
        let there = end.is_some_and(|end| {
            (end.longitude - 0.03).abs() < 1e-9 && (end.altitude - 1_500.0).abs() < 1e-6
        });
        there.then_some(()).ok_or(format!("{end:?}"))
    });
    let path = host.asked().unwrap().path.unwrap();
    let line = path.flown.spots().next().unwrap();
    let (first, last) = (line[0], line[line.len() - 1]);
    let off = line.iter().find(|spot| spot.color != first.color).unwrap();
    // The motor's last value above 0 is at 9.9 s, 495 m up.
    assert!((off.altitude - 495.0).abs() < 1.0, "{off:?}");

    let whole = crate::ui::views::scene::controls::WHOLE_LABEL;
    harness.get_by_label(whole).click();
    harness.step();
    assert!(scene(&harness).1.camera.whole.is_some());
    let point = |harness: &Harness<'_, OctantApp>, at| {
        crate::ui::views::scene::kept::point_of(&harness.ctx, view, at)
    };
    // Where it began, half way and where it ended; none until all are in sight.
    let three = |harness: &Harness<'_, OctantApp>| -> Option<Vec<egui::Pos2>> {
        let at = [0.0, 0.5, 1.0].map(|share| [45.0, 0.03 * share, 1_500.0 * share]);
        at.into_iter().map(|at| point(harness, at)).collect()
    };
    wait_until("the whole flight in sight", || {
        harness.step();
        let asked = host.asked().unwrap().camera.whole;
        let there = asked.is_some_and(|whole| whole.share >= 1.0);
        let shown = three(&harness);
        let still = shown.is_some() && {
            for _ in 0..20 {
                harness.step();
                std::thread::sleep(std::time::Duration::from_millis(2));
            }
            shown == three(&harness)
        };
        (there && still).then_some(()).ok_or(format!("{asked:?}"))
    });
    let [begun, middle, end] = three(&harness).unwrap()[..] else {
        panic!("three places");
    };
    assert!(begun.x < middle.x && middle.x < end.x, "from left to right");
    assert!(end.y < begun.y - 50.0, "and up: {begun} {end}");

    // Below its top the wall is pointed at too.
    let foot = point(&harness, [45.0, 0.015, 0.0]).unwrap();
    harness.event(egui::Event::PointerMoved(middle.lerp(foot, 0.5)));
    harness.run_steps(3);
    let hover = crate::ui::views::plot::panel::hover_now(&harness.ctx).expect("a moment");
    let start = harness.state().state.time().unwrap().extent().start();
    let seconds = crate::ui::views::scene::path::seconds(start.as_nanos(), hover.as_nanos());
    // Half of the way is 15 s before its end. The time begins at the first line
    // that came, which on a busy computer is not the first that was sent.
    let half = last.seconds - 15.0;
    assert!((seconds - half).abs() < 0.1, "{seconds}, not {half}");
    let now = host.asked().unwrap().path.unwrap().now;
    assert!(now > half + 5.0, "the view does not take its own: {now}");

    // Without its path the view has no wall and no button for all of it.
    let hide = Intent::SetScenePath { view, shown: false };
    harness.state_mut().state.apply(hide);
    harness.run_steps(2);
    assert!(host.asked().unwrap().path.is_none());
    assert!(harness.query_by_label(whole).is_none());
}

#[test]
fn an_elevation_file_puts_the_real_ground_under_the_flight() {
    use egui_kittest::kittest::Queryable;
    let Some(mut harness) = travelled(300) else {
        return;
    };
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let relief = || host.asked().and_then(|asked| asked.relief);
    harness.state_mut().state.apply(Intent::SetActiveView(view));
    wait_until("a picture", || {
        harness.step();
        let shown = harness.query_by_label_contains("E000.hgt is not in Documents");
        shown.map(|_| ()).ok_or("no word of the file".to_owned())
    });
    assert!(relief().is_none(), "a smooth Earth without files");

    let folder = Folder::new("scene-terrain");
    crate::terrain::tests::level(&folder, "N45E000.hgt", 600);
    crate::terrain::tests::level(&folder, "N44E000.hgt", 600);
    crate::terrain::set_folder(&harness.ctx, &folder.0);
    crate::terrain::tend(&harness.ctx, |_| false);
    wait_until("the real ground", || {
        harness.step();
        let path = host.asked().and_then(|asked| asked.path);
        let foot = path.and_then(|path| Some(path.flown.spots().next()?.first()?.foot));
        let there = relief().is_some() && foot.is_some_and(|foot| foot > 600.0);
        there.then_some(()).ok_or(format!("{foot:?}"))
    });
    let relief = relief().unwrap();
    assert!((relief.height(45.0, 0.03) - 600.0).abs() < 1e-6);
    harness.step();
    harness.get_by_label("Real ground, 600 m above sea level");
}

#[test]
fn a_limit_passed_colors_the_wall_and_a_click_there_goes_to_the_alert() {
    use egui_kittest::kittest::Queryable;
    let Some(mut harness) = travelled(300) else {
        return;
    };
    let (view, open) = scene(&harness);
    let altitude = {
        let source = &harness.state().state.sources()[0];
        let mut channels = source.channels.iter();
        let found = channels.find(|channel| channel.id().name() == "altitude");
        found.unwrap().id().clone()
    };
    let limits = Intent::SetChannelLimits {
        channel: altitude,
        limits: Some(LimitSet {
            alarm: octant_origin::Limits::new(Some(500.0), None).ok(),
            ..LimitSet::default()
        }),
    };
    harness.state_mut().state.apply(limits);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    let ink = crate::ui::views::scene::path::Ink::Alarm.color();
    let alarm = [ink.r(), ink.g(), ink.b()];
    wait_until("the alarm on the path", || {
        harness.step();
        let path = host.asked().and_then(|asked| asked.path);
        let path = path.ok_or("no path".to_owned())?;
        let line = path.flown.spots().next().unwrap();
        if line[0].color != alarm {
            return Err("no alarm".to_owned());
        }
        // At its end it is red again: the device is silent.
        let over = line.iter().find(|spot| spot.color != alarm);
        let over = over.expect("no more of the path is red than was read");
        let read = (over.altitude - 495.0).abs() < 5.1;
        read.then_some(()).ok_or(format!("{over:?}"))
    });
    let whole = crate::ui::views::scene::controls::WHOLE_LABEL;
    harness.get_by_label(whole).click();
    let on_the_alarm = [45.0, 0.006, 300.0];
    let window = |harness: &Harness<'_, OctantApp>| {
        let time = harness.state().state.time().unwrap();
        (time.visible().clone(), time.extent().clone())
    };
    let (visible, extent) = window(&harness);
    assert_eq!(visible.end(), extent.end(), "the newest data at first");
    // On a busy computer the camera is still on its way after any number of
    // frames, and a click then falls beside the wall: another one follows, too
    // late to be a double click.
    wait_until("a click on the alarm", || {
        harness.run_steps(30);
        let there = host.asked().unwrap().camera.whole;
        if there.is_none_or(|whole| whole.share < 1.0) {
            return Err("the camera is on its way".to_owned());
        }
        let at = crate::ui::views::scene::kept::point_of(&harness.ctx, view, on_the_alarm);
        let at = at.ok_or("the alarm is out of sight".to_owned())?;
        for pressed in [None, Some(true), Some(false)] {
            harness.event(match pressed {
                None => egui::Event::PointerMoved(at),
                Some(pressed) => egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                },
            });
            harness.step();
        }
        harness.step();
        let (visible, extent) = window(&harness);
        // The alert is in the views, which left the newest data.
        let went = visible.start() == extent.start() && visible.end() < extent.end();
        went.then_some(()).ok_or(format!("{visible:?}"))
    });
}

/// A running simulator, stopped when it is dropped, so a failed test leaves
/// none behind.
struct Flight(std::process::Child);

impl Drop for Flight {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// Sends what devices once sent, the `files` in `folder` each to its UDP port,
/// to the app: `share` of it, over `seconds`. Its times are those of the devices.
fn send_recorded(folder: &Path, files: &[(&str, u16)], share: f64, seconds: f64) {
    let sender = std::net::UdpSocket::bind(("127.0.0.1", 0)).unwrap();
    let read = |&(name, port): &(&str, u16)| {
        let bytes = std::fs::read(folder.join(name)).unwrap();
        (bytes, ("127.0.0.1", port))
    };
    let all: Vec<_> = files.iter().map(read).collect();
    let steps = seconds * 500.0;
    let mut step = 0.0;
    while step < steps {
        for (bytes, to) in &all {
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let at = |step: f64| (bytes.len() as f64 * share * step / steps) as usize;
            for part in bytes[at(step)..at(step + 1.0)].chunks(1_200) {
                sender.send_to(part, to).unwrap();
            }
        }
        step += 1.0;
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Flies the demo flight into the app and writes a picture of the window at
/// each second of `OCTANT_FLIGHT_AT` (default 8,16,30) to `target/flight`. With
/// `OCTANT_FLIGHT_DATA`, a folder with what the devices once sent, that is sent
/// in 30 s in place of a flight: `OCTANT_FLIGHT_SHARE` of it, 1 for all; and
/// `OCTANT_FLIGHT_WHOLE` has the whole flight in sight.
/// Needs the built model (`flight/model/make.sh`), `flight-sim` built with the
/// same profile, and the UDP ports 9001 to 9003.
#[test]
#[ignore = "takes as long as the flight, and needs the model and a graphics device"]
fn the_demo_flight_moves_the_rocket() {
    let at = std::env::var("OCTANT_FLIGHT_AT").unwrap_or_else(|_| "8,16,30".to_owned());
    let mut harness = super::desktop();
    drop_files(
        &mut harness,
        vec![repository("flight/octant/launch.scene.toml")],
    );
    harness.step();
    assert_eq!(contents(&mut harness).unwrap(), "Dream Chaser launch");
    for (file, port) in [("rocket", 9_001), ("craft", 9_002), ("truth", 9_003)] {
        let text = std::fs::read_to_string(repository(&format!("flight/octant/{file}.toml")));
        let device = device_of(&format!("{file}.toml"), &text.unwrap());
        connect_id(
            &mut harness,
            udp_with(
                ([127, 0, 0, 1], port).into(),
                BY_MILLISECONDS,
                Some(&device),
            ),
        );
    }
    let _flight = if let Some(folder) = std::env::var_os("OCTANT_FLIGHT_DATA") {
        let share = std::env::var("OCTANT_FLIGHT_SHARE").map_or(1.0, |s| s.parse().unwrap());
        let files = [
            ("rocket.bin", 9_001),
            ("craft.bin", 9_002),
            ("truth.bin", 9_003),
        ];
        std::thread::spawn(move || send_recorded(Path::new(&folder), &files, share, 30.0));
        None
    } else {
        let mut simulator = std::env::current_exe().unwrap();
        simulator.pop();
        simulator.pop();
        simulator.push(format!("flight-sim{}", std::env::consts::EXE_SUFFIX));
        let started = std::process::Command::new(simulator).spawn();
        Some(Flight(started.expect("flight-sim is built")))
    };
    if std::env::var_os("OCTANT_FLIGHT_WHOLE").is_some() {
        let (view, _) = scene(&harness);
        let camera = SceneCamera {
            whole: Some(WholeCamera::default()),
            ..SceneCamera::default()
        };
        let whole = Intent::SetSceneCamera { view, camera };
        harness.state_mut().state.apply(whole);
    }
    step_until(&mut harness, "three sources", |app| {
        app.state.sources().len() == 3
    });
    let begun = std::time::Instant::now();
    let folder = repository("target/flight");
    std::fs::create_dir_all(&folder).unwrap();
    for second in at.split(',').map(|s| s.trim().parse::<u64>().unwrap()) {
        while begun.elapsed().as_secs() < second {
            for _ in 0..4 {
                harness.step();
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            // The test renderer keeps each new picture of the scene until it
            // draws: without this they pile up.
            harness.render().unwrap();
        }
        let picture = harness.render().unwrap();
        picture
            .save(folder.join(format!("{second:04}.png")))
            .unwrap();
    }
}

/// Sends a recorded flight of Petrel into the app in 40 s, and writes a picture
/// of the window every 4 s to `target/petrel`. Needs the built model
/// (`flight/model/aircraft.sh`), `target/petrel/petrel.bin` (`cargo run --release
/// -p flight-sim --bin petrel -- --speed 0 --record target/petrel`) and the UDP
/// port 9004.
#[test]
#[ignore = "needs the model, a recorded flight and a graphics device"]
fn a_recorded_flight_moves_petrel() {
    let mut harness = super::desktop();
    drop_files(
        &mut harness,
        vec![repository("flight/octant/petrel.scene.toml")],
    );
    harness.step();
    assert_eq!(contents(&mut harness).unwrap(), "Petrel");
    let text = std::fs::read_to_string(repository("flight/octant/petrel.toml")).unwrap();
    let device = device_of("petrel.toml", &text);
    let from = ([127, 0, 0, 1], 9_004).into();
    connect_id(&mut harness, udp_with(from, BY_MILLISECONDS, Some(&device)));
    let folder = repository("target/petrel");
    let sent = folder.clone();
    let sender = std::thread::spawn(move || {
        send_recorded(&sent, &[("petrel.bin", 9_004)], 1.0, 40.0);
    });
    step_until(&mut harness, "its source", |app| {
        app.state.sources().len() == 1
    });
    let begun = std::time::Instant::now();
    for picture in 1..=10 {
        while begun.elapsed().as_secs() < picture * 4 {
            for _ in 0..4 {
                harness.step();
                std::thread::sleep(std::time::Duration::from_millis(8));
            }
            harness.render().unwrap();
        }
        let image = harness.render().unwrap();
        image
            .save(folder.join(format!("window-{picture:02}.png")))
            .unwrap();
    }
    sender.join().unwrap();
    let source = &harness.state().state.sources()[0];
    let mach = source
        .channels
        .iter()
        .find(|channel| channel.id().name() == "mach")
        .unwrap();
    assert!(mach.len() > 20_000, "{} values of Mach", mach.len());
}
