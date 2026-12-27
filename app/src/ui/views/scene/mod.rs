//! # 3D View Panel
//!
//! Draws a 3D view: hands the scene the values at the moment shown, and puts
//! its picture in the panel.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/mod.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the view in its panel |
//! | [`PICTURE_LABEL`] | const | the name of the picture |
//!
//! | Part | What it does |
//! |---|---|
//! | [`frame`] | one frame: the path, the picture asked for, what is written over it |
//! | [`kept`] | what a view keeps from one frame to the next |
//! | [`devices`] | where the values are from |
//! | [`camera`], [`controls`] | the camera, and what moves it |
//! | [`path`], [`marks`], [`versus`] | the path flown, what is written over it, two flights compared |
//! | [`jump`] | darkens the picture around a jump of the data |
//! | [`selection`] | the Selection panel's part |
//!
//! ## Design
//!
//! **The moment shown** and a value then are as [`super::moment`] says.
//!
//! **Values** come from the source that was read with the device the scene
//! file names, live or recorded (see [`devices`]).
//!
//! **Two flights.** One can be compared with another ([`crate::state::flights`]):
//! the model and its wall are of the first, the second is a line and a mark of
//! its own color, and a card says how far they are apart ([`versus`]).
//!
//! **The path flown** is worked out in [`path`] and drawn by the scene; what is
//! written over it is in [`marks`]. The pointer on it shares the time the
//! vehicle was there with the other views, and a click there takes a replay to
//! it, or goes to the alert there, as on the map.
//!
//! **The picture** arrives a little after it was asked for, and with it how it
//! was taken. What is written over it is placed by that, and so is what the path
//! needs to be exact for: it follows the camera one picture behind.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::scene_host`]; [`AppState`], [`SceneView`], [`Intent`]; [`super::tracks`]; [`super::plot`] (the time under the pointer); `octant_scene` |
//! | Used by | [`super::show`], [`super::selection`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod camera;
pub(crate) mod controls;
pub(crate) mod devices;
pub(crate) mod frame;
pub(crate) mod jump;
pub(crate) mod kept;
pub(crate) mod marks;
pub(crate) mod path;
pub(crate) mod selection;
pub(crate) mod versus;

use super::moment::moment;
use crate::requests::Requests;
use crate::scene_host;
use crate::state::positions::positions;
use crate::state::views::SceneView;
use crate::state::{AppState, Intent, ViewId};
use crate::terrain;
use crate::theme;
use crate::ui::widgets::note;
use devices::{named, Devices};
use eframe::egui;
use frame::Frame;
use std::sync::PoisonError;

/// The name of the picture itself, which is turned and zoomed.
pub(crate) const PICTURE_LABEL: &str = "3D picture";
/// What the view says until its first picture is drawn.
const READING: &str = "Reading the scene\u{2026}";

/// Says whether the ground at the place `eye` is the real one, and if not, which
/// file would make it so.
fn ground_text(ground: &terrain::Ground, [latitude, longitude, _]: [f64; 3]) -> String {
    if let Some(height) = ground.height(latitude, longitude) {
        return format!("Real ground, {height:.0} m above sea level");
    }
    let file = terrain::file_for(latitude, longitude).unwrap_or_default();
    format!("Smooth ground: {file} is not in Documents/Octant/Terrain")
}

/// Draws the view in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    scene: &SceneView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.painter_at(area)
        .rect_filled(area, 0.0, palette.panel_background_alt);
    let host = scene_host::host(ui.ctx(), view, &scene.file);
    let contents = match host.contents() {
        None => return note::middle(ui, area, READING, palette.text_muted),
        Some(Err(reason)) => {
            let file = scene.file.file_name().unwrap_or_default();
            let text = format!("{} cannot be shown: {reason}", file.to_string_lossy());
            return note::middle(ui, area, &text, palette.text_muted);
        }
        Some(Ok(contents)) => contents,
    };
    let kept = kept::of(ui.ctx(), view);
    let mut kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(shot) = host.picture() {
        kept.take(ui.ctx(), shot);
    }
    #[cfg(test)]
    {
        kept.area = Some(area);
    }
    let all = state.flights();
    let flights = state.compared().find(&all);
    let [first, second] = flights;
    let devices = Devices::new(state, first, second);
    let beside = second.map(|flight| Devices::new(state, Some(flight), first));
    // Were the second one live, the view goes on with it.
    let sources = [Some(&devices), beside.as_ref()].into_iter().flatten();
    let sources = sources.flat_map(|devices| {
        let names = named(&contents.wanted).into_iter();
        names.filter_map(|name| devices.source(name, None))
    });
    let moment = moment(ui, view, state, sources, kept.shared.take());
    let at = moment.map(|moment| moment.at);
    let start = state.time().map(|time| time.extent().start().as_nanos());
    // That of the picture last drawn, as all that is placed by it.
    let eye = kept.shown.as_ref().map(|(_, sight, _)| sight.eye());
    // A yard that is nowhere on the Earth has no hills of its own.
    let nowhere = |craft: &octant_scene::Craft| craft.metres.is_some_and(|from| !from.known);
    let eye = eye.filter(|_| !contents.crafts.iter().any(nowhere));
    let ground = eye.map(|eye| terrain::around(ui.ctx(), view, eye));
    let ground = ground.unwrap_or_default();
    let travels = !contents.crafts.is_empty();
    kept.ground = eye.filter(|_| travels).map(|eye| ground_text(&ground, eye));
    let frame = Frame {
        area,
        ground: &ground,
        scene,
        contents: &contents,
        state,
        flights,
        devices: &devices,
        at,
        until: moment.and_then(|moment| moment.until),
        start: start.unwrap_or(0),
    };
    let mut found = Vec::new();
    if scene.path && !contents.crafts.is_empty() {
        found = positions(state.sources());
        for devices in [Some(&devices), beside.as_ref()].into_iter().flatten() {
            let find = |index: usize| devices.find(contents.wanted.get(index)?, at);
            found.extend(path::in_metres(&contents, find));
        }
    }
    let (crafts, flight) = frame.path(ui, &found, beside.as_ref(), &mut kept);
    let stood = frame.ask(ui, &host, &mut kept, flight.as_ref());

    let pointer = ui.interact(
        area,
        ui.id().with(("scene", view)),
        egui::Sense::click_and_drag(),
    );
    pointer.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, PICTURE_LABEL));
    if pointer.clicked() || pointer.drag_started() {
        requests.intents.push(Intent::SetActiveView(view));
    }
    if !kept.paint(ui, area) {
        note::middle(ui, area, READING, palette.text_muted);
    }
    if let Some(flight) = &flight {
        let over = pointer.hover_pos().filter(|_| !pointer.dragged());
        let under = frame.marks(ui, (&crafts, flight), &kept, over);
        kept.shared = under.map(|under| under.moment);
        if let Some(under) = under {
            frame.tell(ui, &crafts, under, pointer.clicked(), requests);
        }
    }
    if let Some(at) = at {
        jump::show(ui, area, &devices, &contents, at);
    }
    let from = (&scene.camera, &stood);
    let camera = controls::camera(ui, area, &pointer, from, flight.is_some(), &mut kept.rig);
    if camera != scene.camera {
        requests
            .intents
            .push(Intent::SetSceneCamera { view, camera });
        ui.ctx().request_repaint();
    }
    frame.missing(ui);
}
