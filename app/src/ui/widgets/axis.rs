//! # Axis Ticks
//!
//! Picks "nice" tick positions (1, 2 or 5 times a power of ten) for a value
//! range and formats tick labels with just enough decimals to tell them
//! apart.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/axis.rs` | UI widgets | Arturo de los Rios | 2026-11-17 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Ticks`] | struct | the values marked along an axis and the step between them: [`Ticks::of`] for about a count, [`Ticks::spaced`] for a length on the screen |
//! | [`Ticks::labelled`], [`Ticks::text`] | fn | each value with its label, with the decimals the step needs; the labels in one line |
//! | [`label_under`] | fn | paints the label of a tick under an axis, all of it inside the panel |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | `egui` (paints a label) |
//! | Used by | [`crate::ui::views::plot::axes`], [`crate::ui::views::xy`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use eframe::egui;

/// Most ticks ever returned, whatever the range.
const MAX_TICKS: usize = 200;
/// The least room between a label under an axis and the edge of its panel.
const EDGE: f32 = 2.0;

/// The values marked along an axis.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Ticks {
    /// The distance from each value to the next.
    pub(crate) step: f64,
    /// The values, in rising order.
    pub(crate) values: Vec<f64>,
}

impl Ticks {
    /// Returns the ticks inside `min..=max`, aiming for about `target` of
    /// them. An empty, inverted or non-finite range has no ticks.
    pub(crate) fn of((min, max): (f64, f64), target: usize) -> Self {
        let span = max - min;
        if !(span.is_finite() && span > 0.0) || target == 0 {
            return Self::default();
        }
        let raw = span / target as f64;
        let magnitude = 10_f64.powf(raw.log10().floor());
        let step = [1.0, 2.0, 5.0, 10.0]
            .into_iter()
            .map(|factor| factor * magnitude)
            // A step that fits but for the last bit of the division fits.
            .find(|&step| step >= raw * (1.0 - 1e-9))
            .unwrap_or(10.0 * magnitude);
        let first = (min / step).ceil();
        let values = (0..MAX_TICKS)
            .map(|index| (first + index as f64) * step)
            .take_while(|&value| value <= max + step * 1e-9)
            .collect();
        Self { step, values }
    }

    /// Returns the ticks of `range` along `length` points of the screen,
    /// about `spacing` points apart.
    pub(crate) fn spaced(range: (f64, f64), length: f32, spacing: f32) -> Self {
        // An axis is at most a few thousand points long: the count is small.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let target = (length / spacing).max(1.0) as usize;
        Self::of(range, target)
    }

    /// Returns each value with its label.
    pub(crate) fn labelled(&self) -> impl Iterator<Item = (f64, String)> + '_ {
        self.values
            .iter()
            .map(|value| (*value, label(*value, self.step)))
    }

    /// Returns the labels in one line, as the axis is read out: `0, 50, 100`.
    pub(crate) fn text(&self) -> String {
        let labels: Vec<String> = self.labelled().map(|(_, label)| label).collect();
        labels.join(", ")
    }
}

/// Paints `label` centered under the point `at` of an axis. At the edge of what
/// `painter` shows it moves in by a few points rather than being cut. Returns
/// where it is.
pub(crate) fn label_under(
    painter: &egui::Painter,
    at: egui::Pos2,
    label: String,
    font: egui::FontId,
    color: egui::Color32,
) -> egui::Rect {
    let label = painter.layout_no_wrap(label, font, color);
    let within = painter.clip_rect().x_range();
    let most = within.max - EDGE - label.size().x;
    let left = (at.x - label.size().x / 2.0)
        .min(most)
        .max(within.min + EDGE);
    let place = egui::Rect::from_min_size(egui::pos2(left, at.y), label.size());
    painter.galley(place.min, label, color);
    place
}

/// Formats `value` with as many decimals as `step` needs.
fn label(value: f64, step: f64) -> String {
    let decimals = if step > 0.0 && step < 1.0 {
        // Clippy: the value is a small positive count of decimals.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let decimals = (-step.log10()).ceil().max(0.0) as usize;
        decimals.min(9)
    } else {
        0
    };
    let text = format!("{value:.decimals$}");
    if text.starts_with('-') && text.trim_start_matches(['-', '0', '.']).is_empty() {
        text[1..].to_owned()
    } else {
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_label_at_the_edge_of_the_panel_moves_in_and_is_not_cut() {
        let context = egui::Context::default();
        let panel = egui::Rect::from_min_size(egui::pos2(100.0, 0.0), egui::vec2(200.0, 40.0));
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter().with_clip_rect(panel);
            let place = |x: f32, label: &str| {
                let font = egui::FontId::monospace(11.0);
                let (at, color) = (egui::pos2(x, 20.0), egui::Color32::WHITE);
                label_under(&painter, at, label.to_owned(), font, color)
            };
            let middle = place(200.0, "30 s");
            assert!((middle.center().x - 200.0).abs() < 0.01, "{middle}");
            for x in [100.0, 300.0] {
                let edge = place(x, "1234 s");
                assert!(panel.contains_rect(edge), "{edge}");
                assert!((edge.center().x - x).abs() < edge.width(), "{edge}");
            }
        });
        output.textures_delta.clear();
    }

    #[test]
    fn ticks_are_nice_multiples_inside_the_range() {
        let Ticks { step, values } = Ticks::of((0.3, 9.7), 5);
        assert!((step - 2.0).abs() < 1e-12);
        assert_eq!(values, [2.0, 4.0, 6.0, 8.0]);
    }

    #[test]
    fn a_step_that_just_fits_is_taken() {
        // 0.45 - 0.35 is a little more than 0.1, so half of it is no 0.05.
        let Ticks { step, values } = Ticks::of((0.35, 0.45), 2);
        assert!((step - 0.05).abs() < 1e-12, "{step}");
        assert_eq!(values.len(), 3, "{values:?}");
    }

    #[test]
    fn degenerate_ranges_have_no_ticks() {
        assert_eq!(Ticks::of((1.0, 1.0), 5), Ticks::default());
        assert_eq!(Ticks::of((2.0, 1.0), 5), Ticks::default());
        assert_eq!(Ticks::of((0.0, f64::NAN), 5), Ticks::default());
        assert_eq!(Ticks::of((0.0, 1.0), 0), Ticks::default());
    }

    #[test]
    fn labels_use_the_decimals_of_the_step() {
        assert_eq!(label(2.0, 1.0), "2");
        assert_eq!(label(0.25, 0.05), "0.25");
        assert_eq!(label(-0.0, 0.1), "0.0");
        assert_eq!(label(1500.0, 500.0), "1500");
    }

    #[test]
    fn an_axis_has_about_a_tick_for_each_spacing_and_reads_out_its_labels() {
        let ticks = Ticks::spaced((0.0, 100.0), 176.0, 44.0);
        assert_eq!(ticks, Ticks::of((0.0, 100.0), 4));
        assert_eq!(ticks.text(), "0, 50, 100");
        let short = Ticks::spaced((0.0, 100.0), 10.0, 44.0);
        assert_eq!(short.text(), "0, 100", "never without a scale");
    }
}
