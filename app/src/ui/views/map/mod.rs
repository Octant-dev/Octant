//! # Map Panel
//!
//! Draws a map: the Earth from above, the way every vehicle in the data went,
//! and where each is at the moment shown.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/mod.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | draws the view in its panel |
//! | [`selection`] | fn | the Selection panel's section: the look, what the map follows, and which positions are on it |
//! | [`frame`] | module | between places of the Earth and points of the panel |
//! | [`eye`] | module | which place is shown, and how the map gets there |
//! | [`ground`] | module | the picture of the Earth |
//! | [`trail`] | module | a way on the screen |
//! | [`alerts`] | module | where something of a vehicle was outside its limits |
//! | [`marks`] | module | the grid, the scale, the vehicles and their names |
//! | [`ZOOM_IN_LABEL`], [`ZOOM_OUT_LABEL`], [`ALL_TRACKS_LABEL`], [`WHOLE_EARTH_LABEL`], [`FOLLOW_LABEL`], [`NOTHING_LABEL`], [`DRAWN_LABEL`], [`SATELLITE_LABEL`] | const | the controls' texts |
//!
//! ## Design
//!
//! ```mermaid
//! flowchart LR
//!     data["channels"] -->|"what is new"| tracks
//!     camera["camera in the state"] --> eye --> frame
//!     pointer --> camera
//!     frame --> ground -->|"asks"| host["map host's thread"]
//!     host -->|"picture"| ground
//!     tracks -->|"what is in sight,<br/>as exact as the screen"| trail
//!     frame --> trail & marks
//!     found["alerts"] --> trail
//! ```
//!
//! **The moment shown** is as [`super::moment`] says. The pointer on a track
//! shares the time the vehicle was there with the other views, and a click
//! there takes a replay to it. Where an alert is marked it says which, and a
//! click goes to the alert. This map does not take that time for its own:
//! one that follows the vehicle would move away under the pointer.
//!
//! **The tracks** are the same for every view, so they are read once and kept
//! in the interface's memory. Reading takes at most [`BUDGET`] of a frame.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::map_host`]; [`crate::state::positions`]; [`AppState`], [`MapView`], [`Intent`]; [`super::moment`]; [`super::track`] and [`super::tracks`] (the ways of all positions, read from the data as it comes); [`super::plot`] (the time under the pointer, numbers as text) |
//! | Used by | [`super::show`], [`super::selection`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

pub(crate) mod alerts;
pub(crate) mod eye;
pub(crate) mod frame;
pub(crate) mod ground;
pub(crate) mod marks;
pub(crate) mod trail;

use super::alerts::Details;
use super::moment::{between, moment};
use super::plot;
use super::track::{Bounds, Fix};
use super::tracks::{self, altitude_text, color_of, place_at, Tracks, BUDGET};
use crate::requests::Requests;
use crate::state::alerts::{Alert, AlertId};
use crate::state::align::{to_own, to_view};
use crate::state::positions::{positions, Position};
use crate::state::views::{MapCamera, MapLook, MapPlace, MapView};
use crate::state::{AppState, Intent, ViewId};
use crate::theme::palette::DARK;
use crate::ui::widgets::{button, chrome, field, note, Icon};
use crate::{map_host, theme};
use eframe::egui;
use eye::{Eye, Sight};
use frame::Frame;
use marks::{Pen, Vehicle};
use octant_origin::Timestamp;
use std::sync::PoisonError;
use std::time::Duration;
use trail::{Ink, Trail};

/// Shows half as much from as near again.
pub(crate) const ZOOM_IN_LABEL: &str = "Zoom in";
/// Shows twice as much.
pub(crate) const ZOOM_OUT_LABEL: &str = "Zoom out";
/// Shows all of the tracks, and goes on to as they grow.
pub(crate) const ALL_TRACKS_LABEL: &str = "All tracks";
/// Shows the whole Earth.
pub(crate) const WHOLE_EARTH_LABEL: &str = "Whole Earth";
/// The accessible name of the choice of what the map follows.
pub(crate) const FOLLOW_LABEL: &str = "Map follows";
/// The name of the map itself, which is dragged and zoomed.
pub(crate) const PICTURE_LABEL: &str = "Map of the Earth";
/// The choice that follows nothing.
pub(crate) const NOTHING_LABEL: &str = "Nothing";
/// The choice of land, sea and coast in the theme's colors.
pub(crate) const DRAWN_LABEL: &str = "Map";
/// The choice of the Earth as photographed.
pub(crate) const SATELLITE_LABEL: &str = "Satellite";
/// What a map says when no channel is a latitude with its longitude.
pub(crate) const NO_POSITION_TEXT: &str =
    "No position yet: a map shows channels named latitude and longitude";

/// How near the pointer has to be to a track, points.
const REACH: f32 = 10.0;
/// Over how long a vehicle's direction is taken.
const DIRECTION: Duration = Duration::from_secs(2);
/// How far it has to have gone in that time, degrees: about 4 m.
const MOVED: f64 = 3.6e-5;

/// What a map remembers from one frame to the next.
#[derive(Clone, Debug, Default)]
struct Memory {
    /// What it shows.
    eye: Option<Eye>,
    /// Its area.
    rect: Option<egui::Rect>,
    /// The place that is held while the map is dragged.
    held: Option<[f64; 2]>,
    /// The moment under the pointer that it shared.
    shared: Option<Timestamp>,
}

impl Memory {
    /// Where the memory of the map `view` is.
    fn id(view: ViewId) -> egui::Id {
        egui::Id::new(("map_memory", view))
    }

    /// Returns the memory of the map `view`.
    fn of(context: &egui::Context, view: ViewId) -> Self {
        context
            .data(|data| data.get_temp(Self::id(view)))
            .unwrap_or_default()
    }

    /// Keeps it for the next frame.
    fn keep(self, context: &egui::Context, view: ViewId) {
        context.data_mut(|data| data.insert_temp(Self::id(view), self));
    }

    /// Glides to what the camera asks for next, from the time `now` on.
    fn set_out(&mut self, now: f64) {
        if let Some(eye) = &mut self.eye {
            eye.set_out(now);
        }
    }
}

/// A position on a map: its way, and what it is drawn with.
struct Shown<'a> {
    /// The position.
    position: &'a Position<'a>,
    /// Its color.
    color: egui::Color32,
    /// Its place at the moment shown.
    place: Option<Fix>,
    /// When a channel of its was outside its limits.
    alerts: Vec<Alert<'a>>,
}

/// Returns the bounds of the tracks of all that is `shown`, each taken from the
/// time around that is nearest to the first.
fn extent(tracks: &Tracks, shown: &[Shown<'_>]) -> Option<Bounds> {
    let bounds = shown
        .iter()
        .filter_map(|one| tracks.get(one.position.id())?.bounds());
    let middle = |bounds: &Bounds| f64::midpoint(bounds.low[1], bounds.high[1]);
    bounds.reduce(|all, next| {
        let turns = ((middle(&all) - middle(&next)) / 360.0).round();
        all.with(next.moved(turns * 360.0))
    })
}

/// Returns what the map `view` shows, as last drawn.
#[cfg(test)]
pub(crate) fn frame_of(context: &egui::Context, view: ViewId) -> Option<Frame> {
    let memory = Memory::of(context, view);
    Some(Frame::new(memory.rect?, memory.eye?.place()))
}

/// Draws the view in `area`.
pub(crate) fn show(
    ui: &mut egui::Ui,
    area: egui::Rect,
    view: ViewId,
    map: &MapView,
    state: &AppState,
    requests: &mut Requests,
) {
    let context = ui.ctx().clone();
    let palette = theme::active_palette(&context);
    let pointer = ui.interact(
        area,
        ui.id().with(("map", view)),
        egui::Sense::click_and_drag(),
    );
    pointer.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Other, true, PICTURE_LABEL));
    let mut memory = Memory::of(&context, view);
    let (found, sides) = (positions(state.sources()), state.sides());
    let tracks = tracks::shared(&context);
    let mut tracks = tracks.lock().unwrap_or_else(PoisonError::into_inner);
    let more = tracks.advance(&found, BUDGET);

    let on_it = || found.iter().filter(|one| !map.hidden.contains(one.id()));
    let sources = on_it().map(|one| one.source);
    let moment = moment(ui, view, state, sources, memory.shared.take());
    let at = moment.map(|moment| moment.at);
    let until = moment.and_then(|moment| moment.until);
    let own = |one: &Position<'_>, at| to_own(at, one.source.offset_ns);
    let shown: Vec<Shown<'_>> = on_it()
        .map(|position| Shown {
            position,
            color: color_of(position, (state, &sides), palette),
            place: at.and_then(|at| place_at(position, own(position, at))),
            alerts: position.alerts(&found, state.alerts()),
        })
        .collect();

    let now = ui.input(|input| input.time);
    let camera = steer(ui, &pointer, &mut memory, &map.camera);
    let followed = |one: &&Shown<'_>| Some(one.position.id()) == camera.follow.as_ref();
    let vehicle = shown.iter().find(followed).and_then(|one| one.place);
    let sight = Sight {
        rect: area,
        followed: vehicle.map(|place| [place.latitude, place.longitude]),
        tracks: extent(&tracks, &shown),
        now,
    };
    let eye = Eye::look(memory.eye.take(), &camera, &sight);
    if more || eye.moves() {
        context.request_repaint();
    }
    let frame = Frame::new(area, eye.place());
    memory.eye = Some(eye);
    memory.rect = Some(area);
    if camera != map.camera {
        requests.intents.push(Intent::SetMapCamera { view, camera });
    }
    if pointer.clicked() || pointer.drag_started() {
        requests.intents.push(Intent::SetActiveView(view));
    }

    let pen = Pen {
        painter: ui.painter_at(area),
        frame,
        palette,
        look: map.look,
    };
    let trouble = earth(ui, view, &pen);
    pen.grid();
    let trails = paint_trails(&pen, &tracks, &shown, (at, until));
    drop(tracks);
    let over = pointer.hover_pos().filter(|_| !pointer.dragged());
    pen.scale(over);
    pen.vehicles(&vehicles(&shown, at));
    if let Some(over) = over {
        let under = moment_under(ui, &pen, &shown, &trails, (over, state));
        memory.shared = under.as_ref().map(|(time, _)| *time);
        if let Some((time, alert)) = under {
            plot::panel::share_hover(&context, time);
            if pointer.clicked() {
                match alert {
                    Some(alert) => requests.intents.push(Intent::GoToAlert(alert)),
                    None if state.replaying() => {
                        let go = [Intent::Scrub(time), Intent::EndScrub];
                        requests.intents.extend(go);
                    }
                    None => {}
                }
            }
        }
    }
    if let Some(asked) = buttons(ui, &pen, &map.camera, &mut memory) {
        requests.intents.push(Intent::SetMapCamera {
            view,
            camera: asked,
        });
    }
    memory.keep(&context, view);
    if found.is_empty() {
        note::corner(ui, area, NO_POSITION_TEXT);
    } else if let Some(reason) = trouble {
        note::corner(ui, area, &format!("The Earth cannot be drawn: {reason}"));
    }
}

/// Moves the map: a drag holds the place under the pointer, the wheel goes
/// nearer to it or farther, and a double click shows all of the tracks. One
/// that follows a vehicle goes on to while it is zoomed.
fn steer(
    ui: &egui::Ui,
    pointer: &egui::Response,
    memory: &mut Memory,
    camera: &MapCamera,
) -> MapCamera {
    let Some(eye) = &mut memory.eye else {
        return camera.clone();
    };
    if pointer.double_clicked() {
        return MapCamera::default();
    }
    let last = Frame::new(pointer.rect, eye.place());
    if pointer.drag_started() {
        let origin = ui.input(|input| input.pointer.press_origin());
        memory.held = origin.map(|origin| last.at(origin));
    }
    let hand = pointer.interact_pointer_pos().zip(memory.held);
    if let Some((at, held)) = hand.filter(|_| pointer.dragged()) {
        let moved = MapCamera {
            place: Some(Frame::holding(last.rect, held, at, last.place.height)),
            follow: None,
        };
        eye.hold(&moved);
        return moved;
    }
    memory.held = None;
    let Some(over) = pointer.hover_pos() else {
        return camera.clone();
    };
    let (wheel, pinch) = ui.input(|input| (input.smooth_scroll_delta().y, input.zoom_delta()));
    let times = (-f64::from(wheel) * 0.003).exp() / f64::from(pinch).max(0.1);
    if (times - 1.0).abs() < 1e-6 {
        return camera.clone();
    }
    let moved = zoomed(&last, camera, over, times);
    eye.hold(&moved);
    moved
}

/// Returns `camera` with `times` as much in sight as in `last`, and the same
/// place at the point `over`; one that follows a vehicle keeps that in the
/// middle.
fn zoomed(last: &Frame, camera: &MapCamera, over: egui::Pos2, times: f64) -> MapCamera {
    let about = if camera.follow.is_some() {
        last.rect.center()
    } else {
        over
    };
    let height = last.place.height * times;
    MapCamera {
        place: Some(Frame::holding(last.rect, last.at(about), about, height)),
        follow: camera.follow.clone(),
    }
}

/// Paints the Earth. Returns why there is none to paint, if there is a reason.
fn earth(ui: &egui::Ui, view: ViewId, pen: &Pen<'_>) -> Option<String> {
    let (rect, palette) = (pen.frame.rect, pen.palette);
    // Past the poles it is the panel.
    pen.painter.rect_filled(rect, 0.0, palette.plot_background);
    // The sea, wherever there is no picture yet. That of the photograph is dark
    // in every theme.
    let sea = match pen.look {
        MapLook::Drawn => palette.map_sea,
        MapLook::Satellite => DARK.map_sea,
    };
    pen.painter.rect_filled(pen.earth(), 0.0, sea);
    let host = map_host::host(ui.ctx());
    let colors = ground::colors(palette, pen.look);
    ground::show(ui, &host, view, &pen.frame, colors);
    host.trouble()
}

/// Paints the tracks of what is `shown` at the moment `at`, those of live data up
/// to the moment `until`, the first on top, and returns them.
fn paint_trails(
    pen: &Pen<'_>,
    tracks: &Tracks,
    shown: &[Shown<'_>],
    (at, until): (Option<Timestamp>, Option<Timestamp>),
) -> Vec<Trail> {
    let around = match pen.look {
        MapLook::Drawn => pen.palette.map_sea.gamma_multiply(0.75),
        // A theme's colors are made for its own background, which the
        // photograph is not.
        MapLook::Satellite => pen.palette.panel_background.gamma_multiply(0.6),
    };
    let trail = |one: &Shown<'_>| {
        let since = one.position.latitude.times().first();
        let since = since.map_or(i64::MIN, |first| first.as_nanos());
        let track = tracks.get(one.position.id());
        let own = |until| to_own(until, one.position.source.offset_ns);
        let until = until.and_then(|until| place_at(one.position, own(until)));
        track.map_or_else(Trail::default, |track| {
            Trail::of(track, &pen.frame, (since, until))
        })
    };
    let trails: Vec<Trail> = shown.iter().map(trail).collect();
    for (one, trail) in shown.iter().zip(&trails).rev() {
        let now = at.map(|at| to_own(at, one.position.source.offset_ns).as_nanos());
        let color = one.color;
        trail.paint(&pen.painter, now, Ink { color, around });
    }
    // Over all the tracks: what went wrong is not hidden by another vehicle.
    for (one, trail) in shown.iter().zip(&trails).rev() {
        alerts::paint(&pen.painter, trail, &one.alerts, pen.palette, around);
    }
    trails
}

/// Returns the vehicles that have a place at the moment `at`.
fn vehicles(shown: &[Shown<'_>], at: Option<Timestamp>) -> Vec<Vehicle> {
    let vehicle = |one: &Shown<'_>| {
        let (place, position) = (one.place?, one.position);
        let own = to_own(at?, position.source.offset_ns);
        let before = Timestamp::from_nanos(
            own.as_nanos()
                .saturating_sub(i64::try_from(DIRECTION.as_nanos()).unwrap_or(0)),
        );
        let from = place_at(position, before).filter(|from| {
            let to = place.beside(from);
            let north = to.latitude - from.latitude;
            let east = (to.longitude - from.longitude) * to.latitude.to_radians().cos();
            north.hypot(east) > MOVED
        });
        let mut text = position.name.clone();
        if let Some(altitude) = altitude_text(position, own) {
            text = format!("{text}  {altitude}");
        }
        Some(Vehicle {
            id: egui::Id::new(("map_vehicle", position.id())),
            text,
            color: one.color,
            place,
            from,
        })
    };
    shown.iter().filter_map(vehicle).collect()
}

/// Marks the place of a track that is within [`REACH`] of the pointer, says
/// when the vehicle was there and which alert is marked there, and returns
/// that moment and that alert.
fn moment_under(
    ui: &egui::Ui,
    pen: &Pen<'_>,
    shown: &[Shown<'_>],
    trails: &[Trail],
    (over, state): (egui::Pos2, &AppState),
) -> Option<(Timestamp, Option<AlertId>)> {
    let near = shown.iter().zip(trails).filter_map(|(one, trail)| {
        let (far, time) = trail.nearest(over)?;
        (far <= REACH).then_some((far, time, one, trail))
    });
    let (_, time, one, trail) = near.min_by(|a, b| a.0.total_cmp(&b.0))?;
    let own = Timestamp::from_nanos(time);
    let place = place_at(one.position, own)?;
    // On the time around that the pointer is at.
    let [_, longitude] = pen.frame.at(over);
    let turns = ((longitude - place.longitude) / 360.0).round() * 360.0;
    let point = pen.frame.point_of(place.latitude, place.longitude + turns);
    let edge = egui::Stroke::new(1.5, pen.palette.text_primary);
    pen.painter.circle(point, 4.5, one.color, edge);
    let moment = to_view(own, one.position.source.offset_ns);
    let start = state.time().map(|window| *window.extent().start());
    let mut text = format!(
        "{}\n{:.2} s\n{}",
        one.position.name,
        start.map_or(0.0, |start| between(start, moment)),
        marks::place_text(place.latitude, place.longitude, 5),
    );
    if let Some(altitude) = altitude_text(one.position, own) {
        text = format!("{text}\n{altitude}");
    }
    let alert = alerts::under(trail, &one.alerts, (over, time), REACH);
    if let Some(alert) = &alert {
        text = format!("{text}\n{}", Details::of(alert, state).short());
    }
    note::tip(ui, pen.frame.rect, over, text);
    Some((moment, alert.map(|alert| alert.id())))
}

/// Shows the buttons at the upper right, and returns what they ask for.
fn buttons(
    ui: &mut egui::Ui,
    pen: &Pen<'_>,
    camera: &MapCamera,
    memory: &mut Memory,
) -> Option<MapCamera> {
    let frame = &pen.frame;
    let all = [
        (Icon::Add, ZOOM_IN_LABEL),
        (Icon::Subtract, ZOOM_OUT_LABEL),
        (Icon::Fit, ALL_TRACKS_LABEL),
        (Icon::Earth, WHOLE_EARTH_LABEL),
    ];
    let pressed = button::column(ui, frame.rect, &all)?;
    let middle = frame.rect.center();
    let asked = match pressed {
        Icon::Add => zoomed(frame, camera, middle, 0.5),
        Icon::Subtract => zoomed(frame, camera, middle, 2.0),
        Icon::Earth => MapCamera {
            place: Some(frame::whole(frame.rect)),
            follow: None,
        },
        _ => MapCamera::default(),
    };
    memory.set_out(ui.input(|input| input.time));
    ui.ctx().request_repaint();
    Some(asked)
}

/// Draws the Selection panel's section: the look, what the map follows, and
/// the positions, each with whether it is on the map.
pub(crate) fn selection(
    ui: &mut egui::Ui,
    view: ViewId,
    map: &MapView,
    state: &AppState,
    requests: &mut Requests,
) {
    let palette = theme::active_palette(ui.ctx());
    let (found, sides) = (positions(state.sources()), state.sides());
    button::segments(ui, |ui| {
        for (look, label) in [
            (MapLook::Drawn, DRAWN_LABEL),
            (MapLook::Satellite, SATELLITE_LABEL),
        ] {
            let on = map.look == look;
            if button::segment(ui, on, label, label).clicked() && !on {
                requests.intents.push(Intent::SetMapLook { view, look });
            }
        }
    });
    ui.add_space(4.0);
    let mut asked = None;
    chrome::setting(ui, FOLLOW_LABEL, |ui| {
        let followed = found
            .iter()
            .find(|one| Some(one.id()) == map.camera.follow.as_ref());
        let name = followed.map_or(NOTHING_LABEL, |one| one.name.as_str());
        let now = map.camera.follow.as_ref();
        let all = std::iter::once(None).chain(found.iter().map(Some));
        let all = all.map(|one| {
            let id = one.map(Position::id);
            let text = one.map_or(NOTHING_LABEL, |one| one.name.as_str());
            (id, text, id == now)
        });
        let picked = field::list(ui, (("map_follow", view), FOLLOW_LABEL), name, all);
        if let Some(id) = picked.filter(|id| *id != now) {
            asked = Some(following(ui, view, map, id.cloned()));
        }
    });
    ui.horizontal(|ui| {
        if ui.button(ALL_TRACKS_LABEL).clicked() {
            asked = Some(MapCamera::default());
        }
        let rect = Memory::of(ui.ctx(), view).rect;
        if ui.button(WHOLE_EARTH_LABEL).clicked() {
            asked = Some(MapCamera {
                place: Some(frame::whole(rect.unwrap_or(egui::Rect::ZERO))),
                follow: None,
            });
        }
    });
    if let Some(camera) = asked {
        let mut memory = Memory::of(ui.ctx(), view);
        memory.set_out(ui.input(|input| input.time));
        memory.keep(ui.ctx(), view);
        requests.intents.push(Intent::SetMapCamera { view, camera });
    }
    ui.add_space(4.0);
    for one in &found {
        ui.horizontal(|ui| {
            chrome::swatch(ui, color_of(one, (state, &sides), palette));
            let mut on = !map.hidden.contains(one.id());
            if button::checkbox(ui, &mut on, &one.name).changed() {
                requests.intents.push(Intent::SetMapShown {
                    view,
                    position: one.id().clone(),
                    shown: on,
                });
            }
        });
    }
}

/// Returns the camera that follows `id` from as near as the map is now, or
/// stays where it is when there is nothing to follow.
fn following(
    ui: &egui::Ui,
    view: ViewId,
    map: &MapView,
    id: Option<octant_origin::ChannelId>,
) -> MapCamera {
    let eye = Memory::of(ui.ctx(), view).eye;
    let here = eye.map(|eye| eye.place());
    let near = |place: MapPlace| MapPlace {
        // From the whole Earth a vehicle would be a dot in the sea.
        height: place.height.min(eye::FOLLOWED),
        ..place
    };
    MapCamera {
        place: if id.is_some() {
            map.camera.place.or(here).map(near)
        } else {
            here
        },
        follow: id,
    }
}
