//! # 3D View: Frame
//!
//! One frame of a 3D view: works out the path flown, asks the scene for the
//! picture of the moment shown, writes over the picture, and says what is under
//! the pointer.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/frame.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Frame`] | struct | where the view is and what it shows |
//! | [`Frame::path`] | fn | the vehicles that have flown, and the wall along their ways |
//! | [`Frame::ask`] | fn | asks for the picture, and says how its camera stands |
//! | [`Frame::marks`], [`Frame::tell`] | fn | write over the path; say what is under the pointer and go to it |
//! | [`Frame::missing`] | fn | says which devices have no data yet |
//! | [`Under`] | struct | the place of the path that is under the pointer |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Devices`]; [`path`]; [`Board`], [`versus`]; [`tracks`]; [`plot::panel::share_hover`]; [`Host::ask`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::camera::Stood;
use super::controls;
use super::devices::{waiting, Devices};
use super::kept::Kept;
use super::marks::{above_ground, time_text, Board};
use super::path::{self, Craft, Flight};
use super::versus::{self, Versus};
use crate::requests::Requests;
use crate::scene_host::{Contents, Host};
use crate::state::align::to_own;
use crate::state::flights::{Flight as FlightOf, Side, Sides};
use crate::state::positions::Position;
use crate::state::views::SceneView;
use crate::state::{AppState, Intent};
use crate::terrain::Ground;
use crate::theme;
use crate::theme::palette::DARK;
use crate::ui::views::alerts::Details;
use crate::ui::views::moment::{between, later};
use crate::ui::views::plot;
use crate::ui::views::tracks::{self, altitude_text, color_of, BUDGET};
use crate::ui::widgets::note;
use eframe::egui;
use octant_origin::Timestamp;
use octant_scene::{followed, Path, View};
use std::sync::{Arc, PoisonError};

/// The place of the path flown that is under the pointer.
#[derive(Clone, Copy)]
pub(super) struct Under {
    /// Where the pointer is.
    over: egui::Pos2,
    /// Which of the vehicles the path is of.
    whose: usize,
    /// When it was there.
    pub(super) moment: Timestamp,
}

/// The view's frame: where it is, and what it shows.
#[derive(Clone, Copy)]
pub(super) struct Frame<'a> {
    /// Its area.
    pub(super) area: egui::Rect,
    /// The real ground around the camera.
    pub(super) ground: &'a Ground,
    /// Its state.
    pub(super) scene: &'a SceneView,
    /// What the scene file says.
    pub(super) contents: &'a Contents,
    /// The app's state.
    pub(super) state: &'a AppState,
    /// The flight shown and the one it is compared with, if one was chosen.
    pub(super) flights: [Option<&'a FlightOf<'a>>; 2],
    /// Where the values of the first are from, or of all there is.
    pub(super) devices: &'a Devices<'a>,
    /// The moment shown.
    pub(super) at: Option<Timestamp>,
    /// Up to when live data is shown.
    pub(super) until: Option<Timestamp>,
    /// Where the seconds of the views begin, nanoseconds.
    pub(super) start: i64,
}

impl<'a> Frame<'a> {
    /// Says which devices have no data yet.
    pub(super) fn missing(&self, ui: &egui::Ui) {
        let ready = |name: &str| {
            let source = self.devices.source(name, self.at);
            source.is_some_and(|source| source.span().is_some())
        };
        if let Some(text) = waiting(&self.contents.wanted, ready) {
            note::corner(ui, self.area, &text);
        }
    }

    /// Returns the vehicles that have flown, of those at the positions
    /// `found`, and the wall along their ways: those of the flight shown, and
    /// after them those of the one with the devices `beside`.
    pub(super) fn path(
        &self,
        ui: &egui::Ui,
        found: &'a [Position<'a>],
        beside: Option<&'a Devices<'a>>,
        kept: &mut Kept,
    ) -> (Vec<Craft<'a>>, Option<Flight>) {
        if found.is_empty() {
            return (Vec::new(), None);
        }
        let (state, at) = (self.state, self.at);
        kept.watches.more = false;
        let mut crafts = Vec::new();
        let first = (beside.map(|_| Side::A), Some(self.devices));
        for (side, devices) in [first, (Some(Side::B), beside)] {
            let Some(devices) = devices else { continue };
            let find = |index: usize| devices.find(self.contents.wanted.get(index)?, at);
            let (from, watches) = ((found, state), &mut kept.watches);
            crafts.extend(path::crafts(self.contents, side, find, from, watches));
        }
        let shared = tracks::shared(ui.ctx());
        let mut shared = shared.lock().unwrap_or_else(PoisonError::into_inner);
        // The maps would let go of those in metres, which they do not show.
        let tracks = if found.iter().any(|one| one.metres.is_some()) {
            &mut kept.tracks
        } else {
            &mut *shared
        };
        if tracks.advance(found, BUDGET) || kept.watches.more {
            ui.ctx().request_repaint();
        }
        let seen = kept.shown.as_ref().map(|(_, sight, _)| *sight);
        let seen = seen.map(|sight| (sight, self.area.height() * ui.ctx().pixels_per_point()));
        let relief = self.ground.relief.as_ref();
        let flight = kept.drawn.flight(
            &crafts,
            tracks,
            (seen, relief),
            (self.start, at, self.until),
        );
        (crafts, flight)
    }

    /// Asks for the picture of the moment shown, and returns how its camera
    /// stands.
    pub(super) fn ask(
        &self,
        ui: &egui::Ui,
        host: &Host,
        kept: &mut Kept,
        flight: Option<&Flight>,
    ) -> Stood {
        let wanted = &self.contents.wanted;
        let values = self.at.map_or_else(
            || vec![None; wanted.len()],
            |at| self.devices.values(wanted, at),
        );
        let camera = &self.scene.camera;
        let follow = followed(&self.contents.follows, &values, camera.follow.as_deref());
        let near = follow.map_or(10.0, |follow| follow.distance);
        let name = follow.map(|follow| follow.name.as_str());
        let from_left = flight.map(|flight| flight.flown.side());
        let now = ui.input(|input| input.time);
        let stands = if camera.whole.is_some() {
            kept.stood(near).far
        } else {
            near
        };
        let camera = kept.rig.look(camera, (name, stands), from_left, now);
        if kept.rig.moves {
            ui.ctx().request_repaint();
        }
        let points = ui.ctx().pixels_per_point();
        let pixels = self.area.size() * points;
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let size = [pixels.x.round() as u32, pixels.y.round() as u32];
        let start = Timestamp::from_nanos(self.start);
        let path = flight.zip(self.at).map(|(flight, at)| Path {
            flown: Arc::clone(&flight.flown),
            // At the end of what is shown nothing is still to come, but of a
            // flight that was recorded.
            now: if !flight.recorded && self.until.is_some_and(|until| at >= until) {
                f32::MAX
            } else {
                path::seconds(self.start, at.as_nanos())
            },
            every: flight.every,
            edge: path::edge(),
            scale: points,
        });
        host.ask(View {
            values,
            seconds: self.at.map_or(0.0, |at| between(start, at)),
            camera,
            path,
            relief: self.ground.relief.clone(),
            size,
        });
        kept.stood(near)
    }

    /// Writes over the path flown, with what is `over` it marked; returns that.
    pub(super) fn marks(
        &self,
        ui: &egui::Ui,
        (crafts, flight): (&[Craft<'_>], &Flight),
        kept: &Kept,
        over: Option<egui::Pos2>,
    ) -> Option<Under> {
        let (_, sight, seconds) = kept.shown.as_ref()?;
        // That of the picture: the next one may be further on.
        let at = later(Timestamp::from_nanos(self.start), *seconds);
        let palette = theme::active_palette(ui.ctx());
        // The picture is as dark in every theme.
        let color = |craft: &Craft<'_>| match craft.side {
            Some(side) => DARK.flight(side),
            None => color_of(craft.position, (self.state, &Sides::default()), palette),
        };
        let colors: Vec<egui::Color32> = crafts.iter().map(color).collect();
        let strong = sight.pulled();
        let mut board = Board {
            ground: self.ground,
            painter: ui.painter_at(self.area),
            area: self.area,
            sight: *sight,
            palette,
            taken: Vec::new(),
        };
        let wall = strong > 0.5;
        let under = over.and_then(|over| Some((over, board.under((flight, crafts), over, wall)?)));
        let under = under.map(|(over, (whose, seconds))| {
            let moment = path::moment(self.start, seconds);
            (over, whose, moment)
        });
        if let [Some(a), Some(b)] = self.flights {
            let told = under.map_or(at, |(_, _, moment)| moment);
            let versus = Versus {
                names: [&a.name, &b.name],
                pair: versus::pair(crafts, told),
                at: told,
                start: self.start,
            };
            board.card(&versus, flight, controls::BUTTONS, strong);
            board.tags(crafts, at, strong);
        } else if strong > 0.0 {
            board.legend(flight, controls::BUTTONS, strong);
            board.vehicles(crafts, &colors, at, strong);
        }
        if strong > 0.0 {
            board.posts(crafts, at, strong);
        }
        let (over, whose, moment) = under?;
        let marked = board.mark(&crafts[whose], colors[whose], moment, wall);
        marked.then_some(Under {
            over,
            whose,
            moment,
        })
    }

    /// Says what is `under` the pointer, shares its moment with the other views,
    /// and goes to it when it is `clicked`: to the alert there, or a replay to
    /// the moment.
    pub(super) fn tell(
        &self,
        ui: &egui::Ui,
        crafts: &[Craft<'_>],
        under: Under,
        clicked: bool,
        requests: &mut Requests,
    ) {
        let Under {
            over,
            whose,
            moment,
        } = under;
        let craft = &crafts[whose];
        let own = to_own(moment, craft.position.source.offset_ns);
        let name = match (craft.side, self.flights) {
            (Some(Side::A), [Some(flight), _]) | (Some(Side::B), [_, Some(flight)]) => {
                format!("{}, {}", flight.name, craft.position.own_name)
            }
            _ => craft.position.name.clone(),
        };
        let mut text = format!("{name}\n{}", time_text(self.start, moment));
        if let Some(altitude) = altitude_text(craft.position, own) {
            text = format!("{text}\n{altitude}");
        }
        if let Some(above) = above_ground(self.ground, craft, moment) {
            text = format!("{text}\n{above}");
        }
        let alert = path::alert_at(craft, moment, self.state);
        if let Some(alert) = &alert {
            text = format!("{text}\n{}", Details::of(alert, self.state).short());
        }
        note::tip(ui, self.area, over, text);
        plot::panel::share_hover(ui.ctx(), moment);
        if clicked {
            match alert {
                Some(alert) => requests.intents.push(Intent::GoToAlert(alert.id())),
                None if self.state.replaying() => {
                    let go = [Intent::Scrub(moment), Intent::EndScrub];
                    requests.intents.extend(go);
                }
                None => {}
            }
        }
    }
}
