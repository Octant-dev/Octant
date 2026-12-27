//! # Scene File
//!
//! Reads a scene file: which value moves which part of a 3D model.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/description.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Scene`] | struct | the file and its model, checked against each other |
//! | [`Scene::open`], [`Scene::read`] | fn | reads the file and the model beside it; or from memory |
//! | [`Scene::wanted`] | fn | the values the scene needs, in the order a picture is given them |
//! | [`Scene::follows`] | fn | what the camera may follow |
//! | [`Scene::veil`] | fn | what is said while the data jumps |
//! | [`Scene::compare`] | fn | the values two flights are compared by |
//! | [`Wanted`], [`Follow`], [`Veil`] | struct | a value's device and channel; something to follow; a jump in the data |
//!
//! The format is described in `docs/SCENE-FORMAT.md`.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::earth::{Metres, Place, Whereabouts, DEFAULT_PLACE};
use crate::format::{
    RawAt, RawAttitude, RawFire, RawFollow, RawFree, RawHeat, RawJet, RawPlace, RawScene, RawSite,
    RawTurn, RawVehicle,
};
use crate::math::{Turn, Vec3};
use crate::model::Model;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::path::Path;

/// Most bytes of a scene file.
const MAX_TEXT: u64 = 1 << 20;
/// Most bytes of a model.
const MAX_MODEL: u64 = 256 << 20;
/// Most values one scene may want.
const MAX_WANTED: usize = 1_024;
/// Most values that two flights are compared by.
const MAX_COMPARED: usize = 32;
/// Most parts a reason lists.
const MAX_NAMES: usize = 12;
/// Most fires a scene may have.
pub(crate) const MAX_FIRES: usize = 16;
/// Most jets a scene may have.
pub(crate) const MAX_JETS: usize = 64;

/// A value the scene needs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wanted {
    /// The name of the device file its source is read with.
    pub device: String,
    /// The channel's name.
    pub channel: String,
    /// What the scene takes its number for.
    pub kind: Kind,
    /// What stands in for it in data that does not have that channel.
    pub or: Option<Box<Wanted>>,
}

/// What a scene takes a number for. One in another unit is to be given to it in
/// this one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    /// The number as it is.
    #[default]
    Plain,
    /// Degrees.
    Angle,
    /// Metres.
    Length,
}

/// Which way the axes of a vehicle's place and attitude point.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Axes {
    /// North, east and down; the body's are nose, right and down. So have it
    /// aircraft and ships.
    #[default]
    NorthEastDown,
    /// East, north and up; the body's are nose, left and up. So have it robots
    /// and cars.
    EastNorthUp,
}

/// The values that say how something is turned.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Attitude {
    /// None: it stands level, its nose north.
    Level,
    /// The yaw alone.
    Heading(usize),
    /// Roll, pitch and yaw.
    Angles([usize; 3]),
    /// w, x, y, z.
    Quaternion([usize; 4]),
}

impl Attitude {
    /// One of the values, if there are any.
    fn first(self) -> Option<usize> {
        match self {
            Self::Level => None,
            Self::Heading(yaw) => Some(yaw),
            Self::Angles([roll, ..]) => Some(roll),
            Self::Quaternion([w, ..]) => Some(w),
        }
    }
}

impl Wanted {
    /// Returns this value and those that may stand in for it, in their order.
    pub fn ways(&self) -> impl Iterator<Item = &Self> {
        std::iter::successors(Some(self), |way| way.or.as_deref())
    }
}

/// Something the camera may follow.
#[derive(Clone, Debug, PartialEq)]
pub struct Follow {
    /// What it is called.
    pub name: String,
    /// The camera's distance to begin with, m.
    pub distance: f32,
    /// The part.
    pub(crate) node: usize,
    /// The point on the part.
    pub(crate) at: Vec3,
    /// Follow this from when the value is on; `None` from the start.
    pub(crate) when: Option<usize>,
}

/// What a scene says of a vehicle that travels, for the path it has flown.
#[derive(Clone, Debug, PartialEq)]
pub struct Craft {
    /// The part it is; `None` is the whole model.
    pub part: Option<String>,
    /// Its latitude and its longitude, by their places among the wanted; or how
    /// far north and east of a point it is.
    pub place: [usize; 2],
    /// The point, for a place in metres.
    pub metres: Option<Origin>,
    /// A value that comes from a device on it: the first of its attitude, or of
    /// its place.
    pub on_board: usize,
    /// It is on its own while this value is on; `None` always.
    pub when: Option<usize>,
    /// How far its place is above mean sea level at a height of 0, m.
    pub ground: f64,
    /// The values that say how hard its engines burn, each with that at full.
    pub burns: Vec<(usize, f64)>,
    /// The state whose changes are marked on the path.
    pub phase: Option<usize>,
}

/// Where the metres of a place begin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Origin {
    /// Its latitude and longitude, degrees.
    pub place: [f64; 2],
    /// Whether that is a place the scene chose: at the one of a scene that says
    /// none, the hills there are not its own.
    pub known: bool,
    /// Degrees of latitude for a metre north, and of longitude for one east.
    pub metre: [f64; 2],
    /// The value that says how high it is, and 1 if it counts up or -1 if down.
    pub up: Option<(usize, f64)>,
}

/// A jump in the data that the picture is darkened for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Veil {
    /// The value, by its place among the wanted: dark while it is not 0.
    pub by: usize,
    /// What is said, with the value in place of `{}`.
    pub text: String,
}

/// A turn of a part by a value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Turned {
    /// The part.
    pub(crate) node: usize,
    /// The part's own axis it turns about.
    pub(crate) axis: Vec3,
    /// The value.
    pub(crate) by: usize,
    /// Degrees for each unit of the value.
    pub(crate) scale: f32,
    /// Degrees at a value of 0.
    pub(crate) offset: f32,
}

/// Something that moves by itself: the whole model, or a part that goes its own way.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Vehicle {
    /// The part; `None` is the whole model.
    pub(crate) node: Option<usize>,
    /// It is on its own while this value is on; `None` always.
    pub(crate) when: Option<usize>,
    /// Its place in metres: from the first vehicle, or from the same point as
    /// that when it has one too.
    pub(crate) at: Option<Metres>,
    /// Which way its axes point.
    pub(crate) axes: Axes,
    /// Its attitude.
    pub(crate) attitude: Attitude,
    /// The attitude before any data.
    pub(crate) rest: Turn,
    /// Its height, m.
    pub(crate) altitude: Option<usize>,
    /// Where on the Earth it is.
    pub(crate) place: Whereabouts,
    /// How far its place is above mean sea level at a height of 0, m.
    pub(crate) ground: f32,
    /// The point whose place the vehicle's place is, on its part or the model.
    pub(crate) zero: Vec3,
    /// The state that says how far its flight is.
    pub(crate) phase: Option<usize>,
}

/// A part that stands on the Earth.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Site {
    /// The part.
    pub(crate) node: usize,
    /// Where.
    pub(crate) place: Place,
    /// The way its nose points, degrees from north.
    pub(crate) heading: f64,
    /// How far its origin is above mean sea level, m.
    pub(crate) height: f64,
}

/// What the oncoming air heats.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Heated {
    /// The part with the hottest point.
    pub(crate) node: usize,
    /// That point on it.
    pub(crate) at: Vec3,
    /// The value of the temperature there, K.
    pub(crate) temperature: usize,
    /// The value of the angle of attack, degrees.
    pub(crate) attack: Option<usize>,
    /// How far from the point parts glow, m.
    pub(crate) reach: f32,
}

/// A part with a path of its own.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Free {
    /// The part.
    pub(crate) node: usize,
    /// It is free when this value is on; `None` always.
    pub(crate) when: Option<usize>,
    /// The vehicle its place is measured from.
    pub(crate) of: usize,
    /// Its place from that vehicle.
    pub(crate) at: Metres,
    /// Its attitude, in the axes of that vehicle.
    pub(crate) attitude: Attitude,
}

/// What burns.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub(crate) enum Fuel {
    /// Solid propellant: bright, with thick smoke.
    Solid,
    /// Methane or another fuel with carbon: blue with shock diamonds.
    #[default]
    Methane,
    /// Hydrogen: almost clear.
    Hydrogen,
    /// Air that glows around what comes back from space; no engine burns it.
    #[serde(skip)]
    Plasma,
}

/// An engine's fire.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Fire {
    /// The part it leaves.
    pub(crate) node: usize,
    /// Where on the part.
    pub(crate) at: Vec3,
    /// Which way, on the part.
    pub(crate) direction: Vec3,
    /// The nozzle's radius at its end, m.
    pub(crate) radius: f32,
    /// What burns.
    pub(crate) fuel: Fuel,
    /// The value that says how hard.
    pub(crate) power: usize,
    /// The value at full power.
    pub(crate) full: f32,
}

/// A small thruster's puff.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Jet {
    /// The part it sits on.
    pub(crate) node: usize,
    /// Where on the part.
    pub(crate) at: Vec3,
    /// Which way it blows.
    pub(crate) direction: Vec3,
    /// How far, m.
    pub(crate) length: f32,
    /// The value that says it is on.
    pub(crate) on: usize,
}

/// A scene file and its model.
#[derive(Debug)]
pub struct Scene {
    /// What the scene is called.
    pub name: String,
    /// The model.
    pub(crate) model: Model,
    /// The values, each once.
    wanted: Vec<Wanted>,
    /// The vehicles that travel.
    crafts: Vec<Craft>,
    /// What moves by itself; the first is the whole model.
    pub(crate) vehicles: Vec<Vehicle>,
    /// Where the sun stands: east, up, south.
    pub(crate) sun: Vec3,
    /// Parts that turn.
    pub(crate) turns: Vec<Turned>,
    /// Parts that leave.
    pub(crate) free: Vec<Free>,
    /// Parts that stand on the Earth.
    pub(crate) sites: Vec<Site>,
    /// What the air makes glow.
    pub(crate) heat: Option<Heated>,
    /// Engines.
    pub(crate) fires: Vec<Fire>,
    /// Thrusters.
    pub(crate) jets: Vec<Jet>,
    /// What the camera may follow.
    follows: Vec<Follow>,
    /// What is said while the data jumps.
    veil: Option<Veil>,
    /// What two flights are compared by.
    compare: Vec<Wanted>,
}

/// Finds parts and values by name while a file is read.
struct Names<'a> {
    /// The model.
    model: &'a Model,
    /// Short names of the devices.
    devices: &'a BTreeMap<String, String>,
    /// The values so far.
    wanted: Vec<Wanted>,
}

impl Names<'_> {
    /// The part called `name`.
    fn part(&self, name: &str) -> Result<usize, String> {
        self.model
            .nodes
            .iter()
            .position(|node| node.name == name)
            .ok_or_else(|| {
                let all = self.model.nodes.iter().map(|node| node.name.as_str());
                let mut names: Vec<_> = all.filter(|name| !name.is_empty()).collect();
                names.sort_unstable();
                let more = if names.len() > MAX_NAMES { ", …" } else { "" };
                names.truncate(MAX_NAMES);
                format!(
                    "the model has no part called \"{name}\"; it has {}{more}",
                    names.join(", ")
                )
            })
    }
    /// The value written `device/channel`, or that and what stands in for it.
    fn wanted(&self, text: &str) -> Result<Wanted, String> {
        let (first, rest) = match text.split_once(" or ") {
            Some((first, rest)) => (first.trim(), Some(rest)),
            None => (text.trim(), None),
        };
        let (device, channel) = first
            .split_once('/')
            .ok_or_else(|| format!("\"{first}\" is not written device/channel"))?;
        let device = self
            .devices
            .get(device)
            .ok_or_else(|| format!("[devices] has no \"{device}\""))?;
        Ok(Wanted {
            device: device.clone(),
            channel: channel.to_owned(),
            kind: Kind::Plain,
            or: rest
                .map(|rest| self.wanted(rest).map(Box::new))
                .transpose()?,
        })
    }
    /// The place among the values wanted of the one that `text` says.
    fn value(&mut self, text: &str) -> Result<usize, String> {
        self.value_of(Kind::Plain, text)
    }
    /// The same, of a `kind`.
    fn value_of(&mut self, kind: Kind, text: &str) -> Result<usize, String> {
        let mut value = self.wanted(text)?;
        let mut way = Some(&mut value);
        while let Some(one) = way {
            one.kind = kind;
            way = one.or.as_deref_mut();
        }
        if let Some(known) = self.wanted.iter().position(|w| *w == value) {
            return Ok(known);
        }
        if self.wanted.len() == MAX_WANTED {
            return Err(format!("it wants more than {MAX_WANTED} values"));
        }
        self.wanted.push(value);
        Ok(self.wanted.len() - 1)
    }
    /// The value, if one is written.
    fn maybe(&mut self, text: Option<&String>) -> Result<Option<usize>, String> {
        text.map(|text| self.value(text)).transpose()
    }
    /// Several values of a `kind`.
    fn values<const N: usize>(
        &mut self,
        kind: Kind,
        texts: &[String; N],
    ) -> Result<[usize; N], String> {
        let mut found = [0; N];
        for (slot, text) in found.iter_mut().zip(texts) {
            *slot = self.value_of(kind, text)?;
        }
        Ok(found)
    }
    /// A place in metres.
    fn metres(&mut self, axes: Axes, raw: &RawAt) -> Result<Metres, String> {
        let (first, second, third) = match raw {
            RawAt::Level(two) => {
                let [first, second] = self.values(Kind::Length, two)?;
                (first, second, None)
            }
            RawAt::Full(three) => {
                let [first, second, third] = self.values(Kind::Length, three)?;
                (first, second, Some(third))
            }
        };
        Ok(match axes {
            Axes::NorthEastDown => Metres {
                north: first,
                east: second,
                up: third.map(|down| (down, -1.0)),
            },
            Axes::EastNorthUp => Metres {
                north: second,
                east: first,
                up: third.map(|up| (up, 1.0)),
            },
        })
    }
    /// How something is turned.
    fn attitude(&mut self, raw: Option<&RawAttitude>) -> Result<Attitude, String> {
        Ok(match raw {
            None => Attitude::Level,
            Some(RawAttitude::Heading(yaw)) => Attitude::Heading(self.value_of(Kind::Angle, yaw)?),
            Some(RawAttitude::Angles(angles)) => {
                Attitude::Angles(self.values(Kind::Angle, angles)?)
            }
            Some(RawAttitude::Quaternion(parts)) => {
                Attitude::Quaternion(self.values(Kind::Plain, parts)?)
            }
        })
    }

    /// The values two flights are compared by: those written, else the height and
    /// the phase of each of the `vehicles`. A picture does not need them.
    fn compare(&self, raw: &[String], vehicles: &[Vehicle]) -> Result<Vec<Wanted>, String> {
        if raw.len() > MAX_COMPARED {
            return Err(format!("it compares more than {MAX_COMPARED} values"));
        }
        if !raw.is_empty() {
            return raw.iter().map(|text| self.wanted(text)).collect();
        }
        let own = vehicles.iter().flat_map(|one| [one.altitude, one.phase]);
        let own = own.flatten().filter_map(|index| self.wanted.get(index));
        // Plotted as they are.
        let plain = |value: &Wanted| Wanted {
            kind: Kind::Plain,
            ..value.clone()
        };
        Ok(own.map(plain).collect())
    }

    /// What moves by itself.
    fn vehicles(&mut self, raw: &[RawVehicle]) -> Result<Vec<Vehicle>, String> {
        // Where the metres of all begin, when the first is placed by them.
        let origin = match raw.first() {
            Some(first) if first.at.is_some() => match &first.place {
                None => Some(DEFAULT_PLACE),
                Some(RawPlace::Fixed(place)) => Some(earthly(*place)?),
                Some(RawPlace::Values(_)) => {
                    return Err("a [vehicle] has its place either in metres (\"at\") or as two values of a latitude and a longitude".to_owned());
                }
            },
            _ => None,
        };
        raw.iter()
            .enumerate()
            .map(|(k, v)| {
                if (k > 0) != v.part.is_some() || (k > 0 && v.at.is_none()) {
                    return Err("the first [[vehicle]] is the whole model; every other needs \"part\" and \"at\"".to_owned());
                }
                let at = v.at.as_ref().map(|at| self.metres(v.axes, at)).transpose()?;
                check("a vehicle's rest or ground", &[v.rest[0], v.rest[1], v.rest[2], v.rest[3], v.ground], false)?;
                check("a vehicle's zero or sun", &[v.zero, v.sun].concat(), false)?;
                Ok(Vehicle {
                    node: v.part.as_ref().map(|part| self.part(part)).transpose()?,
                    when: self.maybe(v.when.as_ref())?,
                    at,
                    axes: v.axes,
                    attitude: self.attitude(v.attitude.as_ref())?,
                    rest: v.rest,
                    altitude: v
                        .altitude
                        .as_ref()
                        .map(|text| self.value_of(Kind::Length, text))
                        .transpose()?,
                    place: match (origin.zip(at), &v.place) {
                        (Some((origin, at)), _) => Whereabouts::Metres(origin, at),
                        (None, None) => Whereabouts::Fixed(DEFAULT_PLACE),
                        (None, Some(RawPlace::Values(values))) => {
                            Whereabouts::Values(self.values(Kind::Angle, values)?)
                        }
                        (None, Some(RawPlace::Fixed(place))) => {
                            Whereabouts::Fixed(earthly(*place)?)
                        }
                    },
                    ground: v.ground,
                    zero: v.zero,
                    phase: self.maybe(v.phase.as_ref())?,
                })
            })
            .collect()
    }
    /// The parts that stand on the Earth.
    fn sites(&mut self, raw: &[RawSite], vehicles: &[Vehicle]) -> Result<Vec<Site>, String> {
        let begins = vehicles.first().and_then(|first| match first.place {
            Whereabouts::Fixed(place) | Whereabouts::Metres(place, _) => Some(place),
            Whereabouts::Values(_) => None,
        });
        raw.iter()
            .map(|s| {
                if !(s.heading.is_finite() && s.height.abs() < 1e5) {
                    return Err("a [[site]]'s heading or height cannot be used".to_owned());
                }
                Ok(Site {
                    node: self.part(&s.part)?,
                    place: match s.place {
                        Some(place) => earthly(place)?,
                        None => begins.ok_or_else(|| {
                            "a [[site]] beside a vehicle that travels by latitude and longitude needs its \"place\"".to_owned()
                        })?,
                    },
                    heading: s.heading,
                    height: s.height,
                })
            })
            .collect()
    }
    /// What the air makes glow.
    fn heat(&mut self, raw: &RawHeat) -> Result<Heated, String> {
        check("[heat]'s reach", &[raw.reach], true)?;
        check("[heat]'s place", &raw.at, false)?;
        Ok(Heated {
            node: self.part(&raw.part)?,
            at: raw.at,
            temperature: self.value(&raw.temperature)?,
            attack: self.maybe(raw.attack.as_ref())?,
            reach: raw.reach,
        })
    }

    /// The parts that turn.
    fn turns(&mut self, raw: &[RawTurn]) -> Result<Vec<Turned>, String> {
        raw.iter()
            .map(|t| {
                check("a [[turn]]", &[t.scale, t.offset], false)?;
                check("a [[turn]]'s axis", &t.axis, false)?;
                Ok(Turned {
                    node: self.part(&t.part)?,
                    axis: t.axis,
                    by: self.value(&t.by)?,
                    scale: t.scale,
                    offset: t.offset,
                })
            })
            .collect()
    }
    /// The parts that leave.
    fn free(&mut self, raw: &[RawFree], vehicles: &[Vehicle]) -> Result<Vec<Free>, String> {
        raw.iter()
            .map(|f| {
                let of = match &f.of {
                    None => 0,
                    Some(name) => {
                        let node = Some(self.part(name)?);
                        vehicles
                            .iter()
                            .position(|vehicle| vehicle.node == node)
                            .ok_or_else(|| format!("no [[vehicle]] is the part \"{name}\""))?
                    }
                };
                let axes = vehicles.get(of).map_or_else(Axes::default, |one| one.axes);
                Ok(Free {
                    node: self.part(&f.part)?,
                    of,
                    when: self.maybe(f.when.as_ref())?,
                    at: self.metres(axes, &RawAt::Full(f.at.clone()))?,
                    attitude: self.attitude(f.attitude.as_ref())?,
                })
            })
            .collect()
    }
    /// The engines.
    fn fires(&mut self, raw: &[RawFire]) -> Result<Vec<Fire>, String> {
        raw.iter()
            .map(|f| {
                check("a [[fire]]'s radius or full", &[f.radius, f.full], true)?;
                check("a [[fire]]'s place", &[f.at, f.direction].concat(), false)?;
                Ok(Fire {
                    node: self.part(&f.part)?,
                    at: f.at,
                    direction: f.direction,
                    radius: f.radius,
                    fuel: f.fuel,
                    power: self.value(&f.power)?,
                    full: f.full,
                })
            })
            .collect()
    }
    /// The thrusters.
    fn jets(&mut self, raw: &[RawJet]) -> Result<Vec<Jet>, String> {
        raw.iter()
            .map(|j| {
                check("a [[jet]]'s length", &[j.length], true)?;
                check("a [[jet]]'s place", &[j.at, j.direction].concat(), false)?;
                Ok(Jet {
                    node: self.part(&j.part)?,
                    at: j.at,
                    direction: j.direction,
                    length: j.length,
                    on: self.value(&j.on)?,
                })
            })
            .collect()
    }
    /// What the camera may follow.
    fn follows(&mut self, raw: &[RawFollow]) -> Result<Vec<Follow>, String> {
        raw.iter()
            .map(|f| {
                check("a [[follow]]'s distance", &[f.distance], true)?;
                check("a [[follow]]'s place", &f.at, false)?;
                Ok(Follow {
                    name: f.name.clone(),
                    distance: f.distance,
                    node: self.part(&f.part)?,
                    at: f.at,
                    when: self.maybe(f.when.as_ref())?,
                })
            })
            .collect()
    }
}

/// A latitude and a longitude, checked.
fn earthly([latitude, longitude]: [f64; 2]) -> Result<Place, String> {
    if latitude.abs() <= 90.0 && longitude.abs() <= 360.0 {
        Ok(Place {
            latitude,
            longitude,
        })
    } else {
        Err("a place is a latitude and a longitude, degrees".to_owned())
    }
}

/// Refuses a number that is not finite, or not above 0 when it must be.
fn check(what: &str, numbers: &[f32], positive: bool) -> Result<(), String> {
    if numbers
        .iter()
        .all(|n| n.is_finite() && n.abs() < 1e9 && (!positive || *n > 0.0))
    {
        Ok(())
    } else {
        Err(format!("{what} is not a number that can be used"))
    }
}

/// Reads a file of at most `most` bytes.
fn bytes(path: &Path, most: u64) -> Result<Vec<u8>, String> {
    let told = |error: std::io::Error| format!("{} cannot be read: {error}", path.display());
    if std::fs::metadata(path).map_err(told)?.len() > most {
        return Err(format!("{} is too large", path.display()));
    }
    std::fs::read(path).map_err(told)
}

/// What the `vehicles` that travel say for their paths. A fire is an engine of
/// the vehicle its part belongs to, or left last.
fn crafts(model: &Model, vehicles: &[Vehicle], free: &[Free], fires: &[Fire]) -> Vec<Craft> {
    let mut holders = vec![0; model.nodes.len()];
    for &node in &model.order {
        let own = vehicles.iter().position(|v| v.node == Some(node));
        let left = || free.iter().find(|f| f.node == node).map(|f| f.of);
        let on = || model.nodes[node].parent.map(|parent| holders[parent]);
        holders[node] = own.or_else(left).or_else(on).unwrap_or(0);
    }
    let craft = |(number, vehicle): (usize, &Vehicle)| {
        let (place, metres) = match vehicle.place {
            Whereabouts::Fixed(_) => return None,
            Whereabouts::Values(place) => (place, None),
            Whereabouts::Metres(origin, at) => {
                let own = vehicle.altitude.map(|index| (index, 1.0));
                let up = own.or(at.up.map(|(index, sign)| (index, f64::from(sign))));
                let origin = Origin {
                    place: [origin.latitude, origin.longitude],
                    known: origin != DEFAULT_PLACE,
                    metre: origin.metre(),
                    up,
                };
                ([at.north, at.east], Some(origin))
            }
        };
        let mut burns: Vec<(usize, f64)> = Vec::new();
        for fire in fires.iter().filter(|fire| holders[fire.node] == number) {
            // Engines may share a value.
            if burns.iter().all(|(value, _)| *value != fire.power) {
                burns.push((fire.power, f64::from(fire.full)));
            }
        }
        Some(Craft {
            part: vehicle.node.map(|node| model.nodes[node].name.clone()),
            place,
            metres,
            on_board: vehicle.attitude.first().unwrap_or(place[0]),
            when: vehicle.when,
            ground: f64::from(vehicle.ground),
            burns,
            phase: vehicle.phase,
        })
    };
    vehicles.iter().enumerate().filter_map(craft).collect()
}

impl Scene {
    /// Reads the scene file at `path` and the model it names, which must be in
    /// the same folder.
    ///
    /// # Errors
    ///
    /// Says in words why a file cannot be used.
    pub fn open(path: &Path) -> Result<Self, String> {
        let text = String::from_utf8(bytes(path, MAX_TEXT)?)
            .map_err(|_| format!("{} is not text", path.display()))?;
        let raw: RawScene = toml::from_str(&text).map_err(|error| error.to_string())?;
        let file = Path::new(&raw.model);
        if file.components().count() != 1 || file.file_name().is_none() {
            return Err("the model must be a file beside the scene file".to_owned());
        }
        let model = bytes(&path.with_file_name(file), MAX_MODEL)?;
        Self::build(raw, &model)
    }

    /// Reads a scene file's text and its model's bytes.
    ///
    /// # Errors
    ///
    /// Says in words why they cannot be used.
    pub fn read(text: &str, model: &[u8]) -> Result<Self, String> {
        Self::build(
            toml::from_str(text).map_err(|error| error.to_string())?,
            model,
        )
    }

    /// The values the scene needs; a picture is given them in this order.
    #[must_use]
    pub fn wanted(&self) -> &[Wanted] {
        &self.wanted
    }

    /// What the camera may follow.
    #[must_use]
    pub fn follows(&self) -> &[Follow] {
        &self.follows
    }

    /// What is said while the data jumps, if the file has it.
    #[must_use]
    pub fn veil(&self) -> Option<&Veil> {
        self.veil.as_ref()
    }

    /// The values that two flights are compared by, in their order: those the
    /// file names, else the height and the phase of each vehicle.
    #[must_use]
    pub fn compare(&self) -> &[Wanted] {
        &self.compare
    }

    /// The vehicles that travel, for the paths they have flown.
    #[must_use]
    pub fn crafts(&self) -> &[Craft] {
        &self.crafts
    }

    /// Checks the file against the model.
    fn build(raw: RawScene, model: &[u8]) -> Result<Self, String> {
        if raw.version != 1 {
            return Err(format!(
                "it is version {}; this Octant reads version 1",
                raw.version
            ));
        }
        if raw.follow.is_empty() {
            return Err("it needs at least one [[follow]] for the camera".to_owned());
        }
        if raw.fire.len() > MAX_FIRES || raw.jet.len() > MAX_JETS {
            return Err(format!(
                "at most {MAX_FIRES} fires and {MAX_JETS} jets are drawn"
            ));
        }
        let model = Model::read(model).map_err(|error| format!("{}: {error}", raw.model))?;
        let mut names = Names {
            model: &model,
            devices: &raw.devices,
            wanted: Vec::new(),
        };
        let vehicles = &raw.vehicle.0;
        let sun = vehicles
            .first()
            .ok_or_else(|| "it needs a [vehicle]".to_owned())?
            .sun;
        let vehicles = names.vehicles(vehicles)?;
        let sites = names.sites(&raw.site, &vehicles)?;
        let heat = raw.heat.as_ref().map(|h| names.heat(h)).transpose()?;
        let turns = names.turns(&raw.turn)?;
        let free = names.free(&raw.free, &vehicles)?;
        let fires = names.fires(&raw.fire)?;
        let jets = names.jets(&raw.jet)?;
        let follows = names.follows(&raw.follow)?;
        let veil = raw
            .veil
            .map(|v| names.value(&v.by).map(|by| Veil { by, text: v.text }))
            .transpose()?;
        let compare = names.compare(&raw.compare, &vehicles)?;
        let wanted = names.wanted;
        let crafts = crafts(&model, &vehicles, &free, &fires);
        Ok(Self {
            name: raw.name,
            wanted,
            crafts,
            vehicles,
            sites,
            heat,
            sun,
            turns,
            free,
            fires,
            jets,
            follows,
            veil,
            compare,
            model,
        })
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::model::tests::tiny;

    /// A scene of the tiny model with one of everything.
    pub(crate) const TEXT: &str = r#"
octant-scene = 1
name = "Test"
model = "tiny.glb"
[devices]
a = "Board A"
[vehicle]
attitude = ["a/w", "a/x", "a/y", "a/z"]
altitude = "a/height"
[[turn]]
part = "Arm"
by = "a/angle"
[[free]]
part = "Arm"
when = "a/gone"
at = ["a/n", "a/e", "a/d"]
[[fire]]
part = "Body"
radius = 0.5
power = "a/pressure"
full = 100
[[jet]]
part = "Body"
at = [0, 0, 0]
direction = [0, 1, 0]
length = 1
on = "a/jet"
[[follow]]
name = "Body"
part = "Body"
distance = 10
[[follow]]
name = "Arm"
part = "Arm"
distance = 5
when = "a/gone"
"#;

    /// What a scene file adds to [`TEXT`] for a second vehicle, the arm once
    /// it is `gone`; a body that is `off` leaves it, or stands on the Earth
    /// where the first vehicle begins; and the air heats the body.
    pub(crate) const FLEET: &str = r#"
[[vehicle]]
part = "Arm"
when = "a/gone"
at = ["a/n", "a/e", "a/d"]
attitude = ["a/w2", "a/x2", "a/y2", "a/z2"]
altitude = "a/height2"
[[free]]
part = "Body"
of = "Arm"
when = "a/off"
at = ["a/n2", "a/e2", "a/d2"]
[heat]
part = "Body"
at = [0, 0, 3]
temperature = "a/hot"
attack = "a/attack"
reach = 10
"#;

    /// [`TEXT`] with its vehicle as the first of several, and `more`.
    pub(crate) fn fleet(more: &str) -> String {
        TEXT.replace("[vehicle]", "[[vehicle]]") + more
    }

    #[test]
    fn a_scene_says_what_two_flights_are_compared_by() {
        let read = |more: &str| Scene::read(&TEXT.replace("[devices]", more), &tiny());
        let names = |scene: &Scene| -> Vec<String> {
            let names = scene.compare().iter().map(|value| value.channel.clone());
            names.collect()
        };
        // Its own words, which the picture does not ask for.
        let own = read("compare = [\"a/speed\", \"a/load or a/angle\"]\n[devices]").unwrap();
        assert_eq!(names(&own), ["speed", "load"]);
        assert!(own.compare()[1].or.is_some());
        assert!(!own.wanted().iter().any(|value| value.channel == "speed"));
        // Without them the height, and the phase where there is one.
        let plain = read("[devices]").unwrap();
        assert_eq!(names(&plain), ["height"]);
        let phase = TEXT.replace("altitude = ", "phase = \"a/phase\"\naltitude = ");
        assert_eq!(
            names(&Scene::read(&phase, &tiny()).unwrap()),
            ["height", "phase"]
        );
        let wrong = read("compare = [\"b/speed\"]\n[devices]").unwrap_err();
        assert!(wrong.contains("[devices] has no \"b\""), "{wrong}");
        let many = vec!["\"a/speed\""; MAX_COMPARED + 1].join(",");
        assert!(read(&format!("compare = [{many}]\n[devices]")).is_err());
    }

    #[test]
    fn a_scene_may_hold_several_vehicles() {
        let read = |text: String| Scene::read(&text, &tiny());
        let scene = read(fleet(FLEET)).unwrap();
        assert_eq!(scene.vehicles.len(), 2);
        assert_eq!(scene.free[1].of, 1);
        for (from, to, why) in [
            (
                "part = \"Arm\"\nwhen = \"a/gone\"\nat",
                "at",
                "every other needs",
            ),
            (
                "of = \"Arm\"",
                "of = \"Body\"",
                "no [[vehicle]] is the part \"Body\"",
            ),
            ("reach = 10", "reach = 0", "[heat]'s reach"),
        ] {
            let error = read(fleet(&FLEET.replacen(from, to, 1))).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        let nowhere = "[[site]]\npart = \"Body\"\nplace = [100, 0]\n";
        assert!(read(fleet(nowhere)).unwrap_err().contains("place"));
    }

    #[test]
    fn a_vehicle_that_travels_says_what_its_path_shows() {
        let place = "place = [\"a/lat\", \"a/lon\"]\nground = 3\nphase = \"a/phase\"\n";
        let text = fleet(FLEET).replacen("altitude", &format!("{place}altitude"), 1);
        let fire = "[[fire]]\npart = \"Arm\"\nradius = 0.5\npower = \"a/other\"\nfull = 1\n";
        let scene = Scene::read(&format!("{text}{fire}"), &tiny()).unwrap();
        // The second vehicle stays near one place, so it has no path.
        let [craft] = scene.crafts() else {
            panic!("{:?}", scene.crafts());
        };
        let name = |index: usize| scene.wanted()[index].channel.as_str();
        assert_eq!(craft.place.map(name), ["lat", "lon"]);
        assert_eq!(
            (craft.phase.map(name), name(craft.on_board)),
            (Some("phase"), "w")
        );
        assert!(craft.when.is_none() && (craft.ground - 3.0).abs() < 1e-9);
        // The body is the arm's once it has left, and the arm's fire is its own.
        assert!(craft.burns.is_empty(), "{:?}", craft.burns);
        let alone = format!(
            "{}{fire}",
            TEXT.replacen("altitude", &format!("{place}altitude"), 1)
        );
        let scene = Scene::read(&alone, &tiny()).unwrap();
        let burns = scene.crafts()[0].burns.iter();
        let burns: Vec<_> = burns
            .map(|(value, full)| (scene.wanted()[*value].channel.as_str(), *full))
            .collect();
        assert_eq!(burns, [("pressure", 100.0), ("other", 1.0)]);
    }

    #[test]
    fn a_scene_lists_each_value_once() {
        let scene = Scene::read(TEXT, &tiny()).unwrap();
        let names: Vec<_> = scene.wanted().iter().map(|w| w.channel.as_str()).collect();
        assert_eq!(
            names,
            ["w", "x", "y", "z", "height", "angle", "gone", "n", "e", "d", "pressure", "jet"]
        );
        assert!(scene.wanted().iter().all(|w| w.device == "Board A"));
        assert_eq!(scene.follows().len(), 2);
    }

    #[test]
    fn a_value_may_name_what_stands_in_for_it() {
        let text = TEXT.replace(
            "altitude = \"a/height\"",
            "altitude = \"a/height or a/spare or a/last\"",
        );
        let scene = Scene::read(&text, &tiny()).unwrap();
        let height = scene.wanted().iter().find(|w| w.channel == "height");
        let ways = height.unwrap().ways().map(|way| way.channel.as_str());
        assert_eq!(ways.collect::<Vec<_>>(), ["height", "spare", "last"]);
        let wrong = text.replace("a/last", "last");
        let said = Scene::read(&wrong, &tiny()).unwrap_err();
        assert!(
            said.contains("\"last\" is not written device/channel"),
            "{said}"
        );
    }

    #[test]
    fn a_scene_that_cannot_work_says_why() {
        for (from, to, why) in [
            (
                "part = \"Arm\"",
                "part = \"Leg\"",
                "no part called \"Leg\"; it has Arm, Body",
            ),
            (
                "by = \"a/angle\"",
                "by = \"b/angle\"",
                "[devices] has no \"b\"",
            ),
            ("by = \"a/angle\"", "by = \"angle\"", "device/channel"),
            ("octant-scene = 1", "octant-scene = 2", "version 2"),
            ("radius = 0.5", "radius = 0", "radius"),
            ("radius = 0.5", "radius = nan", "radius"),
            ("name = \"Test\"", "title = \"Test\"", "title"),
        ] {
            let error = Scene::read(&TEXT.replacen(from, to, 1), &tiny()).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
    }

    #[test]
    fn a_vehicles_place_is_two_values_or_two_numbers() {
        let read = |place: &str| {
            let text = TEXT.replacen("[vehicle]", &format!("[vehicle]\nplace = {place}"), 1);
            Scene::read(&text, &tiny()).map(|scene| scene.vehicles[0].place)
        };
        assert!(matches!(
            read(r#"["a/latitude", "a/longitude"]"#),
            Ok(Whereabouts::Values(_))
        ));
        let cape = Place {
            latitude: 28.6,
            longitude: -80.6,
        };
        assert_eq!(read("[28.6, -80.6]"), Ok(Whereabouts::Fixed(cape)));
        assert!(read("[95.0, 0.0]").unwrap_err().contains("place"));
    }

    #[test]
    fn a_vehicle_is_turned_by_one_three_or_four_values_and_placed_by_two_or_three() {
        let quaternion = "attitude = [\"a/w\", \"a/x\", \"a/y\", \"a/z\"]";
        let read = |how: &str| Scene::read(&TEXT.replacen(quaternion, how, 1), &tiny());
        let turned = |how: &str| read(how).unwrap().vehicles[0].attitude;
        assert_eq!(turned(""), Attitude::Level);
        assert_eq!(turned("attitude = \"a/yaw\""), Attitude::Heading(0));
        let angles = read("attitude = [\"a/roll\", \"a/pitch\", \"a/yaw\"]").unwrap();
        assert_eq!(angles.vehicles[0].attitude, Attitude::Angles([0, 1, 2]));
        // Those in another unit are to be given in degrees and metres.
        let kinds =
            |scene: &Scene| -> Vec<Kind> { scene.wanted().iter().map(|w| w.kind).collect() };
        assert_eq!(
            kinds(&angles)[..4],
            [Kind::Angle, Kind::Angle, Kind::Angle, Kind::Length]
        );
        assert!(angles
            .compare()
            .iter()
            .all(|value| value.kind == Kind::Plain));
        let craft = read("at = [\"a/x\", \"a/y\"]\nplace = [10, 20]")
            .unwrap()
            .crafts[0]
            .clone();
        let from = craft.metres.unwrap();
        assert!(from.known && from.place.map(f64::to_bits) == [10.0, 20.0].map(f64::to_bits));
        assert_eq!(craft.on_board, craft.place[0]);
        for (how, why) in [
            (
                "attitude = [\"a/roll\", \"a/pitch\"]",
                "one value (the heading), three",
            ),
            ("at = [\"a/x\"]", "two values, or three"),
            (
                "at = [\"a/x\", \"a/y\"]\nplace = [\"a/x\", \"a/y\"]",
                "either in metres",
            ),
            ("axes = \"up\"", "north-east-down"),
        ] {
            let error = read(how).unwrap_err();
            assert!(error.contains(why), "{error}");
        }
        // What stands on the Earth is where the vehicle begins, if it says no place.
        let floor = "\n[[site]]\npart = \"Arm\"\n";
        let read = |place: &str| {
            let text = TEXT.replacen("[vehicle]", &format!("[vehicle]\nplace = {place}"), 1);
            Scene::read(&(text + floor), &tiny())
        };
        let begins = read("[10, 20]").unwrap().sites[0].place;
        assert!((begins.latitude - 10.0).abs() < 1e-9);
        assert!(read("[\"a/x\", \"a/y\"]")
            .unwrap_err()
            .contains("needs its"));
    }

    #[test]
    fn a_model_outside_the_scenes_folder_is_refused() {
        let folder = std::env::temp_dir().join(format!("octant-scene-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("test.scene.toml");
        std::fs::write(&path, TEXT.replace("tiny.glb", "../tiny.glb")).unwrap();
        assert!(Scene::open(&path).unwrap_err().contains("beside"));
        std::fs::write(&path, TEXT).unwrap();
        assert!(Scene::open(&path).unwrap_err().contains("tiny.glb"));
        std::fs::write(folder.join("tiny.glb"), tiny()).unwrap();
        assert_eq!(Scene::open(&path).unwrap().name, "Test");
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
