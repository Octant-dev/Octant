//! # Screen Readers
//!
//! Says how often the window is described to the programs that read it aloud or
//! drive it, through the system's accessibility interface.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/app/reader.rs` | App | Arturo de los Rios | 2026-12-26 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Reader`] | struct | when the window was last described: `before` a pass says whether it will be, `after` one notes that it was |
//!
//! ## Why not every frame
//!
//! Once any program has asked, egui describes every widget in every frame, and
//! the system compares that with the frame before. Screen readers are not the only
//! ones that ask: other programs that watch the desktop do too. With live data on
//! 64 channels it took 4 ms of the 16 a frame has. So a window that draws all the
//! time is described ten times a second. A key, a click or something a screen
//! reader asks for is answered in the same frame, and the last frame before the
//! window comes to rest is always described.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui::Context::enable_accesskit` |
//! | Used by | [`crate::app::OctantApp`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;
use std::time::{Duration, Instant};

/// The time between two descriptions of a window that only draws.
const EVERY: Duration = Duration::from_millis(100);

/// When the window was last described; never, until a program asks.
#[derive(Debug, Default)]
pub(crate) struct Reader(Option<Instant>);

impl Reader {
    /// Decides, before the pass that takes `input` at `now`, whether it describes
    /// the window. One that does not asks for another when the next is due.
    pub(crate) fn before(&self, context: &egui::Context, input: &egui::RawInput, now: Instant) {
        // Until a program asks, egui decides: it is told by the window.
        let Some(described) = self.0 else {
            return;
        };
        let left = EVERY.saturating_sub(now.duration_since(described));
        if left.is_zero() || input.events.iter().any(is_answered) {
            context.enable_accesskit();
        } else {
            context.disable_accesskit();
            context.request_repaint_after(left);
        }
    }

    /// Notes at `now`, in the pass that draws `ui`, whether it describes the
    /// window.
    pub(crate) fn after(&mut self, ui: &egui::Ui, now: Instant) {
        if ui
            .ctx()
            .accesskit_node_builder(ui.unique_id(), |_| ())
            .is_some()
        {
            self.0 = Some(now);
        }
    }
}

/// Returns whether what follows `event` is described at once: all but the
/// pointer passing by.
fn is_answered(event: &egui::Event) -> bool {
    !matches!(
        event,
        egui::Event::PointerMoved(_)
            | egui::Event::MouseMoved(_)
            | egui::Event::PointerGone
            | egui::Event::MouseWheel { .. }
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs a pass with `events`, `ms` after `start`; returns whether it described
    /// the window, and in how many milliseconds it wants to be drawn again.
    fn pass(
        (context, reader): (&egui::Context, &mut Reader),
        events: Vec<egui::Event>,
        (start, ms): (Instant, u64),
    ) -> (bool, u128) {
        let now = start + Duration::from_millis(ms);
        let input = egui::RawInput {
            events,
            ..Default::default()
        };
        reader.before(context, &input, now);
        let mut output = context.run_ui(input, |ui| {
            ui.label("speed");
            reader.after(ui, now);
        });
        output.textures_delta.clear();
        let again = output.viewport_output[&egui::ViewportId::ROOT].repaint_delay;
        (
            output.platform_output.accesskit_update.is_some(),
            again.as_millis(),
        )
    }

    #[test]
    fn a_window_that_draws_all_the_time_is_described_ten_times_a_second() {
        let context = egui::Context::default();
        let mut reader = Reader::default();
        let start = Instant::now();
        let mut at = |ms| pass((&context, &mut reader), Vec::new(), (start, ms));
        assert!(!at(0).0, "no program has asked");
        assert!(!at(200).0, "nor since");
        context.enable_accesskit();
        assert!(at(210).0, "one asks");
        let frames = (1..=60).map(|frame| at(210 + frame * 1_000 / 60).0);
        assert_eq!(frames.filter(|described| *described).count(), 10);
    }

    #[test]
    fn a_key_is_answered_at_once_and_the_last_frame_is_described() {
        let context = egui::Context::default();
        context.enable_accesskit();
        let mut reader = Reader::default();
        let start = Instant::now();
        let mut at = |events, ms| pass((&context, &mut reader), events, (start, ms));
        // egui draws its first frames twice.
        for ms in [0, 200, 400] {
            assert!(at(Vec::new(), ms).0);
        }
        let moved = || vec![egui::Event::PointerMoved(egui::pos2(3.0, 4.0))];
        let (described, again) = at(moved(), 430);
        assert!(!described, "the pointer passing by");
        assert!(again <= 70, "drawn again when it is due: {again} ms");
        assert!(at(vec![egui::Event::Text("a".to_owned())], 440).0, "a key");
        assert!(!at(Vec::new(), 450).0);
        assert!(at(Vec::new(), 540).0, "due");
    }
}
