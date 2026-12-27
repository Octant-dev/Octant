//! # Map Eye
//!
//! What a map shows from one frame to the next: the place the user set, the
//! vehicle it follows, or all of the tracks; and the way there.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/map/eye.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Eye::look`] | fn | goes on to what the camera asks for |
//! | [`Sight`] | struct | what the camera has to look at, and when |
//! | [`Eye::place`] | fn | the place shown |
//! | [`Eye::moves`] | fn | whether it is still on its way |
//! | [`Eye::hold`] | fn | the user moves the map: no way there |
//! | [`Eye::set_out`] | fn | goes from here to what is asked for next |
//!
//! ## Design
//!
//! Asked for something else, the map glides there, so that one sees where it
//! went. What the user drags is under the pointer at once, and a vehicle that
//! is followed stays in the middle: neither trails behind.
//!
//! All of the tracks are shown with room around them, and the place stays as
//! it is until a track leaves it: a map that grew with every sample would
//! never be still.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`MapCamera`], [`MapPlace`]; [`super::frame`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::frame::{around, whole, Frame};
use crate::state::views::{MapCamera, MapPlace};
use crate::ui::views::track::Bounds;
use eframe::egui;
use octant_origin::ChannelId;

/// How long the way to another place takes, seconds.
const GLIDE: f64 = 0.45;
/// How much smaller than the area the tracks may become before it is laid
/// around them again.
const SMALLER: f64 = 8.0;
/// How much is in sight around a vehicle when nothing says, degrees.
pub(crate) const FOLLOWED: f64 = 4.0;

/// What the camera has to look at, and when.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Sight {
    /// The area.
    pub(crate) rect: egui::Rect,
    /// Where the vehicle is that the camera follows, latitude and longitude.
    pub(crate) followed: Option<[f64; 2]>,
    /// Where all of the tracks are.
    pub(crate) tracks: Option<Bounds>,
    /// The interface's time, seconds.
    pub(crate) now: f64,
}

/// What is asked for.
#[derive(Clone, Debug, PartialEq)]
enum Goal {
    /// All of the tracks, from this place.
    All(MapPlace),
    /// A vehicle.
    Follow(ChannelId),
    /// A place the user set.
    Place,
}

/// What a map shows.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Eye {
    /// The place shown.
    shown: MapPlace,
    /// What it goes to.
    goal: Goal,
    /// Where it set out, and when, in the interface's seconds; `None` once it
    /// is there.
    way: Option<(MapPlace, f64)>,
}

/// The place `share` of the way from `a` to `b`: the nearer it is, the slower
/// it goes over the ground, so that what it goes to does not leave the area.
fn between(a: MapPlace, b: MapPlace, share: f64) -> MapPlace {
    let times = b.height / a.height;
    let gone = if (times - 1.0).abs() < 1e-6 {
        share
    } else {
        (1.0 - times.powf(share)) / (1.0 - times)
    };
    // The short way around.
    let east = (b.longitude - a.longitude + 180.0).rem_euclid(360.0) - 180.0;
    MapPlace {
        latitude: a.latitude + (b.latitude - a.latitude) * gone,
        longitude: a.longitude + east * gone,
        height: a.height * times.powf(share),
    }
}

/// Whether `place` in `rect` no longer suits `bounds`: they reach its edge, or
/// have become much smaller than it.
fn outgrown(place: MapPlace, bounds: &Bounds, rect: egui::Rect) -> bool {
    let best = around(bounds, rect);
    if best.height * SMALLER < place.height {
        return true;
    }
    if place.height >= whole(rect).height {
        return false;
    }
    let frame = Frame::new(rect, place);
    let inner = rect.shrink(rect.width().min(rect.height()) * 0.05);
    let holds = |turn: f64| {
        let corner = |at: [f64; 2]| inner.contains(frame.point_of(at[0], at[1] + turn));
        corner(bounds.low) && corner(bounds.high)
    };
    !frame.turns(bounds).any(holds)
}

impl Eye {
    /// Goes on from `last` to what `camera` asks for, of what is in `sight`.
    pub(crate) fn look(last: Option<Self>, camera: &MapCamera, sight: &Sight) -> Self {
        let rect = sight.rect;
        let vehicle = camera.follow.as_ref().zip(sight.followed);
        let (goal, place) = if let Some((id, [latitude, longitude])) = vehicle {
            let place = MapPlace {
                latitude,
                longitude,
                height: camera.place.map_or(FOLLOWED, |place| place.height),
            };
            let place = place.kept().unwrap_or_else(|| whole(rect));
            (Goal::Follow(id.clone()), place)
        } else if let Some(place) = camera.place {
            (Goal::Place, place)
        } else {
            let before = last.as_ref().and_then(|last| match last.goal {
                Goal::All(place) => Some(place),
                Goal::Follow(_) | Goal::Place => None,
            });
            let place = match (before, &sight.tracks) {
                (Some(place), Some(bounds)) if !outgrown(place, bounds, rect) => place,
                (_, Some(bounds)) => around(bounds, rect),
                (_, None) => whole(rect),
            };
            (Goal::All(place), place)
        };
        let way = match last {
            Some(last) if last.goal != goal => Some((last.shown, sight.now)),
            Some(last) => last.way.filter(|(_, since)| sight.now - since < GLIDE),
            None => None,
        };
        let shown = way.map_or(place, |(from, since)| {
            let part = ((sight.now - since) / GLIDE).clamp(0.0, 1.0);
            between(from, place, part * part * (3.0 - 2.0 * part))
        });
        Self { shown, goal, way }
    }

    /// Returns the place shown.
    pub(crate) fn place(&self) -> MapPlace {
        self.shown
    }

    /// Whether it is on its way.
    pub(crate) fn moves(&self) -> bool {
        self.way.is_some()
    }

    /// The user moves the map by hand to what `camera` asks for: it is there at
    /// once.
    pub(crate) fn hold(&mut self, camera: &MapCamera) {
        self.way = None;
        if camera.follow.is_none() {
            self.goal = Goal::Place;
        }
    }

    /// Goes from here to what is asked for next, from the time `now` on.
    pub(crate) fn set_out(&mut self, now: f64) {
        self.way = Some((self.shown, now));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area of every test.
    const AREA: egui::Rect = egui::Rect {
        min: egui::Pos2::ZERO,
        max: egui::pos2(800.0, 400.0),
    };

    /// What there is to see at a time.
    fn sight(followed: Option<[f64; 2]>, tracks: Option<Bounds>, now: f64) -> Sight {
        Sight {
            rect: AREA,
            followed,
            tracks,
            now,
        }
    }

    #[test]
    fn all_of_the_tracks_stay_in_sight_while_they_grow_and_the_map_is_mostly_still() {
        let camera = MapCamera::default();
        let square = |side: f64| Bounds {
            low: [28.0, -81.0],
            high: [28.0 + side, -81.0 + side],
        };
        let mut eye = Eye::look(None, &camera, &sight(None, Some(square(0.1)), 0.0));
        let mut moves = 0;
        for step in 1..1_000_i32 {
            let bounds = square(0.1 + f64::from(step) * 0.02);
            let still = !eye.moves();
            let seen = sight(None, Some(bounds), f64::from(step) * 0.1);
            eye = Eye::look(Some(eye), &camera, &seen);
            moves += i32::from(still && eye.moves());
            if !eye.moves() {
                let frame = Frame::new(AREA, eye.place());
                let corner = frame.point_of(bounds.high[0], bounds.high[1]);
                assert!(AREA.contains(corner), "{step}");
            }
        }
        assert!(eye.place().height > 20.0);
        assert!((5..40).contains(&moves), "{moves} moves");
    }

    #[test]
    fn it_glides_to_another_place_and_is_there_after_a_while() {
        let home = MapPlace {
            latitude: 45.0,
            longitude: -175.0,
            height: 1.0,
        };
        let away = MapPlace {
            longitude: 175.0,
            ..home
        };
        let look = |last, place, now| {
            let camera = MapCamera {
                place: Some(place),
                follow: None,
            };
            Eye::look(last, &camera, &sight(None, None, now))
        };
        let mut eye = look(None, home, 0.0);
        assert_eq!((eye.place(), eye.moves()), (home, false), "at once");
        eye.set_out(1.0);
        let half = look(Some(eye), away, 1.0 + GLIDE / 2.0);
        let east = half.place().longitude;
        assert!((east + 180.0).abs() < 1e-6, "the short way: {east}");
        let mut there = look(Some(half), away, 1.0 + GLIDE + 0.01);
        assert_eq!((there.place(), there.moves()), (away, false));
        // Dragged, it is there at once.
        there.hold(&MapCamera::default());
        let dragged = look(Some(there), home, 3.0);
        assert_eq!((dragged.place(), dragged.moves()), (home, false));
    }

    #[test]
    fn a_vehicle_that_is_followed_is_in_the_middle_and_one_that_is_gone_is_not() {
        let place = MapPlace {
            latitude: 0.0,
            longitude: 0.0,
            height: 2.0,
        };
        let camera = MapCamera {
            place: Some(place),
            follow: ChannelId::parse("run/lat").ok(),
        };
        let mut eye = Eye::look(None, &camera, &sight(Some([10.0, 20.0]), None, 0.0));
        for step in 1..10_i32 {
            let east = 20.0 + f64::from(step);
            eye = Eye::look(Some(eye), &camera, &sight(Some([10.0, east]), None, 0.1));
            assert!((eye.place().longitude - east).abs() < 1e-9);
            assert!((eye.place().height - 2.0).abs() < 1e-9);
        }
        for now in [5.0, 6.0] {
            eye = Eye::look(Some(eye), &camera, &sight(None, None, now));
        }
        assert_eq!(eye.place(), place);
    }
}
