//! # Map Host
//!
//! Draws the Earth under the maps away from the interface: one thread draws
//! for every map that is open.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/map_host.rs` | App | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`host`] | fn | the host, started when there is none |
//! | [`tend`] | fn | lets go of what the maps that are gone had, and of the host with the last; called once a frame |
//! | [`Host`] | struct | what the maps ask of the thread |
//! | [`Host::ask`], [`Host::ground`] | fn | asks for a picture of the Earth; the last one drawn for a map |
//! | [`Host::trouble`] | fn | why there are no pictures |
//! | [`Ground`] | struct | a picture of the Earth, and which part of it that is |
//!
//! ## Design
//!
//! The maps and the thread meet at a [`Desk`], where only the latest picture
//! each asked for is drawn. The Earth is that of the 3D views (see
//! [`studio`](drawing::studio)): it takes a while to read and memory on the
//! graphics device.
//!
//! Without a graphics device a map is still of use: its grid, its tracks and
//! its vehicles are drawn by the interface. So the reason is there to be said,
//! and is no error of the view.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::drawing`]; `octant_scene` (the map renderer); [`ViewId`] from `crate::state`; `egui` (the context keeps the host, and is asked for a frame when a picture is done) |
//! | Used by | [`crate::ui::views::map`]; [`crate::app`] (calls [`tend`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::drawing::{self, Desk};
use crate::state::ViewId;
use eframe::egui;
use octant_scene::{MapRenderer, MapView};
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// A picture of the Earth, and which part of it that is.
#[derive(Clone)]
pub(crate) struct Ground {
    /// The picture.
    pub(crate) texture: egui::TextureHandle,
    /// What was asked for.
    pub(crate) view: MapView,
}

/// What the maps ask of the thread that draws the Earth.
pub(crate) struct Host {
    /// The pictures asked for and drawn, each with what was asked.
    desk: Desk<MapView, (MapView, egui::ColorImage)>,
    /// The last picture of each map.
    grounds: Mutex<BTreeMap<ViewId, Ground>>,
}

/// Locks `shared`; a thread that panicked leaves it usable.
fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host {
    /// Starts the thread.
    fn start(context: &egui::Context) -> Self {
        let host = Self {
            desk: Desk::default(),
            grounds: Mutex::default(),
        };
        let theirs = context.clone();
        host.desk
            .start("maps", context, move |desk| draw(desk, &theirs));
        host
    }

    /// Asks for a picture for the map `view`, in place of one still waiting.
    pub(crate) fn ask(&self, view: ViewId, picture: MapView) {
        self.desk.ask(view, picture);
    }

    /// Returns the last picture the map `view` asked for.
    #[cfg(test)]
    pub(crate) fn asked(&self, view: ViewId) -> Option<MapView> {
        self.desk.asked(view)
    }

    /// Returns the last picture drawn for the map `view`.
    pub(crate) fn ground(&self, context: &egui::Context, view: ViewId) -> Option<Ground> {
        let drawn = self.desk.take(view);
        let mut grounds = lock(&self.grounds);
        if let Some((asked, image)) = drawn {
            let options = egui::TextureOptions::LINEAR;
            if let Some(ground) = grounds.get_mut(&view) {
                ground.texture.set(image, options);
                ground.view = asked;
            } else {
                let texture = context.load_texture("map", image, options);
                let ground = Ground {
                    texture,
                    view: asked,
                };
                grounds.insert(view, ground);
            }
        }
        grounds.get(&view).cloned()
    }

    /// Returns why there are no pictures; `None` while there are, or may be.
    pub(crate) fn trouble(&self) -> Option<String> {
        self.desk.trouble()
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.desk.close();
    }
}

/// Draws what is asked for until the last map is gone.
fn draw(
    desk: &Desk<MapView, (MapView, egui::ColorImage)>,
    context: &egui::Context,
) -> Result<(), String> {
    let studio = drawing::studio(context);
    let open = || {
        let renderer = MapRenderer::new(&studio)?;
        tracing::info!(device = renderer.device_name(), "the Earth is read");
        Ok(renderer)
    };
    desk.serve(context, open()?, open, |renderer, asked| {
        let picture = renderer.draw(&asked)?;
        Ok((asked, drawing::image(&picture)))
    })
}

/// Where the context keeps the host.
fn host_id() -> egui::Id {
    egui::Id::new("map_host")
}

/// Returns the host, which is started when there is none.
pub(crate) fn host(context: &egui::Context) -> Arc<Host> {
    if let Some(host) = context.data(|data| data.get_temp::<Arc<Host>>(host_id())) {
        return host;
    }
    let host = Arc::new(Host::start(context));
    context.data_mut(|data| data.insert_temp(host_id(), Arc::clone(&host)));
    host
}

/// Lets go of the pictures of the maps that are not among `open`, and ends the
/// host when there are none.
pub(crate) fn tend(context: &egui::Context, open: impl Iterator<Item = ViewId>) {
    let Some(host) = context.data(|data| data.get_temp::<Arc<Host>>(host_id())) else {
        return;
    };
    let open: Vec<ViewId> = open.collect();
    if open.is_empty() {
        context.data_mut(|data| data.remove::<Arc<Host>>(host_id()));
        return;
    }
    host.desk.keep(|view| open.contains(&view));
    lock(&host.grounds).retain(|view, _| open.contains(view));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_maps_share_a_host_which_ends_with_the_last() {
        let context = egui::Context::default();
        let first = host(&context);
        assert!(Arc::ptr_eq(&first, &host(&context)));
        tend(&context, [ViewId(1)].into_iter());
        assert!(Arc::ptr_eq(&first, &host(&context)));
        tend(&context, std::iter::empty());
        let desk = first.desk.clone();
        drop(first);
        assert!(desk.is_closed(), "the thread is told to end");
        assert!(context.data(|data| data.get_temp::<Arc<Host>>(host_id()).is_none()));
    }
}
