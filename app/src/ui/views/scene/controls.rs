//! # 3D View: Controls
//!
//! Turns and moves the camera of a 3D view by the pointer over the picture and
//! by the buttons at its right.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/controls.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`camera`] | fn | draws the buttons, and returns the camera as they and the pointer leave it |
//! | [`NEARER_LABEL`], [`FARTHER_LABEL`], [`VEHICLE_LABEL`], [`WHOLE_LABEL`] | const | the names of the buttons |
//! | [`BUTTONS`] | const | what they take at the right of the view |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`super::camera`] (what each does); [`button::column`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::camera::{pressed, steer, Hand, Rig, Stood};
use crate::state::views::SceneCamera;
use crate::ui::widgets::{button, Icon};
use eframe::egui;

/// Puts the camera half as far away.
pub(crate) const NEARER_LABEL: &str = "Nearer";
/// Puts the camera twice as far away.
pub(crate) const FARTHER_LABEL: &str = "Farther";
/// Puts the camera back beside the vehicle.
pub(crate) const VEHICLE_LABEL: &str = "Back to the vehicle";
/// Has the whole flight in sight.
pub(crate) const WHOLE_LABEL: &str = "Whole path";
/// What the buttons take at the right of the view, points.
pub(super) const BUTTONS: f32 = 42.0;

/// Draws the buttons at the right of `area`, that for the whole flight only
/// when something has `flown`, and returns `camera` as they and the `pointer`
/// over the picture leave it. The `rig` takes it there.
pub(super) fn camera(
    ui: &mut egui::Ui,
    area: egui::Rect,
    pointer: &egui::Response,
    (camera, stood): (&SceneCamera, &Stood),
    flown: bool,
    rig: &mut Rig,
) -> SceneCamera {
    let Some(icon) = buttons(ui, area, flown) else {
        return steer(camera, &hand(ui, pointer), stood);
    };
    let times = match icon {
        Icon::Add => 2.0,
        Icon::Subtract => 0.5,
        _ => 1.0,
    };
    rig.zooms(times, ui.input(|input| input.time));
    pressed(camera, icon, stood)
}

/// Draws the buttons, that for the whole flight only when something has
/// `flown`; returns the one that is pressed.
fn buttons(ui: &mut egui::Ui, area: egui::Rect, flown: bool) -> Option<Icon> {
    let all = [
        (Icon::Add, NEARER_LABEL),
        (Icon::Subtract, FARTHER_LABEL),
        (Icon::Target, VEHICLE_LABEL),
        (Icon::Fit, WHOLE_LABEL),
    ];
    let shown = if flown { &all[..] } else { &all[..3] };
    button::column(ui, area, shown)
}

/// What the pointer did over the picture.
fn hand(ui: &egui::Ui, pointer: &egui::Response) -> Hand {
    let mut hand = Hand {
        times: 1.0,
        reset: pointer.double_clicked(),
        ..Hand::default()
    };
    if pointer.dragged() {
        hand.drag = Some(pointer.drag_delta().into());
    }
    if pointer.hovered() {
        let (wheel, pinch) = ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
        hand.times = (-wheel * 0.003).exp() / pinch.max(0.1);
    }
    hand
}
