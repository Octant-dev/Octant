//! # Two Flights in a 3D View
//!
//! What a 3D view says of two flights compared: a card with how high each is and
//! how far they are apart, and a mark with its letter where each is.
//!
//! | File | Component | Author | Created |
//! |---|---|---|---|
//! | `app/src/ui/views/scene/versus.rs` | UI views | Arturo de los Rios | 2026-12-24 |
//!
//! ## Interface
//!
//! | Item | Kind | Description |
//! |---|---|---|
//! | [`Versus`] | struct | the two flights at a moment |
//! | [`pair`] | fn | the vehicle that both have then |
//! | [`Board::card`] | fn | the card |
//! | [`Board::tags`] | fn | the marks |
//!
//! ## Design
//!
//! **The moment** is the one shown, or that of the path under the pointer, so
//! the card can be read all along the way without moving the views.
//!
//! **The same vehicle.** A flight may have several that travel. Those compared
//! are the last of the scene file that both flights have on their own by then:
//! the rocket at first, and the spacecraft once it has left the rocket in both.
//!
//! **Which came first.** Each phase that both have begun by then says how much
//! later it came in the second flight; the newest of them is shown.
//!
//! ## Dependencies
//!
//! | Direction | Items |
//! |---|---|
//! | Uses | [`Board`], [`Craft`], [`Flight`]; [`Fix`]; the dark theme's flight colors; `egui` (painting) |
//! | Used by | [`super`] |
//!
//! ## Copyright
//!
//! Copyright (c) 2026 Arturo de los Rios.
//! Licensed under MIT OR Apache-2.0; see `LICENSE-MIT` and `LICENSE-APACHE`.

use super::marks::{time_text, weaker, Board, EDGE, PAD};
use super::path::{Craft, Flight};
use crate::state::align::to_own;
use crate::state::flights::Side;
use crate::state::positions::meters;
use crate::theme;
use crate::theme::palette::DARK;
use crate::ui::views::plot::text::number_with_unit;
use crate::ui::views::track::Fix;
use crate::ui::views::tracks::altitude_text;
use crate::ui::widgets::steady;
use eframe::egui;
use octant_origin::Timestamp;

/// The letters of a difference.
const DIFFERENCE: &str = "B \u{2212} A";
/// Metres of one degree of latitude.
const DEGREE: f64 = 111_195.0;
/// Height of a row of the card, points.
const ROW: f32 = 19.0;
/// Side of the square with a flight's letter, points.
const LETTER: f32 = 15.0;
/// From what a row says to its value, points.
const GAP: f32 = 18.0;
/// From a vehicle to its mark, points.
const AWAY: egui::Vec2 = egui::vec2(20.0, 26.0);

/// The two flights at a moment.
pub(crate) struct Versus<'a> {
    /// What they are called.
    pub(crate) names: [&'a str; 2],
    /// The vehicle compared, in each.
    pub(crate) pair: Option<[&'a Craft<'a>; 2]>,
    /// The moment, in the views' time.
    pub(crate) at: Timestamp,
    /// Where the seconds of the views begin, nanoseconds.
    pub(crate) start: i64,
}

/// Returns the vehicle to compare at the moment `at`, in the first flight and in
/// the second: the last of `crafts` that both have on its own by then.
pub(crate) fn pair<'a>(crafts: &'a [Craft<'a>], at: Timestamp) -> Option<[&'a Craft<'a>; 2]> {
    let of = |side| {
        let there = move |craft: &&Craft<'_>| craft.side == Some(side) && craft.there(at).is_some();
        crafts.iter().filter(there)
    };
    let both = of(Side::A).filter_map(|a| {
        let b = of(Side::B).find(|b| b.number == a.number)?;
        Some([a, b])
    });
    both.max_by_key(|[a, _]| a.number)
}

/// How far two places are from each other in a straight line, m.
fn apart(a: &Fix, b: &Fix) -> f64 {
    let b = b.beside(a);
    let radius = DEGREE.to_degrees();
    let [north, east] = [b.latitude - a.latitude, b.longitude - a.longitude].map(f64::to_radians);
    let [from, to] = [a, &b].map(|fix| fix.latitude.to_radians().cos());
    // The square of half the straight line between them on a ball of radius 1.
    let half = (north / 2.0).sin().powi(2) + from * to * (east / 2.0).sin().powi(2);
    let [low, high] = [a.altitude, b.altitude].map(|up| radius + up);
    ((high - low).powi(2) + 4.0 * low * high * half).sqrt()
}

/// Says a length in metres, or in kilometres when it is long.
fn length(meters: f64) -> String {
    let size = meters.abs();
    if size >= 9_995.0 {
        format!("{:.1} km", size / 1_000.0)
    } else if size >= 999.5 {
        format!("{:.2} km", size / 1_000.0)
    } else if size >= 99.95 {
        format!("{size:.0} m")
    } else {
        format!("{size:.1} m")
    }
}

/// `text` of the size of `value`, with its sign.
fn signed(value: f64, text: &str) -> String {
    let sign = if value < 0.0 { '\u{2212}' } else { '+' };
    format!("{sign}{text}")
}

/// How much higher the vehicle is in the second flight, in the unit of its
/// altitude; `None` when one says no altitude.
fn higher([a, b]: [&Craft<'_>; 2], at: Timestamp) -> Option<String> {
    let unit = a.position.altitude?.unit();
    b.position.altitude?;
    let more = b.there(at)?.altitude - a.there(at)?.altitude;
    let text = match unit {
        None | Some("m" | "km") => length(more),
        unit => number_with_unit(more.abs() / meters(unit), unit),
    };
    Some(signed(more, &text))
}

/// The newest phase that both have begun by the moment `at`, and how much later
/// it came in the second flight, nanoseconds.
fn later<'a>([a, b]: [&Craft<'a>; 2], at: Timestamp) -> Option<(&'a str, i64)> {
    let begun = |craft: &Craft<'a>, name: &str| {
        let phases = craft.phases.iter();
        let same = phases.filter(|phase| phase.name == name && phase.at <= at);
        same.map(|phase| phase.at).max()
    };
    let both = a.phases.iter().filter(|phase| phase.at <= at);
    let both = both.filter_map(|phase| Some((phase, begun(b, phase.name)?)));
    let (phase, other) = both.max_by_key(|(phase, _)| phase.at)?;
    let more = other.as_nanos().saturating_sub(phase.at.as_nanos());
    Some((phase.name, more))
}

/// What a row of the card says, and which flight it is of.
type Row = (Option<Side>, String, String);

impl Versus<'_> {
    /// The rows of the card.
    fn rows(&self) -> Vec<Row> {
        let altitude = |craft: &Craft<'_>| {
            let own = to_own(self.at, craft.position.source.offset_ns);
            altitude_text(craft.position, own).unwrap_or_default()
        };
        let altitudes = self
            .pair
            .map_or_else(Default::default, |pair| pair.map(altitude));
        let what = match self.pair {
            Some([a, _]) => a.position.own_name.clone(),
            None => "Not in both".to_owned(),
        };
        let mut rows = vec![(None, what, time_text(self.start, self.at))];
        let flights = [Side::A, Side::B].into_iter().zip(self.names);
        for ((side, name), altitude) in flights.zip(altitudes) {
            rows.push((Some(side), name.to_owned(), altitude));
        }
        let Some(pair) = self.pair else { return rows };
        if let Some(higher) = higher(pair, self.at) {
            rows.push((None, format!("Altitude, {DIFFERENCE}"), higher));
        }
        if let [Some(a), Some(b)] = pair.map(|craft| craft.there(self.at)) {
            rows.push((None, "Apart".to_owned(), length(apart(&a, &b))));
        }
        if let Some((phase, more)) = later(pair, self.at) {
            let seconds = more as f64 / 1e9;
            let text = signed(seconds, &format!("{:.2} s", seconds.abs()));
            rows.push((None, format!("{phase}, {DIFFERENCE}"), text));
        }
        rows
    }
}

impl Board<'_> {
    /// Draws the square with the letter of `side` with its middle at `at`.
    fn letter(&self, side: Side, at: egui::Pos2, strong: f32) -> egui::Rect {
        let rect = egui::Rect::from_center_size(at, egui::Vec2::splat(LETTER));
        let color = weaker(DARK.flight(side), strong);
        self.painter.rect_filled(rect, theme::SMALL_RADIUS, color);
        self.painter.text(
            rect.center(),
            egui::Align2::CENTER_CENTER,
            side.letter(),
            egui::FontId::new(theme::TEXT_LABEL, theme::medium()),
            weaker(DARK.panel_background, strong),
        );
        rect
    }

    /// Writes at the upper left how the two flights are apart, and under it what
    /// the colors of `flight` mean while its wall shows, which is as `strong`. An
    /// area too small for it, `less` what is at its right, has none.
    pub(crate) fn card(&mut self, versus: &Versus<'_>, flight: &Flight, less: f32, strong: f32) {
        let font = egui::FontId::proportional(theme::TEXT_LABEL);
        let numbers = egui::FontId::monospace(theme::TEXT_LABEL);
        let lay = |text: &str, font: &egui::FontId| {
            let color = self.palette.text_primary;
            self.painter
                .layout_no_wrap(text.to_owned(), font.clone(), color)
        };
        let rows = versus.rows();
        let laid: Vec<_> = rows
            .iter()
            .map(|(side, what, value)| (*side, lay(what, &font), lay(value, &numbers)))
            .collect();
        let after = |side: Option<Side>| side.map_or(0.0, |_| LETTER + 7.0);
        let wide = laid
            .iter()
            .map(|(side, what, value)| after(*side) + what.size().x + GAP + value.size().x);
        let wide = wide.fold(0.0, f32::max);
        // A number that has a digit more or less for a moment moves nothing.
        let key = egui::Id::new(("scene_card", versus.names[0], versus.names[1]));
        let wide = steady::widest(self.painter.ctx(), key, wide.ceil());
        let (inks, legend) = self.inks(flight);
        let below = if strong > 0.0 && !inks.is_empty() {
            egui::vec2(legend.x, ROW + 5.0)
        } else {
            egui::Vec2::ZERO
        };
        let high = laid.len() as f32 * ROW;
        let inside = egui::vec2(wide.max(below.x), high + below.y);
        let corner = self.area.min + egui::Vec2::splat(EDGE);
        let rect = egui::Rect::from_min_size(corner, inside + PAD * 2.0);
        if rect.right() > self.area.right() - less || !self.is_free(rect) {
            return;
        }
        self.back(rect, 1.0);
        let (left, right) = (rect.left() + PAD.x, rect.right() - PAD.x);
        let mut middle = rect.top() + PAD.y + ROW / 2.0;
        for (side, what, value) in laid {
            let color = match side {
                Some(_) => self.palette.text_primary,
                None => self.palette.text_secondary,
            };
            if let Some(side) = side {
                self.letter(side, egui::pos2(left + LETTER / 2.0, middle), 1.0);
            }
            let at = egui::pos2(left + after(side), middle - what.size().y / 2.0);
            self.painter
                .galley_with_override_text_color(at, what, color);
            let at = egui::pos2(right - value.size().x, middle - value.size().y / 2.0);
            let color = self.palette.text_primary;
            self.painter
                .galley_with_override_text_color(at, value, color);
            middle += ROW;
        }
        if below.y > 0.0 {
            let line = egui::Stroke::new(1.0, weaker(self.palette.separator, strong));
            let y = rect.top() + PAD.y + high + 2.0;
            self.painter.hline(left..=right, y, line);
            let begin = egui::pos2(left, rect.bottom() - PAD.y - ROW / 2.0);
            self.draw_inks(&inks, begin, strong);
        }
        self.taken.push(rect);
    }

    /// Marks where each of `crafts` is at the moment `at` with the letter of its
    /// flight, and its name where a flight has several. The first flight's are
    /// left out beside the vehicle itself: they are as `strong` as the wall.
    pub(crate) fn tags(&mut self, crafts: &[Craft<'_>], at: Timestamp, strong: f32) {
        let there: Vec<_> = crafts
            .iter()
            .filter_map(|craft| Some((craft, craft.side?, self.place(craft, at)?)))
            .filter(|(_, side, point)| {
                let shows = *side == Side::B || strong > 0.0;
                shows && self.area.contains(*point)
            })
            .collect();
        for (_, _, point) in &there {
            let dot = egui::Rect::from_center_size(*point, egui::Vec2::splat(9.0));
            self.taken.push(dot);
        }
        for (craft, side, point) in &there {
            let strong = if *side == Side::B { 1.0 } else { strong };
            let color = weaker(DARK.flight(*side), strong);
            let several = there.iter().filter(|(_, other, _)| other == side).count() > 1;
            let words = several.then(|| self.words(&craft.position.own_name));
            let name = words
                .as_ref()
                .map_or(0.0, |words| words.size().x + PAD.x * 2.0);
            let size = egui::vec2(
                LETTER + name,
                LETTER.max(ROW * f32::from(u8::from(several))),
            );
            // The two are often at one place: each leans to a side of its own.
            let lean = if *side == Side::A { 1.0 } else { -1.0 };
            let ways = [[lean, -1.0], [-lean, -1.0], [lean, 1.0], [-lean, 1.0]];
            let boxes = ways.map(|[x, y]| {
                let away = AWAY + egui::vec2(name / 2.0, 0.0);
                let middle = *point + egui::vec2(x * away.x, y * away.y);
                egui::Rect::from_center_size(middle, size)
            });
            let edge = egui::Stroke::new(1.5, weaker(egui::Color32::BLACK, strong));
            if let Some(rect) = boxes.into_iter().find(|rect| self.is_free(*rect)) {
                let line = egui::Stroke::new(1.0, color);
                self.painter.line_segment([*point, rect.center()], line);
                let square = egui::pos2(rect.left() + LETTER / 2.0, rect.center().y);
                if let Some(words) = &words {
                    let mut rest = rect;
                    rest.min.x += LETTER;
                    self.write(rest, words, strong);
                }
                self.letter(*side, square, strong);
                self.taken.push(rect);
            }
            self.painter.circle(*point, 4.5, color, edge);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::state::positions::{positions, Position};
    use crate::state::source::tests::source;
    use crate::state::Source;
    use crate::ui::views::scene::path::Phase;
    use std::fmt::Write as _;

    /// A flight due north on the equator's side, 100 m a second up, with `more`
    /// metres on top, for 100 s.
    fn flown(name: &str, unit: &str, more: f64) -> Source {
        let mut text = format!("time,latitude,longitude,altitude [{unit}]\n");
        for half in 0..=200 {
            let second = f64::from(half) * 0.5;
            writeln!(
                text,
                "{second},{},0,{}",
                second * 0.01,
                second * 100.0 + more
            )
            .unwrap();
        }
        source(name, &text)
    }

    /// The moment `seconds` of the views.
    fn at(seconds: f64) -> Timestamp {
        #[allow(clippy::cast_possible_truncation)]
        Timestamp::from_nanos((seconds * 1e9) as i64)
    }

    /// The vehicle `number` of a flight, on its own from the second `since` on,
    /// that burned from `lit` on.
    fn craft<'a>(
        (side, number): (Side, usize),
        position: &'a Position<'a>,
        since: i64,
        lit: f64,
    ) -> Craft<'a> {
        let phase = |name, second| Phase {
            at: at(second),
            lasts: 1_000_000_000,
            name,
        };
        Craft {
            number,
            side: Some(side),
            position,
            ground: 0.0,
            since: since * 1_000_000_000,
            steps: Vec::new(),
            phases: vec![phase("Pad", 0.0), phase("Burn", lit)],
            alerts: Vec::new(),
            least: 0,
        }
    }

    /// What the card says at `second` of these vehicles.
    fn said(crafts: &[Craft<'_>], second: f64) -> Vec<String> {
        let versus = Versus {
            names: ["Flight 1", "Flight 2"],
            pair: pair(crafts, at(second)),
            at: at(second),
            start: 0,
        };
        let rows = versus.rows().into_iter();
        let line =
            |(side, what, value): Row| format!("{}{what}: {value}", side.map_or("", Side::letter));
        rows.map(line).collect()
    }

    #[test]
    fn the_card_says_how_high_each_is_and_how_the_second_differs() {
        let sources = [flown("one", "m", 0.0), flown("two", "m", 250.0)];
        let found = positions(&sources);
        let crafts = [
            craft((Side::A, 0), &found[0], 0, 20.0),
            craft((Side::B, 0), &found[1], 0, 18.5),
        ];
        let all = said(&crafts, 50.0);
        assert_eq!(
            all[1..],
            [
                "AFlight 1: 5000 m",
                "BFlight 2: 5250 m",
                "Altitude, B \u{2212} A: +250 m",
                "Apart: 250 m",
                "Burn, B \u{2212} A: \u{2212}1.50 s",
            ]
        );
        assert!(all[0].ends_with(": 50.00 s"), "{}", all[0]);
        // Before both have lit their engines the phase they have in common counts.
        let before = said(&crafts, 19.0);
        assert_eq!(before.last().unwrap(), "Pad, B \u{2212} A: +0.00 s");
    }

    #[test]
    fn the_last_vehicle_that_both_have_on_its_own_is_compared() {
        let sources = [flown("one", "m", 0.0), flown("two", "m", 0.0)];
        let found = positions(&sources);
        let crafts = [
            craft((Side::A, 0), &found[0], 0, 1.0),
            craft((Side::A, 1), &found[0], 40, 1.0),
            craft((Side::B, 0), &found[1], 0, 1.0),
            craft((Side::B, 1), &found[1], 60, 1.0),
        ];
        let number = |second| pair(&crafts, at(second)).map(|[a, b]| (a.number, b.number));
        assert_eq!(number(30.0), Some((0, 0)));
        assert_eq!(number(50.0), Some((0, 0)), "not yet in the second");
        assert_eq!(number(70.0), Some((1, 1)));
        assert!(pair(&crafts[..2], at(70.0)).is_none());
        assert_eq!(said(&crafts[..2], 70.0)[0], "Not in both: 70.00 s");
    }

    #[test]
    fn a_length_is_said_in_a_fitting_unit_and_a_flight_in_its_own() {
        for (meters, text) in [
            (0.04, "0.0 m"),
            (-99.94, "99.9 m"),
            (250.4, "250 m"),
            (999.7, "1.00 km"),
            (6_440.0, "6.44 km"),
            (20_432.0, "20.4 km"),
        ] {
            assert_eq!(length(meters), text);
        }
        let sources = [flown("one", "ft", 0.0), flown("two", "ft", -250.0)];
        let found = positions(&sources);
        let crafts = [
            craft((Side::A, 0), &found[0], 0, 1.0),
            craft((Side::B, 0), &found[1], 0, 1.0),
        ];
        assert_eq!(
            said(&crafts, 50.0)[3],
            "Altitude, B \u{2212} A: \u{2212}250.00 ft"
        );
    }

    #[test]
    fn two_places_are_as_far_apart_as_they_are_on_the_earth() {
        let fix = |latitude, longitude, altitude| Fix {
            time: 0,
            latitude,
            longitude,
            altitude,
        };
        let one = fix(60.0, 179.95, 0.0);
        let far = apart(&one, &fix(60.0, -179.95, 0.0));
        assert!((far - 5_559.8).abs() < 1.0, "over the date line: {far}");
        assert!((apart(&one, &fix(60.0, 179.95, 40.0)) - 40.0).abs() < 1e-6);
        assert!(apart(&one, &one) < 1e-6);
    }
}
