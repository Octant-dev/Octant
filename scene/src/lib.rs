//! # Octant Scene
//!
//! Draws a 3D model whose parts follow named values: a scene file says which
//! value moves which part, where fire burns and what the camera may follow. It
//! also draws the Earth as a flat map, for what is seen from above.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/lib.rs` | Scene | Arturo de los Rios | 2026-12-22 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Scene`] | struct | a scene file and its model, read and checked |
//! | [`Sample`], [`View`], [`Camera`] | struct | what a picture is drawn from: a value and the next one, the picture, the camera |
//! | [`Studio`] | struct | where all is drawn: the graphics device, with what every picture needs on it |
//! | [`Renderer`] | struct | a scene in a studio; `draw` returns pixels |
//! | [`MapRenderer`], [`MapView`], [`MapColors`] | struct | the Earth's map in a studio; which part of it, and in which colors |
//! | [`Relief`] | struct | the real ground around the camera, from heights the caller knows |
//! | [`Picture`] | struct | the pixels, red green blue alpha, top row first |
//!
//! ## Design
//!
//! The crate knows nothing of Octant's data: it lists the values it wants
//! ([`Scene::wanted`]) and is handed them. It has a graphics device of its own and
//! draws off screen, so that a slow picture never holds the interface back; the
//! caller runs it on a thread, or on several that share one [`Studio`].
//!
//! Axes: the world is level where the vehicle is, x east, y up, z south. A model
//! has its nose along +z, up +y and its right side along -x, as the glTF format
//! asks. An attitude turns body axes (x forward, y right, z down) into north, east
//! and down.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

mod card;
mod coast;
mod curtain;
mod description;
mod device;
mod earth;
mod flown;
mod format;
mod gpu;
mod map;
mod math;
mod model;
mod pose;
mod programs;
mod relief;
mod sight;
mod studio;
mod threads;
mod values;

pub use description::{Craft, Follow, Kind, Origin, Scene, Veil, Wanted};
pub use device::Picture;
pub use flown::{Flown, Line, Look, Path, Spot};
pub use gpu::{Renderer, Shot};
pub use map::{MapColors, MapRenderer, MapView};
pub use pose::{followed, Camera, View, Whole};
pub use relief::Relief;
pub use sight::Sight;
pub use studio::Studio;
pub use values::Sample;
