//! # Readouts Figure
//!
//! How large the values of a view's cards are and where each goes: the number,
//! its unit, and the ring or the bar with it.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/readouts/figure.rs` | UI views | Arturo de los Rios | 2026-12-23 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Figures::new`] | fn | the sizes that all cards of a view share |
//! | [`Figures::place`] | fn | where the parts of one card's value go |
//! | [`Placed`] | struct | those places |
//! | [`unit_font`] | fn | the size of a unit's letters beside a number |
//! | [`SPARE`] | const | what a text is given more than its width |
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Card`], [`Sheet`], [`Parts`], [`gauge::arc_metrics`], [`steady::widest`], [`steady::settled`], [`crate::theme`] |
//! | Used by | [`super`] |
//!
//! ## Design
//!
//! **One size of number in a view.** Every number has the size the sheet's scale
//! asks for. If one of them is too wide for its card at that size, all are drawn
//! as small as that one needs, but never at less than half. Words, such as the
//! name of a state, may be long: one that does not fit is drawn smaller by
//! itself, and then cut.
//!
//! **The ring.** A ring goes around its number, as large as the widest number
//! that the ranges and limits of the view's gauges can show, so it does not
//! change with the digits and all gauges look the same. A card too low for a
//! ring around a number of nearly the common size (0.85 of it) has the ring, as
//! high as there is room, at its right edge, where a bar ends too, and the number
//! where every other card has it, in the common size: values are read down one left
//! edge, whatever is drawn with them.
//!
//! **Steady.** The size is chosen for the most characters each number has had, so
//! it does not change with the digits. The unit makes room for a longer number at
//! once, and comes back to a shorter one when that has lasted for a while.
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::card::Card;
use super::gauge;
use super::headline::headline;
use super::sheet::{Parts, Sheet, MIN_SCALE};
use crate::state::views::CardStyle;
use crate::theme;
use crate::ui::widgets::steady;
use eframe::egui;
use octant_origin::Value;

/// From a number to its unit, at full size.
const UNIT_GAP: f32 = 2.0;
/// Least space from a number to the ring at its right, at full size.
const RING_GAP: f32 = 10.0;
/// How much smaller than the others a number in a ring may be.
const NEARLY: f32 = 0.85;
/// What a text is given more than its width, so that it is never cut by the
/// rounding of a letter.
pub(crate) const SPARE: f32 = 4.0;
/// The least share of its size a number is drawn at to fit its card.
const LEAST: f32 = 0.5;
/// How high a ring is for each length of its radius: its lower quarter is open.
const RING_HEIGHT: f32 = 1.71;
/// The most of a card's width that half a ring after a number has.
const RING_SHARE: f32 = 0.15;

/// Where the parts of a card's value go.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Placed {
    /// The square of a gauge's arc.
    pub(crate) arc: Option<egui::Rect>,
    /// The track of a bar.
    pub(crate) bar: Option<egui::Rect>,
    /// The number or word.
    pub(crate) headline: egui::Rect,
    /// The unit, of a card with one.
    pub(crate) unit: Option<egui::Rect>,
    /// The size of the number's letters.
    pub(crate) size: f32,
}

/// Where the ring of a view's gauges is.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Ring {
    /// Around the number, whose letters have this `size`.
    Around {
        /// The ring's outer radius.
        radius: f32,
        /// The size of the number's letters.
        size: f32,
    },
    /// At the right edge of the card, after the number.
    After {
        /// The ring's outer radius.
        radius: f32,
    },
}

/// The sizes that the values of a view's cards share.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Figures {
    /// The size of the letters of every number.
    size: f32,
    /// The ring of every gauge.
    ring: Ring,
    /// The scale of the cards.
    scale: f32,
}

/// The size of a unit's letters beside a number of `size` in a card at `scale`:
/// it keeps its proportion, and is never below that of the smallest card's
/// title.
pub(crate) fn unit_font(scale: f32, size: f32) -> f32 {
    let full = theme::typography::TEXT_DISPLAY * scale;
    (theme::TEXT_CAPTION * scale * size / full).max(theme::TEXT_CAPTION * MIN_SCALE)
}

/// How large `text` is as a number of this `size`.
fn number(ui: &egui::Ui, text: &str, size: f32) -> egui::Vec2 {
    let font = egui::FontId::new(size, theme::typography::mono_medium());
    let painter = ui.painter();
    let words = painter.layout_no_wrap(text.to_owned(), font, egui::Color32::WHITE);
    words.size()
}

/// How large the unit of `card` is beside a number of `size`; `None` without
/// one.
fn unit(ui: &egui::Ui, card: &Card, scale: f32, size: f32) -> Option<egui::Vec2> {
    if card.unit.is_empty() {
        return None;
    }
    let font = egui::FontId::proportional(unit_font(scale, size));
    let painter = ui.painter();
    let words = painter.layout_no_wrap(card.unit.clone(), font, egui::Color32::WHITE);
    Some(words.size())
}

/// As many digits as `card` shows, as a width to be kept.
fn shown(card: &Card) -> f32 {
    card.value.chars().count() as f32
}

/// As many digits as the width `kept` says.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn digits(kept: f32) -> String {
    "0".repeat(kept as usize)
}

/// As many digits as `card` has shown at most.
fn widest(ui: &egui::Ui, card: &Card) -> String {
    let place = ("readout", ui.id(), &card.detail);
    digits(steady::widest(ui.ctx(), place, shown(card)))
}

/// As many digits as the unit of `card` leaves its number.
fn settled(ui: &egui::Ui, card: &Card) -> String {
    let place = ("readout_unit", ui.id(), &card.detail);
    digits(steady::settled(ui.ctx(), place, shown(card)))
}

/// How wide the number of `card` and its unit are at `size`.
fn row(ui: &egui::Ui, card: &Card, scale: f32, size: f32) -> f32 {
    let after = unit(ui, card, scale, size).map_or(0.0, |unit| UNIT_GAP * scale + unit.x);
    number(ui, &widest(ui, card), size).x + after
}

/// The largest size up to `size` at which what is `wide` there fits `room`, but
/// at least [`LEAST`] of it.
fn fitting(size: f32, wide: f32, room: f32) -> f32 {
    size * (room / wide.max(1.0)).clamp(LEAST, 1.0)
}

/// The outer radius of the smallest ring around a number of this size, corner
/// to corner, with a stroke's width to spare. The stroke grows with the ring, so
/// it is found by repeating.
fn ring_around(number: egui::Vec2) -> f32 {
    let corner = number.length() / 2.0;
    let mut radius = corner;
    for _ in 0..24 {
        let (thickness, middle) = gauge::arc_metrics(2.0 * radius);
        let (have, need) = (middle - thickness / 2.0, corner + thickness);
        if have >= need {
            break;
        }
        radius += need - have;
    }
    radius
}

/// The numbers a gauge can show: the ends of its range and its limits.
fn extremes(card: &Card) -> Vec<String> {
    let Some(gauge) = &card.gauge else {
        return Vec::new();
    };
    let span = gauge.high - gauge.low;
    let ticks = gauge.ticks.iter().map(|(at, _)| gauge.low + at * span);
    let ends = [gauge.low, gauge.high].into_iter().chain(ticks);
    ends.map(|end| headline(Value::Float(end))).collect()
}

impl Figures {
    /// The sizes for the values of `cards`, laid out by `sheet`, whose parts are
    /// as in `parts`.
    pub(crate) fn new(ui: &egui::Ui, cards: &[Card], sheet: &Sheet, parts: &Parts) -> Self {
        let scale = sheet.scale;
        let full = theme::typography::TEXT_DISPLAY * scale;
        let room = parts.content.width() - SPARE;
        // The size at which every number of these cards fits, with so much of
        // its card taken by something else.
        let common = |gauges: bool, taken: f32| {
            let some = cards.iter().filter(|card| card.numeric);
            let some = some.filter(|card| gauges == (card.style == CardStyle::Gauge));
            let sizes = some.map(|card| fitting(full, row(ui, card, scale, full), room - taken));
            sizes.fold(full, f32::min)
        };
        let others = common(false, 0.0);
        let radius = (parts.band.height() / RING_HEIGHT).min(room * RING_SHARE);
        let beside = common(true, 2.0 * radius + RING_GAP * scale).min(others);
        let ring = Self::around(ui, cards, parts, (scale, others))
            .filter(|(_, size)| *size >= others * NEARLY || *size >= beside)
            .map(|(radius, size)| Ring::Around { radius, size });
        let ring = ring.unwrap_or(Ring::After { radius });
        let size = match ring {
            Ring::Around { .. } => others,
            Ring::After { .. } => beside,
        };
        Self { size, ring, scale }
    }

    /// The radius of a ring around the widest number of the gauges among
    /// `cards`, and the size of that number's letters, at most `most`; `None`
    /// when a unit has no room under it.
    fn around(
        ui: &egui::Ui,
        cards: &[Card],
        parts: &Parts,
        (scale, most): (f32, f32),
    ) -> Option<(f32, f32)> {
        let gauges = || cards.iter().filter(|card| card.gauge.is_some());
        let texts: Vec<String> = gauges().flat_map(extremes).collect();
        let ring = |size: f32| {
            let sizes = texts.iter().map(|text| number(ui, text, size));
            let widest = sizes.fold(egui::Vec2::ZERO, egui::Vec2::max);
            (ring_around(widest), widest.y)
        };
        let room = (parts.band.width() / 2.0).min(parts.band.height() / RING_HEIGHT);
        let mut size = most;
        let (mut radius, mut high) = ring(size);
        for _ in 0..8 {
            if radius <= room {
                break;
            }
            size *= (room / radius).min(0.99);
            (radius, high) = ring(size);
        }
        let under = |unit: egui::Vec2| {
            let down = high / 2.0 + UNIT_GAP * scale + unit.y;
            egui::vec2(unit.x / 2.0, down).length() <= radius
        };
        let mut units = gauges().filter_map(|card| unit(ui, card, scale, size));
        (radius <= room && units.all(under)).then_some((radius, size))
    }

    /// Where the parts of the value of `card` go, whose parts are `parts`.
    pub(crate) fn place(&self, ui: &egui::Ui, card: &Card, parts: &Parts) -> Placed {
        let bar = parts.bar.filter(|_| card.style == CardStyle::Bar);
        if card.gauge.is_none() || card.style != CardStyle::Gauge {
            return self.line(ui, card, parts, (None, bar));
        }
        let square = |x: f32, radius: f32| {
            // Its open quarter leaves the middle of the ring over that of what
            // is drawn.
            let middle = egui::pos2(x, parts.band.center().y + 0.146 * radius);
            egui::Rect::from_center_size(middle, egui::Vec2::splat(2.0 * radius))
        };
        match self.ring {
            Ring::After { radius } => {
                let ring = square(parts.content.right() - radius, radius);
                self.line(ui, card, parts, (Some(ring), None))
            }
            Ring::Around { radius, size } => {
                let ring = square(parts.band.center().x, radius);
                let middle = ring.center();
                let headline = egui::Rect::from_center_size(middle, number(ui, &card.value, size));
                let unit = unit(ui, card, self.scale, size).map(|unit| {
                    let down = headline.height() / 2.0 + UNIT_GAP * self.scale + unit.y / 2.0;
                    egui::Rect::from_center_size(middle + egui::vec2(0.0, down), unit)
                });
                Placed {
                    arc: Some(ring),
                    bar: None,
                    headline,
                    unit,
                    size,
                }
            }
        }
    }

    /// The number of `card` and its unit side by side, from the left edge of its
    /// `parts`, with the ring after them or the bar under them.
    fn line(
        &self,
        ui: &egui::Ui,
        card: &Card,
        parts: &Parts,
        (arc, bar): (Option<egui::Rect>, Option<egui::Rect>),
    ) -> Placed {
        let from = parts.value.left_center();
        let taken = arc.map_or(0.0, |ring| ring.width() + RING_GAP * self.scale);
        let room = (parts.content.width() - taken - SPARE).max(0.0);
        let mut size = self.size;
        if !card.numeric {
            size = fitting(size, row(ui, card, self.scale, size), room);
        }
        let digits = number(ui, &settled(ui, card), size);
        let unit = unit(ui, card, self.scale, size);
        let after = unit.map_or(0.0, |unit| UNIT_GAP * self.scale + unit.x);
        let wide = digits.x.min((room - after).max(0.0));
        let headline = egui::Rect::from_min_size(
            egui::pos2(from.x, from.y - digits.y / 2.0),
            egui::vec2(wide, digits.y),
        );
        let unit = unit.map(|unit| {
            let from = egui::pos2(
                headline.right() + UNIT_GAP * self.scale,
                from.y - unit.y / 2.0,
            );
            egui::Rect::from_min_size(from, unit)
        });
        Placed {
            arc,
            bar,
            headline,
            unit,
            size,
        }
    }
}
