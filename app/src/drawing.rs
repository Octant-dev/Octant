//! # Drawing
//!
//! Lets a thread draw pictures for views: a view asks for one, the thread
//! draws the latest asked for, and the view takes it when it is done.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/drawing.rs` | App | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`studio`] | fn | the graphics device that every 3D view and map draws with |
//! | [`tend`] | fn | gives the device up when no view draws; called once a frame |
//! | [`Desk`] | struct | what views ask of a thread, and what it has drawn |
//! | [`Desk::start`] | fn | starts the thread and keeps why it ended, if it failed |
//! | [`Desk::trouble`] | fn | why there are no more pictures |
//! | [`Desk::ask`], [`Desk::take`] | fn | the view's side: asks for a picture; takes the last one drawn |
//! | [`Desk::serve`] | fn | the thread's side: draws what is asked for until the desk is closed |
//! | [`Desk::close`] | fn | ends the thread at its next picture |
//! | [`image`] | fn | a drawn picture as `egui` takes it |
//!
//! ## Design
//!
//! Only the latest picture a view asked for is drawn: one that waits when
//! another is asked for is dropped, so a slow graphics device shows fewer
//! pictures, never older ones, and the interface never waits for it. A picture
//! the same as the last asked for is not drawn again. Views that share a
//! thread are served in turn, so one that always asks does not hold up another.
//!
//! A graphics device can be lost, as when its driver is renewed. So when a
//! picture fails after others were drawn, what draws is opened anew and the
//! picture tried once more; only when that fails too is it said to the user.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`ViewId`] from `crate::state`; [`crate::worker::STOPPED`]; `egui` (the image; the context keeps the studio, and is asked for a frame when a picture is done); `octant_scene` (the studio, the picture) |
//! | Used by | [`crate::scene_host`], [`crate::map_host`]; [`crate::app`] (calls [`tend`]) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::ViewId;
use crate::worker::STOPPED;
use eframe::egui;
use octant_scene::{Picture, Studio};
use std::collections::BTreeMap;
use std::ops::Bound;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

/// Where the context keeps the studio.
fn studio_id() -> egui::Id {
    egui::Id::new("studio")
}

/// Returns the studio that every 3D view and map draws in: the first to draw
/// opens the graphics device there.
pub(crate) fn studio(context: &egui::Context) -> Studio {
    context.data_mut(|data| data.get_temp_mut_or_default::<Studio>(studio_id()).clone())
}

/// Lets go of the studio when `used` is false: the graphics device is given up
/// with the last thread that draws there.
pub(crate) fn tend(context: &egui::Context, used: bool) {
    if !used {
        context.data_mut(|data| data.remove::<Studio>(studio_id()));
    }
}

/// What the views and the thread hand each other.
struct Shared<Q, A> {
    /// The picture to draw next for each view.
    next: BTreeMap<ViewId, Q>,
    /// The last one each asked for.
    asked: BTreeMap<ViewId, Q>,
    /// The last one drawn for each, until the view takes it.
    drawn: BTreeMap<ViewId, A>,
    /// The view served last.
    served: Option<ViewId>,
    /// Whether the thread is to end.
    closed: bool,
    /// Why the thread ended before it was told to.
    trouble: Option<String>,
}

/// Where views ask for pictures, `Q`, and a thread leaves them, `A`.
pub(crate) struct Desk<Q, A>(Arc<(Mutex<Shared<Q, A>>, Condvar)>);

impl<Q, A> Clone for Desk<Q, A> {
    fn clone(&self) -> Self {
        Self(Arc::clone(&self.0))
    }
}

impl<Q, A> Default for Desk<Q, A> {
    fn default() -> Self {
        let shared = Shared {
            next: BTreeMap::new(),
            asked: BTreeMap::new(),
            drawn: BTreeMap::new(),
            served: None,
            closed: false,
            trouble: None,
        };
        Self(Arc::new((Mutex::new(shared), Condvar::new())))
    }
}

impl<Q: Clone + PartialEq, A> Desk<Q, A> {
    /// Locks the exchange; a thread that panicked leaves it usable.
    fn lock(&self) -> MutexGuard<'_, Shared<Q, A>> {
        self.0 .0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for a picture for `view`, in place of one still waiting.
    pub(crate) fn ask(&self, view: ViewId, picture: Q) {
        let mut shared = self.lock();
        if shared.asked.get(&view) != Some(&picture) {
            shared.asked.insert(view, picture.clone());
            shared.next.insert(view, picture);
            self.0 .1.notify_one();
        }
    }

    /// Returns the last picture `view` asked for.
    #[cfg(test)]
    pub(crate) fn asked(&self, view: ViewId) -> Option<Q> {
        self.lock().asked.get(&view).cloned()
    }

    /// Returns the last picture drawn for `view`, once.
    pub(crate) fn take(&self, view: ViewId) -> Option<A> {
        self.lock().drawn.remove(&view)
    }

    /// Returns why there are no more pictures; `None` while there may be.
    pub(crate) fn trouble(&self) -> Option<String> {
        self.lock().trouble.clone()
    }

    /// Draws with `draw` what is asked for, until the desk is closed; `context`
    /// is asked for a frame after each picture. `open` opens another of what
    /// is drawn with, when `drawer` fails after it has served.
    pub(crate) fn serve<D>(
        &self,
        context: &egui::Context,
        mut drawer: D,
        open: impl Fn() -> Result<D, String>,
        draw: impl Fn(&mut D, Q) -> Result<A, String>,
    ) -> Result<(), String> {
        let mut has_served = false;
        while let Some((view, picture)) = self.next() {
            let drawn = match draw(&mut drawer, picture.clone()) {
                Err(reason) if has_served => {
                    tracing::warn!(%reason, "a picture failed; what draws is opened anew");
                    drawer = open()?;
                    draw(&mut drawer, picture)?
                }
                drawn => drawn?,
            };
            has_served = true;
            self.lock().drawn.insert(view, drawn);
            context.request_repaint();
        }
        Ok(())
    }

    /// Waits for a picture to draw; `None` when the thread is to end.
    fn next(&self) -> Option<(ViewId, Q)> {
        let mut shared = self.lock();
        loop {
            if shared.closed {
                return None;
            }
            let after = shared.served.map_or(Bound::Unbounded, Bound::Excluded);
            let mut waiting = shared.next.range((after, Bound::Unbounded));
            let view = waiting.next().or_else(|| shared.next.iter().next());
            if let Some(view) = view.map(|(view, _)| *view) {
                shared.served = Some(view);
                return shared.next.remove(&view).map(|picture| (view, picture));
            }
            shared = self
                .0
                 .1
                .wait(shared)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// Lets go of the pictures of the views for which `open` is false.
    pub(crate) fn keep(&self, open: impl Fn(ViewId) -> bool) {
        let mut shared = self.lock();
        shared.next.retain(|view, _| open(*view));
        shared.asked.retain(|view, _| open(*view));
        shared.drawn.retain(|view, _| open(*view));
    }

    /// Returns whether the thread is told to end.
    #[cfg(test)]
    pub(crate) fn is_closed(&self) -> bool {
        self.lock().closed
    }

    /// Ends the thread at its next picture.
    pub(crate) fn close(&self) {
        self.lock().closed = true;
        self.0 .1.notify_one();
    }
}

impl<Q, A> Desk<Q, A>
where
    Q: Clone + PartialEq + Send + 'static,
    A: Send + 'static,
{
    /// Runs `work` on a thread called `name`. When it fails, why is there to
    /// be read as the desk's [`trouble`](Self::trouble), and `context` is asked
    /// for a frame; so it is when the thread cannot start or panics.
    pub(crate) fn start(
        &self,
        name: &str,
        context: &egui::Context,
        work: impl FnOnce(&Self) -> Result<(), String> + Send + 'static,
    ) {
        let (desk, context) = (self.clone(), context.clone());
        let started = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let ended = catch_unwind(AssertUnwindSafe(|| work(&desk)));
                if let Err(reason) = ended.unwrap_or_else(|_| Err(STOPPED.to_owned())) {
                    desk.fail(reason);
                    context.request_repaint();
                }
            });
        if let Err(error) = started {
            self.fail(format!("the thread did not start: {error}"));
        }
    }

    /// Keeps why there are no more pictures.
    fn fail(&self, reason: String) {
        tracing::warn!(%reason, "pictures cannot be drawn");
        self.lock().trouble = Some(reason);
    }
}

/// Returns `picture`, whose points are whole or empty, as `egui` takes it.
/// Threads call this, for it reads every point.
pub(crate) fn image(picture: &Picture) -> egui::ColorImage {
    let size = picture.size.map(|side| side as usize);
    egui::ColorImage::from_rgba_premultiplied(size, &picture.pixels)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    #[test]
    fn only_the_latest_is_drawn_and_views_are_served_in_turn() {
        let desk = Desk::<u32, u32>::default();
        let [a, b] = [ViewId(1), ViewId(2)];
        desk.ask(a, 1);
        desk.ask(a, 2);
        desk.ask(b, 10);
        assert_eq!(desk.next(), Some((a, 2)), "the first was dropped");
        // The first view asks again before the second was served.
        desk.ask(a, 3);
        assert_eq!(desk.next(), Some((b, 10)));
        assert_eq!(desk.next(), Some((a, 3)));
        // The same picture again is not drawn: only the end is left to wait for.
        desk.ask(a, 3);
        desk.close();
        assert_eq!(desk.next(), None);
    }

    /// Waits for what `look` returns.
    fn wait<T>(look: impl Fn() -> Option<T>) -> T {
        let mut found = None;
        crate::tests::wait_until("the thread", || {
            found = look();
            found.is_some().then_some(()).ok_or(String::new())
        });
        found.unwrap()
    }

    #[test]
    fn a_waiting_thread_wakes_for_a_picture_and_for_the_end() {
        let desk = Desk::<u32, u32>::default();
        let ended = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&ended);
        let context = egui::Context::default();
        desk.start("test", &context, move |desk| {
            let double = |(): &mut (), picture| Ok(picture * 2);
            let served = desk.serve(&egui::Context::default(), (), || Ok(()), double);
            done.store(true, Ordering::Relaxed);
            served
        });
        desk.ask(ViewId(1), 21);
        assert_eq!(wait(|| desk.take(ViewId(1))), 42);
        assert_eq!(desk.take(ViewId(1)), None, "it is taken once");
        desk.close();
        wait(|| ended.load(Ordering::Relaxed).then_some(()));
        assert_eq!(desk.trouble(), None);
    }

    #[test]
    fn what_draws_is_opened_anew_when_it_fails_after_it_has_served() {
        let desk = Desk::<u32, u32>::default();
        // The drawer opened first draws two pictures, the next one, then none.
        let left = Mutex::new(vec![0, 1]);
        let open = || left.lock().unwrap().pop().ok_or("no device".to_owned());
        let draw = |drawer: &mut u32, picture| {
            if *drawer == 0 {
                return Err("lost".to_owned());
            }
            *drawer -= 1;
            // The next is asked for as soon as this one is drawn.
            desk.ask(ViewId(1), picture + 1);
            Ok(picture)
        };
        desk.ask(ViewId(1), 1);
        let ended = desk.serve(&egui::Context::default(), 2, open, draw);
        assert_eq!(
            ended,
            Err("lost".to_owned()),
            "the third opened is of no use"
        );
        assert_eq!(desk.take(ViewId(1)), Some(3));
        assert!(left.lock().unwrap().is_empty());
    }

    #[test]
    fn a_first_picture_that_fails_is_not_tried_again() {
        let desk = Desk::<u32, u32>::default();
        desk.ask(ViewId(1), 1);
        let open = || panic!("nothing to be opened anew");
        let ended = desk.serve(&egui::Context::default(), (), open, |(), _| {
            Err("too large".to_owned())
        });
        assert_eq!(ended, Err("too large".to_owned()));
    }

    #[test]
    fn a_thread_that_fails_or_panics_says_why() {
        for (work, reason) in [
            ((|| Err("no device".to_owned())) as fn() -> _, "no device"),
            (|| panic!("a mistake"), STOPPED),
        ] {
            let desk = Desk::<u32, u32>::default();
            assert_eq!(desk.trouble(), None);
            desk.start("test", &egui::Context::default(), move |_| work());
            assert_eq!(wait(|| desk.trouble()), reason);
        }
    }

    #[test]
    fn the_studio_is_kept_while_a_view_draws() {
        let context = egui::Context::default();
        let kept = || context.data(|data| data.get_temp::<Studio>(studio_id()).is_some());
        let _ = studio(&context);
        tend(&context, true);
        assert!(kept());
        tend(&context, false);
        assert!(!kept());
    }
}
