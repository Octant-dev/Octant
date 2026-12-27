//! # Steady Room
//!
//! Keeps text that changes from moving what is beside it. A live number gains
//! and loses digits many times a second; a label that is as wide as its text
//! would push its neighbors each time. Here a place keeps the widest it has
//! been, so its neighbors stay where they are.
//!
//! The digits themselves are all of one width in both of the app's fonts (see
//! [`crate::theme::typography`]), so only the number of characters matters.
//! Prefer a layout that needs none of this: text that is right-aligned, or
//! that nothing follows, cannot push anything.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/steady.rs` | UI widgets | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`widest`] | fn | the most a place has needed so far |
//! | [`label`] | fn | a label that keeps the widest it has been |
//! | [`settled`], [`settled_now`] | fn | the room of a place that may become narrower again, and what it was last |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | egui's temporary memory |
//! | Used by | the top bar's live item; the Timeline's times; a plot's legend; the readouts |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// How long less room must be enough before a place gives the rest back,
/// seconds, so that a width does not flip between two values as a label changes
/// by a digit.
const SHRINK_AFTER: f64 = 0.75;

/// The room of a place that may become narrower again.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Room {
    /// The width in use.
    width: f32,
    /// Since when (egui time) less than that has been enough.
    less_since: Option<f64>,
}

impl Room {
    /// The room when `needed` is needed at the time `now`: more at once, less
    /// only once it has been enough for [`SHRINK_AFTER`].
    fn next(self, needed: f32, now: f64) -> Self {
        let since = self.less_since.unwrap_or(now);
        if needed < self.width && now - since < SHRINK_AFTER {
            return Self {
                less_since: Some(since),
                ..self
            };
        }
        Self {
            width: needed,
            less_since: None,
        }
    }
}

/// Where the room of the place `key` is kept.
fn room_id(key: impl egui::AsId) -> egui::Id {
    egui::Id::new(("settled_room", egui::Id::new(key)))
}

/// Returns the room the place `key` had last, if it has been shown.
pub(crate) fn settled_now(ctx: &egui::Context, key: impl egui::AsId) -> Option<f32> {
    let room = ctx.data(|data| data.get_temp::<Room>(room_id(key)));
    room.map(|room| room.width)
}

/// Returns the room of the place `key` when `needed` is needed: more at once,
/// less only once it has been enough for a while. Asks for a frame when another
/// room is in use from now on, or will be.
pub(crate) fn settled(ctx: &egui::Context, key: impl egui::AsId, needed: f32) -> f32 {
    let id = room_id(key);
    let now = ctx.input(|input| input.time);
    let last = ctx.data(|data| data.get_temp::<Room>(id));
    let room = last.map_or(
        Room {
            width: needed,
            less_since: None,
        },
        |last| last.next(needed, now),
    );
    if last.is_none_or(|last| (last.width - room.width).abs() > f32::EPSILON) {
        ctx.request_repaint();
    } else if let Some(since) = room.less_since {
        let rest = (SHRINK_AFTER - (now - since)).max(0.0);
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(rest));
    }
    ctx.data_mut(|data| data.insert_temp(id, room));
    room.width
}

/// Returns the most the place `key` has needed so far, `needed` included. It
/// starts over with the app, not with the data: a place that means something
/// new takes another key.
pub(crate) fn widest(ctx: &egui::Context, key: impl egui::AsId, needed: f32) -> f32 {
    let id = egui::Id::new(("steady_room", egui::Id::new(key)));
    let before = ctx.data(|data| data.get_temp::<f32>(id)).unwrap_or(0.0);
    if needed <= before {
        return before;
    }
    ctx.data_mut(|data| data.insert_temp(id, needed));
    needed
}

/// Shows `text` in the widest room the place `key` has needed, from its left
/// edge, or cut with `…` in what is left of `ui`.
pub(crate) fn label(
    ui: &mut egui::Ui,
    key: impl egui::AsId,
    text: impl Into<egui::WidgetText>,
) -> egui::Response {
    let text = text.into();
    let galley = text.clone().into_galley(
        ui,
        Some(egui::TextWrapMode::Extend),
        f32::INFINITY,
        egui::TextStyle::Body,
    );
    // Whole points, so rounding never cuts the last letter.
    let room = widest(ui.ctx(), key, galley.size().x.ceil()).min(ui.available_width());
    let size = egui::vec2(room, galley.size().y);
    ui.allocate_ui_with_layout(
        size,
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.set_min_size(size);
            ui.add(egui::Label::new(text).truncate())
        },
    )
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_place_keeps_the_widest_it_has_been() {
        let ctx = egui::Context::default();
        let seen: Vec<f32> = [10.0, 30.0, 20.0, 31.0]
            .into_iter()
            .map(|needed| widest(&ctx, "place", needed))
            .collect();
        assert_eq!(seen, [10.0, 30.0, 30.0, 31.0]);
        assert!(widest(&ctx, "another", 5.0) < 6.0);
    }

    #[test]
    fn a_room_grows_at_once_and_shrinks_only_after_a_while() {
        let wide = Room {
            width: 70.0,
            less_since: None,
        };
        let more = wide.next(80.0, 10.0);
        assert_eq!((more.width, more.less_since), (80.0, None));
        let waiting = wide.next(48.0, 10.0);
        assert_eq!((waiting.width, waiting.less_since), (70.0, Some(10.0)));
        assert_eq!(waiting.next(48.0, 10.5), waiting, "not yet");
        assert_eq!(waiting.next(48.0, 10.8).width.to_bits(), 48.0_f32.to_bits());
        assert_eq!(waiting.next(70.0, 10.3), wide, "needed again");
        // A width that flips from frame to frame leaves the room alone.
        let mut room = wide;
        for frame in 0..600_u32 {
            let needed = if frame % 2 == 0 { 62.0 } else { 70.0 };
            room = room.next(needed, f64::from(frame) / 60.0);
            assert!((room.width - 70.0).abs() < 0.01, "at frame {frame}");
        }
    }

    #[test]
    fn what_follows_a_label_stays_put_while_its_text_changes() {
        let ctx = egui::Context::default();
        let mut places = Vec::new();
        for text in ["1000 Hz", "9 Hz", "111 Hz", "888 Hz"] {
            let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
                ui.horizontal(|ui| {
                    label(ui, "rate", text);
                    places.push(ui.label("after").rect.left());
                });
            });
            output.textures_delta.clear();
        }
        assert!(
            places.iter().all(|left| (left - places[0]).abs() < 0.01),
            "{places:?}"
        );
    }
}
