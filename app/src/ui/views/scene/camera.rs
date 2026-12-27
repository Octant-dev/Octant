//! # Camera of a 3D View
//!
//! Moves the camera: by hand, on to what it follows next, and back until the
//! whole flight is in sight.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/camera.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Rig`] | struct | what the camera is on its way from |
//! | [`Rig::look`] | fn | the camera of the next picture |
//! | [`Hand`], [`steer`] | struct, fn | what the pointer did, and the camera after it |
//! | [`pressed`] | fn | the camera after a button |
//!
//! ## Design
//!
//! The state holds where the camera is to be; here it is on its way there. The
//! camera beside the vehicle and the one with the whole flight in sight are kept
//! apart, so that the way back ends where it began.
//!
//! The direction from which a flight goes from left to right turns while it
//! grows, and may turn quickly at the start. The camera follows it slowly, until
//! the user turns it by hand.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`SceneCamera`], [`WholeCamera`]; `octant_scene` ([`Camera`], [`Whole`]) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::views::{SceneCamera, WholeCamera};
use crate::ui::widgets::Icon;
use octant_scene::{Camera, Whole};

/// Degrees the camera turns for each point the pointer is dragged.
const TURN: f32 = 0.3;
/// How long the camera takes to glide to what it follows next, in seconds.
pub(crate) const GLIDE: f64 = 1.5;
/// How long it takes to go nearer or farther after a button, in seconds.
const ZOOM: f64 = 0.3;
/// How much of the way to the flight's side is left after a second.
const TURNS: f32 = 0.1;
/// Nearer than this it is there, degrees.
const THERE: f32 = 0.2;
/// Longest a step takes: after a rest the camera does not jump, seconds.
const STEP: f64 = 0.1;

/// Slow at both ends.
#[allow(clippy::cast_possible_truncation, reason = "a share")]
fn eased(part: f64) -> f32 {
    let part = part.clamp(0.0, 1.0) as f32;
    part * part * (3.0 - 2.0 * part)
}

/// What the camera follows, and what it comes from.
#[derive(Clone, Debug, PartialEq)]
struct Glide {
    /// The name of what it follows.
    to: String,
    /// The name of what it followed before, while it is on its way.
    from: Option<String>,
    /// When it set out, in the interface's seconds.
    since: f64,
}

impl Glide {
    /// Goes on to `to` at the interface's time `now`.
    fn next(last: Option<Self>, to: &str, now: f64) -> Self {
        let Some(last) = last else {
            return Self {
                to: to.to_owned(),
                from: None,
                since: now,
            };
        };
        if last.to != to {
            return Self {
                to: to.to_owned(),
                from: Some(last.to),
                since: now,
            };
        }
        let on_the_way = now - last.since < GLIDE;
        Self {
            from: last.from.filter(|_| on_the_way),
            ..last
        }
    }

    /// What it comes from and how much of the way is done: slow at both ends.
    fn way(&self, now: f64) -> Option<(String, f32)> {
        let share = eased((now - self.since) / GLIDE);
        self.from.clone().map(|from| (from, share))
    }
}

/// What the camera is on its way from.
#[derive(Clone, Debug, Default)]
pub(crate) struct Rig {
    /// What it follows.
    glide: Option<Glide>,
    /// How much of the way back to the whole flight is done, 0 to 1.
    back: f64,
    /// The camera at the end of that way, also once it is left.
    whole: WholeCamera,
    /// The direction that has the flight from left to right, as shown.
    side: Option<f32>,
    /// The time of the last picture, in the interface's seconds.
    last: Option<f64>,
    /// The times as far away it was before a button, and when that was pressed.
    zoom: Option<(f32, f64)>,
    /// Whether it is on its way.
    pub(crate) moves: bool,
}

impl Rig {
    /// Returns the camera at the interface's time `now` for what `camera` asks,
    /// where `follow` is the name of what that follows, `stands` how far from it
    /// it is when nobody says, and `side` the direction that has the flight from
    /// left to right.
    pub(crate) fn look(
        &mut self,
        camera: &SceneCamera,
        (follow, stands): (Option<&str>, f32),
        side: Option<f32>,
        now: f64,
    ) -> Camera {
        let step = self.last.map_or(0.0, |last| (now - last).clamp(0.0, STEP));
        self.last = Some(now);
        self.glide = follow.map(|to| Glide::next(self.glide.take(), to, now));
        let from = self.glide.as_ref().and_then(|glide| glide.way(now));

        let by = if camera.whole.is_some() { step } else { -step };
        self.back = (self.back + by / GLIDE).clamp(0.0, 1.0);
        if let Some(whole) = &camera.whole {
            self.whole = whole.clone();
        }
        let gone = self.back <= 0.0 && camera.whole.is_none();
        let turning = self.turn(side.filter(|_| !gone), step);
        let zoom = self.zoom.map(|(times, since)| {
            let left = 1.0 - eased((now - since) / ZOOM);
            (left > 0.0).then(|| times.powf(left))
        });
        let zoom = zoom.flatten();
        if zoom.is_none() {
            self.zoom = None;
        }
        let times = zoom.unwrap_or(1.0);
        let whole = (!gone).then(|| Whole {
            share: eased(self.back),
            heading: self.heading(),
            height: self.whole.height,
            distance: self.whole.distance.map(|distance| distance * times),
        });
        let on_the_way = !gone && (camera.whole.is_none() || self.back < 1.0);
        self.moves = on_the_way || turning || zoom.is_some() || from.is_some();
        let near = zoom.filter(|_| camera.whole.is_none());
        Camera {
            heading: camera.heading,
            height: camera.height,
            distance: near.map_or(camera.distance, |times| {
                Some(camera.distance.unwrap_or(stands) * times)
            }),
            follow: camera.follow.clone(),
            from,
            whole,
        }
    }

    /// Turns to the flight's `side` for `step` seconds; returns whether it is
    /// still on its way there.
    #[allow(clippy::cast_possible_truncation, reason = "part of a second")]
    fn turn(&mut self, side: Option<f32>, step: f64) -> bool {
        let Some(side) = side else {
            self.side = None;
            return false;
        };
        let shown = *self.side.get_or_insert(side);
        let off = (side - shown + 180.0).rem_euclid(360.0) - 180.0;
        let far = off.abs() > THERE;
        if far {
            let done = 1.0 - TURNS.powf(step as f32);
            self.side = Some((shown + off * done).rem_euclid(360.0));
        }
        far && self.whole.heading.is_none()
    }

    /// Which way the camera looks that has the whole flight in sight.
    pub(crate) fn heading(&self) -> f32 {
        let set = self.whole.heading.or(self.side);
        set.unwrap_or(SceneCamera::default().heading)
    }

    /// Goes from `times` as far away to where it is to be, from `now` on.
    pub(crate) fn zooms(&mut self, times: f32, now: f64) {
        self.zoom = Some((times, now));
    }
}

/// What the pointer did.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Hand {
    /// By how many points it dragged, right and down.
    pub(crate) drag: Option<[f32; 2]>,
    /// How many times as far the wheel or a pinch puts the camera.
    pub(crate) times: f32,
    /// Whether it asked for the camera as it was.
    pub(crate) reset: bool,
}

/// How the camera of the last picture stood.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Stood {
    /// How far from the vehicle when nobody says, m.
    pub(crate) near: f32,
    /// How far from the middle of the whole flight, m.
    pub(crate) far: f32,
    /// Which way it looked at the whole flight, degrees.
    pub(crate) heading: f32,
}

/// Returns `camera` after what the pointer did. One beside the vehicle that was
/// moved by hand keeps its distance from then on; one with the whole flight in
/// sight goes on to until the wheel says how far it is to be.
pub(crate) fn steer(camera: &SceneCamera, hand: &Hand, stood: &Stood) -> SceneCamera {
    let mut moved = camera.clone();
    let zooms = (hand.times - 1.0).abs() > f32::EPSILON;
    if let Some(whole) = &mut moved.whole {
        if hand.reset {
            *whole = WholeCamera::default();
        }
        if let Some([right, down]) = hand.drag {
            whole.heading = Some(whole.heading.unwrap_or(stood.heading) + right * TURN);
            whole.height += down * TURN;
        }
        if zooms {
            whole.distance = Some(whole.distance.unwrap_or(stood.far) * hand.times);
        }
        return moved.kept();
    }
    if hand.reset {
        moved = SceneCamera {
            follow: camera.follow.clone(),
            ..SceneCamera::default()
        };
    }
    let stands = moved.distance.unwrap_or(stood.near);
    if let Some([right, down]) = hand.drag {
        moved.distance = Some(stands);
        moved.heading += right * TURN;
        moved.height += down * TURN;
    }
    if zooms {
        moved.distance = Some(stands * hand.times);
    }
    moved.kept()
}

/// Returns `camera` after the button with this icon: nearer, farther, the whole
/// flight, or back to the vehicle, as far from it as the scene says when it is
/// there already.
pub(crate) fn pressed(camera: &SceneCamera, icon: Icon, stood: &Stood) -> SceneCamera {
    let zoomed = |times: f32| {
        let hand = Hand {
            times,
            ..Hand::default()
        };
        steer(camera, &hand, stood)
    };
    match icon {
        Icon::Add => zoomed(0.5),
        Icon::Subtract => zoomed(2.0),
        Icon::Fit => SceneCamera {
            whole: Some(WholeCamera::default()),
            ..camera.clone()
        },
        _ => SceneCamera {
            whole: None,
            distance: camera.distance.filter(|_| camera.whole.is_some()),
            ..camera.clone()
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the camera stood.
    const STOOD: Stood = Stood {
        near: 60.0,
        far: 9_000.0,
        heading: 270.0,
    };

    /// The camera with the whole flight in sight.
    fn back() -> SceneCamera {
        pressed(&SceneCamera::default(), Icon::Fit, &STOOD)
    }

    #[test]
    fn the_camera_is_on_its_way_for_a_while_after_what_it_follows_changes() {
        let begun = Glide::next(None, "Rocket", 5.0);
        assert_eq!(begun.way(5.0), None, "the first is there at once");
        let still = Glide::next(Some(begun), "Rocket", 9.0);
        let left = Glide::next(Some(still), "Tail", 10.0);
        assert_eq!(left.way(10.0), Some(("Rocket".to_owned(), 0.0)));
        let half = Glide::next(Some(left), "Tail", 10.0 + GLIDE / 2.0);
        assert_eq!(
            half.way(10.0 + GLIDE / 2.0),
            Some(("Rocket".to_owned(), 0.5))
        );
        let there = Glide::next(Some(half), "Tail", 10.0 + GLIDE);
        assert_eq!(there.way(10.0 + GLIDE), None);
    }

    #[test]
    fn it_glides_back_to_the_whole_flight_and_to_the_vehicle_again() {
        let mut rig = Rig::default();
        let near = SceneCamera::default();
        let mut now = 0.0;
        let mut look = |camera: &SceneCamera, frames: u32| {
            let mut seen = None;
            for _ in 0..frames {
                now += 0.05;
                seen = Some(rig.look(camera, (Some("Rocket"), 60.0), Some(270.0), now));
            }
            (seen.unwrap().whole, rig.moves)
        };
        assert_eq!(look(&near, 3), (None, false));
        // After a long rest it does not jump.
        let (whole, moves) = look(&back(), 15);
        let whole = whole.unwrap();
        assert!((whole.share - 0.5).abs() < 0.01 && moves, "{whole:?}");
        assert!((whole.heading - 270.0).abs() < 1e-3 && whole.distance.is_none());
        let (whole, moves) = look(&back(), 20);
        assert!((whole.unwrap().share - 1.0).abs() < 1e-6 && !moves);
        let (whole, moves) = look(&near, 15);
        assert!((whole.unwrap().share - 0.5).abs() < 0.01 && moves);
        assert_eq!(look(&near, 20), (None, false));
    }

    #[test]
    fn it_turns_slowly_with_the_side_of_the_flight_until_turned_by_hand() {
        let mut rig = Rig::default();
        let mut now = 0.0;
        let mut look = |camera: &SceneCamera, side: f32| {
            now += 0.05;
            let whole = rig.look(camera, (None, 60.0), Some(side), now).whole;
            whole.map_or(0.0, |whole| whole.heading)
        };
        assert!((look(&back(), 350.0) - 350.0).abs() < 1e-3);
        let next = look(&back(), 20.0);
        assert!(next > 350.0 && next < 356.0, "the short way: {next}");
        let there = (0..200).map(|_| look(&back(), 20.0)).last().unwrap();
        assert!((there - 20.0).abs() < 0.3, "{there}");
        let hand = Hand {
            drag: Some([-100.0, 10.0]),
            times: 1.0,
            reset: false,
        };
        let turned = steer(&back(), &hand, &STOOD);
        assert!((look(&turned, 20.0) - 240.0).abs() < 1e-3);
    }

    #[test]
    fn each_of_the_two_cameras_is_moved_by_itself() {
        let hand = Hand {
            drag: Some([10.0, 0.0]),
            times: 0.5,
            reset: false,
        };
        let near = steer(&SceneCamera::default(), &hand, &STOOD);
        assert_eq!((near.distance, near.whole.clone()), (Some(30.0), None));
        let far = steer(&pressed(&near, Icon::Fit, &STOOD), &hand, &STOOD);
        let whole = far.whole.clone().unwrap();
        assert_eq!(
            (whole.heading, whole.distance),
            (Some(273.0), Some(4_500.0))
        );
        // Back where it was, and once more to where the scene says.
        let again = pressed(&far, Icon::Target, &STOOD);
        assert_eq!(again, near);
        assert_eq!(pressed(&again, Icon::Target, &STOOD).distance, None);
        let reset = Hand {
            reset: true,
            times: 1.0,
            drag: None,
        };
        assert_eq!(
            steer(&far, &reset, &STOOD).whole,
            Some(WholeCamera::default())
        );
    }
}
