//! # Application: Placement
//!
//! Watches where the window is, for what is remembered of it. A window at the
//! rectangle the settings file holds that is off every screen (a monitor was
//! unplugged) is found on its first normal frame and brought back; a place the
//! user chose is left.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/placement.rs` | Entry | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`WindowWatch`] | struct | what the frames have shown of the window |
//! | [`WindowWatch::see`] | fn | takes one frame, and returns whether the window is to be brought back |
//! | [`WindowWatch::to_remember`] | fn | what to write of the window at the close |
//! | [`sight`], [`Sighting`] | fn, enum | judges one frame |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`settings::window_fits`]; [`WindowRect`], [`WindowSettings`] |
//! | Used by | [`super`] (its `ui`), [`super::remember`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::settings::{self, WindowRect, WindowSettings};
use eframe::egui;

/// What one frame shows of where the window is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Sighting {
    /// Nothing to judge or remember: the window is not normal (maximized,
    /// minimized or full-screen), or its rectangle is not known yet.
    Skip,
    /// A normal window: its rectangle is remembered. It was judged before, or
    /// the monitor is not known and it cannot be.
    Keep,
    /// A normal window judged for the first time, and on the monitor: its
    /// rectangle is remembered and it is not judged again.
    Settle,
    /// A normal window with fewer than 100 by 100 points on the monitor: its
    /// rectangle is not remembered, and the window is moved onto the screen.
    Off,
}

/// Judges one frame: whether the window is `normal`, where its `outer`
/// rectangle is, and how large the `monitor` is. Until the window is normal
/// nothing is judged, however the session began; once it is judged
/// (`settled`) it is not judged again. Only a rectangle restored from the
/// settings file (`remembered`: the outer position is its position, within
/// [`RESTORE_SLACK`] points) can be `Off`; a place the user chose, such as a
/// second monitor, is never undone.
pub(crate) fn sight(
    settled: bool,
    normal: bool,
    outer: Option<egui::Rect>,
    monitor: Option<egui::Vec2>,
    remembered: Option<WindowRect>,
) -> Sighting {
    let (true, Some(outer)) = (normal, outer) else {
        return Sighting::Skip;
    };
    if settled {
        return Sighting::Keep;
    }
    match monitor {
        None => Sighting::Keep,
        Some(monitor) if restored(outer, remembered) && off_the_monitor(outer, monitor) => {
            Sighting::Off
        }
        Some(_) => Sighting::Settle,
    }
}

/// How far, in points, a window may be from its remembered position and still
/// be taken as restored there (the scales of two monitors round differently).
const RESTORE_SLACK: f32 = 8.0;

/// Returns whether `outer` is where the settings file put the window.
fn restored(outer: egui::Rect, remembered: Option<WindowRect>) -> bool {
    remembered.is_some_and(|rect| {
        (f64::from(outer.min.x) - rect.x).abs() <= f64::from(RESTORE_SLACK)
            && (f64::from(outer.min.y) - rect.y).abs() <= f64::from(RESTORE_SLACK)
    })
}

/// Returns whether a window whose outer rectangle is `outer` is off the
/// monitor that is `monitor` points across (see [`settings::window_fits`]).
fn off_the_monitor(outer: egui::Rect, monitor: egui::Vec2) -> bool {
    let rect = WindowRect {
        x: f64::from(outer.min.x),
        y: f64::from(outer.min.y),
        width: f64::from(outer.width()),
        height: f64::from(outer.height()),
    };
    !settings::window_fits(rect, Some((f64::from(monitor.x), f64::from(monitor.y))))
}

/// What the frames have shown of the window, for what is remembered of it at
/// the close.
#[derive(Default)]
pub(super) struct WindowWatch {
    /// The last normal (not maximized, minimized or full-screen) rectangle.
    rect: Option<WindowRect>,
    /// Whether the window was maximized, once the system has said.
    maximized: Option<bool>,
    /// Whether a normal frame has shown the window on the monitor: from then
    /// on the window is not judged again, wherever the user drags it.
    settled: bool,
    /// Whether a frame has shown the window maximized.
    seen_maximized: bool,
    /// Whether a frame has shown the window off the monitor: the rectangle
    /// the settings file holds is then not kept either.
    discard_saved: bool,
}

impl WindowWatch {
    /// Takes what a frame shows of the window, that was `remembered` at a
    /// rectangle. Returns whether the window is to be moved to the main
    /// screen, and then whether it is to be maximized there: it is, unless it
    /// was maximized before. Such a rectangle is not remembered.
    pub(super) fn see(
        &mut self,
        info: &egui::ViewportInfo,
        remembered: Option<WindowRect>,
    ) -> Option<bool> {
        if info.maximized.is_some() {
            self.maximized = info.maximized;
        }
        self.seen_maximized |= info.maximized == Some(true);
        let normal = [info.maximized, info.minimized, info.fullscreen]
            .into_iter()
            .all(|state| state != Some(true));
        let sighting = sight(
            self.settled,
            normal,
            info.outer_rect,
            info.monitor_size,
            remembered,
        );
        if sighting == Sighting::Off {
            // Never remembered: not this frame's, not the file's.
            self.rect = None;
            self.discard_saved = true;
            return Some(!self.seen_maximized);
        }
        if sighting != Sighting::Skip {
            if let (Some(outer), Some(inner)) = (info.outer_rect, info.inner_rect) {
                self.rect = Some(WindowRect {
                    x: f64::from(outer.min.x),
                    y: f64::from(outer.min.y),
                    width: f64::from(inner.width()),
                    height: f64::from(inner.height()),
                });
            }
        }
        self.settled |= sighting == Sighting::Settle;
        None
    }

    /// Returns what to remember of the window that was `saved`, or `None`
    /// when no frame has shown it.
    pub(super) fn to_remember(&self, saved: WindowSettings) -> Option<WindowSettings> {
        if self.rect.is_none() && self.maximized.is_none() {
            return None;
        }
        // The file's rectangle stays only while no frame has found the window
        // off the monitor; otherwise it goes from the file.
        let kept = saved.rect.filter(|_| !self.discard_saved);
        Some(WindowSettings {
            rect: self.rect.or(kept),
            maximized: self.maximized.unwrap_or(saved.maximized),
        })
    }
}
