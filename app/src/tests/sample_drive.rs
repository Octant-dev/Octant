//! # Sample Drive Tests
//!
//! The drive that comes with Octant beside the two flights: a small rover that
//! weaves through cones in a yard, crosses a bridge and backs into its dock. It
//! is placed in metres and turned by roll, pitch and yaw, and its recording was
//! made without a device file. The drive is worked out here, always the same;
//! `tools/samples/scenes.sh` has it written.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/tests/sample_drive.rs` | Tests | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `the_sample_drive_goes_round_the_yard_and_back_to_its_dock` | test | it stays clear of the cones, on the bridge, and within what its wheels can do |
//! | `the_sample_drive_moves_its_scene` | test | the recording, its workspace and its scene fit, and the model stands where the data says |
//! | `the_sample_drive_is_written` | test, ignored | writes it with its scene and its workspace |
//! | `the_sample_drive_is_pictured` | test, ignored | writes pictures of the window at moments of it to `target/samples` |
//!
//! ## Design
//!
//! The rover steers with its front wheels, so where it goes is a smooth curve
//! through a few places, and all else follows from that: how fast it dares to
//! turn, how its wheels are steered, and by the height under each axle how it
//! leans on the ramps of the bridge.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::recorded`]; `app/assets/samples/`, `flight/octant/`, `target/samples/` |
//! | Used by | `cargo test`; `tools/samples/scenes.sh` |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::recorded::{Column, Recorded};
use super::scene::{contents, repository, scene};
use super::{desktop, drop_files, headless_choosing, wait_for_loads, Folder};
use crate::state::Intent;
use crate::workspace_file::WorkspaceDocument;
use octant_origin::Timestamp;
use std::path::Path;
use std::time::Duration;

/// What its recording and its workspace are called.
const NAME: &str = "Magpie drive";
/// When it was driven: 2026-12-26, 16:00 UTC.
const DRIVEN: i64 = 1_798_300_800_000_000_000;
/// Samples a second.
const RATE: f64 = 20.0;
/// Between its axles and between its wheels, and the radius of a wheel, m.
const BASE: f64 = 0.66;
const TRACK: f64 = 0.684;
const TYRE: f64 = 0.165;
/// The places its way goes through on to the dock, east and north, m.
const WAY: [[f64; 2]; 26] = [
    [0.0, 0.0],
    [0.0, 0.9],
    [0.75, 2.0],
    [2.2, 1.95],
    [4.5, 0.72],
    [6.0, 0.0],
    [7.5, -0.72],
    [9.0, 0.0],
    [10.5, 0.72],
    [12.0, 0.0],
    [13.5, -0.72],
    [15.6, 0.2],
    [17.2, 2.8],
    [17.2, 6.2],
    [15.4, 8.7],
    [12.8, 9.0],
    [9.4, 9.0],
    [6.0, 9.0],
    [2.6, 9.0],
    [-0.6, 8.8],
    [-3.2, 7.4],
    [-4.2, 4.9],
    [-3.3, 2.7],
    [-1.4, 2.3],
    [-0.1, 4.0],
    [0.0, 6.0],
];
/// The cones, m east, all at 0 north.
const CONES: [f64; 4] = [4.5, 7.5, 10.5, 13.5];
/// What the rover does, by the number of its mode.
const MODES: [&str; 4] = ["Docked", "Driving", "On the bridge", "Backing in"];

/// The rover at a moment.
#[derive(Clone, Copy, Debug, Default)]
struct Now {
    /// Seconds from the beginning.
    time: f64,
    /// East, north and up from the dock, m.
    at: [f64; 3],
    /// Roll, pitch and yaw about ahead, left and up, degrees: the yaw from
    /// east, the pitch below 0 with the nose up.
    turned: [f64; 3],
    /// m/s, below 0 backwards.
    speed: f64,
    /// Of the front wheels, degrees to the left.
    steering: f64,
    /// How far the left and the right wheels have turned, degrees.
    wheels: [f64; 2],
    /// The camera's turn and nod, degrees.
    camera: [f64; 2],
    /// Of the motors, A.
    current: f64,
    /// What is left in the battery, %.
    battery: f64,
    /// Its place in [`MODES`].
    mode: usize,
}

/// How high the ground is at a place: the yard, or the bridge over it.
fn ground([x, y]: [f64; 2]) -> f64 {
    let ramp = ((x - 6.0) / 2.4).min((12.8 - x) / 2.4).clamp(0.0, 1.0);
    if (y - 9.0).abs() < 0.85 {
        ramp * 0.6
    } else {
        0.0
    }
}

/// Points on the smooth way through [`WAY`], 1 cm apart or less.
fn way() -> Vec<[f64; 2]> {
    let place = |index: isize| {
        let last = WAY.len() - 1;
        let end = |a: usize, b: usize| [0, 1].map(|k| 2.0 * WAY[a][k] - WAY[b][k]);
        match usize::try_from(index) {
            Err(_) => end(0, 1),
            Ok(index) if index > last => end(last, last - 1),
            Ok(index) => WAY[index],
        }
    };
    let mut points = vec![WAY[0]];
    for index in 1..WAY.len().cast_signed() {
        let four = [-2, -1, 0, 1].map(|by| place(index + by));
        for step in 1..=400 {
            let share = f64::from(step) / 400.0;
            points.push([0, 1].map(|k| {
                let [before, from, to, after] = four.map(|one| one[k]);
                let begin = (to - before) / 2.0;
                let end = (after - from) / 2.0;
                let bend = 3.0 * (to - from) - 2.0 * begin - end;
                let twist = 2.0 * (from - to) + begin + end;
                from + share * (begin + share * (bend + share * twist))
            }));
        }
    }
    points
}

/// How far apart two places are, m.
fn apart(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Its way as the rover drives it: for each centimeter the place, the yaw in
/// radians and the bend, 1/m, with the corners of the curve taken smoothly.
fn driven() -> Vec<([f64; 2], f64, f64)> {
    let mut spots = vec![WAY[0]];
    // Exactly a centimeter from each to the next, or its speed would not be true.
    let mut last = WAY[0];
    for at in way() {
        while apart(last, at) >= 0.01 {
            let share = 0.01 / apart(last, at);
            last = [0, 1].map(|k| last[k] + (at[k] - last[k]) * share);
            spots.push(last);
        }
    }
    spots.push(WAY[WAY.len() - 1]);
    let count = spots.len();
    let near = |index: usize, by: usize| {
        let (low, high) = (index.saturating_sub(by), (index + by).min(count - 1));
        (spots[low], spots[high], (high - low) as f64)
    };
    let mut yaws: Vec<f64> = Vec::new();
    for index in 0..count {
        let (a, b, _) = near(index, 12);
        let yaw = (b[1] - a[1]).atan2(b[0] - a[0]);
        let last = yaws.last().copied().unwrap_or(yaw);
        let turns = ((last - yaw) / std::f64::consts::TAU).round();
        yaws.push(yaw + turns * std::f64::consts::TAU);
    }
    let bend = |index: usize| {
        let (low, high) = (index.saturating_sub(25), (index + 25).min(count - 1));
        let far: f64 = (low..high).map(|k| apart(spots[k], spots[k + 1])).sum();
        (yaws[high] - yaws[low]) / far
    };
    (0..count)
        .map(|index| (spots[index], yaws[index], bend(index)))
        .collect()
}

/// A little unrest, -1 to 1, the same each time.
fn unrest(time: f64, which: f64) -> f64 {
    let wave = |hertz: f64, by: f64| (std::f64::consts::TAU * hertz * time + by * which).sin();
    (wave(1.7, 1.3) + wave(3.1, 2.9) + wave(7.3, 4.1)) / 3.0
}

/// The drive, a moment for each sample.
fn drive() -> Vec<Now> {
    let spots = driven();
    let end = spots.len() - 1;
    // How fast it may be at each centimeter, so that it can still slow down.
    let mut most: Vec<f64> = spots
        .iter()
        .map(|(at, _, bend)| {
            let on_bridge = ground(*at) > 0.0;
            let straight: f64 = if on_bridge { 0.7 } else { 1.3 };
            straight.min((0.9 / bend.abs().max(1e-3)).sqrt())
        })
        .collect();
    most[end] = 0.0;
    for index in (0..end).rev() {
        most[index] = most[index].min((most[index + 1].powi(2) + 2.0 * 0.6 * 0.01).sqrt());
    }
    let mut all = Vec::new();
    let mut now = Now {
        battery: 86.0,
        turned: [0.0, 0.0, 90.0],
        ..Now::default()
    };
    // How far along the way it is, cm; and how far it has still to go back, m.
    let (mut along, mut back) = (0.0_f64, WAY[WAY.len() - 1][1]);
    let mut stood = 0.0;
    let step = 1.0 / RATE;
    while all.len() < 4_000 {
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let index = (along as usize).min(end);
        let (mut spot, yaw, bend) = spots[index];
        let before = now.speed;
        let arrived = index >= end;
        if now.time < 4.0 {
            now.mode = 0;
        } else if !arrived {
            now.speed = (now.speed + 0.5 * step).min(most[index]).max(0.02);
            along += now.speed * step * 100.0;
            now.mode = if ground(spot) > 0.0 { 2 } else { 1 };
        } else if stood < 1.5 {
            (now.speed, now.mode) = (0.0, 3);
            stood += step;
        } else if back > 0.0 {
            let slow = (2.0 * 0.4 * back).sqrt().min(0.6);
            now.speed = (now.speed - 0.4 * step).max(-slow).min(-0.01);
            back = (back + now.speed * step).max(0.0);
        } else {
            (now.speed, now.mode) = (0.0, 0);
            stood += step;
            if stood > 5.5 {
                break;
            }
        }
        let backing = arrived && now.time > 4.0;
        if backing {
            spot = [0.0, back];
        }
        let yaw = if backing {
            std::f64::consts::FRAC_PI_2
        } else {
            yaw
        };
        let bend = if backing { 0.0 } else { bend };
        let axle = |by: f64| ground([spot[0] + yaw.cos() * by, spot[1] + yaw.sin() * by]);
        let (front, rear) = (axle(BASE / 2.0), axle(-BASE / 2.0));
        let shaken = (now.speed.abs() / 1.3) * unrest(now.time, 1.0);
        now.at = [spot[0], spot[1], f64::midpoint(front, rear)];
        now.turned = [
            0.5 * shaken - 1.6 * now.speed * now.speed * bend,
            (rear - front).atan2(BASE).to_degrees()
                + 0.25 * unrest(now.time, 2.0) * now.speed.abs(),
            (yaw.to_degrees() + 180.0).rem_euclid(360.0) - 180.0,
        ];
        now.steering = (bend * BASE).atan().to_degrees();
        for (wheel, side) in now.wheels.iter_mut().zip([-1.0, 1.0]) {
            *wheel += now.speed * step * (1.0 + side * bend * TRACK / 2.0) / TYRE * 57.295_779_5;
        }
        // The camera looks where the way goes, and back at the dock at the end.
        let look = if backing { 180.0 } else { now.steering * 1.4 };
        let nod = if now.mode == 2 { -18.0 } else { -6.0 };
        now.camera[0] += (look - now.camera[0]).clamp(-110.0 * step, 110.0 * step);
        now.camera[1] += (nod - now.camera[1]).clamp(-40.0 * step, 40.0 * step);
        let climb = (front - rear) / BASE * now.speed.signum();
        let push = (now.speed.abs() - before.abs()) / step;
        let work = 2.2 * now.speed.abs() + 26.0 * climb * now.speed.abs() + 3.0 * push.max(0.0);
        now.current = (0.6 + work.max(-0.3) + 0.25 * shaken).max(0.2);
        now.battery -= now.current * step / 900.0;
        all.push(now);
        now.time += step;
    }
    all
}

/// Its recording.
fn recording(drive: &[Now]) -> Recorded {
    #[allow(clippy::cast_possible_truncation)]
    let time =
        |now: Now| Timestamp::from_nanos(DRIVEN + (now.time * 1e3).round() as i64 * 1_000_000);
    let of = |name: &str, label: &str, value: fn(Now) -> f64| {
        Column::new(name, drive.iter().copied(), time, value).labelled(label)
    };
    Recorded::of(NAME, Timestamp::from_nanos(DRIVEN))
        .over("Serial port, simulated")
        .columns([
            of("mode", "Mode", |now| now.mode as f64).states(&MODES),
            of("x", "East", |now| now.at[0]).unit("m"),
            of("y", "North", |now| now.at[1]).unit("m"),
            of("z", "Up", |now| now.at[2]).unit("m"),
            of("roll", "Roll", |now| now.turned[0]).unit("deg"),
            of("pitch", "Pitch", |now| now.turned[1]).unit("deg"),
            of("yaw", "Yaw", |now| now.turned[2]).unit("deg"),
            of("speed", "Speed", |now| now.speed).unit("m/s"),
            of("steering", "Steering", |now| now.steering).unit("deg"),
            of("wheel_left", "Left wheels", |now| now.wheels[0]).unit("deg"),
            of("wheel_right", "Right wheels", |now| now.wheels[1]).unit("deg"),
            of("camera_pan", "Camera pan", |now| now.camera[0]).unit("deg"),
            of("camera_tilt", "Camera tilt", |now| now.camera[1]).unit("deg"),
            // Four turns a second would be a flicker.
            of("scanner", "Scanner", |now| now.time * 180.0).unit("deg"),
            of("motor_current", "Motor current", |now| now.current).unit("A"),
            of("battery", "Battery", |now| now.battery).unit("%"),
        ])
}

/// Writes it with its scene, its model if it is `there`, and its workspace into
/// `folder`.
fn write(folder: &Path) {
    std::fs::write(
        folder.join(format!("{NAME}.octrec")),
        recording(&drive()).bytes(),
    )
    .unwrap();
    for file in [
        "flight/octant/magpie.scene.toml",
        "flight/octant/magpie.glb",
    ] {
        let from = repository(file);
        std::fs::copy(&from, folder.join(from.file_name().unwrap())).unwrap();
    }
    let workspace = format!("{NAME}.octant");
    let from = repository(&format!("app/assets/samples/{workspace}"));
    std::fs::copy(from, folder.join(workspace)).unwrap();
}

#[test]
fn the_sample_drive_goes_round_the_yard_and_back_to_its_dock() {
    let drive = drive();
    let last = drive.last().unwrap();
    assert!((40.0..120.0).contains(&last.time), "{last:?}");
    assert!(last.at.iter().all(|c| c.abs() < 0.02) && last.mode == 0);
    let sides = |now: &Now| (now.at[2] > 0.0).then_some(now.at[1]);
    assert!(drive
        .iter()
        .filter_map(sides)
        .all(|y| (y - 9.0).abs() < 0.25));
    let top = drive.iter().map(|now| now.at[2]).fold(0.0, f64::max);
    assert!((top - 0.6).abs() < 1e-6);
    for now in &drive {
        for cone in CONES {
            let far = apart([now.at[0], now.at[1]], [cone, 0.0]);
            assert!(far > 0.6, "{now:?}");
        }
        assert!(now.steering.abs() < 36.0, "{now:?}");
        assert!(now.current < 12.0 && now.battery > 50.0, "{now:?}");
    }
    for two in drive.windows(2) {
        let gone = apart([two[0].at[0], two[0].at[1]], [two[1].at[0], two[1].at[1]]);
        // As far as its speed says, to the centimeter its places are apart.
        let said = two[1].speed.abs() / RATE;
        assert!((gone - said).abs() < 0.015, "{two:?}");
        let turned = (two[1].turned[2] - two[0].turned[2] + 180.0).rem_euclid(360.0) - 180.0;
        assert!(turned.abs() < 8.0, "{two:?}");
    }
}

#[test]
fn the_sample_drive_workspace_leaves_nothing_out() {
    let folder = Folder::new("sample-drive-pages");
    let file = folder.0.join(format!("{NAME}.octrec"));
    std::fs::write(&file, recording(&drive()).bytes()).unwrap();
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![file]);
    wait_for_loads(&mut harness);
    let from = repository(&format!("app/assets/samples/{NAME}.octant"));
    let text = std::fs::read_to_string(from).unwrap();
    let document = WorkspaceDocument::from_json(&text).unwrap();
    assert_eq!(document.skipped_views, 0);
    let views = document.views.iter();
    let shown: Vec<_> = views
        .flat_map(|view| view.kind.channels().unwrap_or_default())
        .collect();
    let sources = harness.state().state.sources();
    let sent = sources.iter().flat_map(|source| source.channels.iter());
    for channel in sent {
        assert!(
            shown.contains(&channel.id()),
            "{} is on no page",
            channel.id()
        );
    }
}

#[test]
#[ignore = "needs the model, which Blender makes; tools/samples/scenes.sh runs it"]
fn the_sample_drive_is_written() {
    let folder = repository("target/samples/scenes");
    std::fs::create_dir_all(&folder).unwrap();
    write(&folder);
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![folder.join(format!("{NAME}.octant"))]);
    wait_for_loads(&mut harness);
    harness.run();
    let state = &harness.state().state;
    assert_eq!(state.sources().len(), 1);
    assert!(state.unresolved_sources().is_empty());
    let shown = state.views().iter().filter_map(|view| view.kind.plot());
    for id in shown.flat_map(|plot| &plot.channels) {
        assert!(state.channel(id).is_some(), "{id} is in the recording");
    }
    let (_, view) = scene(&harness);
    assert!(view.file.starts_with(&folder), "{}", view.file.display());
    contents(&mut harness).unwrap();
}

#[test]
fn the_sample_drive_moves_its_scene() {
    // The scene with a model that has its parts, for the real one is not in the
    // repository.
    let folder = Folder::new("sample-drive");
    let drive = drive();
    let file = folder.0.join(format!("{NAME}.octrec"));
    std::fs::write(&file, recording(&drive).bytes()).unwrap();
    let text = std::fs::read_to_string(repository("flight/octant/magpie.scene.toml")).unwrap();
    let mut kept = String::new();
    for table in text.split_inclusive("\n\n") {
        if !table.contains("part = ") {
            kept.push_str(table);
        }
    }
    kept.push_str("[[follow]]\nname = \"Rover\"\npart = \"Body\"\ndistance = 4.5\n");
    let kept = kept.replace("magpie.glb", "glider.glb");
    std::fs::write(folder.0.join("drive.scene.toml"), kept).unwrap();
    std::fs::copy(
        repository("docs/examples/glider.glb"),
        folder.0.join("glider.glb"),
    )
    .unwrap();
    let mut harness = headless_choosing(Vec::new());
    drop_files(&mut harness, vec![file]);
    wait_for_loads(&mut harness);
    drop_files(&mut harness, vec![folder.0.join("drive.scene.toml")]);
    harness.step();
    if contents(&mut harness).is_err() {
        return;
    }
    let half = &drive[drive.len() / 2];
    let at = Timestamp::from_nanos(DRIVEN).saturating_add(Duration::from_secs_f64(half.time));
    harness.state_mut().state.apply(Intent::Scrub(at));
    let (view, open) = scene(&harness);
    let host = crate::scene_host::host(&harness.ctx, view, &open.file);
    super::wait_until("the rover where the data says", || {
        harness.step();
        let asked = host.asked();
        let values = asked.as_ref().map(|asked| asked.values.clone());
        let east = values.and_then(|values| values.first().copied().flatten());
        let there = east.is_some_and(|east| (east.now - half.at[0]).abs() < 1e-9);
        let way = asked.and_then(|asked| asked.path);
        let way = way.and_then(|path| path.flown.spots().next().map(<[_]>::len));
        (there && way.is_some_and(|spots| spots > 100))
            .then_some(())
            .ok_or(format!("{east:?}, {way:?}"))
    });
}

#[test]
#[ignore = "needs what tools/samples/scenes.sh makes, and a graphics device"]
fn the_sample_drive_is_pictured() {
    let folder = repository("target/samples");
    let mut harness = desktop();
    drop_files(
        &mut harness,
        vec![folder.join(format!("scenes/{NAME}.octant"))],
    );
    wait_for_loads(&mut harness);
    for (number, second) in [12, 36, 60].into_iter().enumerate() {
        let state = &mut harness.state_mut().state;
        state.apply(Intent::TurnPage(number));
        let start = *state.replay_extent().unwrap().start();
        state.apply(Intent::Scrub(
            start.saturating_add(Duration::from_secs(second)),
        ));
        if number == 0 {
            contents(&mut harness).unwrap();
        }
        for _ in 0..60 {
            harness.step();
            std::thread::sleep(Duration::from_millis(10));
        }
        let name = format!("magpie-{}.png", number + 1);
        harness.render().unwrap().save(folder.join(name)).unwrap();
    }
}
