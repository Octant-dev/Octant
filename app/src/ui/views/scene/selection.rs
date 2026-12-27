//! # 3D View: Selection
//!
//! What the Selection panel has of a 3D view: which flights it compares, what
//! its camera follows, whether the path flown is shown, which devices have
//! data, and which values never came.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/selection.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the section |
//! | [`FOLLOW_LABEL`], [`AUTOMATIC_LABEL`], [`RESET_LABEL`], [`RELOAD_LABEL`], [`PATH_LABEL`] | const | the names of the controls |
//! | [`FLIGHT_LABEL`], [`COMPARED_LABEL`], [`ANY_FLIGHT_LABEL`], [`NO_FLIGHT_LABEL`], [`PLOT_FLIGHTS_LABEL`] | const | the names of the choice of flights, and of the button that plots them |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`scene_host`] (what the scene file says); [`Devices`]; [`Intent`]; [`crate::ui::widgets`] |
//! | Used by | [`crate::ui::views`] (the kind's dispatch) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::devices::{named, silent, Devices};
use super::kept;
use crate::requests::Requests;
use crate::scene_host::{self, Contents};
use crate::state::flights::{Flight, Side};
use crate::state::views::{SceneCamera, SceneView};
use crate::state::{AppState, Intent, Source, ViewId};
use crate::theme;
use crate::ui::views::moment::between;
use crate::ui::widgets::{button, chrome, field};
use eframe::egui;
use octant_origin::ChannelId;
use octant_scene::Wanted;
use std::collections::BTreeSet;
use std::sync::{Arc, PoisonError};

/// The accessible name of the choice of what the camera follows.
pub(crate) const FOLLOW_LABEL: &str = "Camera follows";
/// The choice that goes from one to the next as the data says.
pub(crate) const AUTOMATIC_LABEL: &str = "Automatic";
/// Text of the button that puts the camera back.
pub(crate) const RESET_LABEL: &str = "Reset camera";
/// Text of the button that reads the scene file again.
pub(crate) const RELOAD_LABEL: &str = "Read the file again";
/// The choice of whether the path flown is shown.
pub(crate) const PATH_LABEL: &str = "Path";
/// The name of the choice of the flight shown.
pub(crate) const FLIGHT_LABEL: &str = "Run A";
/// The name of the choice of the flight it is compared with.
pub(crate) const COMPARED_LABEL: &str = "Run B";
/// The choice of whatever flight has data.
pub(crate) const ANY_FLIGHT_LABEL: &str = "Any";
/// The choice of no flight to compare with.
pub(crate) const NO_FLIGHT_LABEL: &str = "None";
/// The button that plots the two flights compared against each other.
pub(crate) const PLOT_FLIGHTS_LABEL: &str = "Plot both runs";
/// Why it is off.
const NOTHING_IN_BOTH: &str = "No value the scene file compares is in both runs";
/// Seconds of data after which a value that never came is pointed out.
const SETTLED: f64 = 3.0;

/// Draws the Selection panel's section: what the camera follows, its reset,
/// and the devices the scene wants with whether each has data.
pub(crate) fn show(
    ui: &mut egui::Ui,
    view: ViewId,
    scene: &SceneView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let host = scene_host::host(ui.ctx(), view, &scene.file);
    let contents: Option<Arc<Contents>> = host.contents().and_then(Result::ok);
    let all = state.flights();
    let flights = state.compared().find(&all);
    let devices = Devices::new(state, flights[0], flights[1]);
    if let Some(contents) = &contents {
        ui.label(theme::small(&contents.name, palette.text_muted));
        ui.add_space(6.0);
        if all.len() > 1 {
            choose_flights(ui, view, (&all, flights), requests);
            plot_flights(ui, view, (state, flights), contents, requests);
        }
        choose_followed(ui, view, scene, contents, requests);
        if !contents.crafts.is_empty() {
            ui.add_space(6.0);
            let mut shown = scene.path;
            if button::checkbox(ui, &mut shown, PATH_LABEL).changed() {
                requests.intents.push(Intent::SetScenePath { view, shown });
            }
        }
        let kept = kept::of(ui.ctx(), view);
        let kept = kept.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(text) = &kept.ground {
            ui.add(egui::Label::new(theme::small(text, palette.text_muted)).wrap());
        }
        ui.add_space(6.0);
        device_lines(ui, contents, &devices);
    }
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        if ui.button(RESET_LABEL).clicked() {
            requests.intents.push(Intent::SetSceneCamera {
                view,
                camera: SceneCamera::default(),
            });
        }
        if ui.button(RELOAD_LABEL).clicked() {
            scene_host::forget(ui.ctx(), view);
        }
    });
}

/// Draws the choice of the flight shown and of the one it is compared with, of
/// `all`. It is the same in every view.
fn choose_flights(
    ui: &mut egui::Ui,
    view: ViewId,
    (all, chosen): (&[Flight<'_>], [Option<&Flight<'_>>; 2]),
    requests: &mut Requests,
) {
    let [a, b] = chosen;
    for (side, label, now) in [(Side::A, FLIGHT_LABEL, a), (Side::B, COMPARED_LABEL, b)] {
        // Without a choice the view takes what has data.
        let none = match side {
            Side::A => ANY_FLIGHT_LABEL,
            Side::B => NO_FLIGHT_LABEL,
        };
        chrome::setting(ui, label, |ui| {
            let name = now.map_or(none, |flight| flight.name.as_str());
            let now = now.map(Flight::key);
            let all = std::iter::once(None).chain(all.iter().map(Some));
            let all = all.map(|one| {
                let text = one.map_or(none, |flight| flight.name.as_str());
                let key = one.map(Flight::key);
                (key, text, key == now)
            });
            let picked = field::list(ui, (("scene_flight", view, side), label), name, all);
            if let Some(key) = picked.filter(|key| *key != now) {
                let source = key.map(str::to_owned);
                requests.intents.push(Intent::SetFlight { side, source });
            }
        });
    }
    ui.add_space(6.0);
}

/// Draws the button that plots the two flights compared against each other, by
/// the values `contents` names for it, in a new plot under the `view`.
fn plot_flights(
    ui: &mut egui::Ui,
    view: ViewId,
    (state, [a, b]): (&AppState, [Option<&Flight<'_>>; 2]),
    contents: &Contents,
    requests: &mut Requests,
) {
    let (Some(a), Some(b)) = (a, b) else {
        return;
    };
    let [of_a, of_b] =
        [(a, b), (b, a)].map(|(own, other)| Devices::new(state, Some(own), Some(other)));
    let pair = |want| {
        let (_, a) = of_a.find(want, None)?;
        let (_, b) = of_b.find(want, None)?;
        Some([a.id().clone(), b.id().clone()])
    };
    let mut pairs: Vec<[ChannelId; 2]> = contents.compare.iter().filter_map(pair).collect();
    let mut known = BTreeSet::new();
    pairs.retain(|pair| known.insert(pair.clone()));
    let button = ui.add_enabled(!pairs.is_empty(), egui::Button::new(PLOT_FLIGHTS_LABEL));
    if button.on_disabled_hover_text(NOTHING_IN_BOTH).clicked() {
        requests
            .intents
            .push(Intent::PlotFlights { under: view, pairs });
    }
    ui.add_space(6.0);
}

/// Draws the choice of what the camera follows: what the data says, or one of the
/// vehicles `contents` names.
fn choose_followed(
    ui: &mut egui::Ui,
    view: ViewId,
    scene: &SceneView,
    contents: &Contents,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    ui.label(theme::small(FOLLOW_LABEL, palette.text_muted));
    let shown = scene.camera.follow.as_deref().unwrap_or(AUTOMATIC_LABEL);
    let names = contents.follows.iter().map(|follow| Some(&follow.name));
    let names = std::iter::once(None).chain(names).map(|name| {
        let text = name.map_or(AUTOMATIC_LABEL, String::as_str);
        (name, text, scene.camera.follow.as_ref() == name)
    });
    // The one followed already brings the camera back to its distance.
    let picked = field::list(ui, (("scene_follow", view), FOLLOW_LABEL), shown, names);
    if let Some(name) = picked {
        requests.intents.push(Intent::SetSceneCamera {
            view,
            camera: SceneCamera {
                follow: name.cloned(),
                distance: None,
                whole: None,
                ..scene.camera.clone()
            },
        });
    }
}

/// Says of each device the scene wants whether it has data, and which of its
/// values never came.
fn device_lines(ui: &mut egui::Ui, contents: &Contents, devices: &Devices<'_>) {
    let palette = theme::active_palette(ui.ctx());
    for name in named(&contents.wanted) {
        let source = devices.source(name, None);
        let (text, color) = match source {
            Some(source) if source.span().is_some() => ("has data", palette.text_primary),
            Some(_) => ("no data yet", palette.text_muted),
            None => ("not open", palette.text_muted),
        };
        ui.label(theme::small(format!("{name}: {text}"), color));
        let settled = |source: &&Source| {
            source
                .span()
                .is_some_and(|span| between(*span.start(), *span.end()) > SETTLED)
        };
        let found = |want: &Wanted| devices.find(want, None).is_some();
        let silent = source
            .filter(settled)
            .and_then(|_| silent(&contents.wanted, name, found));
        if let Some(text) = silent {
            ui.label(theme::small(text, palette.warning));
        }
    }
}
