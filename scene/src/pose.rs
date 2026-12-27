//! # Pose
//!
//! Works out where every part is, what burns and what the camera sees, from
//! the values at one moment.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/pose.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Camera`] | struct | which way it looks from, how far, and what it follows |
//! | [`View`] | struct | the values, the moment, the camera and the size of a picture |
//! | [`Pose`] | struct | what the graphics card is given |
//!
//! ## Design
//!
//! The world is level and still around one vehicle, the one that holds what the
//! camera follows; everything else is placed from there. So the picture is exact
//! where one looks, however far that vehicle has gone from the others.
//!
//! In the end everything is turned so that up is up where the camera is: the
//! Earth is drawn from there, and from thousands of kilometres away level is
//! another direction than at the vehicle.
//!
//! A part whose values are missing stays where the model has it; a free part
//! without a place is left out rather than drawn in a wrong one.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::description::{Attitude, Follow, Free, Fuel, Scene, Site, Vehicle};
use crate::earth::{Place, Whereabouts, RADIUS};
use crate::flown::{Flown, Path as Flight};
use crate::math::{
    about, add, cross, direction, dot, frame, mul, point, rotate, shift, sub, unit, Mat, Turn,
    Vec3, GONE,
};
use crate::relief::Relief;
use crate::sight::{aspect, tangent};
use crate::values::{Sample, Values};
use std::sync::Arc;

/// Power below which nothing is seen to burn.
const SPARK: f32 = 0.02;
/// How far from the followed vehicle a part is still drawn, m: beyond it the
/// ground has curved away, and level is another direction.
const FAR: f32 = 100_000.0;
/// Temperatures between which the air around a heated part begins to glow, K.
const PLASMA: [f32; 2] = [1_250.0, 1_900.0];
/// How far the camera stays above the ground, m.
const CLEAR: f32 = 1.5;
/// Nearest and farthest the camera stands, m.
const DISTANCE: [f32; 2] = [0.05, 40_000_000.0];
/// Farthest the camera glides from one thing to the next, m: it cuts across more.
const GLIDE: f32 = 1_000.0;
/// How far away the camera stands when the wall along the path flown begins to
/// show and when it is all there, for each length of the wall's height. Beside
/// the vehicle it would only be in the way.
const PULLED: [f32; 2] = [0.03, 0.3];

/// The camera that has the whole flight in sight, and how far it is on its way
/// there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Whole {
    /// How much of the way from what is followed is done, 0 to 1.
    pub share: f32,
    /// Which way it looks, degrees: 0 north, 90 east.
    pub heading: f32,
    /// How high it stands, degrees.
    pub height: f32,
    /// How far it stands from the middle of the flight, m; `None` has all of it
    /// in sight.
    pub distance: Option<f32>,
}

/// Where the picture is taken from.
#[derive(Clone, Debug, PartialEq)]
pub struct Camera {
    /// Which way it looks, degrees: 0 north, 90 east.
    pub heading: f32,
    /// How high it stands above what it looks at, degrees.
    pub height: f32,
    /// How far it stands from what it looks at, m; `None` as the scene asks.
    pub distance: Option<f32>,
    /// What it follows, by its name; `None` follows the mission.
    pub follow: Option<String>,
    /// What it comes from, by its name, and how much of the way is done, 0 to 1.
    pub from: Option<(String, f32)>,
    /// The whole flight, in place of what it follows; it needs a path.
    pub whole: Option<Whole>,
}

impl Default for Camera {
    fn default() -> Self {
        Self {
            heading: 320.0,
            height: 8.0,
            distance: None,
            follow: None,
            from: None,
            whole: None,
        }
    }
}

/// One picture asked for.
#[derive(Clone, Debug, PartialEq)]
pub struct View {
    /// The values, in the order of [`Scene::wanted`]; `None` has no data.
    pub values: Vec<Option<Sample>>,
    /// Seconds, for what moves by itself in fire and cloud.
    pub seconds: f64,
    /// The camera.
    pub camera: Camera,
    /// The path flown; `None` shows none.
    pub path: Option<Flight>,
    /// The real ground around the camera; `None` shows a smooth Earth.
    pub relief: Option<Arc<Relief>>,
    /// Points across and down.
    pub size: [u32; 2],
}

/// One engine's fire.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Plume {
    /// Where the nozzle ends.
    pub(crate) at: Vec3,
    /// How wide it is there.
    pub(crate) radius: f32,
    /// Which way it blows.
    pub(crate) direction: Vec3,
    /// What burns.
    pub(crate) fuel: Fuel,
    /// How hard, 0 to a little over 1.
    pub(crate) power: f32,
}

/// A thruster's puff.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Puff {
    /// Where it starts.
    pub(crate) at: Vec3,
    /// Which way it blows.
    pub(crate) direction: Vec3,
    /// How far.
    pub(crate) length: f32,
}

/// What the oncoming air makes glow.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Glow {
    /// The hottest point.
    pub(crate) at: Vec3,
    /// The temperature there, K.
    pub(crate) temperature: f32,
    /// Where the air comes from.
    pub(crate) from: Vec3,
    /// How far from the point parts glow, m.
    pub(crate) reach: f32,
}

/// Everything the graphics card is given for one picture.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Pose {
    /// Every node's matrix.
    pub(crate) parts: Vec<Mat>,
    /// What burns.
    pub(crate) plumes: Vec<Plume>,
    /// What the air makes glow; all 0 when nothing is.
    pub(crate) glow: Glow,
    /// Puffs of the thrusters.
    pub(crate) puffs: Vec<Puff>,
    /// The camera's place.
    pub(crate) eye: Vec3,
    /// What it looks at.
    pub(crate) at: Vec3,
    /// How far apart they are.
    pub(crate) distance: f32,
    /// Which way is up on the picture.
    pub(crate) upward: Vec3,
    /// How far the camera is pulled back from the vehicle, 0 to 1.
    pub(crate) pulled: f32,
    /// The middle of this world, the vehicle's place, from the Earth's middle, m.
    pub(crate) origin: [f64; 3],
    /// Whether the vehicle says how high it is, and so where the ground is.
    pub(crate) grounded: bool,
    /// The vehicle's height above mean sea level, km.
    pub(crate) altitude: f32,
    /// How high the middle of this world, the vehicle's place, is above the
    /// ground, m.
    pub(crate) height: f64,
    /// The camera's height above mean sea level, km.
    pub(crate) eye_height: f32,
    /// The place on the Earth where up is up here: under the camera.
    pub(crate) place: Place,
    /// Where the sun is.
    pub(crate) sun: Vec3,
    /// The middle of the model's ground that is nearest, m, and how far it
    /// reaches; `None` when none is there.
    pub(crate) ground: Option<(Vec3, f32)>,
    /// All of the model's grounds, the nearest first.
    pub(crate) grounds: Vec<(Vec3, f32)>,
}

/// The matrix that puts a model at `at` (east, up, south) with the attitude
/// `turn` from body axes to north, east and down.
fn stand(turn: Turn, at: Vec3) -> Mat {
    let world = |body: Vec3| {
        let [north, east, down] = rotate(turn, body);
        [east, -down, -north]
    };
    // The model's x is the body's left, its y up, its z forward.
    frame(
        [
            world([0.0, -1.0, 0.0]),
            world([0.0, 0.0, -1.0]),
            world([1.0, 0.0, 0.0]),
        ],
        at,
    )
}

impl Pose {
    /// Works out the picture `view` of `scene`.
    pub(crate) fn new(scene: &Scene, view: &View) -> Self {
        Self::around_the_vehicle(scene, view).level_at_the_eye(view.relief.as_deref())
    }

    /// Turns everything so that up is up where the camera is, which stays above
    /// the ground `relief`.
    #[allow(clippy::cast_possible_truncation)]
    fn level_at_the_eye(mut self, relief: Option<&Relief>) -> Self {
        let (place, height, turn) = self.place.under(self.height, self.eye);
        let turned = |v: &mut Vec3| *v = direction(&turn, *v);
        for part in &mut self.parts {
            *part = mul(&turn, part);
        }
        for plume in &mut self.plumes {
            turned(&mut plume.at);
            turned(&mut plume.direction);
        }
        for puff in &mut self.puffs {
            turned(&mut puff.at);
            turned(&mut puff.direction);
        }
        for v in [
            &mut self.glow.at,
            &mut self.glow.from,
            &mut self.eye,
            &mut self.at,
            &mut self.upward,
            &mut self.sun,
        ] {
            turned(v);
        }
        for (middle, _) in self.ground.iter_mut().chain(&mut self.grounds) {
            turned(middle);
        }
        self.place = place;
        // The camera stays above the ground.
        let height = height as f32;
        let ground = relief.filter(|_| self.grounded);
        let ground = ground.map_or(0.0, |relief| relief.height(place.latitude, place.longitude));
        let lowest = ground as f32 + CLEAR;
        if self.grounded {
            self.eye[1] += (lowest - height).max(0.0);
        }
        self.eye_height = height.max(lowest) * 0.001;
        self
    }

    /// The directions to the right, up and forward on the picture.
    pub(crate) fn axes(&self) -> [Vec3; 3] {
        look(unit(sub(self.at, self.eye)), self.upward)
    }

    /// Works out the picture `view` of `scene`, level at the vehicle.
    fn around_the_vehicle(scene: &Scene, view: &View) -> Self {
        let values = Values(&view.values);
        let follow = followed(scene.follows(), &view.values, view.camera.follow.as_deref());
        let holders = holders(scene, &values);
        let middle = follow.map_or(0, |follow| holders[follow.node]);
        let parts = places(scene, &values, middle);
        let vehicle = &scene.vehicles[middle];
        let glow = glow(scene, &values, &parts);
        let mut plumes: Vec<Plume> = plasma(&glow).into_iter().collect();
        for fire in &scene.fires {
            let power = (values.number(fire.power).unwrap_or(0.0) / fire.full).min(1.2);
            let part = &parts[fire.node];
            if power > SPARK && *part != GONE {
                plumes.push(Plume {
                    at: point(part, fire.at),
                    radius: fire.radius,
                    direction: unit(direction(part, fire.direction)),
                    fuel: fire.fuel,
                    power,
                });
            }
        }
        let puffs = scene
            .jets
            .iter()
            .filter(|jet| values.on(jet.on) && parts[jet.node] != GONE)
            .map(|jet| Puff {
                at: point(&parts[jet.node], jet.at),
                direction: unit(direction(&parts[jet.node], jet.direction)),
                length: jet.length,
            })
            .collect();
        let (at, asked) = follow.map_or(([0.0; 3], 10.0), |follow| {
            aim(scene.follows(), &parts, follow, view.camera.from.as_ref())
        });
        let distance = view.camera.distance.unwrap_or(asked);
        let distance = distance.clamp(DISTANCE[0], DISTANCE[1]);
        let place = values.earth(&vehicle.place);
        let height = above_ground(vehicle, &values);
        let mut stand = Stand {
            at,
            distance,
            back: back(view.camera.heading, view.camera.height),
            upward: [0.0, 1.0, 0.0],
        };
        let highest = |path: &Flight| path.flown.highest();
        let mut pulled = view
            .path
            .as_ref()
            .map_or(0.0, |path| pulled(distance, highest(path)));
        if let Some((whole, path)) = view.camera.whole.as_ref().zip(view.path.as_ref()) {
            let far = around(whole, &path.flown, (place, height), aspect(view.size));
            stand = stand.toward(&far, whole.share);
            pulled = pulled.max(whole.share.clamp(0.0, 1.0));
        }
        let eye = add(stand.at, stand.back.map(|c| c * stand.distance));
        #[allow(clippy::cast_possible_truncation)]
        let altitude = altitude(vehicle, &values).map(|m| m as f32);
        let near = |at: Vec3| dot(sub(at, eye), sub(at, eye));
        let mut grounds: Vec<(Vec3, f32)> = scene
            .model
            .grounds
            .iter()
            .filter(|(node, _)| parts[*node] != GONE)
            .map(|(node, reach)| (point(&parts[*node], [0.0; 3]), *reach))
            .collect();
        grounds.sort_by(|a, b| near(a.0).total_cmp(&near(b.0)));
        Self {
            ground: grounds.first().copied(),
            grounds,
            glow,
            plumes,
            puffs,
            eye,
            at: stand.at,
            distance: stand.distance,
            upward: stand.upward,
            pulled,
            origin: place.raised(height),
            grounded: altitude.is_some(),
            altitude: altitude.map_or(0.0, |m| (m * 0.001).max(0.0)),
            height,
            sun: unit(scene.sun),
            eye_height: 0.0,
            place,
            parts,
        }
    }

    /// The middle of the model's ground from the Earth's middle, and how far it
    /// reaches, both km; all 0 when there is none.
    pub(crate) fn site(&self) -> [f32; 4] {
        let Some((at, reach)) = self.ground else {
            return [0.0; 4];
        };
        let [east, up, south] = self.place.axes();
        let [x, _, z] = sub(at, self.eye).map(|c| c * 0.001);
        let middle: Vec3 = std::array::from_fn(|k| up[k] * RADIUS + east[k] * x + south[k] * z);
        let long = dot(middle, middle).sqrt() / RADIUS;
        [
            middle[0] / long,
            middle[1] / long,
            middle[2] / long,
            reach * 0.001,
        ]
    }

    /// The cone that holds all fire: its start, its direction, and how far it
    /// reaches, its radius at the start and how fast it widens.
    pub(crate) fn cone(&self) -> (Vec3, Vec3, [f32; 3]) {
        let count = self.plumes.len().max(1) as f32;
        let mean = |part: fn(&Plume) -> Vec3| {
            self.plumes
                .iter()
                .fold([0.0; 3], |sum, plume| add(sum, part(plume)))
                .map(|c| c / count)
        };
        let axis = unit(mean(|plume| plume.direction));
        let middle = mean(|plume| plume.at);
        // Begin at the nozzle that is farthest back along the axis.
        let start = self
            .plumes
            .iter()
            .map(|plume| dot(sub(plume.at, middle), axis))
            .fold(0.0_f32, f32::min);
        let base = add(middle, axis.map(|c| c * start));
        let air = self.air();
        let thin = (1.0 - air) * (1.0 - air);
        let mut cone = [1.0_f32, 0.1, 0.05];
        for plume in &self.plumes {
            let off = sub(plume.at, base);
            let along = dot(off, axis);
            let aside = sub(off, axis.map(|c| c * along));
            let lean = cross(plume.direction, axis);
            let (length, wide) = match plume.fuel {
                Fuel::Hydrogen => (37.0, 0.85),
                Fuel::Plasma => (16.0, 0.35),
                Fuel::Solid | Fuel::Methane => (105.0 + 42.0 * air, 0.2 + 0.45 * thin),
            };
            cone[0] = cone[0].max(length * plume.radius.max(0.2));
            cone[1] = cone[1].max(dot(aside, aside).sqrt() + 1.5 * plume.radius);
            cone[2] = cone[2].max(wide + dot(lean, lean).sqrt());
        }
        (base, axis, cone)
    }

    /// The air's thickness over that at the ground.
    pub(crate) fn air(&self) -> f32 {
        (-self.altitude / 7.5).exp()
    }
}

/// The way back from what the camera looks at to where it stands, level where
/// that is: it looks along `heading` from `height` above, degrees.
fn back(heading: f32, height: f32) -> Vec3 {
    let heading = heading.to_radians();
    let height = height.clamp(-89.0, 89.0).to_radians();
    [
        -heading.sin() * height.cos(),
        height.sin(),
        heading.cos() * height.cos(),
    ]
}

/// The directions to the right, up and forward of a camera that looks `forward`.
fn look(forward: Vec3, upward: Vec3) -> [Vec3; 3] {
    let right = unit(cross(forward, upward));
    [right, cross(right, forward), forward]
}

/// How far the camera is pulled back, 0 to 1, that stands `distance` away, with
/// a wall so high.
fn pulled(distance: f32, highest: f32) -> f32 {
    let times = distance / highest.max(0.1);
    let part = ((times - PULLED[0]) / (PULLED[1] - PULLED[0])).clamp(0.0, 1.0);
    part * part * (3.0 - 2.0 * part)
}

/// Where the camera stands.
#[derive(Clone, Copy, Debug)]
struct Stand {
    /// What it looks at.
    at: Vec3,
    /// How far from it, m.
    distance: f32,
    /// The way from there back to the camera.
    back: Vec3,
    /// Which way is up on the picture.
    upward: Vec3,
}

impl Stand {
    /// On the way to `far`. It looks aside by as much as is in sight by then, so
    /// that the vehicle does not leave the picture before the flight is in it.
    fn toward(&self, far: &Self, share: f32) -> Self {
        let share = share.clamp(0.0, 1.0);
        let distance = self.distance * (far.distance / self.distance).powf(share);
        let whole = far.distance - self.distance;
        let aside = if whole.abs() > self.distance * 0.01 {
            (distance - self.distance) / whole
        } else {
            share
        };
        let between = |a: Vec3, b: Vec3, share: f32| -> Vec3 {
            std::array::from_fn(|k| a[k] + (b[k] - a[k]) * share)
        };
        Self {
            at: between(self.at, far.at, aside),
            distance,
            back: unit(between(self.back, far.back, share)),
            upward: unit(between(self.upward, far.upward, share)),
        }
    }
}

/// Where the camera stands to have all of `flown` in sight, in the world around
/// a place and a height there.
fn around(whole: &Whole, flown: &Flown, (place, height): (Place, f64), aspect: f32) -> Stand {
    let (middle, above) = flown.middle();
    // Its axes east, up and south.
    let there = mul(
        &place.sees(height, middle, above, 0.0),
        &about([0.0, 1.0, 0.0], 180.0),
    );
    let back = back(whole.heading, whole.height);
    let upward = [0.0, 1.0, 0.0];
    let distance = whole.distance.unwrap_or_else(|| {
        let axes = look(back.map(|c| -c), upward);
        flown.fits(axes, [tangent(aspect) * aspect, tangent(aspect)])
    });
    Stand {
        at: point(&there, [0.0; 3]),
        distance: distance.clamp(DISTANCE[0], DISTANCE[1]),
        back: direction(&there, back),
        upward: direction(&there, upward),
    }
}

/// The point the camera looks at and how far from it the scene asks it to
/// stand: those of `follow`, or on the way there `from` another.
fn aim(
    all: &[Follow],
    parts: &[Mat],
    follow: &Follow,
    from: Option<&(String, f32)>,
) -> (Vec3, f32) {
    let at = point(&parts[follow.node], follow.at);
    let way = from.and_then(|(name, share)| {
        let old = all.iter().find(|old| old.name == *name)?;
        let begin = point(&parts[old.node], old.at);
        let way = sub(at, begin);
        let near = parts[old.node] != GONE && dot(way, way) < GLIDE * GLIDE;
        near.then(|| {
            let share = share.clamp(0.0, 1.0);
            let distance = old.distance * (follow.distance / old.distance).powf(share);
            (add(begin, way.map(|c| c * share)), distance)
        })
    });
    way.unwrap_or((at, follow.distance))
}

/// What the camera follows of `all` with these values: `name`, or else the
/// last thing whose time has come.
#[must_use]
pub fn followed<'a>(
    all: &'a [Follow],
    values: &[Option<Sample>],
    name: Option<&str>,
) -> Option<&'a Follow> {
    let values = Values(values);
    name.and_then(|name| all.iter().find(|follow| follow.name == name))
        .or_else(|| {
            all.iter()
                .rev()
                .find(|follow| follow.when.is_none_or(|when| values.on(when)))
        })
        .or(all.first())
}

/// What sets a part on a path of its own.
enum Path<'a> {
    /// It is a vehicle.
    Vehicle(usize),
    /// It has left a vehicle.
    Free(&'a Free),
    /// It stands on the Earth.
    Site(&'a Site),
}

/// Whose path the node `index` begins, if any.
fn path<'a>(scene: &'a Scene, values: &Values<'_>, index: usize) -> Option<Path<'a>> {
    let on = |when: Option<usize>| when.is_none_or(|when| values.on(when));
    let vehicle = scene
        .vehicles
        .iter()
        .position(|v| v.node == Some(index) && on(v.when));
    let free = || scene.free.iter().find(|f| f.node == index && on(f.when));
    let site = || scene.sites.iter().find(|s| s.node == index);
    vehicle
        .map(Path::Vehicle)
        .or_else(|| free().map(Path::Free))
        .or_else(|| site().map(Path::Site))
}

/// The vehicle that every node goes with, or left last. What stands on the
/// Earth goes with the last vehicle that is on its own.
fn holders(scene: &Scene, values: &Values<'_>) -> Vec<usize> {
    let mut holders = vec![0; scene.model.nodes.len()];
    let last = scene
        .vehicles
        .iter()
        .rposition(|v| v.node.is_some() && v.when.is_none_or(|when| values.on(when)))
        .unwrap_or(0);
    for &index in &scene.model.order {
        holders[index] = match path(scene, values, index) {
            Some(Path::Vehicle(vehicle)) => vehicle,
            Some(Path::Free(free)) => free.of,
            Some(Path::Site(_)) => last,
            None => scene.model.nodes[index]
                .parent
                .map_or(0, |parent| holders[parent]),
        };
    }
    holders
}

impl Vehicle {
    /// How it is turned: as its values say, else as at rest.
    fn turn(&self, values: &Values<'_>) -> Turn {
        let says = Some(self.attitude).filter(|one| *one != Attitude::Level);
        says.and_then(|one| values.turn(one, self.axes))
            .unwrap_or(self.rest)
    }
}

/// How high the place of the vehicle `v` is above mean sea level, m.
fn above_ground(v: &Vehicle, values: &Values<'_>) -> f64 {
    altitude(v, values).unwrap_or(0.0) + f64::from(v.ground)
}

/// The height that the values of the vehicle `v` say, m; one that is placed in
/// metres on level ground is at 0.
fn altitude(v: &Vehicle, values: &Values<'_>) -> Option<f64> {
    let height = match (v.altitude, v.place) {
        (Some(index), _) => values.sample(index)?.exact(),
        (None, Whereabouts::Metres(_, at)) => match at.up {
            Some((index, sign)) => values.sample(index)?.exact() * f64::from(sign),
            None => 0.0,
        },
        (None, _) => return None,
    };
    height.is_finite().then_some(height)
}

/// Whether `at` is near enough to be drawn.
fn within(at: Vec3) -> bool {
    dot(at, at) < FAR * FAR
}

/// Every node's matrix in the world around the vehicle `middle`.
fn places(scene: &Scene, values: &Values<'_>, middle: usize) -> Vec<Mat> {
    let model = &scene.model;
    // From the first vehicle, or from where the metres of all begin.
    let from_first = |vehicle: usize| {
        let at = scene.vehicles[vehicle].at;
        let found = at.map_or(Some([0.0; 3]), |at| values.place(at));
        found.or((vehicle == 0).then_some([0.0; 3]))
    };
    // Where a vehicle is from the middle one.
    let offset = |vehicle: usize| {
        if vehicle == middle {
            Some([0.0; 3])
        } else {
            Some(sub(from_first(vehicle)?, from_first(middle)?))
        }
    };
    let vehicle = |index: usize| {
        let v = &scene.vehicles[index];
        let turn = v.turn(values);
        let at = offset(index).filter(|at| within(*at));
        at.map_or(GONE, |at| mul(&stand(turn, at), &shift(v.zero.map(|c| -c))))
    };
    let root = vehicle(0);
    let mut local: Vec<Mat> = model.nodes.iter().map(|node| node.local).collect();
    for t in &scene.turns {
        if let Some(value) = values.number(t.by) {
            local[t.node] = mul(&local[t.node], &about(t.axis, value * t.scale + t.offset));
        }
    }
    let mut world = vec![GONE; model.nodes.len()];
    // How each node is turned on the model at rest, for the parts that leave.
    let mut rest = vec![GONE; model.nodes.len()];
    for &index in &model.order {
        let node = &model.nodes[index];
        rest[index] = node
            .parent
            .map_or(node.local, |parent| mul(&rest[parent], &node.local));
        let Some(path) = path(scene, values, index) else {
            let parent = node.parent.map_or(&root, |parent| &world[parent]);
            world[index] = mul(parent, &local[index]);
            continue;
        };
        let stands = match path {
            Path::Vehicle(index) => vehicle(index),
            Path::Free(free) => {
                let turn = values.turn(free.attitude, scene.vehicles[free.of].axes);
                match (values.place(free.at), offset(free.of), turn) {
                    (Some(at), Some(from), Some(turn)) => stand(turn, add(at, from)),
                    _ => GONE,
                }
            }
            Path::Site(site) => {
                let v = &scene.vehicles[middle];
                values.earth(&v.place).sees(
                    above_ground(v, values),
                    site.place,
                    site.height,
                    site.heading,
                )
            }
        };
        if within(point(&stands, [0.0; 3])) {
            let mut turned = rest[index];
            turned[12..15].fill(0.0);
            world[index] = mul(&stands, &turned);
        }
    }
    world
}

/// What the air makes glow now.
fn glow(scene: &Scene, values: &Values<'_>, parts: &[Mat]) -> Glow {
    let Some(heat) = &scene.heat else {
        return Glow::default();
    };
    let part = &parts[heat.node];
    let Some(temperature) = values.number(heat.temperature).filter(|_| *part != GONE) else {
        return Glow::default();
    };
    let attack = heat.attack.and_then(|index| values.number(index));
    let (sin, cos) = attack.unwrap_or(0.0).to_radians().sin_cos();
    Glow {
        at: point(part, heat.at),
        temperature,
        from: unit(direction(part, [0.0, -sin, cos])),
        reach: heat.reach,
    }
}

/// The glowing air around what is hot enough, drawn as a fire that blows from
/// the hottest point with the air.
fn plasma(glow: &Glow) -> Option<Plume> {
    let [low, high] = PLASMA;
    let power = ((glow.temperature - low) / (high - low)).clamp(0.0, 1.0);
    (power > SPARK).then(|| Plume {
        at: add(glow.at, glow.from.map(|c| c * 0.35)),
        radius: glow.reach * 0.2,
        direction: glow.from.map(|c| -c),
        fuel: Fuel::Plasma,
        power: power * power,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::description::tests::{fleet, FLEET, TEXT};
    use crate::flown::tests::spot;
    use crate::model::tests::tiny;
    use crate::sight::Sight;
    use std::sync::Arc;

    /// The tiny scene with these values.
    fn pose(set: &[(&str, f64)]) -> Pose {
        posed(TEXT, set, None)
    }
    /// The scene `text` with these values, seen from `follow`.
    fn posed(text: &str, set: &[(&str, f64)], follow: Option<&str>) -> Pose {
        let scene = Scene::read(text, &tiny()).unwrap();
        let value = |name: &str| {
            set.iter()
                .find(|(known, _)| *known == name)
                .map(|(_, v)| Sample::steady(*v))
        };
        let view = View {
            values: scene.wanted().iter().map(|w| value(&w.channel)).collect(),
            seconds: 0.0,
            camera: Camera {
                follow: follow.map(str::to_owned),
                ..Camera::default()
            },
            path: None,
            relief: None,
            size: [100, 100],
        };
        Pose::around_the_vehicle(&scene, &view)
    }
    /// Whether two points are the same.
    fn near(a: Vec3, b: Vec3) -> bool {
        a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-4)
    }
    /// The model's nose, top and right side.
    const SIDES: [Vec3; 3] = [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [-1.0, 0.0, 0.0]];

    #[test]
    fn the_models_ground_lies_where_the_earth_has_it() {
        let mut pose = pose(&[]);
        assert!(pose.site()[3] <= 0.0, "no ground");
        pose.place = Place {
            latitude: 0.0,
            longitude: 0.0,
        };
        // 10 km north and 5 km east of a camera 80 km up.
        pose.eye = [0.0; 3];
        pose.ground = Some(([5_000.0, -80_000.0, -10_000.0], 2_600.0));
        let [x, y, z, reach] = pose.site();
        assert!((y - 5.0).abs() < 0.01 && (z - 10.0).abs() < 0.01);
        assert!((x - RADIUS).abs() < 0.02 && (reach - 2.6).abs() < 1e-6);
    }

    /// [`TEXT`], its vehicle placed and turned by `how` alone.
    fn placed(how: &str) -> String {
        TEXT.replacen("attitude = [\"a/w\", \"a/x\", \"a/y\", \"a/z\"]\n", how, 1)
            .replacen("altitude = \"a/height\"\n", "", 1)
    }

    #[test]
    fn a_vehicle_placed_in_metres_is_that_far_from_where_they_begin() {
        let how = "place = [60, 10]\nat = [\"a/x\", \"a/y\", \"a/z\"]\nattitude = \"a/yaw\"\n";
        let set = [("x", 100.0), ("y", 50.0), ("z", 2.0), ("yaw", 90.0)];
        let degree = f64::from(RADIUS) * 1_000.0_f64.to_radians();
        let far = |pose: &Pose| {
            let north = (pose.place.latitude - 60.0) * degree;
            let east = (pose.place.longitude - 10.0) * degree * 0.5;
            [north, east, pose.height]
        };
        let near = |a: [f64; 3], b: [f64; 3]| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 1e-3);
        let body = |pose: &Pose, side| direction(&pose.parts[0], side);
        // North, east and down, with a compass heading.
        let first = posed(&placed(how), &set, None);
        assert!(near(far(&first), [100.0, 50.0, -2.0]), "{:?}", far(&first));
        assert!(body(&first, SIDES[0])[0] > 0.999, "it faces east");
        assert!(first.grounded);
        // East, north and up, with a yaw to the left from east.
        let up = placed(&format!("axes = \"east-north-up\"\n{how}"));
        let second = posed(&up, &set, None);
        assert!(near(far(&second), [50.0, 100.0, 2.0]), "{:?}", far(&second));
        assert!(body(&second, SIDES[0])[2] < -0.999, "it faces north");
        // Without a value of its height it is on the ground.
        let level = placed(&how.replace(", \"a/z\"", ""));
        let level = posed(&level, &set, None);
        assert!(near(far(&level), [100.0, 50.0, 0.0]));
        // Before any data it is where they begin.
        assert!(near(far(&posed(&up, &[], None)), [0.0; 3]));
    }

    #[test]
    fn two_vehicles_placed_in_metres_have_one_beginning() {
        let first = placed("at = [\"a/x\", \"a/y\"]\n").replace("[vehicle]", "[[vehicle]]");
        let site = "[[vehicle]]\npart = \"Arm\"\nat = [\"a/n\", \"a/e\"]\n";
        // The arm hangs on the body until it is on its own.
        let text = first + site;
        let set = [("x", 10.0), ("y", 20.0), ("n", 13.0), ("e", 24.0)];
        let seen = posed(&text, &set, Some("Body"));
        let arm = Scene::read(&text, &tiny()).unwrap();
        let arm = arm.vehicles[1].node.unwrap();
        let at = |pose: &Pose| point(&pose.parts[arm], [0.0; 3]);
        assert!(near(at(&seen), [4.0, 0.0, -3.0]), "{:?}", at(&seen));
        // Followed, it is the middle, and the place is its own.
        let own = posed(&text, &set, Some("Arm"));
        assert!(near(at(&own), [0.0; 3]) && own.place != seen.place);
    }

    #[test]
    fn a_height_that_is_no_number_leaves_the_vehicle_on_the_ground() {
        let ground = pose(&[("height", 0.0)]);
        assert!(pose(&[("height", 5.0)]).height > ground.height);
        for height in [f64::NAN, f64::INFINITY] {
            let lost = pose(&[("height", height)]);
            assert_eq!(lost.height.to_bits(), ground.height.to_bits());
        }
    }

    #[test]
    fn the_camera_glides_to_what_it_follows_next_and_keeps_a_distance_it_was_given() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let [first, last] = scene.follows() else {
            panic!("two things to follow");
        };
        let seen = |follow: &Follow, share: Option<f32>, distance| {
            let view = View {
                values: vec![None; scene.wanted().len()],
                seconds: 0.0,
                camera: Camera {
                    follow: Some(follow.name.clone()),
                    from: share.map(|share| (first.name.clone(), share)),
                    distance,
                    ..Camera::default()
                },
                path: None,
                relief: None,
                size: [100, 100],
            };
            Pose::around_the_vehicle(&scene, &view)
        };
        let (begin, end) = (seen(first, None, None), seen(last, None, None));
        assert!((begin.distance - end.distance).abs() > 1.0, "they differ");
        for (share, want) in [(0.0, &begin), (1.0, &end)] {
            let on_the_way = seen(last, Some(share), None);
            assert!(near(on_the_way.at, want.at));
            assert!((on_the_way.distance - want.distance).abs() < 1e-3);
        }
        for follow in [first, last] {
            assert!((seen(follow, None, Some(7.0)).distance - 7.0).abs() < 1e-6);
        }
    }

    #[test]
    fn an_attitude_turns_the_model_against_the_horizon() {
        let (north, east, up) = ([0.0, 0.0, -1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
        let south = north.map(|c: f32| -c);
        let half = std::f64::consts::FRAC_1_SQRT_2;
        for (turn, want) in [
            ([1.0, 0.0, 0.0, 0.0], [north, up, east]),
            ([half, 0.0, half, 0.0], [up, south, east]),
            ([half, 0.0, 0.0, half], [east, up, south]),
        ] {
            let names = ["w", "x", "y", "z"];
            let set: Vec<_> = names.into_iter().zip(turn).collect();
            let p = pose(&set);
            for (side, want) in SIDES.into_iter().zip(want) {
                assert!(
                    near(direction(&p.parts[1], side), want),
                    "{turn:?} {side:?}"
                );
            }
        }
    }

    #[test]
    fn a_part_turns_then_leaves_for_its_own_place() {
        let p = pose(&[("angle", 90.0)]);
        assert!(near(
            direction(&p.parts[0], SIDES[1]),
            direction(&p.parts[1], SIDES[0])
        ));
        let gone = [("gone", 1.0), ("n", 10.0), ("e", 20.0), ("d", 30.0)];
        let p = pose(&gone);
        assert!(near(point(&p.parts[0], [0.0; 3]), [20.0, -30.0, -10.0]));
        assert!(near(p.at, [20.0, -30.0, -10.0]), "the camera goes along");
        let lost = pose(&gone[..2]).parts[0] == GONE;
        assert!(lost, "no place, no picture");
    }

    #[test]
    fn the_world_stands_around_the_vehicle_that_is_followed() {
        let text = fleet(FLEET);
        let origin = |p: &Pose, part: usize| point(&p.parts[part], [0.0; 3]);
        let mut set = vec![("n", 1_000.0), ("e", 200.0), ("d", -30.0)];
        set.extend([("height", 500.0), ("height2", 530.0)]);
        // Before it leaves, the arm is where the model has it.
        let p = posed(&text, &set, Some("Arm"));
        assert!(near(origin(&p, 0), [0.0, 2.0, 0.0]) && near(origin(&p, 1), [0.0; 3]));
        set.push(("gone", 1.0));
        let there = [200.0, 30.0, -1_000.0];
        let p = posed(&text, &set, Some("Arm"));
        assert!(near(origin(&p, 0), [0.0; 3]) && near(origin(&p, 1), there.map(|c| -c)));
        assert!((p.altitude - 0.53).abs() < 1e-6, "its own height");
        let p = posed(&text, &set, Some("Body"));
        assert!(near(origin(&p, 1), [0.0; 3]) && near(origin(&p, 0), there));
        // Too far away for the same horizon.
        set[0].1 = 200_000.0;
        let parts = posed(&text, &set, Some("Arm")).parts;
        assert!(parts[1] == GONE && parts[0] != GONE);
    }

    #[test]
    fn a_part_leaves_the_vehicle_it_was_on() {
        let mut set = vec![("n", 1_000.0), ("e", 200.0), ("d", -30.0), ("gone", 1.0)];
        set.extend([("off", 1.0), ("n2", 1.0), ("e2", 2.0), ("d2", 3.0)]);
        for follow in ["Arm", "Body"] {
            let p = posed(&fleet(FLEET), &set, Some(follow));
            let apart = sub(point(&p.parts[1], [0.0; 3]), point(&p.parts[0], [0.0; 3]));
            assert!(near(apart, [2.0, -3.0, -1.0]), "{follow} {apart:?}");
        }
    }

    #[test]
    fn a_site_stands_on_the_earth_below_the_vehicle() {
        // The first vehicle's place is where the format puts one without.
        let site = "[[site]]\npart = \"Body\"\nplace = [47.0, 2.5]\nheading = 90\nheight = 4\n";
        let body = |height| posed(&fleet(site), &[("height", height)], None).parts[1];
        let near_enough = |a: Vec3, b: Vec3| a.iter().zip(b).all(|(a, b)| (a - b).abs() < 0.01);
        let low = body(100.0);
        assert!(near_enough(point(&low, [0.0; 3]), [0.0, -96.0, 0.0]));
        assert!(
            near(direction(&low, SIDES[0]), [1.0, 0.0, 0.0]),
            "it faces east"
        );
        assert!(body(200_000.0) == GONE, "out of sight");
    }

    #[test]
    fn hot_air_glows_around_what_it_heats() {
        let hot = |kelvin| {
            let set = [("hot", kelvin), ("attack", 90.0)];
            posed(&fleet(FLEET), &set, None)
        };
        let p = hot(1_900.0);
        // Level and facing north: at 90 degrees the air comes from below.
        assert!(near(p.glow.at, [0.0, 0.0, -3.0]) && near(p.glow.from, [0.0, -1.0, 0.0]));
        assert_eq!(p.plumes[0].fuel, Fuel::Plasma);
        assert!((p.plumes[0].power - 1.0).abs() < 1e-6);
        let p = hot(1_000.0);
        assert!(
            p.plumes.is_empty() && p.glow.temperature > 999.0,
            "only the part glows"
        );
        assert_eq!(pose(&[]).glow, Glow::default());
    }

    #[test]
    fn from_far_away_up_is_up_where_the_camera_is() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let seen = |distance: f32| {
            let view = View {
                values: vec![None; scene.wanted().len()],
                seconds: 0.0,
                camera: Camera {
                    heading: 0.0,
                    height: 0.0,
                    distance: Some(distance),
                    ..Camera::default()
                },
                path: None,
                relief: None,
                size: [100, 100],
            };
            Pose::new(&scene, &view)
        };
        // As far south as the Earth's middle is deep: 45 degrees around.
        let far = seen(RADIUS * 1_000.0);
        assert!((far.place.latitude - 2.0).abs() < 0.01, "{:?}", far.place);
        assert!((far.eye_height - RADIUS * (2.0_f32.sqrt() - 1.0)).abs() < 1.0);
        let down = unit(sub(far.at, far.eye));
        assert!((down[1] + std::f32::consts::FRAC_1_SQRT_2).abs() < 1e-3);
        let long = |v: Vec3| dot(v, v).sqrt();
        assert!((long(sub(far.at, far.eye)) / far.distance - 1.0).abs() < 1e-6);
        // Close by nothing changes that one could see.
        let near_by = seen(20.0);
        assert!(near(near_by.sun, unit(scene.sun)));
        assert!((near_by.place.latitude - 47.0).abs() < 1e-3);
    }

    #[test]
    fn the_camera_goes_back_until_the_whole_flight_is_in_sight() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        // The scene's vehicle stands at 47 N 2.5 E, where the flight began.
        let line = vec![spot(47.0, 2.5, 0.0, 0.0), spot(47.0, 12.5, 3e5, 500.0)];
        let flown = Arc::new(Flown::new(&[line.into()], None, None).unwrap());
        let seen = |share: f32| {
            let whole = Whole {
                share,
                heading: flown.side(),
                height: 25.0,
                distance: None,
            };
            let view = View {
                values: vec![None; scene.wanted().len()],
                seconds: 0.0,
                camera: Camera {
                    whole: Some(whole),
                    ..Camera::default()
                },
                path: Some(Flight {
                    flown: Arc::clone(&flown),
                    now: 0.0,
                    every: 0.0,
                    edge: [0; 3],
                    scale: 1.0,
                }),
                relief: None,
                size: [200, 100],
            };
            let pose = Pose::new(&scene, &view);
            (Sight::of(&pose, view.size), pose)
        };
        let (sight, pose) = seen(1.0);
        let mut across = Vec::new();
        for spot in flown.spots().flatten() {
            for up in [0.0, spot.altitude] {
                let [x, y] = sight.point(spot.latitude, spot.longitude, up).unwrap();
                assert!((0.05..0.95).contains(&x) && (0.05..0.95).contains(&y));
                across.push(x);
            }
        }
        assert!(across[0] < 0.2 && across[across.len() - 1] > 0.8);
        assert!((pose.pulled - 1.0).abs() < 1e-6);
        // On the way the vehicle stays in the picture.
        let mut last = 0.0;
        for step in 0..=20_u8 {
            let (sight, pose) = seen(f32::from(step) / 20.0);
            let [x, y] = sight.point(47.0, 2.5, 0.0).unwrap();
            assert!(
                (0.0..1.0).contains(&x) && (0.0..1.0).contains(&y),
                "{step}: {x} {y}"
            );
            assert!(pose.distance > last);
            last = pose.distance;
        }
    }

    #[test]
    fn the_wall_shows_when_the_camera_is_pulled_back_from_the_vehicle() {
        for (distance, highest, want) in [
            (100.0, 400_000.0, 0.0),
            (200_000.0, 400_000.0, 1.0),
            (1.0, 100.0, 0.0),
            (40.0, 100.0, 1.0),
            (5.0, 0.0, 1.0),
        ] {
            let shown = pulled(distance, highest);
            assert!((shown - want).abs() < 1e-6, "{distance} m: {shown}");
        }
    }

    #[test]
    fn the_camera_stays_above_the_ground() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let from = |height: f64| {
            let height =
                |w: &crate::Wanted| (w.channel == "height").then(|| Sample::steady(height));
            let view = View {
                values: scene.wanted().iter().map(height).collect(),
                seconds: 0.0,
                camera: Camera {
                    height: -80.0,
                    distance: Some(500.0),
                    ..Camera::default()
                },
                path: None,
                relief: None,
                size: [100, 100],
            };
            let pose = Pose::new(&scene, &view);
            (pose.eye_height * 1_000.0, pose.eye[1])
        };
        let (height, eye) = from(2.0);
        assert!((height - CLEAR).abs() < 1e-3 && (eye - (CLEAR - 2.0)).abs() < 0.01);
        assert!(from(1e6).1 < CLEAR - 2.0, "far above, it may look up");
    }

    #[test]
    fn fire_and_jets_follow_their_values() {
        let p = pose(&[("pressure", 50.0), ("jet", 1.0)]);
        assert!((p.plumes[0].power - 0.5).abs() < 1e-6);
        assert_eq!(p.puffs.len(), 1);
        let p = pose(&[("pressure", 0.0), ("jet", 0.0)]);
        assert!(p.plumes.is_empty() && p.puffs.is_empty());
        assert!(pose(&[]).plumes.is_empty(), "no data, no fire");
    }
}
