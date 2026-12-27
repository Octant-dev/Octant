//! # 3D View: What It Keeps
//!
//! What a 3D view keeps from one frame to the next: its picture and how it was
//! taken, the camera on its way, and the path as last drawn. It is held by the
//! context until the view is closed.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/kept.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`of`] | fn | what a view keeps |
//! | [`Kept`] | struct | that: [`Kept::take`] a picture, [`Kept::paint`] it, [`Kept::stood`] |
//! | [`tend`] | fn | lets go of what closed views kept |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Rig`], [`Stood`]; [`Watches`], [`Drawn`], [`Tracks`]; [`Shot`]; `egui` memory and textures |
//! | Used by | [`super`]; [`crate::app`] (for closed views) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::camera::{Rig, Stood};
use super::path::{Drawn, Watches};
use crate::scene_host::Shot;
use crate::state::ViewId;
use crate::ui::views::tracks::Tracks;
use eframe::egui;
use octant_origin::Timestamp;
use octant_scene::Sight;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

/// What a view keeps from one frame to the next.
#[derive(Default)]
pub(super) struct Kept {
    /// The picture, how it was taken, and its moment in the seconds of the views.
    pub(super) shown: Option<(egui::TextureHandle, Sight, f64)>,
    /// What the camera is on its way from.
    pub(super) rig: Rig,
    /// When engines burned.
    pub(super) watches: Watches,
    /// The ways of what the scene places in metres; those of latitudes and
    /// longitudes are shared with the maps.
    pub(super) tracks: Tracks,
    /// The path flown, as last drawn.
    pub(super) drawn: Drawn,
    /// The moment under the pointer that it shared.
    pub(super) shared: Option<Timestamp>,
    /// What the Selection panel says of the ground.
    pub(super) ground: Option<String>,
    /// The view's area.
    #[cfg(test)]
    pub(super) area: Option<egui::Rect>,
}

/// What the open views keep.
type AllKept = BTreeMap<ViewId, Arc<Mutex<Kept>>>;

/// Where the context keeps it.
fn kept_id() -> egui::Id {
    egui::Id::new("scene_kept")
}

/// Returns what the view `view` keeps.
pub(super) fn of(context: &egui::Context, view: ViewId) -> Arc<Mutex<Kept>> {
    context.data_mut(|data| {
        let all = data.get_temp_mut_or_default::<AllKept>(kept_id());
        Arc::clone(all.entry(view).or_default())
    })
}

/// Lets go of what the views keep for which `open` is false.
pub(crate) fn tend(context: &egui::Context, open: impl Fn(ViewId) -> bool) {
    context.data_mut(|data| {
        let all = data.get_temp_mut_or_default::<AllKept>(kept_id());
        all.retain(|view, _| open(*view));
    });
}

/// Returns where on the screen of the view `view` a place is, as last drawn.
#[cfg(test)]
pub(crate) fn point_of(
    context: &egui::Context,
    view: ViewId,
    [latitude, longitude, altitude]: [f64; 3],
) -> Option<egui::Pos2> {
    let kept = of(context, view);
    let kept = kept.lock().unwrap();
    let (_, sight, _) = kept.shown.as_ref()?;
    let [x, y] = sight.point(latitude, longitude, altitude)?;
    Some(kept.area?.lerp_inside(egui::vec2(x, y)))
}

impl Kept {
    /// Takes the picture that was drawn last.
    pub(super) fn take(&mut self, context: &egui::Context, shot: Shot) {
        let options = egui::TextureOptions::LINEAR;
        if let Some((texture, sight, seconds)) = &mut self.shown {
            texture.set(shot.image, options);
            (*sight, *seconds) = (shot.sight, shot.seconds);
        } else {
            let texture = context.load_texture("3D view", shot.image, options);
            self.shown = Some((texture, shot.sight, shot.seconds));
        }
    }

    /// Paints the picture in `area`; returns false when there is none yet.
    pub(super) fn paint(&self, ui: &egui::Ui, area: egui::Rect) -> bool {
        let Some((texture, ..)) = &self.shown else {
            return false;
        };
        let whole = egui::Rect::from_min_max(egui::Pos2::ZERO, egui::pos2(1.0, 1.0));
        ui.painter_at(area)
            .image(texture.id(), area, whole, egui::Color32::WHITE);
        true
    }

    /// How the camera stands: `near` is how far from the vehicle the scene asks
    /// it to.
    pub(super) fn stood(&self, near: f32) -> Stood {
        let sight = self.shown.as_ref().map(|(_, sight, _)| sight);
        Stood {
            near,
            far: sight.map_or(near, Sight::distance),
            heading: self.rig.heading(),
        }
    }
}
