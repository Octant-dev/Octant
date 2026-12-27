//! # Readouts: Hold
//!
//! Holds the digits of a card for a quarter of a second, so that they can be
//! read.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/hold.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Hold`] | struct | the digits a card shows and since when: [`Hold::apply`] |
//!
//! ## Pace
//!
//! A number's digits (its headline and the sample time under it) change at most
//! four times a second: they hold for 250 ms of the clock egui keeps, then take the
//! latest sample. The arc and the bar, and the color of the number, arc and bar,
//! follow the latest sample in every frame, so movement and a limit crossed are seen
//! at once. A state, an on/off value or text shows at once when it changes, and a
//! card whose pointer is over a linked plot shows the value at the pointer in every
//! frame, taking the latest sample at once and holding again when the pointer
//! leaves.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Card`] |
//! | Used by | [`super`] (kept in egui's memory, per card, not in the application state) |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;

/// How long a number's digits hold before the latest sample shows, in seconds.
const DIGITS_HOLD: f64 = 0.25;

/// The digits a card shows, held so they can be read: a number's headline
/// and sample time change at most once in [`DIGITS_HOLD`] seconds. What is
/// not a number (a state, an on/off value, a text, no data) shows at once, and
/// so does a card whose pointer is over a plot, and one whose pointer just
/// left (the hold starts again from the latest sample).
#[derive(Clone, Debug, Default)]
pub(super) struct Hold {
    /// The headline and the sample time shown.
    shown: Option<(String, String)>,
    /// The time, in seconds, they were taken from the card.
    since: f64,
    /// Whether the pointer was over a plot when they were taken.
    hovering: bool,
}

impl Hold {
    /// Gives `card` the digits it shows at `now` seconds, taking the latest
    /// ones into the hold when it is time. Returns the seconds until the
    /// latest ones may show, when they are being held back.
    pub(super) fn apply(&mut self, now: f64, card: &mut Card, hovering: bool) -> Option<f64> {
        let held = self.shown.as_ref().filter(|_| {
            !hovering
                && !self.hovering
                && card.number.is_some()
                && (0.0..DIGITS_HOLD).contains(&(now - self.since))
        });
        if let Some((value, time)) = held {
            card.value.clone_from(value);
            card.time.clone_from(time);
            return Some(DIGITS_HOLD - (now - self.since));
        }
        self.shown = Some((card.value.clone(), card.time.clone()));
        self.since = now;
        self.hovering = hovering;
        None
    }
}
