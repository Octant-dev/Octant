//! # Line
//!
//! One line of text in the room it has: how wide it is, and cut with `…` where
//! it is wider, instead of running into its neighbor.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/widgets/line.rs` | UI widgets | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`text_width`] | fn | how wide a text is |
//! | [`shortened`] | fn | what is left of a text that is wider than its room: its start, or as below where it is a channel and its source |
//! | [`on_two_lines`] | fn | the same on two lines: the label over its source |
//! | [`elided`], [`elided_middle`] | fn | a text laid out on one line, cut as [`shortened`] does or in its middle |
//! | [`is_cut`] | fn | whether it was |
//! | [`name`], [`file()`] | fn | a label cut to the room that is left, a file in its middle, which says all of it under the pointer |
//!
//! ## Design
//!
//! - **A file is cut in its middle.** The files of one test differ at the end,
//!   `hot fire run 1.csv` and `hot fire run 2.csv`, and begin with what they are.
//! - **A channel gives way to its source.** Two channels of one label have their
//!   source after it (see [`crate::state::names`]), and that is what tells them
//!   apart. So where such a name is cut the label is: `chamber pre… · bench 2`,
//!   and not `chamber pressure · ben…` twice. A source that would leave no room
//!   for the label is cut too, in its middle, as a file is.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`SOURCE_MARK`]; `egui` |
//! | Used by | [`crate::ui::views`] (legends, tables, cards, lists of channels), [`crate::ui::dock::tabs`], [`crate::ui::regions`] (the names of sources), [`super::field`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use crate::state::names::SOURCE_MARK;
use eframe::egui;
use std::sync::Arc;

/// What a cut text ends in.
const ELLIPSIS: char = '\u{2026}';
/// The least room for a label before its source, in heights of its letters.
const LEAST_LABEL: f32 = 3.0;
/// The least room for a label and a source that are both cut, in the same.
const LEAST_BOTH: f32 = 9.0;
/// The share of the room that a source gets which has not room for all of it.
const SOURCE_SHARE: f32 = 0.6;

/// Returns the width of `text` in `font`.
pub(crate) fn text_width(painter: &egui::Painter, text: &str, font: &egui::FontId) -> f32 {
    painter
        .layout_no_wrap(text.to_owned(), font.clone(), egui::Color32::WHITE)
        .size()
        .x
}

/// Lays `text` out on one line in `font` and `color`, cut as [`shortened`] does
/// where it would pass `max_width`.
pub(crate) fn elided(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let whole = cut(painter, text, font, color, max_width);
    if !whole.elided {
        return whole;
    }
    match before_source(painter, text, font, max_width) {
        Some(kept) => cut(painter, &kept, font, color, max_width),
        None => whole,
    }
}

/// Lays `text` out on one line in `font` and `color`; where it would pass
/// `max_width` it has `…` for its middle.
pub(crate) fn elided_middle(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let kept = without_middle(painter, text, font, max_width);
    cut(
        painter,
        kept.as_deref().unwrap_or(text),
        font,
        color,
        max_width,
    )
}

/// Returns what is shown of `text` on one line in `font` where it would pass
/// `max_width`: its start and `…`, or, of a channel's label and its source, the
/// start of the label, `…` and the source. Returns `None` when all of it fits.
pub(crate) fn shortened(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> Option<String> {
    let start = start_of(painter, text, font, max_width)?;
    Some(before_source(painter, text, font, max_width).unwrap_or(start))
}

/// Returns what is shown of `text`, a channel's label and its source, on two
/// lines of `max_width`: the start of the label over the source, which is cut in
/// its middle. Returns `None` when there is no source in it.
pub(crate) fn on_two_lines(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> Option<String> {
    let (label, source) = text.rsplit_once(SOURCE_MARK)?;
    let source = format!("{}{source}", SOURCE_MARK.trim_start());
    let label = start_of(painter, label, font, max_width).unwrap_or_else(|| label.to_owned());
    let source = without_middle(painter, &source, font, max_width).unwrap_or(source);
    Some(format!("{label}\n{source}"))
}

/// Returns the start of `text` that `max_width` has room for and `…`, or `None`
/// when all of it fits.
fn start_of(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> Option<String> {
    let galley = cut(painter, text, font, egui::Color32::WHITE, max_width);
    let letters = galley.rows.iter().flat_map(|row| &row.glyphs);
    let letters = letters.map(|glyph| glyph.chr);
    galley.elided.then(|| letters.collect())
}

/// Returns `text`, a channel's label and its source that pass `max_width`
/// together, with the label cut. Returns `None` when there is no source in it,
/// or no room for both.
fn before_source(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> Option<String> {
    let (label, source) = text.rsplit_once(SOURCE_MARK)?;
    let mark = text_width(painter, SOURCE_MARK, font);
    let wanted = mark + text_width(painter, source, font);
    let source = if wanted <= max_width - LEAST_LABEL * font.size {
        source.to_owned()
    } else if max_width < LEAST_BOTH * font.size {
        return None;
    } else {
        // All that a short label leaves, else its share.
        let left = max_width - text_width(painter, label, font);
        let room = left.max(max_width * SOURCE_SHARE) - mark;
        without_middle(painter, source, font, room).unwrap_or_else(|| source.to_owned())
    };
    let room = max_width - mark - text_width(painter, &source, font);
    let label = start_of(painter, label, font, room).unwrap_or_else(|| label.to_owned());
    Some(format!("{label}{SOURCE_MARK}{source}"))
}

/// Returns as much of the start and of the end of `text` as there is room for in
/// `max_width`, with `…` between them, or `None` when all of it fits.
fn without_middle(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    max_width: f32,
) -> Option<String> {
    let galley = cut(painter, text, font, egui::Color32::WHITE, f32::INFINITY);
    let width = galley.size().x;
    if width <= max_width {
        return None;
    }
    let glyphs = &galley.rows.first()?.glyphs;
    let room = max_width - text_width(painter, "\u{2026}", font);
    // The end takes half of the room, and the start what is left of it.
    let from = glyphs.partition_point(|glyph| glyph.pos.x < width - room / 2.0);
    let (start, end) = glyphs.split_at(from);
    let taken = end.first().map_or(0.0, |first| width - first.pos.x);
    let to = start.partition_point(|glyph| glyph.max_x() <= room - taken);
    let start: String = start[..to].iter().map(|glyph| glyph.chr).collect();
    let end: String = end.iter().map(|glyph| glyph.chr).collect();
    Some(format!(
        "{}{ELLIPSIS}{}",
        start.trim_end(),
        end.trim_start()
    ))
}

/// Lays `text` out on one line and cuts its end where it would pass `max_width`.
fn cut(
    painter: &egui::Painter,
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    max_width: f32,
) -> Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::simple_singleline(text.to_owned(), font.clone(), color);
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(0.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some(ELLIPSIS),
    };
    painter.layout_job(job)
}

/// Returns whether `galley`, made of `text` by [`elided`] or [`elided_middle`],
/// does not show all of it.
pub(crate) fn is_cut(galley: &egui::Galley, text: &str) -> bool {
    galley.elided || galley.text() != text
}

/// Adds the name `text` as a label, cut as [`shortened`] does to the width that
/// is left in `ui`, which senses `sense`. It is called `text` in full, and says so
/// under the pointer when it is cut.
pub(crate) fn name(
    ui: &mut egui::Ui,
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    sense: egui::Sense,
) -> egui::Response {
    let kept = shortened(ui.painter(), text, font, ui.available_width());
    add(ui, (text, kept), (font, color), sense)
}

/// Adds the name `text` of a file as a label, as [`name`] does but cut in its
/// middle.
pub(crate) fn file(
    ui: &mut egui::Ui,
    text: &str,
    font: &egui::FontId,
    color: egui::Color32,
    sense: egui::Sense,
) -> egui::Response {
    let kept = without_middle(ui.painter(), text, font, ui.available_width());
    add(ui, (text, kept), (font, color), sense)
}

/// Adds a label called `text` that shows what was `kept` of it, or all of it.
fn add(
    ui: &mut egui::Ui,
    (text, kept): (&str, Option<String>),
    (font, color): (&egui::FontId, egui::Color32),
    sense: egui::Sense,
) -> egui::Response {
    let shown = egui::RichText::new(kept.as_deref().unwrap_or(text));
    let shown = shown.font(font.clone()).color(color);
    let label = egui::Label::new(shown).extend().selectable(false);
    let response = ui.add(label.sense(sense));
    let enabled = ui.is_enabled();
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, enabled, text));
    if kept.is_some() {
        response.on_hover_text(text)
    } else {
        response
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Runs `check` with a painter and a font.
    fn with_painter(check: impl Fn(&egui::Painter, &egui::FontId)) {
        let context = egui::Context::default();
        let mut output = context.run_ui(egui::RawInput::default(), |ui| {
            check(ui.painter(), &egui::FontId::proportional(11.5));
        });
        output.textures_delta.clear();
    }

    /// What is shown of `galley`.
    fn shown(galley: &egui::Galley) -> String {
        assert_eq!(galley.rows.len(), 1, "one line");
        galley.rows[0].glyphs.iter().map(|g| g.chr).collect()
    }

    #[test]
    fn elided_text_never_passes_its_width() {
        with_painter(|painter, font| {
            let long = "a channel name far too long for the room it has in a narrow lane";
            for width in [20.0, 60.0, 140.0] {
                let galley = elided(painter, long, font, egui::Color32::WHITE, width);
                assert!(galley.size().x <= width + 1.0, "{width}: {galley:?}");
                assert!(shown(&galley).ends_with(ELLIPSIS), "cut with an ellipsis");
                assert!(is_cut(&galley, long));
            }
            let short = elided(painter, "p1", font, egui::Color32::WHITE, 140.0);
            assert_eq!(shown(&short), "p1", "what fits is not cut");
            assert!(!is_cut(&short, "p1"));
        });
    }

    #[test]
    fn the_source_that_tells_twins_apart_stays_whole() {
        with_painter(|painter, font| {
            let full = format!("chamber pressure{SOURCE_MARK}bench number 2");
            let whole = text_width(painter, &full, font);
            let of = |width: f32| {
                let galley = elided(painter, &full, font, egui::Color32::WHITE, width);
                assert!(galley.size().x <= width + 1.0, "{width}");
                assert_eq!(is_cut(&galley, &full), width < whole, "{width}");
                shown(&galley)
            };
            assert_eq!(of(whole + 1.0), full);
            let less = of(whole - 25.0);
            assert!(less.starts_with("chamber"), "{less}");
            assert!(less.ends_with("\u{2026} \u{b7} bench number 2"), "{less}");
            // A source too long to be kept whole keeps its start and its end.
            let both = of(120.0);
            assert!(both.starts_with("cha") && both.ends_with('2'), "{both}");
            assert_eq!(both.matches(ELLIPSIS).count(), 2, "{both}");
            // With no room for two pieces the end is cut, as that of any text.
            let least = of(40.0);
            assert!(
                least.starts_with("cha") && least.ends_with(ELLIPSIS),
                "{least}"
            );
            assert_eq!(least.matches(ELLIPSIS).count(), 1, "{least}");
        });
    }

    #[test]
    fn on_two_lines_the_source_keeps_its_end() {
        with_painter(|painter, font| {
            let full = format!("pressure{SOURCE_MARK}hot fire of the north stand, run 2");
            let shown = on_two_lines(painter, &full, font, 90.0).unwrap();
            let (label, source) = shown.split_once('\n').unwrap();
            assert_eq!(label, "pressure");
            assert!(source.starts_with(SOURCE_MARK.trim_start()), "{source}");
            assert!(
                source.contains(ELLIPSIS) && source.ends_with('2'),
                "{source}"
            );
            assert!(text_width(painter, source, font) <= 90.0, "{source}");
            assert_eq!(on_two_lines(painter, "pressure", font, 9.0), None);
        });
    }

    #[test]
    fn a_file_keeps_its_start_and_its_end() {
        with_painter(|painter, font| {
            let file = "hot fire 12 december run 1.csv";
            let whole = text_width(painter, file, font);
            let of = |width: f32| {
                let galley = elided_middle(painter, file, font, egui::Color32::WHITE, width);
                assert!(galley.size().x <= width + 1.0, "{width}");
                assert_eq!(is_cut(&galley, file), width < whole, "{width}");
                shown(&galley)
            };
            assert_eq!(of(whole + 1.0), file);
            let less = of(whole * 0.7);
            assert!(less.starts_with("hot fire"), "{less}");
            assert!(less.ends_with("run 1.csv"), "{less}");
            for part in 3..20_u8 {
                let shown = of(whole * f32::from(part) / 20.0);
                assert_eq!(shown.matches(ELLIPSIS).count(), 1, "{shown}");
            }
            let none = without_middle(painter, file, font, 5.0);
            assert_eq!(none.as_deref(), Some("\u{2026}"), "no room for a letter");
        });
    }

    #[test]
    fn a_short_label_leaves_its_room_to_the_source() {
        with_painter(|painter, font| {
            let full = format!("valve{SOURCE_MARK}hot_fire_12_december_run_1");
            let whole = text_width(painter, &full, font);
            let less = shortened(painter, &full, font, whole - 6.0).unwrap();
            assert!(
                less.starts_with(&format!("valve{SOURCE_MARK}hot_fire")),
                "{less}"
            );
            assert!(less.ends_with("_run_1"), "{less}");
            let shown = text_width(painter, &less, font);
            assert!(
                shown > whole - 6.0 - 2.0 * font.size,
                "no room is lost: {less}"
            );
        });
    }
}
