//! # XY View: Density
//!
//! The pictures of the densities: how many pairs each pixel of the area has, as
//! the strength of its channel's color. They are made again only for new counts
//! or another color.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/xy/density.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Pictures`] | struct | the pictures of the last answer: [`Pictures::renew`] and [`Pictures::of`] |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::pairs::Density`]; `egui` textures |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pairs::{Computed, Density};
use eframe::egui;

/// The counts whose colors are worked out once a picture: most cells hold few.
const KNOWN: u32 = 4_095;

/// The pictures of the densities of an answer, one for each Y.
#[derive(Clone, Default)]
pub(super) struct Pictures {
    /// The pictures; none of a Y that is drawn as points.
    textures: Vec<Option<egui::TextureHandle>>,
    /// Which answer they are of.
    generation: u64,
    /// The colors they are in.
    colors: Vec<egui::Color32>,
}

impl Pictures {
    /// Makes the pictures of `computed`, the answer `generation`, in
    /// `colors`, one for each Y, unless they are of it already.
    pub(super) fn renew(
        &mut self,
        ctx: &egui::Context,
        (computed, generation): (&Computed, u64),
        colors: &[egui::Color32],
    ) {
        if self.generation == generation && self.colors == colors {
            return;
        }
        let columns = computed.columns.iter().zip(colors).enumerate();
        self.textures = columns
            .map(|(index, (column, color))| {
                if column.points.is_some() {
                    return None;
                }
                let picture = picture(&column.density, *color);
                let name = format!("xy-density-{index}");
                Some(ctx.load_texture(name, picture, egui::TextureOptions::NEAREST))
            })
            .collect();
        self.generation = generation;
        self.colors = colors.to_vec();
    }

    /// Returns the picture of the Y at `index`.
    pub(super) fn of(&self, index: usize) -> Option<&egui::TextureHandle> {
        self.textures.get(index)?.as_ref()
    }

    /// Returns the colors of the pictures there are.
    #[cfg(test)]
    pub(super) fn colors(&self) -> Vec<egui::Color32> {
        let pictures = self.textures.iter().zip(&self.colors);
        pictures
            .filter_map(|(texture, color)| texture.as_ref().map(|_| *color))
            .collect()
    }
}

/// Returns `density` in `color`: the more pairs in a cell the stronger, by
/// their logarithm, so that a single pair shows beside a thousand.
fn picture(density: &Density, color: egui::Color32) -> egui::ColorImage {
    let most = f64::from(density.most.max(1) + 1).ln();
    let pixel = |count: u32| {
        if count == 0 {
            return egui::Color32::TRANSPARENT;
        }
        let share = f64::from(count + 1).ln() / most;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let alpha = (60.0 + 195.0 * share) as u8;
        egui::Color32::from_rgba_unmultiplied(color.r(), color.g(), color.b(), alpha)
    };
    let known: Vec<egui::Color32> = (0..=density.most.min(KNOWN)).map(pixel).collect();
    let quick = |count: &u32| {
        let found = known.get(*count as usize).copied();
        found.unwrap_or_else(|| pixel(*count))
    };
    egui::ColorImage {
        size: [density.width, density.height],
        source_size: egui::vec2(density.width as f32, density.height as f32),
        pixels: density.counts.iter().map(quick).collect(),
    }
}
