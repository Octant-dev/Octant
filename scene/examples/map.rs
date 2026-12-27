//! # Map picture
//!
//! Draws a part of the Earth's map to a file, and says how long one took.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/examples/map.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! `cargo run --release -p octant-scene --example map -- <out.png> <latitude>
//! <longitude> <degrees across> [light] [photo]`
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use octant_scene::{MapColors, MapRenderer, MapView, Studio};
use std::time::Instant;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let words: Vec<String> = std::env::args().skip(1).collect();
    let [out, latitude, longitude, across, ..] = words.as_slice() else {
        return Err("map <out.png> <latitude> <longitude> <degrees across> [light] [photo]".into());
    };
    let has = |word: &str| words.iter().any(|w| w == word);
    let (sea, land, coast) = if has("light") {
        ([232, 236, 240], [250, 250, 249], [140, 150, 160])
    } else {
        ([13, 16, 20], [38, 40, 44], [104, 114, 124])
    };
    let across: f64 = across.parse()?;
    let latitude: f64 = latitude.parse()?;
    let size = [1600, 900];
    let view = MapView {
        middle: [latitude, longitude.parse()?],
        span: [across * 900.0 / 1600.0, across],
        size,
        colors: MapColors {
            sea,
            land,
            coast,
            photograph: if has("photo") { 1.0 } else { 0.0 },
            relief: 0.5,
        },
    };
    let begun = Instant::now();
    let mut renderer = MapRenderer::new(&Studio::default())?;
    println!(
        "{}: ready after {:?}",
        renderer.device_name(),
        begun.elapsed()
    );
    let mut picture = renderer.draw(&view)?;
    let begun = Instant::now();
    for _ in 0..50 {
        picture = renderer.draw(&view)?;
    }
    println!("{:?} a picture", begun.elapsed() / 50);
    image::save_buffer(
        out,
        &picture.pixels,
        size[0],
        size[1],
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
