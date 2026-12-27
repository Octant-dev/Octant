//! # Picture
//!
//! The picture of the welcome page: the light of a [scene](super::scenes) in
//! square dots on a grid, thinning out to the left where the page's text is.
//! Gray, but for a fire, whose dots are colored by its heat.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/regions/workspace/picture.rs` | UI regions | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`paint`] | fn | paints the picture chosen over a rectangle, as the theme shows it |
//! | [`forget`] | fn | lets go of the picture kept, once the page is gone |
//! | [`dots`] | fn | the light of each dot of a grid, none at the left |
//!
//! ## How it is drawn
//!
//! ```mermaid
//! flowchart LR
//!     scene["scenes: light at each cell,<br/>on several threads"] --> dots["dots: faded to the left<br/>and at the top"]
//!     dots -- "Bayer steps give a side of 0, 2, 3 or 4 fifths" --> image["one texture"]
//!     image -- "kept until the size, the picture or the theme changes" --> screen
//! ```
//!
//! The picture is worked out once for a size in pixels, a picture and a theme,
//! never per frame. While the window is being resized the picture there is is
//! stretched, and drawn anew once the size has stayed the same for
//! [`SETTLE`] seconds: a fire takes longer to draw than a frame.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::scenes`]; [`WelcomePicture`], [`ColorScheme`]; [`crate::parallel::map`]; [`crate::theme`] (whether it is dark); `egui` textures |
//! | Used by | [`super::welcome`]; [`super::render`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::scenes::{self, Light};
use crate::state::{ColorScheme, WelcomePicture};
use crate::theme;
use eframe::egui;

/// Side of a grid cell, in points.
const CELL: f32 = 5.0;
/// How long the size must stay the same before the picture is drawn anew, in
/// seconds.
const SETTLE: f64 = 0.12;
/// The most cells a side of the grid may have, whatever size a window claims.
const MAX_CELLS: usize = 2_048;
/// The order in which a dot's cells take their steps, 8 by 8.
const BAYER: [[u8; 8]; 8] = [
    [0, 32, 8, 40, 2, 34, 10, 42],
    [48, 16, 56, 24, 50, 18, 58, 26],
    [12, 44, 4, 36, 14, 46, 6, 38],
    [60, 28, 52, 20, 62, 30, 54, 22],
    [3, 35, 11, 43, 1, 33, 9, 41],
    [51, 19, 59, 27, 49, 17, 57, 25],
    [15, 47, 7, 39, 13, 45, 5, 37],
    [63, 31, 55, 23, 61, 29, 53, 21],
];

/// The gray of the dots on a dark page.
const ON_DARK: egui::Color32 = egui::Color32::from_rgb(215, 215, 216);
/// The gray of the dots on a light page.
const ON_LIGHT: egui::Color32 = egui::Color32::from_rgb(38, 38, 40);

/// The colors of a fire from its cool edge to its core.
type Ramp = [[u8; 3]; 5];
/// Methane.
const BLUE: Ramp = [
    [22, 30, 104],
    [38, 70, 196],
    [74, 138, 250],
    [150, 200, 255],
    [238, 246, 255],
];
/// Boron.
const GREEN: Ramp = [
    [8, 62, 46],
    [18, 128, 80],
    [52, 204, 120],
    [150, 240, 176],
    [238, 255, 236],
];
/// Kerosene.
const RED: Ramp = [
    [96, 20, 16],
    [188, 44, 24],
    [246, 120, 44],
    [255, 196, 112],
    [255, 240, 214],
];

/// What the dots of a picture are colored with.
#[derive(Clone, Copy)]
enum Ink {
    /// One gray.
    Gray(egui::Color32),
    /// A fire's colors, by heat.
    Fire(&'static Ramp),
}

/// The picture kept between frames.
#[derive(Clone)]
struct Kept {
    /// Its size in pixels, what it shows and the theme it was drawn for.
    key: ([usize; 2], WelcomePicture, ColorScheme),
    /// The size last asked for, and since when.
    asked: ([usize; 2], f64),
    /// The texture.
    texture: egui::TextureHandle,
}

/// Where the picture is kept.
fn kept_id() -> egui::Id {
    egui::Id::new("welcome_picture")
}

/// Paints the picture `chosen` over `rect`, or the one the theme shows for it.
pub(super) fn paint(ui: &egui::Ui, rect: egui::Rect, chosen: WelcomePicture) {
    let scale = ui.ctx().pixels_per_point();
    // A cell is a few pixels.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cell = (CELL * scale).round().clamp(2.0, 64.0) as usize;
    // Rounded up to whole cells, and bounded by `MAX_CELLS`.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let cells =
        |length: f32| ((length * scale / cell as f32).ceil().max(1.0) as usize).min(MAX_CELLS);
    let (columns, rows) = (cells(rect.width()), cells(rect.height()));
    // The size on screen; the texture has fewer pixels a cell when the graphics
    // card does not take one so large.
    let shown = egui::vec2((columns * cell) as f32, (rows * cell) as f32) / scale;
    let most = ui.input(|input| input.max_texture_side) / columns.max(rows);
    let cell = cell.min(most);
    if cell == 0 {
        return;
    }
    let size = [columns * cell, rows * cell];
    let scheme = if theme::active_palette(ui.ctx()).dark {
        ColorScheme::Dark
    } else {
        ColorScheme::Light
    };
    let picture = chosen.shown_in(scheme);
    let key = (size, picture, scheme);
    let kept = ui.data(|data| data.get_temp::<Kept>(kept_id()));
    let now = ui.input(|input| input.time);
    let texture = if let Some(texture) = kept.and_then(|kept| still_good(ui, kept, key, now)) {
        texture
    } else {
        let lights = dots(picture, columns, rows);
        let drawn = image(&lights, columns, cell, ink(picture, scheme));
        let texture =
            ui.ctx()
                .load_texture("welcome_picture", drawn, egui::TextureOptions::NEAREST);
        let kept = Kept {
            key,
            asked: (size, now),
            texture: texture.clone(),
        };
        ui.data_mut(|data| data.insert_temp(kept_id(), kept));
        texture
    };
    let whole = egui::Rect::from_min_size(rect.min, shown);
    let uv = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
    ui.painter_at(rect)
        .image(texture.id(), whole, uv, egui::Color32::WHITE);
}

/// Returns the texture `kept` if it is what `key` asks for, or if only its
/// size is not and that is still changing.
fn still_good(
    ui: &egui::Ui,
    mut kept: Kept,
    key: ([usize; 2], WelcomePicture, ColorScheme),
    now: f64,
) -> Option<egui::TextureHandle> {
    if kept.key == key {
        return Some(kept.texture);
    }
    let (size, picture, scheme) = key;
    if (kept.key.1, kept.key.2) != (picture, scheme) {
        return None;
    }
    if kept.asked.0 != size {
        kept.asked = (size, now);
    }
    let left = SETTLE - (now - kept.asked.1);
    if left <= 0.0 {
        return None;
    }
    ui.ctx()
        .request_repaint_after(std::time::Duration::from_secs_f64(left));
    let texture = kept.texture.clone();
    ui.data_mut(|data| data.insert_temp(kept_id(), kept));
    Some(texture)
}

/// Lets go of the picture.
pub(super) fn forget(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<Kept>(kept_id()));
}

/// Returns what the dots of `picture` are colored with in `scheme`.
fn ink(picture: WelcomePicture, scheme: ColorScheme) -> Ink {
    match (picture, scheme) {
        (WelcomePicture::Burn, _) => Ink::Fire(&BLUE),
        (WelcomePicture::Liftoff, _) => Ink::Fire(&GREEN),
        (WelcomePicture::Ascent, _) => Ink::Fire(&RED),
        (_, ColorScheme::Dark) => Ink::Gray(ON_DARK),
        (_, ColorScheme::Light) => Ink::Gray(ON_LIGHT),
    }
}

/// Returns the color of a dot of `light`: a weak one lets the page through.
fn color(ink: Ink, light: Light) -> egui::Color32 {
    let (color, least) = match ink {
        Ink::Gray(gray) => (gray, 0.20),
        Ink::Fire(ramp) => (burning(ramp, light.heat), 0.42),
    };
    color.gamma_multiply((least + light.strength * 0.85).min(1.0))
}

/// Returns the color of `ramp` at `heat`, from 0 to 1.
fn burning(ramp: &Ramp, heat: f32) -> egui::Color32 {
    let at = heat.clamp(0.0, 1.0) * 4.0;
    // From 0 to 3.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let step = (at as u8).min(3);
    let share = at - f32::from(step);
    let (cool, hot) = (ramp[usize::from(step)], ramp[usize::from(step) + 1]);
    let channel = |index: usize| {
        let value = egui::lerp(f32::from(cool[index])..=f32::from(hot[index]), share);
        // Between two bytes.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let byte = value.round() as u8;
        byte
    };
    egui::Color32::from_rgb(channel(0), channel(1), channel(2))
}

/// Draws the `lights` of a grid `columns` wide as squares in cells of `cell`
/// pixels.
fn image(lights: &[Light], columns: usize, cell: usize, ink: Ink) -> egui::ColorImage {
    let rows = lights.len() / columns.max(1);
    let width = columns * cell;
    let mut pixels = vec![egui::Color32::TRANSPARENT; width * rows * cell];
    for (index, light) in lights.iter().enumerate() {
        let (column, row) = (index % columns, index / columns);
        let side = side(light.strength, column, row) * cell / 5;
        if side == 0 {
            continue;
        }
        let color = color(ink, *light);
        for y in 0..side {
            let start = (row * cell + y) * width + column * cell;
            pixels[start..start + side].fill(color);
        }
    }
    egui::ColorImage::new([width, rows * cell], pixels)
}

/// Returns the side, in fifths of a cell, of a dot of `strength`: the steps
/// between are shared out over the neighbours in Bayer order.
fn side(strength: f32, column: usize, row: usize) -> usize {
    let order = (f32::from(BAYER[row % 8][column % 8]) + 0.5) / 64.0;
    // From 0 to 4.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let step = (strength.clamp(0.0, 1.0) * 4.0 + order * 0.98) as usize;
    [0, 2, 3, 4, 4][step.min(4)]
}

/// Returns the light of each dot of a grid of `columns` by `rows`, row by row.
pub(super) fn dots(picture: WelcomePicture, columns: usize, rows: usize) -> Vec<Light> {
    // Where the picture is whole, from the left and from the top.
    let (whole, below) = match picture {
        WelcomePicture::Strands | WelcomePicture::Turn => (0.66, 0.15),
        WelcomePicture::Burn | WelcomePicture::Liftoff | WelcomePicture::Ascent => (0.62, 0.13),
    };
    let (wide, high) = (columns as f32, rows as f32);
    let numbers: Vec<usize> = (0..rows).collect();
    crate::parallel::map(&numbers, |row| {
        let row = *row as f32;
        let top = scenes::smooth(-0.01, below, row / high);
        let y = 0.5 - (row + 0.5) / high;
        (0..columns)
            .map(|column| {
                let column = column as f32;
                let fade = scenes::smooth(0.33, whole, column / wide) * top;
                if fade <= 0.0 {
                    return Light::default();
                }
                let x = (column + 0.5 - wide / 2.0) / high;
                let light = scenes::light(picture, x, y, wide / high / 2.0);
                Light {
                    strength: light.strength * fade,
                    ..light
                }
            })
            .collect::<Vec<_>>()
    })
    .concat()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_picture_leaves_the_left_third_empty_and_fills_the_right() {
        let (columns, rows) = (384, 216);
        for picture in WelcomePicture::ALL {
            let lights = dots(picture, columns, rows);
            assert_eq!(lights.len(), columns * rows);
            assert!(lights
                .iter()
                .all(|light| light.strength.is_finite() && light.heat.is_finite()));
            for row in lights.chunks(columns) {
                let left = &row[..columns * 33 / 100];
                assert!(
                    left.iter().all(|light| light.strength <= 0.0),
                    "{picture:?}"
                );
            }
            let bright = lights.iter().filter(|light| light.strength > 0.5).count();
            assert!(bright > 500, "{picture:?}: {bright}");
        }
    }

    #[test]
    fn a_fire_burns_in_its_fuels_color_and_the_others_are_gray() {
        let total = |picture: WelcomePicture| {
            let lights = dots(picture, 192, 108);
            let pixels = image(&lights, 192, 5, ink(picture, ColorScheme::Dark)).pixels;
            let sum = |channel: fn(&egui::Color32) -> u8| -> u64 {
                pixels.iter().map(|pixel| u64::from(channel(pixel))).sum()
            };
            [
                sum(egui::Color32::r),
                sum(egui::Color32::g),
                sum(egui::Color32::b),
            ]
        };
        let [red, green, blue] = total(WelcomePicture::Burn);
        assert!(blue > red * 3 / 2 && blue > green * 5 / 4, "Burn is blue");
        let [red, green, blue] = total(WelcomePicture::Liftoff);
        assert!(
            green > red * 3 / 2 && green > blue * 5 / 4,
            "Liftoff: green"
        );
        let [red, green, blue] = total(WelcomePicture::Ascent);
        assert!(red > green * 5 / 4 && red > blue * 3 / 2, "Ascent is red");
        for picture in [WelcomePicture::Strands, WelcomePicture::Turn] {
            let [red, green, blue] = total(picture);
            assert!(red == green && blue - red < red / 50, "{picture:?} is gray");
        }
    }

    #[test]
    fn no_strength_draws_no_dot_and_any_grid_size_works() {
        for (column, row) in [(0, 0), (3, 5), (7, 7)] {
            assert_eq!(side(0.0, column, row), 0);
            assert_eq!(side(1.0, column, row), 4);
        }
        for picture in WelcomePicture::ALL {
            for (columns, rows) in [(1, 1), (1, 300), (300, 1), (7, 3)] {
                let lights = dots(picture, columns, rows);
                let drawn = image(&lights, columns, 5, ink(picture, ColorScheme::Dark));
                assert_eq!(drawn.size, [columns * 5, rows * 5]);
            }
        }
    }

    #[test]
    fn a_window_being_resized_stretches_the_picture_and_draws_it_once_it_settles() {
        let context = egui::Context::default();
        // The size of the picture kept after a frame at `time`, `width` wide.
        let frame = |time: f64, width: f32| {
            let input = egui::RawInput {
                time: Some(time),
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(width, 200.0),
                )),
                ..Default::default()
            };
            let mut output = context.run_ui(input, |ui| {
                let rect = ui.ctx().content_rect();
                paint(ui, rect, WelcomePicture::Turn);
            });
            output.textures_delta.clear();
            let kept = context.data(|data| data.get_temp::<Kept>(kept_id()));
            kept.expect("a picture is kept").key.0[0]
        };
        assert_eq!(frame(0.0, 400.0), 400);
        assert_eq!(frame(1.0, 450.0), 400, "just resized");
        assert_eq!(frame(1.1, 500.0), 400, "still changing");
        assert_eq!(frame(1.2, 500.0), 400, "not settled yet");
        assert_eq!(frame(1.3, 500.0), 500, "settled");
    }

    /// How long one picture takes; run with `--release -- --ignored`.
    #[test]
    #[ignore = "a measurement, not a check"]
    fn how_long_a_picture_takes() {
        for picture in WelcomePicture::ALL {
            for (columns, rows) in [(384, 216), (768, 432)] {
                let start = std::time::Instant::now();
                let lights = dots(picture, columns, rows);
                let drawn = image(&lights, columns, 5, ink(picture, ColorScheme::Dark));
                println!("{picture:?} {:?}: {:?}", drawn.size, start.elapsed());
            }
        }
    }
}
