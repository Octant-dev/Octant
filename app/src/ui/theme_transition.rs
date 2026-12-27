//! # Theme Transition
//!
//! Cross-fades the whole window from the old color scheme to the new one,
//! so a theme switch is smooth instead of a hard cut.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/theme_transition.rs` | UI | Arturo de los Rios | 2026-11-11 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`ThemeTransition`] | struct | the state of a switch: idle, waiting for the snapshot, or fading |
//! | [`ThemeTransition::after_frame`] | fn | runs last in every frame: starts a switch, collects the snapshot of the old look, switches egui between frames, and paints the fade |
//! | [`fade_opacity`] | fn | the snapshot's opacity at a time into the fade, eased |
//! | [`FADE_SECONDS`] | const | how long the fade takes |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`theme::shows`], [`theme::show`]; [`ColorScheme`]; egui viewport screenshots, textures and layers |
//! | Used by | [`crate::app::OctantApp`] (calls `after_frame` every frame); [`crate::ui::UiState`] (owns one) |
//!
//! ## How the fade works
//!
//! Blending the two palettes frame by frame would re-lay out every string on
//! screen on every frame of the fade, because egui caches text layout by
//! color. Instead the old look is captured once and dissolved over the new
//! one: one snapshot, one theme switch, then only a textured rectangle whose
//! opacity changes.
//!
//! ```mermaid
//! stateDiagram-v2
//!     direction LR
//!     [*] --> Idle
//!     Idle --> Capturing: state's scheme ≠ egui's<br/>request a screenshot
//!     Capturing --> Fading: screenshot arrives<br/>switch egui between frames
//!     Capturing --> Idle: no screenshot after a few frames<br/>switch without a fade
//!     Fading --> Fading: paint the old look on top,<br/>opacity 1 → 0, eased
//!     Fading --> Idle: FADE_SECONDS elapsed
//!     Fading --> Capturing: switched again mid-fade
//! ```
//!
//! Every frame is drawn in one theme: the switch happens between passes (see
//! `OctantApp::ui`), and while it is pending the window keeps the old one.
//! When egui runs a frame twice, the switch also happens between its two
//! passes, so the kept pass is drawn in one theme too.
//! The snapshot covers the one expensive frame after the switch, so the user
//! sees the old look until the new one is ready, then a short dissolve.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::ColorScheme;
use crate::theme;
use eframe::egui;
use std::sync::Arc;

/// How long the old look takes to dissolve into the new one, in seconds.
/// Long enough to read as a transition, short enough not to wait for.
pub(crate) const FADE_SECONDS: f32 = 0.22;
/// Frames to wait for the snapshot before switching without a fade, for a
/// renderer that cannot take screenshots.
const SNAPSHOT_WAIT_FRAMES: u8 = 3;

/// Tags Octant's screenshot requests, so an unrelated screenshot is never
/// mistaken for the snapshot of a theme switch.
#[derive(Debug)]
struct SnapshotTag;

/// Where a theme switch is.
#[derive(Default)]
enum Phase {
    /// egui shows the state's scheme; nothing to do.
    #[default]
    Idle,
    /// A screenshot of the old look was requested `frames_waited` frames ago.
    Capturing {
        /// Frames since the request.
        frames_waited: u8,
    },
    /// egui shows the new scheme; the old look is painted on top, fading out.
    Fading {
        /// The old look.
        snapshot: egui::TextureHandle,
        /// `InputState::time` when the fade began.
        started: f64,
    },
}

/// The state of a theme switch, kept across frames by [`crate::ui::UiState`].
#[derive(Default)]
pub(crate) struct ThemeTransition {
    /// Where the switch is.
    phase: Phase,
}

impl ThemeTransition {
    /// Runs at the end of every frame, after the intents are applied, with
    /// the state's `scheme`: starts a switch when egui shows another scheme,
    /// switches egui once the snapshot of the old look has arrived (between
    /// passes, so no frame mixes the two themes), and paints the fade.
    ///
    /// egui may run a frame twice, discarding the first pass (for example
    /// when a widget's size changed). Only the first pass receives input
    /// events, the snapshot among them, so this runs in every pass: a
    /// snapshot that arrives in a discarded pass switches the theme between
    /// the two passes, and the kept pass draws the new theme under the fade.
    pub(crate) fn after_frame(&mut self, context: &egui::Context, scheme: ColorScheme) {
        let now = context.input(|input| input.time);
        self.phase = match std::mem::take(&mut self.phase) {
            Phase::Idle if theme::shows(context, scheme) => Phase::Idle,
            Phase::Idle => request_snapshot(context),
            Phase::Capturing { frames_waited } => {
                if theme::shows(context, scheme) {
                    // Switched back before the snapshot arrived.
                    Phase::Idle
                } else if let Some(image) = snapshot(context) {
                    let snapshot = context.load_texture(
                        "theme-transition-snapshot",
                        egui::ImageData::Color(image),
                        egui::TextureOptions::LINEAR,
                    );
                    theme::show(context, scheme);
                    Phase::Fading {
                        snapshot,
                        started: now,
                    }
                } else if frames_waited >= SNAPSHOT_WAIT_FRAMES {
                    theme::show(context, scheme);
                    Phase::Idle
                } else {
                    context.request_repaint();
                    Phase::Capturing {
                        frames_waited: frames_waited + 1,
                    }
                }
            }
            Phase::Fading { .. } if !theme::shows(context, scheme) => {
                // Switched again mid-fade: capture what is on screen now.
                request_snapshot(context)
            }
            Phase::Fading { snapshot, started } => {
                // `now - started` is a few tenths of a second, exact in f32.
                #[allow(clippy::cast_possible_truncation)]
                let opacity = fade_opacity((now - started) as f32);
                if opacity > 0.0 {
                    paint_snapshot(context, &snapshot, opacity);
                    context.request_repaint();
                    Phase::Fading { snapshot, started }
                } else {
                    Phase::Idle
                }
            }
        };
    }

    /// Returns `true` while a switch is capturing or fading.
    #[cfg(test)]
    pub(crate) fn is_active(&self) -> bool {
        !matches!(self.phase, Phase::Idle)
    }

    /// Returns `true` while the old look is fading out.
    #[cfg(test)]
    pub(crate) fn is_fading(&self) -> bool {
        matches!(self.phase, Phase::Fading { .. })
    }
}

/// Returns the snapshot's opacity `elapsed` seconds into the fade: `1` at
/// the start, `0` from [`FADE_SECONDS`] on, eased in and out (smoothstep) so
/// the dissolve starts and ends gently.
pub(crate) fn fade_opacity(elapsed: f32) -> f32 {
    let progress = (elapsed / FADE_SECONDS).clamp(0.0, 1.0);
    1.0 - progress * progress * (3.0 - 2.0 * progress)
}

/// Asks the renderer for a screenshot of the frame being finished, and
/// keeps frames coming until it arrives.
fn request_snapshot(context: &egui::Context) -> Phase {
    context.send_viewport_cmd(egui::ViewportCommand::Screenshot(egui::UserData::new(
        SnapshotTag,
    )));
    context.request_repaint();
    Phase::Capturing { frames_waited: 0 }
}

/// Returns the snapshot this frame received, if any.
fn snapshot(context: &egui::Context) -> Option<Arc<egui::ColorImage>> {
    context.input(|input| {
        input.events.iter().find_map(|event| match event {
            egui::Event::Screenshot {
                user_data, image, ..
            } if user_data
                .data
                .as_ref()
                .is_some_and(|data| data.is::<SnapshotTag>()) =>
            {
                Some(Arc::clone(image))
            }
            _ => None,
        })
    })
}

/// Paints `snapshot` over the whole window at `opacity`, above every panel,
/// window and popup.
fn paint_snapshot(context: &egui::Context, snapshot: &egui::TextureHandle, opacity: f32) {
    let layer = egui::LayerId::new(egui::Order::Tooltip, egui::Id::new("theme-transition"));
    context.layer_painter(layer).image(
        snapshot.id(),
        context.content_rect(),
        egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
        egui::Color32::WHITE.gamma_multiply(opacity),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_fade_starts_opaque_and_ends_transparent() {
        assert!((fade_opacity(0.0) - 1.0).abs() < f32::EPSILON);
        assert!(fade_opacity(FADE_SECONDS).abs() < f32::EPSILON);
        assert!(fade_opacity(FADE_SECONDS * 4.0).abs() < f32::EPSILON);
        assert!(
            (fade_opacity(FADE_SECONDS / 2.0) - 0.5).abs() < 1e-6,
            "halfway"
        );
    }

    #[test]
    fn the_fade_only_ever_decreases_and_eases_at_both_ends() {
        let samples: Vec<f32> = (0..=20)
            .map(|step| fade_opacity(FADE_SECONDS * step as f32 / 20.0))
            .collect();
        assert!(samples.windows(2).all(|pair| pair[1] <= pair[0]));
        let first_step = samples[0] - samples[1];
        let middle_step = samples[9] - samples[10];
        assert!(first_step < middle_step, "starts gently");
    }
}
