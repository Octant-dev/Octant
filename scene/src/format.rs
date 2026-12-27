//! # Scene Format
//!
//! The scene file as it is written, before its names are looked up.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/format.rs` | Scene | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | `RawScene` and its parts | struct | one for each table of the file |
//!
//! ## Design
//!
//! The format is described in `docs/SCENE-FORMAT.md`. A key that is not listed here is
//! refused, so that a spelling mistake is told and not ignored.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::description::{Axes, Fuel};
use crate::math::{Turn, Vec3};
use serde::de::value::{MapAccessDeserializer, SeqAccessDeserializer};
use serde::de::{MapAccess, SeqAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::collections::BTreeMap;

/// The file as written.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawScene {
    /// The format's version.
    #[serde(rename = "octant-scene")]
    pub(crate) version: u32,
    /// What the scene is called.
    pub(crate) name: String,
    /// The model's file, beside this one.
    pub(crate) model: String,
    /// Short names of the devices.
    pub(crate) devices: BTreeMap<String, String>,
    /// What moves by itself.
    pub(crate) vehicle: Vehicles,
    /// Parts that turn.
    #[serde(default)]
    pub(crate) turn: Vec<RawTurn>,
    /// Parts that leave.
    #[serde(default)]
    pub(crate) free: Vec<RawFree>,
    /// Engines.
    #[serde(default)]
    pub(crate) fire: Vec<RawFire>,
    /// Thrusters.
    #[serde(default)]
    pub(crate) jet: Vec<RawJet>,
    /// Parts that stand on the Earth.
    #[serde(default)]
    pub(crate) site: Vec<RawSite>,
    /// What the air makes glow.
    pub(crate) heat: Option<RawHeat>,
    /// What the camera may follow.
    #[serde(default)]
    pub(crate) follow: Vec<RawFollow>,
    /// What is said while the data jumps.
    pub(crate) veil: Option<RawVeil>,
    /// What two flights are compared by.
    #[serde(default)]
    pub(crate) compare: Vec<String>,
}
/// `[vehicle]`, or `[[vehicle]]` for several; the first is the whole model.
pub(crate) struct Vehicles(pub(crate) Vec<RawVehicle>);

impl<'de> Deserialize<'de> for Vehicles {
    /// Reads one table or several, so that what is wrong in one is said.
    fn deserialize<D: Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        /// Takes either.
        struct Either;
        impl<'de> Visitor<'de> for Either {
            type Value = Vehicles;
            fn expecting(&self, to: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                to.write_str("[vehicle] or [[vehicle]]")
            }
            fn visit_map<A: MapAccess<'de>>(self, map: A) -> Result<Vehicles, A::Error> {
                let one = RawVehicle::deserialize(MapAccessDeserializer::new(map))?;
                Ok(Vehicles(vec![one]))
            }
            fn visit_seq<A: SeqAccess<'de>>(self, all: A) -> Result<Vehicles, A::Error> {
                Deserialize::deserialize(SeqAccessDeserializer::new(all)).map(Vehicles)
            }
        }
        from.deserialize_any(Either)
    }
}
/// One vehicle.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawVehicle {
    /// The part that is this vehicle; none for the whole model.
    pub(crate) part: Option<String>,
    /// An on/off value: it is on its own while this is on.
    pub(crate) when: Option<String>,
    /// Its place in metres, along the `axes`: two values, or three.
    pub(crate) at: Option<RawAt>,
    /// Which way its axes point.
    #[serde(default)]
    pub(crate) axes: Axes,
    /// How it is turned.
    pub(crate) attitude: Option<RawAttitude>,
    /// The attitude before any data.
    #[serde(default = "upright")]
    pub(crate) rest: Turn,
    /// A value, m.
    pub(crate) altitude: Option<String>,
    /// Where on the Earth it is: two values, or two numbers.
    pub(crate) place: Option<RawPlace>,
    /// How far its place is above the ground at a height of 0, m.
    #[serde(default)]
    pub(crate) ground: f32,
    /// A state: how far its flight is.
    pub(crate) phase: Option<String>,
    /// A point of the model.
    #[serde(default)]
    pub(crate) zero: Vec3,
    /// A direction.
    #[serde(default = "morning")]
    pub(crate) sun: Vec3,
}
/// `at`: a place in metres.
#[derive(Deserialize)]
#[serde(untagged, expecting = "\"at\" is two values, or three with the height")]
pub(crate) enum RawAt {
    /// Over level ground.
    Level([String; 2]),
    /// With the way down or up.
    Full([String; 3]),
}
/// `attitude`.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "an attitude is one value (the heading), three (roll, pitch, yaw) or four (a quaternion w, x, y, z)"
)]
pub(crate) enum RawAttitude {
    /// The heading.
    Heading(String),
    /// Roll, pitch and yaw.
    Angles([String; 3]),
    /// w, x, y, z.
    Quaternion([String; 4]),
}
/// `place`: a latitude and a longitude, degrees.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "a place is two values or two numbers: a latitude and a longitude, degrees"
)]
pub(crate) enum RawPlace {
    /// Two values, for a vehicle that travels.
    Values([String; 2]),
    /// Two numbers, for one that stays near a place.
    Fixed([f64; 2]),
}
/// Level, facing north.
fn upright() -> Turn {
    [1.0, 0.0, 0.0, 0.0]
}
/// A sun in the south-east, half way up.
fn morning() -> Vec3 {
    [0.62, 0.55, 0.56]
}
/// `[[turn]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawTurn {
    /// The part.
    pub(crate) part: String,
    /// The value, degrees.
    pub(crate) by: String,
    /// The part's own axis.
    #[serde(default = "sideways")]
    pub(crate) axis: Vec3,
    /// Degrees for each unit.
    #[serde(default = "one")]
    pub(crate) scale: f32,
    /// Degrees at 0.
    #[serde(default)]
    pub(crate) offset: f32,
}
/// The +x axis.
fn sideways() -> Vec3 {
    [1.0, 0.0, 0.0]
}
/// One.
fn one() -> f32 {
    1.0
}
/// `[[free]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawFree {
    /// The part.
    pub(crate) part: String,
    /// An on/off value.
    pub(crate) when: Option<String>,
    /// The vehicle its place is measured from, by its part; none for the first.
    pub(crate) of: Option<String>,
    /// North, east, down.
    pub(crate) at: [String; 3],
    /// How it is turned.
    pub(crate) attitude: Option<RawAttitude>,
}
/// `[[site]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawSite {
    /// The part.
    pub(crate) part: String,
    /// Latitude and longitude, degrees; none is where the metres of the first
    /// vehicle begin, or where it stays.
    pub(crate) place: Option<[f64; 2]>,
    /// The way the part's nose points, degrees from north.
    #[serde(default)]
    pub(crate) heading: f64,
    /// How far the part's origin is above the ground, m.
    #[serde(default)]
    pub(crate) height: f64,
}
/// `[heat]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawHeat {
    /// The part with the hottest point.
    pub(crate) part: String,
    /// That point on it.
    #[serde(default)]
    pub(crate) at: Vec3,
    /// A value: the temperature there, K.
    pub(crate) temperature: String,
    /// A value: the angle of attack, degrees.
    pub(crate) attack: Option<String>,
    /// How far from the point parts glow, m.
    pub(crate) reach: f32,
}
/// `[[fire]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawFire {
    /// The part.
    pub(crate) part: String,
    /// Where on it.
    #[serde(default)]
    pub(crate) at: Vec3,
    /// Which way.
    #[serde(default = "backwards")]
    pub(crate) direction: Vec3,
    /// The nozzle's radius, m.
    pub(crate) radius: f32,
    /// What burns.
    #[serde(default)]
    pub(crate) fuel: Fuel,
    /// How hard.
    pub(crate) power: String,
    /// The value at full power.
    pub(crate) full: f32,
}
/// Towards the model's tail.
fn backwards() -> Vec3 {
    [0.0, 0.0, -1.0]
}
/// `[[jet]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawJet {
    /// The part.
    pub(crate) part: String,
    /// Where on it.
    pub(crate) at: Vec3,
    /// Which way.
    pub(crate) direction: Vec3,
    /// How far, m.
    pub(crate) length: f32,
    /// An on/off value.
    pub(crate) on: String,
}
/// `[veil]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawVeil {
    /// The value: the picture is dark while it is not 0.
    pub(crate) by: String,
    /// What is said, with the value in place of `{}`.
    pub(crate) text: String,
}
/// `[[follow]]`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct RawFollow {
    /// What it is called.
    pub(crate) name: String,
    /// The part.
    pub(crate) part: String,
    /// The point on it.
    #[serde(default)]
    pub(crate) at: Vec3,
    /// The camera's distance, m.
    pub(crate) distance: f32,
    /// From when this value is on.
    pub(crate) when: Option<String>,
}
