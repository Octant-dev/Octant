//! # Studio
//!
//! Where scenes and maps are drawn: the computer's fastest graphics device, with
//! what every picture needs on it. All who draw share one.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `scene/src/studio.rs` | Scene | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Studio`] | struct | a handle to it; a clone is the same studio |
//! | `Studio::equipment` | fn | the device and what is on it, opened by the first who asks |
//! | `Equipment::pipes`, `Equipment::earth`, `Equipment::noise` | fn | the programs, the Earth's pictures and the noise, each made for the first who asks |
//! | `Earth` | struct | the pictures of land, sea and coast on the device |
//!
//! ## Design
//!
//! The programs take 2 s to build and the Earth takes 100 MB of the card's
//! memory, so each is made once, however many views there are and however often
//! one is opened again. Who asks while another makes a part waits for it. A map
//! never waits for the programs of a scene.
//!
//! A device can be lost, as when its driver is renewed. The next who asks then
//! gets a new one, and so does who asks after a part could not be made.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::card::{noise, picture};
use crate::device::Card;
use crate::earth;
use crate::programs::{Pipes, OUT};
use crate::threads::joined;
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use wgpu::TextureFormat as Format;

/// Where scenes and maps are drawn. It costs nothing until one is: the first
/// opens the graphics device. A clone is the same studio, and the device is
/// given up with the last of them and the last who draws there.
#[derive(Clone, Default)]
pub struct Studio(Arc<Mutex<Option<Arc<Equipment>>>>);

impl Studio {
    /// Returns the device and what is on it; opens it when there is none, or
    /// none that is still of use.
    ///
    /// # Errors
    ///
    /// Says in words why there is no device.
    pub(crate) fn equipment(&self) -> Result<Arc<Equipment>, String> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(equipment) = kept.as_ref().filter(|equipment| equipment.is_sound()) {
            return Ok(Arc::clone(equipment));
        }
        // The old one goes first: the card may not have room for both.
        *kept = None;
        let equipment = Arc::new(Equipment::open()?);
        *kept = Some(Arc::clone(&equipment));
        Ok(equipment)
    }
}

/// A part of the studio: made when it is first asked for, then kept.
type Part<T> = OnceLock<Result<T, String>>;

/// The device and what is on it.
pub(crate) struct Equipment {
    /// The device.
    pub(crate) card: Card,
    /// The programs of a scene.
    pipes: Part<Pipes>,
    /// The Earth.
    earth: Part<Earth>,
    /// Noise that repeats without a seam.
    noise: Part<wgpu::TextureView>,
}

impl Equipment {
    /// Opens the device, with nothing on it yet.
    fn open() -> Result<Self, String> {
        Ok(Self {
            card: Card::open()?,
            pipes: Part::new(),
            earth: Part::new(),
            noise: Part::new(),
        })
    }

    /// Whether one can go on with it: the device is there, and every part asked
    /// for so far could be made.
    fn is_sound(&self) -> bool {
        let failed = |part: Option<bool>| part == Some(false);
        !(self.card.is_lost()
            || failed(self.pipes.get().map(Result::is_ok))
            || failed(self.earth.get().map(Result::is_ok))
            || failed(self.noise.get().map(Result::is_ok)))
    }

    /// Returns the programs of a scene.
    pub(crate) fn pipes(&self) -> Result<Pipes, String> {
        self.pipes.get_or_init(|| Pipes::new(&self.card)).clone()
    }

    /// Returns the Earth.
    pub(crate) fn earth(&self) -> Result<Earth, String> {
        self.earth.get_or_init(|| Earth::new(&self.card)).clone()
    }

    /// Returns the noise.
    pub(crate) fn noise(&self) -> Result<wgpu::TextureView, String> {
        let make = || noise(&self.card.device, &self.card.queue);
        self.noise.get_or_init(|| self.card.checked(make)).clone()
    }
}

/// The pictures of the Earth on the device.
#[derive(Clone)]
pub(crate) struct Earth {
    /// Land, sea and the share of land.
    pub(crate) pictures: [wgpu::TextureView; 3],
    /// Points across and down the last.
    pub(crate) points: [f64; 2],
}

impl Earth {
    /// Puts them there.
    fn new(card: &Card) -> Result<Self, String> {
        let (device, queue) = (&card.device, &card.queue);
        let colored = |read: fn() -> Result<image::RgbaImage, String>| {
            let map = read()?;
            card.checked(|| picture(device, queue, &map, OUT))
        };
        std::thread::scope(|on| {
            let land = on.spawn(|| colored(earth::land));
            let sea = on.spawn(|| colored(earth::sea));
            let map = earth::coast()?;
            let coast = card.checked(|| picture(device, queue, &map, Format::R8Unorm))?;
            Ok(Self {
                pictures: [joined(land)?, joined(sea)?, coast],
                points: [map.width(), map.height()].map(f64::from),
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_who_draw_share_one_device_until_it_is_lost() {
        let studio = Studio::default();
        // A computer without graphics has nothing to share.
        let Ok(first) = studio.equipment() else {
            return;
        };
        let again = studio.clone().equipment().unwrap();
        assert!(Arc::ptr_eq(&first, &again));

        first.card.device.destroy();
        let _ = first.card.device.poll(wgpu::PollType::Poll);
        assert!(first.card.is_lost());
        let next = studio.equipment().unwrap();
        assert!(!Arc::ptr_eq(&first, &next), "a new one is opened");
        assert!(next.earth().is_ok());
    }

    #[test]
    fn a_part_that_could_not_be_made_is_not_kept_for_the_next() {
        let studio = Studio::default();
        let Ok(first) = studio.equipment() else {
            return;
        };
        assert!(first.earth.set(Err("no room".to_owned())).is_ok());
        assert_eq!(first.earth().err().as_deref(), Some("no room"));
        assert!(studio.equipment().unwrap().earth().is_ok());
    }
}
