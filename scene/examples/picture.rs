//! # Picture
//!
//! Draws one picture of a scene with values given on the command line:
//! `cargo run --release -p octant-scene --example picture -- <file.scene.toml>
//! <out.png> <width>x<height> [camera.heading=320] [channel=value]...`
//!
//! `path=<file>` draws a path flown too: a line of the file is a time in seconds,
//! a latitude, a longitude, an altitude in metres and a color as `rrggbb`, with
//! commas between. `path.now` is the moment shown, `path.every` how far apart its
//! upright lines are, and `path.whole=1` has the whole flight in sight.
//!
//! `ground=<folder>` draws the real ground, from the elevation files (`.hgt`) there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/examples/picture.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_origin::elevation::{sample, Corner, Stack, Tile};
use octant_scene::{
    Camera, Flown, Path, Relief, Renderer, Sample, Scene, Spot, Studio, View, Whole,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// Reads a line of a path.
fn spot(line: &str) -> Option<Spot> {
    let mut parts = line.split(',');
    let mut number = || parts.next()?.trim().parse::<f64>().ok();
    let (seconds, latitude, longitude, altitude) = (number()?, number()?, number()?, number()?);
    let color = u32::from_str_radix(parts.next()?.trim(), 16).ok()?;
    let [_, red, green, blue] = color.to_be_bytes();
    #[allow(clippy::cast_possible_truncation)]
    Some(Spot {
        latitude,
        longitude,
        altitude,
        foot: 0.0,
        seconds: seconds as f32,
        color: [red, green, blue],
    })
}

/// Reads the elevation files in a folder.
fn ground(folder: &str) -> Result<BTreeMap<Corner, Stack>, String> {
    let mut found = BTreeMap::new();
    for entry in std::fs::read_dir(folder).map_err(|error| error.to_string())? {
        let path = entry.map_err(|error| error.to_string())?.path();
        let name = path.file_stem().and_then(|name| name.to_str());
        let corner = name.and_then(Corner::parse);
        let Some(corner) = corner.filter(|_| path.extension().is_some_and(|end| end == "hgt"))
        else {
            continue;
        };
        let bytes = std::fs::read(&path).map_err(|error| error.to_string())?;
        let tile = Tile::read(corner, &bytes).map_err(|error| error.to_string())?;
        found.insert(corner, Stack::new(tile));
    }
    Ok(found)
}

/// Reads the scene, draws it and writes the picture.
fn main() -> Result<(), String> {
    let mut args = std::env::args().skip(1);
    let mut next = || args.next().ok_or("scene file, picture and size are needed");
    let (file, out, size) = (next()?, next()?, next()?);
    let set: Vec<(String, String)> = args
        .filter_map(|a| a.split_once('=').map(|(n, v)| (n.to_owned(), v.to_owned())))
        .collect();
    let get = |name: &str| {
        let found = set.iter().find(|(known, _)| known == name);
        found.map(|(_, value)| value.as_str())
    };
    let camera = |name: &str, other: f32| get(name).and_then(|v| v.parse().ok()).unwrap_or(other);
    let scene = Scene::open(std::path::Path::new(&file))?;
    let mut renderer = Renderer::new(&Studio::default(), &scene)?;
    let (width, height) = size.split_once('x').ok_or("the size is <width>x<height>")?;
    let mut line = Vec::new();
    let flown = match get("path") {
        Some(file) => {
            let text = std::fs::read_to_string(file).map_err(|error| error.to_string())?;
            line = text.lines().filter_map(spot).collect();
            Flown::new(&[line.clone().into()], None, None)
        }
        None => None,
    };
    let whole = flown.as_ref().filter(|_| get("path.whole").is_some());
    let whole = whole.map(|flown| Whole {
        share: camera("path.whole", 1.0),
        heading: camera("camera.heading", flown.side()),
        height: camera("camera.height", 35.0),
        distance: get("camera.distance").and_then(|v| v.parse().ok()),
    });
    let mut view = View {
        relief: None,
        values: scene
            .wanted()
            .iter()
            .map(|w| {
                // A value is given as `channel=`, or as `device/channel=` when two devices have one of that name.
                let whole = format!("{}/{}", w.device, w.channel);
                let (_, value) = set
                    .iter()
                    .find(|(known, _)| *known == w.channel || *known == whole)?;
                let value = value.parse().ok()?;
                Some(Sample::steady(value))
            })
            .collect(),
        seconds: 3.0,
        camera: Camera {
            heading: camera("camera.heading", 320.0),
            height: camera("camera.height", 8.0),
            distance: get("camera.distance").and_then(|v| v.parse().ok()),
            follow: get("camera.follow").map(str::to_owned),
            from: None,
            whole,
        },
        path: flown.map(|flown| Path {
            flown: Arc::new(flown),
            now: camera("path.now", f32::MAX),
            every: camera("path.every", 0.0),
            edge: [0; 3],
            scale: 1.0,
        }),
        size: [width, height].map(|side| side.parse().unwrap_or(720)),
    };
    let first = renderer.draw(&scene, &view)?;
    if let Some(folder) = get("ground") {
        let tiles = ground(folder)?;
        let [latitude, longitude, _] = first.sight.eye();
        let start = std::time::Instant::now();
        let relief = Relief::new([latitude, longitude], |latitude, longitude, apart| {
            let known = sample(|corner| tiles.get(&corner), latitude, longitude, apart)?;
            Some(known.height())
        });
        println!("the ground around the camera: {:?}", start.elapsed());
        view.relief = relief.map(Arc::new);
        if let Some(path) = &mut view.path {
            let flown = Flown::new(&[line.into()], None, view.relief.as_deref());
            path.flown = flown.map(Arc::new).unwrap_or(path.flown.clone());
        }
        renderer.draw(&scene, &view)?;
    }
    let mut times = Vec::new();
    for _ in 0..30 {
        let start = std::time::Instant::now();
        renderer.draw(&scene, &view)?;
        times.push(start.elapsed());
    }
    times.sort_unstable();
    println!(
        "{}: {:?}, at most {:?}",
        renderer.device_name(),
        times[15],
        times[29]
    );
    let picture = renderer.draw(&scene, &view)?.picture;
    let [width, height] = picture.size;
    image::save_buffer(out, &picture.pixels, width, height, image::ColorType::Rgba8)
        .map_err(|error| error.to_string())
}
