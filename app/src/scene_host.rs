//! # Scene Host
//!
//! Draws the 3D views away from the interface: each view has a thread that
//! reads its scene file, puts the scene on the graphics device and draws the
//! latest picture asked for.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/scene_host.rs` | App | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`host`] | fn | the host of a view, started when it has none or another file |
//! | [`forget`] | fn | ends a view's host, so that its file is read again |
//! | [`tend`] | fn | ends the hosts of views that are gone; called once a frame |
//! | [`Host`] | struct | what a view asks of its thread |
//! | [`Host::contents`], [`Host::ask`], [`Host::picture`] | fn | what the scene file says; asks for a picture; the last one drawn |
//! | [`Contents`] | struct | the scene's name, the values it wants and what its camera may follow |
//!
//! ## Design
//!
//! The view and its thread meet at a [`Desk`], where only the latest picture
//! asked for is drawn. The thread ends when its host is dropped. All draw in
//! one [`studio`](drawing::studio), so the second view opens in a tenth of the
//! time of the first.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`crate::drawing`]; `octant_scene`; [`ViewId`] from `crate::state`; `egui` (the context keeps the hosts, and is asked for a frame when a picture is done) |
//! | Used by | [`crate::ui::views::scene`]; [`crate::app`] (calls [`tend`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::drawing::{self, Desk};
use crate::state::ViewId;
use eframe::egui;
use octant_scene::{Craft, Follow, Renderer, Scene, Sight, Veil, View, Wanted};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What a scene file says that a view needs.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Contents {
    /// What the scene is called.
    pub(crate) name: String,
    /// The values it wants, in the order a picture is given them.
    pub(crate) wanted: Vec<Wanted>,
    /// What its camera may follow.
    pub(crate) follows: Vec<Follow>,
    /// What is said while the data jumps.
    pub(crate) veil: Option<Veil>,
    /// The vehicles that travel.
    pub(crate) crafts: Vec<Craft>,
    /// What two flights are compared by.
    pub(crate) compare: Vec<Wanted>,
}

/// A picture, and where on it a place is.
#[derive(Clone)]
pub(crate) struct Shot {
    /// The picture.
    pub(crate) image: egui::ColorImage,
    /// How it was taken.
    pub(crate) sight: Sight,
    /// The moment it shows, in the seconds it was asked for with.
    pub(crate) seconds: f64,
}

/// What the file says; `None` until it is read.
type Said = Option<Arc<Contents>>;

/// What a view asks of the thread that draws it.
pub(crate) struct Host {
    /// The scene file.
    file: PathBuf,
    /// The view.
    view: ViewId,
    /// What the file says.
    contents: Arc<Mutex<Said>>,
    /// The pictures asked for and drawn.
    desk: Desk<View, Shot>,
}

/// Locks what the file says; a thread that panicked leaves it usable.
fn lock(contents: &Mutex<Said>) -> MutexGuard<'_, Said> {
    contents.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Host {
    /// Starts the thread that draws the scene file `file` for `view`.
    fn start(view: ViewId, file: PathBuf, context: &egui::Context) -> Self {
        let host = Self {
            file,
            view,
            contents: Arc::default(),
            desk: Desk::default(),
        };
        let (path, contents) = (host.file.clone(), Arc::clone(&host.contents));
        let theirs = context.clone();
        host.desk.start("3D view", context, move |desk| {
            draw(&path, &contents, desk, &theirs)
        });
        host
    }

    /// Returns what the scene file says, or why there is no picture; `None`
    /// while it is being read.
    pub(crate) fn contents(&self) -> Option<Result<Arc<Contents>, String>> {
        match self.desk.trouble() {
            Some(reason) => Some(Err(reason)),
            None => lock(&self.contents).clone().map(Ok),
        }
    }

    /// Asks for a picture, in place of one still waiting.
    pub(crate) fn ask(&self, picture: View) {
        self.desk.ask(self.view, picture);
    }

    /// Returns the last picture asked for.
    #[cfg(test)]
    pub(crate) fn asked(&self) -> Option<View> {
        self.desk.asked(self.view)
    }

    /// Returns the last picture drawn, once.
    pub(crate) fn picture(&self) -> Option<Shot> {
        self.desk.take(self.view)
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        self.desk.close();
    }
}

/// Reads the scene and draws what is asked for until the view is gone.
fn draw(
    file: &Path,
    contents: &Mutex<Said>,
    desk: &Desk<View, Shot>,
    context: &egui::Context,
) -> Result<(), String> {
    let scene = Scene::open(file)?;
    let studio = drawing::studio(context);
    let open = || {
        let renderer = Renderer::new(&studio, &scene)?;
        tracing::info!(file = %file.display(), device = renderer.device_name(), "a 3D view opened");
        Ok(renderer)
    };
    let renderer = open()?;
    *lock(contents) = Some(Arc::new(Contents {
        name: scene.name.clone(),
        wanted: scene.wanted().to_vec(),
        follows: scene.follows().to_vec(),
        veil: scene.veil().cloned(),
        crafts: scene.crafts().to_vec(),
        compare: scene.compare().to_vec(),
    }));
    context.request_repaint();
    desk.serve(context, renderer, open, |renderer, picture| {
        let shot = renderer.draw(&scene, &picture)?;
        Ok(Shot {
            image: drawing::image(&shot.picture),
            sight: shot.sight,
            seconds: picture.seconds,
        })
    })
}

/// The hosts of the views that are open.
type Hosts = BTreeMap<ViewId, Arc<Host>>;

/// Where the context keeps them.
fn hosts_id() -> egui::Id {
    egui::Id::new("scene_hosts")
}

/// Returns the host of the view `view`, which draws `file`; starts one when
/// it has none, or one for another file.
pub(crate) fn host(context: &egui::Context, view: ViewId, file: &Path) -> Arc<Host> {
    let known = context.data(|data| {
        data.get_temp::<Hosts>(hosts_id())
            .and_then(|hosts| hosts.get(&view).cloned())
    });
    if let Some(host) = known.filter(|host| host.file == file) {
        return host;
    }
    let host = Arc::new(Host::start(view, file.to_path_buf(), context));
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<Hosts>(hosts_id())
            .insert(view, Arc::clone(&host));
    });
    host
}

/// Ends the host of the view `view`: its next frame reads the file again.
pub(crate) fn forget(context: &egui::Context, view: ViewId) {
    context.data_mut(|data| {
        data.get_temp_mut_or_default::<Hosts>(hosts_id())
            .remove(&view);
    });
}

/// Ends the hosts of the views for which `open` is false.
pub(crate) fn tend(context: &egui::Context, open: impl Fn(ViewId) -> bool) {
    context.data_mut(|data| {
        if let Some(mut hosts) = data.get_temp::<Hosts>(hosts_id()) {
            let before = hosts.len();
            hosts.retain(|view, _| open(*view));
            if hosts.len() != before {
                data.insert_temp(hosts_id(), hosts);
            }
        }
    });
}
