//! # 3D View: Jump
//!
//! Darkens the picture around a jump of the data, and says over it how much was
//! left out.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/jump.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`show`] | fn | darkens the picture at a moment, if there is a jump at it |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Devices`]; [`Contents::veil`] (the value that says there is one, and the words); [`note::middle`] |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::devices::Devices;
use crate::scene_host::Contents;
use crate::state::align::to_own;
use crate::ui::views::moment::{between, number};
use crate::ui::widgets::note;
use eframe::egui;
use octant_origin::{Channel, Timestamp};

/// How long the picture takes to grow dark before a jump, and light after it, in seconds.
const FADE: f64 = 0.4;

/// Darkens the picture in `area` when there is a jump of the data at the
/// moment `at`, and says what it is.
pub(super) fn show(
    ui: &egui::Ui,
    area: egui::Rect,
    devices: &Devices<'_>,
    contents: &Contents,
    at: Timestamp,
) {
    let Some((dark, text)) = veil(devices, contents, at) else {
        return;
    };
    let black = egui::Color32::BLACK.gamma_multiply(dark);
    ui.painter_at(area).rect_filled(area, 0.0, black);
    let white = egui::Color32::WHITE.gamma_multiply(dark);
    note::middle(ui, area, &text, white);
}

/// How dark the picture is at `channel`'s own time `at`, 0 to 1, and the value
/// that says why: dark while the value is not 0.
#[allow(clippy::cast_possible_truncation)]
fn darkness(channel: &Channel, at: Timestamp) -> Option<(f32, f64)> {
    let times = channel.times();
    let value = |index: usize| {
        channel
            .value(index)
            .and_then(number)
            .map(|(value, _)| value)
    };
    let last = times.partition_point(|time| *time <= at).checked_sub(1)?;
    let now = value(last)?;
    let on = now != 0.0;
    // Back to where it was turned on or off, if that is no longer ago than a fade.
    let mut first = last;
    while first > 0 && between(times[first], at) < FADE {
        let before = value(first - 1)?;
        if (before != 0.0) != on {
            let part = (between(times[first], at) / FADE) as f32;
            return Some(if on {
                (part, now)
            } else {
                (1.0 - part, before)
            });
        }
        first -= 1;
    }
    on.then_some((1.0, now))
}

/// How dark the picture is for a jump in the data at the moment `at`, and what
/// is said about it; `None` when it is not.
fn veil(devices: &Devices<'_>, contents: &Contents, at: Timestamp) -> Option<(f32, String)> {
    let veil = contents.veil.as_ref()?;
    let (source, channel) = devices.find(contents.wanted.get(veil.by)?, Some(at))?;
    let own = to_own(at, source.offset_ns);
    let (dark, value) = darkness(channel, own)?;
    Some((dark, veil.text.replace("{}", &format!("{value:.1}"))))
}

#[cfg(test)]
mod tests {
    use super::*;
    use octant_origin::ChannelId;

    /// `ms` milliseconds after the epoch.
    fn at(ms: i64) -> Timestamp {
        Timestamp::from_nanos(ms * 1_000_000)
    }

    #[test]
    fn the_picture_is_dark_around_a_jump_of_the_data() {
        let samples = [
            (0, 0.0),
            (1_000, 46.6),
            (2_000, 46.6),
            (3_000, 0.0),
            (4_000, 0.0),
        ];
        let id = ChannelId::parse("a/left_out").unwrap();
        let left_out = Channel::float(id, samples.map(|(ms, value)| (at(ms), value)));
        let dark = |ms| darkness(&left_out, at(ms));
        assert_eq!(dark(500), None);
        assert_eq!(dark(1_200), Some((0.5, 46.6)), "growing dark");
        assert_eq!(dark(1_900), Some((1.0, 46.6)));
        assert_eq!(dark(3_200), Some((0.5, 46.6)), "growing light");
        assert_eq!(dark(3_500), None);
    }
}
