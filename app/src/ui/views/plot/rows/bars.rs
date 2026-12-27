//! # Plot Rows: Bars
//!
//! Draws an on/off or state row as bands, one for each run.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/plot/rows/bars.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`draw`] | fn | the runs by the row's highlight, the busy stretches and those with no data |
//!
//! **Bars.** With no highlight every segment is a 16 pt band at 8 % with its
//! label. With a highlight, the highlighted segments are the trace color at
//! 30 % with no outline and a bright label; the others stay, a low 10 pt bar
//! at 4.5 % with a muted label (Shown), or only a 10 % hairline (Only). An
//! on/off channel highlights `true` until told otherwise.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Row`], [`Over`]; [`Item`]; [`super::busy`]; [`no_data`]; [`line::elided`] |
//! | Used by | [`super::draw_row`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::pieces::Item;
use super::{busy, label_of, Over, Row};
use crate::theme;
use crate::ui::views::plot::gaps::no_data;
use crate::ui::views::plot::paint::{hline, tint, SMALL_TEXT};
use crate::ui::views::plot::role::Role;
use crate::ui::widgets::line;
use eframe::egui;
use octant_origin::Timestamp;
use std::sync::Arc;

/// Half the height of a segment band.
const BAND_HALF: f32 = 8.0;
/// Width of the line under a segment that says which flight it is of.
const FLIGHT_LINE: f32 = 1.5;
/// Half the height of a low (not highlighted) segment.
const LOW_HALF: f32 = 5.0;
/// What a label keeps free in its segment.
const MARGIN: f32 = 8.0;

/// Draws a row as bands. A state the user gave a color keeps it whether it is
/// highlighted or not, fainter when not.
pub(super) fn draw(
    painter: &egui::Painter,
    row: &Row<'_>,
    over: &Over<'_>,
    runs: &[Item],
    missing: &[(Timestamp, Timestamp)],
) {
    let palette = theme::active_palette(painter.ctx());
    let middle = row.top + row.height / 2.0;
    let band = |(left, right): (f32, f32)| {
        egui::Rect::from_min_max(
            egui::pos2(left, middle - BAND_HALF),
            egui::pos2(right, middle + BAND_HALF),
        )
    };
    for item in runs {
        match item {
            Item::Run(run) => {
                if let Some((left, right)) = over.span(run.from, run.to) {
                    let label = label_of(row.item.channel, run.code);
                    segment(painter, row, band(segment_x(left, right)), label);
                }
            }
            Item::Busy { from, to, states } => {
                if let Some(span) = over.span(*from, *to) {
                    busy(painter, band(span), *states, row.item.color(palette));
                }
            }
        }
    }
    for (left, right) in missing
        .iter()
        .filter_map(|(from, to)| over.span(*from, *to))
    {
        no_data(
            painter,
            band((left + 1.0, (right - 1.0).max(left + 1.0))),
            true,
        );
    }
}

/// Draws the run of the state `label` in `rect`, as the row's highlight has it.
fn segment(painter: &egui::Painter, row: &Row<'_>, rect: egui::Rect, label: &str) {
    let palette = theme::active_palette(painter.ctx());
    let color = row.state_color(label, palette);
    let custom = row.highlight.color_of(label).is_some();
    // The fill of a run that is not highlighted: faint in its own color, or
    // fainter in none.
    let fill = |own: f32, neutral: f32| {
        if custom {
            color.gamma_multiply(own)
        } else {
            tint(palette.text_primary, neutral)
        }
    };
    let write = |font: egui::FontId, color: egui::Color32| {
        if let Some(text) = label_in(painter, label, &font, color, rect.width()) {
            let clipped = painter.with_clip_rect(rect.intersect(painter.clip_rect()));
            let at = egui::pos2(rect.left() + 6.0, rect.center().y - text.size().y / 2.0);
            clipped.galley(at, text, color);
        }
    };
    if row.highlight.states.is_empty() {
        painter.rect_filled(rect, theme::SMALL_RADIUS, fill(0.22, 0.08));
        write(egui::FontId::monospace(SMALL_TEXT), palette.text_secondary);
    } else if row.highlight.states.contains(label) {
        painter.rect_filled(rect, theme::SMALL_RADIUS, color.gamma_multiply(0.30));
        let medium = theme::typography::mono_medium();
        write(egui::FontId::new(SMALL_TEXT, medium), palette.text_primary);
    } else if row.highlight.only {
        let faint = tint(palette.text_primary, 0.10);
        hline(painter, rect.center().y, rect.left(), rect.right(), faint);
    } else {
        let low = rect.shrink2(egui::vec2(0.0, BAND_HALF - LOW_HALF));
        painter.rect_filled(low, theme::SMALL_RADIUS, fill(0.14, 0.045));
        write(egui::FontId::monospace(9.5), palette.text_muted);
    }
    // The rows of two flights are alike: a line under each says whose it is.
    if matches!(row.item.role, Role::Of(_)) {
        painter.line_segment(
            [rect.left_bottom(), rect.right_bottom()],
            egui::Stroke::new(FLIGHT_LINE, row.item.color(palette)),
        );
    }
}

/// Returns the x range a run spanning `left..right` is drawn over in Bars: a
/// 1 pt inset on each side when it is 3 pt or wider, and never narrower than
/// 1 pt, centred on its span, so a run of one or two pixels is a mark and not
/// nothing.
fn segment_x(left: f32, right: f32) -> (f32, f32) {
    let span = right - left;
    let width = (span - 2.0).max(1.0);
    let start = left + (span - width) / 2.0;
    (start, start + width)
}

/// Lays out `label` for a segment `width` wide, with [`MARGIN`]: whole when it
/// fits, else cut with `…`. Returns `None` when not one letter fits, since a
/// sliver holds no text.
fn label_in(
    painter: &egui::Painter,
    label: &str,
    font: &egui::FontId,
    color: egui::Color32,
    width: f32,
) -> Option<Arc<egui::Galley>> {
    if label.is_empty() || width <= MARGIN {
        return None;
    }
    let text = line::elided(painter, label, font, color, width - MARGIN);
    let letters: usize = text.rows.iter().map(|row| row.glyphs.len()).sum();
    (!text.elided || letters > 1).then_some(text)
}

#[cfg(test)]
mod tests {
    use super::super::pieces::items;
    use super::*;
    use octant_origin::{Channel, ChannelId};

    #[test]
    fn a_label_too_wide_for_its_segment_is_cut_with_an_ellipsis_or_left_out() {
        let context = egui::Context::default();
        let font = egui::FontId::monospace(SMALL_TEXT);
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            let painter = ui.painter();
            let wide = |text: &str| line::text_width(painter, text, &font);
            let shown = |label: &str, width: f32| {
                let text = label_in(painter, label, &font, egui::Color32::WHITE, width)?;
                assert!(text.size().x + MARGIN <= width, "{label} in {width}");
                let letters = text.rows[0].glyphs.iter().map(|glyph| glyph.chr);
                Some(letters.collect::<String>())
            };
            let whole = shown("MASKED", wide("MASKED") + 20.0);
            assert_eq!(whole.as_deref(), Some("MASKED"), "a wide segment");
            let cut = shown("MASKED", wide("M…") + 9.0);
            assert_eq!(cut.as_deref(), Some("M…"), "room for one letter");
            let more = shown("MASKED", wide("MAS…") + 9.0);
            assert_eq!(more.as_deref(), Some("MAS…"), "as many as fit");
            assert_eq!(shown("MASKED", wide("M…")), None);
            assert_eq!(shown("MASKED", 10.0), None, "a sliver");
            assert_eq!(shown("", 500.0), None, "no label");
        });
        output.textures_delta.clear();
    }

    #[allow(clippy::cast_sign_loss)]
    #[test]
    fn a_run_is_never_drawn_zero_wide() {
        for (span, expected) in [
            (0.5_f32, 1.0_f32),
            (1.0, 1.0),
            (2.0, 1.0),
            (3.0, 1.0),
            (10.0, 8.0),
        ] {
            let (left, right) = segment_x(100.0, 100.0 + span);
            assert!(
                (right - left - expected).abs() < 1e-4,
                "{span} px gives {}",
                right - left
            );
            assert!(
                (f32::midpoint(left, right) - (100.0 + span / 2.0)).abs() < 1e-4,
                "centred"
            );
        }
        // Changes every 1.5 px: every run keeps a width.
        let channel = Channel::state(
            ChannelId::parse("a/s").unwrap(),
            ["A", "B"].map(String::from).to_vec(),
            (0..400_i64).map(|n| (Timestamp::from_nanos(n * 1_000_000), (n % 2) as u32)),
        )
        .unwrap();
        // 400 ms over 266 px: 1.5 px a run, so no column is crowded.
        let range = Timestamp::from_nanos(0)..=Timestamp::from_nanos(399_000_000);
        let drawn = items(&channel, &range, 266);
        assert!(
            drawn.len() > 300,
            "runs, not a busy stretch: {}",
            drawn.len()
        );
        for item in &drawn {
            if let Item::Run(run) = item {
                let left = (run.from.as_nanos() as f32) * 266.0 / 399e6;
                let right = (run.to.as_nanos() as f32) * 266.0 / 399e6;
                let (a, b) = segment_x(left, right);
                assert!(b - a >= 1.0 - 1e-4, "{run:?}");
            }
        }
    }
}
